//! How a character sits in one particular cab: how far the seat is slid, where on the rim the
//! hands rest and how far they go with it, how far the knees are apart and where the legs stand,
//! which coil the tail lies in, and how each elbow is turned for every place on the rim - chosen
//! by trying them against the bus's own triangles ([`Cab`]) with her own body ([`Body`]).
//!
//! She sits as straight as she always does: what does not reach is brought near by sliding the
//! seat, then by holding the rim lower down, and only then by leaning a little.
//!
//! Every way of sitting costs something: a part closer than a centimetre to the bus or in it, an
//! arm held out straight, and - little - everything that is not her usual way. Seat, legs, arms
//! and tail are tried by themselves where they have nothing to do with each other, so a cab takes
//! some thousand poses instead of millions.

use super::body::{place, Body, Capsule, Limb, Stand, CORNERS};
use super::cab::{Cab, Part, Parts};
use super::coil::Tail;
use super::ease::{ease, met, Eased};
use super::{fist_at, rim_at, roll_for};
use glam::{Quat, Vec3};
use omsi_sim::human::character::{Bus, Character, CharacterInput, CharacterState};
use omsi_sim::human::{Activity, PoseInput};

/// The steering wheel as it stands (bus frame).
#[derive(Clone, Copy, Debug)]
pub(super) struct Rim {
    pub centre: Vec3,
    pub axis: Vec3,
    pub up: Vec3,
    pub right: Vec3,
    pub radius: f32,
    pub tube: f32,
}

/// A seat and what is held from it (bus frame).
#[derive(Clone, Debug)]
pub(super) struct Seat {
    pub hip: Vec3,
    pub floor: Vec3,
    pub heading: f32,
    pub rim: Option<Rim>,
    /// The gear lever: whose hand, its knob and its axis.
    pub lever: Option<(usize, Vec3, Vec3)>,
    /// The throttle and the brake pedal, where a foot goes on them.
    pub pedals: [Option<Vec3>; 2],
}

impl Seat {
    pub fn fwd(&self) -> Vec3 {
        let h = self.heading.to_radians();
        Vec3::new(h.sin(), h.cos(), 0.0)
    }

    pub fn stand(&self, slide: f32) -> Stand {
        Stand { floor: self.floor + self.fwd() * slide, heading: self.heading }
    }
}

/// The angles on the rim (degrees from the top, out to its own side) an elbow's turn is known at.
const FROM: f32 = 10.0;
const STEP: f32 = 10.0;
const ANGLES: usize = 16;

/// How she sits in a cab.
#[derive(Clone, Debug, Default)]
pub struct Fit {
    /// How far the seat is slid forward (m) and how much further than usual she leans (degrees).
    pub slide: f32,
    pub lean: f32,
    pub spread: Option<f32>,
    /// Where the legs stand (bus frame); the right one's other place, on the brake pedal.
    pub feet: Option<[Vec3; 2]>,
    pub brake: Option<Vec3>,
    pub coil: Option<String>,
    /// That coil bent to lie here (joint, its turn against the one before it).
    pub turns: Vec<(usize, Quat)>,
    /// How much it may stir there (1: as it likes).
    pub stir: f32,
    /// Where the hands rest on the rim and how far they go with it (degrees from the top,
    /// clockwise).
    pub rest: [f32; 2],
    pub range: [(f32, f32); 2],
    /// Each elbow's turn at `FROM`, `FROM + STEP`, ... of its side of the rim, and the one of
    /// the hand at the gear lever.
    swivel: [[f32; ANGLES]; 2],
    pub lever_swivel: f32,
    /// Whether that hand may rest there while the bus stands; else it only comes for a gear, and
    /// stays on the wheel in between.
    pub lever_rest: bool,
    /// The gestures that take a hand off the wheel, as there is room for them.
    pub gestures: Vec<Eased>,
    /// The gestures there is no room for: something of her would be in the bus or in herself.
    pub left_out: Vec<String>,
    /// What it came to: how deep each limb is in the bus at worst (m, only what is known).
    pub worst: Vec<(Limb, f32)>,
    /// The arms' length used at the hands' rest (1: held out straight).
    pub stretch: f32,
}

impl Fit {
    /// Her usual way of sitting, in no particular cab.
    pub fn plain(ch: &Character) -> Fit {
        let _ = ch;
        Fit {
            slide: 0.0,
            lean: 0.0,
            spread: None,
            feet: None,
            brake: None,
            coil: None,
            turns: Vec::new(),
            stir: 1.0,
            rest: super::REST,
            range: super::RANGE,
            swivel: [[0.0; ANGLES]; 2],
            lever_swivel: 0.0,
            lever_rest: false,
            gestures: Vec::new(),
            left_out: Vec::new(),
            worst: Vec::new(),
            stretch: 0.0,
        }
    }

    /// The turn of an elbow whose hand is at `seen` (degrees from the top, clockwise).
    pub fn swivel(&self, side: usize, seen: f32) -> f32 {
        let out = if side == 0 { -seen } else { seen };
        let t = ((out - FROM) / STEP).clamp(0.0, (ANGLES - 1) as f32);
        let k = (t as usize).min(ANGLES - 2);
        let f = t - k as f32;
        self.swivel[side][k] * (1.0 - f) + self.swivel[side][k + 1] * f
    }
}

/// What she is given while she sits; hands, look and the rest are the caller's.
pub(super) fn sitting<'a>(seat: &Seat, stand: &Stand, lean: f32, spread: Option<f32>, feet: Option<[Vec3; 2]>, (coil, turns): (Option<&'a str>, &'a [(usize, Quat)])) -> CharacterInput<'a> {
    let slid = stand.floor - seat.floor;
    CharacterInput {
        pose: PoseInput {
            activity: Activity::Sit,
            origin: stand.floor.as_dvec3(),
            heading: stand.heading as f64,
            frame: 1,
            seat: Some(stand.back(seat.hip + slid)),
            look: Some(stand.back(seat.hip + slid + seat.fwd() * 20.0 + Vec3::Z * 0.55)),
            grip_lean: lean,
            ..Default::default()
        },
        bus: Bus::Standing,
        knee_spread: spread,
        feet: feet.map(|f| f.map(|p| stand.back(p))),
        coil,
        coil_turns: Some(turns).filter(|t| !t.is_empty()),
        ..Default::default()
    }
}

/// How the hand at the gear lever lies: the palm on the knob's end, the fingers the way the arm
/// comes from.
pub(super) fn on_lever(knob: Vec3, axis: Vec3, shoulder: Vec3, fwd: Vec3) -> (Vec3, Vec3) {
    let palm = -axis;
    let reach = knob - shoulder;
    let mut dir = reach - palm * reach.dot(palm);
    if dir.length_squared() < 1e-4 {
        dir = fwd - palm * fwd.dot(palm);
    }
    (dir.normalize_or(fwd), palm)
}

/// The arms as posed: how far each hand's bar is from the rim (m) and how much of the arm's
/// length is used.
#[derive(Clone, Copy, Debug, Default)]
struct Held {
    miss: [f32; 2],
    stretch: [f32; 2],
}

/// She on the seat, to be posed one way after another.
struct Sitter<'a> {
    ch: &'a Character,
    seat: &'a Seat,
    state: CharacterState,
    lean: f32,
    coil: Option<&'a str>,
    joints: [[usize; 3]; 2],
    elbows: [Vec3; 2],
}

impl<'a> Sitter<'a> {
    fn new(ch: &'a Character, seat: &'a Seat, lean: f32, coil: Option<&'a str>) -> Sitter<'a> {
        let find = |n: &str| ch.joint_index(n).unwrap_or(0);
        let joints = ["L", "R"].map(|s| [find(&format!("UpperArm.{s}")), find(&format!("Forearm.{s}")), find(&format!("Hand.{s}"))]);
        let state = CharacterState::new(ch, 0x5eed_d71e);
        let mut s = Sitter { ch, seat, state, lean, coil, joints, elbows: [Vec3::ZERO; 2] };
        let stand = seat.stand(0.0);
        s.elbows = [-1.0, 1.0].map(|side| stand.back(seat.hip) + Vec3::new(side * 0.32, 0.1, 0.3));
        let input = s.input(&stand, super::REST, [0.0; 2], None, None);
        s.state.settle(ch, &input);
        s.keep();
        s
    }

    fn keep(&mut self) {
        for side in 0..2 {
            if let Some((p, _)) = self.state.joint(self.joints[side][1]) {
                self.elbows[side] = p;
            }
        }
    }

    fn input(&self, stand: &Stand, at: [f32; 2], swivel: [f32; 2], spread: Option<f32>, feet: Option<[Vec3; 2]>) -> CharacterInput<'a> {
        let mut input = sitting(self.seat, stand, self.lean, spread, feet, (self.coil, &[]));
        input.elbow_swivel = swivel;
        input.gestures = false;
        input.coil_stir = Some(0.0);
        if let Some(rim) = &self.seat.rim {
            let back = stand.turn().inverse();
            let mut grips = [Vec3::ZERO; 2];
            let mut frames = [(Vec3::X, Vec3::Z); 2];
            for side in 0..2 {
                let (radial, along) = rim_at(rim.up, rim.right, at[side].to_radians());
                let tube = rim.centre + radial * rim.radius;
                let fore = (tube - stand.point(self.elbows[side])).normalize_or(self.seat.fwd());
                let (dir, palm) = fist_at(roll_for(fore, radial, along, rim.axis), fore, radial, along, rim.axis);
                grips[side] = stand.back(self.ch.wrist_for(side, tube, dir, palm, rim.tube));
                frames[side] = (back * dir, back * palm);
            }
            input.pose.grips = Some(grips);
            input.pose.grip_frames = Some(frames);
            input.grip_bar = rim.tube;
        }
        input
    }

    /// Hold the rim at `at`, the elbows turned by `swivel`.
    fn hold(&mut self, stand: &Stand, at: [f32; 2], swivel: [f32; 2]) -> Held {
        // (how a fist lies follows the forearm, and the elbow the fist)
        for _ in 0..3 {
            let input = self.input(stand, at, swivel, None, None);
            self.state.advance(self.ch, &input, 0.0);
            self.keep();
        }
        let rim = self.seat.rim;
        let mut h = Held::default();
        let held = self.ch.grip_centres(rim.map_or(0.016, |r| r.tube));
        for side in 0..2 {
            let Some(rim) = rim else { continue };
            let (radial, _) = rim_at(rim.up, rim.right, at[side].to_radians());
            h.miss[side] = (self.bar(stand, side, held[side]) - (rim.centre + radial * rim.radius)).length();
            h.stretch[side] = self.stretch(side);
        }
        h
    }

    /// Where the closed hand holds its bar now.
    fn bar(&self, stand: &Stand, side: usize, held: Vec3) -> Vec3 {
        let k = self.joints[side][2];
        let (p, r) = self.state.joint(k).unwrap_or_default();
        stand.point(p + r * (held - self.ch.joints()[k].rest))
    }

    fn stretch(&self, side: usize) -> f32 {
        let at = |k: usize| self.state.joint(self.joints[side][k]).map(|j| j.0).unwrap_or_default();
        let rig = self.ch.rig();
        (at(2) - at(0)).length() / (rig.upper_arm + rig.forearm)
    }

    /// The hand of the lever's side on its knob.
    fn shift(&mut self, stand: &Stand, swivel: f32) {
        let (Some((side, knob, axis)), Some(rim)) = (self.seat.lever, self.seat.rim) else { return };
        let back = stand.turn().inverse();
        for _ in 0..2 {
            let mut input = self.input(stand, super::REST, [swivel; 2], None, None);
            let shoulder = stand.point(self.state.joint(self.joints[side][0]).unwrap_or_default().0);
            let (dir, palm) = on_lever(knob, axis, shoulder, self.seat.fwd());
            if let (Some(g), Some(f)) = (&mut input.pose.grips, &mut input.pose.grip_frames) {
                g[side] = stand.back(self.ch.wrist_for(side, knob, dir, palm, rim.tube));
                f[side] = (back * dir, back * palm);
            }
            self.state.advance(self.ch, &input, 0.0);
            self.keep();
        }
    }
}

/// How close to the bus a part may be before it counts (m).
const MARGIN: f32 = 0.01;
/// Deeper than this (m) in the bus or in the rest of her, and an arm does not rest at the gear lever.
const AT_LEVER: f32 = 0.02;

/// What a contact costs: nothing a centimetre off, 1 at the touch, growing with the square of
/// the centimetres.
pub(super) fn price(depth: f32) -> f32 {
    ((depth + MARGIN) * 100.0).max(0.0).powi(2)
}

fn sq(x: f32) -> f32 {
    x * x
}

/// The cost and the deepest contact of the limbs `which` names as they are posed.
fn cost(body: &Body, cab: &Cab, state: &CharacterState, stand: &Stand, which: impl Fn(Limb) -> bool) -> (f32, f32) {
    let (mut sum, mut deep) = (0.0, f32::MIN);
    body.worst(cab, state, stand, MARGIN, &which, |limb, c| {
        let depth = c.depth - limb.sinks(cab.tris()[c.tri as usize].part);
        sum += price(depth);
        deep = deep.max(depth);
    });
    // (the corners of a cuff on the rim before it: turned away from there if it costs no more)
    for p in body.pieces.iter().filter(|p| matches!(p.limb, Limb::Forearm(_)) && which(p.limb)) {
        sum += 0.5 * sq(place(state, stand, p.joint).map_or(0.0, |at| p.over_the_rim(cab, &at)) * 100.0);
    }
    (sum, deep)
}

fn is_leg(side: u8) -> impl Fn(Limb) -> bool + Copy {
    move |l| l == Limb::Thigh(side) || l == Limb::Shin(side)
}

fn is_arm(side: u8) -> impl Fn(Limb) -> bool + Copy {
    move |l| l == Limb::UpperArm(side) || l == Limb::Forearm(side) || l == Limb::Hand(side)
}

/// How far the seat is tried forward and back (m).
const SLIDES: [f32; 6] = [-0.04, 0.0, 0.04, 0.08, 0.12, 0.16];
/// ... and then to both sides of the best.
const CLOSER: f32 = 0.02;
const SPREADS: [f32; 4] = [2.0, 10.0, 20.0, 32.0];
/// How often the tail is bent anew while the ways are compared, and in the one that is taken.
const BENDS: (usize, usize) = (260, 1600);
/// ... and how many times over there, from each of the coils that lie best: it is by luck that a
/// bent tail comes to lie well, and it lies there for the whole journey.
const AGAIN: u32 = 4;
/// How many ways are looked at once more, with the tail bent as patiently as in the end.
const WORTH: usize = 8;
/// Where a leg is tried from its usual place: sideways (out) and forward (m).
const ASIDE: [f32; 7] = [-0.18, -0.12, -0.06, 0.0, 0.06, 0.12, 0.18];
const AHEAD: [f32; 9] = [-0.24, -0.16, -0.08, 0.0, 0.08, 0.16, 0.24, 0.32, 0.42];
/// The top of a thigh this far (m) above her hips is no higher than they are themselves, and what
/// a knee costs that is higher (by the square of the centimetres).
const KNEE_UP: f32 = 0.08;
const KNEE: f32 = 0.1;
/// The hands' rests tried (degrees from the top): ten to two, a little higher where the dashboard
/// is close beside the wheel, and lower and lower. Each hand has its own.
const RESTS: [f32; 6] = [60.0, 70.0, 80.0, 90.0, 100.0, 110.0];
/// An arm that uses more of its length than this at its rest has her lean after the wheel.
const FAR_ENOUGH: f32 = 0.93;

fn slide_cost(s: f32) -> f32 {
    let cm = s * 100.0;
    // (the seat's picture stays where it is: past a hand's breadth she sits on its front edge)
    if cm < 0.0 { 0.12 * cm * cm } else { 0.015 * cm * cm + 0.12 * sq((cm - 10.0).max(0.0)) }
}

/// An arm bent as a driver's is costs nothing, one held out straight a lot, one that does not
/// reach is out of the question.
fn stretch_cost(stretch: f32, miss: f32) -> f32 {
    sq((stretch - 0.9).max(0.0) * 60.0) + sq((0.62 - stretch).max(0.0) * 20.0) + sq((miss - 0.008).max(0.0) * 300.0)
}

struct Leg {
    cost: f32,
    /// Where it stands (bus frame).
    foot: Vec3,
    limbs: Vec<Capsule>,
}

/// The best place for each leg with the knees `spread` apart.
fn legs(s: &mut Sitter, body: &Body, cab: &Cab, stand: &Stand, spread: f32) -> [Leg; 2] {
    let ch = s.ch;
    let rig = ch.rig();
    let tip = ["L", "R"].map(|n| ch.joint_index(&format!("Tip.{n}")).unwrap_or(0));
    // where they stand by themselves
    let input = s.input(stand, super::REST, [0.0; 2], Some(spread), None);
    s.state.advance(ch, &input, 0.0);
    let usual = [0, 1].map(|k| stand.point(s.state.joint(tip[k]).unwrap_or_default().0 - Vec3::Z * rig.ankle_h));
    let right = stand.turn() * Vec3::X;
    let fwd = stand.turn() * Vec3::Y;
    let mut best: [Leg; 2] = [0, 1].map(|k| Leg { cost: f32::MAX, foot: usual[k], limbs: Vec::new() });
    let mut tried: Vec<([Vec3; 2], f32)> = vec![(usual, 0.0)];
    for ahead in AHEAD {
        for aside in ASIDE {
            tried.push(([-1.0, 1.0].map(|side| right * side * aside + fwd * ahead), 0.004 * sq(aside * 100.0) + 0.002 * sq(ahead * 100.0)));
        }
    }
    let ground = |p: Vec3| {
        // the floor (or the pedal, the step, the wheel arch) under it, from the height of the knees
        let from = Vec3::new(p.x, p.y, s.seat.hip.z - 0.12);
        cab.floor_under(from, from.z - s.seat.floor.z + 0.3, Parts::only(Part::Fixed).with(Part::Pedal)).map(|c| (c.at.z, cab.tris()[c.tri as usize].part == Part::Pedal))
    };
    let mut places: Vec<([Vec3; 2], [f32; 2])> = Vec::new();
    for (i, (way, more)) in tried.iter().enumerate() {
        let mut at = [Vec3::ZERO; 2];
        let mut own = [*more; 2];
        for k in 0..2 {
            let p = if i == 0 { usual[k] } else { usual[k] + way[k] };
            match ground(p) {
                Some((z, pedal)) => {
                    at[k] = p.with_z(z);
                    // (stepping up on something costs; the right leg belongs on the throttle)
                    own[k] += 0.02 * sq((z - s.seat.floor.z).abs() * 100.0).min(400.0) * 0.1;
                    if pedal {
                        own[k] += if k == 0 { 1.5 } else { -0.5 };
                    }
                }
                None => at[k] = p.with_z(s.seat.floor.z),
            }
        }
        places.push((at, own));
    }
    if let Some(gas) = s.seat.pedals[0] {
        places.push(([usual[0], gas], [50.0, -2.0]));
    }
    for (at, own) in places {
        let input = s.input(stand, super::REST, [0.0; 2], Some(spread), Some(at));
        s.state.advance(ch, &input, 0.0);
        for k in 0..2 {
            let hip = s.state.joint(ch.joint_index(["Thigh.L", "Thigh.R"][k]).unwrap_or(0)).unwrap_or_default().0;
            let far = (stand.point(hip) - at[k] - Vec3::Z * rig.ankle_h).length() / (rig.thigh + rig.shin);
            let limbs: Vec<Capsule> = body.capsules(&s.state, stand, is_leg(k as u8)).collect();
            // (each shin on its own side of her middle, for the other one is on the other)
            let out = right * [-1.0, 1.0][k];
            let across = |p: Vec3, r: f32| (r - (p - s.seat.hip).dot(out)).max(0.0) * 100.0;
            let over = limbs.iter().filter(|l| matches!(l.limb, Limb::Shin(_))).map(|l| across(l.a, l.ra).max(across(l.b, l.rb))).fold(0.0, f32::max);
            // (a knee that stands up over her hips is in the way of the arm above it)
            let up = limbs.iter().filter(|l| matches!(l.limb, Limb::Thigh(_))).map(|l| (l.a.z + l.ra).max(l.b.z + l.rb) - s.seat.hip.z - KNEE_UP).fold(0.0, f32::max);
            let c = own[k] + KNEE * sq(up * 100.0) + sq((far - 0.97).max(0.0) * 100.0) + 0.7 * sq((over - 0.5).max(0.0)) + cost(body, cab, &s.state, stand, is_leg(k as u8)).0;
            if c < best[k].cost {
                best[k] = Leg { cost: c, foot: at[k], limbs };
            }
        }
    }
    best
}

/// One arm at one place on the rim: the elbow's turns tried, what each costs, how deep it is in
/// the bus or in herself, and the arm as it lies then.
#[derive(Clone)]
struct ArmAt {
    cost: Vec<f32>,
    deep: Vec<f32>,
    limbs: Vec<Vec<Capsule>>,
    stretch: f32,
}

/// What an arm costs that is in the rest of her, and how deep it is there.
fn in_herself(arm: &[Capsule], rest: &[Capsule]) -> (f32, f32) {
    let (mut sum, mut deep) = (0.0, f32::MIN);
    for a in arm {
        for o in rest.iter().filter(|o| a.limb.minds(o.limb)) {
            let d = a.into(o) + CORNERS;
            deep = deep.max(d);
            sum += 1.2 * sq((d * 100.0).max(0.0));
        }
    }
    (sum, deep)
}

/// The same arms with `rest` of her where it is.
fn beside(at: &[Vec<ArmAt>; 2], rest: &[Capsule]) -> [Vec<ArmAt>; 2] {
    let mut at = at.clone();
    for a in at.iter_mut().flatten() {
        for (k, arm) in a.limbs.iter().enumerate() {
            let (c, d) = in_herself(arm, rest);
            a.cost[k] += c;
            a.deep[k] = a.deep[k].max(d);
        }
    }
    at
}

fn arms(s: &mut Sitter, body: &Body, cab: &Cab, stand: &Stand, turns: &[f32], angles: impl Iterator<Item = f32>) -> [Vec<ArmAt>; 2] {
    let mut out = [Vec::new(), Vec::new()];
    for a in angles {
        let mut at = [0, 1].map(|_| ArmAt { cost: Vec::new(), deep: Vec::new(), limbs: Vec::new(), stretch: 0.0 });
        for &w in turns {
            let held = s.hold(stand, [-a, a], [w; 2]);
            for (k, at) in at.iter_mut().enumerate() {
                let (c, deep) = cost(body, cab, &s.state, stand, is_arm(k as u8));
                at.cost.push(c + stretch_cost(held.stretch[k], held.miss[k]) + 0.0006 * sq(w));
                at.deep.push(deep);
                at.limbs.push(body.capsules(&s.state, stand, is_arm(k as u8)).collect());
                at.stretch = held.stretch[k];
            }
        }
        for (all, at) in out.iter_mut().zip(at) {
            all.push(at);
        }
    }
    out
}

/// The turn of the elbow at each place on the rim that costs the least and changes little from
/// one place to the next.
fn smoothest(at: &[ArmAt], turns: &[f32]) -> Vec<usize> {
    let bend = |a: f32, b: f32| 0.0012 * sq(a - b);
    let mut sums: Vec<Vec<(f32, usize)>> = Vec::with_capacity(at.len());
    for (i, a) in at.iter().enumerate() {
        let row = a
            .cost
            .iter()
            .enumerate()
            .map(|(k, c)| {
                let from = match i {
                    0 => (0.0, 0),
                    _ => sums[i - 1].iter().enumerate().map(|(j, s)| (s.0 + bend(turns[j], turns[k]), j)).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((0.0, 0)),
                };
                (from.0 + c.min(400.0), from.1)
            })
            .collect();
        sums.push(row);
    }
    let mut k = sums.last().and_then(|r| r.iter().enumerate().min_by(|a, b| a.1 .0.total_cmp(&b.1 .0))).map(|m| m.0).unwrap_or(0);
    let mut way = vec![0; at.len()];
    for i in (0..at.len()).rev() {
        way[i] = k;
        k = sums[i][k].1;
    }
    way
}

/// Which of the places on the rim each hand rests at, from what the arms cost at all of them, the
/// legs where they are: clear of her there and as far to both sides as the hand goes at least, not
/// held out straight, about as high as the other one.
fn rests(at: &Arms, tried: std::ops::RangeInclusive<usize>) -> [usize; 2] {
    let each = |side: usize, r: usize| {
        let c = |k: usize| at[side].get(k).map_or(600.0, |a| a.cost.iter().copied().fold(600.0, f32::min));
        let straight = if at[side][r].stretch >= FAR_ENOUGH { 9.0 } else { 0.0 };
        c(r) * 0.5 + c(r.saturating_sub(2)) * 0.2 + c(r + 2) * 0.3 + 0.002 * sq(FROM + STEP * r as f32 - 70.0) + straight
    };
    let (mut least, mut best) = (f32::MAX, [*tried.start(); 2]);
    for l in tried.clone() {
        for r in tried.clone() {
            let c = each(0, l) + each(1, r) + 0.004 * sq((l as f32 - r as f32) * STEP);
            if c < least {
                (least, best) = (c, [l, r]);
            }
        }
    }
    best
}

/// `f` of each, on a few threads of its own: the game's shared ones draw the frames meanwhile.
fn side_by_side<T: Sync, R: Send>(all: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let n = std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 6).min(all.len().max(1));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut out: Vec<(usize, R)> = std::thread::scope(|s| {
        let work = || {
            let mut own = Vec::new();
            loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(x) = all.get(i) else { break own };
                own.push((i, f(x)));
            }
        };
        let others: Vec<_> = (1..n).map(|_| s.spawn(work)).collect();
        let mut own = work();
        own.extend(others.into_iter().flat_map(|h| h.join().unwrap_or_default()));
        own
    });
    out.sort_by_key(|o| o.0);
    out.into_iter().map(|o| o.1).collect()
}

/// One way of sitting, tried.
struct Way {
    total: f32,
    slide: f32,
    rest: [usize; 2],
    spread: f32,
    feet: [Vec3; 2],
    /// The coils that lie best (what each costs, which it is, how it was bent), the best first.
    tails: Vec<(f32, usize, Vec<Quat>)>,
    /// Her limbs as the tail finds them, with how much each counts; the first `still` of them
    /// are not the arms.
    limbs: Vec<(Capsule, f32)>,
    still: usize,
    parts: [f32; 4],
}

/// The angles on the rim an arm is tried at while the ways are compared, and the elbow's turns.
const FEW: [f32; 6] = [30.0, 55.0, 80.0, 105.0, 130.0, 155.0];
const COARSE: [f32; 5] = [-30.0, 0.0, 30.0, 60.0, 90.0];

/// The ways to sit with the seat slid by `slide` and the knees in one of `spreads`.
fn ways(ch: &Character, body: &Body, cab: &Cab, seat: &Seat, coils: &[&str], slide: f32, spreads: &[f32]) -> Vec<Way> {
    let mut plain = Sitter::new(ch, seat, 0.0, None);
    let stand = seat.stand(slide);
    let trunk = |l: Limb| matches!(l, Limb::Head | Limb::Trunk | Limb::Hips);
    let own = slide_cost(slide) + cost(body, cab, &plain.state, &stand, trunk).0;
    let middle: Vec<Capsule> = body.capsules(&plain.state, &stand, trunk).collect();
    let limbs: Vec<(Capsule, f32)> = middle.iter().filter(|c| c.limb != Limb::Head).map(|c| (*c, 0.6)).collect();
    let around = seat.rim.is_some().then(|| beside(&arms(&mut plain, body, cab, &stand, &COARSE, FEW.iter().copied()), &middle));
    // the arms with the legs where they are: at each rest and a third of a turn's shuffle to both
    // sides of it. What that costs, which rest, and the arms the tail has to lie clear of: as they
    // rest, and as far as they go.
    // (without a wheel they lie on her lap)
    let lap: Vec<(Capsule, f32)> = body.capsules(&plain.state, &stand, |l| is_arm(0)(l) || is_arm(1)(l)).map(|c| (c, 1.0)).collect();
    let hold = |legs: &[Capsule]| {
        let Some(at) = &around else { return (0.0, [0; 2], lap.clone()) };
        let at = beside(at, legs);
        let least = |side: usize, k: usize| at[side][k].cost.iter().copied().enumerate().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((0, 0.0));
        let between = |a: f32, of: &dyn Fn(usize) -> f32| {
            let t = ((a - FEW[0]) / 25.0).clamp(0.0, 5.0);
            let k = (t as usize).min(4);
            let (p, q) = (of(k), of(k + 1));
            p + (q - p) * (t - k as f32)
        };
        let each = |side: usize, r: f32| {
            let c = |a: f32| between(a, &|k| least(side, k).1.min(600.0));
            // (sooner lower down on the wheel than leaning after it)
            let far = if between(r, &|k| at[side][k].stretch) > FAR_ENOUGH - 0.01 { 9.0 } else { 0.0 };
            c(r) * 0.55 + c(r - 25.0) * 0.15 + c(r + 25.0) * 0.3 + 0.002 * sq(r - 70.0) + far
        };
        let (mut arm, mut rest) = (f32::MAX, [0; 2]);
        for (i, l) in RESTS.iter().enumerate() {
            for (j, r) in RESTS.iter().enumerate() {
                let c = each(0, *l) + each(1, *r) + 0.004 * sq(l - r);
                if c < arm {
                    (arm, rest) = (c, [i, j]);
                }
            }
        }
        let mut held = Vec::new();
        for (side, at) in at.iter().enumerate() {
            let mid = (((RESTS[rest[side]] - FEW[0]) / 25.0).round() as usize).min(FEW.len() - 2);
            for (k, w) in [(mid, 1.0), (mid + 1, 0.4), (mid.saturating_sub(1), 0.2)] {
                held.extend(at[k].limbs[least(side, k).0].iter().map(|c| (*c, w)));
            }
        }
        (arm, rest, held)
    };
    let tail = Tail::of(ch, body, &plain.state, &stand);
    let mut all_ways: Vec<Way> = Vec::new();
    for &spread in spreads {
        let legs = legs(&mut plain, body, cab, &stand, spread);
        let leg = legs[0].cost + legs[1].cost + 0.003 * sq(spread - 7.0);
        let stands: Vec<Capsule> = legs.iter().flat_map(|l| l.limbs.iter().copied()).collect();
        let (arm, rest, held) = hold(&stands);
        if all_ways.iter().any(|b| own + arm + leg > b.total) {
            continue;
        }
        let mut all: Vec<(Capsule, f32)> = stands.iter().map(|c| (*c, 0.8)).chain(limbs.iter().copied()).collect();
        let still = all.len();
        all.extend(held);
        // the coils as they are, and the two that lie best bent to fit
        let mut tails = Vec::new();
        if let Some(tail) = &tail {
            let mut each: Vec<(f32, usize)> = coils
                .iter()
                .enumerate()
                .map(|(i, name)| {
                    let turns = tail.turns(name);
                    (tail.cost(cab, &all, &turns, &turns), i)
                })
                .collect();
            each.iter_mut().for_each(|(c, i)| *c += taste(ch, coils[*i]) * 2.0);
            each.sort_by(|a, b| a.0.total_cmp(&b.0));
            tails = each
                .iter()
                .take(3)
                .map(|(_, i)| {
                    let turns = tail.turns(coils[*i]);
                    let (c, bent) = tail.bend(cab, &all, &turns, &turns, BENDS.0, 0);
                    (c + taste(ch, coils[*i]), *i, bent)
                })
                .collect();
            tails.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        let lie = tails.first().map_or(0.0, |t| t.0);
        let total = own + arm + leg + lie;
        all_ways.push(Way { total, slide, rest, spread, feet: [legs[0].foot, legs[1].foot], tails, limbs: all, still, parts: [own, arm, leg, lie] });
    }
    all_ways
}

/// On the lap the tail is seen, beside the ribs it is in the arm's way.
fn taste(ch: &Character, coil: &str) -> f32 {
    if coil == ch.tuning().default_coil {
        0.0
    } else if coil.starts_with("hug") {
        4.0
    } else {
        0.5
    }
}

/// The tail of a way to sit bent with patience: a few hundred bends tell which ways are worth
/// that, not which is the best.
fn patient(ch: &Character, body: &Body, cab: &Cab, seat: &Seat, coils: &[&str], way: &Way) -> Option<Way> {
    let s = Sitter::new(ch, seat, 0.0, None);
    let tail = Tail::of(ch, body, &s.state, &seat.stand(way.slide))?.closely();
    let bend = |(_, i, turns): &(f32, usize, Vec<Quat>)| {
        let (c, bent) = tail.bend(cab, &way.limbs, turns, &tail.turns(coils[*i]), BENDS.1, 0);
        (c + taste(ch, coils[*i]), *i, bent)
    };
    let mut tails: Vec<_> = way.tails.iter().map(bend).collect();
    tails.sort_by(|a, b| a.0.total_cmp(&b.0));
    let lie = tails.first()?.0;
    let [own, arm, leg, _] = way.parts;
    Some(Way { total: own + arm + leg + lie, parts: [own, arm, leg, lie], tails, limbs: way.limbs.clone(), ..*way })
}

type Arms = [Vec<ArmAt>; 2];

impl Fit {
    /// How each elbow is turned round the rim and how far the hands go with it, from what the
    /// arms cost `at` every place with the elbow turned by each of `turns`; the arms as they lie
    /// then, with how much each counts for what has to keep clear of them.
    fn hold(&mut self, at: &Arms, turns: &[f32], at_rest: [usize; 2]) -> Vec<(Capsule, f32)> {
        let mut lie = Vec::new();
        self.worst.clear();
        for (side, (at, at_rest)) in at.iter().zip(at_rest).enumerate() {
            let rest = FROM + STEP * at_rest as f32;
            let way = smoothest(at, turns);
            for (k, t) in way.iter().enumerate() {
                self.swivel[side][k] = turns[*t];
            }
            // how far the hand goes with the rim: as far as the arm reaches and is clear
            let good = |k: usize| at[k].stretch < 0.972 && at[k].deep[way[k]] < 0.012;
            let (mut lo, mut hi) = (at_rest, at_rest);
            while lo > 1 && (good(lo - 1) || at_rest - lo < 2) {
                lo -= 1;
            }
            while hi + 2 < ANGLES && (good(hi + 1) || hi - at_rest < 2) {
                hi += 1;
            }
            // (a hand slides on past its range a little while the other one is off the rim)
            let (mut a, mut b) = (FROM + STEP * lo as f32, FROM + STEP * hi as f32);
            a = (a + super::HER_SLIP * 0.8).min(rest - 15.0);
            b = (b - super::HER_SLIP * 0.8).max(rest + 15.0);
            (self.rest[side], self.range[side]) = if side == 0 { (-rest, (-b, -a)) } else { (rest, (a, b)) };
            let deep = (lo..=hi).map(|k| at[k].deep[way[k]]).fold(f32::MIN, f32::max);
            self.worst.push((Limb::Forearm(side as u8), deep));
            for (k, w) in [(at_rest, 1.0), (lo, 0.3), (hi, 0.3)] {
                lie.extend(at[k].limbs[way[k]].iter().map(|c| (*c, w)));
            }
        }
        lie
    }
}

/// How she sits best in `cab`.
pub(super) fn fit(ch: &Character, body: &Body, cab: &Cab, seat: &Seat) -> Fit {
    let coils: Vec<&str> = ch.coils().collect();
    // (each way of sliding the seat by itself, all of them side by side)
    let try_all = |slides: &[f32], spreads: &[f32]| {
        let mut all: Vec<Way> = side_by_side(slides, |s| ways(ch, body, cab, seat, &coils, *s, spreads)).into_iter().flatten().collect();
        all.sort_by(|a, b| a.total.total_cmp(&b.total));
        all.truncate(WORTH);
        if let Some(better) = side_by_side(&all, |w| patient(ch, body, cab, seat, &coils, w)).into_iter().flatten().min_by(|a, b| a.total.total_cmp(&b.total)) {
            return Some(better);
        }
        (!all.is_empty()).then(|| all.swap_remove(0))
    };
    let most = ch.tuning().knees_most;
    let mut spreads = SPREADS.map(|s| s.min(most)).to_vec();
    spreads.dedup();
    let mut best = try_all(&SLIDES, &spreads);
    if let Some(b) = &best {
        let near = [b.spread - 5.0, b.spread, (b.spread + 5.0).min(most)];
        let closer = try_all(&[b.slide - CLOSER, b.slide, b.slide + CLOSER], &near);
        if closer.as_ref().is_some_and(|c| c.total < b.total) {
            best = closer;
        }
    }
    let mut f = Fit::plain(ch);
    let Some(way) = best else { return f };
    log::debug!("driver: cab fit {:.1} (seat {:.1}, arms {:.1}, legs {:.1}, tail {:.1})", way.total, way.parts[0], way.parts[1], way.parts[2], way.parts[3]);
    f.slide = way.slide;
    f.spread = Some(way.spread);
    f.feet = Some(way.feet);
    f.coil = way.tails.first().and_then(|t| coils.get(t.1)).map(|c| c.to_string());
    let stand = seat.stand(f.slide);
    let legs: Vec<Capsule> = way.limbs[..way.still].iter().map(|l| l.0).filter(|l| matches!(l.limb, Limb::Thigh(_) | Limb::Shin(_))).collect();
    // the arms again, closer: every ten degrees of the rim, the elbow in steps of fifteen
    let mut held: Option<(Arms, Vec<f32>, [usize; 2])> = None;
    let mut at_lever: Vec<Capsule> = Vec::new();
    if seat.rim.is_some() {
        let fine: Vec<f32> = (0..13).map(|k| -60.0 + 15.0 * k as f32).collect();
        let angles = || (0..ANGLES).map(|k| FROM + STEP * k as f32);
        let index = |rest: f32| ((rest - FROM) / STEP).round() as usize;
        let mut plain = Sitter::new(ch, seat, 0.0, None);
        let mut at = arms(&mut plain, body, cab, &stand, &fine, angles());
        // (lower on the rim an arm need not be held out so straight; but there her thighs are)
        let rests = |at: &Arms| rests(&beside(at, &legs), index(RESTS[0])..=index(RESTS[RESTS.len() - 1]));
        let mut at_rest = rests(&at);
        let far = |at: &Arms, at_rest: [usize; 2]| at.iter().zip(at_rest).map(|(a, r)| a[r].stretch).fold(0.0, f32::max);
        // still out of reach: lean a little
        for lean in [2.5, 5.0] {
            if far(&at, at_rest) < FAR_ENOUGH {
                break;
            }
            f.lean = lean;
            plain = Sitter::new(ch, seat, lean, None);
            at = arms(&mut plain, body, cab, &stand, &fine, angles());
            at_rest = rests(&at);
        }
        f.stretch = far(&at, at_rest);
        let trunk: Vec<Capsule> = body.capsules(&plain.state, &stand, |l| matches!(l, Limb::Head | Limb::Trunk | Limb::Hips)).collect();
        if let Some((side, ..)) = seat.lever {
            let rest: Vec<Capsule> = trunk.iter().chain(&legs).copied().collect();
            let best = fine.iter().map(|w| {
                plain.shift(&stand, *w);
                let arm: Vec<Capsule> = body.capsules(&plain.state, &stand, is_arm(side as u8)).collect();
                let (bus, own) = (cost(body, cab, &plain.state, &stand, is_arm(side as u8)), in_herself(&arm, &rest));
                (bus.0 + own.0 + 0.0006 * sq(*w), *w, bus.1.max(own.1), arm)
            });
            if let Some((_, swivel, deep, arm)) = best.min_by(|a, b| a.0.total_cmp(&b.0)) {
                (f.lever_swivel, f.lever_rest) = (swivel, deep < AT_LEVER);
                log::debug!("driver: at the gear lever {:.1} cm", deep * 100.0);
                at_lever = arm;
            }
        }
        held = Some((beside(&at, &trunk), fine, at_rest));
    }

    // how the arms go with the legs there, and what of them the tail meets
    let mut limbs = if held.is_some() { way.limbs[..way.still].to_vec() } else { way.limbs.clone() };
    if let Some((at, fine, at_rest)) = &held {
        limbs.extend(f.hold(&beside(at, &legs), fine, *at_rest));
        if f.lever_rest {
            limbs.extend(at_lever.iter().map(|c| (*c, 0.6)));
        }
    }

    // the tail once more, with patience, from where her hips are now
    let mut s = Sitter::new(ch, seat, f.lean, None);
    let turns = [0, 1].map(|k| f.swivel(k, f.rest[k]));
    let mut swivels = f.clone();
    let mut input = s.input(&stand, f.rest, turns, f.spread, f.feet);
    s.state.settle(ch, &input);
    if let Some(tail) = Tail::of(ch, body, &s.state, &stand).map(Tail::closely) {
        let tries: Vec<(usize, &[Quat], u32)> = way.tails.iter().flat_map(|(_, i, bent)| (0..AGAIN).map(move |seed| (*i, bent.as_slice(), seed))).collect();
        let lain = side_by_side(&tries, |(i, bent, seed)| {
            let raw = tail.turns(coils[*i]);
            // (every other time from how it was drawn, with twice the steps)
            let (from, n) = if seed % 2 == 0 { (*bent, 1) } else { (raw.as_slice(), 2) };
            let (c, bent) = tail.bend(cab, &limbs, from, &raw, n * BENDS.1, *seed);
            (c + taste(ch, coils[*i]), *i, bent)
        });
        if let Some((_, i, bent)) = lain.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)) {
            f.coil = Some(coils[i].to_string());
            f.turns = tail.named(&bent);
        }
    }

    // what is left: everything but the arms once more in the chosen way
    (input.coil, input.coil_turns) = (f.coil.as_deref(), Some(f.turns.as_slice()));
    s.state.settle(ch, &input);
    // (and the arms with the tail where it lies)
    if let Some((at, fine, at_rest)) = &held {
        let rest: Vec<Capsule> = legs.iter().copied().chain(body.capsules(&s.state, &stand, |l| matches!(l, Limb::Tail | Limb::Canister))).collect();
        swivels.hold(&beside(at, &rest), fine, *at_rest);
        (f.swivel, f.rest, f.range) = (swivels.swivel, swivels.rest, swivels.range);
        f.worst = swivels.worst.clone();
        f.lever_rest &= in_herself(&at_lever, &rest).1 < AT_LEVER;
    }
    let mut worst = std::collections::BTreeMap::new();
    body.worst(cab, &s.state, &stand, 0.05, |l| !is_arm(0)(l) && !is_arm(1)(l), |l, c| {
        let w = worst.entry(l).or_insert(f32::MIN);
        *w = c.depth.max(*w);
    });
    // the right leg over on the brake, when it gets there
    if let Some(b) = seat.pedals[1] {
        let input = s.input(&stand, f.rest, turns, f.spread, Some([way.feet[0], b]));
        s.state.advance(ch, &input, 0.0);
        if cost(body, cab, &s.state, &stand, is_leg(1)).1 < 0.012 {
            f.brake = Some(b);
        }
    }
    // (where the tail lies close to something it keeps nearly still)
    let near = [Limb::Tail, Limb::Canister].iter().filter_map(|l| worst.get(l)).copied().fold(-0.05, f32::max);
    f.stir = ((0.012 - near) / 0.025).clamp(0.2, 1.0);
    f.worst.extend(worst);
    log::debug!("driver: {}", f.worst.iter().map(|(l, d)| format!("{} {:.1} cm", l.name(), d * 100.0)).collect::<Vec<_>>().join(", "));
    f
}

/// The gestures that take a hand off the wheel, eased for the way `f` has her sit, and the names
/// of those - of all she may make on a seat - that there is no room for.
pub(super) fn gestures(ch: &Character, body: &Body, cab: &Cab, seat: &Seat, f: &Fit) -> (Vec<Eased>, Vec<String>) {
    let started = std::time::Instant::now();
    let stand = seat.stand(f.slide);
    let turns = [0, 1].map(|k| f.swivel(k, f.rest[k]));
    let mut s = Sitter::new(ch, seat, f.lean, None);
    s.hold(&stand, f.rest, turns);
    let held = s.input(&stand, f.rest, turns, f.spread, f.feet);
    let (grips, frames, bar) = (held.pose.grips, held.pose.grip_frames, held.grip_bar);
    let names: Vec<&str> = ch.gestures().filter(|g| g.starts_with("seat")).collect();
    let make = |g: &&str| {
        let mut input = sitting(seat, &stand, f.lean, f.spread, f.feet, (f.coil.as_deref(), &f.turns));
        (input.pose.grips, input.pose.grip_frames, input.grip_bar) = (grips, frames, bar);
        input.elbow_swivel = turns;
        input.gestures = false;
        input.coil_stir = Some(f.stir);
        let eased = ease(ch, body, cab, &stand, &input, g);
        // (every one of them as it is really made, the whole of her: a yawn takes no hand off the
        // wheel and still has her head in a low roof)
        let met = met(ch, body, cab, &stand, &input, g, eased.as_ref());
        (eased, met)
    };
    let (mut eased, mut left_out) = (Vec::new(), Vec::new());
    for (name, (e, met)) in names.iter().zip(side_by_side(&names, make)) {
        if let Some((what, deep)) = met {
            log::debug!("driver: no {name} here: {what}, {:.1} cm", deep * 100.0);
            left_out.push(name.to_string());
        }
        eased.extend(e);
    }
    log::debug!(
        "driver: gestures in {:.0} ms: {}",
        started.elapsed().as_secs_f32() * 1000.0,
        eased.iter().map(|g| format!("{} {:.1} -> {:.1} cm{}", g.name, g.deep[0] * 100.0, g.deep[1] * 100.0, if left_out.contains(&g.name) { " (left out)" } else { "" })).collect::<Vec<_>>().join(", ")
    );
    (eased, left_out)
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::cab::{wheel_ring, Round, Tri, RINGS};
    use super::*;
    use omsi_sim::human::HumanType;

    /// The drone driver as she is built beside the sources, where she is (`None`, said aloud: a
    /// test without her tests nothing). A figure asked for by `OMSI_TEST_FIGURE` has to be there.
    pub fn her() -> Option<HumanType> {
        let hum = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../character/out/content/Humans/Drone/drone_driver.hum");
        let asked = std::env::var_os("OMSI_TEST_FIGURE").map(std::path::PathBuf::from);
        let must = asked.is_some();
        let hum = asked.unwrap_or(hum);
        if !must && !hum.exists() {
            eprintln!("NOT TESTED: no figure at {} (set OMSI_TEST_FIGURE to a character's .hum)", hum.display());
            return None;
        }
        // (one that is there and cannot be read, or is no character, is a fault and no reason to
        // be content)
        let ty = HumanType::load(&hum).unwrap_or_else(|e| panic!("{}: {e:#}", hum.display()));
        assert!(ty.character.is_some(), "{} is no character", hum.display());
        Some(ty)
    }

    /// A plain cab: floor, cushion, backrest, a dashboard with a wheel before it, and a side wall
    /// on her left `wall` from the seat's middle.
    fn cab(wall: f32) -> (Cab, Seat) {
        cab_and(wall, None)
    }

    /// The same with one more wall: a corner of it and its two sides.
    fn cab_and(wall: f32, more: Option<[Vec3; 3]>) -> (Cab, Seat) {
        let mut t = Vec::new();
        let mut sheet = |a: Vec3, u: Vec3, v: Vec3, part: Part| {
            for [p, q, r] in [[a, a + u, a + u + v], [a, a + u + v, a + v]] {
                t.push(Tri { v: [p, q, r], part, thick: 0.0, mesh: part as u32, most: f32::MAX });
            }
        };
        let (x, y, z) = (Vec3::X, Vec3::Y, Vec3::Z);
        sheet(Vec3::new(-0.8, -0.6, 0.0), x * 1.6, y * 1.9, Part::Fixed);
        sheet(Vec3::new(-0.24, -0.2, 0.47), x * 0.48, y * 0.46, Part::Seat);
        sheet(Vec3::new(-0.24, -0.2, 0.47), x * 0.48, Vec3::new(0.0, -0.14, 0.7), Part::Seat);
        sheet(Vec3::new(-0.6, 0.75, 0.3), x * 1.2, z * 0.6, Part::Fixed);
        sheet(Vec3::new(-wall, -0.6, 0.0), y * 1.9, z * 1.6, Part::Door);
        if let Some([a, u, v]) = more {
            sheet(a, u, v, Part::Fixed);
        }
        let axis = Vec3::new(0.0, -0.42, 0.9).normalize();
        let up = (z - axis * axis.z).normalize();
        let rim = Rim { centre: Vec3::new(0.0, 0.46, 0.92), axis, up, right: x, radius: 0.22, tube: 0.016 };
        wheel_ring(&mut t, &Round { centre: rim.centre, axis, up, right: x, radius: rim.radius, tube: rim.tube }, &[Some((-0.03, 0.0)); RINGS]);
        (Cab::new(t), Seat { hip: Vec3::new(0.0, 0.0, 0.5), floor: Vec3::new(0.0, 0.34, 0.0), heading: 0.0, rim: Some(rim), lever: None, pedals: [None; 2] })
    }

    #[test]
    fn she_sits_upright_in_a_plain_cab_with_nothing_of_her_in_it() {
        let Some(ty) = her() else { return };
        let ch = ty.character.as_ref().unwrap();
        let body = Body::of(&ty, ch);
        let (cab, seat) = cab(0.62);
        let f = fit(ch, &body, &cab, &seat);
        assert!(f.lean <= 5.0 && (-0.07..=0.19).contains(&f.slide) && f.stretch < 0.98, "{f:?}");
        for (limb, deep) in &f.worst {
            assert!(*deep < 0.02, "{limb:?} {:.1} cm: {f:?}", deep * 100.0);
        }
        // the hands go with the rim to both sides of where they rest
        for k in 0..2 {
            assert!(f.range[k].0 + 14.0 < f.rest[k] && f.range[k].1 - 14.0 > f.rest[k], "{:?} {:?}", f.rest, f.range);
        }
        assert!(!f.turns.is_empty() && f.coil.is_some());
    }

    #[test]
    fn her_arms_and_her_tail_are_not_in_the_rest_of_her_at_the_wheel() {
        let Some(ty) = her() else { return };
        let ch = ty.character.as_ref().unwrap();
        let body = Body::of(&ty, ch);
        let (cab, seat) = cab(0.62);
        let f = fit(ch, &body, &cab, &seat);
        let stand = seat.stand(f.slide);
        let mut s = Sitter::new(ch, &seat, f.lean, None);
        // where the hands rest, and as far as each goes with the rim
        for at in [f.rest, [f.range[0].0, f.range[1].1], [f.range[0].1, f.range[1].0]] {
            let turns = [0, 1].map(|k| f.swivel(k, at[k]));
            s.hold(&stand, at, turns);
            let mut input = s.input(&stand, at, turns, f.spread, f.feet);
            (input.coil, input.coil_turns) = (f.coil.as_deref(), Some(f.turns.as_slice()));
            s.state.settle(ch, &input);
            for (a, b, deep) in body.in_herself(&s.state, &stand) {
                assert!(deep < 0.03, "{} {:.1} cm in her {} with the hands at {at:?}: {f:?}", a.name(), deep * 100.0, b.name());
            }
        }
    }

    #[test]
    fn a_gesture_there_is_no_room_for_is_left_out_whichever_part_of_her_it_is() {
        let Some(ty) = her() else { return };
        let ch = ty.character.as_ref().unwrap();
        let body = Body::of(&ty, ch);
        let (free, seat) = cab(0.62);
        let f = fit(ch, &body, &free, &seat);
        let (_, out) = gestures(ch, &body, &free, &seat, &f);
        let all = ch.gestures().filter(|g| g.starts_with("seat")).count();
        assert!(all > 10 && out.len() * 2 < all, "in a plain cab without {out:?} of {all}");
        // a post close beside her head: nothing there while she sits still
        let stand = seat.stand(f.slide);
        let mut s = Sitter::new(ch, &seat, f.lean, None);
        s.hold(&stand, f.rest, [0.0; 2]);
        let (mut left, mut low) = (f32::MAX, f32::MAX);
        for c in body.capsules(&s.state, &stand, |l| l == Limb::Head) {
            left = left.min(c.a.x - c.ra).min(c.b.x - c.rb);
            low = low.min(c.a.z).min(c.b.z);
        }
        let post = [Vec3::new(left - 0.008, -0.6, low), Vec3::Y * 1.9, Vec3::Z * 0.5];
        let held = s.input(&stand, f.rest, [0.0; 2], f.spread, f.feet);
        let mut input = sitting(&seat, &stand, f.lean, f.spread, f.feet, (f.coil.as_deref(), &f.turns));
        (input.pose.grips, input.pose.grip_frames, input.grip_bar, input.gestures) = (held.pose.grips, held.pose.grip_frames, held.grip_bar, false);
        let met = |cab: &Cab| {
            let eased = ease(ch, &body, cab, &stand, &input, "seat_stretch_arm");
            met(ch, &body, cab, &stand, &input, "seat_stretch_arm", eased.as_ref())
        };
        let (there, else_) = (met(&cab_and(0.62, Some(post)).0), met(&free));
        assert!(there.as_ref().is_some_and(|m| m.0 == "head in the bus" && m.1 > 0.04), "with her head beside a post: {there:?}");
        assert!(else_.as_ref().is_none_or(|m| m.0 != "head in the bus"), "{else_:?}");
    }

    #[test]
    fn a_wall_beside_her_is_kept_clear_of() {
        let Some(ty) = her() else { return };
        let ch = ty.character.as_ref().unwrap();
        let body = Body::of(&ty, ch);
        let (cab, seat) = cab(0.4);
        let deepest = |s: &mut Sitter, turn: f32| {
            s.hold(&seat.stand(0.04), [-80.0, 80.0], [turn; 2]);
            cost(&body, &cab, &s.state, &seat.stand(0.04), is_arm(0)).1
        };
        let mut s = Sitter::new(ch, &seat, 0.0, None);
        // (an elbow held far out would be in it)
        assert!(deepest(&mut s, 90.0) > 0.01, "{}", deepest(&mut s, 90.0));
        let f = fit(ch, &body, &cab, &seat);
        let left = f.worst.iter().find(|w| w.0 == Limb::Forearm(0)).unwrap().1;
        assert!(left < 0.02, "{:.1} cm: {f:?}", left * 100.0);
        assert!(f.swivel(0, -80.0) < 60.0, "{f:?}");
    }

    #[test]
    fn an_elbows_turn_changes_evenly_along_the_rim() {
        let mut f = Fit { swivel: [[0.0; ANGLES]; 2], ..Default::default() };
        for k in 0..ANGLES {
            (f.swivel[0][k], f.swivel[1][k]) = (k as f32, -(k as f32));
        }
        assert_eq!((f.swivel(0, -FROM), f.swivel(1, FROM + STEP * 2.5)), (0.0, -2.5));
        // (past either end as at it: a hand on the other side of the wheel)
        assert_eq!((f.swivel(0, 40.0), f.swivel(1, 400.0)), (0.0, -((ANGLES - 1) as f32)));
    }
}
