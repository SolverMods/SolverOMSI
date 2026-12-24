//! A character with a full skeleton: a figure of her own that a `character.json` beside the
//! `.hum` turns the ordinary thirteen bones into, with fingers, a tail that lives, hair, a cape,
//! a face and gestures. Everybody else is posed and drawn exactly as before - without that file
//! nothing here is ever run.
//!
//! The walk, the run, sitting, breathing and the hands on a wheel are [`Pose`]'s, the same as
//! for everybody (planted feet and all). [`CharacterState`] takes what it says each frame and
//! builds the whole skeleton round it:
//!
//! - `load`: the model's joints, weights and blend shapes, and what `character.json` sets;
//! - `gait`: how she walks and runs, all of it numbers of the file; `life`: weight, breath and
//!   the small things that keep her from ever standing still;
//! - `solve`: trunk, head, arms and legs over the full hierarchy, `hands` the fingers, `rest`
//!   what hands and legs do of themselves on a seat;
//! - `tail`: what the tail wants to do; `chain`: how a chain of pieces follows what it wants,
//!   with its weight, the air and the body in its way; `dangle`: hair, cape, laces;
//! - `clips`: the gestures of `clips.json` and when they are made; `face`: the display's moods;
//! - `skin`: the mesh deformed by all of it.
//!
//! Everything is in the person's frame, as `Pose` has it: x right, y forward, z up, the origin
//! on the floor between the feet, facing the heading. Her left is -x. All joints have the
//! identity rotation at rest (arms straight out, palms down), so the rotation of a joint is also
//! the rotation of the mesh that hangs on it.

use super::face::FaceInput;
use super::*;
use glam::Vec3A;

#[cfg(test)]
mod alive_tests;
mod chain;
mod clips;
mod dangle;
mod face;
#[cfg(test)]
mod face_tests;
#[cfg(test)]
mod flow_tests;
mod gait;
mod hands;
mod life;
mod load;
mod rest;
#[cfg(test)]
mod session_tests;
mod skin;
mod solve;
mod tail;
#[cfg(test)]
mod tests;
mod tuning;

pub use gait::{GaitKey, GaitPreset};
pub(super) use load::{Raw, face_forward};
use tuning::Json;
pub use tuning::{Spring, TAIL_SEGMENTS, TailTuning, Tuning};

/// A joint of the skeleton, in the person's frame at rest.
#[derive(Debug, Clone)]
pub struct CharJoint {
    pub name: String,
    /// Always a smaller index than its own.
    pub parent: Option<usize>,
    pub rest: Vec3,
    /// Where it ends: the next joint, or the end of what hangs on the last of a chain.
    pub end: Vec3,
}

/// A vertex's joints and weights, the strongest first.
#[derive(Debug, Clone, Copy, Default)]
struct JointInfluence {
    n: u8,
    joint: [u8; 4],
    weight: [f32; 4],
}

impl JointInfluence {
    fn main(&self) -> usize {
        self.joint[0] as usize
    }
}

/// A blend shape in the person's frame: (vertex, position offset, normal offset).
#[derive(Debug, Clone)]
struct Morph {
    name: String,
    offsets: Vec<(u32, Vec3A, Vec3A)>,
}

/// One mesh of the character, vertex for vertex the [`HumanMesh`] of the same index.
struct CharMesh {
    rest: Vec<Vec3A>,
    normals: Vec<Vec3A>,
    skin: Vec<JointInfluence>,
    morphs: Vec<Morph>,
    emissive: Vec<bool>,
    /// The vertices that fold away with `hide_seated` (the cape).
    cape: Vec<bool>,
}

/// The joints the engine has to know, by index. `[_; 2]`: her left, her right.
#[derive(Debug, Clone)]
struct Body {
    hips: usize,
    spine: usize,
    chest: usize,
    neck: usize,
    head: usize,
    clavicle: [usize; 2],
    upper: [usize; 2],
    fore: [usize; 2],
    hand: [usize; 2],
    /// Index, middle and ring finger, two joints each, where the model has them.
    fingers: [Vec<[usize; 2]>; 2],
    thumb: [Option<[usize; 2]>; 2],
    thigh: [usize; 2],
    shin: [usize; 2],
    tip: [usize; 2],
    /// The tail from the root, the canister last; the needle in it.
    tail: Vec<usize>,
    canister: Option<usize>,
    needle: Option<usize>,
    /// What is tied at a hip (the lace's bow) and in an arm's way there.
    bow: [Option<usize>; 2],
}

impl Body {
    fn find(index: &std::collections::HashMap<&str, usize>) -> std::result::Result<Body, String> {
        let get = |n: &str| index.get(n).copied().ok_or_else(|| n.to_string());
        let pair = |n: &str| -> std::result::Result<[usize; 2], String> {
            Ok([get(&format!("{n}.L"))?, get(&format!("{n}.R"))?])
        };
        let two = |n: &str, s: &str| {
            Some([
                get(&format!("{n}1.{s}")).ok()?,
                get(&format!("{n}2.{s}")).ok()?,
            ])
        };
        let canister = get("Canister").ok();
        let mut tail: Vec<usize> = (1..=32)
            .map_while(|k| get(&format!("Tail{k:02}")).ok())
            .collect();
        tail.extend(canister);
        Ok(Body {
            hips: get("Hips")?,
            spine: get("Spine")?,
            chest: get("Chest")?,
            neck: get("Neck")?,
            head: get("Head")?,
            clavicle: pair("Clavicle")?,
            upper: pair("UpperArm")?,
            fore: pair("Forearm")?,
            hand: pair("Hand")?,
            fingers: ["L", "R"].map(|s| {
                ["Index", "Middle", "Ring", "Little"]
                    .iter()
                    .filter_map(|f| two(f, s))
                    .collect()
            }),
            thumb: ["L", "R"].map(|s| two("Thumb", s)),
            thigh: pair("Thigh")?,
            shin: pair("Shin")?,
            tip: pair("Tip")?,
            tail,
            canister,
            needle: get("Needle").ok(),
            bow: ["L", "R"].map(|s| get(&format!("Lace{s}1")).ok()),
        })
    }
}

/// A character type: what is the same for everybody who looks like her. Made by
/// [`HumanType::load`]; see [`HumanType::character`].
pub struct Character {
    joints: Vec<CharJoint>,
    body: Body,
    meshes: Vec<CharMesh>,
    tuning: Tuning,
    clips: Vec<clips::Clip>,
    coils: Vec<clips::Coil>,
    shapes: face::Shapes,
    chains: Vec<dangle::Hanging>,
    rig: Rig,
}

impl Character {
    pub fn joints(&self) -> &[CharJoint] {
        &self.joints
    }

    pub fn joint_index(&self, name: &str) -> Option<usize> {
        self.joints.iter().position(|j| j.name == name)
    }

    pub fn tuning(&self) -> &Tuning {
        &self.tuning
    }

    /// The rig she walks on (also [`HumanType::rig`]).
    pub fn rig(&self) -> &Rig {
        &self.rig
    }

    /// Which materials of mesh `k` glow by themselves (visor, lamps, canister).
    pub fn emissive(&self, k: usize) -> &[bool] {
        self.meshes
            .get(k)
            .map(|m| m.emissive.as_slice())
            .unwrap_or(&[])
    }

    /// Which vertices of mesh `k` belong to the parts that fold away on a seat (the cape).
    pub fn folds_away(&self, k: usize) -> &[bool] {
        self.meshes.get(k).map(|m| m.cape.as_slice()).unwrap_or(&[])
    }

    /// The joint that moves each vertex of mesh `k` the most (for tools that look at the mesh).
    pub fn vertex_joints(&self, k: usize) -> Vec<usize> {
        self.meshes
            .get(k)
            .map(|m| m.skin.iter().map(JointInfluence::main).collect())
            .unwrap_or_default()
    }

    /// The names of the seated coils of the tail, for [`CharacterInput::coil`].
    pub fn coils(&self) -> impl Iterator<Item = &str> {
        self.coils.iter().map(|c| c.name.as_str())
    }

    /// How coil `name` turns each joint of the tail, for [`CharacterInput::coil_turns`].
    pub fn coil_turns(&self, name: &str) -> &[(usize, Quat)] {
        self.coils
            .iter()
            .find(|c| c.name == name)
            .map(|c| c.turns.as_slice())
            .unwrap_or(&[])
    }

    /// The names of the gestures in `clips.json`, for [`CharacterState::play`].
    pub fn gestures(&self) -> impl Iterator<Item = &str> {
        self.clips.iter().map(|c| c.name.as_str())
    }

    /// The names of the ways she walks and runs, for [`CharacterInput::gait`].
    pub fn gaits(&self) -> impl Iterator<Item = &str> {
        self.tuning.gaits.iter().map(|g| g.name.as_str())
    }

    /// Where the closed hands hold a bar of radius `bar` (the rim's own tube, WITHOUT the
    /// fingers' thickness, which is hers to know): the middle of the bar in the rest frame (left,
    /// right), as [`super::grip_centres`] gives it for an ordinary figure. The bar runs along y
    /// there.
    pub fn grip_centres(&self, bar: f32) -> [Vec3; 2] {
        [0, 1].map(|side| hands::grip_centre(self, side, bar))
    }

    /// Where the wrist has to be for a hand that lies along `dir` (wrist to knuckles) with its palm
    /// facing `palm` to hold a bar of radius `bar` whose middle runs through `at`: for
    /// `PoseInput::grips`, any frame. (Half the work of `grip_centres`, without the wait for the
    /// next frame to put it right.)
    pub fn wrist_for(&self, side: usize, at: Vec3, dir: Vec3, palm: Vec3, bar: f32) -> Vec3 {
        let side = side.min(1);
        let held = hands::grip_centre(self, side, bar) - self.joints[self.body.hand[side]].rest;
        at - solve::hand_to(side, dir, palm) * held
    }

    /// From the wrist along the hand to where the bar lies (m).
    pub fn grip_reach(&self) -> f32 {
        (hands::grip_centre(self, 1, 0.016) - self.joints[self.body.hand[1]].rest)
            .x
            .abs()
    }

    /// From the bar's middle to the hand's plane through wrist and knuckles, when it is held (m).
    pub fn grip_depth(&self, bar: f32) -> f32 {
        bar.max(0.0) + self.tuning.palm_half.max(self.tuning.finger_half)
    }

    fn end(&self, k: usize) -> Vec3 {
        self.joints[k].end
    }
}

/// Whether she is in a bus, and what it does (a gesture that takes a hand off the wheel is only
/// made while it stands).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Bus {
    /// Not in one.
    #[default]
    None,
    Standing,
    Moving,
}

/// How much of her is worked out, by how far away she is seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Detail {
    #[default]
    Near,
    /// Hair and laces stiff, the tail simulated in coarser steps.
    Middle,
    /// The body alone; tail and cape stay in the shape they are meant to have.
    Far,
}

/// What she needs to know this frame. `..Default::default()` stands on the spot. Besides moving
/// her it is what she reacts to: a run is an effort, hard braking (`accel`) startles, a crash
/// (`shock`) frightens, somebody getting in (`boarding`) gets a smile, a long time of nothing
/// bores her, `face.talking` moves the lips, and she looks at `pose.look`.
#[derive(Clone, Copy)]
pub struct CharacterInput<'a> {
    /// Where she stands, walks or sits, what she holds and looks at: as for everybody.
    pub pose: PoseInput<'a>,
    /// Radius of the bar the hands hold (m), the rim's own tube.
    pub grip_bar: f32,
    /// How far each hand (left, right) is open: 0 closed round the bar, 1 let go.
    pub grip_open: [f32; 2],
    /// Each elbow turned about the line from shoulder to wrist (degrees): positive outwards and
    /// up, negative in and down.
    pub elbow_swivel: [f32; 2],
    /// Seated: how far each thigh opens outwards (degrees); `None` as `character.json` says.
    pub knee_spread: Option<f32>,
    /// Seated: where the tips of the legs stand (person's frame), when the caller knows (the
    /// pedals); `None` in front of the seat.
    pub feet: Option<[Vec3; 2]>,
    /// Seated: which coil the tail lies in (see [`Character::coils`]); `None` the file's own.
    pub coil: Option<&'a str>,
    /// Seated: the coil bent to fit a particular cab, joint by joint (index, turn against the one
    /// before it); a joint it does not name lies as `coil` has it.
    pub coil_turns: Option<&'a [(usize, Quat)]>,
    /// Seated: how much the tail stirs in its coil (0 still, 1 or `None` as `character.json`
    /// says); it never gets further from where it lies than `seat/coil_room` there (2 cm).
    pub coil_stir: Option<f32>,
    /// Joints turned on from where everything else has them, each in the frame of the one it hangs
    /// on (index, turn): a gesture's arm kept off the dashboard of a narrow cab.
    pub turned: &'a [(usize, Quat)],
    pub bus: Bus,
    /// Acceleration of the bus she is in (person's frame, m/s², y forward: braking is less than
    /// 0). Hair, tail and, without a `pose.sway` of the caller's, the body feel it.
    pub accel: Vec3,
    /// Passengers are getting in, or pay.
    pub boarding: bool,
    /// Who gets in or talks with her: where the face is (person's frame, m).
    pub person: Option<Vec3>,
    /// The camera that shows her (person's frame, m); `None` when it looks out of her own eyes.
    pub viewer: Option<Vec3>,
    /// The mirrors she looks into, left, right and inside (person's frame, m); `None` about where
    /// a bus has them.
    pub mirrors: [Option<Vec3>; 3],
    /// How fast the bus turns (degrees a second, to the right more than 0): she looks into the
    /// bend. `pose.look` stays straight ahead.
    pub bus_turn: f32,
    /// What she says (`talking`), the hour, the sun.
    pub face: FaceInput,
    /// The impulse of a crash (0 … 1), for one frame or for as long as it lasts: hollow eyes,
    /// and she recovers by herself.
    pub shock: f32,
    /// Which way of walking (see [`Character::gaits`]); `None` the file's usual one. She goes
    /// over from one to the other within a second.
    pub gait: Option<&'a str>,
    /// How much lower than standing she carries her hips (m): kneeling, before and after a jump.
    /// The tips of the legs stay where they stand; nothing on a seat.
    pub crouch: f32,
    /// Gestures on their own account (off e.g. for a photograph or a fixed pose).
    pub gestures: bool,
    pub detail: Detail,
}

impl Default for CharacterInput<'_> {
    fn default() -> Self {
        CharacterInput {
            pose: PoseInput::default(),
            grip_bar: 0.016,
            grip_open: [0.0; 2],
            elbow_swivel: [0.0; 2],
            knee_spread: None,
            feet: None,
            coil: None,
            coil_turns: None,
            coil_stir: None,
            turned: &[],
            bus: Bus::None,
            accel: Vec3::ZERO,
            boarding: false,
            person: None,
            viewer: None,
            mirrors: [None; 3],
            bus_turn: 0.0,
            face: FaceInput::default(),
            shock: 0.0,
            gait: None,
            crouch: 0.0,
            gestures: true,
            detail: Detail::Near,
        }
    }
}

/// Where a joint is: its rotation and the place of its head.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Xf {
    r: Quat,
    p: Vec3,
}

impl Xf {
    const REST: Xf = Xf {
        r: Quat::IDENTITY,
        p: Vec3::ZERO,
    };

    fn point(&self, v: Vec3) -> Vec3 {
        self.p + self.r * v
    }

    fn then(&self, inner: &Xf) -> Xf {
        Xf {
            r: (self.r * inner.r).normalize(),
            p: self.point(inner.p),
        }
    }

    fn towards(&self, other: &Xf, f: f32) -> Xf {
        Xf {
            r: self.r.slerp(other.r, f).normalize(),
            p: self.p.lerp(other.p, f),
        }
    }

    fn is_finite(&self) -> bool {
        self.r.is_finite() && self.p.is_finite()
    }
}

/// Random numbers of her own: the same seed lives the same life.
#[derive(Debug, Clone)]
struct Rng(u32);

impl Rng {
    fn new(seed: u32) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9).wrapping_add(0x7F4A_7C15) | 1)
    }

    fn unit(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }

    fn between(&mut self, r: [f32; 2]) -> f32 {
        r[0] + (r[1] - r[0]) * self.unit()
    }

    /// One of these, as often as its weight says; `None` when all are nothing.
    fn pick(&mut self, weights: impl Iterator<Item = f32> + Clone) -> Option<usize> {
        let total: f32 = weights.clone().filter(|w| *w > 0.0).sum();
        if !(total > 0.0) {
            return None;
        }
        let mut at = self.unit() * total;
        let mut last = None;
        for (k, w) in weights.enumerate().filter(|(_, w)| *w > 0.0) {
            last = Some(k);
            if at < w {
                break;
            }
            at -= w;
        }
        last
    }
}

/// Smooth noise (-1 … 1) that never repeats: a new value with every whole `t`. Several
/// at rates that have no common measure make a motion without a beat.
fn noise(seed: u32, t: f64) -> f32 {
    let at = |k: i64| -> f32 {
        let mut h = (k as u32).wrapping_mul(0x85EB_CA6B) ^ seed.wrapping_mul(0xC2B2_AE35);
        h ^= h >> 15;
        h = h.wrapping_mul(0x2545_F491);
        h ^= h >> 13;
        h = h.wrapping_mul(0x9E37_79B1);
        h ^= h >> 16;
        (h >> 8) as f32 / (1u32 << 23) as f32 - 1.0
    };
    // (a spline past the values rather than from each to the next: that would come to a stop at
    // every one of them)
    let k = t.floor();
    let f = (t - k) as f32;
    let k = k as i64;
    let g = 1.0 - f;
    let y = (g * g * g * at(k)
        + (4.0 - 6.0 * f * f + 3.0 * f * f * f) * at(k + 1)
        + (4.0 - 6.0 * g * g + 3.0 * g * g * g) * at(k + 2)
        + f * f * f * at(k + 3))
        / 4.0;
    // (what is left of the values between them is half as large: up again, 1 at the most)
    y - y * y * y * 4.0 / 27.0
}

/// A person who is this character: all that changes from frame to frame.
pub struct CharacterState {
    pose: Pose,
    /// The type's rig with the gait of the moment in it.
    rig: Rig,
    going: gait::Going,
    life: life::Life,
    rng: Rng,
    time: f64,
    /// Every joint in the person's frame, and the matrices of the mesh.
    joints: Vec<Xf>,
    matrices: Vec<Affine3A>,
    posed: Option<Posed>,
    limbs: solve::Limbs,
    fingers: hands::Fingers,
    rest: rest::AtRest,
    mover: chain::Mover,
    tail: tail::Tail,
    dangle: dangle::Dangle,
    player: clips::Player,
    face: face::Display,
    /// How far the cape is folded away (0 … 1).
    fold: f32,
    skin: skin::Skin,
}

impl CharacterState {
    pub fn new(ch: &Character, seed: u32) -> CharacterState {
        let joints: Vec<Xf> = ch
            .joints
            .iter()
            .map(|j| Xf {
                p: j.rest,
                ..Xf::REST
            })
            .collect();
        let mut pose = Pose::new(seed);
        // (her own way of moving, not a random passer-by's)
        pose.style = ch.tuning.style;
        pose.pace = 1.0;
        (pose.idle_from, pose.idle_to) = (Idle::Hang, Idle::Hang);
        let mut rng = Rng::new(seed);
        CharacterState {
            pose,
            rig: ch.rig.clone(),
            going: gait::Going::new(ch),
            life: life::Life::new(ch, &mut rng),
            time: 0.0,
            matrices: vec![Affine3A::IDENTITY; joints.len()],
            posed: None,
            limbs: solve::Limbs::new(ch, &mut rng),
            fingers: hands::Fingers::default(),
            rest: rest::AtRest::new(ch, &mut rng),
            mover: chain::Mover::default(),
            tail: tail::Tail::new(ch, &mut rng),
            dangle: dangle::Dangle::new(ch),
            player: clips::Player::new(ch, &mut rng),
            face: face::Display::new(ch, seed),
            fold: 0.0,
            skin: skin::Skin::new(ch),
            joints,
            rng,
        }
    }

    /// Move on by `dt` seconds.
    pub fn advance(&mut self, ch: &Character, input: &CharacterInput, dt: f32) {
        let dt = if dt.is_finite() { dt.max(0.0) } else { 0.0 };
        let input = &sane(input);
        if self.joints.len() != ch.joints.len()
            || !input.pose.origin.is_finite()
            || !input.pose.heading.is_finite()
        {
            return;
        }
        // (a hitch of the game is not a second of falling: what the poses take, everything takes)
        let step = dt.min(0.25);
        self.time += step as f64;
        // she has no phone to look at, and stands in ways of her own
        (self.pose.idle_from, self.pose.idle_to) = (Idle::Hang, Idle::Hang);
        let key = self
            .going
            .advance(ch, input.gait, self.pose.speed, &mut self.rig, step);
        // (she looks with her eyes, and the head comes after them)
        let looks = self.face.lead(input, &self.rig, &mut self.pose);
        self.pose.advance(&self.rig, &looks.pose, step);
        // (the balance of a pose swings itself up over several frames of a quarter of a second)
        self.pose.lean = self.pose.lean.clamp(Vec2::splat(-7.0), Vec2::splat(7.0));
        self.pose.lean_v = self
            .pose
            .lean_v
            .clamp(Vec2::splat(-60.0), Vec2::splat(60.0));
        self.life.stand(
            ch,
            &mut self.pose,
            &self.rig,
            &mut self.rng,
            self.time,
            step,
        );
        let mut posed = self.pose.bones(&self.rig);
        if !posed.ok {
            // (the pose has started over; so do the ways of hers it would have lost)
            self.pose.style = ch.tuning.style;
            self.pose.pace = 1.0;
            return;
        }
        let seated = smoothstep(0.0, 1.0, self.pose.sit_amount());
        self.player
            .advance(ch, &self.pose, input, &mut self.rng, step);
        let clip = self.player.sample(ch);
        let mut car = self.going.carriage(ch, &self.rig, key, &self.pose);
        car.held = self.limbs.held();
        self.life.advance(
            ch,
            &self.pose,
            input,
            self.face.head(),
            self.face.fright(),
            &mut self.rng,
            self.time,
            step,
        );
        let may = rest::May {
            lap: self.pose.sit >= 1.0 && self.pose.grip <= 0.0 && self.pose.reach <= 0.0,
            wheel: self.pose.grip >= 1.0
                && input.bus == Bus::Standing
                && input.grip_open == [0.0; 2],
            legs: self.limbs.legs_are_free(&self.pose)
                && input.accel.truncate().length() < 1.6
                && input.shock < 0.2,
        };
        self.fingers
            .advance(ch, may.wheel, may.lap, &mut self.rng, step);
        if self.pose.sit <= 0.0 {
            self.rest.up();
        }
        self.rest.advance(
            ch,
            may,
            self.limbs.tips_stand(),
            &mut self.fingers,
            &mut self.rng,
            self.pose.breath,
            self.time,
            step,
        );
        self.mover.advance(&input.pose, dt);
        let was: Vec<Xf> = if self.mover.first() {
            Vec::new()
        } else {
            self.joints.clone()
        };
        self.limbs.mind(ch, &self.joints, may.lap);
        self.limbs.solve(
            ch,
            &self.pose,
            &mut posed,
            &car,
            &self.life.now,
            input,
            &clip,
            &self.rest.now,
            &mut self.fingers,
            &mut self.joints,
            &mut self.rng,
            self.time,
            step,
        );
        let was = if was.is_empty() {
            self.joints.clone()
        } else {
            was
        };
        if self.pose.sit >= 1.0 {
            // (she gets up over her feet where they are, and steps from there)
            self.pose
                .stand_at(&input.pose, self.limbs.under_her(posed.ankle));
        }
        let fold_to = if self.pose.sit_amount() > 0.0 {
            smoothstep(0.0, 0.45, self.pose.sit_amount())
        } else {
            0.0
        };
        self.fold = fold_to;
        let cross = self.pose.sit > 0.5 && self.face.feels() == "annoyed";
        self.tail.feel(
            ch,
            input,
            &clip,
            (self.face.fright(), cross),
            self.pose.sit > 0.5,
            &mut self.rng,
            step,
        );
        self.tail.advance(
            ch,
            &self.pose,
            &car,
            input,
            &clip,
            &self.mover,
            &was,
            &mut self.joints,
            &mut self.rng,
            self.time,
            step,
        );
        self.dangle
            .advance(ch, input, &self.mover, &was, &mut self.joints, self.fold);
        let about = face::About {
            gesture: self.player.playing_without_face(ch),
            head: self.pose.head,
            eyes: self.eyes(ch).0,
            effort: self.life.effort,
            walking: self.pose.walk > 0.4,
            running: self.pose.walk * smoothstep(2.4, 3.2, self.pose.speed) > 0.5,
            idle: self.life.idle,
        };
        self.face.advance(ch, input, &clip, &about, step);
        self.finish(ch, seated);
        self.posed = Some(posed);
    }

    /// Let everything come to rest in the pose `input` asks for: for the first frame of somebody
    /// who already sits, and after moving her to another seat.
    pub fn settle(&mut self, ch: &Character, input: &CharacterInput) {
        let quiet = CharacterInput {
            gestures: false,
            ..*input
        };
        for _ in 0..75 {
            self.advance(ch, &quiet, 1.0 / 30.0);
        }
    }

    /// The matrices of the mesh from the joints; a joint that came out as no number keeps the
    /// matrix it had.
    fn finish(&mut self, ch: &Character, seated: f32) {
        let b = &ch.body;
        if let (Some(needle), Some(can)) = (b.needle, b.canister) {
            // drawn into the canister on a seat, where it would prick somebody
            let along = (ch.end(can) - ch.joints[can].rest).normalize_or(Vec3::NEG_Y);
            let c = self.joints[can];
            let at = c.point(
                ch.joints[needle].rest
                    - ch.joints[can].rest
                    - along * ch.tuning.retract_seated * seated,
            );
            self.joints[needle] = Xf { r: c.r, p: at };
        }
        for (k, j) in ch.joints.iter().enumerate() {
            let x = self.joints[k];
            if x.is_finite() {
                self.matrices[k] = Affine3A::from_rotation_translation(x.r, x.p - x.r * j.rest);
            } else {
                self.joints[k] = Xf {
                    r: Quat::IDENTITY,
                    p: j.rest,
                };
            }
        }
    }

    /// The expressions of the display and mesh `k` deformed: positions and normals in the
    /// person's frame, vertex for vertex as [`HumanMesh::data`] has them.
    pub fn skin(
        &mut self,
        ch: &Character,
        k: usize,
        out_pos: &mut Vec<Vec3>,
        out_nrm: &mut Vec<Vec3>,
    ) {
        let anchor = self
            .joints
            .get(ch.body.chest)
            .map(|c| c.point(Vec3::new(0.0, 0.0, 0.12)))
            .unwrap_or(Vec3::ZERO);
        self.skin.run(
            ch,
            k,
            &self.matrices,
            self.face.weights(),
            (self.fold, anchor),
            out_pos,
            out_nrm,
        );
    }

    /// The pose under it all: footfalls ([`Pose::landed`]), sitting down, what is planted.
    pub fn pose(&self) -> &Pose {
        &self.pose
    }

    /// Where in the stride she is: 0 as the left tip lands, a half as the right one does.
    pub fn stride(&self) -> f32 {
        self.pose.phase
    }

    /// The body as an ordinary figure's: joint places and the bones by slot, with the arms and
    /// legs where she really has them. `None` before the first [`Self::advance`].
    pub fn posed(&self) -> Option<&Posed> {
        self.posed.as_ref()
    }

    /// Place and rotation of a joint in the person's frame.
    pub fn joint(&self, k: usize) -> Option<(Vec3, Quat)> {
        self.joints.get(k).map(|x| (x.p, x.r))
    }

    /// Between the eyes, and the head's rotation: for a camera in her head.
    pub fn eyes(&self, ch: &Character) -> (Vec3, Quat) {
        let h = &self.joints[ch.body.head];
        (h.point(Vec3::new(0.0, 0.13, 0.15)), h.r)
    }

    /// The mood on her face, by its name in `character.json` (for tools).
    pub fn feels(&self) -> String {
        self.face.feels()
    }

    /// Make a gesture now (any of the file's, whatever its place), ending the one under way.
    /// `false` when there is none of that name.
    pub fn play(&mut self, ch: &Character, name: &str) -> bool {
        self.player.play(ch, name)
    }

    /// The gesture under way.
    pub fn playing<'a>(&self, ch: &'a Character) -> Option<&'a str> {
        self.player
            .playing()
            .and_then(|k| ch.clips.get(k))
            .map(|c| c.name.as_str())
    }

    /// How far a gesture has taken each hand (left, right) off the wheel (0 … 1): such a hand
    /// turns nothing and is not to be corrected onto the rim.
    pub fn hand_off(&self) -> [f32; 2] {
        self.limbs.hand_off
    }
}

/// The input with everything that is no number left out.
fn sane<'a>(i: &CharacterInput<'a>) -> CharacterInput<'a> {
    let f = |v: f32, lo: f32, hi: f32| {
        if v.is_finite() {
            v.clamp(lo, hi)
        } else {
            0.0f32.clamp(lo, hi)
        }
    };
    let mut o = *i;
    // (faster than anything goes, and no longer a number once it is squared)
    if !o.pose.velocity.is_finite() || o.pose.velocity.abs().max_element() > 1e6 {
        o.pose.velocity = DVec2::ZERO;
    }
    o.pose.seat = o.pose.seat.filter(|v| v.is_finite());
    o.pose.grips = o.pose.grips.filter(|g| g.iter().all(|v| v.is_finite()));
    o.pose.grip_frames = o
        .pose
        .grip_frames
        .filter(|g| g.iter().all(|(a, b)| a.is_finite() && b.is_finite()));
    o.pose.grip_lean = f(o.pose.grip_lean, -30.0, 60.0);
    o.grip_bar = f(o.grip_bar, 0.004, 0.08);
    o.grip_open = o.grip_open.map(|v| f(v, 0.0, 1.0));
    o.elbow_swivel = o.elbow_swivel.map(|v| f(v, -120.0, 120.0));
    o.knee_spread = o
        .knee_spread
        .filter(|v| v.is_finite())
        .map(|v| v.clamp(-10.0, 50.0));
    o.feet = o.feet.filter(|g| g.iter().all(|v| v.is_finite()));
    o.accel = if o.accel.is_finite() {
        o.accel.clamp_length_max(12.0)
    } else {
        Vec3::ZERO
    };
    if !o.pose.sway.is_finite() || o.pose.sway == Vec2::ZERO {
        o.pose.sway = o.accel.truncate();
    }
    o.shock = f(o.shock, 0.0, 1.0);
    o.face.talking = o.face.talking.filter(|v| v.is_finite());
    o.pose.look = o.pose.look.filter(|v| v.is_finite());
    o.person = o.person.filter(|v| v.is_finite());
    o.viewer = o.viewer.filter(|v| v.is_finite());
    o.mirrors = o.mirrors.map(|m| m.filter(|v| v.is_finite()));
    o.coil_stir = o
        .coil_stir
        .filter(|v| v.is_finite())
        .map(|v| v.clamp(0.0, 2.0));
    o.bus_turn = f(o.bus_turn, -90.0, 90.0);
    o.crouch = f(o.crouch, 0.0, 0.6);
    o
}
