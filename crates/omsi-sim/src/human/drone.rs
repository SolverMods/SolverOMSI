//! How a disassembly drone (a figure with a tail, a visor and legs that end in a point)
//! carries itself on foot. A person's gait - heel, sole, toes - has nothing to stand on in
//! such legs, so [`Drone`] is one of its own, made for the player's figure alone:
//!
//! - the legs are a thigh and a long spike. The spike's point is put on the floor and stays
//!   there, whatever the body does over it; the legs reach it by two-bone IK. Walking, the
//!   points come down nearly on one line, as on a catwalk, and the hips swing over them;
//! - the body is posed from curves over the gait's cycle, laid on as they are, and from what
//!   goes on - speeding up, a turn, a jump, kneeling, one of the ways it stands about
//!   ([`Gesture`]) -, which leads in and settles without a swing back. One part comes after
//!   the other: the eyes and the head, the trunk, the hips, the arm, the hand;
//! - the player's steering is sharp (a walk within a sixth of a second, right about within an
//!   eighth). The figure goes where it is steered at once, but its body has a weight: the
//!   hips are carried over the floor evenly ([`Drone::carry`]) and turn at their own pace;
//! - standing, it breathes and is quiet. Now and then the weight goes from one leg to the
//!   other, and seldom the hands find something to do.
//!
//! [`BodyCue`] tells the rest of the figure (the face, the tail, the hair, the hands) what
//! the body is doing, so that they act with it. [`PlayerFoot`] is what the walking code of
//! the game knows and the people's simulation does not: a jump, kneeling, where the camera
//! is.

use super::hands::HandShape;
use super::*;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// What the body is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Act {
    #[default]
    Stand,
    /// Turning on the spot.
    Turn,
    Walk,
    Run,
    /// Off the ground: a jump or a fall.
    Air,
    /// Just come down.
    Land,
    Kneel,
    Sit,
}

/// What it does while it stands there, one after another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Gesture {
    #[default]
    None,
    /// The weight on one leg, a hand on the hip.
    HandOnHip,
    /// Both hands on the hips, one a moment after the other: how it comes to a stop.
    HandsOnHips,
    Crossed,
    /// Bent forwards from the hips over whoever is there, the arms hanging.
    Lean,
    /// A hand on the hip, the other one up past the face and held out flat: there you are.
    Present,
    /// A hand to the height of the face, waved off.
    Wave,
    /// A pigtail brushed out of the hand, the chin up.
    HairFlick,
}

/// The body's state for whatever lives on it.
#[derive(Debug, Clone, Copy, Default)]
pub struct BodyCue {
    pub act: Act,
    /// Seconds it has been doing that.
    pub act_t: f32,
    pub gesture: Gesture,
    /// How far into the gesture it is (0 … 1 … 0: in, held, out).
    pub gesture_w: f32,
    /// The gait's cycle (0 … 1, the left leg comes down at 0) while it walks or runs.
    pub phase: f32,
    /// 1 the moment a leg comes down, gone in about a tenth of a second.
    pub footfall: f32,
    /// How hard it came down from a jump (0 … 1), gone in about half a second.
    pub impact: f32,
    /// Its speed over the floor (m/s), and up (m/s) in the air.
    pub speed: f32,
    pub rise: f32,
    /// What each hand (left, right) should be shaped like.
    pub hands: [HandShape; 2],
}

/// The player's own figure on foot, as the walking code has it this frame.
#[derive(Debug, Clone, Copy)]
pub struct PlayerFoot {
    /// 0 standing … 1 down on a knee.
    pub kneel: f32,
    /// How high the feet are over the ground (m) and how fast that grows (m/s).
    pub lift: f32,
    pub rise: f32,
    /// Where the camera is in the world, while the figure is seen from outside.
    pub camera: Option<DVec3>,
    /// Where it stands in the world, and which way it faces there (degrees).
    pub feet: Option<DVec3>,
    pub heading: f64,
}

impl PlayerFoot {
    const NONE: PlayerFoot = PlayerFoot { kneel: 0.0, lift: 0.0, rise: 0.0, camera: None, feet: None, heading: 0.0 };

    /// What is known of the person `id`: nothing, unless that is the player's own figure
    /// ([`set_player_person`]) and not somebody else's.
    pub fn of(id: u32) -> PlayerFoot {
        if PERSON.load(Relaxed) == id as u64 { player() } else { PlayerFoot::NONE }
    }

    /// The camera as the figure sees it (model frame, from between its feet).
    pub fn eye(&self) -> Option<Vec3> {
        let d = self.camera? - self.feet?;
        let (s, c) = self.heading.to_radians().sin_cos();
        let l = Vec3::new((d.x * c - d.y * s) as f32, (d.x * s + d.y * c) as f32, d.z as f32);
        (l.is_finite() && l.length() > 0.05).then_some(l)
    }
}

static PLAYER: std::sync::Mutex<PlayerFoot> = std::sync::Mutex::new(PlayerFoot::NONE);
/// The person that is the player's own figure (none yet: no `u32`).
static PERSON: AtomicU64 = AtomicU64::new(u64::MAX);

/// Told by the people's simulation when it makes the player's own figure.
pub fn set_player_person(id: u32) {
    PERSON.store(id as u64, Relaxed);
}

/// Told every frame by the walking code (`PlayerFoot::default()` when nobody walks).
pub fn set_player(p: PlayerFoot) {
    *PLAYER.lock().unwrap_or_else(|e| e.into_inner()) = p;
}

pub fn player() -> PlayerFoot {
    *PLAYER.lock().unwrap_or_else(|e| e.into_inner())
}

impl Default for PlayerFoot {
    fn default() -> Self {
        PlayerFoot::NONE
    }
}

/// The bones `a` on their way to `b` (`w` 0 … 1): every joint in between, turned in between.
pub fn mix_bones(rig: &Rig, a: &[Affine3A; SLOTS], b: &[Affine3A; SLOTS], w: f32) -> [Affine3A; SLOTS] {
    let e = smoothstep(0.0, 1.0, w);
    let joint = |slot: usize| -> Vec3 {
        let pair = |s: &[usize; 2], at: &[Vec3; 2]| s.iter().position(|k| *k == slot).map(|k| at[k]);
        pair(&THIGH, &rig.hip)
            .or_else(|| pair(&SHIN, &rig.knee))
            .or_else(|| pair(&FOOT, &rig.ankle))
            .or_else(|| pair(&TOE, &rig.ankle))
            .or_else(|| pair(&UPPER, &rig.shoulder))
            .or_else(|| pair(&FORE, &rig.elbow))
            .or_else(|| pair(&HAND, &rig.wrist))
            .unwrap_or(match slot {
                HIP => rig.pelvis,
                MAIN => rig.waist,
                HEAD => rig.head_pivot,
                s if s >= FINGER0 => rig.wrist[(s - FINGER0) / 12 % 2],
                _ => rig.pelvis,
            })
    };
    std::array::from_fn(|k| {
        if e <= 0.0 {
            return a[k];
        }
        if e >= 1.0 {
            return b[k];
        }
        let at = joint(k);
        let q = Quat::from_mat3a(&a[k].matrix3).normalize().slerp(Quat::from_mat3a(&b[k].matrix3).normalize(), e);
        joint_xf(at, a[k].transform_point3(at).lerp(b[k].transform_point3(at), e), Mat3A::from_quat(q))
    })
}

/// The figure's own way of standing for pictures (`J_GESTURE=<name>`: one gesture held; `tour`:
/// all of them one after the other).
fn held() -> &'static str {
    static HELD: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    HELD.get_or_init(|| std::env::var("J_GESTURE").unwrap_or_default())
}

impl Gesture {
    pub const ALL: [Gesture; 7] = [
        Gesture::HandsOnHips,
        Gesture::HandOnHip,
        Gesture::Crossed,
        Gesture::Lean,
        Gesture::Present,
        Gesture::Wave,
        Gesture::HairFlick,
    ];

    pub fn by_name(name: &str) -> Option<Gesture> {
        Gesture::ALL.into_iter().find(|g| format!("{g:?}").eq_ignore_ascii_case(name.trim()))
    }

    /// How often it is chosen, and how long it is held (s, at least and at most).
    fn habit(self) -> (f32, f32, f32) {
        match self {
            Gesture::None => (0.0, 0.0, 0.0),
            Gesture::HandsOnHips => (0.29, 4.5, 9.0),
            Gesture::HandOnHip => (0.24, 5.0, 10.0),
            Gesture::Crossed => (0.20, 6.0, 12.0),
            Gesture::Lean => (0.05, 1.8, 3.0),
            Gesture::Present => (0.08, 1.7, 2.6),
            Gesture::Wave => (0.04, 0.8, 1.0),
            Gesture::HairFlick => (0.08, 2.3, 2.7),
        }
    }

    /// How long one part of the body takes into it and out of it again (s). The pilot has a
    /// hand on the hip a third of a second after the stop, "there you are" in 0.45 s.
    fn pace(self) -> (f32, f32) {
        match self {
            Gesture::Wave => (0.38, 0.50),
            Gesture::HairFlick => (0.48, 0.52),
            Gesture::Lean => (0.46, 0.56),
            Gesture::Crossed => (0.44, 0.50),
            _ => (0.38, 0.48),
        }
    }
}

/// A number on a spring (solved exactly, so that the frame rate does not matter): it goes to
/// where it is sent with `hz` swings a second, `damp` of 1 without going past.
#[derive(Debug, Clone, Copy, Default)]
struct Spring {
    x: f32,
    v: f32,
}

impl Spring {
    fn go(&mut self, to: f32, hz: f32, damp: f32, dt: f32) -> f32 {
        let w = TAU * hz;
        let z = damp.clamp(0.05, 0.999);
        let wd = w * (1.0 - z * z).sqrt();
        let y = self.x - to;
        let e = (-z * w * dt).exp();
        let (s, c) = (wd * dt).sin_cos();
        self.x = to + e * (y * c + (self.v + z * w * y) / wd * s);
        self.v = e * (self.v * c - (w * w * y + z * w * self.v) / wd * s);
        self.x
    }
}

/// How late a [`Spring3`] hears of a change (s): it sets off gently.
const SOFT: f32 = 0.03;

#[derive(Debug, Clone, Copy, Default)]
struct Spring3 {
    x: Vec3,
    v: Vec3,
    /// Where it is sent, as far as it has heard.
    aim: Vec3,
}

impl Spring3 {
    fn at(x: Vec3) -> Spring3 {
        Spring3 { x, v: Vec3::ZERO, aim: x }
    }

    fn go(&mut self, to: Vec3, hz: f32, damp: f32, dt: f32) -> Vec3 {
        self.aim += (to - self.aim) * ease_k(dt, SOFT);
        let to = self.aim;
        for k in 0..3 {
            let mut s = Spring { x: self.x[k], v: self.v[k] };
            s.go(to[k], hz, damp, dt);
            self.x[k] = s.x;
            self.v[k] = s.v;
        }
        self.x
    }
}

/// A turn on a spring: the shorter way round to where it is sent.
#[derive(Debug, Clone, Copy, Default)]
struct Turning {
    q: Quat,
    /// How fast it turns (radians a second about each axis).
    v: Vec3,
}

impl Turning {
    fn go(&mut self, to: Quat, hz: f32, damp: f32, dt: f32) {
        let off = self.q * to.inverse();
        let off = if off.w < 0.0 { -off } else { off }.to_scaled_axis();
        let mut left = Vec3::ZERO;
        for k in 0..3 {
            let mut s = Spring { x: off[k], v: self.v[k] };
            left[k] = s.go(0.0, hz, damp, dt);
            self.v[k] = s.v;
        }
        let q = (Quat::from_scaled_axis(left) * to).normalize();
        if q.is_finite() && self.v.is_finite() {
            self.q = q;
        } else {
            *self = Turning { q: to, v: Vec3::ZERO };
        }
    }
}

/// The lesser of two, without a corner where they meet (`k`: from how near they are on).
fn least(a: f32, b: f32, k: f32) -> f32 {
    let h = ((k - (a - b).abs()) / k).max(0.0);
    a.min(b) - h * h * k * 0.25
}

/// 0 … 1 without a jolt at either end.
fn glide(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * t * (t * (6.0 * t - 15.0) + 10.0)
}

/// `x` as it is up to `free`, and from there on towards `most` ever more slowly.
fn give_way(x: f32, free: f32, most: f32) -> f32 {
    if x <= free { x } else { free + (most - free) * (1.0 - (-(x - free) / (most - free)).exp()) }
}

/// One leg's point: standing on the floor (floor frame), or on its way to the next place.
#[derive(Debug, Clone, Copy)]
struct Leg {
    down: bool,
    at: DVec3,
    from: DVec3,
    to: DVec3,
    /// How far the way is done (0 … 1); a step of its own (not the gait's) takes `dur`.
    t: f32,
    t0: f32,
    dur: f32,
    gait: bool,
    lift: f32,
    /// The height of the floor it is going to, followed without a jump.
    floor: f64,
    /// How fast it was when it was sent another way (m/s), already in the air.
    v: DVec3,
    flown: bool,
    /// Taken in a run (0 … 1).
    run: f32,
}

impl Leg {
    fn new() -> Leg {
        Leg {
            down: true,
            at: DVec3::ZERO,
            from: DVec3::ZERO,
            to: DVec3::ZERO,
            t: 0.0,
            t0: 0.0,
            dur: 0.25,
            gait: false,
            lift: 0.04,
            floor: 0.0,
            v: DVec3::ZERO,
            flown: false,
            run: 0.0,
        }
    }

    /// Where the point is now.
    fn tip(&self, out: DVec3) -> DVec3 {
        if self.down {
            return self.at;
        }
        let t = self.t.clamp(0.0, 1.0);
        // it is taken up from the floor before it goes, and laid down on it: no jolt at either
        // end. In the gait it is highest behind, and comes down in front from above
        let s = glide(if self.gait { (t - 0.03) / 0.94 } else { t });
        // (running it is there no sooner than it has to be, or it would wait stretched out for
        // the body to come)
        let s = (s + (smoothstep(0.0, 1.0, t) - s) * self.run) as f64;
        let mut p = self.from.lerp(DVec3::new(self.to.x, self.to.y, self.floor), s);
        // up a step early, down one late
        let rise = (self.floor - self.from.z) as f32;
        let zt = if rise >= 0.0 { glide(t / 0.62) } else { glide((t - 0.25) / 0.75) };
        p.z = self.from.z + (rise * zt) as f64;
        let bump = if self.gait { t.powi(3) * (1.0 - t).powi(5) / 0.005_029 } else { (4.0 * t * (1.0 - t)).powi(3) };
        p.z += (self.lift * bump) as f64;
        // (sent another way in the air, it goes on for a moment as it went)
        p += self.v * (self.dur * t * (1.0 - t) * (1.0 - t)) as f64;
        p + out * (0.028 * (PI * t).sin().powi(2)) as f64
    }
}

/// How the legs stand under a body that goes nowhere.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Stance {
    /// A narrow A: the points wider than the knees, the spikes leaning outwards.
    Wide,
    /// The weight on one leg (0 left, 1 right), the other out to the side and front.
    Easy(usize),
    /// The free leg crossed before the standing one.
    Cross(usize),
}

impl Stance {
    /// Where the points stand (model frame, from the middle between the hips).
    fn rest(self, side: usize, sc: f32) -> Vec2 {
        let s = SIDE[side];
        sc * match self {
            Stance::Wide => Vec2::new(s * 0.178, 0.012 * s),
            Stance::Easy(w) if w == side => Vec2::new(s * 0.080, -0.012),
            Stance::Easy(_) => Vec2::new(s * 0.185, 0.050),
            Stance::Cross(w) if w == side => Vec2::new(s * 0.034, -0.015),
            Stance::Cross(_) => Vec2::new(-s * 0.018, 0.105),
        }
    }

    /// The leg that carries the weight.
    fn weight(self) -> Option<usize> {
        match self {
            Stance::Easy(w) | Stance::Cross(w) => Some(w),
            Stance::Wide => None,
        }
    }
}

/// Where an arm goes, seen from its shoulder in the trunk's frame, as of the right arm (the
/// left one's is its mirror image): the wrist, the way the elbow points, the way the hand lies
/// (from the wrist to the fingers) and faces (its palm).
#[derive(Debug, Clone, Copy)]
struct ArmPose {
    wrist: Vec3,
    pole: Vec3,
    dir: Vec3,
    palm: Vec3,
}

impl ArmPose {
    fn mix(self, to: ArmPose, w: f32) -> ArmPose {
        if w <= 0.0 {
            return self;
        }
        let e = glide(w);
        // in a bow about the shoulder, and round the body, not through it
        let (a, b) = (self.wrist.length(), to.wrist.length());
        let swing = Quat::from_rotation_arc(self.wrist.normalize_or(-Vec3::Z), to.wrist.normalize_or(-Vec3::Z));
        let wrist = Quat::IDENTITY.slerp(swing, e) * self.wrist.normalize_or(-Vec3::Z) * (a + (b - a) * e);
        let round = Vec3::new(0.07, 0.035, 0.0) * (PI * e).sin().powi(2);
        // (the hand turned as one: its two ways on their own meet in the middle and flip)
        let hand = self.hand().slerp(to.hand(), e);
        ArmPose { wrist: wrist + round, pole: self.pole.lerp(to.pole, e), dir: hand * Vec3::X, palm: hand * Vec3::Y }
    }

    /// The way the hand lies as a turn: x along the fingers, y out of the palm.
    fn hand(self) -> Quat {
        Quat::from_mat3a(&basis(self.dir, self.palm)).normalize()
    }

    /// As of the arm on `side`.
    fn of(self, side: usize) -> ArmPose {
        let s = Vec3::new(SIDE[side], 1.0, 1.0);
        ArmPose { wrist: self.wrist * s, pole: self.pole * s, dir: self.dir * s, palm: self.palm * s }
    }

    /// The forearm turned so that the back of the hand shows `deg` more in front.
    fn back_out(self, deg: f32) -> ArmPose {
        ArmPose { palm: Quat::from_axis_angle(self.dir.normalize_or(-Vec3::Z), -deg.to_radians()) * self.palm, ..self }
    }
}

/// A hanging arm: the upper arm `fwd` degrees forwards and `out` degrees to the side, the
/// elbow bent by `elbow`, the hand by `wrist` (towards the palm positive).
fn hanging(rig: &Rig, fwd: f32, out: f32, elbow: f32, wrist: f32, inward: f32) -> ArmPose {
    let d = |a: f32| a.to_radians();
    let (sf, cf) = d(fwd).sin_cos();
    let (so, co) = d(out).sin_cos();
    let a = Vec3::new(so, co * sf, -co * cf);
    let f0 = Vec3::new(-d(inward).sin(), d(inward).cos() * cf, d(inward).cos() * sf);
    let front = (f0 - a * a.dot(f0)).normalize_or(Vec3::Y);
    let c = a * d(elbow).cos() + front * d(elbow).sin();
    let p0 = Vec3::new(-1.0, -0.35, 0.0);
    let p0 = (p0 - c * c.dot(p0)).normalize_or(-Vec3::X);
    let (sw, cw) = d(wrist).sin_cos();
    ArmPose {
        wrist: a * rig.upper_arm + c * rig.forearm,
        pole: Vec3::new(0.35, 0.0, 0.0) - front,
        dir: c * cw + p0 * sw,
        palm: p0 * cw - c * sw,
    }
}

/// How hard the hips are let down for a leg that lands, and up from one that leaves (m/s²).
const PUSH: f32 = 8.0;

/// The latest part of the body in a gesture is so far behind the first (s).
const LATEST: f32 = 0.26;

/// What a gesture does to the body besides the arms (degrees; m).
#[derive(Debug, Clone, Copy, Default)]
struct Attitude {
    /// The chest leaned forwards, to the right, turned right.
    chest: Vec3,
    /// The head nodded up, turned right, tilted right.
    head: Vec3,
    /// The shoulders raised.
    shrug: f32,
    /// How far the hips bend it forwards (0 … 1).
    bow: f32,
}

/// The player's figure on foot.
#[derive(Debug, Clone)]
pub struct Drone {
    rng: u32,
    init: bool,
    frame: u64,
    origin: DVec3,
    heading: f64,
    vel: DVec2,
    time: f32,
    speed: f32,
    /// The way it goes (model frame, unit), and how it is sped up and turned (m/s², °/s).
    course: Vec2,
    accel: Vec2,
    turn: f32,
    /// How far the hips and the head are behind the heading (degrees, right positive).
    lag: Spring,
    head_lag: Spring,
    /// Where the hips are, carried on by their own weight, against where the figure is (m,
    /// the floor's axes), and the velocity that was last known for.
    carry: Spring3,
    pushed: DVec2,
    phase: f32,
    /// How far the cycle that is drawn is behind [`Drone::phase`], which jumps at times; how
    /// much faster than its pace it goes (a part of it).
    slip: Spring,
    hurry: f32,
    gait: bool,
    walk: f32,
    run: f32,
    /// [`Drone::walk`], [`Drone::run`] and how much the hips are up in the air, on their way.
    pace: [Spring; 3],
    legs: [Leg; 2],
    /// Where the points are and how fast (floor frame).
    tips: [(DVec3, DVec3); 2],
    /// How far a leg holds the hips down (m): let go, they come up again by themselves.
    press: Spring,
    /// A leg about to step, standing, and for how long (s): the weight goes off it first.
    due: (usize, f32),
    shift: Spring,
    /// How far the knees lean together.
    knees: Spring,
    stance: Stance,
    stance_t: f32,
    floor: Spring,
    act: Act,
    act_t: f32,
    air: f32,
    air_legs: [Spring3; 2],
    lead: usize,
    was_air: bool,
    /// How fast it went up or down a moment ago (m/s).
    climb: f32,
    /// Since it came down (s), how hard, and how far down it is in the knees (0 … 1); the head
    /// comes up last.
    land_t: f32,
    land: f32,
    squat: f32,
    bowed: f32,
    impact: f32,
    footfall: f32,
    kneel: f32,
    /// How far the trunk comes round after the eyes (degrees, right positive).
    look: f32,
    gesture: Gesture,
    gesture_side: usize,
    gesture_t: f32,
    gesture_hold: f32,
    gesture_w: f32,
    /// Since it is on its way out of it again (s).
    gesture_out: Option<f32>,
    next_gesture: f32,
    /// The last two, not to be done again at once.
    done: [Gesture; 2],
    /// Since it last had its hands on the hips for having come to a stop; and on its way (s).
    since_stop: f32,
    gone: f32,
    /// The camera, seen from the figure (model frame).
    camera: Option<Vec3>,
    stood: f32,
    tour: usize,
    // what is drawn, on its springs
    hips: Spring3,
    hips_turn: Spring3,
    chest: Spring3,
    head: Spring3,
    shoulders: Spring,
    wrist: [Spring3; 2],
    pole: [Spring3; 2],
    hand: [Turning; 2],
    shapes: [HandShape; 2],
    /// The hips as drawn: where, and turned, tilted, bent (degrees); the trunk; the head.
    seat: Vec3,
    pelvis: Vec3,
    trunk: Vec3,
    gaze: Vec3,
    rise: f32,
    landed: bool,
}

/// The gait at a speed: the length of a step (m), the steps a second, the share of the cycle a
/// leg stands.
fn gait_at(rig: &Rig, speed: f32, run: f32) -> (f32, f32, f32) {
    let leg = rig.leg();
    let v = speed.max(0.05);
    let walk_step = (0.30 + 0.22 * v).clamp(0.22, 0.80) * leg / 0.843;
    let run_step = (0.55 + 0.16 * v) * leg / 0.843;
    let step = walk_step + (run_step - walk_step) * run;
    let duty = (0.665 - 0.038 * v).clamp(0.54, 0.635);
    // (running it stands for a fifth of a second, and no longer than a leg reaches)
    let run_duty = (0.40 * leg / 0.843 / run_step).min(0.36);
    (step, v / step, duty + (run_duty - duty) * run)
}

/// A curve over the gait's cycle through `keys` (each: when, how much), smooth, without
/// going past a key.
fn cycle(u: f32, keys: &[(f32, f32)]) -> f32 {
    let n = keys.len();
    let u = u.rem_euclid(1.0);
    let k = keys.iter().rposition(|k| k.0 <= u).unwrap_or(n - 1);
    let (a, b) = (keys[k], keys[(k + 1) % n]);
    let mut span = b.0 - a.0;
    if span <= 0.0 {
        span += 1.0;
    }
    let mut x = u - a.0;
    if x < 0.0 {
        x += 1.0;
    }
    a.1 + (b.1 - a.1) * smoothstep(0.0, 1.0, x / span.max(1e-4))
}

impl Drone {
    pub fn new(seed: u32) -> Drone {
        let mut d = Drone {
            rng: seed.wrapping_mul(0x9E37_79B9) | 1,
            init: false,
            frame: 0,
            origin: DVec3::ZERO,
            heading: 0.0,
            vel: DVec2::ZERO,
            time: 0.0,
            speed: 0.0,
            course: Vec2::Y,
            accel: Vec2::ZERO,
            turn: 0.0,
            lag: Spring::default(),
            head_lag: Spring::default(),
            carry: Spring3::default(),
            pushed: DVec2::ZERO,
            phase: 0.0,
            slip: Spring::default(),
            hurry: 0.0,
            gait: false,
            walk: 0.0,
            run: 0.0,
            pace: [Spring::default(); 3],
            legs: [Leg::new(); 2],
            tips: [(DVec3::ZERO, DVec3::ZERO); 2],
            press: Spring::default(),
            due: (0, 0.0),
            shift: Spring::default(),
            knees: Spring { x: 0.75, v: 0.0 },
            stance: Stance::Wide,
            stance_t: 6.0,
            floor: Spring::default(),
            act: Act::Stand,
            act_t: 0.0,
            air: 0.0,
            air_legs: [Spring3::default(); 2],
            lead: 0,
            was_air: false,
            climb: 0.0,
            land_t: 9.0,
            land: 0.0,
            squat: 0.0,
            bowed: 0.0,
            impact: 0.0,
            footfall: 0.0,
            kneel: 0.0,
            look: 0.0,
            gesture: Gesture::None,
            gesture_side: 1,
            gesture_t: 0.0,
            gesture_hold: 0.0,
            gesture_w: 0.0,
            gesture_out: None,
            next_gesture: 2.5,
            done: [Gesture::None; 2],
            since_stop: 99.0,
            gone: 0.0,
            camera: None,
            stood: 0.0,
            tour: 0,
            hips: Spring3::default(),
            hips_turn: Spring3::default(),
            chest: Spring3::default(),
            head: Spring3::default(),
            shoulders: Spring::default(),
            wrist: [Spring3::default(); 2],
            pole: [Spring3::default(); 2],
            hand: [Turning::default(); 2],
            shapes: [HandShape::Relaxed; 2],
            seat: Vec3::ZERO,
            pelvis: Vec3::ZERO,
            trunk: Vec3::ZERO,
            gaze: Vec3::ZERO,
            rise: 0.0,
            landed: false,
        };
        d.time = d.rand() * 50.0;
        d
    }

    fn rand(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }

    /// A leg came down in the last [`Drone::advance`]: one step's sound.
    pub fn landed(&self) -> bool {
        self.landed
    }

    /// Whether that leg (0 left, 1 right) stands on its point now.
    pub fn stands(&self, side: usize) -> bool {
        self.legs[side].down && self.aloft() <= 0.0 && self.kneel < 0.01
    }

    /// What the body is doing, for the face, the tail, the hair and the fingers.
    pub fn cue(&self) -> BodyCue {
        BodyCue {
            act: self.act,
            act_t: self.act_t,
            gesture: if self.gesture_w > 0.0 { self.gesture } else { Gesture::None },
            gesture_w: self.gesture_w,
            phase: self.phase,
            footfall: self.footfall,
            impact: self.impact,
            speed: self.speed,
            rise: self.rise,
            hands: self.shapes,
        }
    }

    /// The hand that makes the gesture (0 left, 1 right).
    pub fn gesture_side(&self) -> usize {
        self.gesture_side
    }

    /// Turn the trunk by `deg` after what the head looks at (`Alive::trunk_turn`).
    pub fn look_round(&mut self, deg: f32) {
        self.look = if deg.is_finite() { deg } else { 0.0 };
    }

    /// Stand as if just put here.
    pub fn reset(&mut self) {
        self.init = false;
    }

    fn local(&self, p: DVec3) -> Vec3 {
        Self::faced(self.heading, p - self.origin)
    }

    /// A direction of the floor's as a figure facing `heading` has it ([`Drone::turned`] back).
    fn faced(heading: f64, d: DVec3) -> Vec3 {
        let (s, c) = heading.to_radians().sin_cos();
        Vec3::new((d.x * c - d.y * s) as f32, (d.x * s + d.y * c) as f32, d.z as f32)
    }

    /// How far the hips are off the heading (degrees), as far as anything goes by it: the same
    /// from either side when they are right behind it.
    fn astray(&self) -> f32 {
        self.lag.x.to_radians().sin().to_degrees()
    }

    /// How much of the legs is still the air's: 1 off the ground, gone soon after.
    fn aloft(&self) -> f32 {
        if self.was_air { 1.0 } else { smoothstep(0.02, 0.8, self.air) }
    }

    fn turned(heading: f64, l: Vec3) -> DVec3 {
        let (s, c) = heading.to_radians().sin_cos();
        let (x, y) = (l.x as f64, l.y as f64);
        DVec3::new(x * c + y * s, -x * s + y * c, l.z as f64)
    }

    fn ground(input: &PoseInput, at: DVec2, level: f64) -> f64 {
        input.floor.and_then(|f| f(at)).filter(|z| (z - level).abs() < 0.8).unwrap_or(level)
    }

    /// The floor point a leg rests on under a body that stands.
    fn rest(&self, rig: &Rig, side: usize, origin: DVec3, heading: f64) -> DVec3 {
        let r = self.stance.rest(side, rig.scale);
        origin + Self::turned(heading, Vec3::new(r.x, rig.hip[side].y + r.y, 0.0))
    }

    /// Advance by `dt` seconds.
    pub fn advance(&mut self, rig: &Rig, input: &PoseInput, foot: &PlayerFoot, dt: f32) {
        if !input.origin.is_finite() || !input.heading.is_finite() || !dt.is_finite() {
            return;
        }
        let dt = dt.clamp(0.0, 0.25);
        let vel = if input.velocity.is_finite() { input.velocity } else { DVec2::ZERO };
        self.landed = false;
        if self.init && input.frame != self.frame {
            self.change_frame(input);
        }
        let far = (input.origin - self.origin).truncate().length() > 1.5 || (input.origin.z - self.origin.z).abs() > 1.6;
        if !self.init || far {
            self.put(rig, input, vel);
        }
        // in steps of at most 1/90 s, the body going evenly from where it was to where it is
        let n = (dt * 90.0).ceil().clamp(1.0, 24.0) as i32;
        let (o0, h0) = (self.origin, self.heading);
        let dh = angle_diff(h0, input.heading);
        let (kneel, lift) = (foot.kneel.clamp(0.0, 1.0), foot.lift.max(0.0));
        let v0 = self.pushed;
        for k in 1..=n {
            let f = k as f64 / n as f64;
            self.step(rig, input, v0.lerp(vel, f), o0.lerp(input.origin, f), h0 + dh * f, kneel, lift, foot.rise, dt / n as f32);
        }
        self.origin = input.origin;
        self.heading = input.heading;
        self.camera = foot.eye();
    }

    /// Put down here, standing.
    fn put(&mut self, rig: &Rig, input: &PoseInput, vel: DVec2) {
        self.init = true;
        self.frame = input.frame;
        self.origin = input.origin;
        self.heading = input.heading;
        self.vel = vel;
        self.pushed = vel;
        self.speed = vel.length() as f32;
        self.gait = false;
        self.lag = Spring::default();
        self.head_lag = Spring::default();
        self.carry = Spring3::default();
        self.slip = Spring::default();
        self.pace = [Spring::default(); 3];
        self.press = Spring::default();
        self.due = (0, 0.0);
        self.shift = Spring::default();
        self.floor = Spring::default();
        for side in 0..2 {
            let mut p = self.rest(rig, side, input.origin, input.heading);
            p.z = Self::ground(input, p.truncate(), input.origin.z);
            self.legs[side] = Leg { at: p, floor: p.z, ..Leg::new() };
            self.tips[side] = (p, DVec3::ZERO);
            let hang = hanging(rig, 4.0, 13.0, 22.0, 8.0, 14.0).of(side);
            self.wrist[side] = Spring3::at(hang.wrist);
            self.pole[side] = Spring3::at(hang.pole);
            self.hand[side] = Turning { q: hang.hand(), v: Vec3::ZERO };
        }
        self.hips = Spring3::at(Vec3::new(0.0, rig.pelvis.y, rig.pelvis.z - 0.020));
        self.hips_turn = Spring3::default();
        self.chest = Spring3::default();
        self.head = Spring3::default();
        (self.seat, self.pelvis, self.trunk, self.gaze) = (self.hips.x, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO);
    }

    /// Onto another floor (a bus's, the ground): everything stays where it is in the world.
    fn change_frame(&mut self, input: &PoseInput) {
        let dz = input.origin.z - self.origin.z;
        for k in 0..2 {
            let leg = self.legs[k];
            let to = |p: DVec3| input.origin + Self::turned(input.heading, self.local(p));
            let (at, from, goal) = (to(leg.at), to(leg.from), to(leg.to));
            let about = |v: DVec3| Self::turned(input.heading, Self::faced(self.heading, v));
            let tip = (to(self.tips[k].0), about(self.tips[k].1));
            self.legs[k] = Leg { at, from, to: goal, floor: leg.floor + dz, v: about(leg.v), ..leg };
            self.tips[k] = tip;
        }
        let vel = |v: DVec2| Self::turned(input.heading, Self::faced(self.heading, v.extend(0.0))).truncate();
        (self.vel, self.pushed) = (vel(self.vel), vel(self.pushed));
        for v in [&mut self.carry.x, &mut self.carry.v, &mut self.carry.aim] {
            *v = Self::turned(input.heading, Self::faced(self.heading, v.as_dvec3())).as_vec3();
        }
        self.frame = input.frame;
        self.origin = input.origin;
        self.heading = input.heading;
    }

    #[allow(clippy::too_many_arguments)]
    fn step(&mut self, rig: &Rig, input: &PoseInput, vel: DVec2, origin: DVec3, heading: f64, kneel: f32, lift: f32, rise: f32, dt: f32) {
        if dt <= 1e-6 {
            return;
        }
        self.time += dt;
        // --- how it is moved ---
        let turned = angle_diff(self.heading, heading) as f32;
        let climbed = (origin.z - self.origin.z) as f32;
        self.origin = origin;
        self.heading = heading;
        // the hips keep the speed they had, and come after
        let push = (vel - self.pushed).clamp_length_max(6.0).as_vec2();
        self.pushed = vel;
        self.carry.v -= push.extend(0.0);
        self.turn += (turned / dt - self.turn) * ease_k(dt, 0.09);
        let l = {
            let (s, c) = heading.to_radians().sin_cos();
            Vec2::new((vel.x * c - vel.y * s) as f32, (vel.x * s + vel.y * c) as f32)
        };
        let was = {
            let (s, c) = heading.to_radians().sin_cos();
            Vec2::new((self.vel.x * c - self.vel.y * s) as f32, (self.vel.x * s + self.vel.y * c) as f32)
        };
        let k_v = ease_k(dt, 0.06);
        self.vel += (vel - self.vel) * k_v as f64;
        let a = ((l - was) * k_v / dt).clamp(Vec2::splat(-9.0), Vec2::splat(9.0));
        self.accel += (a - self.accel) * ease_k(dt, 0.08);
        let v_in = l.length();
        self.speed = self.vel.length() as f32;
        if v_in > 0.15 {
            // (right about: there is no way in between)
            let to = l / v_in;
            let k = if self.course.dot(to) < -0.4 || self.walk < 0.05 { 1.0 } else { ease_k(dt, 0.08) };
            self.course = (self.course + (to - self.course) * k).normalize_or(Vec2::Y);
        }
        self.kneel += (kneel - self.kneel) * ease_k(dt, 0.07);
        self.rise = rise;
        // (always the shorter way round)
        self.lag.x = angle_diff(0.0, (self.lag.x - turned) as f64) as f32;
        self.head_lag.x = angle_diff(0.0, (self.head_lag.x - turned) as f64) as f32;
        // --- off the ground, and down again ---
        let in_air = lift > 0.015 || rise > 0.05;
        self.air += (if in_air { 1.0 } else { 0.0 } - self.air) * ease_k(dt, if in_air { 0.035 } else { 0.05 });
        if in_air && !self.was_air {
            // the leg in front goes up with the knee
            let y = [0, 1].map(|k| self.local(self.tips[k].0));
            self.lead = if y[0].y > y[1].y { 0 } else { 1 };
            for (k, y) in y.into_iter().enumerate() {
                // (they were on the floor, and it goes up from there with a will)
                let v = Self::faced(heading, self.tips[k].1 - self.vel.extend(rise.clamp(0.0, 6.0) as f64));
                self.air_legs[k] = Spring3 { v: v.clamp_length_max(6.0), ..Spring3::at(y) };
            }
        }
        if !in_air && self.was_air {
            self.come_down(rig, input);
        }
        // thrown up and caught by the floor, the hips go on as they went for a moment
        let climb = climbed / dt;
        if in_air || self.land_t < 0.12 {
            let jolt = climb - self.climb;
            if jolt.abs() > 0.6 {
                self.carry.v.z -= jolt.clamp(-6.0, 6.0);
            }
        } else {
            // (up a kerb, down a step)
            self.carry.x.z = (self.carry.x.z - climbed.clamp(-0.5, 0.5)).clamp(-0.35, 0.35);
        }
        self.climb = climb;
        let up = self.carry;
        self.carry.go(Vec3::ZERO, 2.0, 0.98, dt);
        // (the knees take a fall over a longer way)
        let mut z = Spring { x: up.x.z, v: up.v.z };
        z.go(0.0, 1.6, 0.98, dt);
        (self.carry.x.z, self.carry.v.z) = (z.x, z.v);
        self.was_air = in_air;
        self.impact *= (-dt / 0.16).exp();
        self.footfall *= (-dt / 0.045).exp();

        // --- walking, running ---
        let moving = !in_air && if self.gait { self.speed > 0.10 || v_in > 0.10 } else { v_in > 0.16 };
        // (come down: low at once, there for a moment, and up again without a bounce)
        self.land_t += dt * if moving { 2.2 } else { 1.0 };
        let low = |late: f32| {
            let t = self.land_t;
            glide(t / 0.20) * (1.0 - glide((t - late - 0.24 * self.land) / 0.50))
        };
        let deep = self.land * if moving { 0.55 } else { 1.0 };
        (self.squat, self.bowed) = (low(0.05) * deep, low(0.19) * deep);
        let walk_to = if moving { (self.speed / 0.9).clamp(0.0, 1.0) } else { 0.0 };
        self.walk = self.pace[0].go(walk_to, 1.9, 1.0, dt).clamp(0.0, 1.0);
        let run_to = if moving { smoothstep(2.1, 3.4, self.speed) } else { 0.0 };
        self.run = self.pace[1].go(run_to, 1.7, 1.0, dt).clamp(0.0, 1.0);
        self.gone = if moving { self.gone + dt } else { self.gone };
        self.since_stop += dt;
        self.legs_on(rig, input, moving && !in_air, in_air, dt);
        self.slip.go(0.0, 2.6, 1.0, dt);
        if !self.gait {
            self.hurry = 0.0;
        }
        for k in 0..2 {
            let at = self.legs[k].tip(Self::turned(heading, Vec3::X * SIDE[k]));
            let v = ((at - self.tips[k].0) / dt as f64).clamp_length_max(12.0);
            self.tips[k] = (at, self.tips[k].1.lerp(v, ease_k(dt, 0.012) as f64));
        }

        // --- what it is doing ---
        let act = if in_air {
            Act::Air
        } else if self.impact > 0.12 {
            Act::Land
        } else if self.kneel > 0.4 {
            Act::Kneel
        } else if self.run > 0.5 {
            Act::Run
        } else if moving {
            Act::Walk
        } else if self.turn.abs() > 45.0 {
            Act::Turn
        } else {
            Act::Stand
        };
        if act == self.act {
            self.act_t += dt;
        } else {
            self.act = act;
            self.act_t = 0.0;
        }
        self.gestures(rig, dt);
        self.body(rig, input, dt);
        self.arms(rig, dt);
    }

    /// From the air onto both legs.
    fn come_down(&mut self, rig: &Rig, input: &PoseInput) {
        let hard = (-self.rise / 4.5).clamp(0.25, 1.0);
        let hard = if self.rise > -0.2 { 0.75 } else { hard };
        self.impact = hard;
        self.land = hard;
        self.land_t = 0.0;
        self.stance = Stance::Wide;
        self.stance_t = 6.0;
        self.footfall = 1.0;
        self.landed = true;
        for side in 0..2 {
            let t = self.air_legs[side].x;
            let r = self.stance.rest(side, rig.scale);
            let l = Vec3::new(SIDE[side] * 0.09_f32.max(t.x * SIDE[side]).min(0.18), t.y.clamp(-0.12, 0.16) + 0.3 * r.y, 0.0);
            let mut p = self.origin + Self::turned(self.heading, l);
            p.z = Self::ground(input, p.truncate(), self.origin.z);
            self.legs[side] = Leg { at: p, floor: p.z, ..Leg::new() };
        }
        self.beat(if self.lead == 0 { 0.12 } else { 0.62 });
    }

    /// The cycle goes on from `phase`; what is drawn catches up.
    fn beat(&mut self, phase: f32) {
        let off = self.slip.x + self.phase - phase;
        self.slip.x = off - off.round();
        self.phase = phase;
    }

    /// The legs' points: the gait's steps, the steps of a body standing about, the air.
    fn legs_on(&mut self, rig: &Rig, input: &PoseInput, gait: bool, in_air: bool, dt: f32) {
        let (step, rate, duty) = self.gait_now(rig);
        let (origin, heading) = (self.origin, self.heading);
        if in_air {
            self.gait = false;
            let up = (self.rise / 4.0).clamp(-1.0, 1.0);
            for side in 0..2 {
                let h = rig.hip[side];
                let first = side == self.lead;
                // rising: a knee drawn up, the other leg trailing; falling: both reach down
                let rising = if first { Vec3::new(0.0, 0.05, -0.50) } else { Vec3::new(0.0, -0.24, -0.74) };
                let falling = if first { Vec3::new(0.02, 0.13, -0.70) } else { Vec3::new(0.02, -0.07, -0.79) };
                let m = smoothstep(-0.55, 0.65, up);
                let to = falling.lerp(rising, m) * (rig.leg() / 0.843);
                let to = h + Vec3::new(to.x * SIDE[side], to.y, to.z);
                self.air_legs[side].go(to, 2.6, 0.95, dt);
            }
            return;
        }
        if gait && !self.gait {
            // off with the leg that stands further back
            let back = |k: usize| if self.legs[k].down { self.local(self.legs[k].at).truncate().dot(self.course) } else { -9.0 };
            let first = if back(0) <= back(1) { 0 } else { 1 };
            // (from beside the other leg, not from behind it: that is half of a step)
            let t0 = 0.30;
            self.phase = (duty + t0 * (1.0 - duty) + if first == 1 { 0.5 } else { 0.0 }) % 1.0;
            (self.slip, self.hurry) = (Spring::default(), 0.0);
            // (a leg that was just stepping about goes on into the first step as it is)
            let out = Self::turned(heading, Vec3::X * SIDE[first]);
            if !self.legs[first].down {
                let at = self.legs[first].tip(out);
                let v = self.tips[first].1.clamp_length_max(3.0);
                let dur = (1.0 - t0) * (1.0 - duty) / rate;
                let lift = 0.05 * rig.scale;
                self.legs[first] = Leg { at, from: at, to: at, t: 0.0, t0, dur, gait: true, lift, v, flown: true, ..self.legs[first] };
            }
            self.gone = 0.0;
        }
        if !gait && self.gait {
            // coming to a stop: a leg in the air is set down beside the other
            // (from where it is, whatever way it was on)
            let out = Self::turned(heading, Vec3::X);
            for (side, leg) in self.legs.iter_mut().enumerate().filter(|(_, l)| !l.down) {
                let at = leg.tip(out * SIDE[side] as f64);
                let dur = ((1.0 - 0.5 * leg.t) * (1.0 - duty) / rate).clamp(0.24, 0.34);
                let v = self.tips[side].1.clamp_length_max(3.0);
                *leg = Leg { at, from: at, t: 0.0, t0: 0.0, dur, gait: false, lift: 0.015 * rig.scale, v, flown: true, ..*leg };
            }
            self.stance = Stance::Wide;
            self.stance_t = 12.0 + 10.0 * self.rand();
            self.stood = 0.0;
            // (a step or two, or keys that are only tapped, are no arrival)
            self.next_gesture = if self.gone > 0.9 { 0.08 } else { 2.5 + 3.0 * self.rand() };
        }
        self.gait = gait;
        let vel = self.vel;
        let turn = self.turn;
        let course = Self::turned(heading, self.course.extend(0.0)).truncate();
        if gait {
            // a point the body has left behind (it turned about, or was pushed) comes along at
            // once, in a hop out of the gait; the cycle goes on from where that comes down
            let ahead = (duty * step + 0.02).max(0.33 * rig.scale);
            let off = [0, 1].map(|k| (self.local(self.legs[k].at).truncate() - rig.hip[k].truncate()).length());
            let far = if off[0] > off[1] { 0 } else { 1 };
            let left = self.legs[far].down && off[far] > ahead + 0.09 * rig.scale;
            if left && self.legs[1 - far].down | (off[far] > ahead + 0.20 * rig.scale) {
                let p = self.legs[far].at;
                self.legs[far] = Leg { down: false, at: p, from: p, to: p, dur: 0.20, lift: 0.06 * rig.scale, floor: p.z, ..Leg::new() };
            }
            let before = self.phase;
            // (set off or pushed at a jerk, the floor runs away under the leg that stands: the
            // cycle hurries after it, as far as that leg is behind where the cycle has it)
            let mut late = 0.0f32;
            let mut behind = 0.0f32;
            for side in 0..2 {
                let u = (self.phase + 0.5 * side as f32) % 1.0;
                if self.legs[side].down && u < duty {
                    let y = (self.local(self.legs[side].at).truncate() - Vec2::new(0.0, rig.pelvis.y)).dot(self.course);
                    let by = (ahead - u * 2.0 * step - y) / (2.0 * step);
                    if by > late {
                        (late, behind) = (by.min(duty - u), -y);
                    }
                }
            }
            // (turned about, the leg that was in front is behind: the cycle goes on from there)
            if late > 0.12 && behind > 0.12 * rig.scale && self.legs.iter().all(|l| l.down) {
                self.beat((self.phase + late) % 1.0);
                late = 0.0;
            }
            self.hurry += ((4.0 * late).clamp(0.0, 0.9) - self.hurry) * ease_k(dt, 0.04);
            self.phase = (self.phase + dt * rate * (1.0 + self.hurry)) % 1.0;
            for side in 0..2 {
                let off = 0.5 * side as f32;
                let (u0, u1) = ((before + off) % 1.0, (self.phase + off) % 1.0);
                let up_now = u1 >= duty;
                if self.legs[side].down && up_now && (self.legs[1 - side].down || self.run > 0.4) && (self.legs[1 - side].down || self.legs[1 - side].gait) {
                    let p = self.legs[side].at;
                    let lift = (0.055 + 0.045 * self.speed).min(0.15) * (1.0 - self.run) + 0.34 * self.run;
                    // (backwards it feels for the floor instead)
                    let lift = lift * (1.0 - 0.5 * self.kneel) * (1.0 - 0.55 * smoothstep(0.1, 0.8, -self.course.y));
                    let t0 = ((u1 - duty) / (1.0 - duty)).clamp(0.0, 0.8);
                    let lift = lift * (1.0 - 0.8 * t0);
                    self.legs[side] = Leg {
                        down: false,
                        at: p,
                        from: p,
                        to: p,
                        t: 0.0,
                        t0,
                        dur: 0.0,
                        gait: true,
                        lift: lift * rig.scale,
                        floor: p.z,
                        v: DVec3::ZERO,
                        flown: false,
                        run: 0.8 * self.run,
                    };
                }
                if self.legs[side].down {
                    continue;
                }
                if self.legs[side].gait && (u1 < duty || u1 < u0) {
                    let leg = self.legs[side];
                    let out = Self::turned(heading, Vec3::X * SIDE[side]);
                    let at = leg.tip(out);
                    if (at - leg.to).truncate().length() < 0.09 {
                        self.set_down(input, side);
                        continue;
                    }
                    // (slowing down a leg stands for more of the cycle: one that had only just
                    // left the floor has its place by the cycle, but is not there yet)
                    let v = self.tips[side].1.clamp_length_max(3.0);
                    self.legs[side] = Leg { at, from: at, t: 0.0, t0: 0.0, dur: 0.24, gait: false, lift: 0.03 * rig.scale, v, flown: true, ..leg };
                }
                let tp = ((u1 - duty) / (1.0 - duty)).clamp(0.0, 1.0);
                let left = if self.legs[side].gait { (1.0 - tp) * (1.0 - duty) / (rate * (1.0 + self.hurry)) } else { (1.0 - self.legs[side].t) * self.legs[side].dur };
                // to where the body will be, half a stance's way ahead of it, close to its line
                // (and as the hips will be turned, which come after the heading)
                let then = heading + ((turn * left).clamp(-40.0, 40.0) + self.astray() * (-6.0 * left).exp()) as f64;
                let lane = 0.046 - 0.006 * self.run + 0.02 * self.kneel;
                let ahead = duty * step * (1.0 - 0.12 * self.run) + 0.02;
                let mut to = origin + (vel * left as f64).extend(0.0);
                to += Self::turned(then, Vec3::new(SIDE[side] * lane * rig.scale, rig.pelvis.y, 0.0));
                to += (course * ahead as f64).extend(0.0);
                let z = Self::ground(input, to.truncate(), origin.z);
                // (slowing down the cycle all but stands: a leg in the air goes on all the same)
                let on = 0.75 * dt / self.swing(rig, side).max(0.08);
                let leg = &mut self.legs[side];
                // (steered another way, it is led there, not thrown)
                let fresh = leg.t <= 0.0;
                leg.to = if fresh { to } else { leg.to.lerp(to, ease_k(dt, 0.05) as f64) };
                leg.floor += (z - leg.floor) * ease_k(dt, 0.04) as f64;
                if leg.gait {
                    leg.t = (leg.t + on).max(((tp - leg.t0) / (1.0 - leg.t0)).clamp(0.0, 1.0));
                    if leg.t >= 1.0 && tp < 0.97 {
                        self.set_down(input, side);
                        self.beat(if side == 0 { 0.0 } else { 0.5 });
                    }
                } else {
                    leg.t += dt / leg.dur.max(0.08);
                    if leg.t >= 1.0 {
                        self.set_down(input, side);
                        self.beat(if side == 0 { 0.0 } else { 0.5 });
                    }
                }
            }
            return;
        }
        // --- standing: steps back to where the legs belong ---
        self.stood += dt;
        self.stance_t -= dt;
        for side in 0..2 {
            if self.legs[side].down {
                continue;
            }
            let to = self.rest(rig, side, origin, heading + (0.5 * self.astray()) as f64);
            let z = Self::ground(input, to.truncate(), origin.z);
            let leg = &mut self.legs[side];
            leg.to = if leg.t <= 0.0 { to } else { leg.to.lerp(to, ease_k(dt, 0.06) as f64) };
            leg.floor += (z - leg.floor) * ease_k(dt, 0.04) as f64;
            leg.t += dt / leg.dur.max(0.08);
            if leg.t >= 1.0 {
                self.set_down(input, side);
            }
        }
        if self.legs.iter().all(|l| l.down) {
            let off = [0, 1].map(|k| {
                let r = self.rest(rig, k, origin, heading + 0.5 * self.astray() as f64);
                ((self.legs[k].at - r).truncate().length() as f32).max((self.legs[k].at.z - origin.z).abs() as f32 * 0.3)
            });
            let first = if off[0] >= off[1] { 0 } else { 1 };
            if off[first] > 0.045 * rig.scale {
                let quick = smoothstep(0.10, 0.35, off[first]).max(smoothstep(40.0, 200.0, self.turn.abs()));
                self.due = if self.due.0 == first { (first, self.due.1 + dt) } else { (first, dt) };
                if self.due.1 > 0.24 * (1.0 - quick) {
                    let p = self.legs[first].at;
                    let lift = (0.025 + 0.10 * off[first]).min(0.07) * rig.scale;
                    self.legs[first] = Leg { down: false, at: p, from: p, to: p, dur: 0.46 - 0.22 * quick, lift, floor: p.z, ..Leg::new() };
                }
            } else {
                self.due.1 = 0.0;
            }
        }
    }

    fn set_down(&mut self, input: &PoseInput, side: usize) {
        let level = self.origin.z;
        let hard = if self.legs[side].gait { 0.55 + 0.45 * self.run } else { 0.3 };
        let leg = &mut self.legs[side];
        let z = Self::ground(input, leg.to.truncate(), level);
        let z = leg.floor + (z - leg.floor).clamp(-0.06, 0.06);
        leg.at = DVec3::new(leg.to.x, leg.to.y, z);
        leg.down = true;
        leg.t = 0.0;
        leg.v = DVec3::ZERO;
        self.footfall = self.footfall.max(hard);
        self.landed = true;
    }

    /// What to do with the hands, and on which leg to stand.
    fn gestures(&mut self, rig: &Rig, dt: f32) {
        let idle = matches!(self.act, Act::Stand | Act::Turn) && self.kneel < 0.1;
        let held = held();
        if !held.is_empty() && idle {
            let tour = held.eq_ignore_ascii_case("tour");
            if tour && self.gesture_t > 3.4 {
                self.tour += 1;
                self.gesture_t = 0.0;
            }
            let g = if tour { Some(Gesture::ALL[self.tour % Gesture::ALL.len()]) } else { Gesture::by_name(held) };
            if let Some(g) = g {
                if g != self.gesture {
                    self.begin(g);
                }
                self.gesture_hold = 1e9;
            }
        }
        if self.gesture != Gesture::None {
            // (left in the middle of it, it goes no further into it but for what it takes to
            // slow down)
            self.gesture_t += match self.gesture_out {
                Some(t) => dt * (-t / 0.05).exp(),
                None => dt,
            };
            let (into, out) = self.gesture.pace();
            // (on the move or in the air the hands are free: out of it, from wherever it is)
            if self.gesture_out.is_none() && (!idle || self.gesture_t > self.gesture_hold + into) {
                self.gesture_out = Some(0.0);
            }
            if let Some(t) = &mut self.gesture_out {
                *t += dt * if idle { 1.0 } else { 1.35 };
                if *t >= out + LATEST {
                    self.gesture_out = None;
                    self.done = [self.gesture, self.done[0]];
                    self.gesture = Gesture::None;
                    // (standing about for long it does less and less)
                    self.next_gesture = 5.0 + 7.0 * self.rand() + (0.12 * self.stood).min(8.0);
                }
            }
            self.gesture_w = self.part_w(0.0);
        } else if idle {
            self.next_gesture -= dt;
            if self.next_gesture <= 0.0 {
                // (come to a stop: the hands go to the hips, but not at every stop)
                let often = if self.since_stop > 25.0 { 0.75 } else { 0.2 };
                let arrived = self.stood < 0.6;
                if arrived && self.rand() >= often {
                    self.next_gesture = 3.0 + 4.0 * self.rand();
                } else {
                    let g = if arrived { Gesture::HandsOnHips } else { self.pick(rig) };
                    if arrived {
                        self.since_stop = 0.0;
                    }
                    self.begin(g);
                }
            }
        } else {
            self.next_gesture = self.next_gesture.max(1.5);
        }
        if idle && self.stance_t <= 0.0 && self.gesture == Gesture::None {
            // the weight onto the other leg
            self.stance = match self.stance.weight() {
                Some(w) if self.rand() < 0.5 => Stance::Easy(1 - w),
                Some(_) => Stance::Wide,
                None => Stance::Easy(if self.rand() < 0.5 { 0 } else { 1 }),
            };
            self.stance_t = 14.0 + 12.0 * self.rand();
        }
    }

    /// The next thing to do; somebody before it (the camera) gets more of its attention.
    fn pick(&mut self, rig: &Rig) -> Gesture {
        let faced = self.camera.is_some_and(|c| c.y > 0.5 && c.x.abs() < 1.2 * c.y && c.length() < 4.5);
        let lower = self.camera.is_some_and(|c| c.z < rig.head_pivot.z + 0.25);
        let done = self.done;
        let chance = |g: Gesture| {
            g.habit().0
                * match g {
                    Gesture::Lean if faced && lower => 2.6,
                    Gesture::Lean => 0.4,
                    Gesture::Present | Gesture::Wave if faced => 2.0,
                    _ => 1.0,
                }
                * if g == done[0] {
                    0.0
                } else if g == done[1] {
                    0.3
                } else {
                    1.0
                }
        };
        let mut r = self.rand() * Gesture::ALL.into_iter().map(chance).sum::<f32>();
        for g in Gesture::ALL {
            r -= chance(g);
            if r <= 0.0 {
                return g;
            }
        }
        Gesture::HandsOnHips
    }

    fn begin(&mut self, g: Gesture) {
        let (_, least, most) = g.habit();
        self.gesture = g;
        self.gesture_t = 0.0;
        self.gesture_w = 0.0;
        self.gesture_out = None;
        self.gesture_hold = least + (most - least) * self.rand();
        self.gesture_side = if self.rand() < 0.68 { 1 } else { 0 };
        if self.act != Act::Stand && self.act != Act::Turn {
            return;
        }
        let w = self.gesture_side;
        let crossed = self.rand() < 0.35;
        self.stance = match g {
            // (the hip that sticks out is the one the hand lies on)
            Gesture::HandOnHip if crossed => Stance::Cross(w),
            Gesture::HandOnHip => Stance::Easy(w),
            Gesture::Present => Stance::Cross(1 - w),
            Gesture::HairFlick | Gesture::None => self.stance,
            _ => Stance::Wide,
        };
        self.stance_t = self.gesture_hold + 3.0;
    }

    /// How far a part of the body that is `late` (s) is into the gesture (0 … 1).
    fn part_w(&self, late: f32) -> f32 {
        self.part_way(late, 0.7 * late)
    }

    /// The same for one that goes into it `late` and leaves it `after` the first (s).
    fn part_way(&self, late: f32, after: f32) -> f32 {
        let (into, out) = self.gesture.pace();
        let left = self.gesture_out.map_or(1.0, |t| 1.0 - ((t - after) / out).clamp(0.0, 1.0));
        ((self.gesture_t - late) / into).clamp(0.0, 1.0) * left
    }

    /// How late the gesture's arm on `side` is: the body goes first, and in a pair one hand
    /// before the other.
    fn arm_late(&self, side: usize) -> f32 {
        match self.gesture {
            Gesture::HandsOnHips if side != self.gesture_side => 0.26,
            Gesture::Crossed if side == self.gesture_side => 0.16,
            Gesture::Present if side == self.gesture_side => 0.12,
            _ => 0.03,
        }
    }

    fn arm_w(&self, side: usize) -> f32 {
        match self.gesture {
            Gesture::None => 0.0,
            // (folded, the arm that lies in front comes last and goes first)
            Gesture::Crossed => self.part_way(self.arm_late(side), if side == self.gesture_side { 0.0 } else { 0.24 }),
            _ => self.part_w(self.arm_late(side)),
        }
    }

    fn attitude(&self) -> Attitude {
        let s = SIDE[self.gesture_side];
        let t = self.gesture_t;
        let v = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
        let a = Attitude::default();
        match self.gesture {
            Gesture::None => a,
            Gesture::HandOnHip => Attitude { chest: v(-2.5, -2.5 * s, -4.0 * s), head: v(2.0, 0.0, -4.0 * s), ..a },
            // (looking down its nose)
            Gesture::HandsOnHips => Attitude { chest: v(-3.0, 1.5 * s, 0.0), head: v(-2.0, 0.0, 7.0 * s), shrug: 0.003, ..a },
            Gesture::Crossed => Attitude { chest: v(-2.0, 0.0, 3.0 * s), head: v(0.0, 6.0 * s, 4.0 * s), shrug: 0.004, ..a },
            Gesture::Lean => Attitude { chest: v(40.0, 0.0, 0.0), head: v(-14.0, 0.0, 4.0 * s), shrug: 0.0, bow: 1.0 },
            Gesture::Present => {
                let out = glide((t - 0.36) / 0.42);
                Attitude { chest: v(-2.5, -2.0 * s, 5.0 * s * out), head: v(2.0, -2.0 * s, -4.5 * s * out), shrug: 0.004, ..a }
            }
            Gesture::Wave => Attitude { chest: v(-1.0, 0.0, -3.5 * s), head: v(1.0, 0.0, 5.0 * s), shrug: 0.004, ..a },
            Gesture::HairFlick => {
                // the head goes back as the hand comes down, and stays there, pleased
                let flick = glide((t - 0.36) / 0.44);
                Attitude { chest: v(-2.5 * flick, 1.0 * s, 4.0 * s * (1.0 - flick)), head: v(8.0 * flick, -7.0 * s * flick, 6.0 * s * (1.0 - flick) - 5.0 * s * flick), shrug: 0.004, ..a }
            }
        }
    }

    /// How high the hips may be over a leg's point (model frame): the leg `ext` of its length.
    /// For one that is still on its way: how much higher they may be until then, let down with
    /// `push` (m/s²) and done with it `early` (s).
    #[allow(clippy::too_many_arguments)]
    fn over(&self, rig: &Rig, side: usize, q: Quat, at: Vec2, ext: f32, push: f32, early: f32) -> f32 {
        if self.was_air {
            return 9.0;
        }
        let r = self.leg_len(rig).1 * ext;
        let leg = &self.legs[side];
        let (mut tip, mut slack) = (self.local(self.tips[side].0), 0.0);
        if !leg.down {
            // (it is asked for where and when it comes down)
            let left = (1.0 - leg.t).max(0.0) * self.swing(rig, side);
            let to = DVec3::new(leg.to.x, leg.to.y, leg.floor) - (self.vel * left as f64).extend(0.0);
            (tip, slack) = (self.local(to), 0.5 * push * (left - early).max(0.0).powi(2));
        }
        let hip = q * (rig.hip[side] - rig.pelvis);
        let h = (at + hip.truncate() - tip.truncate()).length().min(r * 0.70);
        tip.z + (r * r - h * h).sqrt() - hip.z + slack
    }

    /// How long the step takes that the leg makes now (s).
    fn swing(&self, rig: &Rig, side: usize) -> f32 {
        let leg = &self.legs[side];
        if !leg.gait {
            return leg.dur;
        }
        let (_, rate, duty) = self.gait_now(rig);
        (1.0 - leg.t0) * (1.0 - duty) / (rate * (1.0 + self.hurry))
    }

    /// The gait now: the length of a step (m), the cycles a second, the share a leg stands.
    fn gait_now(&self, rig: &Rig) -> (f32, f32, f32) {
        let (step, rate, duty) = gait_at(rig, self.speed, self.run);
        // (low down it goes in short steps, and in shorter ones sideways: a leg reaches across)
        let short = (1.0 - 0.4 * smoothstep(0.2, 0.5, self.kneel)) * (1.0 - 0.12 * self.course.x.abs());
        (step * short, (rate * 0.5 / short).clamp(0.55, 2.4), duty)
    }

    /// The hips, the chest and the head on their way to where they belong.
    fn body(&mut self, rig: &Rig, input: &PoseInput, dt: f32) {
        let sc = rig.scale;
        let (walk, run) = (self.walk, self.run);
        let strut = walk * (1.0 - run) * (0.45 + 0.55 * (self.speed / 1.35).min(1.0));
        let still = (1.0 - walk) * (1.0 - self.air);
        let att = self.attitude();
        let g = glide(self.gesture_w);
        // (the head goes first in a gesture, the trunk after it)
        let gc = if self.gesture == Gesture::None { 0.0 } else { glide(self.part_w(0.05)) };
        let kneeling = self.kneel * (1.0 - smoothstep(0.05, 0.35, walk));
        let creeping = self.kneel * smoothstep(0.05, 0.35, walk);
        let t = self.time;
        // where the cycle is; the trunk's part of it comes a little after the legs'
        let u = self.phase + self.slip.x;
        let (step, rate, duty) = self.gait_now(rig);
        let after = |s: f32| u - s * rate;
        let wave = |u: f32| (TAU * u).cos();

        // --- the turn: the head first after the heading, then the hips, and the legs under them ---
        self.head_lag.go(0.0, 3.0, 1.0, dt);
        self.lag.go(0.0, 1.7 + 0.5 * walk, 0.95, dt);
        // (going sideways or backwards out of its own eyes: the hips half towards the way)
        let mut aside = self.course.x.atan2(self.course.y).to_degrees();
        if aside.abs() > 90.0 {
            aside -= 180.0 * aside.signum();
        }
        let aside = aside.clamp(-60.0, 60.0) * walk * 0.6;
        // how fast the body itself comes round (degrees a second)
        let round = (self.turn + self.lag.v).clamp(-400.0, 400.0);

        // --- hips: over the standing leg, that side up, the leg in front leading ---
        let pop = -(TAU * (after(0.04) - 0.04)).sin();
        let bow = att.bow * g;
        let lead = -wave(after(0.05) + 0.03);
        let weight = self.stance.weight().map_or(0.0, |w| SIDE[w]);
        // (it leans off the leg that is about to step)
        let busy = |k: usize| !self.legs[k].down || (self.due.0 == k && self.due.1 > 0.0);
        let off = if self.gait || self.was_air { 0.0 } else if busy(0) == busy(1) { 0.0 } else if busy(0) { 1.0 } else { -1.0 };
        self.shift.go(off, 2.0, 1.0, dt);
        let sway = (0.41 * t).sin() + 0.5 * (0.67 * t + 1.0).sin();
        let bank = (self.speed * round.to_radians() / 9.81).atan().to_degrees().clamp(-14.0, 14.0) * walk;
        let mut x = weight * 0.044 * still * (1.0 - kneeling) + (0.022 * self.shift.x + 0.0015 * sway) * still;
        // (all of it over the points as they stand, not over where they should)
        if still > 0.0 && !self.was_air {
            let mid = (0..2).map(|k| self.local(self.tips[k].0).x).sum::<f32>() * 0.5;
            x += mid.clamp(-0.08, 0.08) * 0.35 * still;
        }
        let y = rig.pelvis.y + 0.004 * strut - 0.02 * run - 0.105 * bow - 0.07 * self.squat;
        // yaw (counter-clockwise positive), roll (right side down positive), pitch (forwards)
        let push = self.accel.y.clamp(-7.0, 7.0);
        let yaw = -aside + 7.0 * weight * still * (1.0 - g * 0.3);
        let roll = -weight * 6.5 * still * (1.0 - kneeling) + bank * 0.45;
        let pitch = 1.5 * strut + 12.0 * run * walk + 2.0 * still + push * 0.6 + 16.0 * creeping + 6.0 * kneeling + 24.0 * self.squat + 20.0 * bow;
        self.hips_turn.go(Vec3::new(yaw, roll, pitch.clamp(-20.0, 40.0)), 2.8, 0.95, dt);
        let gait_turn = Vec3::new(lead * (8.5 * strut + 9.0 * run * walk), pop * (3.2 * strut + 3.2 * run * walk), 0.0);
        self.pelvis = self.hips_turn.x + gait_turn - Vec3::X * self.lag.x;
        let q = self.hips_q(self.pelvis);

        // --- how high: standing as the legs allow, nearly straight under it ---
        let carry = {
            let c = Self::faced(self.heading, self.carry.x.as_dvec3());
            let far = c.truncate().length();
            let c2 = if far > 1e-5 { c.truncate() * (give_way(far, 0.05, 0.14) / far) } else { Vec2::ZERO };
            c2.extend(c.z.signum() * give_way(c.z.abs(), 0.08, 0.26))
        };
        let here = self.hips.x.truncate();
        // (standing in the A the knees are a little soft, or they could not come together)
        let stands = if self.stance == Stance::Wide { 0.984 } else { 0.990 };
        let base = rig.pelvis.z - (0.014 + 0.028 * strut) * sc;
        let mut z = base;
        for k in 0..2 {
            let free = self.stance.weight().is_some_and(|w| w != k);
            z = least(z, self.over(rig, k, q, here, if free { 0.992 } else { stands }, PUSH, 0.0), 0.02);
        }
        z -= 0.26 * self.squat * sc;
        z = z + (0.335 * sc - z) * glide(kneeling);
        // walking it goes over the standing leg as over a pole, and is lowest between two steps:
        // as low as the legs, as wide apart as they get, need it
        let ahead = duty * step * (1.0 - 0.12 * self.run) + 0.02;
        let reach = self.leg_len(rig).1;
        let low = {
            let r = 0.988 * reach;
            (r * r - (ahead * ahead).min(0.4 * r * r)).sqrt() + (rig.pelvis.z - rig.hip[0].z) + 0.007 * sc
        };
        let low = low.min(base);
        let high = (low + 0.052 * sc).min(base + 0.012 * sc);
        let walked = low + (high - low) * (0.5 - 0.5 * wave(2.0 * (u - 0.035)));
        // running: down into the standing leg, up off it and through the air
        let ran = base - (0.106 + 0.020 * wave(2.0 * (u - 0.215))) * sc;
        let going = walked + (ran - walked) * run - 0.20 * creeping * sc - 0.18 * self.squat * sc;
        self.hips.go(Vec3::new(x, y, z), 3.2, 0.95, dt);
        let gait_sway = pop * (0.015 * strut + 0.012 * run * walk);
        // (the cycle's own curve as it is: it needs no spring)
        let mut seat = self.hips.x + Vec3::X * gait_sway;
        seat.z += (going - seat.z) * walk;
        let up = self.pace[2].go(if self.was_air { 1.0 } else { 0.0 }, 2.2, 1.0, dt);
        seat.z += (base + 0.02 - seat.z) * up;
        seat += carry;
        seat.z += 0.0025 * (1.55 * t).sin() * still;
        // never higher than the legs that carry it reach
        // (held down in good time and gently, and at the last as hard as it takes)
        let slack = 0.5 * self.aloft() + 0.4 * glide(kneeling);
        let held = |push: f32, early: f32| {
            let o = [0, 1].map(|k| self.over(rig, k, q, seat.truncate(), 0.9945, push, early) + slack);
            (seat.z - o[0].min(o[1]), seat.z - least(seat.z, least(o[0], o[1], 0.02), 0.02))
        };
        let (soon, down) = (held(PUSH, 0.03).0.max(0.0), held(30.0, 0.0).1);
        let before = self.press.x;
        self.press.go(soon, 3.4, 1.0, dt);
        if self.press.x < down {
            self.press = Spring { x: down, v: ((down - before) / dt).clamp(-2.0, 2.0) };
        }
        seat.z -= self.press.x;
        self.seat = seat;

        // --- chest: against the hips ---
        let step2 = wave(2.0 * (after(0.047) - 0.08));
        // (running it folds over the leg that takes the weight and opens up in the air)
        let fold = 0.94 * wave(2.0 * (u - 0.25));
        let breath = (1.55 * t).sin();
        let mut chest = Vec3::new(
            // forwards
            -3.0 * strut + 18.0 * run * walk + push * 1.0 - 3.5 * still,
            // to the right
            weight * 6.0 * still * (1.0 - kneeling) + bank * 0.35 - 1.2 * self.shift.x * still,
            // turned right
            6.0 * weight * still + (round * 0.03).clamp(-8.0, 8.0),
        );
        chest.z += aside * 0.5 - self.astray() * 0.40 + self.look.clamp(-40.0, 40.0) * (1.0 - 0.6 * run);
        chest += att.chest * gc;
        chest.x += 30.0 * self.squat + 12.0 * creeping + 8.0 * kneeling;
        let up = (self.rise / 4.0).clamp(-1.0, 1.0);
        chest.x += self.air * (if up > 0.0 { -5.0 * up } else { -7.0 * up });
        // against the bus's sway
        chest.y += input.sway.x.clamp(-4.0, 4.0) * -1.8;
        chest.x += input.sway.y.clamp(-4.0, 4.0) * -1.8;
        self.chest.go(chest, 2.6, 0.92, dt);
        let gait_chest = Vec3::new(
            0.8 * step2 * strut + 15.0 * fold * run * walk + 0.8 * breath * still,
            -pop * (2.2 * strut + 2.2 * run * walk),
            -lead * (10.0 * strut + 11.0 * run * walk),
        );
        self.trunk = self.chest.x + gait_chest;
        self.shoulders.go(att.shrug * g + 0.004 * breath * still + 0.010 * self.air, 3.0, 0.9, dt);

        // --- head: level over all that, ahead of a turn, the chin up ---
        let mut head = Vec3::new(
            3.5 - 3.0 * run * walk,
            (round * 0.05).clamp(-16.0, 16.0),
            -weight * 3.0 * still + bank * 0.25,
        );
        head += att.head * g;
        head.x += self.air * 4.0 * up - 24.0 * self.bowed;
        self.head.go(head, 2.8, 0.92, dt);
        self.gaze = self.head.x + Vec3::new(-0.6 * step2 * strut, self.head_lag.x, -pop * 0.8 * strut);
        // (a neck turns so far against the trunk)
        let trunk = self.lag.x - self.hips_turn.x.x + self.trunk.z;
        let off = angle_diff(trunk as f64, self.gaze.y as f64) as f32;
        self.gaze.y = trunk + off.signum() * give_way(off.abs(), 34.0, 58.0);
        let together = if self.stance == Stance::Wide { 0.75 } else { 0.0 };
        self.knees.go(together, 1.4, 1.0, dt);
    }

    fn hips_q(&self, t: Vec3) -> Quat {
        Quat::from_rotation_z(t.x.to_radians()) * Quat::from_rotation_y(t.y.to_radians()) * Quat::from_rotation_x(-t.z.to_radians())
    }

    /// The thigh, and from the knee to the point.
    fn leg_len(&self, rig: &Rig) -> (f32, f32) {
        let spike = (rig.knee[1] - rig.rest_foot(1)).length();
        (spike, (rig.thigh + spike) * 0.9995)
    }

    /// Where the arms go this moment, before their springs.
    fn arm_goal(&mut self, rig: &Rig, side: usize) -> (ArmPose, HandShape) {
        let (walk, run) = (self.walk, self.run);
        let strut = walk * (1.0 - run);
        let t = self.time;
        // forwards with the other leg; the elbow and the wrist come after (what is sent through
        // the arm's springs is so much earlier than it is seen)
        let rate = gait_at(rig, self.speed, self.run).1 * 0.5;
        let u = self.phase + self.slip.x + 0.5 * side as f32 + 0.045 * rate.min(2.4);
        let fold = (TAU * 2.0 * (self.phase + self.slip.x - 0.205 + 0.045 * rate.min(2.4))).cos();
        let ang = |late: f32| -(TAU * (u - late)).cos();
        let slow = [(0.61 * t + side as f32 * 1.9).sin(), (0.43 * t + 2.0 + side as f32).sin()];
        let still = 1.0 - walk;
        let amp = (0.4 + 0.6 * (self.speed / 1.35).min(1.2)) * strut * 0.88;
        // held off the body: in front the hand comes in before the hip, behind it goes out to
        // the side, the hand drooping from the wrist
        let back = 0.5 - 0.5 * ang(0.05);
        let hang = hanging(
            rig,
            2.0 * still + 0.7 * slow[0] * still + amp * (25.0 * ang(0.02) - 3.0) - 1.6 * self.accel.y.clamp(-6.0, 6.0),
            12.0 + (6.0 + 9.0 * back) * strut + 0.6 * slow[1] * still,
            17.0 + 1.2 * slow[1] * still + amp * (9.0 + 7.0 * ang(0.08)),
            4.0 + amp * (13.0 - 11.0 * ang(0.16)),
            16.0 + amp * (14.0 - 22.0 * back),
        )
        .back_out(38.0 - 8.0 * strut);
        let mut arm = hang;
        let mut shape = HandShape::Relaxed;
        if run > 0.01 {
            // both arms thrown back behind it, nearly straight: level over the standing leg,
            // flying up as it opens
            let back = hanging(rig, -64.0 + 19.0 * fold + 4.0 * ang(0.0), 20.0, 11.0 + 4.0 * ang(0.1), -10.0, 10.0);
            arm = arm.mix(back, run * walk);
            if run > 0.5 {
                shape = HandShape::Open;
            }
        }
        if self.kneel > 0.01 {
            let k = self.kneel * (1.0 - smoothstep(0.05, 0.4, walk));
            // one hand on the raised knee, the other on the floor's side
            let on = if side == 0 {
                ArmPose { wrist: Vec3::new(-0.02, 0.27, -0.22), pole: Vec3::new(1.0, -0.3, -0.4), dir: Vec3::new(-0.25, 0.8, -0.55), palm: Vec3::new(0.0, -0.4, -1.0) }
            } else {
                hanging(rig, 6.0, 17.0, 16.0, -18.0, 16.0)
            };
            arm = arm.mix(on, k);
            if k > 0.5 && side == 0 {
                shape = HandShape::Rest;
            }
        }
        if self.air > 0.01 {
            let up = (self.rise / 4.0).clamp(-1.0, 1.0);
            let first = side != self.lead;
            // (a hop, no leap: the arms come a little off the body and are not flung out)
            let rising = hanging(rig, if first { 24.0 } else { -16.0 }, 24.0, 32.0, -2.0, 14.0);
            let falling = hanging(rig, if first { 9.0 } else { -9.0 }, 42.0, 28.0, -10.0, 14.0);
            arm = arm.mix(falling.mix(rising, smoothstep(-0.4, 0.5, up)), self.air);
        }
        let squat = self.squat * (1.0 - self.air);
        if squat > 0.02 {
            let low = hanging(rig, -18.0, 32.0, 28.0, -8.0, 14.0);
            arm = arm.mix(low, squat);
        }
        if self.gesture != Gesture::None {
            if let Some((to, s)) = self.gesture_arm(rig, side) {
                let w = self.arm_w(side);
                arm = arm.mix(to, w);
                // (off the hip or the other arm first, and only then down: the fingers are
                // still bent round it)
                let off = (PI * glide(w).powf(1.6)).sin().powi(2);
                match s {
                    HandShape::Hip => arm.wrist += Vec3::new(0.07, 0.05, 0.0) * off,
                    HandShape::Fold if side == self.gesture_side => arm.wrist.y += 0.05 * off,
                    _ => {}
                }
                // (the hand takes its shape as it comes near, and lets go of it at once)
                if w > if self.gesture_out.is_some() { 0.995 } else { 0.45 } {
                    shape = s;
                }
            }
        }
        (arm, shape)
    }

    /// What an arm does in the gesture made now (None: it hangs).
    fn gesture_arm(&self, rig: &Rig, side: usize) -> Option<(ArmPose, HandShape)> {
        let own = side == self.gesture_side;
        let t = self.gesture_t;
        let live = (1.3 * self.time + side as f32).sin();
        let k = (rig.upper_arm + rig.forearm) / 0.438;
        let p = |wrist: [f32; 3], pole: [f32; 3], dir: [f32; 3], palm: [f32; 3]| ArmPose {
            wrist: Vec3::from(wrist) * k,
            pole: Vec3::from(pole),
            dir: Vec3::from(dir).normalize_or(-Vec3::Z),
            palm: Vec3::from(palm).normalize_or(-Vec3::X),
        };
        // (from the right shoulder: x outwards, y forwards, z up)
        let hip = self.on_hip(rig, side);
        match self.gesture {
            Gesture::None => None,
            Gesture::HandOnHip => own.then_some((hip, HandShape::Hip)),
            Gesture::HandsOnHips => Some((hip, HandShape::Hip)),
            // The forearms are cones as wide as a hand at the cuffs. The one behind goes up from
            // its elbow, its hand on the other sleeve; the one in front lies level under the
            // bust, over the other's thin end, its hand round that elbow.
            Gesture::Crossed => Some(if own {
                (p([-0.174, 0.166, -0.195], [0.96, -0.09, -0.26], [-0.95, 0.19, 0.26], [0.32, -0.74, 0.59]), HandShape::Fold)
            } else {
                (p([-0.137, 0.162, -0.057], [0.55, 0.17, -0.82], [-0.99, -0.14, 0.0], [0.31, -0.90, -0.30]), HandShape::Fold)
            }),
            // (straight down from the shoulders, the trunk bent forwards by some fifty degrees)
            Gesture::Lean => Some((hanging(rig, 56.0 + 1.5 * live, 5.0, 10.0, 2.0, 8.0).back_out(55.0), HandShape::Relaxed)),
            Gesture::Present => Some(if own {
                // up before the shoulder, a moment there, and out
                let near = p([0.045, 0.205, 0.015], [0.8, -0.2, -1.0], [-0.12, 0.15, 0.95], [-0.5, -0.8, 0.2]);
                let out = p([0.300, 0.105, -0.075 + 0.003 * live], [0.3, -0.35, -1.0], [0.93, 0.30, 0.10], [0.0, 0.10, 1.0]);
                let f = (t - 0.38) / 0.46;
                (near.mix(out, f), if f > 0.4 { HandShape::Offer } else { HandShape::Relaxed })
            } else {
                (hip, HandShape::Hip)
            }),
            Gesture::Wave => own.then(|| {
                let flap = (TAU * 1.9 * (t - 0.34).max(0.0)).sin() * glide((t - 0.30) / 0.3) * (1.0 - glide((t - 1.0) / 0.5));
                (p([-0.010, 0.240, -0.010], [1.0, 0.1, -0.8], [0.10 + 0.16 * flap, 0.12 + 0.22 * flap, 0.95], [-0.1, 0.95, -0.2]), HandShape::Open)
            }),
            Gesture::HairFlick => own.then(|| {
                // up by the pigtail, and away from it outwards and down
                let f = (t - 0.52) / 0.50;
                let from = p([0.150, 0.090, 0.110], [0.7, -0.1, -1.0], [0.05, -0.20, 0.97], [-0.6, -0.7, 0.1]);
                let to = p([0.215, 0.115, -0.225], [0.4, -0.8, -0.2], [0.62, 0.42, -0.62], [-0.3, -0.5, -0.8]);
                let out = from.mix(to, f);
                let rest = hanging(rig, 4.0, 14.0, 18.0, 4.0, 16.0);
                (out.mix(rest, (t - 1.2) / 0.75), if f < 0.9 { HandShape::Open } else { HandShape::Relaxed })
            }),
        }
    }

    /// A hand on its hip, the arm as it is from the shoulder: it stays there whatever the
    /// trunk does over the hips.
    fn on_hip(&self, rig: &Rig, side: usize) -> ArmPose {
        let s = Vec3::new(SIDE[side], 1.0, 1.0);
        let (hips_m, hips_q, trunk_m, trunk_q) = self.trunk_at(rig);
        let to_trunk = |v: Vec3| (trunk_q.inverse() * (hips_q * (v * s))) * s;
        // (from between the hips: beside the skirt and a little behind its middle, the fingers
        // forwards and down round it)
        let at = hips_m.transform_point3(rig.pelvis + Vec3::new(0.192, -0.074, 0.075) * s * rig.scale);
        ArmPose {
            wrist: trunk_q.inverse() * (at - self.shoulder_at(rig, side, trunk_m)) * s,
            pole: Vec3::new(1.0, -0.33, 0.02),
            dir: to_trunk(Vec3::new(-0.186, 0.930, -0.318).normalize()),
            palm: to_trunk(Vec3::new(-0.985, 0.028, 0.168).normalize()),
        }
    }

    /// The hips and the trunk as drawn: where they are and how they are turned.
    fn trunk_at(&self, rig: &Rig) -> (Affine3A, Quat, Affine3A, Quat) {
        let d = |deg: f32| deg.to_radians();
        let hips_q = self.hips_q(self.pelvis);
        let hips_m = Affine3A::from_translation(self.seat - rig.pelvis) * about(rig.pelvis, hips_q);
        let c = self.trunk;
        let chest_q = Quat::from_rotation_z(-d(c.z)) * Quat::from_rotation_y(d(c.y)) * Quat::from_rotation_x(-d(c.x));
        (hips_m, hips_q, hips_m * about(rig.waist, chest_q), hips_q * chest_q)
    }

    fn shoulder_at(&self, rig: &Rig, side: usize, trunk_m: Affine3A) -> Vec3 {
        let raised = Vec3::new(-SIDE[side] * 0.25, 0.0, 1.0) * self.shoulders.x * rig.scale;
        trunk_m.transform_point3(rig.shoulder[side] + raised)
    }

    fn arms(&mut self, rig: &Rig, dt: f32) {
        for side in 0..2 {
            let (arm, shape) = self.arm_goal(rig, side);
            let arm = arm.of(side);
            // (the elbow leads, the wrist follows it, the hand comes last)
            let w = self.arm_w(side);
            let hz = 3.2 + 0.8 * w + 1.8 * self.run;
            self.wrist[side].go(arm.wrist, hz, 0.92, dt);
            self.pole[side].go(arm.pole, hz + 0.4, 0.95, dt);
            self.hand[side].go(arm.hand(), 2.5 + 0.8 * w + 1.2 * self.run, 0.90, dt);
            self.shapes[side] = shape;
        }
    }

    /// The bone transforms now.
    pub fn bones(&self, rig: &Rig) -> Posed {
        let d = |deg: f32| deg.to_radians();
        let (hips_m, hips_q, trunk_m, trunk_q) = self.trunk_at(rig);
        let (spike, reach) = self.leg_len(rig);
        let pc = self.seat;
        // the head stays level, whatever the trunk does: its own nod, turn and tilt
        let h = self.gaze;
        let head_w = yaw_quat(h.y) * Quat::from_rotation_y(d(h.z)) * Quat::from_rotation_x(d(h.x));
        let head_rel = limit_quat(trunk_q.inverse() * head_w, d(70.0));
        let head_m = trunk_m * about(rig.head_pivot, head_rel);

        let mut b = [Affine3A::IDENTITY; SLOTS];
        b[HIP] = hips_m;
        b[MAIN] = trunk_m;
        b[HEAD] = head_m;
        let mut posed = Posed {
            bones: [Affine3A::IDENTITY; SLOTS],
            hip: [Vec3::ZERO; 2],
            knee: [Vec3::ZERO; 2],
            ankle: [Vec3::ZERO; 2],
            elbow: [Vec3::ZERO; 2],
            wrist: [Vec3::ZERO; 2],
            sole: [0.0; 2],
            knee_flex: [0.0; 2],
            ankle_flex: [0.0; 2],
            leg_miss: [0.0; 2],
            neck: head_m.transform_point3(rig.neck),
            ok: true,
        };
        // --- legs ---
        let fwd = hips_q * Vec3::Y;
        let out = Self::turned(self.heading, Vec3::X);
        let kneeling = glide(self.kneel * (1.0 - smoothstep(0.05, 0.35, self.walk)));
        let aloft = self.aloft();
        for side in 0..2 {
            let hip_at = hips_m.transform_point3(rig.hip[side]);
            let leg = &self.legs[side];
            let mut tip = self.local(leg.tip(out * SIDE[side] as f64));
            if aloft > 0.0 {
                tip = tip.lerp(self.air_legs[side].x, aloft);
            }
            // (the knees lean together on straight legs; bent that far they would cross)
            let bent = 1.0 - (tip - hip_at).length() / reach;
            let together = self.knees.x * (1.0 - self.walk) * (1.0 - smoothstep(0.025, 0.11, bent));
            let mut pole = fwd + hips_q * Vec3::new(-SIDE[side] * (0.10 + together), 0.0, 0.18);
            if kneeling > 0.0 {
                // the left point before it, the right knee on the floor, its spike behind
                let q = yaw_quat(-self.pelvis.x);
                let at = if side == 0 { Vec3::new(-0.10, 0.44, 0.0) } else { Vec3::new(0.09, -0.52, 0.05) };
                let to = q * (at * rig.scale) + Vec3::new(pc.x, pc.y, 0.0);
                tip = tip.lerp(to, kneeling);
                if side == 1 {
                    pole = pole.lerp(fwd * 0.6 - Vec3::Z, kneeling);
                }
            }
            // (a leg in the air never quite straightens: it would snap)
            let off = tip - hip_at;
            let far = off.length();
            let loose = if leg.down { aloft } else if leg.flown { 1.0 } else { smoothstep(0.0, 0.10, leg.t).max(aloft) };
            let late = if leg.down { 0.0 } else { smoothstep(0.85, 1.0, leg.t) * (1.0 - aloft) };
            let free = (0.96 + 0.03 * late) * reach;
            if far > free && loose > 0.0 {
                let to = give_way(far, free, (0.988 + 0.009 * late) * reach);
                tip = hip_at + off * (1.0 + (to / far - 1.0) * loose);
            }
            // (the spike ends in a small flat disc: leaned, it stands on its rim)
            let lean = (tip - hip_at).normalize_or(-Vec3::Z);
            tip.z += 0.013 * rig.scale * (1.0 - lean.z * lean.z).max(0.0).sqrt();
            let (knee_at, tip_at, hinge) = two_bone(hip_at, rig.thigh, spike, tip, pole);
            let foot0 = rig.rest_foot(side);
            let r_thigh = bone_rot(rig.knee[side] - rig.hip[side], Vec3::X, knee_at - hip_at, hinge);
            let r_shin = bone_rot(foot0 - rig.knee[side], Vec3::X, tip_at - knee_at, hinge);
            b[THIGH[side]] = joint_xf(rig.hip[side], hip_at, r_thigh);
            let shin = joint_xf(rig.knee[side], knee_at, r_shin);
            b[SHIN[side]] = shin;
            b[FOOT[side]] = shin;
            b[TOE[side]] = shin;
            posed.hip[side] = hip_at;
            posed.knee[side] = knee_at;
            posed.ankle[side] = tip_at;
            posed.sole[side] = tip_at.z;
            posed.leg_miss[side] = (tip_at - tip).length();
            let (a, c) = ((knee_at - hip_at).normalize_or(-Vec3::Z), (tip_at - knee_at).normalize_or(-Vec3::Z));
            posed.knee_flex[side] = a.dot(c).clamp(-1.0, 1.0).acos().to_degrees();
        }
        // --- arms ---
        for side in 0..2 {
            let s = SIDE[side];
            let sh_at = self.shoulder_at(rig, side, trunk_m);
            let max = (rig.upper_arm + rig.forearm) * 0.985;
            let mut w = self.wrist[side].x;
            if w.length() > max {
                w *= max / w.length();
            }
            let pole = trunk_q * self.pole[side].x.normalize_or(-Vec3::Y);
            let (el, wr, _) = two_bone(sh_at, rig.upper_arm, rig.forearm, sh_at + trunk_q * w, pole);
            let a1 = (el - sh_at).normalize_or(-Vec3::Z);
            let c1 = (wr - el).normalize_or(-Vec3::Z);
            let f1 = c1 - a1 * a1.dot(c1);
            let f1 = if f1.length_squared() < 1e-6 { -pole } else { f1 };
            let f1 = (f1 - a1 * a1.dot(f1)).normalize_or(Vec3::Y);
            let bend = a1.dot(c1).clamp(-1.0, 1.0).acos();
            let f2 = f1 * bend.cos() - a1 * bend.sin();
            let a0 = rig.elbow[side] - rig.shoulder[side];
            let c0 = rig.wrist[side] - rig.elbow[side];
            let r_upper = bone_rot(a0, Vec3::Y, a1, f1);
            let r_fore = bone_rot(c0, Vec3::Y, c1, f2);
            // the hand goes on from the forearm, turned about it and bent at the wrist - so far
            // and no further, and never at a jolt
            let want = trunk_q * self.hand[side].q * Quat::from_mat3a(&basis(c0, -Vec3::Z)).inverse();
            let fore = Quat::from_mat3a(&r_fore).normalize();
            let rel = fore.inverse() * want;
            let along = c0.normalize_or(Vec3::X * s);
            let twist = Quat::from_xyzw(0.0, 0.0, 0.0, rel.w) + Quat::from_vec4((along * Vec3::new(rel.x, rel.y, rel.z).dot(along)).extend(0.0));
            let twist = if twist.length_squared() > 1e-6 { twist.normalize() } else { Quat::IDENTITY };
            let bend = rel * twist.inverse();
            let bend = if bend.w < 0.0 { -bend } else { bend };
            let (axis, by) = bend.to_axis_angle();
            let bend = if axis.is_finite() { Quat::from_axis_angle(axis, give_way(by, d(48.0), d(74.0))) } else { Quat::IDENTITY };
            let r_hand = Mat3A::from_quat((fore * bend * twist).normalize());
            b[UPPER[side]] = joint_xf(rig.shoulder[side], sh_at, r_upper);
            b[FORE[side]] = joint_xf(rig.elbow[side], el, r_fore);
            b[HAND[side]] = joint_xf(rig.wrist[side], wr, r_hand);
            for k in 0..12 {
                b[FINGER0 + side * 12 + k] = b[HAND[side]];
            }
            posed.elbow[side] = el;
            posed.wrist[side] = wr;
        }
        posed.ok = b.iter().all(|m| m.is_finite());
        if posed.ok {
            posed.bones = b;
        }
        posed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The skeleton of `J_MurderDrones`.
    fn rig() -> Rig {
        let pair = |x: f32, y: f32, z: f32| [Vec3::new(-x, y, z), Vec3::new(x, y, z)];
        Rig {
            gait: None,
            hip: pair(0.0762, -0.0076, 0.8433),
            knee: pair(0.0762, -0.0089, 0.5829),
            ankle: pair(0.0762, -0.0062, 0.0739),
            shoulder: pair(0.1587, 0.0, 1.1627),
            elbow: pair(0.3416, 0.0, 1.1627),
            wrist: pair(0.5969, 0.0, 1.1627),
            waist: Vec3::new(0.0, 0.0, 1.0109),
            neck: Vec3::new(0.0, 0.0051, 1.2548),
            head_pivot: Vec3::new(0.0, 0.0063, 1.2548),
            pelvis: Vec3::new(0.0, -0.0076, 0.8433),
            thigh: 0.2604,
            shin: 0.509,
            upper_arm: 0.1829,
            forearm: 0.2553,
            sole: 0.0005,
            ankle_h: 0.0735,
            heel: -0.0713,
            ball: 0.112,
            toe: 0.1833,
            ball_h: 0.0215,
            head_top: 1.7142,
            seat_lift: 0.0853,
            scale: 0.9794,
            walk_step: 0.6,
            arm_swing: 0.5,
            hip_sway: 1.0,
        }
    }

    struct Walk {
        rig: Rig,
        d: Drone,
        at: DVec2,
        heading: f64,
        foot: PlayerFoot,
        dt: f64,
        /// Which way it goes against the way it faces (degrees).
        aside: f64,
    }

    impl Walk {
        fn new(seed: u32, hz: f64) -> Walk {
            Walk { rig: rig(), d: Drone::new(seed), at: DVec2::new(40.0, -7.0), heading: 30.0, foot: PlayerFoot::default(), dt: 1.0 / hz, aside: 0.0 }
        }

        fn go(&mut self, speed: f64) -> Posed {
            let (s, c) = (self.heading + self.aside).to_radians().sin_cos();
            let velocity = DVec2::new(s, c) * speed;
            self.at += velocity * self.dt;
            let input = PoseInput { origin: self.at.extend(3.0 + self.foot.lift as f64), heading: self.heading, velocity, ..Default::default() };
            self.d.advance(&self.rig, &input, &self.foot, self.dt as f32);
            let p = self.d.bones(&self.rig);
            assert!(p.ok);
            p
        }

        fn world(&self, l: Vec3) -> DVec3 {
            self.at.extend(3.0 + self.foot.lift as f64) + Drone::turned(self.heading, l)
        }

        fn for_s(&mut self, secs: f64, speed: f64, mut each: impl FnMut(&Walk, &Posed)) {
            for _ in 0..(secs / self.dt).round() as i32 {
                let p = self.go(speed);
                each(self, &p);
            }
        }
    }

    #[test]
    fn a_standing_point_does_not_slide() {
        let forwards = [(0.6, 60.0, 0.0), (1.45, 60.0, 0.0), (1.45, 24.0, 0.0), (4.2, 60.0, 0.0), (2.6, 144.0, 0.0)];
        let about = [(1.45, 60.0, 90.0), (1.45, 60.0, 180.0), (1.45, 60.0, -135.0), (4.2, 60.0, 180.0), (4.2, 60.0, -90.0)];
        for (speed, hz, aside) in forwards.into_iter().chain(about) {
            let mut w = Walk::new(3, hz);
            // (to and fro: it turns about in the middle of a step)
            w.for_s(1.0, 0.0, |_, _| ());
            w.for_s(1.3, speed, |_, _| ());
            w.aside = aside;
            w.for_s(0.6, speed, |_, _| ());
            let mut was = [None::<DVec3>; 2];
            let mut steps = 0;
            w.for_s(5.0, speed, |w, p| {
                for side in 0..2 {
                    let now = w.d.stands(side).then(|| w.world(p.ankle[side]));
                    if let (Some(a), Some(b)) = (was[side], now) {
                        // (within a frame of low rate it may have gone up and come down again)
                        let d = (a - b).truncate().length();
                        assert!(d < if speed > 3.0 { 0.012 } else { 0.003 }, "{speed} m/s, {aside}°, {hz} Hz: slid {d}");
                        assert!((b.z - 3.0).abs() < 0.03, "{speed}: the point at {}", b.z - 3.0);
                    }
                    if was[side].is_none() && now.is_some() {
                        steps += 1;
                    }
                    was[side] = now;
                }
                let hip = (p.hip[0].z + p.hip[1].z) * 0.5;
                assert!(hip > if speed > 3.0 { 0.68 } else { 0.70 }, "{speed} m/s, {aside}°: the hips at {hip}");
            });
            assert!(steps >= 6, "{speed} m/s: {steps} steps");
        }
    }

    /// Right about in the middle of a step, as the keys have it all the time: no splits.
    #[test]
    fn it_turns_about_at_a_walk_and_a_run() {
        for (speed, dip) in [(1.45, 0.63), (4.2, 0.60)] {
            for start in 0..12 {
                let mut w = Walk::new(7, 60.0);
                w.for_s(1.5 + 0.045 * start as f64, speed, |_, _| ());
                let (mut least, mut reach) = (f32::MAX, 0.0f32);
                for k in 0..90 {
                    let turn = (k as f64 / 11.0).min(1.0);
                    w.heading = 30.0 + 180.0 * turn;
                    let p = w.go(speed * (1.0 - 2.0 * turn).abs());
                    least = least.min((p.hip[0].z + p.hip[1].z) * 0.5);
                    for side in 0..2 {
                        reach = reach.max((p.ankle[side] - p.hip[side]).truncate().length());
                    }
                }
                assert!(least > dip, "{speed} m/s, {start}: the hips down to {least}");
                assert!(reach < 0.80, "{speed} m/s, {start}: a leg {reach} m away");
                assert!(w.d.legs.iter().any(|l| l.down || l.gait));
            }
        }
    }

    /// Read off the series (V from behind): a cycle of a second, a leg on
    /// the floor for some 62 % of it, the point lifted by 10 … 12 cm, the points close to but not
    /// on one line, the hips nearly still.
    #[test]
    fn it_walks_as_in_the_series() {
        let speed = 1.2;
        let mut w = Walk::new(5, 120.0);
        w.for_s(3.0, speed, |_, _| ());
        let (mut thigh, mut knee, mut lane, mut z) = ((0.0f32, 0.0f32), 0.0f32, (f32::MAX, 0.0f32), (f32::MAX, f32::MIN));
        let (mut down, mut touch, mut up, mut stood, mut frames) = ([true; 2], Vec::new(), 0.0f32, 0, 0);
        w.for_s(6.0, speed, |w, p| {
            for side in 0..2 {
                let t = p.knee[side] - p.hip[side];
                let a = t.y.atan2(-t.z).to_degrees();
                thigh = (thigh.0.min(a), thigh.1.max(a));
                knee = knee.max(p.knee_flex[side]);
                up = up.max(p.ankle[side].z);
                frames += 1;
                if w.d.stands(side) {
                    stood += 1;
                    let x = p.ankle[side].x * SIDE[side];
                    lane = (lane.0.min(x), lane.1.max(x));
                    if !down[side] {
                        touch.push(p.knee_flex[side]);
                    }
                }
                down[side] = w.d.stands(side);
            }
            let hip = (p.hip[0].z + p.hip[1].z) * 0.5;
            z = (z.0.min(hip), z.1.max(hip));
        });
        let cycle = 12.0 / touch.len() as f32;
        assert!((0.90..1.10).contains(&cycle), "a cycle of {cycle} s");
        let share = stood as f32 / frames as f32;
        assert!((0.58..0.66).contains(&share), "it stands for {share} of the cycle");
        assert!((0.08..0.15).contains(&up), "the point {up} m up");
        assert!(lane.0 > 0.015 && lane.1 < 0.085, "the points {lane:?} m off the line");
        assert!((20.0..56.0).contains(&thigh.1) && (-35.0..-5.0).contains(&thigh.0), "the thigh {thigh:?}");
        assert!((35.0..85.0).contains(&knee), "the knee {knee}");
        assert!(touch.iter().all(|k| *k < 30.0), "it comes down on a bent leg: {touch:?}");
        assert!(z.1 - z.0 < 0.066 && z.0 > 0.74, "the hips {z:?}");
    }

    /// Meet J, running through the picture: folded over the standing leg and opened up in the
    /// air, both arms thrown back, the free spike level behind it.
    #[test]
    fn it_runs_as_in_the_series() {
        let mut w = Walk::new(5, 120.0);
        w.for_s(3.0, 4.2, |_, _| ());
        let (mut lean, mut knee, mut arm) = ((f32::MAX, f32::MIN), 0.0f32, (f32::MAX, f32::MIN));
        let mut air = 0;
        w.for_s(3.0, 4.2, |w, p| {
            let up = p.bones[MAIN].transform_vector3(Vec3::Z);
            let a = up.y.atan2(up.z).to_degrees();
            lean = (lean.0.min(a), lean.1.max(a));
            air += (!w.d.stands(0) && !w.d.stands(1)) as i32;
            for side in 0..2 {
                knee = knee.max(p.knee_flex[side]);
                let to = p.wrist[side] - p.bones[MAIN].transform_point3(w.rig.shoulder[side]);
                // (0 hanging, 90 level behind it)
                let back = (-to.y).atan2(-to.z).to_degrees();
                arm = (arm.0.min(back), arm.1.max(back));
            }
        });
        assert!((5.0..25.0).contains(&lean.0) && (32.0..55.0).contains(&lean.1), "leans {lean:?}");
        assert!(knee > 85.0, "the free leg bent by {knee}");
        assert!(arm.0 > 60.0 && arm.1 < 125.0, "the arms {arm:?} behind it");
        assert!((0.12..0.45).contains(&(air as f32 / 360.0)), "{air} of 360 frames in the air");
    }

    /// Walking and running the hands swing past the hips, not through them.
    #[test]
    fn the_swinging_hands_miss_the_body() {
        for speed in [0.8, 1.45, 2.6, 4.2] {
            let mut w = Walk::new(3, 60.0);
            w.for_s(1.0, 0.0, |_, _| ());
            w.for_s(5.0, speed, |w, p| {
                let back = p.bones[MAIN].inverse();
                for side in 0..2 {
                    let hand = p.bones[HAND[side]];
                    for k in 0..=5 {
                        let rest = w.rig.wrist[side] + Vec3::new(SIDE[side] * 0.06 * k as f32, 0.0, 0.0);
                        let l = back.transform_point3(hand.transform_point3(rest));
                        if (0.80..1.20).contains(&l.z) {
                            let half = 0.062 + 0.045 * ((l.z - 1.02).abs() / 0.15).min(1.0);
                            let r = Vec2::new(l.x / half, l.y / (half * 0.72)).length();
                            assert!(r > 1.0, "{speed} m/s: hand {side} at {l} ({k})");
                        }
                    }
                }
            });
        }
    }

    #[test]
    fn the_frame_rate_does_not_matter() {
        let run = |hz: f64| {
            let mut w = Walk::new(9, hz);
            let mut p = w.go(0.0);
            w.for_s(1.0, 0.0, |_, _| ());
            w.for_s(2.0, 1.45, |_, q| p.clone_from(q));
            (p, w)
        };
        let ((a, _), (b, _)) = (run(30.0), run(150.0));
        for (x, y) in [(a.neck, b.neck), (a.hip[0], b.hip[0]), (a.wrist[1], b.wrist[1]), (a.ankle[0], b.ankle[0])] {
            assert!((x - y).length() < 0.05, "{x} and {y}");
        }
    }

    #[test]
    fn it_lands_low_and_gets_up_without_a_bounce() {
        let mut w = Walk::new(2, 120.0);
        let mut stood = 0.0;
        w.for_s(1.5, 0.0, |_, p| stood = p.hip[0].z);
        let mut t = 0.0f64;
        while t < 0.8155 {
            w.foot.lift = (4.0 * t - 4.905 * t * t).max(0.0) as f32;
            w.foot.rise = (4.0 - 9.81 * t) as f32;
            let p = w.go(0.0);
            assert!(p.ankle.iter().all(|a| a.z > -0.12), "a point {:?} under the feet", p.ankle);
            t += w.dt;
        }
        assert_eq!(w.d.cue().act, Act::Air);
        (w.foot.lift, w.foot.rise) = (0.0, 0.0);
        let (mut low, mut high, mut t, mut at_low) = (f32::MAX, f32::MIN, 0.0, 0.0);
        w.for_s(1.6, 0.0, |w, p| {
            t += w.dt;
            let z = p.hip[0].z.min(p.hip[1].z);
            if z < low {
                (low, at_low) = (z, t);
            }
            if t > 0.3 {
                high = high.max(z);
            }
        });
        assert!(low < stood - 0.18, "down to {low} from {stood}");
        assert!((0.03..0.42).contains(&at_low), "lowest after {at_low} s");
        assert!(high < stood + 0.03, "up to {high} over {stood}");
    }

    #[test]
    fn a_knee_goes_to_the_floor_and_comes_up() {
        let mut w = Walk::new(4, 60.0);
        w.for_s(1.0, 0.0, |_, _| ());
        w.foot.kneel = 1.0;
        let mut last = w.go(0.0);
        w.for_s(1.2, 0.0, |_, p| last.clone_from(p));
        assert!((0.0..0.13).contains(&last.knee[1].z), "the knee at {}", last.knee[1].z);
        assert!(last.hip[0].z < 0.45);
        assert_eq!(w.d.cue().act, Act::Kneel);
        w.foot.kneel = 0.0;
        w.for_s(1.2, 0.0, |_, p| last.clone_from(p));
        assert!(last.hip[0].z > 0.78, "up again: {}", last.hip[0].z);
    }

    /// The hands stay outside of the trunk (as wide as the model's) in every gesture.
    #[test]
    fn no_hand_goes_through_the_body() {
        for g in Gesture::ALL {
            for seed in 1..6 {
                let mut w = Walk::new(seed, 60.0);
                w.for_s(0.4, 0.0, |_, _| ());
                w.d.begin(g);
                w.for_s(4.0, 0.0, |w, p| {
                    let back = p.bones[MAIN].inverse();
                    for side in 0..2 {
                        let hand = p.bones[HAND[side]];
                        // along the hand: 0.30 m from the wrist to the finger tips
                        for k in 0..=5 {
                            let rest = w.rig.wrist[side] + Vec3::new(SIDE[side] * 0.06 * k as f32, 0.0, 0.0);
                            let l = back.transform_point3(hand.transform_point3(rest));
                            if !(0.80..1.20).contains(&l.z) {
                                continue;
                            }
                            // (narrow at the waist, wider at the hips and the chest)
                            let half = 0.062 + 0.045 * ((l.z - 1.02).abs() / 0.15).min(1.0);
                            let r = Vec2::new(l.x / half, l.y / (half * 0.72)).length();
                            assert!(r > 0.95, "{g:?}, seed {seed}: hand {side} at {l} ({k})");
                        }
                    }
                });
            }
        }
    }

    #[test]
    fn it_stops_with_the_hands_on_its_hips() {
        let mut both = 0;
        for seed in 1..=40 {
            let mut w = Walk::new(seed, 60.0);
            w.for_s(2.5, 1.45, |_, _| ());
            w.for_s(1.4, 0.0, |_, _| ());
            let cue = w.d.cue();
            assert_eq!(cue.act, Act::Stand);
            assert!(w.d.legs.iter().all(|l| l.down), "seed {seed}: a leg still up");
            both += (cue.gesture == Gesture::HandsOnHips && cue.hands == [HandShape::Hip; 2]) as i32;
        }
        assert!(both >= 24, "{both} of 40");
    }

    #[test]
    fn nothing_upsets_it() {
        let mut w = Walk::new(11, 60.0);
        let mut r = 12345u32;
        let mut rand = || {
            r = r.wrapping_mul(1664525).wrapping_add(1013904223);
            (r >> 8) as f64 / (1u32 << 24) as f64 * 2.0 - 1.0
        };
        for n in 0..4000 {
            let jolt = if n % 97 == 0 { 40.0 } else { 0.08 };
            w.at += DVec2::new(rand(), rand()) * jolt;
            w.heading += rand() * if n % 53 == 0 { 170.0 } else { 6.0 };
            let foot = PlayerFoot { kneel: rand() as f32, lift: rand() as f32, rise: rand() as f32 * 9.0, ..Default::default() };
            let velocity = if n % 31 == 0 { DVec2::splat(f64::NAN) } else { DVec2::new(rand(), rand()) * 6.0 };
            let floor = |p: DVec2| (p.x > 40.0).then_some(3.0 + (p.x * 3.0).floor() * 0.1);
            let input = PoseInput { origin: w.at.extend(3.0), heading: w.heading, frame: (n / 400) as u64, velocity, floor: Some(&floor), ..Default::default() };
            let dt = [0.0, 0.004, 0.016, 0.07, 3.0][n % 5];
            w.d.advance(&w.rig, &input, &foot, dt);
            let p = w.d.bones(&w.rig);
            assert!(p.ok, "frame {n}");
            assert!(p.neck.length() < 3.0 && p.neck.z > 0.1, "frame {n}: the neck at {}", p.neck);
        }
    }

    /// Into a bus: the same place under another origin and heading, and nothing moves.
    #[test]
    fn another_floor_is_no_jump() {
        let mut w = Walk::new(6, 60.0);
        w.for_s(2.0, 1.45, |_, _| ());
        let a = w.go(0.0);
        let input = PoseInput { origin: DVec3::new(1.0, 2.0, 0.4), heading: 100.0, frame: 7, ..Default::default() };
        w.d.advance(&w.rig, &input, &w.foot, 0.001);
        let b = w.d.bones(&w.rig);
        for k in 0..2 {
            let off = [(a.ankle[k] - b.ankle[k]).length(), (a.wrist[k] - b.wrist[k]).length()];
            assert!(off[0] < 0.02 && off[1] < 0.02, "leg and arm {k} moved by {off:?}");
        }
    }

    /// The hips are carried evenly, walking and running: no leg jerks them down as it lands or
    /// leaves the floor.
    #[test]
    fn the_hips_never_jerk() {
        for speed in [0.4, 0.6, 1.0, 1.45, 1.9, 2.6, 3.0, 3.4, 4.2] {
            let mut w = Walk::new(6, 120.0);
            w.for_s(3.0, speed, |_, _| ());
            let mut z = Vec::new();
            w.for_s(4.0, speed, |_, p| z.push((p.hip[0].z + p.hip[1].z) * 0.5));
            let jerk = z.windows(3).map(|z| (z[0] - 2.0 * z[1] + z[2]).abs()).fold(0.0, f32::max);
            assert!(jerk < 0.0065, "{speed} m/s: the hips out of their way by {jerk} m within a frame");
        }
    }

    /// The player's keys as the game steers by them (`on_foot::orbit`: the heading comes round
    /// by the greater part of the way each frame, the speed at 9 and 12 m/s²): the way to go
    /// (degrees), the pace, up into a jump.
    struct Keys {
        w: Walk,
        speed: f64,
        rise: f64,
        t: f64,
    }

    impl Keys {
        fn new(seed: u32) -> Keys {
            Keys { w: Walk::new(seed, 60.0), speed: 0.0, rise: 0.0, t: 0.0 }
        }

        fn go(&mut self, way: Option<f64>, face: f64, pace: f64, jump: bool) -> Posed {
            let dt = self.w.dt;
            self.t += dt;
            let left = angle_diff(self.w.heading, way.unwrap_or(face));
            let step = (left.abs() * (1.0 - (-dt * 18.0).exp())).max(300.0 * dt).min(left.abs());
            self.w.heading += step * left.signum();
            let want = way.map_or(0.0, |c| pace * angle_diff(self.w.heading, c).to_radians().cos().max(0.0));
            let most = dt * if self.speed > want { 12.0 } else { 9.0 } * if self.w.foot.lift > 0.0 { 0.3 } else { 1.0 };
            self.speed += (want - self.speed).clamp(-most, most);
            if jump && self.w.foot.lift <= 0.0 {
                self.rise = 4.0;
            }
            if self.rise != 0.0 {
                self.rise -= 9.81 * dt;
                self.w.foot.lift = (self.w.foot.lift + (self.rise * dt) as f32).max(0.0);
                if self.w.foot.lift <= 0.0 {
                    self.rise = 0.0;
                }
            }
            self.w.foot.rise = self.rise as f32;
            self.w.go(self.speed)
        }
    }

    /// What the player does with the keys, `t` seconds after it does it (before: negative).
    fn play(what: &str, t: f64) -> (Option<f64>, f64, f64, bool) {
        let on = t >= 0.0;
        match what {
            "sets off" => (on.then_some(0.0), 0.0, 1.45, false),
            "sets off running" => (on.then_some(0.0), 0.0, 4.2, false),
            "stops" => ((!on).then_some(0.0), 0.0, 1.45, false),
            "stops running" => ((!on).then_some(0.0), 0.0, 4.2, false),
            "runs for a moment" => (Some(0.0), 0.0, if (0.0..0.5).contains(&t) { 4.2 } else { 1.45 }, false),
            "turns aside" => (Some(if on { 90.0 } else { 0.0 }), 0.0, 1.45, false),
            "turns about" => (Some(if on { 178.0 } else { 0.0 }), 0.0, 1.45, false),
            "turns about running" => (Some(if on { 178.0 } else { 0.0 }), 0.0, 4.2, false),
            "zigzags" => (Some(if on { [90.0, 0.0, -90.0, 0.0][(t / 0.4) as usize % 4] } else { 0.0 }), 0.0, 1.45, false),
            "taps" => ((on && t % 0.3 < 0.08).then_some(0.0), 0.0, 1.45, false),
            "looks round" => (None, if on { 170.0 } else { 0.0 }, 0.0, false),
            "jumps" => (None, 0.0, 0.0, (0.0..0.05).contains(&t)),
            "jumps running" => (Some(0.0), 0.0, 4.2, (0.0..0.05).contains(&t)),
            _ => unreachable!(),
        }
    }

    /// Whatever the keys do, the body is not jerked about by them, no point that stands slides
    /// and no leg is torn off it. Measured before the hips had a weight of their own: 65 … 490
    /// m/s² for these, the points sliding by 35 mm, the legs short by 150 mm.
    #[test]
    fn the_keys_do_not_jolt_it() {
        // (the most the hips and the head may be pushed, m/s²; the figure itself is turned about
        // at 64 and in a run at 193 m/s²)
        let plays = [
            ("sets off", 45.0),
            ("sets off running", 60.0),
            ("stops", 45.0),
            ("stops running", 65.0),
            ("runs for a moment", 65.0),
            ("turns aside", 70.0),
            ("turns about", 120.0),
            ("turns about running", 240.0),
            ("zigzags", 85.0),
            ("taps", 30.0),
            ("looks round", 45.0),
            ("jumps", 85.0),
        ];
        std::thread::scope(|on| {
            for (what, most) in plays {
                on.spawn(move || {
                    for start in 0..9 {
                        let from = 2.4 + 0.063 * start as f64;
                        let mut k = Keys::new(7);
                        let mut seen: Vec<[DVec3; 2]> = Vec::new();
                        let mut stood = [None::<DVec3>; 2];
                        while k.t < from + 1.8 {
                            let (way, face, pace, jump) = play(what, k.t - from);
                            let p = k.go(way, face, pace, jump);
                            let t = k.t - from;
                            seen.push([k.w.world((p.hip[0] + p.hip[1]) * 0.5), k.w.world(p.neck)]);
                            for side in 0..2 {
                                let at = k.w.world(p.ankle[side]);
                                let down = k.w.d.stands(side);
                                if let Some(was) = stood[side].filter(|_| down) {
                                    let slid = (at - was).truncate().length();
                                    assert!(slid < 0.004, "{what} {start}, {t:.2} s: leg {side} slides by {slid}");
                                    assert!(p.leg_miss[side] < 0.006, "{what} {start}, {t:.2} s: leg {side} is {} short", p.leg_miss[side]);
                                }
                                stood[side] = down.then_some(at);
                            }
                            if let [.., a, b, c] = seen[..]
                                && t > -0.1
                            {
                                for (part, name) in ["hips", "neck"].into_iter().enumerate() {
                                    let push = (c[part] - 2.0 * b[part] + a[part]).length() * 3600.0;
                                    assert!(push < most, "{what} {start}, {t:.2} s: the {name} pushed with {push:.0} m/s²");
                                }
                            }
                        }
                    }
                });
            }
        });
    }

    /// The keys turn the player about within a tenth of a second. The body comes after: the
    /// head first, then the hips, past the place hardly at all, and soon there.
    #[test]
    fn it_comes_round_head_first() {
        for start in 0..6 {
            let from = 2.0 + 0.4 * start as f64;
            let mut k = Keys::new(9);
            let (mut was, mut half, mut fast, mut past) = (None::<[f64; 2]>, [f64::MAX; 2], 0.0f64, 0.0f64);
            while k.t < from + 2.0 {
                let on = k.t >= from;
                let p = k.go(None, if on { 170.0 } else { 0.0 }, 0.0, false);
                let faces = |slot: usize| {
                    let d = k.w.world(Vec3::from(p.bones[slot].matrix3 * Vec3A::Y)) - k.w.world(Vec3::ZERO);
                    d.x.atan2(d.y).to_degrees()
                };
                let now = [HEAD, HIP].map(faces);
                if let Some(was) = was.filter(|_| on) {
                    for i in 0..2 {
                        if now[i].rem_euclid(360.0) > 85.0 && now[i].rem_euclid(360.0) < 200.0 {
                            half[i] = half[i].min(k.t - from);
                        }
                    }
                    fast = fast.max(angle_diff(was[1], now[1]).abs() * 60.0);
                    past = past.max(angle_diff(170.0, now[1]));
                }
                was = Some(now);
                if k.t > from + 1.3 {
                    let left = angle_diff(now[1], 170.0).abs();
                    assert!(left < 14.0, "{start}: {left}° left after {:.2} s", k.t - from);
                }
            }
            assert!(half[0] < half[1] && half[1] < 0.45, "{start}: the head half round after {} s, the hips after {} s", half[0], half[1]);
            assert!(fast < 900.0, "{start}: the hips turn at {fast} °/s");
            assert!(past < 16.0, "{start}: {past}° too far");
        }
    }

    /// Into every gesture, out of it, and out of it at a run: no hand is spun or flung (a hand's
    /// way was once the straight line between two directions, and it flipped over in a frame).
    #[test]
    fn no_hand_is_flung_by_a_gesture() {
        for g in Gesture::ALL {
            for leave in [None, Some(0.15), Some(0.4), Some(0.9), Some(1.6)] {
                let mut k = Keys::new(4);
                while k.t < 1.5 {
                    k.go(None, 0.0, 0.0, false);
                }
                k.w.d.begin(g);
                let from = k.t;
                let mut seen: Vec<[(Quat, DVec3); 2]> = Vec::new();
                while k.t < from + leave.map_or(5.0, |l| l + 1.2) {
                    let gone = leave.is_some_and(|l| k.t - from > l);
                    let p = k.go(gone.then_some(0.0), 0.0, 1.45, false);
                    seen.push([0, 1].map(|s| (Quat::from_mat3a(&p.bones[HAND[s]].matrix3).normalize(), k.w.world(p.wrist[s]))));
                    let t = k.t - from;
                    for s in 0..2 {
                        if let [.., a, b, c] = seen[..] {
                            let spin = b[s].0.angle_between(c[s].0).to_degrees() * 60.0;
                            assert!(spin < 1250.0, "{g:?} left at {leave:?}, {t:.2} s: hand {s} spun at {spin:.0} °/s");
                            let push = (c[s].1 - 2.0 * b[s].1 + a[s].1).length() * 3600.0;
                            assert!(push < 75.0, "{g:?} left at {leave:?}, {t:.2} s: hand {s} pushed with {push:.0} m/s²");
                        }
                    }
                }
            }
        }
    }

    /// Left standing it does something now and then, never the same again at once, and is
    /// quiet in between: it breathes, it does not rock.
    #[test]
    fn standing_about_it_takes_its_time() {
        for seed in [1, 5, 23] {
            let mut w = Walk::new(seed, 30.0);
            let (mut made, mut was, mut busy) = (Vec::new(), Gesture::None, 0.0);
            let (mut rest, mut last) = (Vec::new(), None::<Vec3>);
            w.for_s(400.0, 0.0, |w, p| {
                let g = w.d.gesture;
                if g != was && g != Gesture::None {
                    made.push(g);
                }
                was = g;
                busy += if g == Gesture::None { 0.0 } else { w.dt };
                // (a while after a gesture, on both legs)
                let quiet = g == Gesture::None && w.d.gesture_w <= 0.0 && w.d.legs.iter().all(|l| l.down);
                if let Some(l) = last.filter(|_| quiet) {
                    rest.push(((p.neck - l).length() as f64 / w.dt) as f32);
                }
                last = quiet.then_some(p.neck);
            });
            assert!((12..45).contains(&made.len()), "{} gestures in 400 s", made.len());
            assert!(busy < 260.0, "in a gesture for {busy} of 400 s");
            assert!(made.windows(2).all(|g| g[0] != g[1]), "the same again: {made:?}");
            rest.sort_by(f32::total_cmp);
            let mid = rest[rest.len() / 2];
            assert!((0.0005..0.020).contains(&mid), "it stands moving at {mid} m/s");
        }
    }

    /// Stand in a gesture, `side` the arm that makes it.
    fn posed_in(g: Gesture, side: usize) -> (Walk, Posed) {
        let mut w = (1..99)
            .map(|seed| {
                let mut w = Walk::new(seed, 60.0);
                w.for_s(1.0, 0.0, |_, _| ());
                w.d.begin(g);
                w
            })
            .find(|w| w.d.gesture_side == side)
            .expect("either side");
        w.d.gesture_hold = 9.0;
        w.for_s(3.0, 0.0, |_, _| ());
        let p = w.d.bones(&w.rig);
        (w, p)
    }

    /// The forearms are cones: how thick `t` of the way from the elbow to the cuff.
    fn thick(t: f32) -> f32 {
        0.021 + 0.042 * t
    }

    /// J beside the instructor: the forearms one over the other under the bust, the elbows low
    /// and by the body, each hand on the other arm - and neither forearm in the other or in
    /// the chest.
    #[test]
    fn folded_arms_lie_one_over_the_other() {
        for own in 0..2 {
            let (w, p) = posed_in(Gesture::Crossed, own);
            let to = w.d.trunk_at(&w.rig).2.inverse();
            let (el, wr) = (p.elbow.map(|e| to.transform_point3(e)), p.wrist.map(|e| to.transform_point3(e)));
            for s in 0..2 {
                assert!(el[s].z < 1.02 && (0.17..0.26).contains(&(el[s].x * SIDE[s])), "elbow {s} {}", el[s]);
                assert!(wr[s].x * SIDE[s] < 0.04 && wr[s].y > 0.085 + 0.063, "wrist {s} {}", wr[s]);
                // (the hand goes on to the other side)
                let along = to.transform_vector3(p.bones[HAND[s]].transform_vector3(w.rig.wrist[s] - w.rig.elbow[s])).normalize();
                assert!(along.x * SIDE[s] < -0.8, "hand {s} lies {along}");
            }
            assert!(wr[1 - own].z > wr[own].z + 0.08, "the arm behind comes up from under the one in front: {wr:?}");
            let mut near = f32::MAX;
            for i in 0..=20 {
                for j in 0..=20 {
                    let (a, b) = (i as f32 / 20.0, j as f32 / 20.0);
                    near = near.min((el[0].lerp(wr[0], a) - el[1].lerp(wr[1], b)).length() - thick(a) - thick(b));
                }
            }
            assert!((-0.004..0.02).contains(&near), "the forearms are {near} m apart");
        }
    }

    /// J in the pilot, come to a stop: the hands on the sides of the skirt, the fingers
    /// forwards and down, the elbows out, a little back and lower than the shoulders - and so
    /// they stay when one hip goes out under the hand.
    #[test]
    fn hands_lie_on_the_sides_of_the_hips() {
        for (g, own) in [(Gesture::HandsOnHips, 0), (Gesture::HandsOnHips, 1), (Gesture::HandOnHip, 0), (Gesture::HandOnHip, 1)] {
            let (w, p) = posed_in(g, own);
            let (hips, _, trunk, _) = w.d.trunk_at(&w.rig);
            for s in 0..2 {
                if g == Gesture::HandOnHip && s != own {
                    continue;
                }
                let at = hips.inverse().transform_point3(p.wrist[s]) - w.rig.pelvis;
                assert!((0.175..0.205).contains(&(at.x * SIDE[s])) && (-0.095..-0.055).contains(&at.y) && (0.05..0.10).contains(&at.z), "{g:?}: wrist {s} {at} from the hips");
                let along = hips.inverse().transform_vector3(p.bones[HAND[s]].transform_vector3(w.rig.wrist[s] - w.rig.elbow[s])).normalize();
                assert!(along.y > 0.75 && (-0.65..-0.15).contains(&along.z), "{g:?}: hand {s} lies {along}");
                // (the upper arm slopes down from its joint; over a hip that sticks out it lies level)
                let low = if g == Gesture::HandsOnHips { -0.02 } else { 0.005 };
                let el = p.elbow[s] - w.d.shoulder_at(&w.rig, s, trunk);
                assert!(el.z < low && el.x * SIDE[s] > 0.12 && el.y < -0.04, "{g:?}: elbow {s} {el} from the shoulder");
                assert_eq!(w.d.cue().hands[s], HandShape::Hip);
            }
        }
    }

    /// Folding the arms the one behind goes first, and last out of it: they do not pass
    /// through one another.
    #[test]
    fn the_arm_in_front_comes_last_and_goes_first() {
        let (mut w, _) = posed_in(Gesture::Crossed, 1);
        assert!(w.d.arm_w(0) == 1.0 && w.d.arm_w(1) == 1.0);
        w.d.gesture_out = Some(0.0);
        w.for_s(0.3, 0.0, |w, _| assert!(w.d.arm_w(1) <= w.d.arm_w(0)));
        assert!(w.d.arm_w(1) < w.d.arm_w(0) - 0.2);
        w.d.begin(Gesture::Crossed);
        w.d.gesture_side = 1;
        w.for_s(0.3, 0.0, |w, _| assert!(w.d.arm_w(1) <= w.d.arm_w(0)));
        assert!(w.d.arm_w(1) < w.d.arm_w(0) - 0.2);
    }

    /// No knee snaps straight as a leg leaves the floor or comes to it.
    #[test]
    fn no_knee_snaps_straight() {
        for (speed, least, most) in [(0.8, 12.0, 900.0), (1.45, 12.0, 1050.0), (4.2, 12.0, 1700.0)] {
            let mut w = Walk::new(6, 120.0);
            w.for_s(3.0, speed, |_, _| ());
            let mut was = None::<[f32; 2]>;
            w.for_s(4.0, speed, |_, p| {
                for side in 0..2 {
                    let f = p.knee_flex[side];
                    assert!(f > least, "{speed} m/s: a knee at {f}°");
                    if let Some(was) = was {
                        let rate = (f - was[side]).abs() * 120.0;
                        assert!(rate < most, "{speed} m/s: a knee at {rate} °/s");
                    }
                }
                was = Some(p.knee_flex);
            });
        }
    }

    #[test]
    fn between_two_poses() {
        let mut w = Walk::new(8, 60.0);
        let a = w.go(0.0);
        w.for_s(1.3, 1.45, |_, _| ());
        let b = w.go(1.45);
        let at = |m: &[Affine3A; SLOTS]| m[SHIN[0]].transform_point3(w.rig.knee[0]);
        let (p, q) = (at(&a.bones), at(&b.bones));
        assert!((at(&mix_bones(&w.rig, &a.bones, &b.bones, 0.0)) - p).length() < 1e-5);
        assert!((at(&mix_bones(&w.rig, &a.bones, &b.bones, 1.0)) - q).length() < 1e-5);
        assert!((at(&mix_bones(&w.rig, &a.bones, &b.bones, 0.5)) - (p + q) * 0.5).length() < 1e-4);
    }

    #[test]
    fn it_knows_the_player_from_somebody_else() {
        let feet = DVec3::new(10.0, 10.0, 0.0);
        set_player(PlayerFoot { kneel: 1.0, feet: Some(feet), heading: 90.0, camera: Some(feet + DVec3::new(3.0, 0.0, 1.0)), ..Default::default() });
        assert_eq!(PlayerFoot::of(4_000_000_001).kneel, 0.0);
        set_player_person(4_000_000_001);
        assert_eq!(PlayerFoot::of(4_000_000_001).kneel, 1.0);
        assert_eq!(PlayerFoot::of(7).kneel, 0.0);
        // facing east, the camera three metres east of it: before it
        assert!((player().eye().unwrap() - Vec3::new(0.0, 3.0, 1.0)).length() < 1e-5);
        set_player(PlayerFoot::default());
    }
}
