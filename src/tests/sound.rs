use super::*;
use crate::noise::Table;

/// An engine whose one loop is a plain wave, once a cycle.
fn engine() -> Engine {
    let wave: Vec<u8> = (0..4000).flat_map(|k| (((k as f64 / 4000.0 * std::f64::consts::TAU).sin() * 32000.0) as i16).to_le_bytes()).collect();
    Engine::new(Table::read(b"SOUNDTABLE 1 1 6000 0.5 -1 1 @a.sw", &|_| Some(wave.clone())).unwrap())
}

fn mix() -> Mix {
    let mut m = Mix::default();
    m.engines = [Some(engine()), None];
    m
}

fn loudest(v: &[f32]) -> f32 {
    v.iter().fold(0.0, |a, b| a.max(b.abs()))
}

#[test]
fn it_is_silent_until_an_engine_runs() {
    let mut out = [1.0; 2000];
    Mix::default().fill(&Heard { voices: [Voice { rpm: 6000.0, gas: 1.0, loud: 1.0 }; 2] }, &mut out);
    assert_eq!(loudest(&out), 0.0);
    mix().fill(&Heard::default(), &mut out);
    assert_eq!(loudest(&out), 0.0);
}

#[test]
fn both_ears_hear_it_as_loud_as_asked() {
    let (mut m, mut out) = (mix(), vec![0.0; 48000]);
    let heard = |loud: f64| Heard { voices: [Voice { rpm: 6000.0, gas: 1.0, loud }, Voice::default()] };
    m.fill(&heard(1.0), &mut out);
    let full = loudest(&out[24000..]);
    assert!(full > 0.2 && full <= 1.0 && out.chunks(2).all(|p| p[0] == p[1]));
    m.fill(&heard(0.5), &mut out);
    assert!((loudest(&out[24000..]) / full - 0.5).abs() < 0.02);
}

#[test]
fn no_change_is_heard_as_a_click() {
    let (mut m, mut all) = (mix(), Vec::new());
    for k in 0..40 {
        let mut out = vec![0.0; 960];
        let on = k / 4 % 2 == 0;
        m.fill(&Heard { voices: [Voice { rpm: if on { 3000.0 } else { 9000.0 }, gas: 0.0, loud: if on { 1.0 } else { 0.0 } }, Voice::default()] }, &mut out);
        all.extend(out);
    }
    // the wave itself, at 9000 turns a minute, changes by 75 * tau / 48000 of its height from one sample to the next
    let step = all.chunks(2).map(|p| p[0]).collect::<Vec<_>>().windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    assert!(step < loudest(&all) * 0.013, "{step} of {}", loudest(&all));
}
