use super::*;

fn held(keys: &[&str]) -> Input {
    Input { keys: keys.iter().map(|k| k.to_string()).collect(), ..Default::default() }
}

#[test]
fn a_pad_reads_from_minus_one_to_one() {
    let g = |lx: i16, ly: i16, lt: u8, buttons: u16| XINPUT_GAMEPAD { wButtons: XINPUT_GAMEPAD_BUTTON_FLAGS(buttons), bLeftTrigger: lt, bRightTrigger: 255, sThumbLX: lx, sThumbLY: ly, sThumbRX: 0, sThumbRY: 0 };
    let p = pad(&g(-32768, 32767, 0, 0x8001));
    assert_eq!(p.axes, [-1.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
    assert_eq!(p.buttons, 1 << 15 | 1);
}

#[test]
fn the_config_says_what_does_what() {
    let c = Config::parse(b"throttle_key=(0.0625,0.9375)XInputGamepad0 axis 5\nleft_key=(-0.0625,-0.9375)XInputGamepad0 axis 0\nright_key=(0.0625,0.9375)XInputGamepad0 axis 0\n\
        lean_backward_key=(k)s\nupshift_key=(k)XInputGamepad0 button 15\nback_up_key=(k)b\n");
    let mut h = Hands::new(&c);
    let mut i = held(&["s", "b"]);
    i.pads[0] = Pad { axes: [-0.5, 0.0, 0.0, 0.0, 0.0, 1.0], buttons: 1 << 15 };
    let got = h.controls(&i, 0.01);
    assert!((got.steer + 0.5).abs() < 1e-9 && got.throttle == 1.0 && got.lean == 1.0 && got.up && got.back && !got.down && got.front == 0.0, "{got:?}");
    assert!(!h.controls(&i, 0.01).up, "one press shifts once");
    i.pads[0].buttons = 0;
    h.controls(&i, 0.01);
    i.pads[0].buttons = 1 << 15;
    assert!(h.controls(&i, 0.01).up);
}

#[test]
fn one_press_counts_once_for_each_thing_it_does() {
    let mut h = Hands::new(&Config::parse(b"pause_key=(k)p\n"));
    assert!(h.pressed("pause_key", &held(&["p"])));
    assert!(!h.pressed("pause_key", &held(&["p"])));
    assert!(!h.pressed("pause_key", &held(&[])));
    assert!(h.pressed("pause_key", &held(&["p"])));
    assert!(!h.pressed("step_key", &held(&["p"])));
}

#[test]
fn what_was_held_already_is_not_what_is_pressed_until_let_go() {
    let mut i = held(&["return"]);
    i.pads[0].buttons = 1 << 12;
    let mut w = Wait::new(&i);
    assert!(w.heard(&i).is_none());
    assert!(w.heard(&Input::default()).is_none());
    assert_eq!(w.heard(&i).unwrap().to_string(), "(k)XInputGamepad0 button 12");
}

#[test]
fn a_pad_moves_through_the_menu_like_the_arrow_keys() {
    use egui::Key::*;
    let mut t = Thumb::default();
    let pad = |buttons: u32, x: f64, y: f64| { let mut i = Input::default(); i.pads[1] = Pad { axes: [x, y, 0.0, 0.0, 0.0, 0.0], buttons }; i };
    assert_eq!(t.keys(&pad(0, 0.0, 0.0), 0.01), None);
    assert_eq!(t.keys(&pad(1 << 1, 0.0, 0.0), 0.01), Some(ArrowDown));
    let held: usize = (0..30).map(|_| t.keys(&pad(1 << 1, 0.0, 0.0), 0.01).iter().len()).sum();
    assert_eq!(held, 0, "it does not repeat at once");
    let held: usize = (0..100).map(|_| t.keys(&pad(1 << 1, 0.0, 0.0), 0.01).iter().len()).sum();
    assert!((8..=16).contains(&held), "but after a while: {held}");
    assert_eq!(t.keys(&pad(0, 0.0, 0.9), 0.01), Some(ArrowUp));
    assert_eq!(t.keys(&pad(0, -0.9, 0.1), 0.01), Some(ArrowLeft));
    assert_eq!(t.keys(&pad(1 << 12, 0.0, 0.0), 0.01), Some(Enter));
    assert_eq!((0..200).map(|_| t.keys(&pad(1 << 12, 0.0, 0.0), 0.01).iter().len()).sum::<usize>(), 0, "a button never repeats");
    assert_eq!(t.keys(&pad(1 << 13, 0.0, 0.0), 0.01), Some(Escape));
}

#[test]
fn a_pad_that_lies_on_its_stick_leaves_the_menu_alone() {
    // one did, and walked down to Quit before anyone had touched it
    use egui::Key::*;
    let mut t = Thumb::default();
    let pad = |y: f64| { let mut i = Input::default(); i.pads[0] = Pad { axes: [0.0, y, 0.0, 0.0, 0.0, 0.0], buttons: 0 }; i };
    let down = |t: &mut Thumb| (0..500).map(|_| t.keys(&pad(-1.0), 0.01).iter().len()).sum::<usize>();
    assert_eq!(down(&mut t), 0, "from the start on");
    t.keys(&pad(0.0), 0.01);
    assert_eq!(t.keys(&pad(-1.0), 0.01), Some(ArrowDown), "let go once, it counts");
    t.waits();
    assert_eq!(down(&mut t), 0, "nor when the menu opens with the stick held");
}

/// The brake as it comes out, for each hundredth of a second, of a trigger that is where `raw` says, with that much gas.
fn braked(seconds: f64, raw: impl Fn(f64) -> f64, gas: f64) -> Vec<f64> {
    let mut t = Trigger::default();
    (0..(seconds * 100.0) as usize).map(|k| t.read(raw(k as f64 / 100.0), gas, 0.01)).collect()
}

#[test]
fn a_trigger_that_does_not_spring_back_stops_braking() {
    // a rider's front brake stayed at 0.64 for twenty seconds on full gas, flickering by one step of its sensor
    let flicker = |t: f64| 0.64 + if (t * 100.0) as usize % 3 == 0 { 0.0045 } else { 0.0 };
    let out = braked(3.0, flicker, 1.0);
    assert!(out[20] > 0.6, "a brake is a brake at first: {}", out[20]);
    assert!(out[80..].iter().all(|b| *b == 0.0), "but not after half a second: {:?}", &out[80..90]);
    // pulled again it brakes, all the way, and is let go of when it is back where it sticks, there or a little lower
    let out = braked(4.0, |t| if t < 2.0 { flicker(t) } else if t < 3.0 { 1.0 } else { 0.57 }, 1.0);
    assert!(out[250] > 0.99 && out[350] == 0.0, "{} {}", out[250], out[350]);
    // and once it has sprung back it is a brake like any other
    let out = braked(4.0, |t| if t < 2.0 { flicker(t) } else if t < 3.0 { 0.0 } else { 0.5 }, 0.0);
    assert_eq!(out[350], 0.5);
}

#[test]
fn a_brake_the_rider_holds_goes_on_braking() {
    let steady = |_: f64| 0.6;
    assert!(braked(3.0, steady, 0.0).iter().all(|b| *b == 0.6), "held still into a corner with the gas shut");
    assert!(braked(3.0, |_| 1.0, 1.0).iter().all(|b| *b == 1.0), "pulled all the way at the gate");
    assert!(braked(3.0, |t| 0.5 + 0.1 * (t * 8.0).sin(), 1.0).iter().all(|b| *b >= 0.4), "a finger that moves");
}

#[test]
fn a_trigger_known_to_stick_is_let_go_of_at_once() {
    // it stuck in four corners of one ride, and braked for half a second on full gas each time: the rear came round
    let mut t = Trigger::default();
    let mut braked = |seconds: f64, raw: f64, gas: f64| (0..(seconds * 100.0) as usize).filter(|_| t.read(raw, gas, 0.01) > 0.0).count();
    let first = braked(1.0, 0.6, 1.0);
    assert!((17..35).contains(&first), "longer than any finger held one still, 0.16 seconds, but no more than that needs: {first}");
    braked(0.5, 0.0, 1.0);
    // pulled into the next corner it brakes for as long as the gas is shut, and sticks somewhere else
    assert_eq!(braked(0.3, 0.9, 0.0) + braked(0.5, 0.45, 0.0), 80);
    assert_eq!(braked(1.0, 0.45, 1.0), 0, "it has not moved for half a second, and now the gas is open");
    braked(0.5, 0.0, 1.0);
    let again = braked(1.0, 0.7, 1.0);
    assert!((17..24).contains(&again), "one that comes to rest on the gas: {again}");
}
