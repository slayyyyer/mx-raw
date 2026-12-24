use super::*;

#[test]
fn an_axis_goes_from_nothing_to_all_between_its_two_ends() {
    let b = Binding::parse("(-0.062500,-0.937500)XInputGamepad0 axis 0");
    let mut i = Input::default();
    for (at, want) in [(0.0, 0.0), (-0.0625, 0.0), (-0.5, 0.5), (-0.9375, 1.0), (-1.0, 1.0), (0.9, 0.0)] {
        i.pads[0].axes[0] = at;
        assert!((b.read(&i) - want).abs() < 1e-9, "{at}");
    }
}

#[test]
fn a_button_and_a_key_are_on_or_off() {
    let (b, k) = (Binding::parse("(k)XInputGamepad0 button 15"), Binding::parse("(k)left shift"));
    let mut i = Input::default();
    assert_eq!((b.read(&i), k.read(&i)), (0.0, 0.0));
    i.pads[0].buttons = 1 << 15;
    i.keys.insert("left shift".into());
    assert_eq!((b.read(&i), k.read(&i)), (1.0, 1.0));
    i.pads[0].buttons = 1 << 14;
    assert_eq!(b.read(&i), 0.0);
}

#[test]
fn every_binding_is_written_as_it_was_read() {
    for s in ["(0.062498,0.937471)XInputGamepad0 axis 5", "(k)XInputGamepad1 button 8", "(k)pause", "(k)\\", "(k)]", "(0.1,0.9)Logitech G29 axis 2", "", "junk"] {
        assert_eq!(Binding::parse(s).to_string(), s);
    }
    assert_eq!(Binding::parse("(0.1,0.9)Logitech G29 axis 2").read(&Input::default()), 0.0);
}

#[test]
fn what_the_player_presses_becomes_a_binding() {
    let (rest, mut now) = (Input::default(), Input::default());
    assert!(Binding::pressed(&rest, &now).is_none());
    now.pads[0].axes[5] = 0.8;
    assert_eq!(Binding::pressed(&rest, &now).unwrap().to_string(), "(0.062500,0.937500)XInputGamepad0 axis 5");
    now.pads[0].axes[5] = 0.0;
    now.pads[0].axes[1] = -0.9;
    assert_eq!(Binding::pressed(&rest, &now).unwrap().to_string(), "(-0.062500,-0.937500)XInputGamepad0 axis 1");
    now.pads[0].axes[1] = 0.0;
    now.pads[0].buttons = 1 << 12;
    assert_eq!(Binding::pressed(&rest, &now).unwrap().to_string(), "(k)XInputGamepad0 button 12");
    now.pads[0].buttons = 0;
    now.keys.insert("w".into());
    assert_eq!(Binding::pressed(&rest, &now).unwrap().to_string(), "(k)w");
}
