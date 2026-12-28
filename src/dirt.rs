//! What a track's ground is like: its `tileinfo` says how each kind grips, rolls, wears and flies, its `tilemap` which
//! kind lies where. The heights are kept here too, because wheels change them.
use glam::{DVec2, DVec3};

#[derive(Clone, Debug)]
pub struct Roost {
    pub texture: String,
    pub count: f64, // pieces a step
    pub dig: f64,
    pub slip_threshold: f64,
    pub slow_speed: f64, // of the wheel, radians a second, and how far the dirt follows it round at each
    pub fast_speed: f64,
    pub slow_angle: f64,
    pub fast_angle: f64,
    pub size: f64,
    pub grow: f64,
    pub drag: f64,
    pub vscale: f64,
    pub randomize: f64,
    pub colour: [f64; 4],
    pub fade: [f64; 4],
    pub splash: bool,
    pub pic: usize, // of the track's bits
}

#[derive(Clone, Debug)]
pub struct Mark {
    pub texture: String,
    pub size: f64,
    pub aspect: f64,
    pub spacing: f64,
    pub offset: f64,
    pub slip_threshold: f64, // below nothing: only when it slides less
    pub speed_threshold: f64,
    pub front: i32, // 1 only the front wheel, 0 only the rear, -1 both
    pub pic: usize,
}

#[derive(Clone, Debug)]
pub struct Kind {
    pub name: String,
    pub texture: String,
    pub friction: Vec<(f64, f64)>, // slip speed, how much of the load it can hold
    pub slip_function: i32,
    pub roll_resist: Vec<(f64, f64, f64)>, // speed, pounds that hold back a tyre pressed lightly and hard
    pub erode_depth: f64,
    pub erode_lower: f64,
    pub erode_upper: f64,
    pub erode_displacement: f64,
    pub erode_radius: f64,
    pub erode_inner_depth: f64,
    pub erode_inner_radius: f64,
    pub erode_min_slope: f64,
    pub erode_max_slope: f64,
    pub erode_off_speed: f64,
    pub erode_on_speed: f64,
    pub erode_slip_base_scale: f64,
    pub erode_slip_scale: f64,
    pub erode_slip_lower: f64,
    pub erode_slip_upper: f64,
    pub erode_downhill_scale: f64,
    pub erode_limit: Vec<(f64, f64, f64)>,
    pub erode_project_to_ground: f64,
    pub erode_front_scale: f64,
    pub erode_lateral_scale: f64,
    pub roost: Vec<Roost>,
    pub marks: Vec<Mark>,
}

impl Default for Kind {
    fn default() -> Kind {
        Kind {
            name: String::new(), texture: "dirt.ppm".into(), friction: vec![], slip_function: 0, roll_resist: vec![],
            erode_depth: 1.0, erode_lower: 50.0, erode_upper: 150.0, erode_displacement: 2.0, erode_radius: 4.0, erode_inner_depth: 0.125, erode_inner_radius: 2.0,
            erode_min_slope: -0.5, erode_max_slope: 0.5, erode_off_speed: 10.0, erode_on_speed: 15.0, erode_slip_base_scale: 1.0, erode_slip_scale: 1.5,
            erode_slip_lower: 0.0, erode_slip_upper: 5.0, erode_downhill_scale: 0.0, erode_limit: vec![(0.0, 1.0, 1.0), (1.0, 0.0, 0.0)],
            erode_project_to_ground: 1.0, erode_front_scale: 1.0, erode_lateral_scale: 1.0, roost: vec![], marks: vec![],
        }
    }
}

const HARD: f64 = 1200.0; // pounds that press a tyre hard

/// The value between the two nearest of some points in order, and that of the last one past either end.
fn between(points: &[(f64, f64)], x: f64) -> f64 {
    let k = points.partition_point(|p| p.0 <= x);
    match (k.checked_sub(1).map(|i| points[i]), points.get(k)) {
        (Some(a), Some(b)) => a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0),
        (Some(a), None) => a.1,
        (None, Some(b)) => b.1,
        _ => 0.0,
    }
}

impl Kind {
    /// How much of its load a tyre can hold sideways and along, sliding so fast. `signed` is the same speed, below
    /// nothing if it slides against the way it goes, as it does under power.
    pub fn grip(&self, slip: f64, signed: f64) -> f64 {
        if self.friction.is_empty() {
            return 1.0;
        }
        match self.slip_function {
            0 => {
                let k = self.friction.partition_point(|p| p.0 <= slip);
                match (k.checked_sub(1).map(|i| self.friction[i]), self.friction.get(k)) {
                    (Some(a), Some(b)) => a.1 + (b.1 - a.1) * (slip * slip - a.0 * a.0) / (b.0 * b.0 - a.0 * a.0),
                    (Some(a), None) => a.1,
                    (None, b) => b.map_or(1.0, |b| b.1),
                }
            }
            1 => between(&self.friction, slip),
            _ => between(&self.friction, signed),
        }
    }

    /// Pounds that hold back a wheel rolling so fast with so many pounds on it.
    pub fn roll(&self, speed: f64, load: f64) -> f64 {
        let r = &self.roll_resist;
        let k = r.partition_point(|p| p.0 <= speed);
        let (low, high) = match (k.checked_sub(1).map(|i| r[i]), r.get(k)) {
            (Some(a), Some(b)) => { let u = (speed - a.0) / (b.0 - a.0); (a.1 + (b.1 - a.1) * u, a.2 + (b.2 - a.2) * u) }
            (Some(a), None) => (a.1, a.2),
            (None, Some(b)) => (b.1, b.2),
            _ => return 50.0,
        };
        low + (high - low) * (load / HARD).clamp(0.0, 1.0)
    }
}

/// Every kind of ground in a `tileinfo`, in the order the tilemap counts them.
pub fn kinds(text: &str) -> Vec<Kind> {
    let (mut out, mut k, mut limits) = (Vec::new(), Kind::default(), false);
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let Some((&what, rest)) = words.split_first() else { continue };
        let n: Vec<f64> = rest.iter().filter_map(|w| w.parse().ok()).filter(|v: &f64| v.is_finite()).collect();
        let options = || rest.iter().filter_map(|w| w.split_once('='));
        let one = |to: &mut f64| if let Some(&v) = n.first() { *to = v };
        match what {
            "addtile" => {
                k.friction.sort_by(|a, b| a.0.total_cmp(&b.0));
                k.roll_resist.sort_by(|a, b| a.0.total_cmp(&b.0));
                k.erode_limit.sort_by(|a, b| a.0.total_cmp(&b.0));
                out.push(std::mem::take(&mut k));
                limits = false;
            }
            "name" => k.name = rest.join(" "),
            "texture" => k.texture = rest.first().map_or("", |t| t.trim_start_matches('@')).into(),
            "friction" if n.len() >= 2 => k.friction.push((n[1], n[0])),
            "slip_function" => k.slip_function = n.first().map_or(0, |&v| v as i32),
            "roll_resist" if !n.is_empty() => k.roll_resist.push((n.get(2).copied().unwrap_or(0.0), n[0], n.get(1).copied().unwrap_or(n[0]))),
            "erode_limit" if n.len() >= 3 => {
                if !std::mem::replace(&mut limits, true) {
                    k.erode_limit.clear();
                }
                k.erode_limit.push((n[0], n[1], n[2]));
            }
            "erode_depth" => one(&mut k.erode_depth),
            "erode_lower" => one(&mut k.erode_lower),
            "erode_upper" => one(&mut k.erode_upper),
            "erode_displacement" => one(&mut k.erode_displacement),
            "erode_radius" => one(&mut k.erode_radius),
            "erode_inner_depth" => one(&mut k.erode_inner_depth),
            "erode_inner_radius" => one(&mut k.erode_inner_radius),
            "erode_min_slope" => one(&mut k.erode_min_slope),
            "erode_max_slope" => one(&mut k.erode_max_slope),
            "erode_off_speed" => one(&mut k.erode_off_speed),
            "erode_on_speed" => one(&mut k.erode_on_speed),
            "erode_slip_base_scale" => one(&mut k.erode_slip_base_scale),
            "erode_slip_scale" => one(&mut k.erode_slip_scale),
            "erode_slip_lower" => one(&mut k.erode_slip_lower),
            "erode_slip_upper" => one(&mut k.erode_slip_upper),
            "erode_downhill_scale" => one(&mut k.erode_downhill_scale),
            "erode_project_to_ground" => one(&mut k.erode_project_to_ground),
            "erode_front_scale" => one(&mut k.erode_front_scale),
            "erode_lateral_scale" => one(&mut k.erode_lateral_scale),
            "roost" => {
                let mut r = Roost {
                    texture: "roost.png".into(), count: 10.0, dig: 1.0, slip_threshold: 4.0, slow_speed: 0.0, fast_speed: 64.0, slow_angle: 1.57, fast_angle: 0.196,
                    size: 0.25, grow: 4.0, drag: 0.5, vscale: 1.0, randomize: 15.0, colour: [255.0; 4], fade: [0.0, 0.0, 0.0, -256.0], splash: false, pic: 0,
                };
                for (key, v) in options() {
                    let x: f64 = v.parse().unwrap_or(0.0);
                    match key {
                        "texture" => r.texture = v.trim_start_matches('@').into(),
                        "count" => r.count = x,
                        "dig" => r.dig = x,
                        "slip_threshold" => r.slip_threshold = x,
                        "slow_speed" => r.slow_speed = x,
                        "fast_speed" => r.fast_speed = x,
                        "slow_angle" => r.slow_angle = x,
                        "fast_angle" => r.fast_angle = x,
                        "size" => r.size = x,
                        "grow" => r.grow = x,
                        "drag" => r.drag = x,
                        "vscale" => r.vscale = x,
                        "randomize" => r.randomize = x,
                        "splash" => r.splash = x != 0.0,
                        "r" | "g" | "b" | "a" => r.colour["rgba".find(key).unwrap()] = x,
                        _ => if let Some(i) = key.strip_prefix("fade_").and_then(|c| "rgba".find(c)) { r.fade[i] = x },
                    }
                }
                k.roost.push(r);
            }
            "treadmark" => {
                let mut m = Mark { texture: String::new(), size: 8.0, aspect: 0.5, spacing: 6.0, offset: 0.0, slip_threshold: 0.0, speed_threshold: 0.0, front: -1, pic: 0 };
                for (key, v) in options() {
                    let x: f64 = v.parse().unwrap_or(0.0);
                    match key {
                        "texture" => m.texture = v.trim_start_matches('@').into(),
                        "size" => m.size = x,
                        "aspect" => m.aspect = x,
                        "spacing" => m.spacing = x,
                        "offset" => m.offset = x,
                        "slip_threshold" => m.slip_threshold = x,
                        "speed_threshold" => m.speed_threshold = x,
                        "front" => m.front = x as i32,
                        _ => {}
                    }
                }
                k.marks.push(m);
            }
            _ => {}
        }
    }
    out
}

/// The ground the bike rides on.
/// One of the heights: which, how high, and how far it has gone down.
pub type Height = (u32, f32, f32);

pub struct Ground {
    pub h: Vec<f32>,
    pub n: usize,
    pub scale: f64,
    pub worn: Vec<f32>, // how far each height has gone down; empty until something digs
    pub undo: Vec<Height>, // as they were before each change, until someone takes them
    cells: Vec<u8>,
    side: usize, // cells across
    kinds: Vec<Kind>,
}

const WALL: f64 = 1.5; // feet up for each foot along from which on ground is a wall

/// The spot of a triangle nearest to a place.
fn nearest(p: DVec3, a: DVec3, b: DVec3, c: DVec3) -> DVec3 {
    let (ab, ac, bc) = (b - a, c - a, c - b);
    let n = ab.cross(ac);
    // over the triangle itself, or else over one of its sides
    let inside = |from: DVec3, side: DVec3| side.cross(p - from).dot(n) >= 0.0;
    if inside(a, ab) && inside(b, bc) && inside(c, -ac) {
        return p - n * ((p - a).dot(n) / n.length_squared());
    }
    let on = |from: DVec3, side: DVec3| from + side * ((p - from).dot(side) / side.length_squared()).clamp(0.0, 1.0);
    [on(a, ab), on(a, ac), on(b, bc)].into_iter().min_by(|x, y| x.distance_squared(p).total_cmp(&y.distance_squared(p))).unwrap()
}

/// A tyre against the ground for a moment.
pub struct Push {
    pub at: DVec2,
    pub force: DVec2, // on the ground, pounds
    pub load: f64,
    pub slip: f64,
    pub speed: f64,
    pub way: DVec2, // where the bike goes
    pub front: bool,
    pub time: f64, // seconds, times how much wear is wanted
}

const WEAR: f64 = 0.008; // feet a second under a hard-pressed tyre where a track asks for a depth of 1; recorded laps show no more

impl Ground {
    pub fn new(h: Vec<f32>, n: usize, scale: f64, cells: Vec<u8>, kinds: Vec<Kind>) -> Ground {
        let kinds = if kinds.is_empty() { vec![Kind::default()] } else { kinds };
        let side = cells.len().isqrt().max(1);
        Ground { h, n, scale, worn: vec![], undo: vec![], cells: if cells.is_empty() { vec![0] } else { cells }, side, kinds }
    }

    fn cell(&self, x: f64, z: f64) -> (usize, f64, f64) {
        let most = self.n as f64 - 1.000001;
        let (u, v) = ((x / self.scale).clamp(0.0, most), (z / self.scale).clamp(0.0, most));
        let (j, i) = (u as usize, v as usize);
        (i * self.n + j, u - j as f64, v - i as f64)
    }

    pub fn height(&self, x: f64, z: f64) -> f64 {
        let (k, u, v) = self.cell(x, z);
        let (a, b, c, d) = (self.h[k] as f64, self.h[k + 1] as f64, self.h[k + self.n] as f64, self.h[k + self.n + 1] as f64);
        (a + (b - a) * u) * (1.0 - v) + (c + (d - c) * u) * v
    }

    /// The highest ground within so many feet, and whether any of it is as steep as a wall.
    pub fn around(&self, x: f64, z: f64, far: f64) -> (f64, bool) {
        let to = |v: f64| ((v / self.scale).max(0.0) as usize).min(self.n - 2);
        let (left, first, most) = (to(x - far), to(z - far), (WALL * self.scale) as f32);
        let (mut top, mut wall) = (f32::MIN, false);
        for i in first..=to(z + far) + 1 {
            for j in left..=to(x + far) + 1 {
                let k = i * self.n + j;
                let h = self.h[k];
                top = top.max(h);
                wall |= j > left && (h - self.h[k - 1]).abs() > most || i > first && (h - self.h[k - self.n]).abs() > most;
            }
        }
        (top as f64, wall)
    }

    /// The way straight off the ground nearest to a place, and how far off it that is, up to so many feet; less than nothing
    /// inside it. This goes through all the ground near it, in triangles round the middle between four heights, so it holds
    /// beside walls too.
    pub fn off(&self, p: DVec3, far: f64) -> (DVec3, f64) {
        let to = |v: f64| ((v / self.scale).max(0.0) as usize).min(self.n - 2);
        let at = |i: usize, j: usize| DVec3::new(j as f64 * self.scale, self.h[i * self.n + j] as f64, i as f64 * self.scale);
        let mut best = (far * far, None);
        for i in to(p.z - far)..=to(p.z + far) {
            for j in to(p.x - far)..=to(p.x + far) {
                let (a, b, c, d) = (at(i, j), at(i, j + 1), at(i + 1, j), at(i + 1, j + 1));
                let m = (a + b + c + d) / 4.0;
                for q in [nearest(p, a, b, m), nearest(p, b, d, m), nearest(p, d, c, m), nearest(p, c, a, m)] {
                    let far = q.distance_squared(p);
                    if far < best.0 { best = (far, Some(q)); }
                }
            }
        }
        let (k, u, v) = self.cell(p.x, p.z);
        let (a, b, c, d) = (self.h[k] as f64, self.h[k + 1] as f64, self.h[k + self.n] as f64, self.h[k + self.n + 1] as f64);
        // on one side of the middle: its two heights, so far along it and so far in from it
        let on = |a: f64, b: f64, along: f64, other: f64, inward: f64| a + (b - a) * along + (other - (a + b) / 2.0) * inward;
        let high = match (v < u, v < 1.0 - u) {
            (true, true) => on(a, b, u, (c + d) / 2.0, v),
            (true, false) => on(b, d, v, (a + c) / 2.0, 1.0 - u),
            (false, false) => on(c, d, u, (a + b) / 2.0, 1.0 - v),
            (false, true) => on(a, c, v, (b + d) / 2.0, u),
        };
        let (side, long) = (if p.y < high { -1.0 } else { 1.0 }, best.0.sqrt());
        match best.1 {
            Some(q) => (((p - q) * side).try_normalize().unwrap_or_else(|| self.normal(p.x, p.z)), long * side),
            None => (DVec3::Y, far * side),
        }
    }

    /// Straight out of the ground.
    pub fn normal(&self, x: f64, z: f64) -> DVec3 {
        let (k, u, v) = self.cell(x, z);
        let (a, b, c, d) = (self.h[k] as f64, self.h[k + 1] as f64, self.h[k + self.n] as f64, self.h[k + self.n + 1] as f64);
        let gx = ((b - a) * (1.0 - v) + (d - c) * v) / self.scale;
        let gz = ((c - a) * (1.0 - u) + (d - b) * u) / self.scale;
        DVec3::new(-gx, 1.0, -gz).normalize()
    }

    pub fn kind(&self, x: f64, z: f64) -> &Kind {
        let world = (self.n - 1) as f64 * self.scale;
        let at = |v: f64| ((v / world * self.side as f64).max(0.0) as usize).min(self.side - 1);
        let c = self.cells[at(z) * self.side + at(x)] as usize;
        self.kinds.get(c).unwrap_or(&self.kinds[0])
    }

    /// Wears the ground under a tyre and leaves the dirt where it was pushed. Gives the part of the map that changed,
    /// from the first column and row to the last.
    pub fn dig(&mut self, p: &Push) -> Option<(usize, usize, usize, usize)> {
        let k = self.kind(p.at.x, p.at.y);
        let speed = ((p.speed - k.erode_off_speed) / (k.erode_on_speed - k.erode_off_speed).max(1e-6)).clamp(0.0, 1.0);
        let slide = ((p.slip - k.erode_slip_lower) / (k.erode_slip_upper - k.erode_slip_lower).max(1e-6)).clamp(0.0, 1.0);
        let along = p.way * p.force.dot(p.way);
        let mut force = along + (p.force - along) * k.erode_lateral_scale;
        let up = self.normal(p.at.x, p.at.y);
        let into = -(force.x * up.x + force.y * up.z).min(0.0); // uphill, against the slope
        force *= 1.0 - k.erode_project_to_ground * (into / force.length().max(1e-9)).clamp(0.0, 1.0);
        let force_now = force.length() * if p.front { k.erode_front_scale } else { 1.0 } * (k.erode_slip_base_scale + (k.erode_slip_scale - k.erode_slip_base_scale) * slide);
        let hard = ((force_now - k.erode_lower) / (k.erode_upper - k.erode_lower).max(1e-6)).clamp(0.0, 1.0) * speed;
        if hard <= 0.0 {
            return None;
        }
        let down = -(p.way.x * -up.x / up.y + p.way.y * -up.z / up.y); // how steeply it goes down that way
        let depth = WEAR * p.time * hard * k.erode_depth * (1.0 + k.erode_downhill_scale * down.max(0.0));
        let inner = WEAR * p.time * hard * k.erode_inner_depth;
        let (radius, small, lay) = (k.erode_radius.max(self.scale), k.erode_inner_radius.max(self.scale), force.normalize_or_zero() * k.erode_displacement * hard);
        let (steepest, limit) = (k.erode_max_slope.abs().max(k.erode_min_slope.abs()).max(0.05), [0, 1].map(|w| k.erode_limit.iter().map(|l| (l.0, if w == 0 { l.1 } else { l.2 })).collect::<Vec<_>>()));
        let (n, s) = (self.n, self.scale);
        if self.worn.is_empty() {
            self.worn = vec![0.0; self.h.len()];
        }
        let reach = radius + lay.length() + s;
        let lo = ((p.at - reach) / s).floor().max(DVec2::ZERO);
        let hi = ((p.at + reach) / s).ceil().min(DVec2::splat(n as f64 - 1.0));
        let (x0, z0, x1, z1) = (lo.x as usize, lo.y as usize, hi.x as usize, hi.y as usize);
        let round = |d: f64, r: f64| if d < r { let q = 1.0 - (d / r).powi(2); q * q } else { 0.0 };
        let at = |i: usize, j: usize| DVec2::new(j as f64, i as f64) * s;
        let (mut out, mut share) = (0.0, 0.0);
        let mut moved = Vec::new();
        for i in z0..=z1 {
            for j in x0..=x1 {
                let q = at(i, j);
                let (d, l) = (q.distance(p.at), q.distance(p.at + lay));
                let c = i * n + j;
                let worn = self.worn[c].max(0.0) as f64;
                let (a, b) = (between(&limit[0], worn), between(&limit[1], worn));
                let mut take = depth * a * round(d, radius) + inner * b * round(d, small);
                // no steeper than the track allows
                let sides = [(i > 0).then(|| c - n), (i + 1 < n).then(|| c + n), (j > 0).then(|| c - 1), (j + 1 < n).then(|| c + 1)];
                let lip = sides.into_iter().flatten().map(|k| self.h[k]).fold(f32::MIN, f32::max) as f64 - self.h[c] as f64;
                take *= (1.0 - lip.max(0.0) / (steepest * s)).clamp(0.0, 1.0);
                out += take;
                let put = round(l, radius);
                share += put;
                moved.push((c, take, put));
            }
        }
        if out <= 0.0 || share <= 0.0 {
            return None;
        }
        for (c, take, put) in moved {
            let by = put / share * out - take;
            self.undo.push((c as u32, self.h[c], self.worn[c]));
            self.h[c] = (self.h[c] as f64 + by) as f32;
            self.worn[c] = (self.worn[c] as f64 - by) as f32;
        }
        Some((x0, z0, x1, z1))
    }
}

#[cfg(test)]
#[path = "tests/dirt.rs"]
mod tests;
