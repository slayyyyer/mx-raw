//! What the game's own gear is coloured and printed with. All of it is drawn here.
use ab_glyph::{point, Font, FontRef, PxScale, ScaleFont};

use crate::figure::Stuff;
use crate::machine::{ALLOY, BLACK, BRIGHT, CAST, COVER, DARK, MAIN, PIPE, RUBBER, SEAT, STEEL, STUFFS, TUBE, WHITE};
use crate::track::Pic;

/// Colours as they are stored.
pub struct Kit {
    pub name: &'static str,
    base: [u8; 3],
    main: [u8; 3],
    dark: [u8; 3],
    light: [u8; 3],
    boot: [u8; 3],
    glass: [u8; 3],
    legs: Option<[[u8; 3]; 3]>, // pants that are not as the jersey: their cloth, their blade and the line round it
}

const COAL: [u8; 3] = [36, 36, 41];
const SLATE: [u8; 3] = [62, 64, 72];
const CHALK: [u8; 3] = [236, 236, 234];

pub const KITS: [Kit; 7] = [
    Kit { name: "Pink", base: COAL, main: [255, 54, 150], dark: SLATE, light: CHALK, boot: CHALK, glass: [255, 90, 170], legs: None },
    Kit { name: "Red", base: [232, 232, 230], main: [214, 22, 30], dark: COAL, light: COAL, boot: CHALK, glass: [255, 120, 40], legs: None },
    Kit { name: "Blue", base: [22, 34, 74], main: [28, 110, 235], dark: [16, 22, 44], light: CHALK, boot: CHALK, glass: [60, 170, 255], legs: None },
    Kit { name: "Orange", base: COAL, main: [255, 104, 12], dark: SLATE, light: CHALK, boot: COAL, glass: [255, 170, 30], legs: None },
    Kit { name: "Lime", base: [34, 37, 40], main: [140, 224, 28], dark: [20, 22, 24], light: CHALK, boot: COAL, glass: [120, 240, 120], legs: None },
    Kit { name: "White", base: [238, 238, 236], main: [150, 154, 162], dark: [70, 73, 80], light: COAL, boot: CHALK, glass: [170, 200, 230], legs: None },
    Kit { name: "Black and white", base: CHALK, main: [30, 30, 34], dark: SLATE, light: [255, 54, 150], boot: CHALK, glass: [255, 90, 170], legs: Some([[30, 30, 34], [255, 54, 150], CHALK]) },
];

/// Colours of hair. What is not among them is as the gear.
pub const HAIR: [(&str, [u8; 3]); 9] = [("Black", [30, 26, 26]), ("Dark brown", [62, 42, 32]), ("Brown", [104, 70, 46]), ("Red", [150, 62, 28]), ("Blonde", [208, 178, 128]),
    ("Platinum", [232, 218, 190]), ("Pink", [255, 84, 164]), ("Purple", [128, 66, 190]), ("Blue", [44, 104, 214])];

pub fn hair(name: &str, k: &Kit) -> [u8; 3] {
    HAIR.iter().find(|h| h.0 == name).map_or(k.main, |h| h.1)
}

pub fn kit(name: &str) -> &'static Kit {
    KITS.iter().find(|k| k.name == name).unwrap_or(&KITS[0])
}

/// What one piece of it is painted with.
pub struct Paint {
    pub base: [u8; 3],
    pub panels: [[u8; 3]; 4],
    pub line: [u8; 3], // along the edge of the first panel
    pub ink: [[u8; 3]; 2], // of the prints, and round them
    pub cells: [[f32; 4]; 2], // where its prints are in the picture, on the front and on the back: left, top, wide, high
    pub cloth: f32,
    pub rough: f32,
    pub coat: f32, // of clear varnish
    pub thread: f32, // half as wide as the line, feet
    pub fade: f32, // over how many feet the first panel breaks up into dots
    pub tone: f32, // how much lighter and darker a pattern makes the cloth
    pub seam: f32, // above 0 the last panel is a line half as wide, feet
    pub ribs: f32, // above 0 the last panel stretches, and this is how far apart its ribs are, feet
    pub matt: f32, // how rough the second panel is, where it is not as the rest
}

/// What a part of the bike is made of.
#[derive(Clone, Copy)]
pub struct Made {
    pub colour: [u8; 3],
    pub panel: [u8; 3], // where the design on it has one
    pub line: [u8; 3],
    pub rough: f32,
    pub metal: f32,
    pub coat: f32, // of clear varnish
}

/// The colours of a bike.
pub struct Coat {
    pub stuffs: [Made; STUFFS], // as in `machine`
    pub letters: [u8; 3],
    pub number: [u8; 3],
    pub cells: [[f32; 4]; 3], // where the letters, the number and the flower are in the picture
}

const NONE: [f32; 4] = [0.0; 4];
const BACK: [f32; 4] = [0.0, 0.0, 0.5, 0.5];
const FRONT: [f32; 4] = [0.5, 0.0, 0.5, 0.25];
const LEG: [f32; 4] = [0.5, 0.25, 0.5, 0.25];
const PLATE: [f32; 4] = [0.5, 0.5, 0.5, 0.5]; // the plates of the bike
const BLOOM: [f32; 4] = [0.0, 0.5, 0.25, 0.25];

impl Kit {
    /// The same colours on a bike.
    pub fn coat(&self) -> Coat {
        const INK: [u8; 3] = [18, 18, 20];
        // grey gear goes with a white bike, or one in the colour of its lines
        let grey = |c: [u8; 3]| c.iter().max().unwrap() - c.iter().min().unwrap() < 30;
        let main = [self.main, self.light].into_iter().find(|c| !grey(*c)).unwrap_or(CHALK);
        let bright = main[1] > 180;
        let dark = if self.dark.iter().map(|v| *v as u32).sum::<u32>() > 150 { [30, 30, 33] } else { self.dark };
        let of = |colour, rough, metal, coat| Made { colour, panel: INK, line: main, rough, metal, coat };
        let mut stuffs = [of(main, 0.42, 0.0, 0.3); STUFFS];
        let letters = if bright { INK } else { CHALK };
        stuffs[MAIN as usize].panel = dark;
        stuffs[MAIN as usize].line = letters;
        stuffs[DARK as usize] = of([50, 50, 53], 0.50, 0.0, 0.0);
        stuffs[WHITE as usize] = Made { panel: main, line: INK, ..of(CHALK, 0.42, 0.0, 0.3) };
        stuffs[ALLOY as usize] = of([200, 201, 203], 0.42, 0.95, 0.0);
        stuffs[CAST as usize] = of([186, 185, 183], 0.52, 0.85, 0.0);
        stuffs[STEEL as usize] = of([204, 204, 206], 0.24, 1.0, 0.0);
        stuffs[BLACK as usize] = of([44, 44, 47], 0.36, 0.3, 0.0);
        stuffs[RUBBER as usize] = of([50, 48, 47], 0.86, 0.0, 0.0);
        stuffs[SEAT as usize] = Made { panel: [72, 72, 76], ..of([48, 48, 51], 0.80, 0.0, 0.0) };
        stuffs[BRIGHT as usize] = of(if main == CHALK { [196, 160, 84] } else { main }, 0.30, 0.9, 0.0);
        stuffs[PIPE as usize] = of([196, 184, 172], 0.30, 1.0, 0.0);
        stuffs[TUBE as usize] = of([190, 146, 84], 0.30, 0.95, 0.0);
        stuffs[COVER as usize] = of([158, 152, 144], 0.40, 0.8, 0.0);
        Coat { stuffs, letters, number: INK, cells: [LEG, PLATE, BLOOM] }
    }

    pub fn paint(&self, s: Stuff) -> Paint {
        let k = self;
        let p = Paint { base: k.base, panels: [k.main, k.dark, k.dark, k.light], line: k.light, ink: [k.light, k.dark], cells: [NONE; 2], cloth: 0.0, rough: 0.5, coat: 0.0, thread: 0.0, fade: 0.0, tone: 0.0, seam: 0.0, ribs: 0.0, matt: 0.0 };
        const RUBBER: [u8; 3] = [24, 24, 25];
        match s {
            Stuff::Jersey => Paint { panels: [k.main, k.dark, k.dark, k.light], cells: [FRONT, BACK], cloth: 1.0, rough: 0.86, fade: 0.40, tone: 0.06, seam: 0.026, ..p },
            Stuff::Pants => {
                let [cloth, blade, line] = k.legs.unwrap_or([k.base, k.main, k.light]);
                Paint { base: cloth, line, ink: [line, k.dark], ribs: 0.036, panels: [blade, k.dark, k.dark, k.dark], cells: [LEG, LEG], cloth: 0.8, rough: 0.8, thread: 0.007, tone: 0.05, ..p }
            }
            Stuff::Boots => Paint { base: k.boot, panels: [k.main, RUBBER, SLATE, if k.boot == COAL { SLATE } else { [150, 152, 156] }], ink: [if k.boot == COAL { CHALK } else { COAL }; 2], cells: [LEG; 2], rough: 0.42, matt: 0.8, ..p },
            Stuff::Gloves => Paint { base: k.dark, panels: [k.main, k.dark, k.dark, SLATE], ink: [CHALK, k.dark], cells: [LEG; 2], cloth: 0.7, rough: 0.8, ..p },
            Stuff::Neck => Paint { base: [30, 30, 33], cloth: 0.8, rough: 0.9, ..p },
            Stuff::Shell => Paint { panels: [k.main, k.dark, [12, 12, 13], k.light], ink: [CHALK, [250, 190, 40]], cells: [BLOOM; 2], rough: 0.3, coat: 1.0, ..p },
            Stuff::Peak => Paint { panels: [k.main, k.dark, k.dark, k.light], rough: 0.34, coat: 0.8, ..p },
            Stuff::Goggles => Paint { base: COAL, panels: [[14, 14, 15]; 4], rough: 0.4, ..p },
            Stuff::Strap => Paint { base: k.dark, panels: [k.light; 4], cloth: 0.5, rough: 0.8, ..p },
            Stuff::Lens => Paint { base: k.glass, rough: 0.08, coat: 1.0, ..p },
            Stuff::Hair => p,
        }
    }
}

const SIDE: usize = 1024;

/// How much ink there is at each place, 0 to 1.
struct Sheet(Vec<f32>);

impl Sheet {
    /// Letters slanted a little, in the middle of a part of it that is so many feet wide and high.
    fn write(&mut self, text: &str, [left, top, wide, high]: [f32; 4], feet: (f32, f32), size: f32) {
        let Ok(font) = FontRef::try_from_slice(include_bytes!("../fonts/Archivo-ExtraBoldWide.ttf")) else { return };
        let (px, py) = (wide * SIDE as f32 / feet.0, high * SIDE as f32 / feet.1); // pixels a foot
        let scale = PxScale { x: size * px, y: size * py };
        let f = font.as_scaled(scale);
        let mut glyphs = vec![];
        let (mut x, mut last) = (0.0, None);
        for c in text.chars() {
            let id = f.glyph_id(c);
            x += last.map_or(0.0, |l| f.kern(l, id));
            glyphs.push(id.with_scale_and_position(scale, point(x, 0.0)));
            x += f.h_advance(id);
            last = Some(id);
        }
        let most = 0.86 * wide * SIDE as f32;
        if x > most * 1.001 { return self.write(text, [left, top, wide, high], feet, size * most / x); }
        let some: Vec<_> = glyphs.into_iter().filter_map(|g| font.outline_glyph(g)).collect();
        let (up, down) = some.iter().map(|g| g.px_bounds()).fold((f32::MAX, f32::MIN), |(u, d), b| (u.min(b.min.y), d.max(b.max.y)));
        let (cx, cy) = ((left + wide / 2.0) * SIDE as f32 - x / 2.0, (top + high / 2.0) * SIDE as f32 - (up + down) / 2.0);
        for g in some {
            let b = g.px_bounds();
            g.draw(|i, j, c| {
                let y = b.min.y + j as f32;
                let at = (cx + b.min.x + i as f32 - (y - (up + down) / 2.0) / py * 0.17 * px, cy + y);
                // shared out between the two it lies on
                let (k, part) = (at.0.floor(), at.0.fract());
                for (k, much) in [(k, 1.0 - part), (k + 1.0, part)] {
                    let inside = k >= left * SIDE as f32 && k < (left + wide) * SIDE as f32 && at.1 >= top * SIDE as f32 && at.1 < (top + high) * SIDE as f32;
                    if inside { self.0[at.1 as usize * SIDE + k as usize] += c * much; }
                }
            });
        }
    }

    /// The same made wider all round by so many pixels.
    fn wider(&self, by: i32) -> Sheet {
        let across = |from: &[f32], step: usize, along: usize| -> Vec<f32> {
            (0..SIDE * SIDE).map(|k| { let at = (k / step % along) as i32; (-by..=by).filter(|d| (0..along as i32).contains(&(at + d))).map(|d| from[(k as i64 + d as i64 * step as i64) as usize]).fold(0.0, f32::max) }).collect()
        };
        Sheet(across(&across(&self.0, 1, SIDE), SIDE, SIDE))
    }
}

/// A daisy about nothing, one foot across: how much of a petal and of its heart is there.
fn daisy(x: f32, y: f32) -> (f32, f32) {
    let (far, turn) = (x.hypot(y), y.atan2(x));
    let leaf = (turn * 5.5).cos().abs().powf(0.55);
    let soft = |d: f32| (d * 60.0 + 0.5).clamp(0.0, 1.0);
    let heart = soft(0.13 - far);
    (soft(0.30 + 0.19 * leaf - far) * soft(far - 0.155) * soft((leaf - 0.32) * 0.25), heart)
}

/// The prints of a kit with a number on its back: red where the ink is and green where its edge is.
pub fn prints(number: u32) -> Pic {
    let mut ink = Sheet(vec![0.0; SIDE * SIDE]);
    let n = number.min(999).to_string();
    ink.write(&n, [BACK[0], BACK[1] + 0.09, BACK[2], BACK[3] - 0.09], (0.9, 0.78 * 0.82), [0.86, 0.7, 0.5][n.len() - 1]);
    ink.write("MX RAW", [BACK[0], BACK[1] + 0.012, BACK[2], 0.08], (0.9, 0.125), 0.10);
    ink.write("MX RAW", FRONT, (0.72, 0.24), 0.165);
    ink.write("MX RAW", LEG, (0.72, 0.217), 0.155);
    ink.write(&n, PLATE, (0.62, 0.70), [0.62, 0.52, 0.36][n.len() - 1]);
    let edge = ink.wider(7);
    let mut px: Vec<u8> = ink.0.iter().zip(&edge.0).flat_map(|(a, b)| { let a = a.min(1.0); [(a * 255.0) as u8, ((b.min(1.0) - a).max(0.0) * 255.0) as u8, 0, 255] }).collect();
    let (x0, y0, w, h) = ((BLOOM[0] * SIDE as f32) as usize, (BLOOM[1] * SIDE as f32) as usize, (BLOOM[2] * SIDE as f32) as usize, (BLOOM[3] * SIDE as f32) as usize);
    for y in 0..h {
        for x in 0..w {
            // it is wider there than it is high
            let (petal, heart) = daisy(((x as f32 + 0.5) / w as f32 - 0.5) * 0.36 / 0.19, ((y as f32 + 0.5) / h as f32 - 0.5) * 0.2 / 0.19);
            let k = ((y0 + y) * SIDE + x0 + x) * 4;
            (px[k], px[k + 1]) = ((petal * 255.0) as u8, (heart * 255.0) as u8);
        }
    }
    Pic { w: SIDE as u32, h: SIDE as u32, px }
}

#[cfg(test)]
#[path = "tests/kit.rs"]
mod tests;
