//! A figure's fingers (bones `Finger_L_11` … `Finger_R_43`, `[setbone]` ids -101 …): four
//! digits a hand - 1 the thumb, 2 … 4 the fingers from the thumb's side -, three segments
//! each. [`HandShape`] names what a hand does, [`Hands`] brings the fingers there: each on a
//! spring of its own, one digit after another and the knuckles before the tips, loosely and
//! without shooting over; and never quite still.

use super::*;

/// What a hand is shaped like.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HandShape {
    /// Hanging, the fingers loosely curled, a little more towards the little finger's side.
    #[default]
    Relaxed,
    /// Flat and spread.
    Open,
    Fist,
    /// The first finger out, the others in.
    Point,
    /// Lying on a hip's side: the fingers together, forwards round it, the thumb up along it.
    Hip,
    /// Laid against an arm or the back, half curled.
    Rest,
    /// Closed round the other arm, the arms folded.
    Fold,
    /// Spread and hooked, as claws.
    Claw,
    /// Closed round a bar (a steering wheel, a handrail).
    Grip,
    /// Bent up to be looked over (its own claws).
    Nails,
    /// Swept back in a run: straight, together.
    Blade,
    /// Held out with the palm up, presenting something: a shallow tray.
    Offer,
    /// Something thin between the thumb and the first finger (a pen).
    Pinch,
}

/// The bar [`HandShape::Grip`] closes round when nobody says how thick it is (m, its radius).
const BAR: f32 = 0.016;

/// Per digit (the thumb first), in degrees. A finger: spread from the middle one, then the
/// bend of its three joints. The thumb: swung under the palm, laid over to the fingers, turned
/// about itself (its pad towards the fingers), the bend of its two outer joints. The last: how
/// lively it is, a part of [`stir`].
type Angles = [[f32; 6]; 4];

/// A hand opened on its way from one hold of the wheel to the next.
const WIDE: Angles = [[52.0, -30.0, 10.0, 6.0, 8.0, 1.0], [6.0, 14.0, 24.0, 14.0, 0.0, 1.0], [0.0, 19.0, 28.0, 16.0, 0.0, 1.0], [6.0, 25.0, 33.0, 19.0, 0.0, 1.0]];

/// How far the joints go, in the order of [`Angles`].
const THUMB_RANGE: [(f32, f32); 5] = [(-15.0, 95.0), (-35.0, 75.0), (-30.0, 90.0), (-15.0, 80.0), (-20.0, 85.0)];
const FINGER_RANGE: [(f32, f32); 5] = [(-15.0, 20.0), (-25.0, 96.0), (-8.0, 105.0), (-8.0, 85.0), (0.0, 0.0)];

impl HandShape {
    pub const ALL: [HandShape; 13] = [
        HandShape::Relaxed,
        HandShape::Open,
        HandShape::Fist,
        HandShape::Point,
        HandShape::Hip,
        HandShape::Rest,
        HandShape::Fold,
        HandShape::Claw,
        HandShape::Grip,
        HandShape::Nails,
        HandShape::Blade,
        HandShape::Offer,
        HandShape::Pinch,
    ];

    pub fn by_name(name: &str) -> Option<HandShape> {
        HandShape::ALL.into_iter().find(|s| format!("{s:?}").eq_ignore_ascii_case(name.trim()))
    }

    fn angles(self, rig: &HandRig, side: usize) -> Angles {
        let (thumb, fingers, life) = match self {
            HandShape::Relaxed => ([34.0, 44.0, 14.0, 12.0, 14.0], [[-4.0, 13.0, 24.0, 16.0], [0.0, 16.0, 28.0, 18.0], [-4.0, 20.0, 32.0, 20.0]], 1.0),
            HandShape::Open => ([4.0, -12.0, 0.0, -6.0, -8.0], [[9.0, -7.0, 4.0, 3.0], [0.0, -9.0, 4.0, 3.0], [10.0, -5.0, 6.0, 4.0]], 0.8),
            HandShape::Fist => ([74.0, 7.0, 12.0, 31.0, 56.0], [[-2.0, 82.0, 78.0, 32.0], [0.0, 85.0, 78.0, 32.0], [-2.0, 88.0, 78.0, 32.0]], 0.35),
            HandShape::Point => ([88.0, 9.0, 10.0, 38.0, 24.0], [[0.0, -3.0, 5.0, 4.0], [0.0, 82.0, 80.0, 34.0], [-2.0, 87.0, 80.0, 34.0]], 0.5),
            HandShape::Hip => ([57.0, -11.0, 2.0, 23.5, 4.5], [[-4.4, 22.5, 30.5, 15.0], [0.0, 19.5, 28.5, 14.0], [-9.7, 16.0, 26.5, 11.0]], 0.1),
            HandShape::Rest => ([22.0, 46.0, 12.0, 10.0, 12.0], [[2.0, 14.0, 24.0, 14.0], [0.0, 18.0, 29.0, 17.0], [3.0, 23.0, 34.0, 20.0]], 0.9),
            HandShape::Fold => ([27.0, 58.0, 12.0, 10.5, 13.0], [[-7.7, 41.0, 50.0, 20.5], [-0.9, 35.0, 45.0, 21.0], [-8.6, 29.5, 41.0, 20.5]], 0.1),
            HandShape::Claw => ([30.0, -10.0, 24.0, 34.0, 46.0], [[13.0, -16.0, 58.0, 48.0], [0.0, -13.0, 62.0, 50.0], [14.0, -10.0, 64.0, 52.0]], 1.2),
            HandShape::Grip => return rig.grip(side, BAR),
            HandShape::Nails => ([26.0, 18.0, 20.0, 18.0, 22.0], [[3.0, 26.0, 62.0, 26.0], [0.0, 36.0, 66.0, 30.0], [3.0, 46.0, 70.0, 33.0]], 1.5),
            HandShape::Blade => ([14.0, 52.0, 10.0, 6.0, 8.0], [[-5.0, 2.0, 5.0, 4.0], [0.0, 3.0, 5.0, 4.0], [-4.0, 5.0, 6.0, 4.0]], 0.35),
            HandShape::Offer => ([6.0, 6.0, 0.0, 6.0, 8.0], [[3.0, 3.0, 9.0, 8.0], [0.0, 6.0, 12.0, 9.0], [4.0, 10.0, 15.0, 11.0]], 0.8),
            HandShape::Pinch => ([83.0, -14.0, 32.0, 35.0, 21.0], [[-2.0, 58.0, 38.0, 20.0], [0.0, 66.0, 56.0, 30.0], [0.0, 72.0, 66.0, 34.0]], 0.4),
        };
        let f = |a: [f32; 4]| [a[0], a[1], a[2], a[3], 0.0, life];
        [[thumb[0], thumb[1], thumb[2], thumb[3], thumb[4], life], f(fingers[0]), f(fingers[1]), f(fingers[2])]
    }
}

/// One digit as the file has it (model frame, rest pose).
#[derive(Debug, Clone)]
struct Digit {
    joints: [Vec3; 3],
    /// How long its segments are, the last to the tip.
    len: [f32; 3],
    /// Half its thickness, back to pad.
    half: f32,
    /// The axes its angles turn about: the bend of every joint, and the first joint's others
    /// (a finger's spread; the thumb's three, in the order of [`Angles`]).
    bend: Vec3,
    root: [Vec3; 3],
}

/// Both hands as the file has them, palms down along the arms.
#[derive(Debug, Clone)]
pub struct HandRig {
    digits: [[Digit; 4]; 2],
    /// Which way the fingers go, where the thumb is, and the knuckles' middle.
    along: [Vec3; 2],
    thumbs: [Vec3; 2],
    knuckles: [Vec3; 2],
    /// How far the palm's skin lies under the knuckles there, where a bar is held.
    hollow: f32,
}

/// A finger bends this far (degrees, its three joints together): there the palm stops it.
const SHUT: f32 = 200.0;
/// The way the palms face in the rest pose.
const PALM: Vec3 = Vec3::NEG_Z;
/// How far behind the knuckles a held bar lies (m).
const BAR_BACK: f32 = 0.012;

/// The first slot of a digit's (0 … 3) three.
fn slot_at(side: usize, digit: usize) -> usize {
    FINGER0 + side * 12 + digit * 3
}

/// The hand (0 left, 1 right) a bone transform slot belongs to: the hand's own or a finger's.
pub fn hand_of_slot(slot: usize) -> Option<usize> {
    match slot {
        s if s == HAND[0] => Some(0),
        s if s == HAND[1] => Some(1),
        s if (FINGER0..FINGER0 + FINGER_SLOTS).contains(&s) => Some((s - FINGER0) / 12),
        _ => None,
    }
}

impl HandRig {
    /// None: a type without all of its fingers' bones (they go with the hands).
    pub(super) fn measure(named: &[(String, Vec3)], meshes: &[HumanMesh], rig: &Rig) -> Option<HandRig> {
        let mut joints = [[[Vec3::ZERO; 3]; 4]; 2];
        for (k, j) in joints.iter_mut().flatten().flatten().enumerate() {
            let id = BONE_FINGER_FIRST - k as i32;
            *j = named.iter().find(|(n, _)| bone_id_by_name(n) == Some(id))?.1;
        }
        let along = [0, 1].map(|s| rig.wrist[s] - rig.elbow[s]);
        let mut out = HandRig::new(&joints, along)?;
        // the tips, the fingers' thickness and the palm's: as far as their vertices go
        let (mut tips, mut halves) = ([[0.0f32; 4]; 2], [[0.0f32; 4]; 2]);
        let mut hollow = 0.0f32;
        for m in meshes {
            for (p, inf) in m.data.positions.iter().zip(&m.skin) {
                let Some(slot) = (0..inf.n as usize).find(|&k| inf.weight[k] > 0.9).map(|k| inf.slot[k] as usize) else { continue };
                let Some(side) = hand_of_slot(slot) else { continue };
                if slot < FINGER0 {
                    let rel = *p - out.knuckles[side];
                    if (-0.03..0.0).contains(&rel.dot(out.along[side])) {
                        hollow = hollow.max(rel.dot(PALM));
                    }
                    continue;
                }
                let (digit, seg) = ((slot - FINGER0) % 12 / 3, (slot - FINGER0) % 3);
                let j = &joints[side][digit];
                match seg {
                    2 => tips[side][digit] = tips[side][digit].max((*p - j[2]).dot((j[2] - j[1]).normalize_or(out.along[side]))),
                    1 => halves[side][digit] = halves[side][digit].max((*p - j[1]).dot(PALM)),
                    _ => {}
                }
            }
        }
        for (side, digits) in out.digits.iter_mut().enumerate() {
            for (k, d) in digits.iter_mut().enumerate() {
                d.len[2] = if tips[side][k] > 0.01 { tips[side][k] } else { d.len[2] };
                d.half = if halves[side][k] > 0.003 { halves[side][k] } else { d.half };
            }
        }
        out.hollow = if hollow > 0.005 { hollow } else { out.hollow };
        Some(out)
    }

    /// From the joints alone (left, right; the thumb first) and the way the forearms go.
    fn new(joints: &[[[Vec3; 3]; 4]; 2], along: [Vec3; 2]) -> Option<HandRig> {
        let mut knuckles = [Vec3::ZERO; 2];
        let mut thumbs = [Vec3::ZERO; 2];
        let along = [0, 1].map(|s| (along[s] - PALM * along[s].dot(PALM)).normalize_or(Vec3::X * SIDE[s]));
        for s in 0..2 {
            knuckles[s] = (joints[s][1][0] + joints[s][2][0] + joints[s][3][0]) / 3.0;
            let t = joints[s][1][0] - joints[s][3][0];
            thumbs[s] = (t - along[s] * t.dot(along[s]) - PALM * t.dot(PALM)).normalize_or(Vec3::Y);
        }
        if joints.iter().flatten().any(|j| (j[1] - j[0]).length() < 1e-3 || (j[2] - j[1]).length() < 1e-3) {
            return None;
        }
        let digits = [0, 1].map(|s| {
            [0, 1, 2, 3].map(|k| {
                let j = joints[s][k];
                let len = [(j[1] - j[0]).length(), (j[2] - j[1]).length(), (j[2] - j[1]).length() * 1.1];
                let d = (j[2] - j[0]).normalize_or(along[s]);
                // (a turn about a x b takes a towards b)
                let bend = d.cross(PALM).normalize_or(thumbs[s]);
                let root = if k == 0 {
                    let u = along[s];
                    [u * d.cross(PALM).dot(u).signum(), d.cross(u).normalize_or(PALM), d * d.cross(PALM).dot(u).signum()]
                } else {
                    // apart from the middle finger, which goes to the thumb's side
                    let out = if k == 3 { -thumbs[s] } else { thumbs[s] };
                    [PALM * PALM.cross(d).dot(out).signum(), Vec3::ZERO, Vec3::ZERO]
                };
                Digit { joints: j, len, half: len[1] * 0.4, bend, root }
            })
        });
        Some(HandRig { digits, along, thumbs, knuckles, hollow: 0.035 })
    }

    /// Where a hand (left, right) closed by [`HandRig::grip`] holds the middle of a bar of
    /// radius `tube`, rest frame (as [`grip_centres`] says it for a hand without fingers).
    pub fn bar(&self, tube: f32) -> [Option<Vec3>; 2] {
        [0, 1].map(|s| Some(self.knuckles[s] - self.along[s] * BAR_BACK + PALM * (self.hollow + tube)))
    }

    /// The fingers closed round a bar of radius `tube` lying across the palm: every segment
    /// touches it.
    fn grip(&self, side: usize, tube: f32) -> Angles {
        let mut out = [[0.0; 6]; 4];
        // the thumb round the bar's other side, over the first finger's end
        out[0] = [82.0, -1.0, 58.0, 14.0, 32.0, 0.4];
        let bar = self.bar(tube)[side].unwrap_or(self.knuckles[side]);
        let across = self.along[side].cross(PALM);
        for (k, d) in self.digits[side].iter().enumerate().skip(1) {
            // the bar's middle in the plane this finger bends in: ahead of its knuckle, under it
            let rel = bar - d.joints[0];
            let on = rel - across * (rel.dot(d.bend) / across.dot(d.bend));
            let c = Vec2::new(on.dot(PALM.cross(d.bend)), on.dot(PALM));
            let r = tube + d.half;
            let (mut at, mut dir) = (Vec2::ZERO, 0.0f32);
            for i in 0..3 {
                let to = c - at;
                let turn = to.y.atan2(to.x) - (r / to.length().max(1e-4)).min(1.0).asin();
                // (a hair looser than touching: what stirs in it does not go into the bar)
                let bend = (turn - dir).rem_euclid(TAU);
                let bend = if bend > PI { 0.0 } else { (bend.to_degrees() - 1.5).clamp(0.0, FINGER_RANGE[i + 1].1) };
                out[k][i + 1] = bend;
                dir += bend.to_radians();
                at += Vec2::new(dir.cos(), dir.sin()) * d.len[i];
            }
            out[k][5] = 0.5;
        }
        out
    }

    /// Lay the fingers of a hand bent by `a` over its bone.
    fn lay(&self, side: usize, a: &Angles, bones: &mut [Affine3A; SLOTS]) {
        let hand = bones[HAND[side]];
        let turn = |axis: Vec3, deg: f32| Quat::from_axis_angle(axis, deg.to_radians());
        for (k, d) in self.digits[side].iter().enumerate() {
            let range = if k == 0 { &THUMB_RANGE } else { &FINGER_RANGE };
            let mut a: [f32; 5] = std::array::from_fn(|i| a[k][i].clamp(range[i].0, range[i].1));
            let past = if k == 0 { 0.0 } else { (a[1] + a[2] + a[3] - SHUT).max(0.0) };
            (a[2], a[3]) = (a[2] - 0.3 * past, a[3] - 0.7 * past);
            let root = if k == 0 {
                turn(d.root[0], a[0]) * turn(d.root[1], a[1]) * turn(d.root[2], a[2])
            } else {
                turn(d.root[0], a[0]) * turn(d.bend, a[1])
            };
            let outer = if k == 0 { [a[3], a[4]] } else { [a[2], a[3]] };
            let mut m = hand * about(d.joints[0], root);
            let slot = slot_at(side, k);
            bones[slot] = m;
            for i in 0..2 {
                m = m * about(d.joints[i + 1], turn(d.bend, outer[i]));
                bones[slot + i + 1] = m;
            }
        }
    }
}

/// A digit on its springs.
#[derive(Debug, Clone, Copy, Default)]
struct Moving {
    x: [f32; 6],
    v: [f32; 6],
    /// What it holds now, what comes next and how long until it starts (s).
    now: HandShape,
    next: HandShape,
    wait: f32,
}

/// The springs' pace (rad/s) along a digit, the root first, and their damping: there in a
/// quarter of a second, laid down there and not thrown.
const PACE: [f32; 3] = [16.5, 14.5, 12.5];
const DAMP: f32 = 0.90;
/// So much quicker they close round a bar ([`Hands::hold`]).
const HOLD: f32 = 1.45;

impl Moving {
    /// `h` seconds on towards `to`: the damped spring's own solution, the same whatever the
    /// frame rate.
    fn step(&mut self, to: &[f32; 6], thumb: bool, quick: f32, h: f32) {
        if h <= 0.0 {
            return;
        }
        for i in 0..6usize {
            let seg = if thumb { i.saturating_sub(2) } else { i.saturating_sub(1) };
            let w = PACE[seg.min(2)] * quick * if thumb { 0.9 } else { 1.0 };
            let wd = w * (1.0 - DAMP * DAMP).sqrt();
            let (s, c) = (wd * h).sin_cos();
            let e = (-DAMP * w * h).exp();
            let (y, v) = (self.x[i] - to[i], self.v[i]);
            self.x[i] = to[i] + e * (y * c + (v + DAMP * w * y) / wd * s);
            self.v[i] = e * (v * c - (DAMP * w * v + w * w * y) / wd * s);
        }
    }
}

/// Both hands' fingers as drawn.
#[derive(Debug, Clone, Default)]
pub struct Hands {
    started: bool,
    time: f32,
    digits: [[Moving; 4]; 2],
    /// Where each hand was (its knuckles, model frame), and how fast it goes, as the fingers
    /// feel it (m/s).
    last: [Option<Vec3>; 2],
    drift: [Vec3; 2],
}

/// A number from -1 to 1 for each `n` and `k`.
fn dice(n: i32, k: usize) -> f32 {
    let mut x = (n as u32).wrapping_mul(0x9E37_79B9) ^ (k as u32 + 1).wrapping_mul(0x85EB_CA6B);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 13;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x >> 8) as f32 / (1u32 << 23) as f32 - 1.0
}

/// What a finger does of its own accord at the time `t` (degrees: spread and three joints): it
/// opens and closes a little with the others, wanders on its own, and once in a while the
/// fingers are lifted and laid down again, the little one first. Nothing but the time decides it.
fn stir(t: f32, side: usize, digit: usize) -> [f32; 4] {
    let p = side as f32 * 2.3 + digit as f32 * 1.7;
    let all = (0.71 * t + side as f32 * 1.9).sin() * 1.5 + (0.31 * t + side as f32).sin() * 1.4;
    let own = (0.93 * t + p).sin() * 0.8 + (1.57 * t + 1.6 * p).sin() * 0.3;
    let mut out = [0.6 * (0.53 * t + 2.0 * p).sin(), 0.7 * all + own, all + 1.1 * own, 0.7 * all + 0.8 * own];
    if digit > 0 {
        const EVERY: f32 = 13.0;
        let u = t / EVERY + side as f32 * 0.43;
        let cell = u.floor() as i32;
        if dice(cell, side) > 0.1 {
            let start = 5.0 + 4.5 * dice(cell, side + 7) + (3 - digit) as f32 * 0.11;
            let k = ((u - cell as f32) * EVERY - start) / 0.62;
            if (0.0..1.0).contains(&k) {
                let lift = (k * PI).sin().powi(2);
                out[1] -= 6.0 * lift;
                out[2] -= 2.5 * lift;
            }
        }
    }
    out
}

/// `J_HAND=<shape>` holds both hands in one shape, `J_HAND=tour` goes through them all.
fn held(time: f32) -> Option<HandShape> {
    static HELD: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let name = HELD.get_or_init(|| std::env::var("J_HAND").unwrap_or_default());
    match name.as_str() {
        "" => None,
        "tour" => Some(HandShape::ALL[(time / 1.2) as usize % HandShape::ALL.len()]),
        n => HandShape::by_name(n),
    }
}

impl Hands {
    /// Bring the fingers towards the shapes `want` (left, right) and write their bones over
    /// the posed hands' (`bones`).
    pub fn pose(&mut self, rig: &HandRig, bones: &mut [Affine3A; SLOTS], want: [HandShape; 2], dt: f32) {
        let want = held(self.time).map_or(want, |h| [h; 2]);
        let bent = |a: &[f32; 6]| a[1] + a[2] + a[3];
        self.advance(rig, bones, 1.0, dt, |side, digits| {
            let to = want[side].angles(rig, side);
            let closing = (1..4).map(|k| bent(&to[k]) - bent(&digits[k].x)).sum::<f32>() > 0.0;
            for (k, d) in digits.iter_mut().enumerate() {
                if d.next != want[side] {
                    d.next = want[side];
                    // closing, the little finger goes first and the thumb lays itself over
                    // them last; opening, the thumb lets them out
                    d.wait = if closing { [0.12, 0.08, 0.04, 0.0][k] } else { [0.0, 0.035, 0.075, 0.115][k] };
                }
            }
            None
        });
    }

    /// The fingers closed round a bar of radius `tube` (a steering wheel's rim, where
    /// [`HandRig::bar`] says), each hand `open` by so much (0 … 1) on its way to another hold.
    pub fn hold(&mut self, rig: &HandRig, bones: &mut [Affine3A; SLOTS], tube: f32, open: [f32; 2], dt: f32) {
        self.advance(rig, bones, HOLD, dt, |side, digits| {
            for d in digits.iter_mut() {
                (d.now, d.next, d.wait) = (HandShape::Grip, HandShape::Grip, 0.0);
            }
            let (mut to, wide) = (rig.grip(side, tube), WIDE);
            let o = open[side].clamp(0.0, 1.0);
            for (a, b) in to.iter_mut().flatten().zip(wide.iter().flatten()) {
                *a += (b - *a) * o;
            }
            Some(to)
        });
    }

    /// `aim` says where a hand's digits go: angles of its own, or (None) their shapes'; `quick`
    /// how much faster than their pace.
    fn advance(&mut self, rig: &HandRig, bones: &mut [Affine3A; SLOTS], quick: f32, dt: f32, mut aim: impl FnMut(usize, &mut [Moving; 4]) -> Option<Angles>) {
        let dt = if dt.is_finite() { dt.clamp(0.0, 0.25) } else { 0.0 };
        self.time += dt;
        for side in 0..2 {
            let hand = bones[HAND[side]];
            if !hand.is_finite() {
                continue;
            }
            let to = aim(side, &mut self.digits[side]);
            // the air: the fingers trail behind a hand that moves (its palm or its thumb ahead)
            let at = hand.transform_point3(rig.knuckles[side]);
            let v = match self.last[side] {
                Some(was) if dt > 1e-4 => ((at - was) / dt).clamp_length_max(3.0),
                _ => self.drift[side],
            };
            self.last[side] = Some(at);
            self.drift[side] = if self.started { self.drift[side] + (v - self.drift[side]) * ease_k(dt, 0.06) } else { Vec3::ZERO };
            let v = self.drift[side];
            let trail = -(8.0 * v.dot(hand.transform_vector3(PALM)) + 5.0 * v.dot(hand.transform_vector3(rig.thumbs[side]))).clamp(-13.0, 13.0);
            let mut shown = [[0.0; 6]; 4];
            for (k, d) in self.digits[side].iter_mut().enumerate() {
                let goal = |shape: HandShape| {
                    let mut a = to.unwrap_or_else(|| shape.angles(rig, side))[k];
                    let give = trail * a[5].min(1.0);
                    let outer = if k == 0 { 3 } else { 1 };
                    a[outer] += give * 0.5;
                    a[outer + 1] += give * 0.8;
                    a
                };
                if !self.started {
                    d.now = d.next;
                    d.wait = 0.0;
                    d.x = goal(d.now);
                } else {
                    let first = d.wait.min(dt);
                    if d.now != d.next {
                        d.step(&goal(d.now), k == 0, quick, first);
                        d.wait -= first;
                        if d.wait <= 0.0 {
                            d.now = d.next;
                            d.step(&goal(d.now), k == 0, quick, dt - first);
                        }
                    } else {
                        d.step(&goal(d.now), k == 0, quick, dt);
                    }
                }
                if !d.x.iter().chain(&d.v).all(|x| x.is_finite()) {
                    (d.x, d.v) = (goal(d.now), [0.0; 6]);
                }
                let s = stir(self.time, side, k);
                let mut a = d.x;
                let life = a[5].clamp(0.0, 2.0);
                let on: [usize; 4] = if k == 0 { [1, 0, 3, 4] } else { [0, 1, 2, 3] };
                for (i, s) in on.into_iter().zip(s) {
                    a[i] += s * life;
                }
                shown[k] = a;
            }
            rig.lay(side, &shown, bones);
        }
        self.started = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// J's hands (m), the right one; the left is its mirror image.
    const J: [[[f32; 3]; 4]; 4] = [
        [[0.6715, 0.0580, 1.1634], [0.6853, 0.1073, 1.1636], [0.6955, 0.1417, 1.1637], [0.7093, 0.1885, 1.1632]],
        [[0.7307, 0.0315, 1.1762], [0.7805, 0.0365, 1.1766], [0.8326, 0.0417, 1.1766], [0.8915, 0.0461, 1.1709]],
        [[0.7328, -0.0070, 1.1762], [0.7834, -0.0057, 1.1767], [0.8359, -0.0044, 1.1767], [0.8948, -0.0029, 1.1706]],
        [[0.7301, -0.0463, 1.1762], [0.7850, -0.0496, 1.1767], [0.8380, -0.0531, 1.1767], [0.8996, -0.0561, 1.1703]],
    ];

    fn rig() -> HandRig {
        let joints = [0, 1].map(|s| J.map(|d| [d[0], d[1], d[2]].map(|p| Vec3::new(p[0] * SIDE[s], p[1], p[2]))));
        let mut r = HandRig::new(&joints, [Vec3::NEG_X, Vec3::X]).unwrap();
        for (k, d) in r.digits.iter_mut().flat_map(|h| h.iter_mut().enumerate()) {
            d.len[2] = (Vec3::from(J[k][3]) - Vec3::from(J[k][2])).length();
            d.half = 0.0225;
        }
        r.hollow = 0.038;
        r
    }

    /// The joints and the tip of a digit as posed.
    fn chain(r: &HandRig, b: &[Affine3A; SLOTS], side: usize, k: usize) -> [Vec3; 4] {
        let d = &r.digits[side][k];
        let tip = d.joints[2] + (d.joints[2] - d.joints[1]).normalize() * d.len[2];
        let s = slot_at(side, k);
        [b[s].transform_point3(d.joints[0]), b[s + 1].transform_point3(d.joints[1]), b[s + 2].transform_point3(d.joints[2]), b[s + 2].transform_point3(tip)]
    }

    /// Ahead of the knuckles, under them, to the thumb's side (m).
    fn seen(r: &HandRig, side: usize, p: Vec3) -> Vec3 {
        let d = p - r.knuckles[side];
        Vec3::new(d.dot(r.along[side]), d.dot(PALM), d.dot(r.thumbs[side]))
    }

    fn settled(r: &HandRig, shape: HandShape) -> [Affine3A; SLOTS] {
        let mut b = [Affine3A::IDENTITY; SLOTS];
        r.lay(0, &shape.angles(r, 0), &mut b);
        r.lay(1, &shape.angles(r, 1), &mut b);
        b
    }

    /// How deep the palm's skin lies under the knuckles, `x` ahead of them (as the file has it).
    fn palm_skin(x: f32) -> f32 {
        let at = [(-0.12, 0.030), (-0.04, 0.046), (-0.016, 0.038), (-0.001, 0.027), (0.008, 0.0)];
        let i = at.iter().position(|a| a.0 > x).unwrap_or(at.len()).clamp(1, at.len() - 1);
        let (a, b) = (at[i - 1], at[i]);
        if x > at[4].0 { f32::MIN } else { a.1 + (b.1 - a.1) * ((x - a.0) / (b.0 - a.0)).clamp(0.0, 1.0) }
    }

    /// The least room (m) between the fingers' middle lines (from the second joint on) and the palm.
    fn room(r: &HandRig, b: &[Affine3A; SLOTS]) -> f32 {
        let mut least = f32::MAX;
        for side in 0..2 {
            for k in 1..4 {
                let c = chain(r, b, side, k);
                for i in 0..=20 {
                    let t = i as f32 / 10.0;
                    let p = if t < 1.0 { c[1].lerp(c[2], t) } else { c[2].lerp(c[3], t - 1.0) };
                    let q = seen(r, side, p);
                    least = least.min(q.y - palm_skin(q.x));
                }
            }
        }
        least
    }

    #[test]
    fn every_shape_keeps_to_its_joints_and_out_of_the_palm() {
        let r = rig();
        for shape in HandShape::ALL {
            for side in 0..2 {
                for (k, a) in shape.angles(&r, side).iter().enumerate() {
                    let range = if k == 0 { THUMB_RANGE } else { FINGER_RANGE };
                    for i in 0..5 {
                        assert!(a[i].is_finite() && a[i] >= range[i].0 && a[i] <= range[i].1, "{shape:?} {side} {k} {i}: {}", a[i]);
                    }
                }
            }
            let b = settled(&r, shape);
            assert!(b.iter().all(|m| m.is_finite()));
            let room = room(&r, &b);
            assert!(room > 0.0, "{shape:?}: {room}");
            assert_eq!(HandShape::by_name(&format!("{shape:?}").to_lowercase()), Some(shape));
            // the hands are each other's mirror image
            for k in 0..4 {
                for (p, q) in chain(&r, &b, 0, k).into_iter().zip(chain(&r, &b, 1, k)) {
                    assert!((p * Vec3::new(-1.0, 1.0, 1.0) - q).length() < 1e-4, "{shape:?} {k}: {p} {q}");
                }
            }
        }
    }

    /// At rest, on a hip and round the other arm the fingers are side by side and softly bent,
    /// the thumb by them.
    #[test]
    fn a_quiet_hand_is_not_spread() {
        let r = rig();
        for shape in [HandShape::Relaxed, HandShape::Hip, HandShape::Fold] {
            let a = shape.angles(&r, 1);
            assert!(a[1][0] < -3.0 && a[2][0].abs() < 1.0 && a[3][0] < -3.0, "{shape:?} spread");
            for k in 1..4 {
                assert!(a[k][1..4].iter().all(|b| (10.0..55.0).contains(b)), "{shape:?}, finger {k}: {:?}", a[k]);
                assert!((1..4).all(|i| (a[k][i] - a[2][i]).abs() < 8.0), "{shape:?}: finger {k} apart from the middle one");
            }
            assert!(a[0][0] > 20.0, "{shape:?}: the thumb sticks out");
        }
    }

    #[test]
    fn a_fist_shuts_and_pointing_leaves_one_finger_out() {
        let r = rig();
        let ends = |shape: HandShape| [1, 2, 3].map(|k| seen(&r, 1, chain(&r, &settled(&r, shape), 1, k)[3]));
        for e in ends(HandShape::Open) {
            assert!(e.x > 0.14, "{e}");
        }
        for e in ends(HandShape::Fist) {
            assert!(e.x < -0.05 && e.y < 0.085, "{e}");
        }
        let p = ends(HandShape::Point);
        assert!(p[0].x > 0.15 && p[0].y.abs() < 0.03, "{}", p[0]);
        assert!(p[1].x < -0.05 && p[2].x < -0.05, "{} {}", p[1], p[2]);
        // the thumb lies over the shut fingers, not in them
        let b = settled(&r, HandShape::Fist);
        let tip = seen(&r, 1, chain(&r, &b, 1, 0)[3]);
        let f = chain(&r, &b, 1, 1);
        let under = seen(&r, 1, f[1].lerp(f[2], 0.5));
        assert!(tip.y > under.y + 0.01 && tip.z < 0.045, "thumb {tip}, finger {under}");
    }

    #[test]
    fn closed_round_a_bar_the_fingers_touch_it() {
        let r = rig();
        for tube in [0.011f32, 0.016, 0.02] {
            for side in 0..2 {
                let mut b = [Affine3A::IDENTITY; SLOTS];
                r.lay(side, &r.grip(side, tube), &mut b);
                let c = seen(&r, side, r.bar(tube)[side].unwrap());
                for k in 1..4 {
                    let at = chain(&r, &b, side, k).map(|p| seen(&r, side, p).truncate());
                    let gap = [0, 1, 2].map(|i| {
                        let (p, d) = (at[i], at[i + 1] - at[i]);
                        let t = ((c.truncate() - p).dot(d) / d.length_squared()).clamp(0.0, 1.0);
                        (p + d * t - c.truncate()).length() - tube - 0.0225
                    });
                    assert!(gap.iter().all(|g| (-0.002..0.012).contains(g)), "{tube} {side} {k}: {gap:?}");
                }
            }
        }
    }

    /// Shapes one after another at `hz` pictures a second; the bones every sixth of a second.
    fn run(hz: usize) -> Vec<[Affine3A; SLOTS]> {
        let r = rig();
        let (mut h, mut out) = (Hands::default(), Vec::new());
        let mut b = [Affine3A::IDENTITY; SLOTS];
        for n in 0..=hz * 8 {
            let k = (n + hz / 6 - 1) / (hz / 6) / 4;
            let want = [HandShape::ALL[k % 12], HandShape::ALL[(k * 5 + 2) % 12]];
            h.pose(&r, &mut b, want, if n == 0 { 0.0 } else { 1.0 / hz as f32 });
            assert!(b.iter().all(|m| m.is_finite()));
            if n % (hz / 6) == 0 {
                out.push(b);
            }
        }
        out
    }

    #[test]
    fn the_frame_rate_does_not_show() {
        let (a, b, r) = (run(30), run(144), rig());
        assert_eq!(a.len(), b.len());
        for (i, (x, y)) in a.iter().zip(&b).enumerate() {
            for side in 0..2 {
                for k in 0..4 {
                    let d = (chain(&r, x, side, k)[3] - chain(&r, y, side, k)[3]).length();
                    assert!(d < 0.002, "{i} {side} {k}: {d}");
                }
            }
        }
    }

    /// Loosely, not like a trap: in a good quarter of a second, and laid down there (it used to
    /// shoot over by a tenth, which looked like a twitch of the hand in every gesture).
    #[test]
    fn it_shuts_one_finger_after_another_and_does_not_spring() {
        let r = rig();
        let mut h = Hands::default();
        let mut b = [Affine3A::IDENTITY; SLOTS];
        h.pose(&r, &mut b, [HandShape::Open; 2], 0.0);
        let bend = |h: &Hands, k: usize| h.digits[1][k].x[1] + h.digits[1][k].x[2] + h.digits[1][k].x[3];
        let goal = HandShape::Fist.angles(&r, 1);
        let full = |k: usize| goal[k][1] + goal[k][2] + goal[k][3];
        let (mut peak, mut there, mut least) = (0.0f32, None, f32::MAX);
        for n in 1..=120 {
            h.pose(&r, &mut b, [HandShape::Fist; 2], 1.0 / 120.0);
            if n == 9 {
                assert!(bend(&h, 3) > bend(&h, 2) + 5.0 && bend(&h, 2) > bend(&h, 1) + 5.0, "all at once");
            }
            peak = peak.max(bend(&h, 1) / full(1));
            if there.is_none() && bend(&h, 1) > 0.95 * full(1) {
                there = Some(n as f32 / 120.0);
            }
            least = least.min(room(&r, &b));
        }
        let there = there.unwrap();
        assert!((0.20..0.38).contains(&there), "{there} s");
        assert!(peak < 1.015, "{peak}");
        assert!(least > -0.012, "through the palm by {least}");
        assert!((bend(&h, 1) - full(1)).abs() < 1.0);
    }

    #[test]
    fn a_hand_is_never_still_nor_jumps() {
        let r = rig();
        let mut h = Hands::default();
        let mut b = [Affine3A::IDENTITY; SLOTS];
        let mut tips: Vec<Vec3> = Vec::new();
        for _ in 0..60 * 20 {
            h.pose(&r, &mut b, [HandShape::Relaxed; 2], 1.0 / 60.0);
            tips.push(chain(&r, &b, 1, 1)[3]);
        }
        for w in tips.windows(2) {
            assert!((w[1] - w[0]).length() < 0.008, "a jump");
        }
        // (every second and a half it has moved by a millimetre at least, and never far)
        for w in tips.chunks(90) {
            let far = w.iter().map(|p| (*p - w[0]).length()).fold(0.0, f32::max);
            assert!((0.001..0.06).contains(&far), "{far}");
        }
    }

    #[test]
    fn fingers_go_with_the_hand_and_without_their_own_bones_stay_on_it() {
        let r = rig();
        let mut b = [Affine3A::IDENTITY; SLOTS];
        b[HAND[1]] = Affine3A::from_rotation_translation(Quat::from_rotation_y(0.8), Vec3::new(0.3, 1.0, 0.2));
        tail::follow_body(&mut b);
        assert!((0..12).all(|k| b[FINGER0 + 12 + k] == b[HAND[1]] && b[FINGER0 + k] == b[HAND[0]]));
        let mut h = Hands::default();
        h.pose(&r, &mut b, [HandShape::Fist; 2], 0.0);
        let root = r.digits[1][2].joints[0];
        assert!((chain(&r, &b, 1, 2)[0] - b[HAND[1]].transform_point3(root)).length() < 1e-5);
        assert_eq!((hand_of_slot(HAND[0]), hand_of_slot(FINGER0 + 12), hand_of_slot(HEAD)), (Some(0), Some(1), None));
        // bad input: the hand stays usable
        h.pose(&r, &mut b, [HandShape::Open; 2], f32::NAN);
        h.pose(&r, &mut b, [HandShape::Open; 2], 1e9);
        assert!(b.iter().all(|m| m.is_finite()));
    }
}
