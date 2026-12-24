//! The gestures of her arms in one particular cab. A clip has an arm where it was drawn, over a
//! wheel and beside a seat of its own; in a narrower cab the same arm goes through the hub, the
//! dashboard or the backrest's side. So every gesture that takes a hand off the wheel is gone
//! through once, moment by moment, and its upper arm and forearm are turned as little as it takes
//! to keep clear of the bus and of the rest of her - most where the hand is on its way, hardly
//! where it touches her face. One that will not fit even so is left out.

use super::body::{Body, Capsule, Limb, Piece, Place, Stand, BOX, CORNERS};
use super::cab::{limbs_touch, Cab};
use super::fit::price;
use glam::{Quat, Vec3};
use omsi_sim::human::character::{Character, CharacterInput, CharacterState};

/// The steps the clip is played in (s), and what is a moment to look at: every step of a hand
/// under way, a still one less often.
const DT: f32 = 1.0 / 30.0;
const EVERY: f32 = 0.13;
const MOVED: f32 = 0.01;
const SHOWS: f32 = 0.03;
/// Deeper than this (m) in anything, and the gesture is not made here; but for what is that deep
/// there anyway, before the gesture (or as it is drawn, for a hand against her face), and gets no
/// deeper than this.
const TOO_DEEP: f32 = 0.02;
const MORE: f32 = 0.01;
const TRIES: usize = 90;
/// Where her shoulders may be against where the clip has them (degrees to the left, and leaning
/// back): she looks about meanwhile and shifts on the seat. The arm keeps to where it was tried
/// as far as it can ([`Key::back`]).
const LOOKS: [(f32, f32); 3] = [(22.0, 0.0), (-22.0, 3.0), (0.0, 6.0)];
/// How much less it keeps to that while the hand touches her face.
const FACE: f32 = 0.7;
/// With less of the clip in the arm than this the hand is at the rim still, or again.
const HOME: f32 = 0.1;

/// One gesture as this cab has room for it.
#[derive(Clone, Debug, Default)]
pub struct Eased {
    pub name: String,
    pub side: usize,
    /// Upper arm and forearm (joints), and what the upper arm hangs on.
    joints: [usize; 2],
    girdle: usize,
    keys: Vec<Key>,
    /// How deep the arm gets at worst (m): in the bus as drawn, in the bus or in the rest of her
    /// like this.
    pub deep: [f32; 2],
}

/// A moment of the clip (s): how the arm is turned on, how far the clip has it then, and where it
/// is (her own frame).
#[derive(Clone, Copy, Debug)]
struct Key {
    t: f32,
    turns: [Quat; 2],
    weight: f32,
    /// How what the arm hangs on is turned, the upper arm itself, and its two ends.
    girdle: Quat,
    upper: Quat,
    shoulder: Vec3,
    elbow: Vec3,
    /// How much the arm keeps to this when her shoulder is somewhere else.
    keeps: f32,
}

impl Key {
    fn mix(&self, o: &Key, f: f32) -> Key {
        let turn = |a: Quat, b: Quat| a.slerp(b, f);
        let along = |a: f32, b: f32| a + (b - a) * f;
        Key {
            t: along(self.t, o.t),
            turns: [0, 1].map(|i| turn(self.turns[i], o.turns[i])),
            weight: along(self.weight, o.weight),
            girdle: turn(self.girdle, o.girdle),
            upper: turn(self.upper, o.upper),
            shoulder: self.shoulder.lerp(o.shoulder, f),
            elbow: self.elbow.lerp(o.elbow, f),
            keeps: along(self.keeps, o.keeps),
        }
    }

    /// What brings the elbow back to its place, and the forearm to lie as it did, by `much`,
    /// when what the arm hangs on is turned as `girdle` and the shoulder is at `shoulder`: turns
    /// before those of the upper arm and the forearm.
    fn back(&self, girdle: Quat, shoulder: Vec3, much: f32) -> [Quat; 2] {
        let (was, is) = (self.elbow - self.shoulder, self.elbow - shoulder);
        if was.length() < 0.05 || is.length() < 0.05 {
            return [Quat::IDENTITY; 2];
        }
        let aim = Quat::IDENTITY.slerp(Quat::from_rotation_arc(was.normalize(), is.normalize()), much);
        let round = Quat::IDENTITY.slerp((girdle.inverse() * self.girdle).normalize(), much);
        [(girdle.inverse() * aim * girdle * round).normalize(), (self.upper.inverse() * aim.inverse() * self.upper).normalize()]
    }
}

impl Eased {
    pub fn fits(&self) -> bool {
        self.deep[1] < TOO_DEEP
    }

    fn key(&self, t: f32) -> Option<Key> {
        let k = self.keys.partition_point(|k| k.t <= t);
        let (Some(a), Some(b)) = (k.checked_sub(1).map(|k| self.keys[k]), self.keys.get(k)) else { return None };
        let f = (t - a.t) / (b.t - a.t).max(1e-4);
        Some(a.mix(b, f))
    }

    /// The arm's turns `dt` from now, `t` seconds into the clip; `weight` is how much of it
    /// shows now (it is let go of when the bus sets off), `arm` how what it
    /// hangs on is turned and where the shoulder is.
    pub fn at(&self, t: f32, dt: f32, weight: f32, arm: Option<(Quat, Vec3)>) -> [(usize, Quat); 2] {
        let still = [0, 1].map(|i| (self.joints[i], Quat::IDENTITY));
        let Some(next) = self.key(t + dt) else { return still };
        let meant = self.key(t).map_or(0.0, |k| k.weight);
        // (just begun it is all there; at the end the hand is on the wheel again)
        let shown = if meant <= 0.02 && next.weight > meant { 1.0 } else { (weight / meant.max(0.02)).clamp(0.0, 1.0) };
        let shown = shown * (next.weight / HOME).min(1.0);
        // (further round than the clip has her, or not as far: the arm stays where it was tried,
        // as far as it is the clip's and not the wheel's)
        let back = arm.map_or([Quat::IDENTITY; 2], |(g, s)| next.back(g, s, next.keeps * weight.clamp(0.0, 1.0)));
        let q = [0, 1].map(|i| (back[i] * next.turns[i]).normalize());
        [0, 1].map(|i| (self.joints[i], Quat::IDENTITY.slerp(q[i], shown)))
    }
}

impl Eased {
    /// What to turn on `dt` from now, `t` seconds into the clip, as she is.
    pub fn now(&self, state: &CharacterState, t: f32, dt: f32) -> [(usize, Quat); 2] {
        self.at(t, dt, state.hand_off()[self.side], state.joint(self.girdle).zip(state.joint(self.joints[0])).map(|(g, s)| (g.1, s.0)))
    }
}

/// The arm at one moment of the clip.
struct Moment {
    t: f32,
    /// What the upper arm hangs on, and the three joints' turns against the one before.
    girdle: Place,
    /// The same turn in her own frame.
    own: Quat,
    /// Where she turns in the waist.
    waist: Vec3,
    local: [Quat; 3],
    /// How far the clip has the arm.
    weight: f32,
    /// The rest of her, and how deep each piece of the arm is in it as drawn.
    others: Vec<Capsule>,
    drawn: Vec<Vec<f32>>,
    wrist: Vec3,
    /// How much it matters that the hand stays where it is (it touches her face), and that the
    /// arm does ([`Key::keeps`]).
    firm: f32,
    keeps: f32,
}

struct Arm<'a> {
    ch: &'a Character,
    cab: &'a Cab,
    /// Shoulder, elbow and wrist.
    joints: [usize; 3],
    /// Each piece of the arm: which of the three carries it, and how it lies to that one.
    pieces: Vec<(&'a Piece, usize)>,
    /// The fingers' places against the hand, as the moment has them.
    fingers: Vec<Vec<Place>>,
}

impl Arm<'_> {
    fn chain(&self, m: &Moment, q: &[Quat; 2]) -> [Place; 3] {
        self.hang(m, q, m.girdle)
    }

    /// The same with her shoulders elsewhere, turned and leaning in the waist by `looks`.
    fn chain_when(&self, m: &Moment, q: &[Quat; 2], planned: &[Place; 3], looks: (f32, f32)) -> [Place; 3] {
        let side = m.girdle.r * m.own.inverse() * Vec3::X;
        let about = Quat::from_axis_angle(side.normalize_or(Vec3::X), looks.1.to_radians()) * Quat::from_rotation_z(looks.0.to_radians());
        let girdle = Place { p: m.waist + about * (m.girdle.p - m.waist), r: (about * m.girdle.r).normalize() };
        let shoulder = self.hang(m, q, girdle)[0].p;
        let key = Key { t: 0.0, turns: *q, weight: m.weight, girdle: m.girdle.r, upper: planned[0].r, shoulder: planned[0].p, elbow: planned[1].p, keeps: m.keeps };
        let back = key.back(girdle.r, shoulder, m.keeps * m.weight);
        self.hang(m, &[0, 1].map(|i| (back[i] * q[i]).normalize()), girdle)
    }

    fn hang(&self, m: &Moment, q: &[Quat; 2], girdle: Place) -> [Place; 3] {
        let rest = |k: usize| self.ch.joints()[k].rest;
        let up = self.ch.joints()[self.joints[0]].parent.unwrap_or(0);
        let a = Place { p: girdle.p + girdle.r * (rest(self.joints[0]) - rest(up)), r: (girdle.r * q[0] * m.local[0]).normalize() };
        let b = Place { p: a.p + a.r * (rest(self.joints[1]) - rest(self.joints[0])), r: (a.r * q[1] * m.local[1]).normalize() };
        let c = Place { p: b.p + b.r * (rest(self.joints[2]) - rest(self.joints[1])), r: (b.r * m.local[2]).normalize() };
        [a, b, c]
    }

    fn place(&self, i: usize, k: usize, chain: &[Place; 3]) -> Place {
        let (_, on) = self.pieces[k];
        match self.fingers[i].get(k) {
            Some(f) if on == 2 => Place { p: chain[2].p + chain[2].r * f.p, r: (chain[2].r * f.r).normalize() },
            _ => chain[on],
        }
    }

    /// What the arm costs at moment `i`, and how deep it is in the bus.
    fn cost(&self, i: usize, m: &Moment, q: &[Quat; 2], most: f32) -> (f32, f32) {
        let planned = self.chain(m, q);
        let chain = &planned;
        let (mut sum, mut deep) = (0.0, 0.0f32);
        let moved = (chain[2].p - m.wrist).length() * 100.0;
        sum += m.firm * moved * moved;
        for t in q {
            let d = t.angle_between(Quat::IDENTITY).to_degrees();
            sum += 0.0012 * d * d;
        }
        for (k, (piece, _)) in self.pieces.iter().enumerate() {
            if sum >= most {
                break;
            }
            let at = self.place(i, k, chain);
            if let Some(c) = piece.touch(self.cab, &at, 0.01) {
                let d = c.depth - piece.limb.sinks(self.cab.tris()[c.tri as usize].part);
                deep = deep.max(d);
                sum += price(d);
            }
            let c = piece.capsule(&at);
            for (o, was) in m.others.iter().zip(&m.drawn[k]) {
                let d = (into(&c, o) - was.max(0.0) - 0.004).max(0.0) * 100.0;
                sum += if o.limb == Limb::Head { 2.0 } else { 0.8 } * d * d;
            }
        }
        if m.weight > 0.5 {
            for looks in LOOKS {
                let chain = self.chain_when(m, q, &planned, looks);
                for (k, (piece, _)) in self.pieces.iter().enumerate() {
                    if sum >= most {
                        return (sum, deep);
                    }
                    if let Some(c) = piece.touch(self.cab, &self.place(i, k, &chain), 0.0) {
                        sum += 0.35 * price(c.depth - piece.limb.sinks(self.cab.tris()[c.tri as usize].part));
                    }
                }
            }
        }
        (sum, deep)
    }
}

/// What of her lies where this cab has it, whatever a clip was drawn beside.
fn elsewhere(l: Limb) -> bool {
    matches!(l, Limb::Tail | Limb::Canister | Limb::Thigh(_) | Limb::Shin(_))
}

/// How deep a piece of the arm is in another part of her, with what stands out over the lines of
/// both where [`Body::in_herself`] counts it too.
fn into(arm: &Capsule, o: &Capsule) -> f32 {
    let out = match o.limb {
        Limb::Canister => BOX,
        l if elsewhere(l) => CORNERS,
        _ => 0.0,
    };
    limbs_touch((arm.a, arm.b, arm.ra, arm.rb), (o.a, o.b, o.ra, o.rb)) + out
}

/// What a change from one moment to the next, `dt` later, costs: an arm does not jump.
fn jump(a: &[Quat; 2], b: &[Quat; 2], dt: f32) -> f32 {
    (0..2).map(|i| 0.0006 / dt.max(0.01) * a[i].angle_between(b[i]).to_degrees().powi(2)).sum()
}

/// Gesture `name` played by her as `input` has her sit, and her arm eased out of what it meets;
/// `None` when no hand leaves the wheel for it.
pub(super) fn ease(ch: &Character, body: &Body, cab: &Cab, stand: &Stand, input: &CharacterInput, name: &str) -> Option<Eased> {
    let mut state = CharacterState::new(ch, 0x5eed_d71e);
    state.settle(ch, input);
    if !state.play(ch, name) {
        return None;
    }
    let find = |n: &str, side: usize| ch.joint_index(&format!("{n}.{}", ["L", "R"][side])).unwrap_or(0);
    let mut arm: Option<Arm> = None;
    let mut moments: Vec<Moment> = Vec::new();
    let mut side = 0;
    for i in 0..(12.0 / DT) as usize {
        state.advance(ch, input, if i == 0 { 0.0 } else { DT });
        let over = i > 0 && state.playing(ch) != Some(name);
        let t = i as f32 * DT;
        let off = state.hand_off();
        if arm.is_none() {
            let Some(k) = (0..2).find(|k| off[*k] > 0.0) else { continue };
            side = k;
            let joints = [find("UpperArm", k), find("Forearm", k), find("Hand", k)];
            let on = |l: Limb| match l {
                Limb::UpperArm(s) if s as usize == k => Some(0),
                Limb::Forearm(s) if s as usize == k => Some(1),
                Limb::Hand(s) if s as usize == k => Some(2),
                _ => None,
            };
            arm = Some(Arm { ch, cab, joints, pieces: body.pieces.iter().filter_map(|p| Some((p, on(p.limb)?))).collect(), fingers: Vec::new() });
        }
        let Some(arm) = &mut arm else { continue };
        let at = |j: usize| super::body::place(&state, stand, j);
        let up = ch.joints()[arm.joints[0]].parent?;
        let girdle = at(up)?;
        let own = [at(arm.joints[0])?, at(arm.joints[1])?, at(arm.joints[2])?];
        let local = [girdle.r.inverse() * own[0].r, own[0].r.inverse() * own[1].r, own[1].r.inverse() * own[2].r].map(Quat::normalize);
        let hand = own[2];
        let near = |m: &Moment| t - m.t < EVERY - 1e-3 && hand.p.distance(m.wrist) < MOVED && (off[side] - m.weight).abs() < SHOWS;
        if !over && moments.last().is_some_and(near) {
            continue;
        }
        arm.fingers.push(
            arm.pieces
                .iter()
                .map(|(p, _)| {
                    let f = at(p.joint).unwrap_or(hand);
                    Place { p: hand.r.inverse() * (f.p - hand.p), r: (hand.r.inverse() * f.r).normalize() }
                })
                .collect(),
        );
        let mine = |l: Limb| matches!(l, Limb::UpperArm(s) | Limb::Forearm(s) | Limb::Hand(s) if s as usize == side);
        // (the shoulder is in the trunk as she is made)
        let others: Vec<Capsule> = body.capsules(&state, stand, |l| !mine(l) && !matches!(l, Limb::UpperArm(_))).collect();
        let waist = at(ch.joint_index("Spine")?)?.p;
        let home = (1.0 - off[side] / HOME / 2.0).max(0.0);
        let mut m = Moment { t, girdle, own: state.joint(up)?.1, waist, local, weight: off[side], others, drawn: Vec::new(), wrist: hand.p, firm: 0.02 + 0.3 * home, keeps: 1.0 };
        let chain = arm.chain(&m, &[Quat::IDENTITY; 2]);
        let last = arm.fingers.len() - 1;
        for k in 0..arm.pieces.len() {
            let c = arm.pieces[k].0.capsule(&arm.place(last, k, &chain));
            let drawn: Vec<f32> = m
                .others
                .iter()
                .map(|o| {
                    let d = into(&c, o);
                    // (a clip knows nothing of where this cab has the tail and the knees)
                    if elsewhere(o.limb) { d.min(0.0) } else { d }
                })
                .collect();
            if c.limb == Limb::Hand(side as u8) {
                let near = m.others.iter().zip(&drawn).filter(|(o, _)| o.limb == Limb::Head).map(|(_, d)| *d).fold(f32::MIN, f32::max);
                let touches = ((near + 0.03) / 0.03).clamp(0.0, 1.0);
                m.firm = m.firm.max(0.3 * touches);
                m.keeps = m.keeps.min(1.0 - FACE * touches);
            }
            m.drawn.push(drawn);
        }
        moments.push(m);
        if over {
            break;
        }
    }
    let arm = arm?;
    let n = moments.len();
    let mut keys = vec![[Quat::IDENTITY; 2]; n];
    let deepest = |keys: &[[Quat; 2]]| (0..n).map(|i| arm.cost(i, &moments[i], &keys[i], f32::MAX).1).fold(0.0, f32::max);
    let drawn = deepest(&keys);
    let mut seed = 0x2f6e_2b1du32;
    let mut unit = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed >> 8) as f32 / (1u32 << 23) as f32 - 1.0
    };
    let upright = stand.turn().inverse();
    let mut best: Option<Eased> = None;
    // (once more from where that ended, when it is too deep still)
    for round in 0..3 {
        // there and back again: each moment by itself, no further from its neighbours than it must
        for sweep in (0..3).map(|s| s + 3 * round) {
            for j in 0..n {
                let i = if sweep % 2 == 0 { j } else { n - 1 - j };
                let m = &moments[i];
                if m.weight < 0.01 {
                    keys[i] = [Quat::IDENTITY; 2];
                    continue;
                }
                let apart = |q: &[Quat; 2]| {
                    let before = i.checked_sub(1).map_or(0.0, |k| jump(q, &keys[k], m.t - moments[k].t));
                    // (the later ones are not known the first time)
                    let after = if sweep > 0 && i + 1 < n { jump(q, &keys[i + 1], moments[i + 1].t - m.t) } else { 0.0 };
                    before + after
                };
                let mut best = keys[i];
                let mut least = arm.cost(i, m, &best, f32::MAX).0 + apart(&best);
                if sweep == 0 && i > 0 {
                    let c = arm.cost(i, m, &keys[i - 1], f32::MAX).0;
                    if c < least {
                        (best, least) = (keys[i - 1], c);
                    }
                }
                for t in 0..TRIES {
                    if least < 0.3 {
                        break;
                    }
                    let size = (16.0 * (1.0 - t as f32 / TRIES as f32) + 1.0).to_radians();
                    let mut q = best;
                    if unit() < -0.2 {
                        // the elbow round the line from the shoulder to the wrist: the hand stays
                        let chain = arm.chain(m, &best);
                        let line = (m.girdle.r.inverse() * (chain[2].p - chain[0].p)).normalize_or(Vec3::Y);
                        q[0] = (Quat::from_axis_angle(line, unit() * size * 1.6) * q[0]).normalize();
                    } else {
                        let k = usize::from(unit() > 0.2);
                        q[k] = (Quat::from_scaled_axis(Vec3::new(unit(), unit(), unit()) * size) * q[k]).normalize();
                    }
                    let near = apart(&q);
                    let c = near + arm.cost(i, m, &q, least - near).0;
                    if c < least {
                        (best, least) = (q, c);
                    }
                }
                keys[i] = best;
            }
        }
        let keys = keys
            .iter()
            .zip(&moments)
            .map(|(turns, m)| {
                let [upper, fore, _] = arm.chain(m, turns);
                Key { t: m.t, turns: *turns, weight: m.weight, girdle: m.own, upper: (upright * upper.r).normalize(), shoulder: stand.back(upper.p), elbow: stand.back(fore.p), keeps: m.keeps }
            })
            .collect();
        let mut eased = Eased { name: name.to_string(), side, joints: [arm.joints[0], arm.joints[1]], girdle: ch.joints()[arm.joints[0]].parent?, keys, deep: [drawn; 2] };
        eased.deep[1] = again(ch, body, cab, stand, input, &eased);
        if best.as_ref().is_none_or(|b| eased.deep[1] < b.deep[1]) {
            best = Some(eased);
        }
        if best.as_ref().is_some_and(Eased::fits) {
            break;
        }
    }
    best
}

/// The gesture played with its turns, frame by frame: how deep the arm really gets, whoever she
/// looks at meanwhile.
fn again(ch: &Character, body: &Body, cab: &Cab, stand: &Stand, input: &CharacterInput, g: &Eased) -> f32 {
    let seen_from = [None, Some(Vec3::new(-1.4, 0.7, 1.3)), Some(Vec3::new(1.6, 0.2, 1.4))];
    (1..).zip(seen_from).map(|(seed, viewer)| played(ch, body, cab, stand, &CharacterInput { viewer, ..*input }, g, seed)).fold(0.0, f32::max)
}

/// How deep the arm is for a tenth of a second or more: a hand on its way past a lever is not seen
/// to touch it.
fn played(ch: &Character, body: &Body, cab: &Cab, stand: &Stand, input: &CharacterInput, g: &Eased, seed: u32) -> f32 {
    let mut state = CharacterState::new(ch, 0x5eed_d71e ^ seed.wrapping_mul(0x9e37_79b9));
    state.settle(ch, input);
    state.play(ch, &g.name);
    let (mut t, mut deep) = (0.0, 0.0f32);
    let mut last = [0.0f32; 3];
    let side = g.side as u8;
    while state.playing(ch) == Some(g.name.as_str()) && t < 12.0 {
        let turned = g.now(&state, t, DT);
        state.advance(ch, &CharacterInput { turned: &turned, ..*input }, DT);
        t += DT;
        let mut own = 0.0f32;
        body.worst(cab, &state, stand, 0.0, |l| l == Limb::UpperArm(side) || l == Limb::Forearm(side) || l == Limb::Hand(side), |l, c| {
            own = own.max(c.depth - l.sinks(cab.tris()[c.tri as usize].part));
        });
        // (beside the rim the arm is where it is without the gesture)
        if state.hand_off()[g.side] > HOME {
            let arm = |l: Limb| l == Limb::Forearm(side) || l == Limb::Hand(side);
            own = body.in_herself(&state, stand).iter().filter(|(a, b, _)| arm(*a) && elsewhere(*b)).map(|c| c.2).fold(own, f32::max);
        }
        last = [last[1], last[2], own];
        deep = deep.max(last.into_iter().fold(f32::MAX, f32::min));
    }
    deep
}

/// The deepest anything of her is while she makes gesture `name`, in the bus or in herself, for a
/// tenth of a second or more: what is in what, and how deep (m). `None` when it is nothing to
/// speak of, or no deeper than while she just sits there (what is beside a hand on the rim is
/// there without the gesture). `eased`: the turns its arm has here.
pub(super) fn met(ch: &Character, body: &Body, cab: &Cab, stand: &Stand, input: &CharacterInput, name: &str, eased: Option<&Eased>) -> Option<(String, f32)> {
    type Met = Vec<((Limb, Option<Limb>), f32)>;
    let look = |state: &CharacterState| {
        let mut all: Met = Vec::new();
        body.worst(cab, state, stand, 0.0, |_| true, |l, c| {
            let d = c.depth - l.sinks(cab.tris()[c.tri as usize].part);
            match all.iter_mut().find(|a| a.0 == (l, None)) {
                Some(a) => a.1 = a.1.max(d),
                None => all.push(((l, None), d)),
            }
        });
        all.extend(body.in_herself(state, stand).into_iter().map(|(a, b, d)| ((a, Some(b)), d)));
        all
    };
    let on_lap = input.pose.grips.is_none();
    let deep_in = |all: &Met, what: &(Limb, Option<Limb>)| all.iter().find(|a| a.0 == *what).map_or(0.0, |a| a.1);
    let mut worst: Met = Vec::new();
    let mut still: Met = Vec::new();
    // (the first time as it is drawn: the hand lies against her face as somebody meant it to)
    let mut meant = 0.0f32;
    let seen_from = [None, None, Some(Vec3::new(-1.4, 0.7, 1.3)), Some(Vec3::new(1.6, 0.2, 1.4))];
    for (seed, viewer) in (0u32..).zip(seen_from) {
        let drawn = seed == 0;
        if drawn && eased.is_none() {
            continue;
        }
        let input = CharacterInput { viewer, ..*input };
        let mut state = CharacterState::new(ch, 0x5eed_d71e ^ seed.wrapping_mul(0x9e37_79b9));
        state.settle(ch, &input);
        // (a hand settles into its hold within a few frames)
        for k in 0..if drawn { 0 } else { 24 } {
            state.advance(ch, &input, DT);
            for (what, d) in if k < 12 { Vec::new() } else { look(&state) } {
                match still.iter_mut().find(|s| s.0 == what) {
                    Some(s) => s.1 = s.1.max(d),
                    None => still.push((what, d)),
                }
            }
        }
        state.play(ch, name);
        let mut last: [Met; 2] = Default::default();
        let mut t = 0.0;
        while state.playing(ch) == Some(name) && t < 12.0 {
            let turned = eased.filter(|_| !drawn).map(|g| g.now(&state, t, DT));
            state.advance(ch, &CharacterInput { turned: turned.as_ref().map_or(&[], |t| t.as_slice()), ..input }, DT);
            t += DT;
            // (a hand on the wheel stays there whatever the rest of her does, and one on her lap
            // lies on what is there, now here and now there)
            let off = state.hand_off();
            let mut now = look(&state);
            now.retain(|(what, _)| match what {
                (Limb::Hand(s), None) => off[*s as usize] >= HOME,
                (Limb::Hand(s) | Limb::Forearm(s), Some(o)) if on_lap && elsewhere(*o) => off[*s as usize] >= HOME,
                _ => true,
            });
            for (what, d) in &now {
                let held = d.min(deep_in(&last[0], what)).min(deep_in(&last[1], what));
                let hand_on_face = matches!(what, (Limb::Hand(_), Some(Limb::Head)));
                if drawn {
                    if hand_on_face {
                        meant = meant.max(held);
                    }
                } else if held > 0.0 {
                    match worst.iter_mut().find(|w| w.0 == *what) {
                        Some(w) => w.1 = w.1.max(held),
                        None => worst.push((*what, held)),
                    }
                }
            }
            last = [std::mem::take(&mut last[1]), now];
        }
    }
    worst
        .into_iter()
        .filter(|(what, d)| {
            let anyway = if matches!(what, (Limb::Hand(_), Some(Limb::Head))) { meant } else { deep_in(&still, what) };
            *d > TOO_DEEP && *d > anyway + MORE
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|((l, o), d)| (format!("{} in {}", l.name(), o.map_or("the bus".to_string(), |o| format!("her {}", o.name()))), d))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHOULDER: Vec3 = Vec3::new(0.15, -0.3, 0.95);

    fn key(t: f32, q: Quat, weight: f32) -> Key {
        let girdle = Quat::from_rotation_x(0.3);
        Key { t, turns: [q, Quat::IDENTITY], weight, girdle, upper: girdle * q, shoulder: SHOULDER, elbow: SHOULDER + girdle * q * Vec3::X * 0.28, keeps: 1.0 }
    }

    fn of(keys: Vec<Key>) -> Eased {
        Eased { name: "x".into(), side: 1, joints: [7, 8], girdle: 6, keys, deep: [0.0; 2] }
    }

    #[test]
    fn turns_between_two_moments_run_evenly_and_end_with_the_clip() {
        let q = Quat::from_rotation_z(0.4);
        let e = of(vec![key(0.1, Quat::IDENTITY, 0.0), key(0.2, q, 0.8), key(0.4, Quat::IDENTITY, 0.0)]);
        let angle = |t: f32, dt: f32, w: f32| e.at(t, dt, w, None)[0].1.angle_between(Quat::IDENTITY);
        assert_eq!(e.at(0.0, 0.0, 1.0, None).map(|j| j.0), [7, 8]);
        assert!(angle(0.0, 0.05, 0.0) < 1e-3 && (angle(0.1, 0.1, 0.0) - 0.4).abs() < 1e-3);
        assert!((angle(0.125, 0.025, 0.2) - 0.2).abs() < 1e-3);
        // half as much of it as there should be: she is letting go of it
        assert!((angle(0.2, 0.0, 0.4) - 0.2).abs() < 1e-3);
        // (towards its last moment, and long after)
        assert!((angle(0.2, 0.1, 0.8) - 0.2).abs() < 1e-3 && angle(60.0, 0.0, 1.0) < 1e-3);
    }

    #[test]
    fn an_elbow_stays_where_it_was_tried_when_the_shoulder_goes_elsewhere() {
        let q = Quat::from_rotation_y(0.7);
        let e = of(vec![key(0.0, q, 1.0), key(1.0, q, 1.0)]);
        let k = key(0.0, q, 1.0);
        // she looks to the right and leans back
        let girdle = Quat::from_rotation_z(-0.4) * Quat::from_rotation_x(0.2) * k.girdle;
        let shoulder = SHOULDER + Vec3::new(-0.01, -0.05, -0.015);
        let posed = |weight: f32| {
            let [a, b] = e.at(0.5, 0.0, weight, Some((girdle, shoulder))).map(|j| j.1);
            let upper = girdle * a;
            (shoulder + upper * Vec3::X * 0.28, upper * b)
        };
        let (elbow, fore) = posed(1.0);
        assert!(elbow.distance(k.elbow) < 0.015, "{elbow} {}", k.elbow);
        assert!(fore.angle_between(k.upper) < 0.02, "{}", fore.angle_between(k.upper));
        // (an arm on its way back to the wheel is the hand's again)
        assert!(posed(0.0).0.distance(k.elbow) > 0.06);
    }
}
