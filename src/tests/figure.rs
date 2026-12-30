use super::*;
use crate::pose::{GRIP, PEG, UPPER};
use crate::rig::{rest_pose, SEAT};

fn of(who: Who, s: Stuff) -> &'static Piece {
    figure(who).iter().find(|p| p.stuff == s).unwrap()
}

#[test]
fn every_piece_is_whole_and_not_too_heavy() {
    for who in [Who::Man, Who::Woman] {
        let mut all = 0;
        for p in figure(who) {
            assert!(p.points.len() > 300, "{:?} has {} points", p.stuff, p.points.len());
            let mut edges = std::collections::HashMap::new();
            for t in p.index.chunks_exact(3) {
                for k in 0..3 {
                    // what has a sharp edge has more than one point at the same place
                    let [a, b] = [t[k], t[(k + 1) % 3]].map(|k| (p.points[k as usize].at * 5000.0).round().as_ivec3().to_array());
                    if a == b { continue; }
                    *edges.entry((a.min(b), a.max(b))).or_insert(0) += if a < b { 1 } else { -1 };
                }
            }
            let open = edges.iter().find(|e| *e.1 != 0).map(|e| (e.0.0.map(|v| v as f32 / 5000.0), *e.1));
            assert!(open.is_none(), "{:?} has a hole at {:?}", p.stuff, open.unwrap());
            all += p.index.len() / 3;
            println!("{:?} {} triangles", p.stuff, p.index.len() / 3);
        }
        assert!((40_000..280_000).contains(&all), "{all} triangles");
    }
}

#[test]
fn every_point_faces_out_and_is_held_by_its_bones() {
    for who in [Who::Man, Who::Woman] {
        for p in figure(who) {
            for q in &p.points {
                assert!(q.at.is_finite() && (q.out.length() - 1.0).abs() < 1e-3 && (0.0..=1.0).contains(&q.open));
                assert!((q.shares.iter().sum::<f32>() - 1.0).abs() < 1e-4 && q.shares.iter().all(|s| *s >= 0.0), "{:?} {:?}", p.stuff, q.shares);
                assert!(q.panels.iter().chain(&q.print).all(|v| v.is_finite()));
            }
            // the triangles go round the way their points face
            let wrong = p.index.chunks_exact(3).filter(|t| {
                let [a, b, c] = [0, 1, 2].map(|k| &p.points[t[k] as usize]);
                (b.at - a.at).cross(c.at - a.at).dot(a.out + b.out + c.out) < 0.0
            }).count();
            assert!(wrong * 25 < p.index.len() / 3, "{:?}: {wrong} of {} face in", p.stuff, p.index.len() / 3);
        }
    }
}

#[test]
fn a_bone_of_one_side_never_holds_the_other() {
    for who in [Who::Man, Who::Woman] {
        for p in figure(who) {
            for q in &p.points {
                for (b, s) in q.bones.iter().zip(q.shares).filter(|(b, _)| **b as usize >= ARM) {
                    let right = (*b as usize - ARM) % 2 == 1;
                    // the seam in the middle may lie a hair to either side
                    assert!(s < 0.02 || q.at.x.abs() < 0.005 || (q.at.x > 0.0) == right, "{:?} {} {b}", p.stuff, q.at);
                }
            }
        }
    }
}

#[test]
fn the_fingers_go_round_the_grips_and_the_soles_are_on_the_pegs() {
    for who in [Who::Man, Who::Woman] {
        let p = rest_pose();
        let grip = p.parts[UPPER].transform_point3(GRIP).as_vec3();
        let near = |s: Stuff, to: Vec3| of(who, s).points.iter().map(|q| q.at.distance(to)).fold(9.0, f32::min);
        assert!((0.03..0.1).contains(&near(Stuff::Gloves, grip)), "{}", near(Stuff::Gloves, grip));
        // some of the hand is on every side of it
        for way in [Vec3::Y, Vec3::NEG_Y, Vec3::NEG_Z] {
            assert!(of(who, Stuff::Gloves).points.iter().any(|q| (q.at - grip).length() < 0.25 && (q.at - grip).dot(way) > 0.08), "{way}");
        }
        let peg = PEG.as_vec3();
        let low = of(who, Stuff::Boots).points.iter().filter(|q| q.at.x > 0.0 && (q.at - peg).with_y(0.0).length() < 0.1).map(|q| q.at.y).fold(9.0, f32::min);
        assert!((low - peg.y).abs() < 0.05, "{low} on {}", peg.y);
    }
}

#[test]
fn prints_can_be_read_from_outside() {
    for who in [Who::Man, Who::Woman] {
        // from in front of the rider their right hand is on the left, and from behind it is on the right
        let j = of(who, Stuff::Jersey);
        let some = |front: bool| j.points.iter().filter(move |q| (q.face > 0.5) == front && q.face.abs() > 0.5 && q.at.x.abs() < 0.45 && q.print.iter().all(|v| (0.0..1.0).contains(v)));
        assert!(some(true).count() > 0 && some(false).count() > 0);
        // square feet of cloth that is printed on
        let area = |front: bool| j.index.chunks_exact(3).map(|t| [0, 1, 2].map(|k| &j.points[t[k] as usize]))
            .filter(|t| t.iter().all(|q| (q.face > 0.0) == front && q.face.abs() > 0.15 && q.at.x.abs() < 0.45 && q.print.iter().all(|v| (0.0..1.0).contains(v))))
            .map(|[a, b, c]| (b.at - a.at).cross(c.at - a.at).length() / 2.0).sum::<f32>();
        assert!((0.11..0.17).contains(&area(true)) && (0.6..0.8).contains(&area(false)), "{} in front, {} behind", area(true), area(false));
        assert!(some(true).filter(|q| q.at.x.abs() > 0.1).all(|q| (q.print[0] < 0.5) == (q.at.x > 0.0)));
        assert!(some(false).filter(|q| q.at.x.abs() > 0.1).all(|q| (q.print[0] > 0.5) == (q.at.x > 0.0)));
    }
}

#[test]
fn no_print_is_a_mirror_image_or_smeared() {
    for who in [Who::Man, Who::Woman] {
        for s in [Stuff::Jersey, Stuff::Pants] {
            let g = of(who, s);
            for side in [-1.0, 1.0] {
                let (mut right, mut wrong, mut all, mut smeared) = (0.0, 0.0, 0.0, 0.0);
                for t in g.index.chunks_exact(3) {
                    let [a, b, c] = [0, 1, 2].map(|k| &g.points[t[k] as usize]);
                    if ![a, b, c].iter().all(|q| q.at.x * side > 0.0 && q.face.abs() > 0.15) { continue; } // nothing is printed on the flanks
                    // how much of a triangle has letters on it, and whether they are pulled far apart there
                    let across = |k: usize| { let u = [a, b, c].map(|q| q.print[k]); u.into_iter().fold(f32::MIN, f32::max) - u.into_iter().fold(f32::MAX, f32::min) };
                    let inked = (0..210).map(|n| { let row = (((8 * n + 1) as f32).sqrt() as usize - 1) / 2; (row, n - row * (row + 1) / 2) }).filter(|&(row, k)| {
                        let (x, y) = ((row - k) as f32 / 19.0, k as f32 / 19.0);
                        let at = |k: usize| a.print[k] * (1.0 - x - y) + b.print[k] * x + c.print[k] * y;
                        (0.07..0.93).contains(&at(0)) && (0.25..0.75).contains(&at(1))
                    }).count() as f32 / 210.0;
                    let area = inked * (b.at - a.at).cross(c.at - a.at).length() / 2.0;
                    all += area;
                    if across(0) > 0.6 || across(1) > 0.9 { smeared += area; }
                    if ![a, b, c].iter().all(|q| q.print.iter().all(|v| (0.0..1.0).contains(v))) { continue; }
                    let (p, q) = ([b.print[0] - a.print[0], b.print[1] - a.print[1]], [c.print[0] - a.print[0], c.print[1] - a.print[1]]);
                    // to the right across what is up on it is out of the cloth
                    let turn = -(p[0] * q[1] - p[1] * q[0]) * (b.at - a.at).cross(c.at - a.at).dot(a.out);
                    if turn > 0.0 { right += turn } else { wrong -= turn }
                }
                assert!(s == Stuff::Pants || smeared < 0.001 * all, "{who:?} {side}: {smeared} of {all} smeared");
                assert!(right > 0.0 && wrong < 0.03 * right, "{who:?} {s:?} {side}: {right} right, {wrong} wrong");
            }
        }
    }
}

#[test]
fn the_line_across_the_chest_is_not_on_the_arms() {
    for who in [Who::Man, Who::Woman] {
        assert!(of(who, Stuff::Jersey).points.iter().filter(|q| q.at.x.abs() > 0.95).all(|q| q.panels[3] < -0.1), "{who:?}");
    }
}

#[test]
fn it_has_the_size_of_a_grown_rider() {
    for who in [Who::Man, Who::Woman] {
        let long = |s: Stuff, way: Vec3| { let d = of(who, s).points.iter().filter(|q| q.at.x > 0.0 || HELMET.contains(&s)).map(|q| q.at.dot(way)); d.clone().fold(f32::MIN, f32::max) - d.fold(f32::MAX, f32::min) };
        assert!((0.95..1.12).contains(&long(Stuff::Boots, Vec3::Z)), "a boot is {:.2} long", long(Stuff::Boots, Vec3::Z));
        assert!((0.7..0.9).contains(&long(Stuff::Shell, Vec3::X)) && (1.1..1.4).contains(&long(Stuff::Shell, Vec3::Z)), "{} {}", long(Stuff::Shell, Vec3::X), long(Stuff::Shell, Vec3::Z));
        let least = of(who, Stuff::Pants).points.iter().filter(|q| q.at.x.abs() < 0.3 && q.at.z > 0.4).map(|q| q.at.y).fold(9.0, f32::min);
        assert!(least > SEAT as f32 - 0.6, "it would sink into the seat: {least}");
    }
}

#[test]
fn what_is_kept_was_made_from_what_is_here() {
    for made in MADE {
        assert_eq!(unpack(made).expect("a figure").0, stamp(), "run: cargo run --release --example sew");
    }
}

#[test]
fn a_figure_comes_back_as_it_was_packed() {
    let (_, back) = unpack(&pack(figure(Who::Man))).unwrap();
    for (a, b) in figure(Who::Man).iter().zip(&back) {
        assert!(a.stuff == b.stuff && a.index == b.index && a.points.len() == b.points.len());
        assert!(a.points.iter().zip(&b.points).all(|(a, b)| a.at.distance(b.at) < 1e-3 && a.bones == b.bones && (a.panels[0] - b.panels[0]).abs() < 1e-3));
    }
    assert!(unpack(b"nothing").is_none() && unpack(&MADE[0][..9000]).is_none());
}

#[test]
fn she_has_a_figure_of_her_own() {
    // how wide each is at a place of the back, and how far the chest stands out ahead of it
    let wide = |who: Who, bone: usize, s: Stuff| {
        let b = rest(who)[bone].inverse();
        of(who, s).points.iter().map(|q| b.transform_point3(q.at.as_dvec3())).filter(|p| p.y.abs() < 0.06 && p.x.abs() < 0.62).map(|p| p.x.abs()).fold(0.0, f64::max)
    };
    let (waist, hips) = ([Who::Man, Who::Woman].map(|w| wide(w, WAIST, Stuff::Pants).min(wide(w, WAIST, Stuff::Jersey))), [Who::Man, Who::Woman].map(|w| wide(w, HIPS, Stuff::Pants)));
    assert!(waist[1] / hips[1] < 0.85 && waist[1] / hips[1] < waist[0] / hips[0] - 0.08, "waist {waist:.2?}, hips {hips:.2?}");
    let ahead = |who: Who, x: f64| {
        let b = rest(who)[CHEST].inverse();
        of(who, Stuff::Jersey).points.iter().map(|q| b.transform_point3(q.at.as_dvec3())).filter(|p| (p.x - x).abs() < 0.03 && p.y.abs() < 0.2).map(|p| -p.z).fold(0.0, f64::max)
    };
    let out = |who: Who| ahead(who, 0.16) - ahead(who, 0.0);
    assert!(out(Who::Woman) > out(Who::Man) + 0.02, "{:.3} and {:.3}", out(Who::Woman), out(Who::Man));
    assert!(rest(Who::Woman)[ARM + 1].translation.x < rest(Who::Man)[ARM + 1].translation.x - 0.05, "narrower shoulders");
}

#[test]
fn no_cloth_is_crumpled_into_a_knot() {
    // on arms and legs a fold may be deep, but the cloth does not turn back on itself. At the waist it has a rim, which does.
    for who in [Who::Man, Who::Woman] {
        for s in [Stuff::Jersey, Stuff::Pants] {
            let g = of(who, s);
            let at: Vec<Vec3> = g.points.iter().map(|p| p.at).collect();
            let level = crate::cloth::faces(&crate::cloth::soften(&at, &g.index, 14, 0.7), &g.index);
            let (mut back, mut all, mut worst) = (0.0, 0.0, (0.0f32, Vec3::ZERO));
            for t in g.index.chunks_exact(3) {
                let [a, b, c] = [0, 1, 2].map(|k| at[t[k] as usize]);
                let way = (b - a).cross(c - a) / 2.0;
                let along = way.normalize_or_zero().dot((level[t[0] as usize] + level[t[1] as usize] + level[t[2] as usize]).normalize_or_zero());
                if a.x.abs() < 0.4 { continue; }
                all += way.length();
                if along < 0.1 { back += way.length(); if along < worst.0 { worst = (along, a); } }
            }
            assert!(back < 0.0004 * all, "{who:?} {s:?}: {:.3} % turned back, worst at {:?}", back / all * 100.0, worst.1);
        }
    }
}

#[test]
fn every_hard_part_is_closed() {
    let own = Body::new(Who::Man);
    for stuff in [Stuff::Boots, Stuff::Gloves] {
        let b = hard::parts(&own, stuff);
        assert!(b.smalls.len() > 20, "{:?} has {}", stuff, b.smalls.len());
        for (k, part) in b.smalls.iter().enumerate() {
            let mut edges = std::collections::HashMap::new();
            for t in b.index[part.clone()].chunks_exact(3) {
                for k in 0..3 {
                    let [a, b] = [t[k], t[(k + 1) % 3]].map(|k| (b.points[k as usize].at * 20000.0).round().as_ivec3().to_array());
                    if a == b { continue; }
                    *edges.entry((a.min(b), a.max(b))).or_insert(0) += if a < b { 1 } else { -1 };
                }
            }
            let open: Vec<_> = edges.iter().filter(|e| *e.1 != 0).map(|e| (e.0.0.map(|v| v as f32 / 20000.0), e.0.1.map(|v| v as f32 / 20000.0), *e.1)).collect();
            assert!(open.is_empty(), "{stuff:?} part {k} of {} triangles: {} open edges, {:?}", part.len() / 3, open.len(), &open[..open.len().min(4)]);
        }
    }
}

#[test]
fn nothing_on_a_boot_is_stretched() {
    let own = Body::new(Who::Man);
    let foot = own.at[FOOT + 1].inverse();
    let b = hard::parts(&own, Stuff::Boots);
    for part in &b.smalls {
        for t in b.index[part.clone()].chunks_exact(3) {
            let at = [0, 1, 2].map(|k| b.points[t[k] as usize].at);
            // the sole is flat, so its triangles go from one side to the other
            if foot.transform_point3((at[0] * Vec3::new(at[0].x.signum(), 1.0, 1.0)).as_dvec3()).y < -0.23 { continue; }
            let long = at[0].distance(at[1]).max(at[1].distance(at[2])).max(at[2].distance(at[0]));
            assert!(long < 0.16, "{long} at {}", at[0]);
        }
    }
}
