//! Her hands: three stiff fingers of two joints and a thumb. Relaxed they curl a little, each
//! its own way, and drift; round a steering wheel each piece of a finger lies against the bar
//! (the joints turn, nothing is bent), and a hand on its way to a new hold opens. While the bus
//! stands they drum on the rim now and then, or on her thighs (when, see `rest`).
//!
//! At rest a hand lies palm down along its arm. Its own directions are `out` (wrist to
//! knuckles), +y (the thumb's side) and -z (the palm).

use super::*;

/// From the knuckles back to where the bar lies in the palm, as a share of a finger's first
/// piece: in the middle of it, so that both joints turn alike and close well past half round.
const SEAT: f32 = 0.5;

/// Out along the arm on that side.
fn out(side: usize) -> Vec3 {
    Vec3::X * SIDE[side]
}

/// Turn from `out` towards the palm.
fn curl(side: usize, deg: f32) -> Quat {
    Quat::from_rotation_y(deg.to_radians() * SIDE[side])
}

/// The first finger's knuckle and the lengths of its two pieces.
fn finger(ch: &Character, side: usize, f: usize) -> Option<(Vec3, f32, f32)> {
    let [a, b] = *ch.body.fingers[side].get(f)?;
    let (pa, pb) = (ch.joints[a].rest, ch.joints[b].rest);
    Some((pa, (pb - pa).length(), (ch.end(b) - pb).length()))
}

/// The middle of a bar held in the closed hand, in the person's rest frame.
pub(super) fn grip_centre(ch: &Character, side: usize, bar: f32) -> Vec3 {
    let wrist = ch.joints[ch.body.hand[side]].rest;
    let (knuckle, len) = finger(ch, side, 0)
        .map(|f| (f.0, f.1))
        .unwrap_or((wrist + out(side) * 0.09, 0.055));
    // (across the hand in the middle of the fingers)
    let n = ch.body.fingers[side].len().max(1) as f32;
    let y = ch.body.fingers[side]
        .iter()
        .map(|f| ch.joints[f[0]].rest.y)
        .sum::<f32>()
        / n;
    let y = if ch.body.fingers[side].is_empty() {
        wrist.y
    } else {
        y
    };
    Vec3::new(knuckle.x, y, knuckle.z) - out(side) * SEAT * len - Vec3::Z * ch.grip_depth(bar)
}

/// How far (degrees) the two joints of a finger turn for its pieces to lie against the bar.
fn round_bar(ch: &Character, len: f32, bar: f32) -> [f32; 2] {
    let r = bar + ch.tuning.finger_half;
    // the bar's middle seen from a joint, along the piece before it and towards the palm: the
    // next piece touches the circle round it
    let turn = |along: f32, down: f32, most: f32| {
        let d = along.hypot(down).max(1e-4);
        ((-along).atan2(down) + (r / d).min(1.0).acos()).clamp(0.0, most)
    };
    let (along, down) = (-SEAT * len, ch.grip_depth(bar));
    let a = turn(along, down, 1.75);
    // seen from the second joint, in the first piece's direction
    let (s, c) = a.sin_cos();
    let (x, y) = (along * c + down * s - len, -along * s + down * c);
    [a.to_degrees(), turn(x, y, 1.9).to_degrees()]
}

/// The thumb's two joints with its pieces along these directions of the hand (out, towards the
/// thumb's side, towards the palm).
fn thumb(ch: &Character, side: usize, joints: [usize; 2], to: [[f32; 3]; 2]) -> [Quat; 2] {
    let rest = |k: usize| (ch.end(k) - ch.joints[k].rest).normalize_or(out(side));
    let dir =
        |d: [f32; 3]| (out(side) * d[0] + Vec3::Y * d[1] - Vec3::Z * d[2]).normalize_or(out(side));
    let a = Quat::from_rotation_arc(rest(joints[0]), dir(to[0]));
    let b = Quat::from_rotation_arc(rest(joints[1]), dir(to[1]));
    [a, (a.inverse() * b).normalize()]
}

/// What the fingers do of themselves.
#[derive(Debug, Clone, Default)]
pub(super) struct Fingers {
    /// Drumming, one hand on its own.
    drum: [Option<Drum>; 2],
    next: f32,
}

#[derive(Debug, Clone, Copy)]
struct Drum {
    /// How long since it began (s), how many times, and how many times in a second.
    t: f32,
    times: f32,
    rate: f32,
    /// The forefinger alone.
    alone: bool,
}

/// Rolls of the fingers in a second.
const DRUM: f32 = 3.1;

/// What a hand does.
#[derive(Debug, Clone, Copy)]
pub(super) struct Hold {
    /// How far it is on the bar (0 … 1), and how far open there.
    pub grip: f32,
    pub open: f32,
    pub bar: f32,
    /// A loose fist (running).
    pub fist: f32,
    /// Off the bar: how much more closed than relaxed (degrees). The thumb lifted (0 … 1).
    pub curl: f32,
    pub thumb: f32,
}

impl Fingers {
    /// `idle`: both hands hold a wheel that has nothing to do; `lap`: they lie on her lap.
    pub fn advance(&mut self, ch: &Character, idle: bool, lap: bool, rng: &mut Rng, dt: f32) {
        for drum in &mut self.drum {
            if let Some(d) = drum {
                d.t += dt * if idle || lap { 1.0 } else { 4.0 };
            }
            *drum = drum.filter(|d| d.t * d.rate < d.times + 0.6);
        }
        if !idle {
            return;
        }
        self.next -= dt;
        if self.next <= 0.0 && self.rests() {
            let side = (rng.unit() < 0.7) as usize;
            self.tap(side, (2.0 + 4.0 * rng.unit()).floor(), DRUM, false);
            self.next = rng.between(ch.tuning.drum_every);
        }
    }

    /// Nothing is drumming.
    pub fn rests(&self) -> bool {
        self.drum.iter().all(Option::is_none)
    }

    /// Drum with this hand, all its fingers one after the other or the forefinger `alone`.
    pub fn tap(&mut self, side: usize, times: f32, rate: f32, alone: bool) {
        if self.drum[side].is_none() {
            let t = 0.0;
            self.drum[side] = Some(Drum {
                t,
                times,
                rate,
                alone,
            });
        }
    }

    /// How far (degrees) finger `f` of a hand is off the bar, drumming.
    fn lifted(&self, side: usize, f: usize) -> f32 {
        let Some(d) = self.drum[side].filter(|d| f == 0 || !d.alone) else {
            return 0.0;
        };
        // (from the little finger to the forefinger)
        let late = if d.alone {
            0.0
        } else {
            0.16 * (2 - f.min(2)) as f32
        };
        let u = d.t * d.rate - late;
        if u <= 0.0 || u >= d.times {
            0.0
        } else {
            30.0 * (PI * u.fract()).sin().powi(2)
        }
    }

    /// The rotations of the finger joints against the ones before them.
    pub fn set(
        &mut self,
        ch: &Character,
        side: usize,
        hold: Hold,
        seed: u32,
        time: f64,
        local: &mut [Quat],
    ) {
        let t = &ch.tuning;
        let grip = smoothstep(0.0, 1.0, hold.grip);
        let open = smoothstep(0.0, 1.0, hold.open);
        for (f, joints) in ch.body.fingers[side].iter().enumerate() {
            let len = finger(ch, side, f).map(|x| x.1).unwrap_or(0.05);
            let around = round_bar(ch, len, hold.bar);
            // relaxed: from the forefinger to the little finger more and more curled, and each
            // slowly wandering on its own
            let more = 1.0 + 0.32 * f as f32;
            let own = seed.wrapping_add((side * 8 + f) as u32);
            let drift =
                t.finger_drift * (noise(own, time * 0.23) + 0.5 * noise(own ^ 0x55, time * 0.61));
            for (k, &j) in joints.iter().enumerate() {
                let loose = t.finger_curl[k] * more + drift * (1.0 + 0.4 * k as f32);
                let loose = loose + hold.curl * (1.0 + 0.3 * k as f32)
                    - self.lifted(side, f) * (0.9 - 0.3 * k as f32);
                let loose = loose + (58.0 - loose) * hold.fist;
                // (letting go, the forefinger opens a little ahead of the others)
                let o = (open * (1.25 - 0.12 * f as f32)).min(1.0);
                let held = around[k] + (9.0 + 4.0 * k as f32 - around[k]) * o;
                // (never quite the same hold: only ever looser, the bar is in there)
                let held = held
                    - (1.1 + noise(own ^ 0x99, time * 0.37)) * t.finger_drift * 0.35
                    - self.lifted(side, f) * (1.0 - 0.45 * k as f32) * (1.0 - o);
                local[j] = curl(side, loose + (held - loose) * grip);
            }
        }
        if let Some(joints) = ch.body.thumb[side] {
            let loose = thumb(ch, side, joints, [[0.78, 0.5, 0.36], [0.88, 0.22, 0.42]]);
            let fist = thumb(ch, side, joints, [[0.6, 0.3, 0.75], [0.6, -0.5, 0.6]]);
            // hooked under the bar, opposite the fingers
            let held = thumb(ch, side, joints, [[0.02, 0.55, 0.85], [0.84, 0.45, 0.28]]);
            let spread = thumb(ch, side, joints, [[0.5, 0.82, 0.25], [0.75, 0.62, 0.2]]);
            for (k, &j) in joints.iter().enumerate() {
                let free = loose[k].slerp(fist[k], hold.fist);
                let held = held[k].slerp(spread[k], open.max(hold.thumb));
                local[j] = free.slerp(held, grip).normalize();
            }
        }
    }
}
