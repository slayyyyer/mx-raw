# Rutline

A motocross game for Windows that rides the tracks, bikes, gear and setups you have for MX Simulator, with the controls you already use.

It needs MX Simulator installed in its usual place. It reads the simulator's files where they are, contains none of them, and never writes to the simulator's folders. Rutline is not made or supported by the makers of MX Simulator.

## Start

With [Rust](https://rustup.rs) installed:

```powershell
cargo run --release
```

The first start builds the game, which takes a few minutes. Pick a track from the list, or go straight to one by its folder name:

```powershell
cargo run --release -- --track BakerHills
```

The finished program is `target\release\rutline.exe`. It needs no other files.

## Keys

You ride with the controls in your config; the Controls page of the menu changes them. These come on top:

| Press | What it does |
|---|---|
| Esc, Start on the gamepad, or the simulator's console key | Opens the menu and stops the ride |
| Tab | Changes between the rider's eyes and the view from behind |
| F11 or Alt+Enter | Fills the screen |

The simulator's keys for recordings have work here too:

| Key in the config | What it does |
|---|---|
| `pause_key`, `step_key` | Stops the ride, and goes on one tick at a time |
| `rewind_key` | Puts you back on the track where you left it |
| `skip_key` | Back to the starting gate |
| `prev_key`, `next_key` | The setup before or after this one |
| `screenshot_key` | Saves a picture |

## Where things are kept

The game's own folder is `Saved Games\Rutline`; set `RUTLINE_HOME` to have it elsewhere. Everything in it is in the simulator's formats:

- `config`: taken from the simulator on the first start, without your registration key. After that each game has its own. "Take the simulator's settings again" on the Setups page copies it anew.
- `setups\`: setups saved here. The list shows the simulator's as well.
- `<track>\fastlap.mxdemo`: your best lap. You ride against the faster of this one and the simulator's own.
- `screenshots\`

## Settings

All 167 settings of the simulator's config are read and written with the same names, units and order. A line you don't change is written back exactly as it was, so a config or setup can go back and forth.

97 of them do the same job here: everything about handling, suspension, the rider, brakes, sprockets and aids, all controls, and the views, sounds and displays. The other 70 are only kept:

- 40 slots for computer riders, and `skill`, `minutes`, `laps` for races against them
- `record`, `demo_backups`, `playback_mode`, `time_trial_abort`, `draw_ping`, `spy`, `message_lines`
- what steers the simulator's own drawing: `xres`, `yres`, `video_mode`, `use_shader`, `render_texture`, `texture_compress`, `reflections`, `reshade_delay`, `terrain_resync_rate`, `model_detail`, `model_texture_detail`, `billboard_optimize_lookahead` and the eight that begin with `ground_`

## Files

| File | Read | Written |
|---|---|---|
| `config`, setups | yes | yes |
| `.mxdemo` recordings | yes | yes |
| `.saf` archives, `.gz` files and files that only name another | yes | |
| `terrain.hf` with `terrain.png`, and the older kind with the heights inside | yes | |
| `tilemap`, `tileinfo` (grip, soft ground, wear, thrown dirt, tyre marks) | yes | |
| `decals`, `statues`, `billboards`, `flaggers`, `timing_gates`, `lighting`, `desc` | yes | |
| `.jm` models with bones and simpler versions, `.shp` shapes, `.seq` moving pictures | yes | |
| `.png`, `.jpg`, `.ppm`, `.tga`, `.bmp`, `.webp` pictures | yes | |
| `.braap`, `.soundtable`, `.sw` engine sounds, and those of the MXS Remastered pack | yes | |

`.scram` files are locked by their makers. They are left locked: gear and graphics that exist only that way show the stock look, and a track whose ground is locked says so in the list.

## The riding

The bike is a frame, bars, fork, swingarm, two wheels, a crank and a rider who moves up, down, forward and back, all joined and all pulling on each other. It goes 128 ticks a second like the simulator, each solved in eight parts.

It was written from the simulator's file formats, what its maker has explained in public, and measurements of recorded laps. A recording holds where the bike was 32 times a second, how its suspension stood, how its wheels turned and what the rider did. `examples/compare.rs` puts this bike where a recording has it, gives it the throttle, bars, foot and body the recording holds, and looks where both are a moment later. With the gas closed it also gets how the wheels turned, because a recording doesn't say how hard the brakes were on. Over 183 laps on 132 tracks with the 2018 Honda 450, this is the typical miss along its way and in lean:

| | after 1/8 s | after 1/4 s | after 1/2 s |
|---|---|---|---|
| In the air | 0.000 ft, 0.0° | 0.001 ft, 0.2° | 0.004 ft, 0.7° |
| Gas closed | 0.007 ft, 0.2° | 0.013 ft, 0.4° | 0.034 ft, 1.5° |
| On the gas, upright | 0.03 ft, 0.5° | 0.06 ft, 1.6° | 0.17 ft, 5.4° |
| On the gas, leaning | 0.02 ft, 0.6° | 0.05 ft, 2.0° | 0.18 ft, 9.7° |
| Foot out, in slow corners | 0.03 ft, 0.6° | 0.10 ft, 1.9° | 0.33 ft, 9.2° |
| Taking off | | 0.03 ft, 0.3° | 0.12 ft, 1.0° |
| Landing | | 0.04 ft, 1.1° | 0.07 ft, 2.4° |

A motorcycle balances, so a small difference in lean grows by itself, and nobody corrects it in this test as a rider would.

With nothing but the stick, held in the one place that fits best, the bars are 0.1° to 0.2° off after 1/8 s, and the lean 0.1° in the air and 0.4 to 0.6° on the gas.

### Measured

- Gravity is 32 ft/s², and the air does not slow the bike.
- Where the wheels, the steering head, the fork, the swingarm and its pivot are; how far each moves; the tyres' size.
- `steering_strength`, `leveling`, `roll_damping`, `steering_damping` and the rest of the handling settings, taken literally in pound-feet, radians and seconds.
- The pull of the 450s and the 250 four-stroke with the throttle open, from idle to the limiter, how they hold back with it closed, and their gears.
- Grip: `friction` as the track gives it, how a sliding tyre pushes and how its slide goes on over the ground, how soft ground holds it back.
- When a foot goes out, how fast it lifts the bike and how it walks a slow one round a corner.
- When a knock or the ground throws the rider off.
- The engine half of `stop_wheelies`.

### Not measured

These follow the settings, but how much each does is an estimate, or my reading of a short explanation:

- what a click of suspension adds. The springs and dampers were measured with one setup only
- half throttle: riders keep it open or closed, so the laps don't show it
- the pull of two-strokes and the 350
- `roll_limit_angle` and `roll_limit_factor` away from 40° and 5
- what `stability` sets the other settings to
- `arcade`, `auto_align`, `sticky_dab` when it is No, and the brake half of `stop_wheelies`
- how fast the ground wears. The laps only show that it is very little
- where the bike stands behind the starting gate and how long that takes to fall
- the eyes' place and the `first_person_` settings
- getting back on after a fall

### Known differences

- On the gas in slow corners, at 15 to 32 ft/s, this bike turns in about 0.7° too far in 1/8 s.
- Picked up from far over and at full gas from a standstill, it comes up more slowly than the simulator's, and after a second it points some 10° elsewhere.
- After a landing on the gas it is about 0.4 ft/s too fast.

## Not in it

Racing others, online or against the computer; playing back recordings, other than the lap you ride against; the scripts some tracks have (`frills.js`); their TV `cameras`; the lines for computer riders; reflections and `_norm`, `_spec` and `_tnorm` pictures; the look that graphics mods give the simulator.

## Working on it

```powershell
cargo test
```

Some tests also go through your own MX Simulator files if you have any: the config, and every setup, recording, model, moving picture and engine sound, and the gates and ground types of every track.

Three tools, run with `cargo run --example NAME --`, use the simulator's config and laps:

- `compare` makes the table above
- `lap` has an automatic rider follow recorded laps with the controls a player has
- `picture` saves a picture of a page of the menu or of a ride, without opening a window

The game began as the track viewer of [mx-track-builder](https://github.com/slayyyyer/mx-track-builder).

## Licence

MIT, see [LICENSE](LICENSE). The font is Archivo, under the [SIL Open Font License](fonts/OFL.txt).
