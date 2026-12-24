//! The cameras that show the walker: from behind (F2) and from the front (F3).
//!
//! Both turn about the walker with the mouse and the arrows and come nearer with the wheel; the
//! walker goes the way the camera looks. The camera is placed for every picture, not every tick,
//! round the body as the picture shows it. It keeps out of scenery and off the ground the way the
//! bus's outside camera does (`omsi_scene::camera_arm`), and out of the vehicles; inside a bus it
//! stays inside, under the roof of the deck one is on.

use super::*;
use omsi_scene::camera_arm::{free_length_with, Clear, SpringArm};
use omsi_sim::VehicleInstance;

/// How far off the camera starts, from behind and from the front, and may go (m). At the usual
/// 60 degrees the whole body is in the picture from behind, from the front it is all from the
/// hat to the knees; the wheel goes on to the face there.
const FAR: [f32; 2] = [2.6, 1.35];
const NEAREST: [f32; 2] = [1.2, 0.6];
const FARTHEST: f32 = 6.0;
/// How far it looks up and down (degrees).
pub(super) const PITCH: (f32, f32) = (-75.0, 35.0);
/// Where it starts: a little over the shoulder, level with the face.
const PITCH_BEHIND: f32 = -9.0;
const PITCH_FRONT: f32 = -3.0;
/// Beside the walker's back, so that one sees where they go (m).
const SHOULDER: f64 = 0.3;
/// How much of the eyes' height it turns about: from behind; from the front as near as it goes
/// (the face), where it starts, and from far away (the middle of the body).
const ABOUT: f64 = 0.72;
const ABOUT_FRONT: [(f64, f64); 3] = [(0.65, 0.98), (1.35, 0.8), (3.0, 0.66)];
/// How quickly the camera follows the player's hand and the walker (1/s), and how long it takes
/// to swing from behind to the front (s): it starts slowly and is at `TURN` at the end.
const TURN: f32 = 18.0;
const FOLLOW: f64 = 13.0;
const CLIMB: f64 = 7.0;
const SWING_FOR: f32 = 0.9;
/// The camera moves out of the eyes over so many seconds.
const OPEN: f32 = 0.45;
/// Nearer than this the walker is not drawn: one would look out of the inside of their head (m).
const INSIDE: f32 = 0.42;
/// Clear of a vehicle's sides, and of the walls of the bus one is in (m).
const OFF_VEHICLE: f64 = 0.2;
const OFF_WALL: f64 = 0.14;

/// The camera that shows the walker, from picture to picture.
#[derive(Debug, Clone)]
pub(crate) struct Follow {
    far: [f32; 2],
    pitch: f32,
    /// Seconds left of the swing from one side to the other.
    swing: f32,
    /// How far out of the eyes it is (0 … 1), and how far round to the front.
    open: f32,
    front: f32,
    /// What it turns about as drawn, and in which bus.
    about: Option<(Option<BusId>, DVec3)>,
    side: f64,
    /// How far off the front camera is as far as its height goes (m).
    height: f32,
    arm: SpringArm,
    /// As long as this in the last picture (m).
    len: f32,
}

impl Default for Follow {
    fn default() -> Self {
        Follow { far: FAR, pitch: 0.0, swing: 0.0, open: 1.0, front: 0.0, about: None, side: SHOULDER, height: FAR[1], arm: SpringArm::default(), len: FAR[0] }
    }
}

/// The walker as the picture shows them.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Body {
    pub feet: DVec3,
    /// The eyes' height over the feet, on the knees less.
    pub eyes: f64,
    /// The bus they are in.
    pub aboard: Option<BusId>,
}

/// Where the camera is.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Placed {
    pub at: DVec3,
    pub yaw: f32,
    pub pitch: f32,
}

/// The way of a camera's arm: the ray's start, its direction, right and up beside it, how far.
pub(crate) struct Ray {
    pub from: DVec3,
    pub dir: DVec3,
    pub right: DVec3,
    pub up: DVec3,
    pub far: f64,
}

/// What the camera may not go through.
pub(crate) struct Obstacles<'a> {
    pub world: Option<&'a crate::scene::World>,
    /// The vehicles about (not the one one is in).
    pub boxes: &'a [Obb],
    /// The bus one is in, as drawn.
    pub inside: Option<&'a VehicleInstance>,
}

impl Obstacles<'_> {
    /// How far the way is clear for somebody standing at `feet`.
    fn free(&self, ray: &Ray, feet: DVec3) -> f64 {
        if let Some(v) = self.inside {
            return inside_free(v, ray, feet);
        }
        let mut free = ray.far;
        if let Some(w) = self.world {
            free = free_length_with(w, ray.from, ray.dir, ray.right, ray.up, free, Clear::WALKER);
        }
        self.boxes.iter().filter_map(|o| enters(o, ray.from, ray.dir, OFF_VEHICLE)).fold(free, f64::min).max(0.0)
    }
}

/// The parameters at which a ray enters and leaves a box about the origin.
fn slab(o: DVec3, d: DVec3, half: DVec3) -> Option<(f64, f64)> {
    let (mut t0, mut t1) = (f64::MIN, f64::MAX);
    for k in 0..3 {
        if d[k].abs() < 1e-9 {
            if o[k].abs() > half[k] {
                return None;
            }
            continue;
        }
        let (a, b) = ((-half[k] - o[k]) / d[k], (half[k] - o[k]) / d[k]);
        t0 = t0.max(a.min(b));
        t1 = t1.min(a.max(b));
    }
    (t0 <= t1).then_some((t0, t1))
}

/// How far a ray goes until it comes within `off` of box `o`; `None` when it never does, or
/// starts there and goes away from it.
fn enters(o: &Obb, from: DVec3, dir: DVec3, off: f64) -> Option<f64> {
    let (s, c) = o.heading.sin_cos();
    let flat = |v: DVec3| DVec3::new(v.x * c - v.y * s, v.x * s + v.y * c, v.z);
    let centre = o.center.extend((o.z0 + o.z1) * 0.5);
    let half = o.half.extend((o.z1 - o.z0) * 0.5) + DVec3::splat(off);
    let (at, d) = (flat(from - centre), flat(dir));
    let (t0, t1) = slab(at, d, half)?;
    if t0 >= 0.0 {
        return Some(t0);
    }
    if t1 < 0.0 {
        return None;
    }
    // (close by its side already: not through it all the same)
    slab(at, d, half - DVec3::splat(off)).filter(|t| t.0 >= 0.0).map(|_| 0.0)
}

/// How far a ray from inside vehicle `v` goes until it comes to a wall of the part it starts in,
/// to the floor or the ceiling of the deck `feet` stand on.
fn inside_free(v: &VehicleInstance, ray: &Ray, feet: DVec3) -> f64 {
    let parts = std::iter::once((v.position, v.body_rotation(), v.ty.def.bounding_box)).chain(v.trailers.iter().map(|t| (t.position, t.body_rotation(), t.ty.def.bounding_box)));
    let mut best: Option<(f64, f64)> = None;
    for (at, rot, bb) in parts {
        let Some(bb) = bb else { continue };
        let inv = rot.inverse();
        let local = |p: DVec3| inv.transform_vector3((p - at).as_vec3()).as_dvec3();
        let floor = local(feet).z;
        let (lo, hi) = (floor + 0.2, (bb[5] as f64 + bb[2] as f64 * 0.5 - 0.2).min(floor + 2.05));
        let centre = DVec3::new(bb[3] as f64, bb[4] as f64, (lo + hi) * 0.5);
        let half = DVec3::new(bb[0] as f64 * 0.5 - OFF_WALL, bb[1] as f64 * 0.5 - OFF_WALL, ((hi - lo) * 0.5).max(0.1));
        let from = local(ray.from) - centre;
        // the part it is deepest in
        let deep = (half - from.abs()).min_element();
        if best.is_some_and(|b| b.0 >= deep) {
            continue;
        }
        let dir = inv.transform_vector3(ray.dir.as_vec3()).as_dvec3();
        let far = slab(from.clamp(-half, half), dir, half).map_or(0.0, |t| t.1);
        best = Some((deep, far));
    }
    best.map_or(ray.far, |b| b.1.clamp(0.0, ray.far))
}

/// How much of the eyes' height the camera in front turns about from `far` m.
fn about_front(far: f64) -> f64 {
    let k = if far < ABOUT_FRONT[1].0 { 0 } else { 1 };
    let ((a, x), (b, y)) = (ABOUT_FRONT[k], ABOUT_FRONT[k + 1]);
    x + (y - x) * ((far - a) / (b - a)).clamp(0.0, 1.0)
}

fn ease(dt: f32, rate: f32) -> f32 {
    1.0 - (-dt * rate).exp()
}

impl Follow {
    /// The wheel: nearer, farther.
    fn zoom(&mut self, front: bool, amount: f32) {
        let far = &mut self.far[front as usize];
        *far = (*far * (-amount * 0.12).exp()).clamp(NEAREST[front as usize], FARTHEST);
    }

    /// A camera where it belongs at once (`OMSI_FOOT_DEMO`), `far` m off if not as usual.
    pub(crate) fn in_place(front: bool, pitch: f32, far: Option<f32>) -> Follow {
        Follow { far: far.map_or(FAR, |f| [f; 2]), pitch, front: front as u8 as f32, height: far.unwrap_or(FAR[1]), ..Default::default() }
    }

    /// So near that the walker is not to be drawn?
    pub(crate) fn too_near(&self) -> bool {
        self.len < INSIDE
    }

    /// How quickly it goes where the player has turned it (1/s).
    fn rate(&self) -> f32 {
        TURN * (1.0 - self.swing / SWING_FOR).clamp(0.0, 1.0)
    }

    /// Start over: out of the eyes (`from_eyes`), or at once where it belongs.
    fn start(&mut self, from_eyes: bool, front: bool, pitch: f32) {
        *self = Follow { far: self.far, height: self.far[1], pitch, open: if from_eyes { 0.0 } else { 1.0 }, front: front as u8 as f32, len: 0.0, ..Follow::default() };
    }

    /// The picture's camera, `yaw` and `pitch` as the player has turned it (`yaw` eased already).
    pub(crate) fn place(&mut self, front: bool, yaw: f32, pitch: f32, body: &Body, obstacles: &Obstacles, dt: f32) -> Placed {
        self.swing = (self.swing - dt).max(0.0);
        self.open = (self.open + dt / OPEN).min(1.0);
        self.pitch += (pitch - self.pitch) * ease(dt, self.rate());
        self.front += (front as u8 as f32 - self.front) * ease(dt, self.rate());
        // (the wheel: up to the face as the camera comes nearer, at the arm's pace)
        self.height += (self.far[1] - self.height) * ease(dt, 7.0);
        let round = self.front as f64;
        // --- what it turns about: a little behind the walker on the ground, with the bus aboard one
        let want = body.feet + DVec3::Z * body.eyes * (ABOUT + (about_front(self.height as f64) - ABOUT) * round);
        let about = match self.about {
            Some((bus, was)) if bus == body.aboard && bus.is_none() && (want - was).length() < 3.0 => {
                let d = want - was;
                let (k, kz) = (1.0 - (-dt as f64 * FOLLOW).exp(), 1.0 - (-dt as f64 * CLIMB).exp());
                let to = DVec3::new(was.x + d.x * k, was.y + d.y * k, was.z + d.z * kz);
                // (never so far off that they run out of the picture)
                want + (to - want).clamp_length_max(0.45)
            }
            _ => want,
        };
        self.about = Some((body.aboard, about));
        // --- the arm
        let (y, p) = ((yaw as f64).to_radians(), (self.pitch as f64).to_radians());
        let ahead = DVec3::new(y.sin() * p.cos(), y.cos() * p.cos(), p.sin());
        let right = DVec3::new(y.cos(), -y.sin(), 0.0);
        let up = right.cross(ahead);
        // over the shoulder, as far as there is room beside the walker
        let open = (self.open * self.open * (3.0 - 2.0 * self.open)) as f64;
        let beside = SHOULDER * (1.0 - round) * open;
        let room = if beside > 0.01 { obstacles.free(&Ray { from: about, dir: right, right: ahead, up: DVec3::Z, far: beside }, body.feet) } else { beside };
        self.side = if room < self.side { room } else { self.side + (room - self.side) * ease(dt, 5.0) as f64 };
        let from = about + right * self.side;
        let far = self.far[0] + (self.far[1] - self.far[0]) * self.front;
        let want = far * open as f32;
        let free = obstacles.free(&Ray { from, dir: -ahead, right, up, far: want as f64 }, body.feet) as f32;
        // (it eases in and out, but never into what is in the way)
        let len = self.arm.update(want, free, from, dt).min(free + 0.12);
        self.len = len;
        Placed { at: from - ahead * len as f64, yaw, pitch: self.pitch }
    }
}

impl OnFoot {
    /// How far the player may look up and down.
    pub(super) fn pitch_range(&self) -> (f32, f32) {
        if self.cam.follows() { PITCH } else { super::orbit::PITCH }
    }

    /// F2 and F3: the camera behind the walker or in front of them; the key again puts it
    /// straight behind (in front) once more.
    pub(crate) fn show_from(&mut self, cam: FootCam) {
        let front = cam == FootCam::Front;
        let was = std::mem::replace(&mut self.cam, cam);
        self.yaw = (self.heading + if front { 180.0 } else { 0.0 }).rem_euclid(360.0) as f32;
        self.pitch = if front { PITCH_FRONT } else { PITCH_BEHIND };
        if was.follows() {
            self.follow.swing = SWING_FOR;
        } else {
            // (out of the eyes backwards; in front of them it is there at once: on its way it
            // would look out of the inside of the head)
            self.follow.start(was == FootCam::First && !front, front, self.pitch);
            self.eye_yaw = self.yaw;
        }
        (self.settle, self.lag) = (0.0, DVec3::ZERO);
    }

    /// F1: out of the walker's own eyes again.
    pub(crate) fn look_out(&mut self) {
        if self.cam.follows() {
            // (where they face, not where the camera looked them in the face from)
            if self.cam == FootCam::Front || self.seat.is_some() {
                self.yaw = self.heading.rem_euclid(360.0) as f32;
            }
            self.eye_yaw = self.yaw;
            self.pitch = self.pitch.clamp(-30.0, 20.0);
        }
        self.cam = FootCam::First;
        self.eye = None;
    }

    /// The camera of a picture that shows the walker.
    pub(crate) fn film(&mut self, body: &Body, obstacles: &Obstacles, dt: f32) -> Placed {
        self.eye_yaw = (self.eye_yaw + wrap(self.yaw as f64 - self.eye_yaw as f64) as f32 * ease(dt, self.follow.rate())).rem_euclid(360.0);
        let (yaw, pitch) = (self.eye_yaw, self.pitch);
        self.follow.place(self.cam == FootCam::Front, yaw, pitch, body, obstacles, dt)
    }

    /// The walker as drawn: `feet` in the picture, the eyes' height as `h` has it.
    pub(crate) fn body(&self, h: &Humans, feet: DVec3) -> Body {
        // (`avatar_body` has both of the last tick; on a seat the eyes are where one sits)
        let eyes = h.avatar_body(AVATAR_KEY).map_or(1.55, |(at, _, eye)| (eye.z - at.z).clamp(0.6, 2.2)) - if self.seat.is_some() { 0.0 } else { self.crouch as f64 * KNEEL_DROP * 0.75 };
        Body { feet, eyes, aboard: self.seat.map(|s| s.0).or(self.inside.map(|i| i.0)) }
    }
}

impl App {
    /// The wheel on foot, seen from outside: the camera nearer or farther. `false` in the other
    /// views.
    pub(crate) fn foot_zoom(&mut self, amount: f32) -> bool {
        let Some(f) = self.session.on_foot.as_mut().filter(|f| f.cam.follows()) else { return false };
        f.follow.zoom(f.cam == FootCam::Front, amount);
        true
    }

    /// The walker is seen from outside (F2, F3)?
    pub(crate) fn foot_followed(&self) -> bool {
        self.view == "foot" && self.session.on_foot.as_ref().is_some_and(|f| f.cam.follows())
    }

    /// The camera that shows the walker, for the picture about to be drawn: everything stands
    /// where the picture has it.
    pub(crate) fn foot_camera(&mut self, dt: f32) {
        if !self.foot_followed() {
            return;
        }
        let (Some(f), Some(h), Some(cam)) = (self.session.on_foot.as_mut(), self.session.humans.as_ref(), self.camera.as_mut()) else { return };
        let Some(id) = h.avatars.get(&AVATAR_KEY) else { return };
        let feet = self.gfx.sim_view.people.drawn(*id).map_or(f.pos + DVec3::Z * f.lift, |d| d.at);
        let body = f.body(h, feet);
        let traffic = self.session.traffic.as_ref();
        let inside = body.aboard.and_then(|b| match b {
            BusId::Player => self.player.as_ref().map(|p| &p.vehicle),
            BusId::Ai(id) => match crate::humans::remote_bus_player(id) {
                Some(who) => self.net.remotes.remotes.get(&who).map(|r| r.vehicle()),
                None => {
                    let placed = || self.session.placed.iter().find(|q| crate::humans::placed_bus_id(q.uid) == id).map(|q| &q.vehicle);
                    traffic.and_then(|t| t.cars.iter().find(|c| c.id == id)).map(|c| &c.vehicle).or_else(placed)
                }
            },
        });
        let boxes = if inside.is_some() { Vec::new() } else { vehicle_boxes(feet.truncate(), 30.0, self.player.as_ref(), &self.session.placed, traffic, &self.net.remotes) };
        let placed = f.film(&body, &Obstacles { world: self.world.as_deref(), boxes: &boxes, inside }, dt);
        cam.position = placed.at;
        cam.yaw = placed.yaw;
        cam.pitch = placed.pitch;
        cam.roll += (0.0 - cam.roll) * ease(dt, TURN);
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::walker;
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn body() -> Body {
        Body { feet: DVec3::new(100.0, 200.0, 5.0), eyes: 1.5, aboard: None }
    }

    /// A wall: a box 10 m long, its near face `off` m south of the walker.
    fn wall(off: f64) -> Obb {
        Obb { center: DVec2::new(100.0, 200.0 - off - 0.5), half: DVec2::new(5.0, 0.5), heading: 0.0, z0: 4.0, z1: 9.0, velocity: DVec2::ZERO, mass: 0.0, pole: None, id: -1 }
    }

    fn run(f: &mut OnFoot, boxes: &[Obb], secs: f32) -> Placed {
        let mut p = None;
        for _ in 0..(secs / DT) as usize {
            p = Some(f.film(&body(), &Obstacles { world: None, boxes, inside: None }, DT));
        }
        p.unwrap()
    }

    #[test]
    fn it_stands_behind_and_in_front_and_looks_at_the_walker() {
        let mut f = walker();
        f.show_from(FootCam::Behind);
        // (facing north: the camera south of them, over the right shoulder, looking north)
        let p = run(&mut f, &[], 1.5);
        let d = p.at - body().feet;
        assert!((-2.75..-2.4).contains(&d.y) && (0.2..0.4).contains(&d.x) && (1.3..1.7).contains(&d.z), "{d}");
        assert!(wrap(p.yaw as f64).abs() < 0.5 && p.pitch < 0.0);
        f.show_from(FootCam::Front);
        // round to the front without a jump
        let mut last = p.at;
        for _ in 0..120 {
            let q = f.film(&body(), &Obstacles { world: None, boxes: &[], inside: None }, DT);
            assert!((q.at - last).length() < 0.6, "a jump of {}", (q.at - last).length());
            last = q.at;
        }
        let d = last - body().feet;
        assert!((1.2..1.5).contains(&d.y) && d.x.abs() < 0.1 && (1.1..1.4).contains(&d.z), "{d}");
        assert!((wrap(f.eye_yaw as f64).abs() - 180.0).abs() < 0.5);
    }

    #[test]
    fn a_wall_behind_pulls_it_in_and_is_never_passed() {
        let mut f = walker();
        f.show_from(FootCam::Behind);
        run(&mut f, &[], 1.5);
        // the wall comes from one picture to the next, as when the camera is swung at it
        for off in [1.6, 1.0, 0.5] {
            for _ in 0..30 {
                let p = f.film(&body(), &Obstacles { world: None, boxes: &[wall(off)], inside: None }, DT);
                assert!(p.at.y > 200.0 - off + 0.05, "{} m into a wall {off} m behind", 200.0 - off - p.at.y);
            }
        }
        assert!(f.follow.too_near() || f.follow.len < 0.6);
        // and out again when it is gone
        let p = run(&mut f, &[], 3.0);
        assert!((p.at - body().feet).truncate().length() > 2.3);
    }

    #[test]
    fn the_wheel_stays_between_its_ends() {
        let mut f = Follow::default();
        (0..100).for_each(|_| f.zoom(false, 1.0));
        assert_eq!(f.far[0], NEAREST[0]);
        (0..100).for_each(|_| f.zoom(false, -1.0));
        assert_eq!(f.far, [FARTHEST, FAR[1]]);
    }

    #[test]
    fn a_ray_beside_a_vehicle_is_free_and_into_it_is_not() {
        let o = wall(1.0);
        let from = DVec3::new(100.0, 200.0, 6.0);
        assert!((enters(&o, from, -DVec3::Y, 0.2).unwrap() - 0.8).abs() < 1e-9);
        assert_eq!(enters(&o, from, DVec3::Y, 0.2), None);
        // standing within the clearance: away from it and along it is free, into it is not
        let close = DVec3::new(100.0, 199.1, 6.0);
        assert_eq!(enters(&o, close, DVec3::Y, 0.2), None);
        assert_eq!(enters(&o, close, DVec3::X, 0.2), None);
        assert_eq!(enters(&o, close, -DVec3::Y, 0.2), Some(0.0));
    }
}
