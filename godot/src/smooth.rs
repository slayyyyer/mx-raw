//! Makes round what a model of few triangles means to be round. Every triangle becomes sixteen, and the new corners go
//! out to where the surface curves by its own directions. Sharp edges and flat faces stay as they are.
use glam::Vec3;
use rutline::jm::{Corner, Mesh};
use std::collections::HashMap;

type At = [u32; 3];

fn at(c: &Corner) -> At {
    c.at.map(|v| (v + 0.0).to_bits())
}

/// Which way the surface faces at each place, where it is not a sharp edge.
pub fn ways<'a>(all: impl Iterator<Item = &'a Corner>) -> HashMap<At, Option<Vec3>> {
    let mut out: HashMap<At, Vec<Vec3>> = HashMap::new();
    for c in all {
        out.entry(at(c)).or_default().push(Vec3::from(c.out).normalize_or_zero());
    }
    out.into_iter().map(|(k, v)| {
        let all = v.iter().sum::<Vec3>().normalize_or_zero();
        (k, v.iter().all(|n| n.dot(all) > 0.75).then_some(all))
    }).collect()
}

pub fn round(m: &mut Mesh, ways: &HashMap<At, Option<Vec3>>) {
    let mut way: Vec<Option<Vec3>> = m.corners.iter().map(|c| ways.get(&at(c)).copied().flatten()).collect();
    let bones = m.bones.len();
    for _ in 0..2 {
        let mut made: HashMap<(u32, u32), u32> = HashMap::new();
        let mut index = Vec::with_capacity(m.index.len() * 4);
        for t in m.index.clone().chunks_exact(3) {
            let mid: [u32; 3] = std::array::from_fn(|k| {
                let (i, j) = (t[k], t[(k + 1) % 3]);
                *made.entry((i.min(j), i.max(j))).or_insert_with(|| {
                    let (a, b) = (m.corners[i as usize], m.corners[j as usize]);
                    let (p, q) = (Vec3::from(a.at), Vec3::from(b.at));
                    let half = (p + q) / 2.0;
                    let (to, both) = match (way[i as usize], way[j as usize]) {
                        // between where the surfaces at either end would have it
                        (Some(n), Some(o)) => (half - (n * (half - p).dot(n) + o * (half - q).dot(o)) * 0.375, Some((n + o).normalize_or(n))),
                        _ => (half, None),
                    };
                    let out = (Vec3::from(a.out).normalize_or_zero() + Vec3::from(b.out).normalize_or_zero()).normalize_or(Vec3::from(a.out));
                    m.corners.push(Corner { at: to.into(), out: out.into(), uv: [(a.uv[0] + b.uv[0]) / 2.0, (a.uv[1] + b.uv[1]) / 2.0] });
                    for k in 0..bones {
                        m.weights.push((m.weights[i as usize * bones + k] + m.weights[j as usize * bones + k]) / 2.0);
                    }
                    way.push(both);
                    m.corners.len() as u32 - 1
                })
            });
            index.extend([t[0], mid[0], mid[2], mid[0], t[1], mid[1], mid[2], mid[1], t[2], mid[0], mid[1], mid[2]]);
        }
        m.index = index;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corner(at: [f32; 3], out: [f32; 3], u: f32) -> Corner {
        Corner { at, out, uv: [u, 0.0] }
    }

    /// An eight-sided ball whose corners are one foot from its middle; every triangle has corners of its own.
    fn ball() -> Mesh {
        let mut m = Mesh::default();
        for (x, y, z) in [(1.0, 1.0, 1.0), (1.0, 1.0, -1.0), (1.0, -1.0, 1.0), (1.0, -1.0, -1.0), (-1.0, 1.0, 1.0), (-1.0, 1.0, -1.0), (-1.0, -1.0, 1.0), (-1.0, -1.0, -1.0)] {
            for p in [[x, 0.0, 0.0], [0.0, y, 0.0], [0.0, 0.0, z]] {
                m.index.push(m.corners.len() as u32);
                m.corners.push(corner(p, p, m.corners.len() as f32));
            }
        }
        m
    }

    #[test]
    fn a_coarse_ball_becomes_round() {
        let mut m = ball();
        let w = ways(m.corners.iter());
        round(&mut m, &w);
        assert_eq!(m.index.len(), 8 * 16 * 3);
        let least = m.corners.iter().map(|c| Vec3::from(c.at).length()).fold(9.0, f32::min);
        assert!(least > 0.82, "{least}: its flat sides came as near as 0.58");
    }

    #[test]
    fn no_gaps_open_between_triangles() {
        let mut m = ball();
        let w = ways(m.corners.iter());
        round(&mut m, &w);
        let mut edges: HashMap<(At, At), i32> = HashMap::new();
        for t in m.index.chunks_exact(3) {
            for k in 0..3 {
                let (a, b) = (at(&m.corners[t[k] as usize]), at(&m.corners[t[(k + 1) % 3] as usize]));
                *edges.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
        assert!(edges.values().all(|n| *n == 2), "each edge has two sides");
    }

    #[test]
    fn a_sharp_edge_stays_straight() {
        // a roof: two flat sides that meet at a right angle
        let s = std::f32::consts::FRAC_1_SQRT_2;
        let (l, r) = ([-s, s, 0.0], [s, s, 0.0]);
        let mut m = Mesh { corners: vec![corner([0.0, 1.0, 0.0], l, 0.0), corner([0.0, 1.0, 4.0], l, 0.0), corner([-1.0, 0.0, 0.0], l, 0.0),
            corner([0.0, 1.0, 0.0], r, 0.0), corner([0.0, 1.0, 4.0], r, 0.0), corner([1.0, 0.0, 0.0], r, 0.0)], index: vec![0, 1, 2, 3, 5, 4], ..Default::default() };
        let w = ways(m.corners.iter());
        round(&mut m, &w);
        assert!(m.corners.iter().all(|c| (c.at[1] - (1.0 - c.at[0].abs())).abs() < 1e-5));
    }
}
