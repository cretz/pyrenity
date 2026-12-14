//! Photos and notes: the pictures on them, and the sheets the renderer draws.
//! Pictures stay on this device. Only a shared fire sends them on, to the devices sharing
//! it (see `share`).

use std::collections::HashMap;

use glam::{Vec2, Vec3};
use pyrenity_sim::sheet::{BX, BY, Sheet, SheetKind};

use crate::render::{PICTURE_LAYERS, PICTURE_SIZE, SHEET_X, SHEET_Y, SheetVertex};
use crate::share::SHARED_PICTURE;

/// An RGBA picture.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Picture {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

impl Picture {
    /// The largest side a picture from another device may have.
    pub const MOST: u32 = 4096;

    /// Sizes that make sense, with exactly the pixels they say.
    pub fn valid(&self) -> bool {
        (1..=Picture::MOST).contains(&self.w)
            && (1..=Picture::MOST).contains(&self.h)
            && self.rgba.len() as u64 == self.w as u64 * self.h as u64 * 4
    }

    /// Shrunk to fit PICTURE_SIZE, keeping its shape.
    pub fn fitted(&self) -> Picture {
        let scale = (PICTURE_SIZE as f32 / self.w.max(self.h) as f32).min(1.0);
        if scale >= 1.0 {
            return self.clone();
        }
        let w = ((self.w as f32 * scale) as u32).max(1);
        let h = ((self.h as f32 * scale) as u32).max(1);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        // Box filter: average the source pixels each target pixel covers.
        for y in 0..h {
            let sy0 = (y as f32 / scale) as u32;
            let sy1 = (((y + 1) as f32 / scale) as u32).clamp(sy0 + 1, self.h);
            for x in 0..w {
                let sx0 = (x as f32 / scale) as u32;
                let sx1 = (((x + 1) as f32 / scale) as u32).clamp(sx0 + 1, self.w);
                let mut sum = [0u32; 4];
                for sy in sy0..sy1 {
                    for sx in sx0..sx1 {
                        let i = ((sy * self.w + sx) * 4) as usize;
                        for (c, s) in sum.iter_mut().enumerate() {
                            *s += self.rgba[i + c] as u32;
                        }
                    }
                }
                let n = ((sy1 - sy0) * (sx1 - sx0)).max(1);
                let o = ((y * w + x) * 4) as usize;
                for c in 0..4 {
                    rgba[o + c] = (sum[c] / n) as u8;
                }
            }
        }
        Picture { w, h, rgba }
    }

    /// Paper size in meters for this picture: its long side `long`, keeping its shape.
    pub fn paper_size(&self, long: f32) -> Vec2 {
        if self.w >= self.h {
            Vec2::new(long, long * self.h as f32 / self.w as f32)
        } else {
            Vec2::new(long * self.w as f32 / self.h as f32, long)
        }
    }
}

/// A made-up photo for trying things without one of your own: a warm evening over hills
/// and a lake, with a white print border.
pub fn sample_photo() -> Picture {
    let (w, h) = (480u32, 320u32);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let u = x as f32 / w as f32;
            let v = y as f32 / h as f32;
            let border = u < 0.03 || u > 0.97 || v < 0.045 || v > 0.955;
            let c: Vec3 = if border {
                Vec3::new(0.95, 0.94, 0.9)
            } else {
                let sky = Vec3::new(0.98, 0.62, 0.32)
                    .lerp(Vec3::new(0.35, 0.42, 0.72), (0.55 - v).max(0.0) * 1.8);
                let sun =
                    (1.0 - ((u - 0.66).powi(2) + (v - 0.42).powi(2)).sqrt() / 0.07).clamp(0.0, 1.0);
                let hill1 = 0.52 + 0.06 * (u * 7.0).sin() + 0.03 * (u * 17.0 + 1.0).sin();
                let hill2 = 0.6 + 0.04 * (u * 4.0 + 2.0).sin();
                let mut c = sky + Vec3::new(1.0, 0.9, 0.6) * sun;
                if v > hill1 {
                    c = Vec3::new(0.28, 0.22, 0.32);
                }
                if v > hill2 {
                    c = Vec3::new(0.16, 0.22, 0.18);
                }
                if v > 0.74 {
                    // The lake, reflecting the sky.
                    let r =
                        Vec3::new(0.85, 0.5, 0.3).lerp(Vec3::new(0.2, 0.25, 0.4), (v - 0.74) * 3.0);
                    let ripple = 0.9 + 0.1 * (v * 200.0 + (u * 30.0).sin()).sin();
                    c = r * ripple;
                }
                c
            };
            let i = ((y * w + x) * 4) as usize;
            rgba[i] = (c.x.clamp(0.0, 1.0) * 255.0) as u8;
            rgba[i + 1] = (c.y.clamp(0.0, 1.0) * 255.0) as u8;
            rgba[i + 2] = (c.z.clamp(0.0, 1.0) * 255.0) as u8;
            rgba[i + 3] = 255;
        }
    }
    Picture { w, h, rgba }
}

const FONT: &[u8] = include_bytes!("../assets/nunito-bold.ttf");

/// A note written on a page of lined paper.
pub fn note_picture(text: &str) -> Picture {
    let (w, h) = (360u32, 480u32);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    let line_h = 34.0f32;
    let top = 58.0f32;
    for y in 0..h {
        for x in 0..w {
            let fy = y as f32;
            let mut c = Vec3::new(0.97, 0.95, 0.88);
            // Ruled lines and a margin.
            if fy > top - 6.0 && ((fy - top) % line_h).abs() < 1.2 {
                c = c.lerp(Vec3::new(0.55, 0.68, 0.88), 0.7);
            }
            if (x as f32 - 46.0).abs() < 1.0 {
                c = c.lerp(Vec3::new(0.9, 0.4, 0.4), 0.7);
            }
            let i = ((y * w + x) * 4) as usize;
            rgba[i] = (c.x * 255.0) as u8;
            rgba[i + 1] = (c.y * 255.0) as u8;
            rgba[i + 2] = (c.z * 255.0) as u8;
            rgba[i + 3] = 255;
        }
    }
    let Ok(font) = fontdue::Font::from_bytes(FONT, fontdue::FontSettings::default()) else {
        return Picture { w, h, rgba };
    };
    let size = 24.0;
    let ink = [36.0f32, 48.0, 110.0];
    let left = 58.0f32;
    let right = w as f32 - 20.0;
    let mut pen = (left, top - 7.0);
    let mut k = 0u32;
    for word in text.split_whitespace() {
        let width: f32 = word
            .chars()
            .map(|ch| font.metrics(ch, size).advance_width)
            .sum::<f32>()
            + font.metrics(' ', size).advance_width;
        if pen.0 + width > right && pen.0 > left {
            pen = (left, pen.1 + line_h);
        }
        if pen.1 > h as f32 - 20.0 {
            break;
        }
        for ch in word.chars().chain(std::iter::once(' ')) {
            let (m, bitmap) = font.rasterize(ch, size);
            // A little wobble, as handwriting has.
            let wobble = (pyrenity_sim::rng::hash01(k, 5) - 0.5) * 2.0;
            k += 1;
            let ox = pen.0 + m.xmin as f32;
            let oy = pen.1 - m.height as f32 - m.ymin as f32 + wobble;
            for by in 0..m.height {
                for bx in 0..m.width {
                    let a = bitmap[by * m.width + bx] as f32 / 255.0;
                    if a <= 0.0 {
                        continue;
                    }
                    let (px, py) = ((ox + bx as f32) as i32, (oy + by as f32) as i32);
                    if px < 0 || py < 0 || px >= w as i32 || py >= h as i32 {
                        continue;
                    }
                    let i = ((py as u32 * w + px as u32) * 4) as usize;
                    for c in 0..3 {
                        rgba[i + c] = (rgba[i + c] as f32 * (1.0 - a) + ink[c] * a) as u8;
                    }
                }
            }
            pen.0 += m.advance_width;
        }
    }
    Picture { w, h, rgba }
}

/// Keeps pictures and which layer each sheet in the fire uses.
#[derive(Default)]
pub struct Paper {
    pub pictures: HashMap<u32, Picture>,
    next_picture: u32,
    /// Sheet id to (layer, picture size in the layer as a share of it).
    layers: HashMap<u32, (u32, Vec2)>,
}

impl Paper {
    pub fn add_picture(&mut self, p: Picture) -> u32 {
        self.next_picture += 1;
        self.pictures.insert(self.next_picture, p.fitted());
        self.next_picture
    }

    /// Puts in a picture under a set id (one shared from another device). One that isn't
    /// whole is left out.
    pub fn insert_picture(&mut self, id: u32, p: Picture) {
        if !p.valid() {
            return;
        }
        if id & SHARED_PICTURE == 0 {
            // Keep our own numbering clear of it.
            self.next_picture = self.next_picture.max(id);
        }
        self.pictures.insert(id, p.fitted());
        // A sheet may show what was here before: upload them all again.
        self.layers.clear();
    }

    /// Puts back a set of pictures (this device's own, after a shared fire).
    pub fn restore(&mut self, pictures: HashMap<u32, Picture>) {
        let most = pictures.keys().filter(|id| *id & SHARED_PICTURE == 0).max();
        self.next_picture = self.next_picture.max(most.copied().unwrap_or(0));
        self.pictures = pictures;
        self.layers.clear();
    }

    /// The highest shared picture number here (without its shared bit), or 0.
    pub fn last_shared(&self) -> u32 {
        self.pictures
            .keys()
            .filter(|id| *id & SHARED_PICTURE != 0)
            .map(|id| id & !SHARED_PICTURE)
            .max()
            .unwrap_or(0)
    }

    /// Gives every sheet in the world a layer, freeing those of sheets that are gone.
    /// Returns pictures to upload as (layer, picture).
    pub fn assign(&mut self, sheets: &[Sheet]) -> Vec<(u32, Picture)> {
        let live: std::collections::HashSet<u32> = sheets.iter().map(|s| s.id).collect();
        self.layers.retain(|id, _| live.contains(id));
        let mut out = Vec::new();
        for s in sheets {
            if self.layers.contains_key(&s.id) {
                continue;
            }
            let used: std::collections::HashSet<u32> = self.layers.values().map(|v| v.0).collect();
            let Some(layer) = (0..PICTURE_LAYERS).find(|l| !used.contains(l)) else {
                continue;
            };
            let pic = match s.kind {
                SheetKind::Photo { image } | SheetKind::Note { note: image } => {
                    self.pictures.get(&image).cloned()
                }
            };
            let Some(pic) = pic else { continue };
            let share = Vec2::new(
                pic.w as f32 / PICTURE_SIZE as f32,
                pic.h as f32 / PICTURE_SIZE as f32,
            );
            self.layers.insert(s.id, (layer, share));
            out.push((layer, pic));
        }
        out
    }

    pub fn layer_of(&self, sheet: u32) -> Option<u32> {
        self.layers.get(&sheet).map(|l| l.0)
    }

    /// The vertices to draw a sheet with.
    pub fn vertices(&self, s: &Sheet, out: &mut Vec<SheetVertex>) -> bool {
        let Some(&(layer, share)) = self.layers.get(&s.id) else {
            return false;
        };
        let kind = match s.kind {
            SheetKind::Photo { .. } => 0.0,
            SheetKind::Note { .. } => 1.0,
        };
        let du = 1.0 / (SHEET_X - 1) as f32;
        let dv = 1.0 / (SHEET_Y - 1) as f32;
        for j in 0..SHEET_Y {
            for i in 0..SHEET_X {
                let u = i as f32 * du;
                let v = j as f32 * dv;
                let p = s.point(u, v);
                let pu = s.point(u + du, v) - s.point(u - du, v);
                let pv = s.point(u, v + dv) - s.point(u, v - dv);
                let n = pv.cross(pu).normalize_or(Vec3::Y);
                out.push(SheetVertex {
                    pos: p.into(),
                    normal: n.into(),
                    uv: [u, v],
                    info: [layer as f32, share.x, share.y, kind],
                });
            }
        }
        true
    }
}

/// A sheet's burn state as texels: scorch, char, glow, gone.
pub fn burn_texels(s: &Sheet) -> Vec<[u8; 4]> {
    let u = |x: f32| (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    (0..BX * BY)
        .map(|k| {
            let p = &s.patches[k];
            [
                u(p.scorch),
                u(p.char_),
                u(p.glow),
                if p.gone { 255 } else { 0 },
            ]
        })
        .collect()
}

/// A photo as a Polaroid: the picture in an off-white frame, wider at the bottom.
pub fn polaroid(pic: Picture) -> Picture {
    let (w, h) = (pic.w as f32, pic.h as f32);
    let side = (w * 0.06).round() as u32;
    let top = (w * 0.065).round() as u32;
    let bottom = (w * 0.27).round() as u32;
    let (ow, oh) = (pic.w + side * 2, pic.h + top + bottom);
    let mut rgba = vec![0u8; (ow * oh * 4) as usize];
    for y in 0..oh {
        for x in 0..ow {
            let o = ((y * ow + x) * 4) as usize;
            let inside = x >= side && x < side + pic.w && y >= top && y < top + pic.h;
            if inside {
                let i = (((y - top) * pic.w + (x - side)) * 4) as usize;
                rgba[o..o + 4].copy_from_slice(&pic.rgba[i..i + 4]);
                rgba[o + 3] = 255;
            } else {
                // Off-white card, faintly textured.
                let n = pyrenity_sim::rng::hash01(x * 7919 + y * 104_729, 3);
                let v = 238.0 + n * 8.0;
                rgba[o] = v as u8;
                rgba[o + 1] = (v - 2.0) as u8;
                rgba[o + 2] = (v - 8.0) as u8;
                rgba[o + 3] = 255;
            }
        }
    }
    let _ = h;
    Picture { w: ow, h: oh, rgba }
}
