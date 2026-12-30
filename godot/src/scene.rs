//! One track as Godot shows it, with everything on it: what is read away from the window, and what follows the ride.
use std::sync::mpsc::Receiver;

use glam::{DMat3, DVec2, DVec3};
use godot::classes::image::Format;
use godot::classes::{Camera3D, DirectionalLight3D, MeshInstance3D, Node3D, QuadMesh, RenderingServer, ShaderMaterial, Texture2D, WorldEnvironment};
use godot::prelude::*;
use rayon::prelude::*;
use mx_raw::pose::REAR;
use mx_raw::config::Config;
use mx_raw::demo::{Demo, State};
use mx_raw::engine::Engine;
use mx_raw::files::Files;
use mx_raw::glare;
use mx_raw::home::Home;
use mx_raw::look::Look;
use mx_raw::noise::{engine, Table};
use mx_raw::play::Play;
use mx_raw::ride::Ride;
use mx_raw::track::{Camera, Pic, Track, BACKDROP};
use mx_raw::view::ahead_of;

use crate::blur::before;
use crate::dust::{cloud, colour, earth, soiled, Dust};
use crate::clods::Clods;
use crate::grass::Grass;
use crate::ground::{Ground, Ready};
use crate::make::{chain, image, linear, look, texture, v3, Full};
use crate::paint::Paint;
use crate::props::{airy, leaves, lift, shows, soft, solid, tidy, Judged, Stands};
use crate::rider::{Dirt, Rider, Shapes, Suit, Worn};
use crate::roost::{lump, Roost};
use crate::soil;

/// How you and the lap to beat look and sound.
pub struct Looks {
    pub missing: Vec<String>, // what the settings name and cannot be shown
    yours: Worn,
    other: Option<Worn>, // if its bike is not yours
    pub sounds: [Option<Table>; 2],
}

impl Looks {
    pub fn load(f: &Files, c: &Config, other: Option<&str>, round: bool) -> Looks {
        let sound = |bike: &str| engine(f, Engine::of(bike).sound);
        let bike = c.text("bike");
        let theirs = other.filter(|b| *b != bike).map(|b| {
            let mut c = c.clone();
            c.set("bike", b);
            c.set("bike_texture", "");
            c
        });
        let ((missing, yours), other_look) = rayon::join(|| {
            let l = Look::load(f, c);
            (l.missing.clone(), Worn::of(l, round))
        }, || theirs.map(|c| Worn::of(Look::load(f, &c), round)));
        Looks { missing, yours, other: other_look, sounds: [sound(bike), other.and_then(sound)] }
    }
}

pub struct Loaded {
    pub track: Track,
    pub play: Play,
    pub looks: Looks,
    ground: Ready,
    pics: Vec<Full>,
    props: Vec<Judged>,
    bits: Vec<Full>,
    sky: Vec<Option<Pic>>,
    soil: Vec<u8>,
}

impl Loaded {
    pub fn read(home: &Home, c: &Config, name: &str, without: &str) -> Result<Box<Loaded>, String> {
        let f = &home.files;
        let (track, lap): (_, Option<Demo>) = rayon::join(|| Track::load(f, name), || home.lap(name));
        let (mut track, bike) = (track?, lap.as_ref().map(|l| l.bike().to_string()));
        let round = !left_out(without, "round");
        let (play, looks) = rayon::join(|| {
            let mut p = Play::new(Ride::new(&track, c));
            p.chase(lap);
            p
        }, || Looks::load(f, c, bike.as_deref(), round));
        let full = |p: Vec<Pic>| p.into_par_iter().map(Full::of).collect::<Vec<_>>();
        let faces = shows(&track.props);
        let (pics, bits, props) = (std::mem::take(&mut track.pics), std::mem::take(&mut track.bits), std::mem::take(&mut track.props.pics));
        let props = props.into_par_iter().zip(faces).map(|(mut p, f)| {
            if airy(&p.px) { tidy(&mut p.px, p.w as usize, &f); }
            let (s, l, a, up, whole) = (soft(&p.px), leaves(&p.px), airy(&p.px), lift(&p.px), solid(&p.px));
            (Full::of(p), s, l, a, up, whole)
        }).collect();
        crate::sky::join(&mut track.sky[..4]);
        Ok(Box::new(Loaded {
            soil: chain(soil::SIDE, soil::SIDE, 4, soil::make()), ground: Ready::new(&track.h, track.n, track.scale),
            pics: full(pics), bits: full(bits), props, sky: std::mem::take(&mut track.sky).into(), track, play, looks,
        }))
    }
}

pub fn left_out(without: &str, what: &str) -> bool {
    without.split(',').any(|o| o == what)
}

pub struct Scene {
    pub track: Track,
    pub play: Play,
    pub painted: u32, // pictures drawn since it was built
    root: Gd<Node3D>, // all that belongs to it
    ground: Ground,
    paint: Paint,
    stands: Stands,
    suits: [Option<Suit>; 2],
    shapes: Shapes,
    rider: Option<Rider>,
    rival: Option<Rider>,
    dirt: Dirt,
    glare: Dirt,
    dust: (Dust, Dirt),
    roost: (Roost, Dirt),
    blur: (Gd<MeshInstance3D>, Gd<ShaderMaterial>),
    was: Option<(DVec3, DMat3)>, // where the camera was, and its axes
    soil: Gd<Texture2D>,
    map: (usize, Vec<u8>), // the whole of it painted, small
    clods: Option<Clods>,
    lumpy: bool, // whether they are wanted
    tufts: f64, // how much of the grass stands
    dusty: bool,
    mud: (f64, f64), // how dirty you are, and when that was
    shine: Shine,
    floor: [f32; 3], // the colour of the ground below, which changes little by little
    grass: Option<Grass>,
    without: String,
    pub close: Option<[f64; 4]>, // for pictures: degrees round from behind, how far, how high, and what height is looked at
}

const THIN: f32 = 0.00016; // of what is seen, lost in each foot of clear air
const SHUTTER: f64 = 1.0 / 100.0; // seconds it is open at most

/// A picture over the whole view, before all that can be seen through.
fn whole(root: &mut Gd<Node3D>, shader: &str) -> (Gd<MeshInstance3D>, Gd<ShaderMaterial>) {
    let mut m = look(shader);
    m.set_render_priority(-128);
    let mut n = MeshInstance3D::new_alloc();
    n.set_mesh(&QuadMesh::new_gd());
    n.set_material_override(&m);
    n.set_custom_aabb(Aabb::new(Vector3::ONE * -1e5, Vector3::ONE * 2e5));
    root.add_child(&n);
    (n, m)
}

/// Beside a bike, looking at it or its rider.
fn near(s: State, [turn, far, high, to]: [f64; 4]) -> Camera {
    let nose = s.turn * DVec3::NEG_Z;
    let yaw = f64::atan2(nose.x, -nose.z) + turn.to_radians();
    let to = s.at + DVec3::Y * to;
    let eye = to + DVec3::new(-yaw.sin() * far, high, yaw.cos() * far);
    Camera { eye, yaw: yaw.to_degrees(), pitch: f64::atan2(high, far).to_degrees(), roll: 0.0, fov: 40.0 }
}

/// The stored colour of light.
fn stored(c: f32) -> f32 {
    if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

/// How much brighter shade has to be: ground in the sun lights up the shade beside it, however dark the track's maker
/// left that. Under a very bright sun the ground there could not be made out.
fn bounce(shade: f32, full: f32) -> f32 {
    (0.045 * full / shade).clamp(1.0, 3.0)
}

/// What the shade is lit by from above, and what the sun and the shade are where they fall on the ground.
#[derive(Clone, Copy, Default)]
struct Shine {
    over: [f32; 3],
    down: [f32; 3],
}

impl Shine {
    /// The ground lights what is above it, by its own colour: dirt in the sun is warm, and never much brighter than the sky.
    fn under(&self, earth: [f32; 3]) -> [f32; 3] {
        let all: [f32; 3] = std::array::from_fn(|k| linear(earth[k]) * self.down[k]);
        let (is, sky) = (gray(all).max(1e-4), gray(self.over));
        all.map(|v| v * is.clamp(0.3 * sky, 1.4 * sky) / is)
    }
}

fn gray(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// The middle colour of a picture, or of its upper part.
fn middle(p: &Pic, part: f32) -> [f32; 3] {
    let some: Vec<[f32; 3]> = p.px[..(p.px.len() as f32 * part) as usize / 4 * 4].chunks_exact(4).step_by(97).map(|c| [c[0], c[1], c[2]].map(|v| linear(v as f32 / 255.0))).collect();
    std::array::from_fn(|k| some.iter().map(|c| c[k]).sum::<f32>() / some.len().max(1) as f32)
}

/// How black a shadow is under a sky so bright. Under a dark one the light comes from lamps, and those stand on all sides.
fn black(sky: f32) -> f32 {
    1.0 - 0.33 * (1.0 - sky / 0.08).clamp(0.0, 1.0)
}

/// The middle colour of a side of the sky just above where it meets the ground.
fn horizon(p: &Pic) -> [f32; 3] {
    let (w, h) = (p.w as usize, p.h as usize);
    let part = &p.px[w * (h * 42 / 100) * 4..(w * (h * 49 / 100).max(h * 42 / 100 + 1) * 4).min(p.px.len())];
    let n = (part.len() / 4).max(1) as f32;
    std::array::from_fn(|k| part.chunks_exact(4).map(|c| linear(c[k] as f32 / 255.0)).sum::<f32>() / n)
}

/// The colour of the air and how much each foot of it takes: the maker's own, but never none.
fn haze(own: [f32; 3], thick: f32, low: [f32; 3]) -> ([f32; 3], f32) {
    if thick >= THIN { (own, thick) } else {
        let k = thick / THIN;
        (std::array::from_fn(|i| low[i] + (own[i] - low[i]) * k), THIN)
    }
}

/// Sun, sky and air as the track has them.
fn light(node: &Gd<Node3D>, l: &mut Loaded) -> Shine {
    let [way, sun, shade] = l.track.sun;
    // in full sun and in the shade a white wall is as bright as in the simulator
    let bright: [f32; 3] = std::array::from_fn(|k| linear(shade[k] + sun[k]) - linear(shade[k]));
    let most = bright.iter().fold(0.001f32, |a, b| a.max(*b));
    let mut light = node.get_node_as::<DirectionalLight3D>("Sun");
    light.set_color(Color::from_rgb(stored(bright[0] / most), stored(bright[1] / most), stored(bright[2] / most)));
    light.set_param(godot::classes::light_3d::Param::ENERGY, most);
    let to = Vector3::from_array(way).try_normalized().unwrap_or(Vector3::UP);
    light.set_basis(Basis::looking_at(-to));
    // where the sun is far brighter than white can show, white gear would be one flat glow
    let full = (0..3).map(|k| linear(shade[k] + sun[k])).sum::<f32>() / 3.0;
    RenderingServer::singleton().global_shader_parameter_set("calm", &(1.25 / full).clamp(0.45, 1.0).to_variant());
    RenderingServer::singleton().global_shader_parameter_set("sunward", &to.to_variant());
    let mut air = node.get_node_as::<WorldEnvironment>("Air").get_environment().unwrap();
    air.set_ambient_light_color(Color::from_rgb(shade[0], shade[1], shade[2]));
    // half of it comes from where the sky is bright, and all together it is as much as the track's maker wanted
    let seen: Vec<_> = l.sky.iter().enumerate().filter_map(|(k, p)| p.as_ref().map(|p| middle(p, if k < 4 { 0.5 } else { 1.0 }))).collect();
    let seen: [f32; 3] = std::array::from_fn(|k| seen.iter().map(|c| c[k]).sum::<f32>() / seen.len().max(1) as f32);
    let (sky, want) = (gray(seen), gray(shade.map(linear)).max(0.001));
    let more = bounce(want, full);
    light.set_param(godot::classes::light_3d::Param::SHADOW_OPACITY, black(sky));
    air.set_ambient_light_energy(((2.6 * want * more - sky) / want).clamp(0.4, 3.0 * more));
    // the same light for the bike and its rider, but from above it has the colour of the sky, and from below that of the ground
    let much = 1.3 * more;
    let tint = |c: [f32; 3], k: usize| c[k] / gray(c).max(1e-4);
    let up = to.y.max(0.0);
    let shine = Shine {
        over: std::array::from_fn(|k| 1.15 * much * want * (0.5 * tint(shade.map(linear), k) + 0.5 * tint(seen, k).clamp(0.4, 1.8))),
        down: std::array::from_fn(|k| 0.85 * bright[k] * up + much * linear(shade[k])),
    };
    // what is far away is lost in the air a little on every track, in the colour of the sky low down where the maker chose none
    let [r, g, b, thick] = l.track.fog;
    let low: Vec<_> = l.sky[..4].iter().flatten().map(horizon).collect();
    let low: [f32; 3] = std::array::from_fn(|k| stored(low.iter().map(|c| c[k]).sum::<f32>() / low.len().max(1) as f32));
    let (tint, thick) = haze([r, g, b], thick * 0.6, low); // light adds up here, so a bright haze covers more
    air.set_fog_enabled(true);
    air.set_fog_light_color(Color::from_rgb(tint[0], tint[1], tint[2]));
    air.set_fog_density(thick);
    air.set_fog_sun_scatter(0.12);
    air.set_fog_sky_affect(0.0);
    air.set_fog_aerial_perspective(0.0);
    let mut sky = air.get_sky().unwrap().get_material().unwrap().cast::<ShaderMaterial>();
    sky.set_shader_parameter("top", &l.sky[4].is_some().to_variant());
    for (n, p) in ["north", "east", "south", "west", "above"].iter().zip(std::mem::take(&mut l.sky)) {
        let p = p.unwrap_or(Pic::dot(BACKDROP));
        sky.set_shader_parameter(*n, &texture(&image(p.w as usize, p.h as usize, Format::RGBA8, false, &p.px)).to_variant());
    }
    shine
}

impl Scene {
    pub fn new(node: &mut Gd<Node3D>, mut l: Loaded, without: &str) -> (Scene, Looks) {
        let shine = light(node, &mut l);
        let scenario = node.get_world_3d().unwrap().get_scenario();
        let mut root = Node3D::new_alloc();
        node.add_child(&root);
        let mut ground = Ground::new(l.ground, scenario);
        let soil = texture(&image(soil::SIDE, soil::SIDE, Format::RGBA8, true, &l.soil));
        ground.look.set_shader_parameter("soil", &soil.to_variant());
        ground.look.set_shader_parameter("soil_feet", &soil::FEET.to_variant());
        let show = |f: &[Full]| f.iter().map(Full::show).collect::<Vec<Gd<Texture2D>>>();
        let (bare, bits) = (&l.track.bare, show(&l.bits));
        let bare = texture(&image(bare.w as usize, bare.h as usize, Format::RGBA8, false, &bare.px));
        let paint = Paint::new(&mut root, l.track.world, bare, show(&l.pics), bits.clone(), &l.track.decals);
        paint.shown(&mut ground.look);
        let mut stands = Stands::new(&mut root, &l.track.props, &l.props, &soil);
        if left_out(without, "props") { stands.hide(); }
        let (dirt, glare) = (Dirt::new(&mut root, "dirt", &bits), Dirt::new(&mut root, "glare", &bits));
        let (n, px) = cloud();
        let dust = (Dust::new(), Dirt::new(&mut root, "dust", &[texture(&image(n, n, Format::RGBA8, true, &chain(n, n, 4, px)))]));
        let (n, px) = lump();
        let roost = (Roost::new(), Dirt::new(&mut root, "dirt", &[texture(&image(n, n, Format::RGBA8, true, &chain(n, n, 4, px)))]));
        let blur = whole(&mut root, "blur");
        let s = Scene { roost, blur, was: None, dust, soil, map: (0, vec![]), mud: (0.0, 0.0), shine, floor: [0.45, 0.35, 0.27], track: l.track, play: l.play, painted: 0, root, ground, paint, stands, suits: [None, None], shapes: Shapes::default(), rider: None, rival: None, dirt, glare, grass: None, without: without.into(), close: None, clods: None, lumpy: true, tufts: 1.0, dusty: true };
        (s, l.looks)
    }

    /// Draws as finely as the settings say, with what their preset stands for.
    pub fn draw(&mut self, c: &Config) {
        for (what, key, usual) in [("grain", "grain", 0.35f32), ("soil", "rough", 1.0)] {
            let on = c.on("dirt_detail") && !left_out(&self.without, what);
            self.ground.look.set_shader_parameter(key, &(if on { usual } else { 0.0 }).to_variant());
        }
        self.lumpy = c.on("dirt_detail") && !left_out(&self.without, "clods");
        self.tufts = if left_out(&self.without, "grass") { 0.0 } else { (c.num("grass_amount") / 100.0).clamp(0.0, 1.0) };
        self.dusty = c.on("dust") && !left_out(&self.without, "dust");
        if !self.dusty { self.dust.0 = Dust::new(); }
    }

    /// Dresses you, and the ghost if there is one.
    pub fn wear(&mut self, l: Looks) {
        (self.rider, self.rival) = (None, None);
        self.suits = [Some(Suit::new(l.yours, &self.soil, &mut self.shapes)), l.other.map(|o| Suit::new(o, &self.soil, &mut self.shapes))];
        let [yours, other] = &self.suits;
        self.rider = yours.as_ref().map(|s| Rider::new(&mut self.root, s, false));
        self.rival = other.as_ref().or(yours.as_ref()).filter(|_| self.play.ride.ghost.is_some()).map(|s| Rider::new(&mut self.root, s, true));
    }

    /// Whether the whole map has been painted, which takes a few pictures. Then it is kept with smaller copies of itself.
    pub fn settles(&mut self) -> bool {
        self.painted += 1;
        if self.painted != 4 { return false; }
        if let Some(mut i) = self.paint.whole() {
            let mut small = i.duplicate_resource();
            small.resize(1024, 1024);
            small.convert(Format::RGBA8);
            self.map = (1024, small.get_data().to_vec());
            let (map, world) = (&self.map, self.track.world);
            self.stands.soil(&|x, z| colour(&map.1, map.0, world, DVec2::new(x as f64, z as f64)));
            // what the lap is ridden on shines in metal and paint
            let some: Vec<_> = self.track.lap.iter().flatten().filter_map(|p| colour(&self.map.1, self.map.0, self.track.world, *p)).collect();
            if !some.is_empty() { self.floor = std::array::from_fn(|k| some.iter().map(|c| c[k]).sum::<f32>() / some.len() as f32); }
            let lit = Vector3::from_array(std::array::from_fn(|k| linear(self.floor[k]) * self.shine.down[k]));
            if !some.is_empty() { self.ground.look.set_shader_parameter("bare", &Vector3::from_array(self.floor.map(linear)).to_variant()); }
            if let Some(mut m) = self.root.get_node_or_null("../Air").and_then(|n| n.cast::<WorldEnvironment>().get_environment()).and_then(|e| e.get_sky()).and_then(|s| s.get_material()).and_then(|m| m.try_cast::<ShaderMaterial>().ok()) { m.set_shader_parameter("ground", &lit.to_variant()); }
            self.grass = Some(Grass::new(&i, self.track.world));
            self.clods = Some(Clods::new(self.map.clone(), self.track.world, &self.ground, &self.soil));
            i.generate_mipmaps();
            self.ground.look.set_shader_parameter("far", &texture(&i).to_variant());
        }
        true
    }

    /// Shows the ride as it is now. Says how many tiles of the ground were sent anew.
    pub fn follow(&mut self, eye: &mut Gd<Camera3D>, c: &Config, dt: f64, size: Vector2i) -> usize {
        let p = &mut self.play;
        let mut at = p.camera(c, dt);
        if let Some(c) = self.close { at = near(p.ride.seen(p.part()), c); }
        let (ahead, right, up) = at.axes();
        eye.set_transform(Transform3D::new(Basis::from_cols(v3(right), v3(up), v3(-ahead)), v3(at.eye)));
        eye.set_fov(at.fov as f32);
        let now = (at.eye, DMat3::from_cols(right, up, -ahead));
        let open = if left_out(&self.without, "blur") { 0.0 } else { c.num("motion_blur").clamp(0.0, 100.0) / 100.0 * SHUTTER };
        self.blur.0.set_visible(open > 0.0 && !p.still);
        if let Some(was) = self.was.replace(now).filter(|_| open > 0.0) {
            let [x, y, z, w] = before(now, was, dt, open).to_cols_array_2d().map(|c| Vector4::new(c[0] as f32, c[1] as f32, c[2] as f32, c[3] as f32));
            self.blur.1.set_shader_parameter("before", &Projection::new([x, y, z, w]).to_variant());
        }
        // from behind, up to just before you
        let to = if p.inside() { 0.0 } else { (p.ride.bike.at.distance(at.eye) - 3.0).max(0.0) };
        RenderingServer::singleton().global_shader_parameter_set("clear_to", &(to as f32).to_variant());
        self.ground.see(at.eye, 2.0 * (at.fov.to_radians() / 2.0).tan() as f32 / size.x.clamp(1, 1920) as f32);
        let dug = std::mem::take(&mut p.ride.dug);
        let tiles = self.ground.dug(&p.ride.ground.h, &dug);
        let mut marks = std::mem::take(&mut p.ride.spray.marks);
        if left_out(&self.without, "marks") { marks.clear(); }
        let look: DVec2 = ahead_of(&at);
        self.paint.follow(look, marks.into_iter().collect(), c.num("treadmark_limit").max(0.0) as usize, &mut self.ground.look);
        if let Some(g) = &mut self.grass {
            g.go(&mut self.root, at.eye, self.tufts, &|q| p.ride.ground.height(q.x, q.y));
        }
        if let Some(g) = &mut self.clods {
            g.go(&mut self.root, at.eye, self.lumpy, &|q| p.ride.ground.height(q.x, q.y));
        }
        self.stands.go(&self.track.props, p.clock, p.ride.gate, &p.ride.faces(&self.track.props));
        if let Some(r) = &mut self.rider { r.go(&p.ride.pose(p.part()), p.inside(), c.on("hide_rider"), if p.still { 0.0 } else { p.ride.bike.go.length() }, if p.still { 0.0 } else { dt }, &|x, z| p.ride.ground.height(x, z)); }
        if let Some(r) = &mut self.rival {
            let there = p.rival(c);
            r.solid(there.as_ref().map_or(0.0, |r| r.2 as f32));
            if let Some((_, pose, _)) = there { r.go(&pose, false, false, 0.0, if p.still { 0.0 } else { dt }, &|x, z| p.ride.ground.height(x, z)); }
        }
        let b = &p.ride.bike;
        let here = DVec2::new(b.at.x, b.at.z);
        let under = colour(&self.map.1, self.map.0, self.track.world, here).unwrap_or([0.45, 0.35, 0.27]);
        let went = p.ride.time - self.mud.1;
        // back at the start it is clean again
        let was = if went < 0.0 { 0.0 } else { self.mud.0 };
        self.mud = (if b.load[1] > 0.0 { soiled(was, b.go.length() * went.clamp(0.0, 0.1)) } else { was }, p.ride.time);
        let mut rs = RenderingServer::singleton();
        let soon = 1.0 - (-dt.clamp(0.0, 0.1) as f32 * 6.0).exp();
        for (f, u) in self.floor.iter_mut().zip(under) { *f += (u - *f) * soon; }
        rs.global_shader_parameter_set("over", &Vector3::from_array(self.shine.over).to_variant());
        rs.global_shader_parameter_set("under", &Vector3::from_array(self.shine.under(self.floor)).to_variant());
        rs.global_shader_parameter_set("mud_colour", &Vector3::from_array(earth(under).map(linear)).to_variant());
        if !left_out(&self.without, "mud") {
            rs.global_shader_parameter_set("mud", &(self.mud.0 as f32).to_variant());
            rs.global_shader_parameter_set("mud_from", &v3(p.ride.pose(p.part()).parts[REAR].translation - DVec3::Y).to_variant());
        }
        if self.dusty { self.dust.0.go(&p.ride, p.part(), under, if p.still { 0.0 } else { dt.min(0.1) }); }
        self.dust.1.go(&[(0, self.dust.0.specks(at.eye, p.ride.bike.at))], &at);
        self.dirt.go(&p.ride.spray.specks(p.part(), at.eye), &at);
        if !left_out(&self.without, "roost") && !p.still {
            let (r, much, dt) = (&p.ride, c.num("roost_density").clamp(0.0, 300.0) / 100.0, dt.min(0.1));
            if r.fall.is_none() { r.bike.prints.iter().for_each(|t| self.roost.0.throw(t, r.bike.go, earth(under), much, dt)); }
            self.roost.0.fall(&|x, z| r.ground.height(x, z), dt);
        }
        self.roost.1.go(&[(0, self.roost.0.specks(at.eye))], &at);
        let shape = size.x.max(1) as f64 / size.y.max(1) as f64;
        let lights = if c.on("lens_flare") { glare::laid(&self.track.glare, &at, shape, |eye: DVec3, way, far| self.track.clear(eye, way, far)) } else { vec![] };
        let mut kinds: Vec<usize> = lights.iter().map(|l| l.0).collect();
        kinds.sort_unstable();
        kinds.dedup();
        let lights: Vec<_> = kinds.into_iter().map(|k| (k, lights.iter().filter(|l| l.0 == k).map(|l| l.1).collect())).collect();
        self.glare.go(&lights, &at);
        tiles
    }

    /// Takes everything off the graphics card again.
    pub fn clear(self) {
        let mut root = self.root.clone();
        drop(self);
        root.queue_free();
    }
}

/// Everything that has come in from work done elsewhere.
pub fn all<T>(from: &Receiver<T>) -> Vec<T> {
    from.try_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lamps_leave_no_shadow_black_and_the_sun_does() {
        assert_eq!(black(0.3), 1.0);
        assert!((0.6..0.75).contains(&black(0.0)) && black(0.04) > black(0.01));
    }

    #[test]
    fn far_hills_are_hazy_on_every_track_and_the_makers_own_haze_stays() {
        let (own, sky) = ([0.9, 0.1, 0.1], [0.5, 0.6, 0.7]);
        assert_eq!(haze(own, 0.002, sky), (own, 0.002), "as the maker has it");
        assert_eq!(haze(own, 0.0, sky), (sky, THIN), "none chosen: that of the sky");
        let (c, thick) = haze(own, THIN / 2.0, sky);
        assert!(thick == THIN && c[0] > sky[0] && c[0] < own[0]);
        assert!((-THIN * 100.0).exp() > 0.97, "none on what is close");
    }

    #[test]
    fn the_haze_has_the_colour_of_the_sky_low_down() {
        // blue on top, white above the middle, brown below it
        let row = |c: [u8; 4]| c.repeat(8);
        let px = (0..100).flat_map(|y| row(if y < 40 { [0, 0, 255, 255] } else if y < 50 { [255; 4] } else { [90, 50, 10, 255] })).collect();
        assert_eq!(horizon(&Pic { w: 8, h: 100, px, ..Pic::dot(BACKDROP) }), [1.0; 3]);
        assert!(horizon(&Pic::dot(BACKDROP)).iter().all(|v| v.is_finite()), "a sky of one dot");
    }

    #[test]
    fn shade_under_a_very_bright_sun_is_lit_by_the_ground() {
        assert_eq!(bounce(0.095, 1.9), 1.0, "a usual day stays as it was made");
        assert_eq!(bounce(0.4, 0.4), 1.0, "no sun at all");
        assert!((1.8..2.2).contains(&bounce(0.073, 3.25)), "{}", bounce(0.073, 3.25));
        assert!(bounce(0.001, 3.0) <= 3.0, "a black night stays dark");
    }

    #[test]
    fn the_ground_lights_from_below_in_its_own_colour_and_within_bounds() {
        let s = Shine { over: [0.5; 3], down: [1.0; 3] };
        let red = s.under([0.8, 0.4, 0.3]);
        assert!(red[0] > red[1] && red[1] > red[2], "{red:?}");
        // black ground still gives some light back, and white ground does not outshine the sky by much
        for (earth, least, most) in [([0.01; 3], 0.14, 0.16), ([1.0; 3], 0.69, 0.71)] {
            let light = gray(s.under(earth));
            assert!((least..most).contains(&light), "{light}");
        }
    }
}
