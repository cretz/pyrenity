//! Where the viewer sits. By default on the rug, looking into the fire, framed so the
//! fireplace fills the screen whatever its shape.

use glam::{Mat4, Vec3};

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub eye: Vec3,
    pub target: Vec3,
    /// Vertical field of view, radians.
    pub fov_y: f32,
}

/// The part of the scene that should always be in view: the fireplace and a little
/// around it.
const FRAME_HALF_W: f32 = 1.25;
const FRAME_BOTTOM: f32 = -0.30;
const FRAME_TOP: f32 = 1.42;

impl Camera {
    /// On the rug, sitting, with the fireplace filling a screen of `aspect` (w / h).
    pub fn rug(aspect: f32) -> Camera {
        let base_fov = 38f32.to_radians();
        // Tall screens (a phone held upright) frame the firebox itself, a little low so
        // the dock does not cover it; wide ones the whole fireplace.
        let tall = ((1.0 - aspect) / 0.5).clamp(0.0, 1.0);
        let target = Vec3::new(0.0, 0.56 - 0.2 * tall, -0.1);
        let frame_half_w = FRAME_HALF_W - 0.55 * tall;
        // Pull back far enough for the frame box to fit both ways.
        let dir = Vec3::new(0.0, 0.08 + 0.1 * tall, 1.0).normalize();
        let half_h = (FRAME_TOP - FRAME_BOTTOM) * 0.5;
        let need_v = half_h / (base_fov * 0.5).tan();
        let need_h = frame_half_w / ((base_fov * 0.5).tan() * aspect);
        let dist = need_v.max(need_h).clamp(1.2, 4.5);
        Camera {
            eye: target + dir * dist,
            target,
            fov_y: base_fov,
        }
    }

    /// Where someone sits by a fire at `site`.
    pub fn seat(site: pyrenity_sim::site::Site, aspect: f32) -> Camera {
        match site {
            pyrenity_sim::site::Site::Hearth => Camera::rug(aspect),
            pyrenity_sim::site::Site::Castle => {
                // Further back: the great fireplace and its stone hood fill the view.
                let tall = ((1.0 - aspect) / 0.5).clamp(0.0, 1.0);
                let target = Vec3::new(0.0, 0.85 - 0.3 * tall, -0.2);
                let fov = 40f32.to_radians();
                let half_w = 1.6 - 0.75 * tall;
                let half_h: f32 = 1.05;
                let need_v = half_h / (fov * 0.5).tan();
                let need_h = half_w / ((fov * 0.5).tan() * aspect);
                let dir = Vec3::new(0.0, 0.1 + 0.1 * tall, 1.0).normalize();
                Camera {
                    eye: target + dir * need_v.max(need_h).clamp(2.0, 6.0),
                    target,
                    fov_y: fov,
                }
            }
            pyrenity_sim::site::Site::Campfire | pyrenity_sim::site::Site::Beach => {
                // On the ground, a little back from the stones, the whole ring in view.
                let tall = ((1.0 - aspect) / 0.5).clamp(0.0, 1.0);
                let target = Vec3::new(0.0, 0.3 - 0.08 * tall, -0.215);
                let dir = Vec3::new(0.0, 0.42 + 0.25 * tall, 1.0).normalize();
                let fov = 42f32.to_radians();
                let half_w = 0.75 - 0.2 * tall;
                let need_h = half_w / ((fov * 0.5).tan() * aspect);
                let dist = need_h.clamp(1.45, 4.0);
                Camera {
                    eye: target + dir * dist,
                    target,
                    fov_y: fov,
                }
            }
        }
    }

    pub fn view(&self) -> Mat4 {
        glam::camera::rh::view::look_at_mat4(self.eye, self.target, Vec3::Y)
    }

    pub fn proj(&self, aspect: f32) -> Mat4 {
        // Reverse depth: near is 1, far is 0, for precision.
        glam::camera::rh::proj::directx::perspective_infinite_reverse(self.fov_y, aspect, 0.05)
    }

    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        self.proj(aspect) * self.view()
    }

    /// The world ray through a point on screen, in [-1, 1] coordinates (y up).
    pub fn ray(&self, aspect: f32, ndc: glam::Vec2) -> (Vec3, Vec3) {
        let inv = self.view_proj(aspect).inverse();
        let near = inv.project_point3(Vec3::new(ndc.x, ndc.y, 1.0));
        let far = inv.project_point3(Vec3::new(ndc.x, ndc.y, 0.01));
        (near, (far - near).normalize())
    }
}

/// A camera people steer: it circles a point, nearer or farther, and the point itself can
/// be moved. It can go right up to the fire, or into the firebox to look from the back,
/// but never into a wall.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Rig {
    pub target: Vec3,
    /// Around the target, radians: 0 is from the room, looking at the fire.
    pub yaw: f32,
    /// Above the target, radians.
    pub pitch: f32,
    pub dist: f32,
    pub fov_y: f32,
    /// Where the fire is, for what the eye must stay out of.
    pub site: pyrenity_sim::site::Site,
}

impl Rig {
    /// Numbers a camera can use (one from another device is checked with this).
    pub fn sane(&self) -> bool {
        self.target.is_finite()
            && self.target.abs().max_element() <= 20.0
            && self.yaw.is_finite()
            && self.pitch.is_finite()
            && (0.01..=50.0).contains(&self.dist)
            && (0.05..=3.0).contains(&self.fov_y)
    }

    /// The rig that gives this camera.
    pub fn from_camera(c: &Camera, site: pyrenity_sim::site::Site) -> Rig {
        let d = c.eye - c.target;
        let dist = d.length().max(0.05);
        Rig {
            target: c.target,
            yaw: d.x.atan2(d.z),
            pitch: (d.y / dist).clamp(-1.0, 1.0).asin(),
            dist,
            fov_y: c.fov_y,
            site,
        }
    }

    pub fn camera(&self) -> Camera {
        let dir = Vec3::new(
            self.yaw.sin() * self.pitch.cos(),
            self.pitch.sin(),
            self.yaw.cos() * self.pitch.cos(),
        );
        let eye = keep_out_of_walls(self.target + dir * self.dist, self.site);
        Camera {
            eye,
            target: self.target,
            fov_y: self.fov_y,
        }
    }

    /// Circles around by a drag of (dx, dy) pixels.
    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.yaw -= dx * 0.006;
        self.pitch = (self.pitch + dy * 0.005).clamp(-0.35, 1.35);
    }

    /// Closer (factor below 1) or farther.
    pub fn zoom(&mut self, factor: f32) {
        let far = if self.site == pyrenity_sim::site::Site::Castle {
            6.0
        } else {
            4.5
        };
        self.dist = (self.dist * factor).clamp(0.12, far);
    }

    /// Slides the whole view by (dx, dy) pixels on a screen `height` pixels tall.
    pub fn pan(&mut self, dx: f32, dy: f32, height: f32) {
        let c = self.camera();
        let fwd = (c.target - c.eye).normalize_or(Vec3::NEG_Z);
        let right = fwd.cross(Vec3::Y).normalize_or(Vec3::X);
        let up = right.cross(fwd).normalize_or(Vec3::Y);
        let k = 2.0 * self.dist * (self.fov_y * 0.5).tan() / height.max(1.0);
        self.target += (-right * dx + up * dy) * k;
        self.target = self
            .target
            .clamp(Vec3::new(-1.3, 0.0, -0.4), Vec3::new(1.3, 1.6, 2.5));
    }
}

/// Keeps the eye in the room, or inside the firebox's opening, never in brick or plaster.
fn keep_out_of_walls(mut eye: Vec3, site: pyrenity_sim::site::Site) -> Vec3 {
    use pyrenity_sim::hearth::*;
    if site.outdoors() {
        // Outdoors: above the ground and not off into the trees.
        eye.y = eye.y.max(0.06);
        let flat = Vec3::new(eye.x, 0.0, eye.z + 0.215);
        if flat.length() > 4.0 {
            let f = flat.normalize() * 4.0;
            eye.x = f.x;
            eye.z = f.z - 0.215;
        }
        return eye;
    }
    eye.x = eye.x.clamp(-3.2, 3.2);
    eye.y = eye.y.clamp(ROOM_FLOOR + 0.08, 2.55);
    eye.z = eye.z.min(4.8);
    // Beside the chimney breast, the room goes back to the wall.
    let breast = if site == pyrenity_sim::site::Site::Castle {
        1.9
    } else {
        1.06
    };
    if eye.x.abs() > breast {
        eye.z = eye.z.max(crate::meshgen::WALL_Z + 0.06);
        return eye;
    }
    let fb = site.firebox().unwrap_or(Firebox::HEARTH);
    if eye.z < 0.04 {
        // Behind the face of the chimney breast: only inside the firebox.
        let m = 0.05;
        eye.z = eye.z.max(-fb.depth + m);
        eye.y = eye.y.clamp(m, fb.opening_h - m);
        let hw = fb.half_width_at(eye.z.min(0.0)) - m;
        eye.x = eye.x.clamp(-hw, hw);
    }
    eye
}
