//! Moving pictures, `.seq`: a line with how many steps and pictures there are and how long a step lasts, the order they
//! are shown in, then the pictures, in the file or by name.
#[cfg(test)]
use rayon::prelude::*;

use crate::track::{premultiplied, Pic};

pub struct Seq {
    pub pics: Vec<Pic>,
    pub order: Vec<usize>,
    pub ticks: u32, // of 1/128 s that each step is shown
}

impl Seq {
    /// Which picture is shown after so many seconds.
    pub fn at(&self, time: f64) -> usize {
        let step = (time.max(0.0) * crate::demo::TICKS / self.ticks.max(1) as f64 + 1e-9) as usize;
        self.order[step % self.order.len()]
    }
}

pub fn read(data: &[u8], find: &dyn Fn(&str) -> Option<Vec<u8>>) -> Option<Seq> {
    let mut at = 0;
    let word = |at: &mut usize| -> Option<String> {
        let from = *at + data[*at..].iter().position(|b| !b.is_ascii_whitespace())?;
        let to = data[from..].iter().position(|b| b.is_ascii_whitespace()).map_or(data.len(), |n| from + n);
        *at = to;
        String::from_utf8(data[from..to].to_vec()).ok()
    };
    if word(&mut at)? != "ANIM1" {
        return None;
    }
    let mut n = [0u32; 4];
    for v in &mut n {
        *v = word(&mut at)?.parse().ok()?;
    }
    let (steps, count) = (n[0] as usize, n[1] as usize);
    if steps == 0 || count == 0 || steps > data.len() || count > data.len() {
        return None;
    }
    let order: Vec<usize> = (0..steps).map(|_| word(&mut at)?.parse().ok().filter(|&k| k < count)).collect::<Option<_>>()?;
    let mut pics = Vec::new();
    for _ in 0..count {
        if word(&mut at)? == "J7" {
            let (w, h): (u32, u32) = (word(&mut at)?.parse().ok()?, word(&mut at)?.parse().ok()?);
            at += 1; // the end of that line
            let size = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
            let px = data.get(at..at.checked_add(size)?)?.to_vec();
            at += size;
            pics.push(premultiplied(image::RgbaImage::from_raw(w, h, px)?));
        } else {
            let name = word(&mut at)?;
            let im = find(name.trim_start_matches('@')).and_then(|d| crate::track::decode(&d, &name));
            pics.push(im.map_or(Pic::dot([0; 4]), |im| premultiplied(im.into_rgba8())));
        }
    }
    Some(Seq { pics, order, ticks: n[2] })
}

#[cfg(test)]
#[path = "tests/seq.rs"]
mod tests;
