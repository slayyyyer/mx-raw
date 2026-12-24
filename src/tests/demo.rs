use super::*;

/// A made-up ride: two blocks of records, as the simulator lays them out.
fn sample() -> Vec<u8> {
    let mut out = b"MX06 1 0 1000 1666\nSomeone\nyz125|@a.png\n7\nxxxx\n".to_vec();
    out.push(b'\n');
    out.extend(44u32.to_le_bytes());
    for (i, ticks) in [vec![100u32, 104, 108], vec![112, 116]].into_iter().enumerate() {
        out.extend(ticks.last().unwrap().to_le_bytes());
        out.extend([1, 0]);
        for t in &ticks {
            let mut r = [0u8; 43];
            r[..4].copy_from_slice(&t.to_le_bytes());
            r[4..7].copy_from_slice(&[0, 0, 16]); // 1048576 parts
            for (i, v) in [65535u16, 32768, 32768, 32768].into_iter().enumerate() {
                r[13 + 2 * i..15 + 2 * i].copy_from_slice(&v.to_le_bytes());
                r[30 + 2 * i..32 + 2 * i].copy_from_slice(&v.to_le_bytes());
            }
            r[21] = 255;
            (r[22], r[23]) = (255, 0);
            for (i, v) in [32768u16, 32768 + 4096, 32768 - 1024].into_iter().enumerate() {
                r[24 + 2 * i..26 + 2 * i].copy_from_slice(&v.to_le_bytes());
            }
            (r[38], r[39]) = (64, 128);
            r[40] = 15 << 4 | 8 | 2;
            r[41..43].copy_from_slice(&16000u16.to_le_bytes());
            out.extend(r);
            out.extend((t != ticks.last().unwrap()).then_some(0)); // between two, and four between blocks
        }
        out.extend(if i == 0 { &[9u8, 8, 7, 6][..] } else { &[] });
    }
    out
}

#[test]
fn a_ride_is_written_back_byte_for_byte() {
    let s = sample();
    let d = Demo::read(&s).unwrap();
    assert_eq!((d.records.len(), d.bike()), (5, "yz125"));
    assert_eq!(d.write(), s);
}

#[test]
fn a_record_says_where_everything_is() {
    let d = Demo::read(&sample()).unwrap();
    let s = d.records[1].state(4096.0);
    assert_eq!(s.time, 104.0 / 128.0);
    assert!((s.at.x - 1048576.0 / 10240.0 * 4096.0 / 1638.4).abs() < 1e-9);
    assert!((s.turn.w - 1.0).abs() < 1e-9);
    assert!((s.bars.to_degrees() - 45.0).abs() < 1e-9, "full left");
    assert_eq!((s.fork, s.shock), (1.0, 0.0), "how far each is pressed in");
    assert_eq!((s.rider.y, s.rider.z), (2.0, -0.5));
    assert_eq!((s.front, s.rear), (0.25, 0.5));
    assert_eq!((s.throttle, s.foot, s.gear, s.rpm), (1.0, true, Some(2), 8000.0));
}

#[test]
fn fork_and_shock_are_kept_in_127_steps() {
    // the lowest bit is no part of them: it is always set for the shock, and marks something else for the fork
    let mut r = Demo::read(&sample()).unwrap().records.swap_remove(0);
    for (byte, share) in [(255u8, 0.0), (254, 0.0), (129, 63.0 / 127.0), (128, 63.0 / 127.0), (1, 1.0), (0, 1.0)] {
        (r.0[22], r.0[23]) = (byte, byte);
        let s = r.state(4096.0);
        assert!((s.fork - share).abs() < 1e-9 && (s.shock - share).abs() < 1e-9, "{byte}: {} {}", s.fork, s.shock);
        let back = Record::of(&s, 4096.0);
        assert_eq!((back.0[22], back.0[23]), (byte | 1, byte & 254));
    }
}

#[test]
fn a_state_survives_being_recorded() {
    let mut s = Demo::read(&sample()).unwrap().records[0].state(4096.0);
    (s.at, s.time) = (glam::DVec3::new(812.3, 41.7, 1290.4), 12.5);
    s.turn = glam::DQuat::from_euler(glam::EulerRot::YXZ, 0.7, -0.3, 0.2);
    (s.bars, s.fork, s.shock, s.front, s.rear) = (-0.21, 0.37, 0.61, 0.3, 0.9);
    (s.rider, s.throttle, s.foot, s.gear, s.rpm) = (glam::DVec3::new(0.2, 2.4, 0.6), 0.6, false, None, 7432.0);
    let b = Record::of(&s, 4096.0).state(4096.0);
    assert!((b.at - s.at).length() < 1e-3 && b.turn.angle_between(s.turn) < 1e-3 && (b.rider - s.rider).length() < 1e-3);
    assert!((b.bars - s.bars).abs() < 0.004 && (b.fork - s.fork).abs() < 0.005 && (b.shock - s.shock).abs() < 0.005);
    assert!((b.front - s.front).abs() < 0.003 && (b.rear - s.rear).abs() < 0.003);
    assert_eq!((b.time, b.throttle, b.foot, b.gear, b.rpm), (12.5, 0.6, false, None, 7432.0));
}

#[test]
fn between_two_records_everything_moves_evenly() {
    let mut a = Demo::read(&sample()).unwrap().records[0].state(4096.0);
    a.front = 0.95;
    let mut b = a;
    (b.time, b.at.x, b.front) = (a.time + 0.03125, a.at.x + 2.0, 0.15);
    let m = a.toward(&b, 0.5);
    assert!((m.at.x - a.at.x - 1.0).abs() < 1e-9);
    assert!((m.front.rem_euclid(1.0) - 0.05).abs() < 1e-9, "a wheel rolls on past the top");
}

#[test]
fn what_is_not_a_ride_is_refused() {
    for b in [&b""[..], b"MX06 1 0 1000 1666\n", b"not\na\nride\nat\nall\n", b"MX06\n\n\n\n\n\n1234"] {
        assert!(Demo::read(b).is_none());
    }
}

#[test]
fn a_ride_cut_off_keeps_what_is_whole() {
    let s = sample();
    let d = Demo::read(&s[..s.len() - 30]).unwrap();
    assert_eq!(d.records.len(), 3);
    assert_eq!(d.write(), s[..s.len() - 30]);
}

#[test]
fn a_ride_made_here_is_laid_out_like_the_others() {
    let r = Demo::read(&sample()).unwrap().records;
    let all: Vec<Record> = (0..10).map(|i| { let mut s = r[0].state(4096.0); s.time = i as f64 / 32.0; Record::of(&s, 4096.0) }).collect();
    let mut d = Demo::new("yz125", all);
    let b = Demo::read(&d.write()).unwrap();
    assert_eq!((b.records.len(), b.bike(), b.write()), (10, "yz125", d.write()));
    d.sign("Track One", &["@rider_body-A.png", "@yz125-B.png", "@wheels.png", "@rider_head.png"].map(String::from), 71, "Some\none");
    let b = Demo::read(&d.write()).unwrap();
    assert!(d.write().starts_with(b"MX06 1 0 1000 1666\nTrack One\nyz125|@rider_body-A.png|@yz125-B.png|@wheels.png|@rider_head.png\n71\nSomeone\n\n"));
    assert_eq!((b.records.len(), b.bike(), b.write()), (10, "yz125", d.write()));
}

#[test]
fn every_recorded_lap_of_the_installed_simulator_is_read_and_written_back() {
    let Some((own, _)) = crate::files::installed() else { return };
    let mut all: Vec<_> = std::fs::read_dir(&own).unwrap().flatten().flat_map(|e| ["fastlap.mxdemo", "lastlap.mxdemo"].map(|n| e.path().join(n))).collect();
    all.extend(std::fs::read_dir(own.join("demos")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "mxdemo")));
    let all: Vec<_> = all.into_iter().filter(|p| p.is_file()).collect();
    let got: Vec<(bool, bool)> = all.par_iter().map(|p| {
        let b = std::fs::read(p).unwrap();
        Demo::read(&b).map_or((false, false), |d| (true, d.write() == b))
    }).collect();
    let (read, same) = (got.iter().filter(|g| g.0).count(), got.iter().filter(|g| g.1).count());
    println!("{} recorded rides, {read} read, {same} written back the same", all.len());
    assert!(read * 100 >= all.len() * 97 && same == read);
}
