//! Keeping the fire between visits: logs with their burn state and flames, the coals, the
//! tinder, the hot air and the settings, packed small, so a fire comes back just as it
//! was. Things that pass in a moment (paper, a marshmallow, actions underway) are not kept.
//!
//! Old saves must keep loading: new fields only go at the end, behind a version check.

use glam::{Quat, Vec3};

use crate::World;
use crate::log::{Cell, Log, Shape};
use crate::wood::Wood;

const MAGIC: &[u8; 4] = b"PYR1";
const VERSION: u16 = 5;

struct Writer(Vec<u8>);

impl Writer {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn f32(&mut self, v: f32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn f64(&mut self, v: f64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    /// A value from 0 to `max`, in two bytes.
    fn q(&mut self, v: f32, max: f32) {
        self.u16(((v / max).clamp(0.0, 1.0) * 65535.0).round() as u16);
    }
}

struct Reader<'a>(&'a [u8], usize);

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], String> {
        let s = self.0.get(self.1..self.1 + n).ok_or("save is cut short")?;
        self.1 += n;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, String> {
        Ok(u16::from_le_bytes(
            self.take(2)?.try_into().map_err(|_| "bad")?,
        ))
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(
            self.take(4)?.try_into().map_err(|_| "bad")?,
        ))
    }
    fn u64(&mut self) -> Result<u64, String> {
        Ok(u64::from_le_bytes(
            self.take(8)?.try_into().map_err(|_| "bad")?,
        ))
    }
    fn f32(&mut self) -> Result<f32, String> {
        Ok(f32::from_le_bytes(
            self.take(4)?.try_into().map_err(|_| "bad")?,
        ))
    }
    fn f64(&mut self) -> Result<f64, String> {
        Ok(f64::from_le_bytes(
            self.take(8)?.try_into().map_err(|_| "bad")?,
        ))
    }
    fn q(&mut self, max: f32) -> Result<f32, String> {
        Ok(self.u16()? as f32 / 65535.0 * max)
    }
}

impl World {
    /// The fire as bytes, to keep.
    pub fn save_bytes(&self) -> Vec<u8> {
        let mut w = Writer(Vec::new());
        w.0.extend_from_slice(MAGIC);
        w.u16(VERSION);
        w.f64(self.time);
        w.u32(self.next_id());
        w.u64(self.rng.clone().next_u64());
        w.f32(self.settings.time_scale);
        w.u8(self.settings.auto_tend as u8);
        w.f32(self.air.draft);
        w.u16(self.logs.len() as u16);
        for l in &self.logs {
            w.u32(l.id);
            w.u8(l.wood.index() as u8);
            w.u8(l.shape.index() as u8);
            w.f32(l.radius);
            w.f32(l.length);
            w.u32(l.seed);
            for v in [
                l.pos.x, l.pos.y, l.pos.z, l.rot.x, l.rot.y, l.rot.z, l.rot.w,
            ] {
                w.f32(v);
            }
            w.f32(l.moisture);
            w.f32(l.span.0);
            w.f32(l.span.1);
            w.f32(l.core_t);
            w.u8(l.nu as u8);
            w.u8(l.nv as u8);
            for c in &l.cells {
                w.q(c.t, 1500.0);
                w.q(c.water, 4.0);
                w.q(c.char_, 0.05);
                w.q(c.lost, 0.12);
                w.q(c.bark, 1.0);
                w.q(c.ash, 1.0);
            }
        }
        w.u16(self.coals.piles.len() as u16);
        for p in &self.coals.piles {
            w.q(p.coal, 1.0);
            w.q(p.ash, 1.0);
            w.q(p.t, 1500.0);
        }
        // Version 2: flames and embers, tinder, hot air, burning coals.
        for l in &self.logs {
            for c in &l.cells {
                w.f32(c.gas);
                w.q(c.flame, 1.0);
                w.f32(c.glow);
            }
        }
        w.u16(self.tinder.len() as u16);
        for t in &self.tinder {
            w.u32(t.id);
            w.u8(t.kind.index() as u8);
            for v in [
                t.pos.x, t.pos.y, t.pos.z, t.rot.x, t.rot.y, t.rot.z, t.rot.w,
            ] {
                w.f32(v);
            }
            w.u32(t.seed);
            w.f32(t.fuel);
            w.f32(t.flame);
        }
        for k in 0..self.air.t.len() {
            w.q(self.air.t[k], 1500.0);
            w.q(self.air.o2[k], 1.5);
            w.q(self.air.up[k], 4.0);
        }
        for p in &self.coals.piles {
            w.f32(p.glow);
        }
        // Version 3: where the fire is.
        w.u8(self.site.index() as u8);
        // Version 4: tinder sizes, and treats at real speed.
        for t in &self.tinder {
            w.f32(t.scale);
        }
        w.u8(self.settings.treats_real_time as u8);
        // Version 5: the time of day.
        w.u8(self.settings.time_of_day.index() as u8);
        w.0
    }

    /// A fire from saved bytes.
    pub fn load_bytes(bytes: &[u8]) -> Result<World, String> {
        let mut r = Reader(bytes, 0);
        // Tinder fuel as saved, kept until its saved size is read.
        let mut saved_fuel: Vec<f32> = Vec::new();
        if r.take(4)? != MAGIC {
            return Err("not a pyrenity save".into());
        }
        let version = r.u16()?;
        if version > VERSION {
            return Err("save from a newer version".into());
        }
        let time = r.f64()?;
        let next_id = r.u32()?;
        let seed = r.u64()?;
        let mut world = World::new(seed);
        world.time = time;
        world.set_next_id(next_id);
        world.settings.time_scale = r.f32()?;
        world.settings.auto_tend = r.u8()? != 0;
        world.air.draft = r.f32()?;
        let n = r.u16()? as usize;
        for _ in 0..n {
            let id = r.u32()?;
            let wood = Wood::from_index(r.u8()? as u32).ok_or("unknown wood")?;
            let shape = match r.u8()? {
                0 => Shape::Round,
                1 => Shape::Half,
                _ => Shape::Quarter,
            };
            let radius = r.f32()?;
            let length = r.f32()?;
            let seed = r.u32()?;
            let pos = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
            let rot = Quat::from_xyzw(r.f32()?, r.f32()?, r.f32()?, r.f32()?).normalize();
            let moisture = r.f32()?;
            let span = (r.f32()?, r.f32()?);
            let core_t = r.f32()?;
            let nu = r.u8()? as usize;
            let nv = r.u8()? as usize;
            let mut log = Log::new(id, wood, shape, radius, length, seed, moisture);
            if log.nu != nu || log.nv != nv {
                log.nu = nu;
                log.nv = nv;
                log.cells = vec![Cell::default(); nu * nv];
            }
            log.pos = pos;
            log.rot = rot;
            log.span = span;
            log.core_t = core_t;
            for c in &mut log.cells {
                c.t = r.q(1500.0)?;
                c.water = r.q(4.0)?;
                c.char_ = r.q(0.05)?;
                c.lost = r.q(0.12)?;
                c.bark = r.q(1.0)?;
                c.ash = r.q(1.0)?;
            }
            world.logs.push(log);
        }
        let n = r.u16()? as usize;
        for k in 0..n {
            let coal = r.q(1.0)?;
            let ash = r.q(1.0)?;
            let t = r.q(1500.0)?;
            if let Some(p) = world.coals.piles.get_mut(k) {
                p.coal = coal;
                p.ash = ash;
                p.t = t;
            }
        }
        if version >= 2 {
            for l in &mut world.logs {
                for c in &mut l.cells {
                    c.gas = r.f32()?.max(0.0);
                    c.flame = r.q(1.0)?;
                    c.glow = r.f32()?.max(0.0);
                }
            }
            let n = r.u16()? as usize;
            saved_fuel.clear();
            for _ in 0..n {
                let id = r.u32()?;
                let kind = crate::tinder::TinderKind::ALL
                    .get(r.u8()? as usize)
                    .copied()
                    .unwrap_or(crate::tinder::TinderKind::Paper);
                let pos = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
                let rot = Quat::from_xyzw(r.f32()?, r.f32()?, r.f32()?, r.f32()?).normalize();
                let seed = r.u32()?;
                let mut t = crate::tinder::Tinder::new(id, kind, pos, seed);
                t.rot = rot;
                let fuel = r.f32()?.max(0.0);
                saved_fuel.push(fuel);
                t.fuel = fuel.min(t.fuel0);
                t.flame = r.f32()?.clamp(0.0, 1.0);
                t.burnt = 1.0 - t.fuel / t.fuel0;
                world.tinder.push(t);
            }
            for k in 0..world.air.t.len() {
                world.air.t[k] = r.q(1500.0)?;
                world.air.o2[k] = r.q(1.5)?;
                world.air.up[k] = r.q(4.0)?;
            }
            for p in &mut world.coals.piles {
                p.glow = r.f32()?.max(0.0);
            }
        }
        if version >= 3 {
            let site = crate::site::Site::from_index(r.u8()? as u32).unwrap_or_default();
            world.set_site(site);
        }
        if version >= 4 {
            for (i, t) in world.tinder.iter_mut().enumerate() {
                let scale = r.f32()?.clamp(0.4, 3.0);
                let (rot, flame) = (t.rot, t.flame);
                let fuel = saved_fuel.get(i).copied().unwrap_or(t.fuel);
                *t = crate::tinder::Tinder::sized(t.id, t.kind, t.pos, t.seed, scale);
                t.rot = rot;
                t.fuel = fuel.min(t.fuel0);
                t.flame = flame;
                t.burnt = 1.0 - t.fuel / t.fuel0;
            }
            world.settings.treats_real_time = r.u8()? != 0;
        }
        if version >= 5 {
            world.settings.time_of_day =
                crate::site::TimeOfDay::from_index(r.u8()? as u32).unwrap_or_default();
        }
        Ok(world)
    }
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Bytes as base64 text, for keeping where only text fits.
pub fn to_base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        for k in 0..4 {
            if k <= chunk.len() {
                out.push(B64[((n >> (18 - 6 * k)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

pub fn from_base64(text: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let mut acc = 0u32;
    let mut bits = 0;
    for ch in text.bytes() {
        if ch == b'=' || ch.is_ascii_whitespace() {
            continue;
        }
        let v = B64.iter().position(|&c| c == ch).ok_or("bad save text")? as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Ok(out)
}
