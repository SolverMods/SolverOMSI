//! The tail bent to lie in one particular cab: from one of the coils of the character's file,
//! joint by joint, until no piece of it is deeper than it may be in the seat, the bus or
//! herself. A bend costs a little, so it stays as much as it can what somebody drew.

use super::body::{Body, Capsule, Limb, Piece, Place, Stand};
use super::cab::{limbs_touch, Cab, Part, Parts};
use super::fit::price;
use glam::{Quat, Vec3};
use omsi_sim::human::character::{Character, CharacterState};

/// How far two pieces may be bent against each other (degrees).
const MOST: f32 = 52.0;

pub struct Tail<'a> {
    ch: &'a Character,
    /// The joints from the root to the canister, and the pieces of the body each carries.
    joints: Vec<usize>,
    pieces: Vec<Vec<&'a Piece>>,
    /// What the root hangs on, as it is posed (bus frame), and where that is at rest.
    root: Place,
    root_rest: Vec3,
    /// How far the canister's corners reach, when they are looked at too (else 0).
    corners: f32,
}

impl<'a> Tail<'a> {
    pub fn of(ch: &'a Character, body: &'a Body, state: &CharacterState, stand: &Stand) -> Option<Tail<'a>> {
        let mut joints: Vec<usize> = (0..ch.joints().len()).filter(|k| matches!(Limb::of(&ch.joints()[*k].name), Some(Limb::Tail | Limb::Canister)) && ch.joints()[*k].name != "Needle").collect();
        joints.sort_unstable();
        let anchor = ch.joints()[*joints.first()?].parent?;
        let pieces = joints.iter().map(|j| body.pieces.iter().filter(|p| p.joint == *j).collect()).collect();
        Some(Tail { ch, joints, pieces, root: super::body::place(state, stand, anchor)?, root_rest: ch.joints()[anchor].rest, corners: 0.0 })
    }

    /// Look at the canister's corners as well from now on.
    pub fn closely(mut self) -> Self {
        self.corners = self.pieces.iter().flatten().filter(|p| p.limb == Limb::Canister).map(|p| p.corners()).fold(0.0, f32::max);
        self
    }

    /// The coil's turns in the order of the joints.
    pub fn turns(&self, coil: &str) -> Vec<Quat> {
        let all = self.ch.coil_turns(coil);
        self.joints.iter().map(|j| all.iter().find(|t| t.0 == *j).map_or(Quat::IDENTITY, |t| t.1)).collect()
    }

    pub fn named(&self, turns: &[Quat]) -> Vec<(usize, Quat)> {
        self.joints.iter().copied().zip(turns.iter().copied()).collect()
    }

    /// Where its pieces are, from piece `from` on (those before it are in `out` already, as
    /// `at` has their places).
    fn lay(&self, turns: &[Quat], from: usize, at: &mut Vec<Place>, out: &mut Vec<(usize, Capsule)>) {
        at.truncate(from);
        out.retain(|(i, _)| *i < from);
        let (mut up, mut rest) = match from {
            0 => (self.root, self.root_rest),
            k => (at[k - 1], self.ch.joints()[self.joints[k - 1]].rest),
        };
        for i in from..self.joints.len() {
            let own = self.ch.joints()[self.joints[i]].rest;
            up = Place { p: up.p + up.r * (own - rest), r: (up.r * turns[i]).normalize() };
            rest = own;
            at.push(up);
            out.extend(self.pieces[i].iter().map(|p| (i, p.capsule(&up))));
        }
    }

    /// What piece `i` costs where it is: against the cab, her limbs (with how much each counts)
    /// and the pieces of the tail before it.
    fn piece(&self, cab: &Cab, limbs: &[(Capsule, f32)], all: &[(usize, Capsule)], k: usize) -> f32 {
        let (i, c) = all[k];
        let mut sum = 0.0;
        if c.limb == Limb::Canister {
            // (it lies on the lap or beside the hip, not in the air before her chest, nor does it
            // hang before the seat between her shins)
            let from = ((c.a + c.b) * 0.5 - self.root.p) * 100.0;
            sum += 0.015 * (from.z - 16.0).max(0.0).powi(2) + 0.06 * (-from.z).max(0.0).powi(2) + 0.04 * (from.truncate().length() - 36.0).max(0.0).powi(2);
        }
        // (half a centimetre more than for the limbs, and dearer: it stirs, and nothing makes it
        // lie there)
        let deep = |hit: super::cab::Contact| hit.depth + 0.005 - c.limb.sinks(cab.tris()[hit.tri as usize].part);
        let flat = cab.capsule(c.a, c.b, c.ra, c.rb, c.limb.clear_of(), 0.015).map(deep);
        sum += flat.map_or(0.0, |deep| 1.6 * price(deep));
        // (it lies on the seat on a flat side, and still a corner may be in the backrest; whatever
        // else is there its corners meet as well)
        if c.limb == Limb::Canister && self.corners > 0.0 {
            let far = self.corners;
            for (parts, less) in [(Parts::only(Part::Seat), 0.008), (c.limb.clear_of().without(Part::Seat), 0.0)] {
                let corner = cab.capsule(c.a, c.b, c.ra.max(far), c.rb.max(far), parts, 0.0).map(deep);
                sum += corner.map_or(0.0, |deep| 0.6 * price(deep - less));
            }
        }
        let me = (c.a, c.b, c.ra, c.rb);
        // (a box: its corners reach further than its flat sides, and so do her ribs)
        let edge = if c.limb == Limb::Canister && self.corners > 0.0 { (self.corners - c.ra).max(0.0) * 0.6 } else { 0.0 };
        for (l, w) in limbs {
            // (it grows out of her back: what the first pieces are in there is how she is made)
            let grown = if matches!(l.limb, Limb::Hips | Limb::Trunk) { (0.10 - 0.035 * i as f32).max(0.004) } else { 0.004 };
            let deep = (limbs_touch(me, (l.a, l.b, l.ra, l.rb)) + edge - grown).max(0.0) * 100.0;
            sum += w * deep * deep;
        }
        for (j, o) in &all[..k] {
            if j + 2 < i {
                let deep = (limbs_touch(me, (o.a, o.b, o.ra, o.rb)) - 0.004).max(0.0) * 100.0;
                sum += 0.7 * deep * deep;
            }
        }
        sum
    }

    fn bends(&self, turns: &[Quat], base: &[Quat], i: usize) -> f32 {
        let off = turns[i].angle_between(base[i]).to_degrees();
        let bent = turns[i].angle_between(Quat::IDENTITY).to_degrees();
        // (the root joint turns out of her back however far it must)
        let most = if i == 0 { 110.0 } else { MOST };
        // (and how it leaves her back is seen by nobody)
        let much = if i < 3 { 0.0006 } else { 0.0022 };
        much * off * off + 0.08 * (bent - most).max(0.0).powi(2)
    }

    pub fn cost(&self, cab: &Cab, limbs: &[(Capsule, f32)], turns: &[Quat], base: &[Quat]) -> f32 {
        let (mut at, mut out) = (Vec::new(), Vec::new());
        self.lay(turns, 0, &mut at, &mut out);
        (0..out.len()).map(|k| self.piece(cab, limbs, &out, k)).sum::<f32>() + (0..turns.len()).map(|i| self.bends(turns, base, i)).sum::<f32>()
    }



    /// Bend it by `tries` small steps, keeping each that makes it lie better; another `seed`,
    /// other steps.
    pub fn bend(&self, cab: &Cab, limbs: &[(Capsule, f32)], from: &[Quat], base: &[Quat], tries: usize, seed: u32) -> (f32, Vec<Quat>) {
        let mut turns = from.to_vec();
        let n = turns.len();
        let mut seed = 0x51ed_270bu32 ^ seed.wrapping_mul(0x9e37_79b9);
        let mut unit = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed >> 8) as f32 / (1u32 << 23) as f32 - 1.0
        };
        let (mut at, mut out) = (Vec::new(), Vec::new());
        self.lay(&turns, 0, &mut at, &mut out);
        let mut each: Vec<f32> = (0..out.len()).map(|k| self.piece(cab, limbs, &out, k)).collect();
        let mut own: Vec<f32> = (0..n).map(|i| self.bends(&turns, base, i)).collect();
        let mut best = each.iter().sum::<f32>() + own.iter().sum::<f32>();
        let (mut at2, mut out2) = (at.clone(), out.clone());
        for t in 0..tries {
            if best < 0.05 {
                break;
            }
            // wide steps at first, fine ones at the end; often one joint against the next, which
            // leaves what is behind them where it was turned
            let size = 14.0f32 * (1.0 - t as f32 / tries as f32) + 1.0;
            let i = (((unit() * 0.5 + 0.5) * n as f32) as usize).min(n - 1);
            let step = Quat::from_scaled_axis(Vec3::new(unit(), unit(), unit()) * size.to_radians());
            let before = (turns[i], turns.get(i + 1).copied());
            turns[i] = (turns[i] * step).normalize();
            if let (Some(next), true) = (before.1, unit() > -0.2) {
                turns[i + 1] = (step.inverse() * next).normalize();
            }
            at2.clone_from(&at);
            out2.clone_from(&out);
            self.lay(&turns, i, &mut at2, &mut out2);
            let first = out2.iter().position(|(j, _)| *j >= i).unwrap_or(0);
            let mut sum = own.iter().sum::<f32>() - own[i] + self.bends(&turns, base, i);
            if let Some(o) = own.get(i + 1) {
                sum += self.bends(&turns, base, i + 1) - o;
            }
            sum += each[..first].iter().sum::<f32>();
            let mut later = Vec::with_capacity(each.len() - first);
            for k in first..out2.len() {
                if sum >= best {
                    break;
                }
                let c = self.piece(cab, limbs, &out2, k);
                sum += c;
                later.push(c);
            }
            if sum < best && later.len() == out2.len() - first {
                best = sum;
                each.truncate(first);
                each.extend(later);
                own[i] = self.bends(&turns, base, i);
                if i + 1 < n {
                    own[i + 1] = self.bends(&turns, base, i + 1);
                }
                std::mem::swap(&mut at, &mut at2);
                std::mem::swap(&mut out, &mut out2);
            } else {
                turns[i] = before.0;
                if let Some(next) = before.1 {
                    turns[i + 1] = next;
                }
            }
        }
        (best, turns)
    }
}
