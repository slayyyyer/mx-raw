import { spawn } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { constants as fsConstants } from 'node:fs';
import { access, mkdir, readFile, readdir, realpath, stat } from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { inflateSync } from 'node:zlib';
import readline from 'node:readline';

const ROOT = path.resolve(process.env.MX_RAW_REPO ?? fileURLToPath(new URL('../../', import.meta.url)));
const GAME = path.join(ROOT, 'game');
const OUTPUT_ROOT = path.join(ROOT, 'target', 'mcp-debug');
const SERVER_VERSION = '0.1.0';
const MAX_CAPTURE = 256 * 1024;
const MAX_RECORDING_BYTES = 64 * 1024 * 1024;
const STEP_WIDTH = 58;
const STEP_BYTES = STEP_WIDTH * 8;
let toolQueue = Promise.resolve();

const toolDefinitions = [
  {
    name: 'mxraw_run_check',
    description: 'Load an MX Raw track, run the built-in fixed-pace ride check, and return Godot output and errors.',
    inputSchema: {
      type: 'object',
      properties: {
        track: { type: 'string', description: 'Installed MX Simulator track folder or archive name.' },
        seconds: { type: 'number', description: 'Simulation duration from 1 to 300 seconds.' },
        timeoutSeconds: { type: 'number', description: 'Wall-clock timeout, from 30 to 300 seconds. Defaults to 120.' },
      },
      required: ['track', 'seconds'],
      additionalProperties: false,
    },
  },
  {
    name: 'mxraw_benchmark_track',
    description: 'Run MX Raw graphics benchmarks for one track at selected graphics presets and return frame-time summaries.',
    inputSchema: {
      type: 'object',
      properties: {
        track: { type: 'string', description: 'Installed MX Simulator track folder or archive name.' },
        seconds: { type: 'number', description: 'Measured seconds per graphics preset, from 3 to 60. Three warm-up seconds are added by the game.' },
        graphicsPresets: {
          type: 'array',
          items: { type: 'string', enum: ['Low', 'Medium', 'High', 'Custom'] },
          minItems: 1,
          maxItems: 4,
          description: 'Presets to compare. Defaults to Low, Medium, and High.',
        },
      },
      required: ['track', 'seconds'],
      additionalProperties: false,
    },
  },
  {
    name: 'mxraw_capture_frames',
    description: 'Capture screenshots at chosen ride times. Optionally play a saved MX Raw crash or ride recording while capturing.',
    inputSchema: {
      type: 'object',
      properties: {
        track: { type: 'string', description: 'Required for a live run; inferred from recording when recording is supplied.' },
        times: {
          type: 'array',
          items: { type: 'number', minimum: 0, maximum: 300 },
          minItems: 1,
          maxItems: 30,
          description: 'Ride-clock seconds at which to capture frames.',
        },
        eyes: { type: 'boolean', description: 'Use the rider-eye camera instead of the normal view.' },
        recording: { type: 'string', description: 'Optional path under Saved Games/MX Raw/crashes, such as crashes/last.ride or crashes/crash00001.crash.' },
        recordingStart: { type: 'number', minimum: 0, maximum: 300, description: 'Starting time within the recording, in seconds. Defaults to zero.' },
      },
      required: ['times'],
      additionalProperties: false,
    },
  },
  {
    name: 'mxraw_inspect_recording',
    description: 'Read a saved MX Raw crash or ride recording and summarize its cause, settings, controls, speed, positions, and saved rut cells.',
    inputSchema: {
      type: 'object',
      properties: {
        recording: { type: 'string', description: 'Path under Saved Games/MX Raw/crashes, such as crashes/last.ride or crashes/crash00001.crash.' },
      },
      required: ['recording'],
      additionalProperties: false,
    },
  },
];

function fail(message) {
  throw new Error(message);
}

function requireString(value, name) {
  if (typeof value !== 'string' || !value.trim() || value !== value.trim()) fail(`${name} must be a non-empty string without surrounding spaces.`);
  return value;
}

function requireTrack(value) {
  const track = requireString(value, 'track');
  if (track.length > 100 || /[\\/\0\r\n]/u.test(track) || track === '.' || track === '..') {
    fail('track must be a track name, not a path.');
  }
  return track;
}

function boundedNumber(value, name, min, max, fallback) {
  if (value === undefined && fallback !== undefined) return fallback;
  if (typeof value !== 'number' || !Number.isFinite(value) || value < min || value > max) {
    fail(`${name} must be a number from ${min} to ${max}.`);
  }
  return value;
}

function windowsPathKey(value) {
  const resolved = path.resolve(value);
  return process.platform === 'win32' ? resolved.toLowerCase() : resolved;
}

function isInside(parent, child) {
  const base = windowsPathKey(parent);
  const target = windowsPathKey(child);
  return target === base || target.startsWith(base.endsWith(path.sep) ? base : `${base}${path.sep}`);
}

async function findGodot() {
  const asked = process.env.MX_RAW_GODOT;
  if (asked) {
    try {
      await access(asked, fsConstants.X_OK);
      return asked;
    } catch {
      fail(`MX_RAW_GODOT does not point to a runnable Godot executable: ${asked}`);
    }
  }

  for (const base of [ROOT, path.dirname(ROOT)]) {
    let entries = [];
    try {
      entries = await readdir(base, { withFileTypes: true });
    } catch {
      continue;
    }
    const folders = entries.filter((entry) => entry.isDirectory() && /^godot-/iu.test(entry.name)).map((entry) => entry.name).sort().reverse();
    for (const folder of folders) {
      let files = [];
      try {
        files = await readdir(path.join(base, folder));
      } catch {
        continue;
      }
      const executable = files.filter((name) => /^godot.*\.exe$/iu.test(name) && !/_console\.exe$/iu.test(name)).sort().reverse()[0];
      if (executable) return path.join(base, folder, executable);
    }
  }
  return process.platform === 'win32' ? 'godot.exe' : 'godot';
}

async function preflight() {
  await access(path.join(GAME, 'project.godot'));
  await access(path.join(GAME, 'mx_raw.gdextension'));
  await access(path.join(ROOT, 'target', 'release', 'mx_raw_godot.dll'));
}

async function runGodot(userArgs, timeoutMs) {
  await preflight();
  const executable = await findGodot();
  const args = ['--path', GAME, '--', ...userArgs];
  const startedAt = Date.now();
  const stdout = [];
  const stderr = [];
  let stdoutBytes = 0;
  let stderrBytes = 0;

  return await new Promise((resolve) => {
    let timedOut = false;
    let settled = false;
    let child;
    try {
      child = spawn(executable, args, { cwd: ROOT, windowsHide: true, shell: false, stdio: ['ignore', 'pipe', 'pipe'] });
    } catch (error) {
      resolve({ executable, args, exitCode: null, signal: null, timedOut: false, elapsedMs: Date.now() - startedAt, stdout: '', stderr: String(error) });
      return;
    }

    const append = (parts, current, chunk) => {
      if (current >= MAX_CAPTURE) return current;
      const remaining = MAX_CAPTURE - current;
      const kept = chunk.subarray(0, remaining);
      parts.push(kept);
      return current + kept.length;
    };
    child.stdout.on('data', (chunk) => { stdoutBytes = append(stdout, stdoutBytes, chunk); });
    child.stderr.on('data', (chunk) => { stderrBytes = append(stderr, stderrBytes, chunk); });

    const timer = setTimeout(() => {
      timedOut = true;
      child.kill();
    }, timeoutMs);

    const finish = (exitCode, signal, error) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      resolve({
        executable,
        args,
        exitCode: exitCode ?? null,
        signal: signal ?? null,
        timedOut,
        elapsedMs: Date.now() - startedAt,
        stdout: Buffer.concat(stdout).toString('utf8'),
        stderr: [Buffer.concat(stderr).toString('utf8'), error ? String(error) : ''].filter(Boolean).join('\n'),
      });
    };
    child.once('error', (error) => finish(null, null, error));
    child.once('close', (code, signal) => finish(code, signal));
  });
}

function saveHome() {
  if (process.env.MX_RAW_HOME) return path.resolve(process.env.MX_RAW_HOME);
  const profile = process.env.USERPROFILE || process.env.HOME;
  if (!profile) fail('Could not find the Windows user profile. Set MX_RAW_HOME to MX Raw’s saved-games folder.');
  const games = path.join(profile, 'Saved Games');
  const current = path.join(games, 'MX Raw');
  return current;
}

async function recordingFile(relativeName) {
  const relative = requireString(relativeName, 'recording').replaceAll('\\', '/');
  if (relative.includes('\0') || relative.includes(':') || relative.includes(',')) fail('recording must be a relative file path under the crashes folder.');
  let home = saveHome();
  if (!process.env.MX_RAW_HOME) {
    try {
      await access(home);
    } catch {
      const old = path.join(path.dirname(home), 'Rutline');
      try { await access(old); home = old; } catch { /* use the current saved-games folder in the error below */ }
    }
  }
  const crashes = path.join(home, 'crashes');
  const candidate = path.resolve(home, relative);
  if (!isInside(crashes, candidate)) fail('recording must be under Saved Games/MX Raw/crashes.');
  if (!/\.(?:crash|ride)$/iu.test(candidate)) fail('recording must end in .crash or .ride.');

  let realHome;
  let realCandidate;
  try {
    [realHome, realCandidate] = await Promise.all([realpath(home), realpath(candidate)]);
  } catch (error) {
    fail(`Could not open recording ${relative}: ${error.message}`);
  }
  if (!isInside(path.join(realHome, 'crashes'), realCandidate)) fail('recording resolves outside the saved crashes folder.');
  const info = await stat(realCandidate);
  if (!info.isFile() || info.size > MAX_RECORDING_BYTES) fail(`recording must be a file smaller than ${MAX_RECORDING_BYTES / (1024 * 1024)} MB.`);
  return realCandidate;
}

function parseRecording(data, file) {
  const lines = [];
  let offset = 0;
  for (let index = 0; index < 7; index += 1) {
    const newline = data.indexOf(0x0a, offset);
    if (newline < 0) fail('Recording header is incomplete.');
    lines.push(data.toString('utf8', offset, newline).replace(/\r$/u, ''));
    offset = newline + 1;
  }
  if (!['mx raw crash 1', 'rutline crash 1'].includes(lines[0].toLowerCase())) fail('This is not a supported MX Raw ride recording.');
  const counts = lines[6].trim().split(/\s+/u).map(Number);
  if (counts.length !== 2 || counts.some((value) => !Number.isSafeInteger(value) || value < 0)) fail('Recording step counts are invalid.');
  const [stepCount, groundCount] = counts;
  if (stepCount > 1_000_000 || groundCount > 10_000_000) fail('Recording step counts are too large to inspect.');
  const expectedBytes = stepCount * STEP_BYTES + groundCount * 12;
  if (expectedBytes > MAX_RECORDING_BYTES) fail('Recording expands beyond the inspection size limit.');
  let raw;
  try {
    raw = inflateSync(data.subarray(offset), { maxOutputLength: Math.max(expectedBytes, 1) });
  } catch (error) {
    fail(`Recording data could not be unpacked: ${error.message}`);
  }
  if (raw.length !== expectedBytes) fail('Recording data size does not match its header.');

  const metrics = lines[5].trim().split(/\s+/u).map(Number);
  if (metrics.length !== 4 || metrics.some((value) => !Number.isFinite(value))) fail('Recording crash details are invalid.');
  const settings = {};
  for (const part of lines[3].split(/\s+/u).filter(Boolean)) {
    const split = part.indexOf('=');
    if (split > 0) settings[part.slice(0, split)] = Number(part.slice(split + 1));
  }

  const wholeRide = lines[4] === 'a whole ride';
  const sampleRateHz = wholeRide ? 32 : 128;
  const readStep = (index) => {
    const at = index * STEP_BYTES;
    const value = (slot) => raw.readDoubleLE(at + slot * 8);
    const speedFtPerSecond = Math.hypot(value(17), value(18), value(19));
    return {
      index,
      timeSeconds: index / sampleRateHz,
      controls: {
        throttle: value(0), frontBrake: value(1), rearBrake: value(2), clutch: value(3),
        steer: value(4), lean: value(5), footOut: value(6) > 0.5,
        shiftUp: value(7) > 0.5, shiftDown: value(8) > 0.5, back: value(9) > 0.5,
      },
      bike: {
        positionFt: { x: value(10), y: value(11), z: value(12) },
        speedFtPerSecond,
        speedMph: speedFtPerSecond * 3600 / 5280,
        barsRadians: value(31),
        fork: value(32),
        swingarm: value(33),
        gear: value(38),
      },
    };
  };

  let minSpeed = Infinity;
  let maxSpeed = -Infinity;
  const positions = { min: [Infinity, Infinity, Infinity], max: [-Infinity, -Infinity, -Infinity] };
  for (let index = 0; index < stepCount; index += 1) {
    const step = readStep(index);
    minSpeed = Math.min(minSpeed, step.bike.speedFtPerSecond);
    maxSpeed = Math.max(maxSpeed, step.bike.speedFtPerSecond);
    const position = [step.bike.positionFt.x, step.bike.positionFt.y, step.bike.positionFt.z];
    for (let axis = 0; axis < 3; axis += 1) {
      positions.min[axis] = Math.min(positions.min[axis], position[axis]);
      positions.max[axis] = Math.max(positions.max[axis], position[axis]);
    }
  }
  const sampleIndices = [...new Set([0, Math.floor((stepCount - 1) / 2), stepCount - 1].filter((index) => index >= 0))];
  const crashSettings = {
    knockFtPerSecond: metrics[0],
    yankFtPerStep: metrics[1],
    angleOverGroundDegrees: Math.acos(Math.max(-1, Math.min(1, metrics[2]))) * 180 / Math.PI,
    lyingSeconds: metrics[3],
  };
  return {
    file,
    track: lines[1],
    bike: lines[2],
    reason: lines[4],
    crashMetrics: crashSettings,
    recordingType: wholeRide ? 'ride' : 'crash',
    stepCount,
    sampleRateHz,
    durationSeconds: stepCount / sampleRateHz,
    changedRutCells: groundCount,
    settings,
    speed: stepCount ? {
      minFtPerSecond: minSpeed,
      maxFtPerSecond: maxSpeed,
      minMph: minSpeed * 3600 / 5280,
      maxMph: maxSpeed * 3600 / 5280,
    } : null,
    positionBoundsFt: stepCount ? { min: { x: positions.min[0], y: positions.min[1], z: positions.min[2] }, max: { x: positions.max[0], y: positions.max[1], z: positions.max[2] } } : null,
    samples: sampleIndices.map(readStep),
  };
}

function resultText(value) {
  return { content: [{ type: 'text', text: JSON.stringify(value, null, 2) }], structuredContent: value };
}

function commandReport(run, extra = {}) {
  return {
    ...extra,
    executable: run.executable,
    args: run.args,
    exitCode: run.exitCode,
    signal: run.signal,
    timedOut: run.timedOut,
    elapsedMs: run.elapsedMs,
    stdout: run.stdout,
    stderr: run.stderr,
  };
}

function parseBenchmarks(stdout) {
  const values = [];
  const number = '([0-9]+(?:\\.[0-9]+)?)';
  const row = new RegExp(`^(.*?)(${number}) pictures, ms \\(half, 99 of 100, worst\\): all ${number} ${number} ${number}, graphics card ${number} ${number} ${number}, ours ${number} ${number} ${number}; ([0-9]+) tiles sent; ([0-9]+) MB on the card$`, 'gmu');
  for (const match of stdout.matchAll(row)) {
    const n = (index) => Number(match[index]);
    values.push({
      case: match[1].trim().replace(/:$/u, ''),
      pictures: n(2),
      frameTimeMs: { median: n(4), p99: n(5), worst: n(6) },
      gpuTimeMs: { median: n(7), p99: n(8), worst: n(9) },
      gameTimeMs: { median: n(10), p99: n(11), worst: n(12) },
      tilesSent: n(13),
      videoMemoryMb: n(14),
    });
  }
  return values;
}

async function uniqueOutputDirectory(prefix) {
  const directory = path.join(OUTPUT_ROOT, `${prefix}-${Date.now()}-${randomUUID().slice(0, 8)}`);
  await mkdir(directory, { recursive: true });
  return directory;
}

async function runTool(name, args) {
  if (name === 'mxraw_run_check') {
    const track = requireTrack(args.track);
    const seconds = boundedNumber(args.seconds, 'seconds', 1, 300);
    const timeoutSeconds = boundedNumber(args.timeoutSeconds, 'timeoutSeconds', 30, 300, 120);
    const run = await runGodot([track, `check=${seconds}`], timeoutSeconds * 1000);
    return resultText(commandReport(run, { track, simulationSeconds: seconds }));
  }

  if (name === 'mxraw_benchmark_track') {
    const track = requireTrack(args.track);
    const seconds = boundedNumber(args.seconds, 'seconds', 3, 60);
    const requested = args.graphicsPresets ?? ['Low', 'Medium', 'High'];
    if (!Array.isArray(requested) || requested.length < 1 || requested.length > 4) fail('graphicsPresets must have one to four presets.');
    const allowed = new Set(['Low', 'Medium', 'High', 'Custom']);
    const presets = [...new Set(requested)];
    if (presets.some((value) => !allowed.has(value))) fail('graphicsPresets may contain Low, Medium, High, or Custom.');
    const cases = presets.map((preset) => `graphics:${preset}`).join(';');
    const timeoutMs = Math.min(360_000, Math.ceil((seconds + 8) * presets.length * 1500 + 30_000));
    const run = await runGodot([track, `bench=${seconds}`, `try=${cases}`], timeoutMs);
    return resultText(commandReport(run, { track, secondsPerPreset: seconds, graphicsPresets: presets, benchmarkResults: parseBenchmarks(run.stdout) }));
  }

  if (name === 'mxraw_capture_frames') {
    if (!Array.isArray(args.times) || args.times.length < 1 || args.times.length > 30) fail('times must contain one to thirty ride times.');
    const times = [...new Set(args.times.map((time) => boundedNumber(time, 'times entry', 0, 300)))].sort((a, b) => a - b);
    const outputDirectory = await uniqueOutputDirectory('frames');
    const userArgs = [];
    let track;
    let recording;
    if (args.recording !== undefined) {
      recording = await recordingFile(args.recording);
      const data = await readFile(recording);
      const summary = parseRecording(data, recording);
      track = summary.track;
      const start = boundedNumber(args.recordingStart, 'recordingStart', 0, 300, 0);
      userArgs.push(track, `again=${recording},${start}`);
    } else {
      if (args.recordingStart !== undefined) fail('recordingStart only applies when recording is supplied.');
      track = requireTrack(args.track);
      userArgs.push(track);
    }
    userArgs.push(`shots=${outputDirectory}`, `at=${times.join(',')}`);
    if (args.eyes === true) userArgs.push('eyes');
    const run = await runGodot(userArgs, 180_000);
    const files = times.map((time) => path.join(outputDirectory, `godot_${time}.png`));
    const present = [];
    for (const file of files) {
      try { await access(file); present.push(file); } catch { /* reported as missing below */ }
    }
    return resultText(commandReport(run, {
      track,
      recording: recording ?? null,
      camera: args.eyes === true ? 'rider eyes' : 'normal',
      requestedTimes: times,
      outputDirectory,
      capturedFrames: present,
      missingFrames: files.filter((file) => !present.includes(file)),
    }));
  }

  if (name === 'mxraw_inspect_recording') {
    const file = await recordingFile(args.recording);
    const data = await readFile(file);
    return resultText(parseRecording(data, file));
  }

  fail(`Unknown tool: ${name}`);
}

function send(message) {
  process.stdout.write(`${JSON.stringify(message)}\n`);
}

async function handle(request) {
  if (!request || typeof request !== 'object' || request.jsonrpc !== '2.0' || typeof request.method !== 'string') return;
  const hasId = Object.hasOwn(request, 'id');
  if (request.method === 'notifications/initialized' || request.method === 'notifications/cancelled') return;
  if (request.method === 'initialize') {
    if (!hasId) return;
    send({
      jsonrpc: '2.0',
      id: request.id,
      result: {
        protocolVersion: request.params?.protocolVersion ?? '2024-11-05',
        capabilities: { tools: {} },
        serverInfo: { name: 'mxraw-debug', version: SERVER_VERSION },
        instructions: 'These tools run MX Raw using its local development project. They only write captures under this repository target/mcp-debug folder. Recording inspection is read-only and limited to MX Raw crash and ride files in Saved Games.',
      },
    });
    return;
  }
  if (request.method === 'ping') {
    if (hasId) send({ jsonrpc: '2.0', id: request.id, result: {} });
    return;
  }
  if (request.method === 'tools/list') {
    if (hasId) send({ jsonrpc: '2.0', id: request.id, result: { tools: toolDefinitions } });
    return;
  }
  if (request.method === 'tools/call') {
    if (!hasId) return;
    toolQueue = toolQueue.then(async () => {
      try {
        const name = requireString(request.params?.name, 'tool name');
        const args = request.params?.arguments ?? {};
        if (!args || typeof args !== 'object' || Array.isArray(args)) fail('tool arguments must be an object.');
        const result = await runTool(name, args);
        send({ jsonrpc: '2.0', id: request.id, result });
      } catch (error) {
        send({ jsonrpc: '2.0', id: request.id, result: { isError: true, content: [{ type: 'text', text: error instanceof Error ? error.message : String(error) }] } });
      }
    });
    return;
  }
  if (hasId) send({ jsonrpc: '2.0', id: request.id, error: { code: -32601, message: `Method not found: ${request.method}` } });
}

const input = readline.createInterface({ input: process.stdin, crlfDelay: Infinity, terminal: false });
input.on('line', (line) => {
  try {
    const request = JSON.parse(line);
    void handle(request).catch((error) => process.stderr.write(`${error instanceof Error ? error.stack : error}\n`));
  } catch (error) {
    process.stderr.write(`Could not parse MCP input: ${error instanceof Error ? error.message : error}\n`);
  }
});

input.on('close', () => process.exit(0));
