use super::*;
use winit::keyboard::NamedKey;

fn held(keys: &[&str]) -> Input {
    Input { keys: keys.iter().map(|k| k.to_string()).collect(), ..Default::default() }
}

#[test]
fn keys_are_called_what_the_config_calls_them() {
    let c = |s: &str| Key::Character(s.into());
    for (code, key, want) in [
        (KeyCode::KeyW, c("w"), "w"), (KeyCode::KeyW, c("W"), "w"), (KeyCode::Backslash, c("\\"), "\\"), (KeyCode::BracketLeft, c("["), "["), (KeyCode::Period, c("."), "."),
        (KeyCode::ShiftLeft, Key::Named(NamedKey::Shift), "left shift"), (KeyCode::ControlRight, Key::Named(NamedKey::Control), "right ctrl"), (KeyCode::Space, Key::Named(NamedKey::Space), "space"),
        (KeyCode::ArrowUp, Key::Named(NamedKey::ArrowUp), "up"), (KeyCode::Pause, Key::Named(NamedKey::Pause), "pause"), (KeyCode::F12, Key::Named(NamedKey::F12), "f12"),
        (KeyCode::Enter, Key::Named(NamedKey::Enter), "return"), (KeyCode::NumpadEnter, Key::Named(NamedKey::Enter), "enter"), (KeyCode::Numpad8, c("8"), "[8]"), (KeyCode::Numpad8, Key::Named(NamedKey::ArrowUp), "[8]"),
        (KeyCode::NumpadAdd, c("+"), "[+]"), (KeyCode::PageUp, Key::Named(NamedKey::PageUp), "page up"),
    ] {
        assert_eq!(name(code, &key).as_deref(), Some(want));
    }
    assert_eq!(name(KeyCode::Fn, &Key::Named(NamedKey::Fn)), None);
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
    let got = h.controls(&i);
    assert!((got.steer + 0.5).abs() < 1e-9 && got.throttle == 1.0 && got.lean == 1.0 && got.up && got.back && !got.down && got.front == 0.0, "{got:?}");
    assert!(!h.controls(&i).up, "one press shifts once");
    i.pads[0].buttons = 0;
    h.controls(&i);
    i.pads[0].buttons = 1 << 15;
    assert!(h.controls(&i).up);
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
