//! Somebody with a skeleton of their own (`HumanType::character`) as drawn: the player's figure
//! on foot, another player's in a LAN game, a passenger of such a type.
//!
//! The game says where they are, how they face and what they are up to; the character's own
//! runtime (`omsi_sim::human::character`) makes a living body of it. This is what lies between
//! the two: the way really gone in the time really passed (the picture's, not the ticks'), the
//! turn a body can make, the floor under the feet, a jump and the knees, the seat, the pull of
//! the bus, and what there is to look at. She is never still, so nothing here is ever skipped
//! while she can be seen; far away less of her is worked out (`Detail`).

use super::track::{angle, Moment};
use super::*;
use glam::{DVec2, Vec2};
use omsi_sim::human::character::{Bus, Character, CharacterInput, CharacterState, Detail};
use omsi_sim::human::face::FaceInput;
use omsi_sim::human::{Activity, PoseInput};
use omsi_sim::people::cabin::BusNow;

/// What the game knows of a walker it moves itself (the player on foot) that the people's own
/// frame does not say. Set in every tick (`PeopleView::cue`).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Cue {
    /// Height of the feet over the ground (m): a jump.
    pub lift: f64,
    /// How far down on the knees (0 … 1), and drawn in for a jump that is about to come.
    pub kneel: f32,
    pub spring: f32,
    /// The camera that shows them, or looks out of their eyes.
    pub camera: Option<Camera>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Camera {
    pub at: DVec3,
    pub yaw: f32,
    pub pitch: f32,
    /// Out of their own eyes.
    pub eyes: bool,
}

/// A gesture asked for (a key on foot).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Ask {
    /// One that suits what they do.
    Any,
    /// The one of this name, when there is one.
    Named(String),
}

/// How near (m) she is worked out in full, and how far tail and hair are still simulated.
const NEAR: f64 = 14.0;
const MIDDLE: f64 = 45.0;

/// The hips on the knees (m lower), drawn in before a jump, the legs drawn up at the top of it.
const KNEEL: f32 = 0.47;
const SPRING: f32 = 0.17;
const TUCK: f32 = 0.2;
/// How far (m) the feet of somebody sitting are in front of the place where they sit.
pub(super) const KNEES: f64 = 0.58;
/// Off the ground: higher than this over it (m).
const OFF_GROUND: f64 = 0.03;
/// The floor frame of somebody in the air: their own (the ground's is 0, a bus's its number).
const AIR: u64 = u64::MAX;
/// How far (m) the ground may lie over or under the place the game has for the feet and still
/// be what they stand on: past it the game knows better (a stair that is only a people's path).
const LEVEL: f64 = 0.5;

/// What to look at.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Aim {
    /// Nothing: a glance here and there.
    Around,
    /// With the camera: the way it looks, or at it.
    Camera,
    /// At somebody, at a bus going by.
    Person(u32),
    Bus(BusId),
}

/// Off the ground.
#[derive(Default)]
struct Air {
    /// The height and how it changes (m, m/s).
    lift: f64,
    climb: f64,
    /// Since the feet left it (s).
    time: f64,
    /// The way the feet have gone in the air (they go on by themselves).
    way: DVec3,
    /// How much lower than it belongs the body still is: it left the ground with bent knees.
    behind: f32,
}

impl Air {
    /// How much of her pace the legs go at in the air: they finish their stride, hang, and are on
    /// the run already when they touch the ground.
    fn stride(&self) -> f64 {
        const G: f64 = 9.81;
        let left = (self.climb + (self.climb * self.climb + 2.0 * G * self.lift.max(0.0)).sqrt()) / G;
        let ease = |u: f64| {
            let u = u.clamp(0.0, 1.0);
            u * u * (3.0 - 2.0 * u)
        };
        ease(1.0 - self.time / 0.24).max(if self.climb < 0.0 { ease((0.4 - left) / 0.36) } else { 0.0 })
    }
}

struct Attention {
    aim: Aim,
    left: f32,
    /// Seconds since the camera was turned, and how it was.
    still: f32,
    camera: Option<(f32, f32)>,
}

/// One character as drawn.
pub(super) struct Live {
    state: CharacterState,
    /// The moment last drawn.
    t: Option<f64>,
    heading: f64,
    vel: DVec2,
    airborne: bool,
    /// The knees taking up a landing (m, m/s).
    dip: (f32, f32),
    fall: f32,
    /// The hips' height as carried now (m under standing).
    low: f32,
    kneel: f32,
    air: Air,
    pull: Vec3,
    /// How the bus stood a frame ago, and how fast it turns (degrees a second, to the right).
    bus_was: Option<(BusId, f64)>,
    bus_turn: f32,
    look: Attention,
    /// Where she was a frame ago (what she stood on, the place on it).
    was_at: Option<(Option<BusId>, DVec3)>,
    rng: u32,
    asked: Option<Ask>,
    last_ask: Option<String>,
    /// Drawn this much higher than her place, turned by this much from the way it faces.
    beside: (Vec3, f64),
    drawn_at: Option<DVec3>,
    /// The height the game had for her feet last (m), on the floor of what.
    floor_z: Option<(Option<BusId>, f64)>,
    pub meter: Option<Box<super::meter::Meter>>,
}

/// The rest of the world as she takes it in.
pub(super) struct Around<'a> {
    pub frame: &'a PeopleFrame,
    pub bus: Option<&'a BusNow>,
    pub world: Option<&'a World>,
    pub eye: DVec3,
    pub hour: f32,
    /// To the sun, as strong as it shines (nothing at night).
    pub sun: Vec3,
}

/// Where somebody is drawn.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Drawn {
    /// The feet's floor, in the world.
    pub at: DVec3,
    pub heading: f64,
    /// The lean of the floor stood on.
    pub tilt: Mat4,
}

impl Drawn {
    pub(super) fn matrix(&self) -> Mat4 {
        self.tilt * Mat4::from_rotation_z((-self.heading).to_radians() as f32)
    }
}

fn ease(dt: f32, tau: f32) -> f32 {
    1.0 - (-dt / tau).exp()
}

/// A level direction of the world seen by somebody facing `heading`: x right, y ahead.
fn seen(heading: f64, v: DVec2) -> Vec2 {
    let (s, c) = heading.to_radians().sin_cos();
    Vec2::new((v.x * c - v.y * s) as f32, (v.x * s + v.y * c) as f32)
}

/// A step of 1 m the way `heading` faces.
pub(super) fn ahead(heading: f64) -> DVec3 {
    let (s, c) = heading.to_radians().sin_cos();
    DVec3::new(s, c, 0.0)
}

/// Whether somebody the game puts straight onto a seat (the player, another player's walker)
/// sits: the simulation's own passengers bring the seat along, as seen from their feet.
pub(super) fn on_a_seat(p: &PersonFrame) -> bool {
    p.facts.activity == Activity::Sit && p.facts.seat.is_none() && matches!(p.place, Place::Bus(..))
}

/// Where somebody's face is, about: standing, or on a seat (their place is the seat's point less
/// the figure's own seat height, so that it is as far above that as if they stood).
fn face_of(q: &PersonFrame) -> DVec3 {
    q.position + DVec3::Z * (q.ty.def.height.clamp(0.8, 2.2) as f64 - 0.13)
}

/// The way from `from` to `to` as a heading (degrees).
fn course(from: DVec3, to: DVec3) -> f64 {
    let d = to - from;
    d.x.atan2(d.y).to_degrees()
}

impl Live {
    pub fn new(ch: &Character, id: u32) -> Live {
        // (another life each time - but a test's always the same)
        let test = cfg!(test) || omsi_cfg::flags::OMSI_FOOT_DEMO.is_set();
        let when = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos() ^ d.as_secs() as u32).unwrap_or(0);
        let seed = id.wrapping_mul(0x9E37_79B1) ^ if test { 5 } else { when };
        Live {
            state: CharacterState::new(ch, seed),
            t: None,
            heading: 0.0,
            vel: DVec2::ZERO,
            airborne: false,
            dip: (0.0, 0.0),
            fall: 0.0,
            low: 0.0,
            kneel: 0.0,
            air: Air::default(),
            pull: Vec3::ZERO,
            bus_was: None,
            bus_turn: 0.0,
            look: Attention { aim: Aim::Camera, left: 4.0, still: 0.0, camera: None },
            was_at: None,
            rng: seed | 1,
            asked: None,
            last_ask: None,
            beside: (Vec3::ZERO, 0.0),
            drawn_at: None,
            floor_z: None,
            meter: test.then(Box::default),
        }
    }

    /// 0 standing … 1 seated: on her way up from a seat she does not walk off yet.
    pub fn sits(&self) -> f32 {
        self.state.pose().sit_amount()
    }

    /// Not worked out for so long that she starts anew.
    pub fn fresh_start(&self) -> bool {
        self.t.is_none()
    }

    pub fn skin(&mut self, ch: &Character, k: usize, pos: &mut Vec<Vec3>, nrm: &mut Vec<Vec3>) {
        self.state.skin(ch, k, pos, nrm);
    }

    pub fn ankles(&self) -> [Vec3; 2] {
        self.state.posed().map(|p| p.ankle).unwrap_or_default()
    }

    /// Drawn at `drawn` as she was worked out last (somebody far away).
    pub fn carried(&self, drawn: Drawn) -> Drawn {
        let (up, turned) = self.beside;
        Drawn { at: drawn.at + drawn.tilt.transform_vector3(up).as_dvec3(), heading: drawn.heading + turned, tilt: drawn.tilt }
    }

    pub fn ask(&mut self, what: Ask) {
        self.asked = Some(what);
    }

    fn unit(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng >> 8) as f32 / (1u32 << 24) as f32
    }

    /// Go on to the moment `m` (`over`: the rest of a glide), drawn at `drawn`; what is
    /// returned is where the body really belongs then (her own turn, the legs drawn up).
    #[allow(clippy::too_many_arguments)]
    pub fn step(&mut self, ch: &Character, p: &PersonFrame, m: &Moment, over: DVec3, drawn: Drawn, cue: Option<&Cue>, around: &Around) -> Drawn {
        let at = m.at + over;
        let gone = self.t.map_or(0.0, |t| (m.t - t).max(0.0));
        let dt = gone.min(0.25) as f32;
        // (put somewhere else altogether she starts there, not with a whirl)
        let put = self.drawn_at.replace(drawn.at).is_some_and(|was| (drawn.at - was).length() > 2.5 + 40.0 * gone);
        let first = self.t.is_none() || gone > 0.5 || put;
        let distance = (drawn.at - around.eye).length();
        self.t = Some(m.t);

        // --- how fast she really goes, and the turn of a body
        if first {
            self.heading = m.heading;
            self.vel = DVec2::ZERO;
            self.kneel = cue.map_or(0.0, |c| c.kneel);
        }
        // (what the network says of another player's walker comes in steps)
        let k = ease(dt, if p.puppet && cue.is_none() { 0.11 } else { 0.045 }) as f64;
        let rises = p.facts.activity != Activity::Sit && self.sits() > 0.02 && !first;
        let turn = if rises { 0.0 } else { angle(self.heading, m.heading) * k };
        self.heading = (self.heading + turn.clamp(-600.0 * dt as f64, 600.0 * dt as f64)).rem_euclid(360.0);
        let turned = angle(m.heading, self.heading);
        let faces = Drawn { heading: drawn.heading + turned, ..drawn };

        // --- off the ground
        let lift = match cue {
            Some(c) if m.bus.is_none() => m.lift.max(c.lift.min(0.0)),
            _ => m.lift,
        };
        let airborne = m.bus.is_none() && lift > if self.airborne { 1e-3 } else { OFF_GROUND };
        if self.airborne && !airborne {
            // (the knees take up most of the fall)
            self.dip.1 += (self.fall * 0.72).clamp(0.6, 4.2);
        }
        if airborne {
            self.fall = if self.airborne { (2.0 * 9.81 * lift.max(0.0) as f32).sqrt().max(self.fall) } else { 0.0 };
            if !self.airborne {
                self.air = Air { behind: self.low.min(TUCK), climb: 1.0, ..Air::default() };
            } else if dt > 1e-4 {
                self.air.climb = (lift - self.air.lift) / dt as f64;
            }
            self.air.lift = lift;
            self.air.time += dt as f64;
            self.air.behind *= (-dt / 0.06).exp();
        }
        self.airborne = airborne;
        for _ in 0..4 {
            let h = dt * 0.25;
            self.dip.1 += (-self.dip.0 * 85.0 - self.dip.1 * 13.0) * h;
            self.dip.0 += self.dip.1 * h;
        }
        let kneel = cue.map_or(0.0, |c| c.kneel) * KNEEL;
        self.kneel += (kneel - self.kneel) * ease(dt, 0.07);
        // (the legs are down again before they touch the ground)
        let tuck = if airborne { TUCK * ((lift as f32 - 0.14) / 0.41).clamp(0.0, 1.0) } else { 0.0 };
        let want = self.kneel + self.dip.0.max(0.0) + tuck + SPRING * cue.map_or(0.0, |c| c.spring);
        self.low += (want - self.low) * ease(dt, 0.022);
        let low = self.low.clamp(0.0, 0.56);

        // --- the pull of the bus
        let pull = around.bus.map_or(Vec3::ZERO, |b| seen(self.heading, b.accel).extend(0.0));
        self.pull += (pull - self.pull) * ease(dt, 0.12);
        let turns = match (around.bus.map(|b| (b.id, b.heading)), self.bus_was) {
            (Some(now), Some(was)) if now.0 == was.0 && dt > 1e-4 => (angle(was.1, now.1) as f32 / dt).clamp(-90.0, 90.0),
            _ => 0.0,
        };
        self.bus_was = around.bus.map(|b| (b.id, b.heading));
        self.bus_turn += (turns - self.bus_turn) * ease(dt, 0.35);
        // (in the air one falls; coming down hard the floor pushes back)
        let accel = if airborne { Vec3::new(0.0, 0.0, -9.81) } else { self.pull + Vec3::Z * (self.dip.1 * 5.0).clamp(0.0, 9.0) };
        let moving = around.bus.is_some_and(|b| b.speed.abs() > 0.3);
        let bus = match around.bus {
            None => Bus::None,
            Some(_) if moving => Bus::Moving,
            Some(_) => Bus::Standing,
        };

        // --- a seat
        let (mut activity, mut seat, mut seat_pelvis, mut raise) = (p.facts.activity, p.facts.seat, None, p.facts.floor_lift);
        if activity == Activity::Sit && seat.is_none() {
            // (the avatar's place is the seat point less the figure's own seat height; the floor
            // is the seat's height under that point)
            let place = around.bus.and_then(|b| {
                let hip = (m.at - ahead(m.heading) * KNEES).as_vec3() + Vec3::Z * p.ty.def.seat_height;
                b.cabin.seats.iter().filter(|s| s.seated).min_by(|a, b| (a.pos - hip).length().total_cmp(&(b.pos - hip).length()))
            });
            match place {
                Some(s) => {
                    let high = if s.height > 0.2 { s.height } else { (s.pos.z - s.floor.z).clamp(0.3, 0.8) };
                    raise = p.ty.def.seat_height - high;
                    seat = Some(Vec3::new(0.0, -KNEES as f32, high));
                    seat_pelvis = Some(Vec3::new(0.0, -KNEES as f32, high + ch.rig().seat_lift));
                }
                None => activity = Activity::Stand,
            }
        }
        if activity == Activity::Sit && over.length() > 0.2 && p.facts.seat.is_none() {
            // (the step over to it first)
            (activity, seat, seat_pelvis) = (Activity::Walk, None, None);
        }
        // (between the aisle and a seat the floor changes: a seat on a wheel arch has a step)
        let step = if over.length() > 0.02 && m.bus.is_some() && !airborne {
            let level = at.z + raise as f64;
            let floor = around.world.and_then(|w| animation::floor::sample(w, around.bus, at.truncate(), level));
            floor.map_or(0.0, |z| (z - level) as f32).clamp(-0.5, 0.5)
        } else {
            0.0
        };
        // (the place she had last is not that of this frame when the game moved her: `raise` is
        // against the new one)
        let want = raise + step;
        let last = self.floor_z.replace((m.bus, m.at.z)).filter(|l| l.0 == m.bus && m.bus.is_some() && !first);
        let was = last.map_or(want, |l| self.beside.0.z + (l.1 - m.at.z) as f32);
        raise = if (0.01..0.9).contains(&(was - want).abs()) { was + (want - was) * ease(dt, 0.09) } else { want };

        // --- what there is to look at
        let head = drawn.at + DVec3::Z * (ch.rig().head_top - 0.12 - low + if airborne { lift as f32 } else { 0.0 }) as f64;
        let looked = self.look_at(p, m, faces, head, cue, around, dt);
        let from_her = |at: DVec3| {
            let d = at - drawn.at;
            seen(faces.heading, d.truncate()).extend(d.z as f32)
        };
        let ahead = looked.map(from_her);
        let head_turn = ahead.map_or((0.0, 0.0), |v| {
            let d = v - Vec3::Z * (ch.rig().head_top - 0.12);
            (d.x.atan2(d.y).to_degrees().clamp(-80.0, 80.0), d.z.atan2(d.truncate().length()).to_degrees().clamp(-38.0, 28.0))
        });
        let facing = {
            let h = (faces.heading + head_turn.0 as f64).to_radians() as f32;
            Vec3::new(h.sin(), h.cos(), 0.15).normalize()
        };
        let speed = {
            // the way gone since the last frame, in the frame of what she stands on
            let way = match self.last_at(m, at) {
                Some(way) if dt > 1e-4 && !first => way / dt as f64,
                _ => self.vel,
            };
            let way = if way.length() > 9.0 { self.vel } else { way };
            self.vel += (way - self.vel) * ease(dt, 0.05) as f64;
            self.vel
        };
        let face = FaceInput {
            paying: activity == Activity::Pay,
            walking: speed.length() > 0.3,
            talking: avatars::talking(p.id),
            hour: around.hour,
            glare: ((facing.dot(around.sun) - 0.72 * around.sun.length()) / 0.28).clamp(0.0, 1.0),
            head_turn,
        };

        // --- the body
        let level = at.z + raise as f64;
        let floor = |q: DVec2| animation::floor::sample(around.world?, around.bus, q, level).filter(|z| (z - level).abs() < LEVEL);
        let frame = match (airborne, m.bus) {
            (true, _) => AIR,
            (_, None) => 0,
            (_, Some(BusId::Player)) => 1,
            (_, Some(BusId::Ai(id))) => id.wrapping_add(2),
        };
        // (in the air the feet go with the body, until they are about to come down)
        let pace = if airborne { speed * self.air.stride() } else { speed };
        if airborne {
            self.air.way += (pace * dt as f64).extend(0.0);
        }
        let pose = PoseInput {
            activity,
            origin: if airborne { self.air.way } else { at + DVec3::Z * raise as f64 },
            heading: self.heading,
            frame,
            velocity: pace,
            seat,
            seat_pelvis,
            look: ahead,
            reach: p.facts.reach,
            hold: if moving && activity == Activity::Stand { 0.6 } else { p.facts.hold },
            sway: self.pull.truncate(),
            floor: (!airborne).then_some(&floor),
            ..PoseInput::default()
        };
        // (on a seat she was put onto the feet stay where they stand)
        let sits = seat_pelvis.is_some() || self.sits() > 0.0 && p.facts.seat.is_none();
        let feet = self.state.posed().filter(|_| sits && !first).map(|q| q.ankle.map(|a| a - Vec3::Z * ch.rig().ankle_h));
        let input = CharacterInput {
            pose,
            feet,
            bus,
            accel,
            face,
            crouch: low,
            person: self.somebody(p, faces, head, around).map(from_her),
            bus_turn: self.bus_turn,
            viewer: cue.and_then(|c| c.camera).filter(|c| !c.eyes).map(|c| from_her(c.at)),
            detail: if distance < NEAR { Detail::Near } else if distance < MIDDLE { Detail::Middle } else { Detail::Far },
            ..CharacterInput::default()
        };
        if first {
            self.state.settle(ch, &input);
        } else {
            self.state.advance(ch, &input, dt);
        }
        self.gesture(ch, activity, speed.length());
        // (the hips fly the way they were thrown: drawing them in lifts the feet)
        let up = if airborne { lift + (low.min(TUCK) - self.air.behind) as f64 } else { 0.0 };
        self.beside = (Vec3::Z * (raise + up as f32), turned);
        let out = self.carried(drawn);
        if let Some(meter) = self.meter.as_mut() {
            meter.frame(ch, &self.state, &super::meter::Frame { t: m.t, dt, xf: out.matrix(), at: out.at, floor: drawn.at.z, airborne, seated: activity == Activity::Sit, speed: speed.length() as f32, stands_at: at, facing: self.heading });
        }
        out
    }

    /// The way gone since the last frame in this frame of the floor (level), `None` when that
    /// was another.
    fn last_at(&mut self, m: &Moment, at: DVec3) -> Option<DVec2> {
        let here = (m.bus, at);
        let was = std::mem::replace(&mut self.was_at, Some(here));
        was.filter(|w| w.0 == m.bus).map(|w| (at - w.1).truncate())
    }

    /// The face of whoever is near enough to look at and in front of her: the one she has her
    /// eyes on, or the nearest (world).
    fn somebody(&self, p: &PersonFrame, drawn: Drawn, head: DVec3, around: &Around) -> Option<DVec3> {
        let faces = around.frame.people.iter().filter(|q| q.id != p.id && q.hidden != Some(true)).map(|q| (q.id, face_of(q)));
        faces
            .filter(|(_, at)| (0.5..5.0).contains(&(*at - head).length()) && angle(drawn.heading, course(head, *at)).abs() < 80.0)
            .min_by_key(|(id, at)| (self.look.aim != Aim::Person(*id), ((*at - head).length() * 100.0) as u32))
            .map(|(_, at)| at)
    }

    /// The point she looks at (world). With the camera while it is turned and for a while after:
    /// the way it looks when that is in front of her, at it when it looks her in the face. Else
    /// at whoever is near, at a bus going by, or - mostly - at nothing for long.
    #[allow(clippy::too_many_arguments)]
    fn look_at(&mut self, p: &PersonFrame, m: &Moment, drawn: Drawn, head: DVec3, cue: Option<&Cue>, around: &Around, dt: f32) -> Option<DVec3> {
        let camera = cue.and_then(|c| c.camera);
        let ahead = |yaw: f64, pitch: f64, far: f64| {
            let (y, e) = (yaw.to_radians(), pitch.to_radians());
            head + DVec3::new(y.sin() * e.cos(), y.cos() * e.cos(), e.sin()) * far
        };
        if let Some(c) = camera.filter(|c| c.eyes) {
            return Some(ahead(c.yaw as f64, c.pitch as f64, 8.0));
        }
        let l = &mut self.look;
        l.left -= dt;
        l.still += dt;
        if let Some(c) = camera {
            if let Some((y, e)) = l.camera {
                // (what the player turns, not what a bend of the bus does)
                if angle(y as f64, c.yaw as f64).abs() > 12.0 * dt as f64 || (e - c.pitch).abs() > 12.0 * dt {
                    l.still = 0.0;
                    if l.aim != Aim::Camera {
                        (l.aim, l.left) = (Aim::Camera, 0.0);
                    }
                }
            }
            l.camera = Some((c.yaw, c.pitch));
        }
        let speed = self.vel.length();
        let off = |at: DVec3| angle(drawn.heading, course(head, at)).abs();
        let people = |id: u32| around.frame.people.iter().find(|q| q.id == id).map(face_of);
        let buses = |id: BusId| around.frame.buses.iter().find(|b| b.id == id).map(|b| b.pos + DVec3::Z * 1.6);
        let near = |at: DVec3, far: f64| {
            let d = (at - head).length();
            d > 0.7 && d < far && off(at) < 85.0
        };
        let camera_near = camera.filter(|c| (c.at - head).length() < 12.0);
        let still = self.look.still;
        if self.look.left <= 0.0 && !(self.look.aim == Aim::Camera && still < 7.0) {
            // something else now
            let face = camera_near.is_some_and(|c| off(c.at) < 70.0);
            let somebody = around.frame.people.iter().filter(|q| q.id != p.id && q.hidden != Some(true) && near(face_of(q), 9.0)).min_by(|a, b| (a.position - head).length().total_cmp(&(b.position - head).length())).map(|q| q.id);
            let bus = around.frame.buses.iter().filter(|b| Some(b.id) != m.bus && b.speed.abs() > 1.5 && near(b.pos + DVec3::Z * 1.6, 35.0)).map(|b| b.id).next();
            let u = self.unit();
            let (aim, lasts) = match (self.look.aim, bus, somebody) {
                (Aim::Around, Some(b), _) if u < 0.6 => (Aim::Bus(b), [1.5, 4.0]),
                (Aim::Around, _, Some(q)) if u < 0.75 => (Aim::Person(q), [1.2, 3.5]),
                (Aim::Around, _, _) if face => (Aim::Camera, [4.0, 11.0]),
                // (never stared at for good)
                _ => (Aim::Around, if face { [1.2, 3.5] } else { [3.0, 9.0] }),
            };
            self.look.aim = aim;
            self.look.left = lasts[0] + (lasts[1] - lasts[0]) * self.unit();
        }
        match self.look.aim {
            Aim::Around => None,
            Aim::Person(q) => people(q).filter(|at| near(*at, 11.0)),
            Aim::Bus(b) => buses(b).filter(|at| near(*at, 40.0)),
            Aim::Camera => {
                let c = camera?;
                let way = angle(drawn.heading, c.yaw as f64).abs();
                // (going somewhere one looks there, with a glance at the pavement)
                if way < 25.0 && (speed > 0.4 || still > 7.0) || speed > 2.4 {
                    None
                } else if way <= 72.0 {
                    Some(ahead(c.yaw as f64, c.pitch as f64 * 0.6, 8.0))
                } else {
                    camera_near.map(|c| c.at).filter(|at| off(*at) < 105.0)
                }
            }
        }
    }

    /// The gesture asked for: one that goes with standing, walking or a seat, not the last one
    /// again.
    fn gesture(&mut self, ch: &Character, activity: Activity, speed: f64) {
        let Some(ask) = self.asked.take() else { return };
        let name = match ask {
            Ask::Named(n) => ch.gestures().find(|g| *g == n).map(str::to_string),
            Ask::Any => {
                let kind = match activity {
                    Activity::Sit => "seat_",
                    _ if speed > 0.4 => "walk_",
                    _ => "idle_",
                };
                let fits: Vec<&str> = ch.gestures().filter(|g| g.starts_with(kind) && self.last_ask.as_deref() != Some(*g)).collect();
                let k = (self.unit() * fits.len() as f32) as usize;
                fits.get(k.min(fits.len().saturating_sub(1))).map(|g| g.to_string())
            }
        };
        if let Some(n) = name {
            self.state.play(ch, &n);
            self.last_ask = Some(n);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_direction_is_seen_by_the_way_one_faces() {
        // facing east, north is to the left
        let v = seen(90.0, DVec2::new(0.0, 1.0));
        assert!((v - Vec2::new(-1.0, 0.0)).length() < 1e-6, "{v:?}");
        assert!((course(DVec3::ZERO, DVec3::new(1.0, 1.0, 0.0)) - 45.0).abs() < 1e-9);
        assert!((angle(350.0, 10.0) - 20.0).abs() < 1e-9 && (angle(10.0, 350.0) + 20.0).abs() < 1e-9);
    }

    /// From the keys to the joints, without a picture: she stands, walks a bend, stops, runs,
    /// jumps standing and running, kneels. `--nocapture` prints the numbers of each.
    #[test]
    fn on_foot_she_goes_without_a_jerk() {
        use crate::on_foot::{tests::walker, walk, FootCam};
        let hum = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../character/out/content/Humans/Drone/drone_driver.hum");
        let Some(ty) = hum.exists().then(|| std::sync::Arc::new(omsi_sim::human::HumanType::load(&hum).unwrap())) else {
            println!("(the character's files are not here: skipped)");
            return;
        };
        let ch = ty.character.as_ref().unwrap();
        let mut f = walker();
        f.cam = FootCam::Behind;
        let mut live = Live::new(ch, 1);
        let mut frame = PeopleFrame::default();
        let mut p = PersonFrame {
            id: 1,
            ty: ty.clone(),
            position: DVec3::ZERO,
            heading: 0.0,
            lheading: 0.0,
            place: omsi_sim::people::Place::Ground,
            vel: DVec2::ZERO,
            anim: Default::default(),
            tilt: Mat4::IDENTITY,
            interior: 0.0,
            puppet: true,
            hidden: Some(false),
            facts: omsi_sim::people::PoseFacts { activity: Activity::Stand, seat: None, reach: None, floor_lift: 0.0, hold: 0.0, seated_level: None },
            state: "",
            hail_target: None,
            hail_moving: false,
            hail_bus: None,
            hail_full: false,
            hail_signal_enabled: false,
            hail_reaction_enabled: false,
            debug: None,
        };
        const DT: f32 = 1.0 / 60.0;
        let (mut t, mut course) = (0.0f64, 0.0f64);
        let mut skins = vec![(Vec::new(), Vec::new()); ty.meshes.len()];
        // (name, seconds, pace: 0 stands, 1 walks, 2 runs, bend, what else)
        let acts = [
            ("standing", 3.0, 0, 0.0, ""), ("a gesture", 6.0, 0, 0.0, "idle_stretch"), ("walking", 7.0, 1, 28.0, ""), ("stopping", 2.5, 0, 0.0, ""),
            ("turning on the spot", 2.5, 0, 170.0, "turn"), ("running", 6.0, 2, 42.0, ""), ("stopping from the run", 3.0, 0, 0.0, ""), ("a jump", 2.5, 0, 0.0, "jump"), ("running up", 1.5, 2, 30.0, ""),
            ("a jump at the run", 1.6, 2, 0.0, "jump"), ("stopping again", 2.0, 0, 0.0, ""), ("kneeling", 3.0, 0, 0.0, "kneel"), ("getting up", 2.0, 0, 0.0, "kneel"),
        ];
        let trace = std::env::var("FOOT_TRACE").ok().and_then(|v| v.split_once('-').and_then(|(a, b)| Some((a.parse::<f64>().ok()?, b.parse::<f64>().ok()?))));
        for (name, secs, pace, bend, what) in acts {
            live.meter.as_mut().unwrap().phase(name, t);
            match what {
                "jump" => f.jump(),
                "kneel" => drop(f.toggle_kneel()),
                // (a tap of a key that long, as in `offscreen::foot_demo`)
                "turn" => course += bend,
                "" => {}
                g => live.ask(Ask::Named(g.into())),
            }
            for _ in 0..(secs / DT) as usize {
                let turns = what == "turn";
                course += if turns { 0.0 } else { bend * DT as f64 };
                let way = DVec2::new(course.to_radians().sin(), course.to_radians().cos());
                let go = if pace > 0 || turns && angle(f.heading, course).abs() > 25.0 { walk::Go { way, run: pace == 2, face: None } } else { walk::Go::default() };
                f.ease_crouch(DT);
                f.walk(&go, &walk::Around { world: None, humans: None, paths: None, vehicles: &|_, _| Vec::new() }, DT);
                t += DT as f64;
                (p.position, p.heading, p.vel) = (f.pos + DVec3::Z * f.lift, f.heading, f.vel);
                p.facts.activity = if f.vel.length() > 0.1 { Activity::Walk } else { Activity::Stand };
                frame.time = t;
                let m = Moment { t, bus: None, at: f.pos, heading: f.heading, lift: f.lift };
                let place = Drawn { at: f.pos, heading: f.heading, tilt: Mat4::IDENTITY };
                let cue = Cue { lift: f.lift, kneel: f.crouch, spring: f.drawn_in(), camera: None };
                let started = std::time::Instant::now();
                let out = live.step(ch, &p, &m, DVec3::ZERO, place, Some(&cue), &Around { frame: &frame, bus: None, world: None, eye: f.pos, hour: 12.0, sun: Vec3::ZERO });
                for (k, (pos, nrm)) in skins.iter_mut().enumerate() {
                    live.skin(ch, k, pos, nrm);
                }
                live.meter.as_mut().unwrap().took(started.elapsed().as_secs_f64() * 1000.0);
                if trace.is_some_and(|(a, b)| (a..b).contains(&t)) {
                    let at = |n: &str| ch.joint_index(n).and_then(|k| live.state.joint(k)).map_or(Vec3::ZERO, |j| j.0);
                    let up = (out.at.z - f.pos.z) as f32;
                    println!("{t:.3} v {:.2} lift {:.3} low {:.3} up {up:.3} | hips {:.3} tipL {:.3} tipR {:.3} kneeL {:.3} kneeR {:.3} down {} {}", f.vel.length(), f.lift, live.low, at("Hips").z + up, at("Tip.L"), at("Tip.R"), at("Shin.L"), at("Shin.R"), live.state.pose().planted(0), live.state.pose().planted(1));
                }
            }
        }
        let meter = live.meter.as_mut().unwrap();
        meter.phase("", t);
        for l in &meter.lines {
            println!("{l}");
        }
        assert!(meter.worst_step() < 20.0, "a joint goes {:.0} cm in a frame", meter.worst_step());
    }
}
