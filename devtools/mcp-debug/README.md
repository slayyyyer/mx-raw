# MX Raw debug MCP

This local stdio MCP server gives Codex repeatable ways to launch MX Raw's existing checks, benchmark graphics, capture frames, and inspect saved ride recordings. It is for development and does not ship with the game.

## Requirements

- Node.js 18 or newer
- Godot 4.8 and a built `target/release/mx_raw_godot.dll`
- MX Simulator installed, with tracks and MX Raw saved games available as usual

Godot is found from `MX_RAW_GODOT`, a `godot-*` folder in or beside this repository, or `PATH`. Set `MX_RAW_HOME` if MX Raw saves its files somewhere other than `Saved Games/MX Raw`.

## Tools

- `mxraw_run_check`: load a track and run MX Raw's fixed-pace ride check.
- `mxraw_benchmark_track`: compare Low, Medium, High, or Custom graphics presets and return frame-time summaries.
- `mxraw_capture_frames`: capture requested ride times, optionally from a saved crash or ride recording.
- `mxraw_inspect_recording`: inspect a saved `.crash` or `.ride` file, including controls and bike states at the start, middle, and end.

Captures go under `target/mcp-debug`. Recording inspection only reads files under the MX Raw `crashes` saved-games folder.

## Add it to Codex

Add this block to `%USERPROFILE%\.codex\config.toml`. Use forward slashes in the path. If you set `MX_RAW_GODOT` or `MX_RAW_HOME` in the block, give them the paths used on your machine.

```toml
[mcp_servers.mx_raw_debug]
command = "node"
args = ["C:/path/to/rutline/devtools/mcp-debug/server.mjs"]
env = { MX_RAW_REPO = "C:/path/to/rutline" }
```

Restart Codex so it starts the new MCP server.
