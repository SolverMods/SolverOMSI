//! `OMSI_FOOT_DEMO`: a character's movement in numbers, from the very joints the picture is made
//! of. How far a leg slides while it stands, how slow the whole body ever gets (nothing about
//! her may look frozen), the largest step a joint makes from picture to picture, how deep the
//! tail goes into legs and floor, and what she costs.

use super::*;
use omsi_sim::human::character::{Character, CharacterState};
use std::collections::VecDeque;

/// What the meter is told of a frame besides the joints.
pub(super) struct Frame {
    pub t: f64,
    pub dt: f32,
    pub xf: Mat4,
    pub at: DVec3,
    /// The floor's height under her (world).
    pub floor: f64,
    pub airborne: bool,
    pub seated: bool,
    pub speed: f32,
    /// Her place and the way she faces (degrees) on what she stands on: a bus takes the legs
    /// that stand in it along.
    pub stands_at: DVec3,
    pub facing: f64,
}

/// The time over which a body may not stand still (s).
const WINDOW: f64 = 0.5;

/// The largest of something, and when and what it was.
#[derive(Debug, Clone, Default)]
struct Most {
    v: f32,
    what: String,
    t: f64,
}

impl Most {
    fn see(&mut self, v: f32, t: f64, what: impl FnOnce() -> String) {
        if v > self.v {
            *self = Most { v, what: what(), t };
        }
    }
}

#[derive(Debug, Clone, Default)]
struct Tally {
    from: f64,
    frames: usize,
    /// Slides of a standing leg: the longest, all of them and how many stands.
    slip: Most,
    slid: f32,
    stands: usize,
    /// The least mean speed of all joints over any window (m/s), and of single ones.
    calm: Option<(f32, f64)>,
    calm_of: [f32; 4],
    /// The largest step of a joint against the body, as if a frame took 1/60 s (cm), and the
    /// largest change of it from one frame to the next.
    step: Most,
    jerk: Most,
    in_legs: Most,
    in_floor: Most,
    ms: (f64, f64),
}

const WATCHED: [&str; 4] = ["Head", "Hand.L", "Hand.R", "Canister"];

/// See the module.
#[derive(Default)]
pub(super) struct Meter {
    name: String,
    /// What has been said so far.
    pub lines: Vec<String>,
    now: Tally,
    all: Tally,
    last: Vec<Vec3>,
    moved: Vec<Vec3>,
    /// Where each leg was put down (on the floor it stands on), and how far it has got from there.
    down: [Option<(DVec3, f32)>; 2],
    /// Speeds of the frames in the window: time, all joints' mean, the watched ones'.
    window: VecDeque<(f64, f32, [f32; 4])>,
}

/// How deep the line `a`, `rad` thick, is in the limb `b`, `thick` at its two ends (m).
fn into(a: (Vec3, Vec3), rad: f32, (s, e): (Vec3, Vec3), thick: [f32; 2]) -> f32 {
    // (closely enough: a few steps along the one line)
    let deep = |p: Vec3| {
        let d = e - s;
        let u = if d.length_squared() > 1e-9 { ((p - s).dot(d) / d.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
        rad + thick[0] + (thick[1] - thick[0]) * u - (p - (s + d * u)).length()
    };
    (0..=4).map(|k| deep(a.0.lerp(a.1, k as f32 * 0.25))).fold(f32::MIN, f32::max)
}

impl Meter {
    pub fn frame(&mut self, ch: &Character, st: &CharacterState, f: &Frame) {
        let joints = ch.joints();
        let here: Vec<(Vec3, glam::Quat)> = (0..joints.len()).filter_map(|k| st.joint(k)).collect();
        if here.len() != joints.len() || f.dt <= 1e-5 {
            return;
        }
        let world = |v: Vec3| f.at + f.xf.transform_vector3(v).as_dvec3();
        let end = |k: usize| here[k].0 + here[k].1 * (joints[k].end - joints[k].rest);
        let at = |n: &str| ch.joint_index(n);
        let clip = st.playing(ch).unwrap_or("-");

        // --- the legs that stand
        for (side, tip) in ["Tip.L", "Tip.R"].iter().enumerate() {
            let stands = !f.airborne && !f.seated && st.pose().planted(side);
            let Some(k) = at(tip).filter(|_| stands) else {
                if let Some((_, slid)) = self.down[side].take() {
                    for t in [&mut self.now, &mut self.all] {
                        t.slid += slid;
                        t.stands += 1;
                    }
                }
                continue;
            };
            let foot = f.stands_at + glam::DQuat::from_rotation_z(-f.facing.to_radians()) * end(k).as_dvec3();
            let (from, most) = *self.down[side].get_or_insert((foot, 0.0));
            let slid = (foot - from).truncate().length() as f32 * 100.0;
            self.down[side] = Some((from, most.max(slid)));
            for t in [&mut self.now, &mut self.all] {
                t.slip.see(slid, f.t, || format!("{tip} at {:.1} m/s, {clip}", f.speed));
            }
        }

        // --- the joints from frame to frame
        if self.last.len() == here.len() {
            let mut sum = 0.0;
            let moved: Vec<Vec3> = here.iter().zip(&self.last).map(|(a, b)| a.0 - *b).collect();
            for (k, v) in moved.iter().enumerate() {
                sum += v.length() / f.dt;
                let step = v.length() / f.dt / 60.0 * 100.0;
                let jerk = self.moved.get(k).map_or(0.0, |w| (*v - *w).length() / f.dt / 60.0 * 100.0);
                for t in [&mut self.now, &mut self.all] {
                    t.step.see(step, f.t, || format!("{}, {clip}, {:.1} m/s", joints[k].name, f.speed));
                    t.jerk.see(jerk, f.t, || format!("{}, {clip}, {:.1} m/s", joints[k].name, f.speed));
                }
            }
            let watched = WATCHED.map(|n| at(n).map_or(f32::MAX, |k| moved[k].length() / f.dt));
            self.window.push_back((f.t, sum / here.len() as f32, watched));
            while self.window.front().is_some_and(|w| f.t - w.0 > WINDOW) {
                self.window.pop_front();
            }
            if self.window.len() as f64 * f.dt as f64 > WINDOW * 0.9 {
                let n = self.window.len() as f32;
                let mean = self.window.iter().map(|w| w.1).sum::<f32>() / n;
                let each: [f32; 4] = std::array::from_fn(|k| self.window.iter().map(|w| w.2[k]).sum::<f32>() / n);
                for t in [&mut self.now, &mut self.all] {
                    if t.calm.is_none() {
                        t.calm_of = [f32::MAX; 4];
                    }
                    if t.calm.is_none_or(|c| mean < c.0) {
                        t.calm = Some((mean, f.t));
                    }
                    for (a, b) in t.calm_of.iter_mut().zip(each) {
                        *a = a.min(b);
                    }
                }
            }
            self.moved = moved;
        }
        self.last = here.iter().map(|x| x.0).collect();

        // --- the tail against the legs and the floor
        let r = ch.tuning();
        let legs: Vec<((Vec3, Vec3), [f32; 2], &str)> = ["L", "R"]
            .iter()
            .flat_map(|s| {
                let (a, b, c) = (at(&format!("Thigh.{s}")), at(&format!("Shin.{s}")), at(&format!("Tip.{s}")));
                match (a, b, c) {
                    (Some(a), Some(b), Some(c)) => vec![((here[a].0, here[b].0), [r.thigh_radius; 2], "thigh"), ((here[b].0, here[c].0), r.shin_radius, "shin")],
                    _ => Vec::new(),
                }
            })
            .collect();
        for (k, j) in joints.iter().enumerate() {
            let can = j.name == "Canister";
            // (its first pieces come out of the hips)
            if !can && !j.name.strip_prefix("Tail").and_then(|n| n.parse::<u32>().ok()).is_some_and(|n| n > 3) {
                continue;
            }
            let rad = if can { r.tail.canister_radius } else { r.tail.radius };
            let line = (here[k].0, end(k));
            for (leg, thick, what) in &legs {
                let deep = into(line, rad, *leg, *thick) * 100.0;
                for t in [&mut self.now, &mut self.all] {
                    t.in_legs.see(deep, f.t, || format!("{} in a {what}, {clip}", j.name));
                }
            }
            if !f.airborne {
                let low = world(line.0).z.min(world(line.1).z) - rad as f64;
                for t in [&mut self.now, &mut self.all] {
                    t.in_floor.see((f.floor - low) as f32 * 100.0, f.t, || format!("{}, {clip}", j.name));
                }
            }
        }
        for t in [&mut self.now, &mut self.all] {
            t.frames += 1;
        }
    }

    /// What the frame's body (`body`) and its skin took (ms).
    pub fn took(&mut self, ms: f64) {
        for t in [&mut self.now, &mut self.all] {
            t.ms.0 += ms;
            t.ms.1 = t.ms.1.max(ms);
        }
    }

    /// What she does from now on (`t`: the simulation's time); what she did before is logged.
    pub fn phase(&mut self, name: &str, t: f64) {
        self.report();
        self.name = name.to_string();
        self.now = Tally { from: t, ..Default::default() };
        self.window.clear();
    }

    fn report(&mut self) {
        if self.now.frames > 0 {
            let line = format!("{} (from {:.1} s): {}", self.name, self.now.from, self.now.line());
            log::info!("foot demo: {line}");
            self.lines.push(line);
        }
    }

    /// The largest step of a joint so far (cm in a frame).
    #[cfg(test)]
    pub fn worst_step(&self) -> f32 {
        self.all.step.v
    }

    pub fn finish(&mut self) {
        self.report();
        log::info!("foot demo: all of it: {}", self.all.line());
        self.now = Tally::default();
    }
}

impl Tally {
    fn line(&self) -> String {
        let one = |m: &Most, unit: &str| if m.v > 0.0 { format!("{:.2} {unit} ({} at {:.2} s)", m.v, m.what, m.t) } else { "none".into() };
        let (calm, when) = self.calm.unwrap_or((f32::NAN, 0.0));
        let c = |k: usize| if self.calm.is_some() && self.calm_of[k] < 1e6 { self.calm_of[k] * 100.0 } else { f32::NAN };
        format!(
            "{} frames; a standing leg slides at most {}, {:.2} cm on average over {} stands; slowest {WINDOW} s: all joints {:.2} cm/s at {:.2} s, head {:.2}, hands {:.2} / {:.2}, canister {:.2}; largest step {}; largest change of a step {}; tail in a leg {}; in the floor {}; {:.3} ms a frame, {:.3} at most",
            self.frames,
            one(&self.slip, "cm"),
            self.slid / self.stands.max(1) as f32,
            self.stands,
            calm * 100.0,
            when,
            c(0),
            c(1),
            c(2),
            c(3),
            one(&self.step, "cm"),
            one(&self.jerk, "cm"),
            one(&self.in_legs, "cm"),
            one(&self.in_floor, "cm"),
            self.ms.0 / self.frames.max(1) as f64,
            self.ms.1,
        )
    }
}
