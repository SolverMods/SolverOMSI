//! The gestures of `clips.json` (stretching, looking over the shoulder, tapping the wheel) and
//! when they are made: now and then while she stands or walks, more seldom at the wheel, never
//! the same twice running, and dropped smoothly the moment the pose no longer suits.
//!
//! A track goes through its keys along a monotone cubic (Fritsch and Butland's slopes): smooth
//! where it passes a key, still where it turns, never past a value it was given.

use super::load::parse_json;
use super::*;
use serde_json::Value;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Where {
    Stand,
    Seat,
    /// On the seat of a bus that stands: one arm may leave the wheel.
    SeatStopped,
    /// Over her walk: arms, head, face and tail; the hips and the legs go on walking.
    Walk,
}

/// Values at times, with the slope at each.
#[derive(Debug, Clone)]
struct Track<const N: usize> {
    t: Vec<f32>,
    v: Vec<[f32; N]>,
    m: Vec<[f32; N]>,
}

impl<const N: usize> Track<N> {
    /// `None` for a track without a sensible key.
    fn new(mut keys: Vec<(f32, [f32; N])>) -> Option<Track<N>> {
        // (nor one so large that its slopes are infinite)
        keys.retain(|(t, v)| t.abs() < 1e6 && v.iter().all(|x| x.abs() < 1e6));
        keys.sort_by(|a, b| a.0.total_cmp(&b.0));
        keys.dedup_by(|b, a| b.0 - a.0 < 1e-4);
        if keys.is_empty() {
            return None;
        }
        let n = keys.len();
        let slope =
            |i: usize, k: usize| (keys[i + 1].1[k] - keys[i].1[k]) / (keys[i + 1].0 - keys[i].0);
        let mut m = vec![[0.0; N]; n];
        for i in 1..n.max(2) - 1 {
            let (h0, h1) = (keys[i].0 - keys[i - 1].0, keys[i + 1].0 - keys[i].0);
            for (k, out) in m[i].iter_mut().enumerate() {
                let (d0, d1) = (slope(i - 1, k), slope(i, k));
                if d0 * d1 > 0.0 {
                    let (w0, w1) = (2.0 * h1 + h0, h1 + 2.0 * h0);
                    *out = (w0 + w1) / (w0 / d0 + w1 / d1);
                }
            }
        }
        Some(Track {
            t: keys.iter().map(|k| k.0).collect(),
            v: keys.iter().map(|k| k.1).collect(),
            m,
        })
    }

    fn at(&self, t: f32) -> [f32; N] {
        let n = self.t.len();
        if n == 1 || t <= self.t[0] {
            return self.v[0];
        }
        if t >= self.t[n - 1] {
            return self.v[n - 1];
        }
        let i = self.t.partition_point(|x| *x <= t).clamp(1, n - 1) - 1;
        let h = self.t[i + 1] - self.t[i];
        let u = ((t - self.t[i]) / h).clamp(0.0, 1.0);
        let (a, b) = (
            (1.0 + 2.0 * u) * (1.0 - u) * (1.0 - u),
            u * (1.0 - u) * (1.0 - u) * h,
        );
        let (c, d) = (u * u * (3.0 - 2.0 * u), u * u * (u - 1.0) * h);
        std::array::from_fn(|k| {
            a * self.v[i][k] + b * self.m[i][k] + c * self.v[i + 1][k] + d * self.m[i + 1][k]
        })
    }
}

#[derive(Debug, Clone)]
struct JointTrack {
    joint: usize,
    /// In place of the engine's pose rather than on top of it.
    set: bool,
    keys: Track<4>,
}

impl JointTrack {
    /// How far (degrees) it goes: from its first key, or from nothing where it adds.
    fn range(&self) -> f32 {
        let q = |v: &[f32; 4]| Quat::from_array(*v).normalize();
        let from = if self.set {
            self.keys.v.first().map_or(Quat::IDENTITY, q)
        } else {
            Quat::IDENTITY
        };
        let far = |v| from.angle_between(q(v));
        self.keys.v.iter().map(far).fold(0.0, f32::max).to_degrees()
    }
}

/// The joints that carry a hand about.
const ARM: [&str; 2] = ["UpperArm.", "Forearm."];

/// What a gesture asks of the tail (see `tail`): degrees in all, and factors.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct TailAsk {
    pub lift: f32,
    pub curl: f32,
    pub side: f32,
    pub sway: f32,
    pub speed: f32,
}

impl TailAsk {
    pub const NONE: TailAsk = TailAsk {
        lift: 0.0,
        curl: 0.0,
        side: 0.0,
        sway: 1.0,
        speed: 1.0,
    };
}

#[derive(Debug, Clone)]
pub(super) struct Clip {
    pub name: String,
    pub place: Where,
    weight: f32,
    length: f32,
    fade: [f32; 2],
    /// Small enough for somebody who keeps her balance in a bus that goes: one hand at the most,
    /// the hips where they are.
    light: bool,
    joints: Vec<JointTrack>,
    hips: Option<Track<3>>,
    /// Shape name (lower case) and its track.
    face: Vec<(String, Track<1>)>,
    tail: [Option<Track<1>>; 5],
}

const TAIL_KEYS: [&str; 5] = ["lift", "curl", "side", "sway", "speed"];

impl Clip {
    pub fn has_face(&self) -> bool {
        !self.face.is_empty()
    }
}

/// `[[t, a, b, …], …]`.
fn keys<const N: usize>(v: Option<&Value>) -> Vec<(f32, [f32; N])> {
    let mut out = Vec::new();
    for k in v.and_then(Value::as_array).into_iter().flatten() {
        let Some(k) = k.as_array().filter(|k| k.len() == N + 1) else {
            continue;
        };
        let n = |i: usize| k[i].as_f64().map(|x| x as f32).unwrap_or(f32::NAN);
        out.push((n(0), std::array::from_fn(|i| n(i + 1))));
    }
    out
}

/// `[[t, {name: value, …}], …]` as one track a name; where a key does not name it, it is at its
/// rest value.
fn named(v: Option<&Value>, rest: impl Fn(&str) -> f32) -> Vec<(String, Track<1>)> {
    let list: Vec<(f32, &serde_json::Map<String, Value>)> = v
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|k| {
            let k = k.as_array()?;
            Some((k.first()?.as_f64()? as f32, k.get(1)?.as_object()?))
        })
        .collect();
    let mut names: Vec<&String> = list.iter().flat_map(|(_, m)| m.keys()).collect();
    names.sort();
    names.dedup();
    names
        .into_iter()
        .filter_map(|n| {
            let keys = list
                .iter()
                .map(|(t, m)| {
                    (
                        *t,
                        [m.get(n)
                            .and_then(Value::as_f64)
                            .map(|x| x as f32)
                            .unwrap_or(rest(n))],
                    )
                })
                .collect();
            Some((n.clone(), Track::new(keys)?))
        })
        .collect()
}

/// The clips of a file; one that cannot be read is left out with a line in the log, and no file
/// is no gestures.
pub(super) fn read_file(file: &Path, joints: &[CharJoint]) -> Vec<Clip> {
    if !omsi_cfg::vfs::is_file(file) {
        log::info!(
            "{}: not there, the character makes no gestures",
            file.display()
        );
        return Vec::new();
    }
    let v = match omsi_cfg::vfs::read(file)
        .map_err(|e| e.to_string())
        .and_then(|b| parse_json(&b))
    {
        Ok(v) => v,
        Err(e) => {
            log::warn!("{}: {e}", file.display());
            return Vec::new();
        }
    };
    read(&v, joints, &file.display().to_string())
}

pub(super) fn read(v: &Value, joints: &[CharJoint], file: &str) -> Vec<Clip> {
    let mut out = Vec::new();
    for (name, c) in v
        .get("clips")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        let num = |k: &str, d: f32| {
            c.get(k)
                .and_then(Value::as_f64)
                .map(|x| x as f32)
                .filter(|x| x.is_finite())
                .unwrap_or(d)
        };
        let place = match c.get("where").and_then(Value::as_str).unwrap_or("stand") {
            "stand" => Where::Stand,
            "seat" => Where::Seat,
            "seat_stopped" => Where::SeatStopped,
            "walk" => Where::Walk,
            other => {
                log::warn!("{file}: {name}: no such place \"{other}\", left out");
                continue;
            }
        };
        let mut tracks: Vec<JointTrack> = Vec::new();
        for (j, t) in c
            .get("joints")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            let Some(joint) = joints.iter().position(|x| x.name == *j) else {
                log::warn!("{file}: {name}: the model has no joint {j}");
                continue;
            };
            if ["Root", "Hips", "Thigh", "Shin", "Tip"]
                .iter()
                .any(|n| j.split('.').next() == Some(n))
            {
                log::warn!(
                    "{file}: {name}: {j} is the engine's (the legs reach their places by themselves)"
                );
                continue;
            }
            let mut last = Quat::IDENTITY;
            let mut list = keys::<4>(t.get("keys"));
            list.sort_by(|a, b| a.0.total_cmp(&b.0));
            let quats = list
                .into_iter()
                .filter(|(_, q)| (1e-6..1e6).contains(&q.iter().map(|x| x * x).sum::<f32>()))
                .map(|(t, q)| {
                    // (neighbouring keys on the same half of the sphere: the short way round)
                    let mut q = Quat::from_array(q).normalize();
                    if q.dot(last) < 0.0 {
                        q = -q;
                    }
                    last = q;
                    (t, q.to_array())
                })
                .collect();
            if let Some(keys) = Track::new(quats) {
                tracks.push(JointTrack {
                    joint,
                    set: t.get("mode").and_then(Value::as_str) == Some("set"),
                    keys,
                });
            }
        }
        // the hands steer: no arm while the bus may move, one at most while it stands
        let arm = |t: &JointTrack, side: &str| {
            let n = &joints[t.joint].name;
            n.ends_with(side) && !n.starts_with("Clavicle")
        };
        let drop = match place {
            Where::Stand | Where::Walk => [false; 2],
            Where::Seat => [true; 2],
            Where::SeatStopped => [false, tracks.iter().any(|t| arm(t, ".L"))],
        };
        let before = tracks.len();
        tracks.retain(|t| !(drop[0] && arm(t, ".L") || drop[1] && arm(t, ".R")));
        if tracks.len() != before {
            log::warn!(
                "{file}: {name}: takes a hand off the wheel that has to stay there, left on it"
            );
        }
        if place == Where::Walk {
            // (the trunk may be added to, but it is the walk that carries it)
            tracks
                .retain(|t| !t.set || !["Spine", "Chest"].contains(&joints[t.joint].name.as_str()));
        }
        let face = named(c.get("face"), |_| 0.0)
            .into_iter()
            .map(|(n, t)| (n.to_ascii_lowercase(), t))
            .collect();
        let mut tail: [Option<Track<1>>; 5] = Default::default();
        for (n, t) in named(c.get("tail"), |n| {
            if n == "sway" || n == "speed" {
                1.0
            } else {
                0.0
            }
        }) {
            if let Some(k) = TAIL_KEYS.iter().position(|x| *x == n) {
                tail[k] = Some(t);
            }
        }
        let length = num("length", 0.0);
        if !(length > 0.1) {
            log::warn!("{file}: {name}: has no length, left out");
            continue;
        }
        let hips = if place == Where::Walk {
            None
        } else {
            Track::new(keys::<3>(c.get("hips")))
        };
        let busy = ["L", "R"]
            .iter()
            .filter(|side| {
                let of = |n: &str| n.strip_suffix(**side).is_some_and(|n| ARM.contains(&n));
                tracks
                    .iter()
                    .any(|t| t.set && of(&joints[t.joint].name) && t.range() > 40.0)
            })
            .count();
        let trunk = tracks
            .iter()
            .filter(|t| ["Spine", "Chest"].contains(&joints[t.joint].name.as_str()))
            .map(JointTrack::range)
            .fold(0.0, f32::max);
        let far = hips.as_ref().map_or(0.0, |h| {
            h.v.iter()
                .map(|v| Vec3::from(*v).length())
                .fold(0.0, f32::max)
        });
        out.push(Clip {
            name: name.clone(),
            light: busy < 2 && trunk < 18.0 && far < 0.03,
            place,
            weight: num("weight", 1.0).max(0.0),
            length,
            fade: [
                num("fade_in", 0.35).clamp(0.05, length * 0.5),
                num("fade_out", 0.45).clamp(0.05, length * 0.5),
            ],
            joints: tracks,
            hips,
            face,
            tail,
        });
    }
    // (in one order, whether or not some other crate asks serde_json to keep the file's: what she
    // does next is drawn from this list)
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// A way the tail lies round her on a seat: the rotation of each of its joints against the one
/// before.
#[derive(Debug, Clone)]
pub(super) struct Coil {
    pub name: String,
    pub turns: Vec<(usize, Quat)>,
}

pub(super) fn read_coils(j: &Json, joints: &[CharJoint], file: &Path) -> Vec<Coil> {
    let mut out = Vec::new();
    for (name, c) in
        j.0.get("coils")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
    {
        let mut turns = Vec::new();
        for (joint, q) in c.as_object().into_iter().flatten() {
            let Some(q) = q.as_array().filter(|q| q.len() == 4) else {
                continue;
            };
            let q: [f32; 4] = std::array::from_fn(|i| q[i].as_f64().unwrap_or(f64::NAN) as f32);
            let q = Quat::from_array(q);
            match joints.iter().position(|x| x.name == *joint) {
                Some(k) if (1e-6..1e6).contains(&q.length_squared()) => {
                    turns.push((k, q.normalize()))
                }
                _ => log::warn!(
                    "{}: coil {name}: {joint} is no joint or has no rotation",
                    file.display()
                ),
            }
        }
        if !turns.is_empty() {
            out.push(Coil {
                name: name.clone(),
                turns,
            });
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

#[derive(Debug, Clone, Copy)]
struct Playing {
    clip: usize,
    t: f32,
    /// Counts down once the gesture is dropped before its end (1 … 0).
    cut: f32,
    dropped: bool,
    /// Asked for by the caller, who knows better than the schedule where it fits.
    asked: bool,
}

impl Playing {
    fn asked(clip: usize) -> Playing {
        Playing {
            clip,
            t: 0.0,
            cut: 1.0,
            dropped: false,
            asked: true,
        }
    }
}

/// How long a dropped gesture takes to fade (s).
const CUT: f32 = 0.34;

/// Which gesture is made and when the next comes.
#[derive(Debug, Clone)]
pub(super) struct Player {
    now: Option<Playing>,
    /// Asked for while another was under way: made as soon as that one has faded.
    queued: Option<usize>,
    last: Option<usize>,
    still: f32,
    seated: f32,
    going: f32,
    /// Seconds to the next standing, seated and walking.
    next: [f32; 3],
}

impl Player {
    pub fn new(ch: &Character, rng: &mut Rng) -> Player {
        let t = &ch.tuning;
        // (the first one sooner than the later ones: she has just come to a stop)
        Player {
            now: None,
            queued: None,
            last: None,
            still: 0.0,
            seated: 0.0,
            going: 0.0,
            next: [
                t.gesture_every[0] * (0.3 + 0.7 * rng.unit()),
                rng.between(t.seat_every),
                t.walk_every[0] * (0.3 + 0.7 * rng.unit()),
            ],
        }
    }

    pub fn playing(&self) -> Option<usize> {
        self.now.map(|p| p.clip)
    }

    /// The gesture under way, when its clip leaves the face alone (a grin may go with it).
    pub fn playing_without_face(&self, ch: &Character) -> Option<usize> {
        self.now
            .filter(|p| !p.dropped)
            .map(|p| p.clip)
            .filter(|&k| !ch.clips[k].has_face())
    }

    pub fn play(&mut self, ch: &Character, name: &str) -> bool {
        let Some(clip) = ch.clips.iter().position(|c| c.name == name) else {
            return false;
        };
        // (over another one the hands would be somewhere else at once)
        if let Some(p) = self.now.as_mut().filter(|p| p.t > 0.0) {
            p.dropped = true;
            self.queued = Some(clip);
        } else {
            self.now = Some(Playing::asked(clip));
        }
        true
    }

    pub fn advance(
        &mut self,
        ch: &Character,
        pose: &Pose,
        input: &CharacterInput,
        rng: &mut Rng,
        dt: f32,
    ) {
        let on_foot = pose.sit <= 0.0;
        let standing = on_foot
            && !pose.gait
            && pose.walk < 0.12
            && pose.reach <= 0.0
            && input.pose.velocity.length() < 0.1
            && input.shock < 0.2;
        let seated = pose.sit >= 1.0 && input.shock < 0.2;
        // (a brisk walk still has its arms free, a run needs them)
        let going = on_foot
            && pose.gait
            && pose.walk > 0.5
            && pose.reach <= 0.0
            && pose.speed < 2.6
            && input.shock < 0.2;
        self.going = if going { self.going + dt } else { 0.0 };
        self.still = if standing { self.still + dt } else { 0.0 };
        self.seated = if seated { self.seated + dt } else { 0.0 };
        // (in a bus that goes she has one hand and half a mind for it: something small, or one of
        // those that need no hand at all, and nothing new while it brakes or bends)
        let holds = pose.hold >= 0.3;
        let calm = input.accel.truncate().length() < 1.8;
        let fits = |c: &Clip| match c.place {
            Where::Stand => standing && (!holds || c.light),
            Where::Seat => seated || standing && holds,
            Where::SeatStopped => seated && input.bus == Bus::Standing,
            Where::Walk => going && (!holds || c.light),
        };
        if let Some(p) = &mut self.now {
            let c = &ch.clips[p.clip];
            // (one the caller asked for is only dropped when she walks away from it)
            let ok = if p.asked {
                c.place != Where::Stand || pose.sit > 0.0 || standing
            } else {
                fits(c) && input.gestures
            };
            p.dropped |= !ok;
            p.t += dt;
            if p.dropped {
                p.cut -= dt / CUT;
            }
            if p.t >= c.length || p.cut <= 0.0 {
                self.last = Some(p.clip);
                self.now = self.queued.take().map(Playing::asked);
                self.next = [
                    rng.between(ch.tuning.gesture_every),
                    rng.between(ch.tuning.seat_every),
                    rng.between(ch.tuning.walk_every),
                ];
            }
            return;
        }
        if !input.gestures {
            return;
        }
        let k = if standing && self.still > ch.tuning.settle {
            0
        } else if seated && self.seated > ch.tuning.settle {
            1
        } else if self.going > ch.tuning.settle {
            2
        } else {
            return;
        };
        self.next[k] -= dt;
        if self.next[k] > 0.0 || holds && !calm {
            return;
        }
        let only = ch
            .clips
            .iter()
            .filter(|c| fits(c) && c.weight > 0.0)
            .count()
            < 2;
        let weights = ch.clips.iter().enumerate().map(|(i, c)| {
            if fits(c) && (only || self.last != Some(i)) {
                c.weight
            } else {
                0.0
            }
        });
        match rng.pick(weights) {
            Some(clip) => {
                self.now = Some(Playing {
                    clip,
                    t: 0.0,
                    cut: 1.0,
                    dropped: false,
                    asked: false,
                })
            }
            None => self.next[k] = 5.0,
        }
    }

    /// The gesture as it is this moment.
    pub fn sample<'a>(&self, ch: &'a Character) -> Sample<'a> {
        let Some(p) = self.now else {
            return Sample {
                clip: None,
                t: 0.0,
                weight: 0.0,
            };
        };
        let c = &ch.clips[p.clip];
        let ends = smoothstep(0.0, c.fade[0], p.t) * smoothstep(0.0, c.fade[1], c.length - p.t);
        Sample {
            clip: Some(c),
            t: p.t,
            weight: ends * smoothstep(0.0, 1.0, p.cut),
        }
    }
}

/// A clip at a moment, and how much of it shows.
#[derive(Clone, Copy)]
pub(super) struct Sample<'a> {
    clip: Option<&'a Clip>,
    t: f32,
    pub weight: f32,
}

impl Sample<'_> {
    /// Joint, whether it replaces the engine's rotation, and the rotation against the parent.
    pub fn joints(&self) -> impl Iterator<Item = (usize, bool, Quat)> + '_ {
        let t = self.t;
        self.clip
            .into_iter()
            .flat_map(|c| &c.joints)
            .map(move |j| (j.joint, j.set, Quat::from_array(j.keys.at(t)).normalize()))
    }

    /// How far the pelvis is moved (m).
    pub fn hips(&self) -> Vec3 {
        match self.clip.and_then(|c| c.hips.as_ref()) {
            Some(h) => Vec3::from(h.at(self.t)).clamp_length_max(0.4) * self.weight,
            None => Vec3::ZERO,
        }
    }

    pub fn tail(&self) -> TailAsk {
        let Some(c) = self.clip else {
            return TailAsk::NONE;
        };
        let v = |k: usize, rest: f32| match &c.tail[k] {
            Some(t) => rest + (t.at(self.t)[0] - rest) * self.weight,
            None => rest,
        };
        TailAsk {
            lift: v(0, 0.0),
            curl: v(1, 0.0),
            side: v(2, 0.0),
            sway: v(3, 1.0).max(0.0),
            speed: v(4, 1.0).clamp(0.0, 8.0),
        }
    }

    /// Shape names (lower case) and how much of each.
    pub fn face(&self) -> impl Iterator<Item = (&str, f32)> + '_ {
        let (t, w) = (self.t, self.weight);
        self.clip
            .into_iter()
            .flat_map(|c| &c.face)
            .map(move |(n, k)| (n.as_str(), k.at(t)[0].clamp(0.0, 1.0) * w))
    }

    pub fn has_face(&self) -> bool {
        self.clip.is_some_and(|c| c.has_face())
    }
}
