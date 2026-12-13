//! Logs as solid bodies: they rest, roll, tumble and get pushed by the poker. Rapier does
//! the work. The physics world is rebuilt from the logs whenever it is missing (after an
//! undo, say), so snapshots only need the logs' poses.

use std::collections::BTreeMap;

use glam::{Quat, Vec3};
use rapier3d::prelude::*;

use crate::hearth::*;
use crate::log::{Log, outline};

fn v(p: Vec3) -> Vector {
    Vector::new(p.x, p.y, p.z)
}

fn g(p: Vector) -> Vec3 {
    Vec3::new(p.x, p.y, p.z)
}

fn rq(q: Quat) -> Rotation {
    Rotation::from_xyzw(q.x, q.y, q.z, q.w)
}

fn gq(q: Rotation) -> Quat {
    Quat::from_xyzw(q.x, q.y, q.z, q.w)
}

/// The poker's shape: a thin rod from its tip back along its length.
pub const POKER_LEN: f32 = 0.55;
pub const POKER_R: f32 = 0.009;

struct Body {
    handle: RigidBodyHandle,
    collider: ColliderHandle,
    /// Share of the log left when its collider was made.
    made_at: f32,
}

#[derive(Default)]
pub struct Physics {
    world: Option<PhysicsWorld>,
    /// By log id, in order: bodies are made and dropped in the same order on every
    /// device, so a shared fire moves the same everywhere.
    bodies: BTreeMap<u32, Body>,
    tool: Option<RigidBodyHandle>,
    site: crate::site::Site,
    /// Unseen props holding things up while a fire is built (where a teepee's sticks
    /// meet), as they are now.
    props: Vec<(Vec3, f32)>,
    prop_bodies: Vec<RigidBodyHandle>,
}

/// A snapshot keeps no physics: it is rebuilt from the logs when next needed.
impl Clone for Physics {
    fn clone(&self) -> Physics {
        Physics::for_site(self.site)
    }
}

/// A convex shape for a log: its outline at both ends, burned back.
fn log_collider(log: &Log) -> ColliderBuilder {
    let half = log.length * 0.5;
    let shrink = 0.55 + 0.45 * log.remaining();
    let mut pts = Vec::new();
    for (x, v_end) in [(-half, 0.0f32), (half, 1.0)] {
        let r = log.radius * log.taper_at(v_end) * shrink;
        for k in 0..14 {
            let (p, _, _) = outline(log.shape, &log.form, k as f32 / 14.0);
            pts.push(Vector::new(x, p.x * r, p.y * r));
        }
    }
    let density = log.wood.params().density * (0.4 + 0.6 * log.remaining());
    ColliderBuilder::convex_hull(&pts)
        .unwrap_or_else(|| ColliderBuilder::capsule_x(half, log.radius * shrink))
        .density(density)
        .friction(0.85)
        .restitution(0.05)
}

impl Physics {
    /// Empty, for a site (built when first needed).
    pub fn for_site(site: crate::site::Site) -> Physics {
        Physics {
            site,
            ..Physics::default()
        }
    }

    fn build(&mut self) -> &mut PhysicsWorld {
        if self.world.is_none() {
            let mut w = PhysicsWorld::default();
            w.integration_parameters.dt = crate::MOTION_STEP;
            let fixed = |w: &mut PhysicsWorld, c: ColliderBuilder| {
                let body = w.insert_body(RigidBodyBuilder::fixed());
                w.insert_collider(c.friction(0.9), Some(body));
            };
            if self.site.outdoors() {
                // The ground, with the fire pit dug into it.
                fixed(&mut w, pit_ground());
                fixed(
                    &mut w,
                    ColliderBuilder::cuboid(3.0, 0.05, 3.0).translation(Vector::new(
                        0.0,
                        -crate::site::PIT_DEPTH - 0.06,
                        0.5,
                    )),
                );
                build_ring(&mut w, fixed);
                self.world = Some(w);
                self.bodies.clear();
                self.tool = None;
                self.prop_bodies.clear();
                self.props.clear();
                return self.world.as_mut().expect("just built");
            }
            let fb = self.site.firebox().unwrap_or(Firebox::HEARTH);
            // Firebox floor, hearth and room floor.
            fixed(
                &mut w,
                ColliderBuilder::cuboid(3.0, 0.05, 3.0).translation(Vector::new(0.0, -0.05, 0.5)),
            );
            // Back wall.
            fixed(
                &mut w,
                ColliderBuilder::cuboid(1.0, 1.0, 0.05).translation(Vector::new(
                    0.0,
                    1.0,
                    -fb.depth - 0.05,
                )),
            );
            // Splayed side walls.
            for s in [-1.0f32, 1.0] {
                let a = Vec3::new(s * fb.back_half_w, 0.0, -fb.depth);
                let b = Vec3::new(s * fb.front_half_w, 0.0, 0.0);
                let dir = (b - a).normalize();
                let yaw = dir.x.atan2(dir.z);
                let out = Vec3::new(s * dir.z, 0.0, -s * dir.x);
                let center = (a + b) * 0.5 + out * 0.05 + Vec3::Y;
                let c = ColliderBuilder::cuboid(0.05, 1.0, (b - a).length() * 0.5 + 0.05)
                    .translation(v(center))
                    .rotation(Vector::new(0.0, yaw, 0.0));
                fixed(&mut w, c);
            }
            // Grate: bars front to back, the raised back, and the front rail.
            let n = 9;
            for i in 0..n {
                let x = -fb.grate_half_w + i as f32 / (n - 1) as f32 * fb.grate_half_w * 2.0;
                fixed(
                    &mut w,
                    ColliderBuilder::capsule_from_endpoints(
                        Vector::new(x, fb.grate_y, fb.grate_front + 0.015),
                        Vector::new(x, fb.grate_y, fb.grate_back),
                        0.011,
                    ),
                );
                fixed(
                    &mut w,
                    ColliderBuilder::capsule_from_endpoints(
                        Vector::new(x, fb.grate_y, fb.grate_back),
                        Vector::new(x, fb.grate_y + 0.16, fb.grate_back - 0.05),
                        0.011,
                    ),
                );
            }
            // The firebox's front edge: a low step, so nothing rolls out onto the hearth.
            fixed(
                &mut w,
                ColliderBuilder::cuboid(fb.front_half_w, 0.015, 0.01)
                    .translation(Vector::new(0.0, 0.015, 0.0)),
            );
            // An iron lip under the grate's front, so nothing slides out underneath.
            fixed(
                &mut w,
                ColliderBuilder::cuboid(fb.grate_half_w + 0.02, fb.grate_y * 0.5, 0.004)
                    .translation(Vector::new(0.0, fb.grate_y * 0.5, fb.grate_front + 0.02)),
            );
            // Cross bars, so sticks lying along the bars do not slip through, and a low
            // front rail under the high one.
            for z in [fb.grate_front - 0.09, fb.grate_back + 0.09, fb.grate_front] {
                fixed(
                    &mut w,
                    ColliderBuilder::capsule_from_endpoints(
                        Vector::new(-fb.grate_half_w, fb.grate_y + 0.004, z),
                        Vector::new(fb.grate_half_w, fb.grate_y + 0.004, z),
                        0.009,
                    ),
                );
            }
            fixed(
                &mut w,
                ColliderBuilder::capsule_from_endpoints(
                    Vector::new(-fb.grate_half_w - 0.02, fb.rail_y(), fb.grate_front),
                    Vector::new(fb.grate_half_w + 0.02, fb.rail_y(), fb.grate_front),
                    0.014,
                ),
            );
            // An unseen screen across the opening: a friendly fire never drops a log onto
            // the hearth. (Logs carried out by hand pass through it.)
            fixed(
                &mut w,
                ColliderBuilder::cuboid(fb.front_half_w, 0.25, 0.01)
                    .translation(Vector::new(0.0, 0.25, 0.02)),
            );
            self.world = Some(w);
            self.bodies.clear();
            self.tool = None;
            self.prop_bodies.clear();
            self.props.clear();
        }
        self.world.as_mut().expect("just built")
    }

    /// Makes bodies for new logs, drops those of gone ones, refits burned ones, and
    /// moves bodies for logs set down somewhere new.
    pub fn sync_in(&mut self, logs: &mut [Log]) {
        self.build();
        let live: std::collections::HashSet<u32> = logs.iter().map(|l| l.id).collect();
        let gone: Vec<u32> = self
            .bodies
            .keys()
            .filter(|id| !live.contains(id))
            .copied()
            .collect();
        for id in gone {
            if let (Some(b), Some(w)) = (self.bodies.remove(&id), self.world.as_mut()) {
                w.remove_body(b.handle);
            }
        }
        for log in logs.iter_mut() {
            let w = self.world.as_mut().expect("built");
            match self.bodies.get_mut(&log.id) {
                None => {
                    let rb = RigidBodyBuilder::dynamic()
                        .translation(v(log.pos))
                        .rotation(rq(log.rot).to_scaled_axis())
                        .linear_damping(0.3)
                        .angular_damping(0.8)
                        .can_sleep(true);
                    let handle = w.insert_body(rb);
                    let collider = w.insert_collider(log_collider(log), Some(handle));
                    self.bodies.insert(
                        log.id,
                        Body {
                            handle,
                            collider,
                            made_at: log.remaining(),
                        },
                    );
                    log.placed = false;
                }
                Some(b) => {
                    if log.placed {
                        if let Some(rb) = w.bodies.get_mut(b.handle) {
                            rb.set_translation(v(log.pos), true);
                            rb.set_rotation(rq(log.rot), true);
                            rb.set_linvel(Vector::ZERO, true);
                            rb.set_angvel(Vector::ZERO, true);
                        }
                        log.placed = false;
                    }
                    let rem = log.remaining();
                    if b.made_at - rem > 0.04 {
                        w.remove_collider(b.collider);
                        b.collider = w.insert_collider(log_collider(log), Some(b.handle));
                        b.made_at = rem;
                    }
                    if let Some(rb) = w.bodies.get_mut(b.handle) {
                        let kin = log.held;
                        let is_kin = rb.body_type() == RigidBodyType::KinematicPositionBased;
                        if kin && !is_kin {
                            rb.set_body_type(RigidBodyType::KinematicPositionBased, true);
                        } else if !kin && is_kin {
                            rb.set_body_type(RigidBodyType::Dynamic, true);
                        }
                        if kin {
                            rb.set_next_kinematic_position(Pose::from_parts(
                                v(log.pos),
                                rq(log.rot),
                            ));
                        }
                    }
                }
            }
        }
    }

    /// Sets the unseen props (center, radius). Only rebuilt when they change.
    pub fn set_props(&mut self, props: &[(Vec3, f32)]) {
        if props == self.props.as_slice() && self.world.is_some() {
            return;
        }
        self.build();
        let w = self.world.as_mut().expect("built");
        for h in self.prop_bodies.drain(..) {
            w.remove_body(h);
        }
        for &(c, r) in props {
            let h = w.insert_body(RigidBodyBuilder::fixed().translation(v(c)));
            w.insert_collider(ColliderBuilder::ball(r).friction(1.0), Some(h));
            self.prop_bodies.push(h);
        }
        self.props = props.to_vec();
    }

    /// Moves the poker (tip and direction back along it), or takes it away.
    pub fn set_tool(&mut self, tool: Option<(Vec3, Vec3)>) {
        let current = self.tool;
        let w = self.build();
        match (tool, current) {
            (Some((tip, back)), None) => {
                let center = tip + back * (POKER_LEN * 0.5);
                let rot = Quat::from_rotation_arc(Vec3::Y, back);
                let rb = RigidBodyBuilder::kinematic_position_based()
                    .translation(v(center))
                    .rotation(rq(rot).to_scaled_axis());
                let h = w.insert_body(rb);
                w.insert_collider(
                    ColliderBuilder::capsule_y(POKER_LEN * 0.5, POKER_R).friction(0.6),
                    Some(h),
                );
                self.tool = Some(h);
            }
            (Some((tip, back)), Some(h)) => {
                let center = tip + back * (POKER_LEN * 0.5);
                let rot = Quat::from_rotation_arc(Vec3::Y, back);
                if let Some(rb) = w.bodies.get_mut(h) {
                    rb.set_next_kinematic_position(Pose::from_parts(v(center), rq(rot)));
                }
            }
            (None, Some(h)) => {
                w.remove_body(h);
                self.tool = None;
            }
            (None, None) => {}
        }
    }

    /// Gives a log a spin around its length (for rolling it), radians per second.
    pub fn spin(&mut self, id: u32, axis: Vec3, rate: f32, lift: Vec3) {
        let Some(b) = self.bodies.get(&id) else {
            return;
        };
        let Some(w) = self.world.as_mut() else { return };
        if let Some(rb) = w.bodies.get_mut(b.handle) {
            rb.set_angvel(v(axis * rate), true);
            rb.set_linvel(v(lift), true);
        }
    }

    pub fn step(&mut self) {
        let w = self.build();
        w.step();
    }

    /// Copies body poses back to the logs.
    pub fn sync_out(&self, logs: &mut [Log]) {
        let Some(w) = &self.world else { return };
        for log in logs.iter_mut() {
            if log.held {
                continue;
            }
            if let Some(b) = self.bodies.get(&log.id)
                && let Some(rb) = w.bodies.get(b.handle)
            {
                log.pos = g(rb.translation());
                log.rot = gq(*rb.rotation()).normalize();
                // Somehow out of the room: put it back in the fire.
                if log.pos.y < -1.0 || !log.pos.is_finite() {
                    log.pos = Vec3::new(0.0, 0.3, -0.2);
                }
            }
        }
    }

    /// Whether everything has come to rest.
    pub fn resting(&self) -> bool {
        let Some(w) = &self.world else { return true };
        self.bodies.values().all(|b| {
            w.bodies
                .get(b.handle)
                .is_none_or(|rb| rb.is_sleeping() || rb.linvel().length() < 0.01)
        })
    }
}

/// A campfire's ring of stones, and an unseen fence just inside them so wood never rolls
/// out of the fire.
fn build_ring(w: &mut PhysicsWorld, fixed: impl Fn(&mut PhysicsWorld, ColliderBuilder)) {
    use crate::site::{BED_CENTER, RING_INSIDE, RING_RADIUS};
    let n = 16;
    for k in 0..n {
        let a = k as f32 / n as f32 * std::f32::consts::TAU;
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        let stone = BED_CENTER + d * RING_RADIUS + Vec3::Y * 0.035;
        fixed(w, ColliderBuilder::ball(0.07).translation(v(stone)));
    }
    let n = 28;
    for k in 0..n {
        let a = k as f32 / n as f32 * std::f32::consts::TAU;
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        let p = BED_CENTER + d * (RING_INSIDE + 0.035);
        fixed(
            w,
            ColliderBuilder::capsule_from_endpoints(v(p), v(p + Vec3::Y * 0.5), 0.02),
        );
    }
}

/// The ground round a campfire as a mesh: flat, with the shallow pit dug in the middle.
fn pit_ground() -> ColliderBuilder {
    use crate::site::{BED_CENTER, Site};
    let rings = 14;
    let segs = 32;
    let mut verts = vec![v(Vec3::new(
        BED_CENTER.x,
        Site::Campfire.ground_y(BED_CENTER.x, BED_CENTER.z),
        BED_CENTER.z,
    ))];
    for i in 1..=rings {
        let r = 1.6 * (i as f32 / rings as f32).powf(1.4);
        for j in 0..segs {
            let a = j as f32 / segs as f32 * std::f32::consts::TAU;
            let (x, z) = (BED_CENTER.x + a.cos() * r, BED_CENTER.z + a.sin() * r);
            verts.push(v(Vec3::new(x, Site::Campfire.ground_y(x, z), z)));
        }
    }
    let mut tris = Vec::new();
    for j in 0..segs {
        let a = 1 + j;
        let b = 1 + (j + 1) % segs;
        tris.push([0, b as u32, a as u32]);
    }
    for i in 0..rings - 1 {
        for j in 0..segs {
            let a = 1 + i * segs + j;
            let b = 1 + i * segs + (j + 1) % segs;
            let c = a + segs;
            let d = b + segs;
            tris.push([a as u32, b as u32, d as u32]);
            tris.push([a as u32, d as u32, c as u32]);
        }
    }
    ColliderBuilder::trimesh(verts, tris).unwrap_or_else(|_| {
        ColliderBuilder::cuboid(3.0, 0.05, 3.0).translation(Vector::new(0.0, -0.05, 0.5))
    })
}
