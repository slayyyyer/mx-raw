# MX Raw

A motocross game for Windows that rides the tracks, bikes, gear and setups you have for MX Simulator, with the controls you already use.

It needs MX Simulator installed in its usual place. It reads the simulator's files where they are, contains none of them, and never writes to the simulator's folders. MX Raw is not made or supported by the makers of MX Simulator.

## Screenshots

| Track and terrain | Cornering | Jump approach |
|---|---|---|
| ![Rider on a sandy track with grass and trees](docs/screenshots/track-and-terrain.png) | ![Rider leaning through a turn](docs/screenshots/cornering.png) | ![Rider approaching a jump](docs/screenshots/jump-approach.png) |

## Start

You need [Rust](https://rustup.rs) and [Godot 4.8](https://godotengine.org/download/archive/4.8-stable/), the standard version for Windows. Godot is only unpacked, into a folder `godot-4.8` inside this one or beside it. `MX_RAW_GODOT` can name its program anywhere else.

```powershell
cargo build --release
```

The first build takes some minutes. Then start `target\release\mx-raw.exe` and pick a track from the list, or go straight to one by its folder name:

```powershell
target\release\mx-raw.exe --track BakerHills
```

To make a portable zip and a Windows installer, run `.\pack.ps1` from PowerShell. The installer is built at `target\pack\MX-Raw-<version>-Setup.exe`; it installs for the current Windows user, adds a Start menu shortcut and an uninstaller, and leaves saved games and settings in `Saved Games\MX Raw`.

The program has to stay where it is, because it uses the `game` folder and Godot.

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
| `pause_key`, `step_key` | Stops the ride, and goes on one tick or replay frame at a time |
| `rewind_key` | Puts you back on the track beside where you are; in a replay, starts it again |
| `skip_key` | Back to the starting gate |
| `prev_key`, `next_key` | The setup before or after this one |
| `screenshot_key` | Saves a picture |

Tab cycles the follow, rider and broadcast camera views. Broadcast cuts between moving wide, side and low tracking shots while you ride or watch a replay.

## Where things are kept

The game's own folder is `Saved Games\MX Raw`; set `MX_RAW_HOME` to have it elsewhere. A folder `Rutline` there, as the game was called first, becomes this one at the next start. Settings, setups and fast laps use the simulator's formats. Replay and challenge records are game-owned:

- `config`: taken from the simulator on the first start, without your registration key. After that each game has its own. "Take the simulator's settings again" on the Setups page copies it anew.
- `setups\`: setups saved here. The list shows the simulator's as well.
- `<track>\fastlap.mxdemo`: your best lap. You ride against the faster of this one and the simulator's own.
- `screenshots\`
- `crashes\`: the last eight seconds before each of your last 60 falls, plus `last.ride`, the last five minutes of riding. The Replay Lab plays either one back, with a scrubber, camera toggle and control readout. This format is the game's own.
- `challenges\`: best clean lap, best lap-beating attempt and best three-lap consistency result, kept per track.

The Challenges page has a clean lap, a beat-the-lap run and a three-lap consistency goal. The Race page starts a three-lap gate race against the track's saved fastest-lap ghost. Bike contact affects your bike during the race; the recorded rival stays on its saved line. Race and challenge times begin when the gate drops.

## Settings

The riders are the game's own, a man and a woman, sculpted, sewn and painted in code (`src/figure.rs`, `src/hard.rs`, `src/cloth.rs`, `src/rig.rs`, `src/kit.rs`), and wear your number. On the "Bike and gear" page `rider_model` picks who rides, and `kit` the colours. `hair` is what shows below the helmet: a ponytail, loose hair, a braid or two, or none, with `hair_length` from 0 to 100 and `hair_colour`. It swings and blows about with how you ride (`src/hair.rs`), and is only for looks. `rider_model` also puts the simulator's rider on the bike, with the gear and helmet you have for it. Choosing simulator gear there does that by itself.

The bike is the game's own too (`src/machine.rs`, put together with the shapes in `src/build.rs`), with your number on its plates. It is built round the measured bike, so wheels, pegs, bars and seat are where the riding has them, and it is only for looks: `bike` still says which one you ride. Bare metal, castings, rubber and plastic each have their own surface (`game/shaders/bike.gdshaderinc`), wear at the edges, gather dust and mud, and take their light from the sky above and the colour of the ground below. `bike_colours` paints it like the gear or in colours of its own. `bike_model` puts the simulator's bike there instead, with your graphics and wheels; choosing those does that by itself.

Sewing the gear takes a while, so both riders are kept ready in `src/man.bin` and `src/woman.bin`. After a change to their shape, `cargo run --release --example sew` makes them anew; a test says when that is due.

How finely all is drawn is set on the "Graphics" page, and changes at once, even in the middle of a ride. `graphics` is Low, Medium, High or Custom. A preset stands for the resolution (`render_scale`), smooth edges (`antialiasing`), `shadows`, `soft_shade`, `glow`, `grass_amount`, `dirt_detail` and `dust`. Changing one of these makes it Custom, which is remembered while you look at a preset. On an RTX 3050 Ti laptop in full HD, a tree-lined track runs at about 145 pictures a second on Low, 75 on Medium and 55 on High. `vsync`, `fps_limit` and `full_screen` (F11) are there too and belong to no preset. What the presets stand for is in `src/config.rs`, and how it is drawn in `godot/src/quality.rs`.

Two more settings are this game's own. `motion_blur`, on the Graphics page, is how much the ground smears as it rushes past, from 0 to 100, and 40 to begin with. The other is `rider_help`, "Rider help" on the Rider aids page, from 0 to 100, and 20 to begin with. In the simulator the stick pushes the bars, and balancing the bike is up to you. The help has two halves. What keeps you from falling grows three times as fast as the rest, up to 80: straight bars, lean and nose before landing, a push back when the bike is about to tip too far, a hand on a slide that goes past some 35 degrees and would come all the way round, and bars that follow the lean, so that a bike held up in a corner also turns. So at 20 the bike is still loose and yours, and most falls are caught; `examples/person.rs` counts them with a made-up rider. The other half steers for you, and grows with the number. With more help the rider balances, leans as far as you point the stick, stands the bike up when you let go, and puts it back on the track when it is stuck. A berm lets it lean further than flat ground does. The rear wheel slides, and the rider steers into the slide and catches it before the rear comes round. A whip is thrown on the lip: with the stick over on the face for a tenth of a second or more, whether the bike leans yet or not, it begins to turn while the rear wheel is still on the lip and goes on over until it lies flat with the nose far round, as big as the jump leaves time for, and comes back before it lands or when the stick is let go. Half the stick is a small one, the body pulled back a bigger one, and the stick over only in the air a gentle one; brakes and gas move the nose, but not until the bike is over. The rider straightens it in the last half second or so, but only as far as it needs to land: up to about six degrees crooked is left to you. `steering_strength`, `leveling`, `roll_damping` and the other handling settings keep at least seven tenths of their say over the bars while the bike is upright, and less in a corner; suspension, brakes, engine and the rider's own springs always work in full. At 0 the bike is the measured one described below. It is only in the game's own `config`, never in a setup. In a corner, from 20 on, the rider also steers for the turn that belongs to the lean, and the stick lays the bike over at once; upright with the stick let go it stays loose, and slides stay yours. With the stick right over in a fast corner the rider also takes back up to four tenths of the gas, which would only carry the bike wide; half the stick leaves you all of it. A front brake pulled in a lean is only squeezed, so the front does not wash out, and a nose that swings out of the corner is brought back. Over a bump in a corner, while the front wheel is light, the bars stay where the lean needs them. The rear may step out about 11 degrees in a corner before the rider gathers it up, or as far as you like on the rear brake. Let go of the stick and it comes up without falling over to the other side. The view from behind turns with the corner.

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

`.scram` files are locked by their makers. They are left locked. Gear and graphics that exist only that way still show their own model if that is not locked, with an unlocked picture made for the same model or else in plain colours; without a model they show the stock look. The menu marks them. A track whose ground is locked says so in the list.

## The riding

The bike is a frame, bars, fork, swingarm, two wheels, a crank and a rider who moves up, down, forward and back, all joined and all pulling on each other. It goes 128 ticks a second like the simulator, each solved in eight parts.

It was written from the simulator's file formats, what its maker has explained in public, and measurements of recorded laps. A recording holds where the bike was 32 times a second, how its suspension stood, how its wheels turned and what the rider did. `examples/compare.rs` puts this bike where a recording has it, gives it the throttle, bars, foot and body the recording holds, and looks where both are a moment later. While the gas is closed it also gets how the wheels turned, because a recording doesn't say how hard the brakes were on. Over 166 laps on 128 tracks with the 2018 Honda 450, this is the typical miss along its way and in lean:

| | after 1/8 s | after 1/4 s | after 1/2 s |
|---|---|---|---|
| In the air | 0.000 ft, 0.0° | 0.001 ft, 0.2° | 0.003 ft, 0.7° |
| Gas closed | 0.005 ft, 0.2° | 0.01 ft, 0.4° | 0.02 ft, 1.3° |
| On the gas, upright | 0.02 ft, 0.4° | 0.04 ft, 1.4° | 0.11 ft, 4.5° |
| On the gas, leaning | 0.01 ft, 0.5° | 0.03 ft, 1.8° | 0.09 ft, 6.4° |
| Foot out, slower than 15 ft/s | 0.02 ft, 0.5° | 0.09 ft, 1.2° | 0.24 ft, 3.7° |
| Foot out, faster | 0.02 ft, 0.6° | 0.06 ft, 1.9° | 0.19 ft, 7.6° |
| Taking off | | 0.03 ft, 0.4° | 0.12 ft, 1.1° |
| Landing | | 0.04 ft, 1.1° | 0.05 ft, 2.3° |

A motorcycle balances, so a small difference in lean grows by itself, and nobody corrects it in this test as a rider would. A recording also holds only 32 moments a second, so the bike never starts exactly as it was: rides of this bike, recorded and compared with itself in the same way, show about half of the miss in lean after 1/4 s at 30 to 45 ft/s, and most of it when faster.

With nothing but the stick, held in the one place that fits best, the bars are 0.1° off after 1/8 s, and the lean 0.1° in the air and 0.4° to 0.5° on the gas.

### Measured

- Gravity is 32 ft/s², and the air does not slow the bike.
- Where the wheels, the steering head, the fork, the swingarm and its pivot are; how far each moves; the tyres' size.
- `steering_strength`, `leveling`, `roll_damping`, `steering_damping` and the rest of the handling settings, taken literally in pound-feet, radians and seconds.
- Which way the stick pushes the bars: the same at every speed, foot down or not. At a walk the bike therefore seems to steer the wrong way round, as it does in the simulator.
- The pull of the 450s and the 250 four-stroke with the throttle open, from idle to the limiter, how they hold back with it closed, and their gears.
- Grip: `friction` as the track gives it, how a sliding tyre pushes and how its slide goes on over the ground, how soft ground holds it back.
- How hard fork and shock push back over all of their travel, how fast they go in and come out, and where they end. Over 202 landings on the rear wheel the shock goes in as far as recorded to within 0.02 ft on average, however hard they are.
- What the suspension clicks add, from eleven setups on two bikes. Fifty more clicks add about an eighth to the fork's spring rate, a fifth to the shock's, and half to the damping. The shock's rebound clicks hardly change anything.
- How deep a tyre sinks into the dirt, by how much presses on it.
- When a foot goes out, and when and how hard it pushes: always at a walk, from there to 15 ft/s only while the bars are turned into the lean, and not at all when faster.
- What a spinning front wheel does to the bars when the bike rolls over. It turns a real bike's bars into the roll, which holds against the rider. The recorded bars do not do that, in the air or on the ground, so a full stick leans the bike over as fast at speed as when it is slow. In the air the recordings ask for somewhat more of this than on the ground; what is used here fits the ground.
- Which knocks and tumbles a rider sits out. Ridden on for a fifth of a second from the roughest moments of 202 laps, this game ends 31 of the 77 rides that ended there in the recording too, and 30 that went on.
- The engine half of `stop_wheelies`.
- Where a timing gate is: its point is the middle, it is ridden along its direction, and it reaches as far as its size to either side. 98 of 119 whole recorded laps go through every gate that way, and 16 through all but one.

### Not measured

These follow the settings, but how much each does is an estimate, or a reading of a short explanation:

- what `fork_oil_level_adjustment` does: here more oil makes the end of the fork's travel begin sooner
- the speed at which slow damping ends and fast damping begins
- half throttle: riders keep it open or closed, so the laps don't show it
- when `auto_shift` changes gear: nobody rode these laps with it. Here it goes up as soon as the next gear pulls harder
- the pull of two-strokes and the 350
- `roll_limit_angle` and `roll_limit_factor` away from 40° and 5
- what `stability` sets the other settings to
- `arcade`, `auto_align`, `sticky_dab` when it is No, and the brake half of `stop_wheelies`
- how fast the ground wears. The laps only show that it is very little
- where the bike stands behind the starting gate and how long that takes to fall
- the eyes' place and the `first_person_` settings
- getting back on after a fall: here it is on the lap beside where the bike lies, after two and a half seconds
- what missed timing gates cost. Here the first one in a lap is let go, each after it adds 5 seconds, and with the fifth the lap does not count
- how hard a knock throws the rider off. Up to 26 ft/s within a sixteenth of a second was ridden out, and no lap holds one over 28. Here it takes 45
- how hard a landing throws the rider off. All of 4,535 recorded ones were ridden out, the hardest at 51 ft/s into the ground, which is a fall of 40 ft onto the flat. Here it takes 65 ft/s within a sixteenth of a second, the way back up included

### Known differences

- A bike that goes down and is not up again after half a second ends the ride. In the recordings many riders get one up again later than that.
- In a corner, this bike stands up some 2° further in half a second when nobody corrects it.
- Set off at full gas from a standstill and far over, after a second it is some 13° off in lean and 3 ft/s slower.

## The picture

Godot draws it, with Direct3D 12. With Vulkan (`--rendering-driver vulkan`) the picture sometimes stops for good, because the graphics card never reports one as finished; it is not known why.

Some things are made here and are only seen, never felt: clods and pebbles close by (`soil.rs`), grass wherever the ground is painted green, and shorter and thinner where it is painted dry (`grass.rs`), dust behind the wheels, most over dry ground (`dust.rs`), clods from a spinning tyre (`roost.rs`, as many as `roost_density` says), motion blur that leaves you and your bike sharp (`blur.rs`), dirt that gathers on bike and rider until you go back to the start, wind in the leaves, damp dirt in ruts and hollows (`hollows` in `ground.rs`), people beside the track who shift and hop, and rounder shapes for a rider and bike of few triangles (`smooth.rs`). What comes between the camera and you is left out, and so are loose scraps beside a tree in its picture (`tidy` in `props.rs`). Shade is never darker than a twentieth or so of full sun.

## Not in it

Online racing, computer riders that choose their own lines, the scripts some tracks have (`frills.js`) and their TV camera files; reflections and `_norm`, `_spec` and `_tnorm` pictures; the look that graphics mods give the simulator.

## Working on it

```powershell
cargo test
```

Some tests also go through your own MX Simulator files if you have any: the config, and every setup, recording, model, moving picture and engine sound, and the gates and ground types of every track.

Where things are:

- `src`: the bike, the ground, the files, the sounds, the menu's pages. It knows nothing of Godot.
- `godot`: what joins that to Godot, as a library Godot loads.
- `game`: the Godot project, with the scene and the shaders.

The version is set once, in `Cargo.toml`. The menu shows it at the bottom left, and [CHANGELOG.md](CHANGELOG.md) says what each one brought. `pack.ps1` builds the game and packs it with Godot into one zip that runs wherever it is unpacked.

Three tools, run with `cargo run -p mx-raw --example NAME --`, use the simulator's config and laps:

- `compare` makes the table above
- `crash` rides your last falls again with the same controls on the same ground, and tells how each came about. A setting given to it shows whether that would have changed anything
- `lap` has an automatic rider follow recorded laps with the controls a player has

For measuring and for pictures, the game itself takes more after `--`:

```powershell
godot --path game -- BakerHills auto bench=10
```

`auto` rides by itself (`pace=60` at that many feet a second instead of 32), `bench=SECONDS` times it (with `try=graphics:Low;graphics:High,shadows:Off` one lot of settings after another), `check=SECONDS` prints where a ride at a fixed pace ends, `off=shadow,ssao,msaa,glow,grain,marks,props,soil,grass,round,dust,mud` leaves parts out, `eyes` is the rider's view, `ghost` keeps the lap to beat a little ahead, `page=NAME` opens a page of the menu, `shots=FOLDER at=1.5,6` saves pictures, and with `again=FILE,SECONDS` they are of a recorded ride from that second on. With `bench`, `check` or `shots` nothing is kept. `cargo run --release -p mx-raw-godot --example native -- BakerHills 60` is the same ride as `check=60` without Godot.

For Codex debugging tools that call these checks and inspect saved rides, see [the local debug MCP](devtools/mcp-debug/README.md).

The game began as the track viewer of [mx-track-builder](https://github.com/slayyyyer/mx-track-builder).

## Licence

MIT, see [LICENSE](LICENSE). The font is Archivo, under the [SIL Open Font License](fonts/OFL.txt).
