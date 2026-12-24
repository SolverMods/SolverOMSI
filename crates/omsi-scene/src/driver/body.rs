//! A character's body as what may touch the bus: each part a line with the thickness its mesh
//! really has, and a few points of its skin, carried by its joint.
//!
//! The thickness is that of the part's flat sides (her cuffs are boxes: as thick as their
//! corners, a line would touch what the cuff is well clear of); the corners are in the points.

use super::cab::{limbs_touch, Cab, Contact, Part, Parts};
use glam::{Quat, Vec3};
use omsi_sim::human::character::{Character, CharacterState};
use omsi_sim::human::HumanType;

/// The parts a report speaks of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Limb {
    Head,
    Trunk,
    Hips,
    UpperArm(u8),
    Forearm(u8),
    Hand(u8),
    Thigh(u8),
    Shin(u8),
    Tail,
    Canister,
}

impl Limb {
    /// The limb a joint of the skeleton belongs to; `None` for what hangs loose (hair, cape,
    /// laces), which gives way.
    pub fn of(joint: &str) -> Option<Limb> {
        let (stem, side) = match joint.rsplit_once('.') {
            Some((s, "L")) => (s, 0),
            Some((s, "R")) => (s, 1),
            _ => (joint, 0),
        };
        Some(match stem {
            "Head" => Limb::Head,
            "Neck" | "Chest" | "Spine" | "Clavicle" | "ZipPull" => Limb::Trunk,
            "Root" | "Hips" => Limb::Hips,
            "UpperArm" => Limb::UpperArm(side),
            "Forearm" => Limb::Forearm(side),
            "Hand" => Limb::Hand(side),
            "Thigh" => Limb::Thigh(side),
            "Shin" | "Tip" => Limb::Shin(side),
            "Canister" | "Needle" => Limb::Canister,
            s if s.starts_with("Tail") => Limb::Tail,
            s if ["Index", "Middle", "Ring", "Little", "Thumb"].iter().any(|f| s.starts_with(f)) => Limb::Hand(side),
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Limb::Head => "head",
            Limb::Trunk => "trunk",
            Limb::Hips => "hips",
            Limb::UpperArm(0) => "left upper arm",
            Limb::UpperArm(_) => "right upper arm",
            Limb::Forearm(0) => "left forearm",
            Limb::Forearm(_) => "right forearm",
            Limb::Hand(0) => "left hand",
            Limb::Hand(_) => "right hand",
            Limb::Thigh(0) => "left thigh",
            Limb::Thigh(_) => "right thigh",
            Limb::Shin(0) => "left shin",
            Limb::Shin(_) => "right shin",
            Limb::Tail => "tail",
            Limb::Canister => "canister",
        }
    }

    pub const ALL: [Limb; 15] = [
        Limb::Head,
        Limb::Trunk,
        Limb::Hips,
        Limb::UpperArm(0),
        Limb::UpperArm(1),
        Limb::Forearm(0),
        Limb::Forearm(1),
        Limb::Hand(0),
        Limb::Hand(1),
        Limb::Thigh(0),
        Limb::Thigh(1),
        Limb::Shin(0),
        Limb::Shin(1),
        Limb::Tail,
        Limb::Canister,
    ];

    /// How deep it may be in a part of the bus before that counts (m): cushions give way.
    pub fn sinks(self, into: Part) -> f32 {
        match (self, into) {
            (Limb::UpperArm(_), Part::Seat) => 0.02,
            (Limb::Tail | Limb::Canister, Part::Seat) => 0.012,
            _ => 0.0,
        }
    }

    /// Whether this part must keep clear of that part of herself. Left out is what belongs
    /// together: a hand and its own arm, what the arms and the tail grow from, the tail and the
    /// lap it lies on.
    pub fn minds(self, other: Limb) -> bool {
        match (self, other) {
            (Limb::Hand(s) | Limb::Forearm(s), Limb::Hand(t) | Limb::Forearm(t) | Limb::UpperArm(t)) => s != t,
            (Limb::Hand(_) | Limb::Forearm(_), Limb::Head | Limb::Trunk | Limb::Hips | Limb::Thigh(_) | Limb::Shin(_) | Limb::Tail | Limb::Canister) => true,
            (Limb::UpperArm(_), Limb::Thigh(_) | Limb::Shin(_) | Limb::Tail | Limb::Canister) => true,
            (Limb::Canister, Limb::Thigh(_) | Limb::Shin(_) | Limb::Trunk | Limb::Head) => true,
            (Limb::Shin(s), Limb::Shin(t)) => s != t,
            _ => false,
        }
    }

    /// What the part must keep clear of. The body sits in its seat, the hands hold the wheel
    /// and the lever, the feet stand on the floor and the pedals (the points under them are
    /// left out by [`Piece::skin`]).
    pub fn clear_of(self) -> Parts {
        match self {
            Limb::Head | Limb::Trunk | Limb::Hips | Limb::Thigh(_) => Parts::ALL.without(Part::Seat),
            Limb::Hand(_) => Parts::ALL.without(Part::Rim).without(Part::Hub).without(Part::Lever),
            Limb::Forearm(_) => Parts::ALL.without(Part::Lever),
            Limb::Shin(_) => Parts::ALL.without(Part::Pedal),
            Limb::UpperArm(_) | Limb::Tail | Limb::Canister => Parts::ALL,
        }
    }
}

/// One joint's share of the body, in the rest frame.
#[derive(Clone, Debug)]
pub struct Piece {
    pub limb: Limb,
    pub joint: usize,
    rest: Vec3,
    a: Vec3,
    b: Vec3,
    /// The thickness of its flat sides at each end.
    ra: f32,
    rb: f32,
    /// The middle of the limb beside a point of its skin, and that point.
    points: Vec<(Vec3, Vec3)>,
}

/// A line with a thickness somewhere in the bus.
#[derive(Clone, Copy, Debug)]
pub struct Capsule {
    pub limb: Limb,
    pub a: Vec3,
    pub b: Vec3,
    pub ra: f32,
    pub rb: f32,
}

/// Where a joint is, in the bus's frame.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub p: Vec3,
    pub r: Quat,
}

/// The way from the person's frame into the bus's.
#[derive(Clone, Copy, Debug)]
pub struct Stand {
    pub floor: Vec3,
    /// OMSI's heading (degrees clockwise).
    pub heading: f32,
}

impl Stand {
    pub fn point(&self, d: Vec3) -> Vec3 {
        self.floor + self.turn() * d
    }

    pub fn back(&self, q: Vec3) -> Vec3 {
        self.turn().inverse() * (q - self.floor)
    }

    pub fn turn(&self) -> Quat {
        Quat::from_rotation_z(-self.heading.to_radians())
    }
}

impl Capsule {
    /// How deep two are in each other (m; under 0: that far apart).
    pub fn into(&self, o: &Capsule) -> f32 {
        limbs_touch((self.a, self.b, self.ra, self.rb), (o.a, o.b, o.ra, o.rb))
    }
}

#[derive(Clone, Debug, Default)]
pub struct Body {
    pub pieces: Vec<Piece>,
}

/// The lines are thinner than her corners - her cuffs and knees are boxes, and the canister most
/// of all: how much deeper two parts are in each other than their lines (m).
pub const CORNERS: f32 = 0.012;
pub const BOX: f32 = 0.022;

/// Slices along a part and directions round it a skin point is taken in.
const SLICES: usize = 3;
const ROUND: usize = 12;

impl Body {
    pub fn of(ty: &HumanType, ch: &Character) -> Body {
        let joints = ch.joints();
        let mut own: Vec<Vec<Vec3>> = vec![Vec::new(); joints.len()];
        for (k, m) in ty.meshes.iter().enumerate() {
            let away = ch.folds_away(k);
            for (i, j) in ch.vertex_joints(k).into_iter().enumerate() {
                if !away.get(i).copied().unwrap_or(false) {
                    own[j].push(m.data.positions[i]);
                }
            }
        }
        let mut pieces = Vec::new();
        for (k, j) in joints.iter().enumerate() {
            let Some(limb) = Limb::of(&j.name).filter(|_| own[k].len() > 3) else { continue };
            // (drawn into the canister on a seat)
            if j.name == "Needle" {
                continue;
            }
            pieces.push(Piece::of(limb, k, j.rest, j.end, &own[k]));
        }
        Body { pieces }
    }

    /// The pieces of the limbs `which` names as they are posed.
    pub fn capsules<'a>(&'a self, state: &'a CharacterState, stand: &'a Stand, which: impl Fn(Limb) -> bool + 'a) -> impl Iterator<Item = Capsule> + 'a {
        self.pieces.iter().filter(move |p| which(p.limb)).filter_map(move |p| {
            let at = place(state, stand, p.joint)?;
            Some(p.capsule(&at))
        })
    }

    /// The deepest each limb is in another part of herself it must keep clear of ([`Limb::minds`]):
    /// which, and about how deep (m).
    pub fn in_herself(&self, state: &CharacterState, stand: &Stand) -> Vec<(Limb, Limb, f32)> {
        let all: Vec<Capsule> = self.capsules(state, stand, |_| true).collect();
        let mut out: Vec<(Limb, Limb, f32)> = Vec::new();
        for (i, a) in all.iter().enumerate() {
            for (j, b) in all.iter().enumerate() {
                if !a.limb.minds(b.limb) || (b.limb.minds(a.limb) && j < i) {
                    continue;
                }
                let d = a.into(b) + if [a.limb, b.limb].contains(&Limb::Canister) { BOX } else { CORNERS };
                if d <= 0.0 {
                    continue;
                }
                match out.iter_mut().find(|o| (o.0, o.1) == (a.limb, b.limb)) {
                    Some(o) => o.2 = o.2.max(d),
                    None => out.push((a.limb, b.limb, d)),
                }
            }
        }
        out
    }

    /// The worst contact of each limb `which` names, lines and skin points alike, and the
    /// points where they are. `reach`: how far beyond the skin is looked.
    pub fn worst(&self, cab: &Cab, state: &CharacterState, stand: &Stand, reach: f32, which: impl Fn(Limb) -> bool, mut each: impl FnMut(Limb, Contact)) {
        for p in self.pieces.iter().filter(|p| which(p.limb)) {
            let Some(at) = place(state, stand, p.joint) else { continue };
            if let Some(c) = p.touch(cab, &at, reach) {
                each(p.limb, c);
            }
        }
    }
}

pub fn place(state: &CharacterState, stand: &Stand, joint: usize) -> Option<Place> {
    let (p, r) = state.joint(joint)?;
    Some(Place { p: stand.point(p), r: stand.turn() * r })
}

impl Piece {
    fn of(limb: Limb, joint: usize, rest: Vec3, end: Vec3, skin: &[Vec3]) -> Piece {
        // the line: along the bone, for the lumps (head, hips, hand) along their longest side
        let (lo, hi) = skin.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(a, b), p| (a.min(*p), b.max(*p)));
        let (mid, half) = ((lo + hi) * 0.5, (hi - lo) * 0.5);
        let lump = matches!(limb, Limb::Head | Limb::Hips | Limb::Trunk | Limb::Hand(_));
        let along = if lump {
            if half.x >= half.y && half.x >= half.z { Vec3::X } else if half.y >= half.z { Vec3::Y } else { Vec3::Z }
        } else {
            (end - rest).normalize_or(Vec3::Z)
        };
        let from = if lump { mid } else { rest };
        let side = |p: &Vec3| *p - from - along * (*p - from).dot(along);
        let (u, v) = along.any_orthonormal_pair();
        // (the middle of what is round the line, not the bone where that runs along one side)
        let across = |dir: Vec3| {
            let (a, b) = skin.iter().map(|p| side(p).dot(dir)).fold((f32::MAX, f32::MIN), |(a, b), d| (a.min(d), b.max(d)));
            (a, b)
        };
        let ((u0, u1), (v0, v1)) = (across(u), across(v));
        let from = from + u * (u0 + u1) * 0.5 + v * (v0 + v1) * 0.5;
        let (s0, s1) = skin.iter().map(|p| (*p - from).dot(along)).fold((f32::MAX, f32::MIN), |(a, b), d| (a.min(d), b.max(d)));
        let radial = |p: &Vec3| *p - from - along * (*p - from).dot(along);
        // the thickness of the flat sides in each half: the least of what the slab reaches in
        // twelve directions
        let thick = |range: std::ops::Range<f32>| {
            let mut far = [0.0f32; ROUND];
            for p in skin.iter().filter(|p| range.contains(&(((**p - from).dot(along) - s0) / (s1 - s0).max(1e-4)))) {
                let r = radial(p);
                for (k, f) in far.iter_mut().enumerate() {
                    let (s, c) = (k as f32 / ROUND as f32 * std::f32::consts::TAU).sin_cos();
                    *f = f.max(r.dot(u * c + v * s));
                }
            }
            let mut some: Vec<f32> = far.into_iter().filter(|f| *f > 0.0).collect();
            some.sort_by(f32::total_cmp);
            some.get(some.len() / 4).copied().unwrap_or(0.01)
        };
        let (ra, rb) = (thick(-0.1..0.5), thick(0.5..1.1));
        let (mut a, mut b) = (from + along * (s0 + ra).min((s0 + s1) * 0.5), from + along * (s1 - rb).max((s0 + s1) * 0.5));
        if matches!(limb, Limb::Shin(_)) {
            // (the end stands on the floor, aslant as well: that is not in it)
            (a.z, b.z) = (a.z.max(ra * 1.35 + 0.012), b.z.max(rb * 1.35 + 0.012));
        }
        // the skin points: the farthest out in every direction of every slice
        let mut best: Vec<Option<(f32, Vec3)>> = vec![None; SLICES * ROUND + 2];
        for p in skin {
            let s = (((*p - from).dot(along) - s0) / (s1 - s0).max(1e-4)).clamp(0.0, 0.999);
            let r = radial(p);
            let turn = r.dot(v).atan2(r.dot(u)).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
            let k = (s * SLICES as f32) as usize * ROUND + ((turn * ROUND as f32) as usize).min(ROUND - 1);
            let far = r.length();
            for (k, far) in [(k, far), (SLICES * ROUND, 1.0 - s), (SLICES * ROUND + 1, s)] {
                if best[k].is_none_or(|b| far > b.0) {
                    best[k] = Some((far, *p));
                }
            }
        }
        let mut piece = Piece { limb, joint, rest, a, b, ra, rb, points: Vec::new() };
        // (what the soles stand on is no obstacle)
        piece.points = best.into_iter().flatten().map(|(_, p)| (piece.middle(p), p)).filter(|(_, p)| !matches!(limb, Limb::Shin(_)) || p.z > 0.03).collect();
        piece
    }

    /// The middle of the limb beside a point of its skin (rest frame).
    pub fn middle(&self, p: Vec3) -> Vec3 {
        let (a, b) = (self.a, self.b);
        a + (b - a) * ((p - a).dot(b - a) / (b - a).length_squared().max(1e-9)).clamp(0.0, 1.0)
    }

    pub fn capsule(&self, at: &Place) -> Capsule {
        let on = |v: Vec3| at.p + at.r * (v - self.rest);
        Capsule { limb: self.limb, a: on(self.a), b: on(self.b), ra: self.ra, rb: self.rb }
    }

    pub fn touch(&self, cab: &Cab, at: &Place, reach: f32) -> Option<Contact> {
        let c = self.capsule(at);
        let parts = self.limb.clear_of();
        let mut worst = cab.capsule(c.a, c.b, c.ra, c.rb, parts, reach);
        let on = |v: Vec3| at.p + at.r * (v - self.rest);
        for (mid, skin) in &self.points {
            if let Some(hit) = cab.crossing(on(*mid), on(*skin), parts) {
                if worst.is_none_or(|w| hit.depth > w.depth) {
                    worst = Some(hit);
                }
            }
        }
        worst
    }

    /// How far its corners reach over the steering wheel's rim (m).
    pub fn over_the_rim(&self, cab: &Cab, at: &Place) -> f32 {
        let on = |v: Vec3| at.p + at.r * (v - self.rest);
        self.points.iter().map(|(mid, skin)| cab.over_a_bar(on(*mid), on(*skin), Part::Rim)).fold(0.0, f32::max)
    }

    /// How far from its middle its corners reach.
    pub fn corners(&self) -> f32 {
        self.points.iter().map(|(mid, skin)| mid.distance(*skin)).fold(0.0, f32::max)
    }
}
