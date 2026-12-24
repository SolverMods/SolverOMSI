//! How she walks and runs, all of it numbers of `character.json` (`gaits`): a gait is a few key
//! points, each with the speed it belongs to, and what she does at any other speed lies between
//! the two next to it. There may be several gaits (`gait_preset` names the usual one,
//! [`CharacterInput::gait`] another at any time); a number a key point does not give is the one
//! [`DEFAULT`] has at that speed.
//!
//! Where the feet go is [`Pose`]'s business and stays it: it is told step length, stance, track
//! and lift ([`Gait`]), plants a foot and leaves it where it is. What the body does over the
//! feet is made here. It swings in plain waves of the stride, each with a size and a place of
//! its own, their time bent by `accent` so that she holds a pose and snaps to the next; and it
//! rides as high as the leg it stands on is long with its knee bent as far as asked.

use super::tuning::Json;
use super::*;

/// A key point's numbers with what they mean, and their mixing and reading.
macro_rules! key {
    ($($(#[$doc:meta])* $name:ident,)*) => {
        /// A gait at one speed. Lengths in metres, angles in degrees. Every `…_at` is how much
        /// later in the stride than at its natural place something is at its most (as a share of
        /// the stride, which is two steps: 0.5 is a whole step later).
        #[derive(Debug, Clone, Copy, PartialEq)]
        pub struct GaitKey { $($(#[$doc])* pub $name: f32,)* }

        impl GaitKey {
            fn towards(&self, o: &GaitKey, f: f32) -> GaitKey {
                GaitKey { $($name: self.$name + (o.$name - self.$name) * f,)* }
            }

            fn read(j: &Json, at: &str, d: &GaitKey) -> GaitKey {
                GaitKey { $($name: j.num(&format!("{at}/{}", stringify!($name)), d.$name).clamp(-400.0, 400.0),)* }
            }

            /// The names a key point may give.
            #[cfg(test)]
            pub(super) const NAMES: &'static [&'static str] = &[$(stringify!($name)),*];
        }
    };
}

key! {
    /// The speed this belongs to (m/s).
    speed,
    /// Length of a step; so many a second as the speed takes (`max_cadence` at the most).
    step,
    /// Share of the stride a tip is on the floor: over 0.5 a walk, under it a run.
    stance,
    /// How far out from the middle each tip is put down: 0 both on a line, less crosses over.
    track,
    /// Share of a stance's way that lies in front of the hips.
    ahead,
    /// How far the tips point outwards.
    turn_out,
    /// How high a tip comes up, and how far out it swings on its way (less than 0: inwards).
    lift,
    swing_out,
    /// Pitch of the tip, up positive: against the shin in the air, landing, pushing off.
    swing_pitch,
    land_pitch,
    push_pitch,
    /// How much of its way a tip makes in the middle of its time (0 evenly … 1 it snaps over).
    snap,
    /// The knee's bend: as the tip lands (at least), under the body, and in the air (at least).
    knee_contact,
    knee_mid,
    knee_swing,
    /// How far the knees point outwards.
    knee_out,
    /// The pelvis over the leg that carries (m to each side); most in the middle of a step.
    sway,
    sway_at,
    /// The hip over the leg in the air dropping; most in the middle of a step.
    roll,
    roll_at,
    /// The hip of the leg in front leading; most as the tip lands.
    yaw,
    yaw_at,
    /// The pelvis tilted forward, and how far in front of the standing place it is carried.
    tilt,
    forward,
    /// Up and down, half the way of it; lowest as a tip lands.
    bob,
    bob_at,
    /// How much the body holds a pose and snaps to the next: 0 a plain wave … 1 it stops there;
    /// and where in a step it holds (0 as a tip lands).
    accent,
    accent_at,
    /// The trunk's forward lean in all, and its nod twice a stride (most as a tip lands).
    lean,
    nod,
    nod_at,
    /// The shoulders against the hips, seen from outside; and how far they roll with the hips.
    chest_yaw,
    chest_at,
    chest_roll,
    /// How still the head is held over the moving trunk (1: quite), and how high the chin.
    head_level,
    head_up,
    /// The upper arm's way forward and back from hanging straight; both back for arms that
    /// trail. Most as the tip of the other side lands.
    arm_fwd,
    arm_back,
    arm_at,
    /// Out from the body; the forearm inwards; how much the arms go by the trunk's lean (1)
    /// rather than by the vertical (0).
    arm_out,
    arm_in,
    arm_with_trunk,
    /// The elbow's bend, how much more and less of it with the swing, and how late that is.
    elbow,
    elbow_swing,
    elbow_at,
    /// How much one of the arms is held bent, its hand at the waist, while the other swings; now
    /// and then they change (`arms/change_every`).
    arm_held,
    /// The hand's bend to the palm, its trailing behind the swing, and how much of a fist it is.
    wrist,
    wrist_swing,
    fist,
    /// The shoulder girdle going forward and back with the arm.
    shoulder,
    /// The tail's shape between `tail/walk` (0) and `tail/run` (1), lifted at its root and
    /// curled up at its end by so much more.
    tail_run,
    tail_lift,
    tail_curl,
    /// Its swing against the hips to each side at the tip, and up and down twice a stride.
    tail_side,
    tail_side_at,
    tail_bob,
    tail_bob_at,
}

/// What a file does not say (`character/spec/GAIT.md` of the sources is where it comes from): a
/// gliding walk on two pegs, the shins kicked up behind, and a low run with the arms trailing.
pub(super) const DEFAULT: [(&str, GaitKey); 3] = [("walk", WALK), ("brisk", BRISK), ("run", RUN)];

const WALK: GaitKey = GaitKey {
    speed: 1.4,
    step: 0.64,
    stance: 0.56,
    track: 0.055,
    ahead: 0.52,
    turn_out: 3.0,
    lift: 0.13,
    swing_out: 0.03,
    swing_pitch: 0.0,
    land_pitch: 0.0,
    push_pitch: 0.0,
    snap: 0.15,
    knee_contact: 7.0,
    knee_mid: 21.0,
    knee_swing: 62.0,
    knee_out: 0.0,
    sway: 0.036,
    sway_at: 0.04,
    roll: 8.0,
    roll_at: 0.05,
    yaw: 8.5,
    yaw_at: 0.0,
    tilt: 3.0,
    forward: 0.02,
    bob: 0.02,
    bob_at: 0.03,
    accent: 0.1,
    accent_at: 0.5,
    lean: 3.0,
    nod: 0.8,
    nod_at: 0.05,
    chest_yaw: 7.0,
    chest_at: 0.03,
    chest_roll: 0.5,
    head_level: 0.95,
    head_up: 6.0,
    arm_fwd: 20.0,
    arm_back: 22.0,
    arm_at: 0.03,
    arm_out: 17.0,
    arm_in: 5.0,
    arm_with_trunk: 0.2,
    elbow: 20.0,
    elbow_swing: 9.0,
    elbow_at: 0.07,
    arm_held: 0.0,
    wrist: 9.0,
    wrist_swing: 8.0,
    fist: 0.12,
    shoulder: 4.0,
    tail_run: 0.0,
    tail_lift: 0.0,
    tail_curl: 0.0,
    tail_side: 16.0,
    tail_side_at: 0.27,
    tail_bob: 8.0,
    tail_bob_at: -0.05,
};

const BRISK: GaitKey = GaitKey {
    speed: 2.0,
    step: 0.76,
    stance: 0.52,
    track: 0.05,
    lift: 0.17,
    knee_contact: 9.0,
    knee_mid: 30.0,
    knee_swing: 72.0,
    sway: 0.032,
    yaw: 10.0,
    tilt: 5.0,
    bob: 0.024,
    bob_at: 0.035,
    accent: 0.08,
    lean: 7.0,
    nod: 1.0,
    chest_yaw: 8.0,
    head_up: 7.0,
    arm_back: 28.0,
    arm_out: 19.0,
    arm_with_trunk: 0.25,
    elbow: 24.0,
    fist: 0.15,
    tail_run: 0.25,
    tail_side: 15.0,
    tail_bob: 5.0,
    tail_bob_at: -0.08,
    ..WALK
};

const RUN: GaitKey = GaitKey {
    speed: 3.8,
    step: 1.13,
    stance: 0.28,
    track: 0.04,
    ahead: 0.5,
    lift: 0.34,
    swing_out: 0.02,
    snap: 0.1,
    knee_contact: 24.0,
    knee_mid: 46.0,
    knee_swing: 100.0,
    sway: 0.022,
    roll: 6.0,
    roll_at: 0.02,
    yaw: 10.0,
    tilt: 12.0,
    bob: 0.03,
    bob_at: 0.14,
    accent_at: 0.0,
    lean: 20.0,
    nod: 3.0,
    chest_yaw: 6.0,
    chest_at: 0.02,
    head_level: 0.9,
    head_up: 8.0,
    arm_fwd: -40.0,
    arm_back: 60.0,
    arm_at: 0.0,
    arm_out: 22.0,
    arm_in: 0.0,
    arm_with_trunk: 1.0,
    elbow: 16.0,
    elbow_swing: 6.0,
    wrist: 12.0,
    wrist_swing: 6.0,
    fist: 0.1,
    shoulder: 2.0,
    tail_run: 1.0,
    tail_side: 15.0,
    tail_bob: 3.0,
    tail_bob_at: 0.15,
    ..WALK
};

/// What lies between key points in order of their speed; before the first and after the last it
/// is theirs.
fn between(keys: &[GaitKey], speed: f32) -> GaitKey {
    let n = keys.partition_point(|k| k.speed <= speed);
    match (n.checked_sub(1).map(|k| &keys[k]), keys.get(n)) {
        (Some(a), Some(b)) => a.towards(b, (speed - a.speed) / (b.speed - a.speed).max(1e-3)),
        (Some(k), None) | (None, Some(k)) => *k,
        (None, None) => WALK,
    }
}

/// A gait with its name.
#[derive(Debug, Clone, PartialEq)]
pub struct GaitPreset {
    pub name: String,
    /// By rising speed; never empty.
    pub keys: Vec<GaitKey>,
    /// How often she stands which way with this gait, in place of `stances/weights`.
    pub stances: Option<[f32; 5]>,
}

/// The gaits of a file; there always is one.
pub(super) fn read(j: &Json) -> Vec<GaitPreset> {
    let defaults = DEFAULT.map(|k| k.1);
    let mut out = Vec::new();
    for (name, keys) in
        j.0.get("gaits")
            .and_then(serde_json::Value::as_object)
            .into_iter()
            .flatten()
    {
        let Some(keys) = keys.as_object() else {
            continue;
        };
        // (a name may have in it what a path is made of)
        let plain = |s: &str| s.replace('~', "~0").replace('/', "~1");
        let mut list: Vec<GaitKey> = Vec::new();
        for (key, _) in keys
            .iter()
            .filter(|(k, v)| v.is_object() && !k.starts_with('_'))
        {
            let at = format!("/gaits/{}/{}", plain(name), plain(key));
            // (a key point called as one of ours is at its speed unless it says another)
            let ours = DEFAULT
                .iter()
                .find(|k| k.0 == key)
                .map(|k| k.1.speed)
                .unwrap_or(-1.0);
            let speed = j.num(&format!("{at}/speed"), ours);
            if speed < 0.0 {
                log::warn!("gait {name}: {key} does not say its speed, left out");
                continue;
            }
            let speed = speed.clamp(0.2, 12.0);
            let k = GaitKey {
                speed,
                ..GaitKey::read(j, &at, &between(&defaults, speed))
            };
            list.push(k.sane());
        }
        list.sort_by(|a, b| a.speed.total_cmp(&b.speed));
        list.dedup_by(|b, a| b.speed - a.speed < 0.02);
        if !list.is_empty() {
            let own = keys.get("stances").is_some_and(serde_json::Value::is_array);
            let stances = own.then(|| {
                j.nums(&format!("/gaits/{}/stances", plain(name)), [0.0; 5])
                    .map(|v| v.max(0.0))
            });
            out.push(GaitPreset {
                name: name.clone(),
                keys: list,
                stances,
            });
        }
    }
    if out.is_empty() {
        out.push(GaitPreset {
            name: "default".into(),
            keys: defaults.to_vec(),
            stances: None,
        });
    }
    out
}

impl GaitKey {
    /// This with the arms of another.
    fn with_arms_of(self, o: &GaitKey) -> GaitKey {
        GaitKey {
            arm_fwd: o.arm_fwd,
            arm_back: o.arm_back,
            arm_at: o.arm_at,
            arm_out: o.arm_out,
            arm_in: o.arm_in,
            arm_with_trunk: o.arm_with_trunk,
            elbow: o.elbow,
            elbow_swing: o.elbow_swing,
            elbow_at: o.elbow_at,
            wrist: o.wrist,
            wrist_swing: o.wrist_swing,
            fist: o.fist,
            shoulder: o.shoulder,
            ..self
        }
    }

    /// Within what legs can do at all.
    fn sane(self) -> GaitKey {
        GaitKey {
            step: self.step.clamp(0.1, 2.0),
            stance: self.stance.clamp(0.15, 0.8),
            track: self.track.clamp(-0.15, 0.4),
            ahead: self.ahead.clamp(0.1, 0.9),
            lift: self.lift.clamp(0.0, 0.7),
            swing_out: self.swing_out.clamp(-0.3, 0.3),
            snap: self.snap.clamp(0.0, 1.0),
            knee_contact: self.knee_contact.clamp(0.0, 90.0),
            knee_mid: self.knee_mid.clamp(0.0, 100.0),
            knee_swing: self.knee_swing.clamp(0.0, 140.0),
            sway: self.sway.clamp(-0.2, 0.2),
            forward: self.forward.clamp(-0.2, 0.2),
            bob: self.bob.clamp(0.0, 0.15),
            accent: self.accent.clamp(0.0, 1.0),
            head_level: self.head_level.clamp(0.0, 1.0),
            arm_with_trunk: self.arm_with_trunk.clamp(0.0, 1.0),
            fist: self.fist.clamp(0.0, 1.0),
            arm_held: self.arm_held.clamp(0.0, 1.0),
            tail_run: self.tail_run.clamp(0.0, 1.0),
            ..self
        }
    }

    /// A stride's wave: 1 at `at` (a share of the stride, from the left tip's landing).
    fn wave(&self, phase: f32, at: f32) -> f32 {
        ((phase - at) * TAU).cos()
    }

    /// The time of the body: that of the feet, dwelling where the pose is held.
    fn held(&self, phase: f32) -> f32 {
        let two = 2.0 * TAU;
        phase - self.accent * (two * (phase - self.accent_at * 0.5)).sin() / two
    }
}

/// How much later in the stride the end of the tail swings than its root.
const TAIL_LATE: f32 = 0.1;

/// How the body is carried at a moment: seen from the person's frame, in degrees and metres.
#[derive(Debug, Clone, Copy)]
pub(super) struct Carriage {
    pub key: GaitKey,
    /// How much of a walk it is (0 standing … 1), and how much of the first key point's size
    /// everything has at a stroll.
    pub walk: f32,
    size: f32,
    /// The stride as the body has it.
    phase: f32,
    /// How fast it goes round (radians/s).
    pub rate: f32,
    /// What the pelvis goes up and down by besides the bob for the legs to reach, and when it is
    /// down.
    dips: (f32, f32),
    /// The pelvis: moved by, and turned (yaw, roll, tilt).
    pub shift: Vec3,
    pub hips: Vec3,
    /// The chest (yaw, roll, lean).
    pub chest: Vec3,
    /// Share of the stride a tip is on the floor, and how long it is in the air (s).
    stance: f32,
    pub air: f32,
    /// How often she stands which way.
    pub stances: [f32; 5],
    /// Which arm is held at the waist: -1 the left … 1 the right.
    pub held: f32,
}

/// Yaw (clockwise from above), roll (the right side down) and lean (forward) as one rotation.
pub(super) fn turned(v: Vec3) -> Quat {
    let r = v * (PI / 180.0);
    Quat::from_rotation_z(-r.x) * Quat::from_rotation_y(r.y) * Quat::from_rotation_x(-r.z)
}

impl Carriage {
    fn new(
        rig: &Rig,
        key: GaitKey,
        speed: f32,
        slow: f32,
        stances: [f32; 5],
        pose: &Pose,
    ) -> Carriage {
        let walk = pose.walk;
        let stride = (pose.phase + pose.slip).rem_euclid(1.0);
        let phase = key.held(stride);
        // (a stroll is the same walk made smaller)
        let size = ((speed - 0.12) / (slow - 0.12).max(0.1)).clamp(0.0, 1.0);
        let on = size * walk;
        let swing = |at: f32| key.wave(phase, 0.25 + at);
        let hips = Vec3::new(
            key.yaw * key.wave(phase, key.yaw_at) * on,
            key.roll * swing(key.roll_at) * on,
            key.tilt * walk,
        );
        let chest = Vec3::new(
            -key.chest_yaw * key.wave(phase, key.chest_at) * on,
            key.chest_roll * swing(key.roll_at) * on,
            key.lean * walk + key.nod * (2.0 * TAU * (phase - key.nod_at)).cos() * on,
        );
        // --- how high the pelvis rides: the leg under the body is bent by `knee_mid`, and the
        // wave goes up and down from there
        let (thigh, shin) = (rig.thigh, rig.shin);
        let long = |bend: f32| {
            (thigh * thigh + shin * shin + 2.0 * thigh * shin * bend.to_radians().cos())
                .max(0.0)
                .sqrt()
        };
        let stance = rig.gait.map_or(key.stance, |g| g.stance);
        let stride = 2.0
            * rig
                .gait
                .map_or(key.step, |g| (speed / rig.cadence(speed)).min(g.step * 1.6));
        let floor = rig.sole + rig.ankle_h;
        let wave = |p: f32| -key.bob * size * (2.0 * TAU * (p - key.bob_at)).cos();
        // the left hip joint at a moment, seen from the middle of the pelvis: how much higher it
        // is by the roll (the side of the leg in the air drops, the one that carries rises: the
        // pelvis has to ride lower by that), further out over its tip by the sway, in front by
        // the yaw
        let half = rig.hip[1].x.abs();
        let higher = |p: f32| {
            half * (key.roll * size * key.wave(p, 0.25 + key.roll_at))
                .to_radians()
                .sin()
        };
        let aside = |p: f32| half + key.sway * size * key.wave(p, 0.25 + key.sway_at) - key.track;
        let before = |p: f32| {
            half * (key.yaw * size * key.wave(p, key.yaw_at))
                .to_radians()
                .sin()
        };
        let bent = long(key.knee_mid * (0.4 + 0.6 * size));
        let under = key.held(key.ahead * stance);
        let mid = floor + (bent * bent - aside(under) * aside(under)).max(0.0).sqrt()
            - higher(under)
            - wave(under)
            - rig.hip[1].z;
        // (as it lands the leg reaches out to the front, as it leaves to the back: the pelvis
        // comes down to both in time, lowest half way between the one and the other)
        let over = |at: f32, bend: f32, mid: f32| {
            let (p, leg) = (key.held(at), long(bend));
            let reach = (key.ahead * stance - at) * stride - key.forward - before(p);
            let most = floor
                + (leg * leg - reach * reach - aside(p) * aside(p))
                    .max(0.0)
                    .sqrt()
                - higher(p)
                - rig.hip[1].z;
            mid + wave(p) - most
        };
        // (running she rides lower for the one behind her, and is up in the air before the other)
        let flies = smoothstep(0.5, 0.42, stance);
        let straight = 6.0f32.min(key.knee_contact);
        let mid = mid - over(stance, straight, mid).clamp(0.0, 0.1) * 0.5 * flies;
        let at = (stance - 0.5).max(0.0);
        let bell =
            |p: f32| (0.5 + 0.5 * (2.0 * TAU * (p - at * 0.8)).cos()).powf(1.0 + 2.0 * flies);
        let deep = |need: f32, p: f32| need / bell(p).max(0.4);
        let most = deep(over(0.0, key.knee_contact, mid), 0.0)
            .max(deep(over(stance, straight, mid) * (1.0 - flies), at))
            .clamp(0.0, 0.2);
        let dip = most * bell(stride);
        let up = (mid + wave(phase) - dip).clamp(-0.45, 0.02);
        let shift = Vec3::new(
            -key.sway * swing(key.sway_at) * on,
            key.forward * walk,
            up * walk,
        );
        let air = (1.0 - stance) * 2.0 / rig.cadence(speed).max(0.2);
        let rate = rig.cadence(speed) * 0.5 * TAU;
        Carriage {
            key,
            walk,
            size,
            phase,
            rate,
            dips: (most * 0.5, at * 0.8),
            shift,
            hips,
            chest,
            stance,
            air,
            stances,
            held: 0.0,
        }
    }

    /// The arm of a side: swing forward and the elbow's bend (degrees).
    pub fn arm(&self, side: usize) -> (f32, f32) {
        let k = &self.key;
        // (against the legs: the left arm is in front as the right tip lands)
        let at = if side == 0 { 0.5 } else { 0.0 };
        let (mid, far) = (
            (k.arm_fwd - k.arm_back) * 0.5,
            (k.arm_fwd + k.arm_back) * 0.5,
        );
        let bend =
            k.elbow + k.elbow_swing * self.size * k.wave(self.phase, at + k.arm_at + k.elbow_at);
        (
            mid + far * self.size * k.wave(self.phase, at + k.arm_at),
            bend,
        )
    }

    /// The hand's bend to the palm, trailing behind the arm.
    pub fn wrist(&self, side: usize) -> f32 {
        let at = if side == 0 { 0.5 } else { 0.0 } + self.key.arm_at;
        self.key.wrist + self.key.wrist_swing * self.size * self.key.wave(self.phase, at + 0.41)
    }

    /// How far the shoulder of a side goes forward.
    pub fn shoulder(&self, side: usize) -> f32 {
        let at = if side == 0 { 0.5 } else { 0.0 } + self.key.arm_at;
        self.key.shoulder * self.size * self.key.wave(self.phase, at)
    }

    /// The tail's swing with the steps at `s` of its length, `on` later in the stride than now:
    /// how far it leans to the side, right positive, and how much further up it rises (degrees).
    pub fn tail(&self, s: f32, on: f32) -> (f32, f32) {
        let k = &self.key;
        let p = self.phase + on - TAIL_LATE * (s - 0.75);
        let size = self.size * self.walk;
        (
            k.tail_side * s.powf(0.8) * k.wave(p, 0.25 + k.tail_side_at) * size,
            k.tail_bob * s * (2.0 * TAU * (p - 0.125 - k.tail_bob_at)).cos() * size,
        )
    }

    /// The lean the hips give a piece of it that rises by `up` degrees: it goes with their yaw,
    /// and by `share` with their roll.
    pub fn tail_with_hips(&self, up: f32, share: f32) -> f32 {
        let (s, c) = up.to_radians().sin_cos();
        self.hips.y * s * share - self.hips.x * c
    }

    /// How fast the hips turn with the steps (radians/s, about the axes).
    pub fn hips_spin(&self) -> Vec3 {
        let k = &self.key;
        let quick = |at: f32| -((self.phase - at) * TAU).sin() * self.rate * self.size * self.walk;
        Vec3::new(
            0.0,
            k.roll.to_radians() * quick(0.25 + k.roll_at),
            -k.yaw.to_radians() * quick(k.yaw_at),
        )
    }

    /// Where the root of the tail is as the hips swing it to and fro, `on` later than now (m).
    pub fn tail_root(&self, on: f32) -> Vec3 {
        let k = &self.key;
        let (p, size) = (self.phase + on, self.size * self.walk);
        let side =
            -k.sway * k.wave(p, 0.25 + k.sway_at) - 0.1 * k.yaw.to_radians() * k.wave(p, k.yaw_at);
        let down = |far: f32, at: f32| -far * (2.0 * TAU * (p - at)).cos();
        Vec3::new(
            side,
            0.0,
            down(k.bob, k.bob_at) + down(self.dips.0, self.dips.1),
        ) * size
    }

    /// What a leg in the air does besides: the ankle moved outwards by this, and no higher than
    /// this over the hip's (m, negative) for the knee to bend as asked.
    pub fn swing(&self, rig: &Rig, side: usize, t: f32, flat: f32) -> (f32, f32) {
        let bell = tip_rise(t, peel_time(self.stance));
        let bend = (self.key.knee_swing * self.size * bell).to_radians();
        let aside = SIDE[side] * self.key.swing_out * bell * self.size;
        if bend < 0.02 {
            return (aside, -9.0);
        }
        let d2 =
            rig.thigh * rig.thigh + rig.shin * rig.shin + 2.0 * rig.thigh * rig.shin * bend.cos();
        (aside, -(d2 - (flat * flat).min(d2 * 0.7)).max(0.0).sqrt())
    }
}

/// The gait she goes at: which, and on her way from one to another.
#[derive(Debug, Clone)]
pub(super) struct Going {
    from: usize,
    to: usize,
    mix: f32,
    /// The speed her arms swing for: they go over into another way of swinging more slowly than
    /// the legs. In a jump at a run, her legs hanging for a third of a second, the arms fell from
    /// trailing to a stroll's and were thrown back again, the hands 17 cm in a frame.
    arms: f32,
}

impl Going {
    pub fn new(ch: &Character) -> Going {
        let k = ch.usual_gait();
        Going {
            from: k,
            to: k,
            mix: 1.0,
            arms: 0.0,
        }
    }

    /// Her numbers at the speed she goes, put into `rig` for the feet to go by.
    pub fn advance(
        &mut self,
        ch: &Character,
        wanted: Option<&str>,
        speed: f32,
        rig: &mut Rig,
        dt: f32,
    ) -> GaitKey {
        let t = &ch.tuning;
        let to = wanted
            .and_then(|n| t.gaits.iter().position(|g| g.name == n))
            .unwrap_or(ch.usual_gait());
        if to != self.to && self.mix >= 1.0 {
            (self.from, self.to, self.mix) = (self.to, to, 0.0);
        }
        self.mix = approach(self.mix, 1.0, dt / 0.8);
        self.arms += (speed - self.arms) * ease_k(dt, 0.22);
        let at = |k: usize| {
            t.gaits
                .get(k)
                .map(|g| between(&g.keys, speed).with_arms_of(&between(&g.keys, self.arms)))
                .unwrap_or(WALK)
        };
        let key = if self.mix < 1.0 {
            at(self.from).towards(&at(self.to), smoothstep(0.0, 1.0, self.mix))
        } else {
            at(self.to)
        };
        rig.gait = Some(feet(ch, &key, speed, self.slowest(ch)));
        key
    }

    /// The speed of the first key point, on its way from one gait's to the other's like the rest.
    fn slowest(&self, ch: &Character) -> f32 {
        let of = |k: usize| {
            ch.tuning
                .gaits
                .get(k)
                .and_then(|g| g.keys.first())
                .map(|k| k.speed)
                .unwrap_or(1.4)
        };
        let (from, to) = (of(self.from), of(self.to));
        if self.mix < 1.0 {
            from + (to - from) * smoothstep(0.0, 1.0, self.mix)
        } else {
            to
        }
    }

    pub fn carriage(&self, ch: &Character, rig: &Rig, key: GaitKey, pose: &Pose) -> Carriage {
        let stances = ch
            .tuning
            .gaits
            .get(self.to)
            .and_then(|g| g.stances)
            .unwrap_or(ch.tuning.stances);
        Carriage::new(
            rig,
            key,
            pose.speed.max(0.08),
            self.slowest(ch),
            stances,
            pose,
        )
    }
}

/// What [`Pose`] is told of a key point at this speed.
pub(super) fn feet(ch: &Character, k: &GaitKey, speed: f32, slowest: f32) -> Gait {
    // slower than the first key point: smaller steps rather than slower ones, longer on the floor
    let slow = (speed / slowest).clamp(0.1, 1.0);
    let small = 0.4 + 0.6 * slow;
    // faster than the last: longer steps, as `Rig::cadence` has no more than so many a second
    Gait {
        step: k.step * slow.powf(0.62),
        max_cadence: ch.tuning.max_cadence,
        stance: k.stance + 0.07 * (1.0 - slow) * (k.stance > 0.5) as u8 as f32,
        track: k.track,
        ahead: k.ahead,
        turn_out: k.turn_out,
        lift: k.lift * small,
        land_pitch: k.land_pitch,
        push_pitch: k.push_pitch,
        swing_pitch: k.swing_pitch,
        snap: k.snap,
        wheel_lean: ch.tuning.wheel_lean,
    }
}

impl Character {
    /// The gait `gait_preset` names, else one called "default", else the first.
    pub(super) fn usual_gait(&self) -> usize {
        let find = |n: &str| self.tuning.gaits.iter().position(|g| g.name == n);
        find(&self.tuning.gait_preset)
            .or_else(|| find("default"))
            .unwrap_or(0)
    }
}
