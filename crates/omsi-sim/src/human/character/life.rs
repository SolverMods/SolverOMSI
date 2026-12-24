//! What keeps her alive whatever she does: nobody stands, sits or walks like a picture.
//!
//! - Breath, quicker and deeper after a run and calming down again.
//! - Standing she rests on one leg, then on the other, or on both, every few seconds: the hip
//!   goes out over the leg that carries, the free foot is often put down somewhere else.
//! - On a seat she shifts now and then: back into it, up straight, a little to one side.
//! - In a bus that goes she stands with knees and hips that give, and swings with its pull.
//! - Her body has weight: it leans into setting off and into a bend, sinks and swings on when
//!   she stops, the arms after it, and in a turn the head goes first, then the chest, then the
//!   hips.
//! - And everything drifts a little, all of it at rates without a common measure.
//!
//! All of it goes through damped springs, so nothing starts or stops from one frame to the next.

use super::*;

/// A damped spring that follows a value: `w` how fast (radians/s), `z` how much of its swing is
/// damped (1: none left).
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Osc {
    pub x: f32,
    pub v: f32,
}

impl Osc {
    pub fn go(&mut self, to: f32, w: f32, z: f32, dt: f32) {
        // (short steps: it is the same swing at any frame rate)
        let n = (dt * 120.0).ceil().clamp(1.0, 40.0);
        let h = dt / n;
        for _ in 0..n as usize {
            self.v += ((to - self.x) * w * w - self.v * 2.0 * z * w) * h;
            self.x += self.v * h;
        }
    }

    pub fn kick(&mut self, v: f32) {
        self.v += v;
    }
}

/// How long a shoulder takes to go round once (s).
const ROLL: f32 = 1.3;

/// Which leg she stands on: -1 the left, 1 the right, 0 both.
type Leg = i8;

pub(super) struct Life {
    seeds: [u32; 12],
    breath: f32,
    /// Where her weight is on its way round over the feet (radians).
    round: f32,
    /// Out of breath (0 … 1).
    pub effort: f32,
    // --- standing
    leg: Leg,
    next_leg: f32,
    shift: Osc,
    /// Foot to put down elsewhere once the weight is off it: which, where, and in how long.
    step: Option<(usize, Vec2, f32)>,
    // --- seated
    seat: [Osc; 3],
    seat_to: Vec3,
    next_seat: f32,
    /// Her hips on it, when nothing keeps her at a wheel: aside and ahead (m), turned and tilted
    /// (degrees); and how far she is off it for a moment.
    slid: [Osc; 4],
    slid_to: [f32; 4],
    heave: Osc,
    /// A shoulder rolled up and back: since when (s), or it is not.
    rolls: [Option<f32>; 2],
    // --- standing in a bus: its pull as it goes through her
    ride: [Osc; 2],
    road: f32,
    // --- momentum
    speed: f32,
    lean: Osc,
    sink: Osc,
    arms: [Osc; 2],
    bank: f32,
    lead: [f32; 3],
    /// Tilt and nod the face asks for.
    head: [Osc; 2],
    shrug: Osc,
    /// Seconds nothing has happened to her.
    pub idle: f32,
    /// Seen from the person's frame, for the solver: see [`Moves`].
    pub now: Moves,
}

/// What it comes to this frame (degrees and metres; yaw clockwise from above, roll with the
/// right side down, lean forward).
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Moves {
    pub hips: Vec3,
    pub shift: Vec3,
    pub chest: Vec3,
    pub neck: Vec3,
    /// The shoulders up, and forward.
    pub shoulders: [Vec2; 2],
    /// The arms swinging on, forward and outward.
    pub arms: [Vec2; 2],
    /// The knees out and in, and the elbows.
    pub knees: [f32; 2],
    pub elbows: [f32; 2],
    /// The leg she stands on: see [`Leg`].
    pub leg: Leg,
}

impl Life {
    pub fn new(ch: &Character, rng: &mut Rng) -> Life {
        let t = &ch.tuning;
        Life {
            seeds: std::array::from_fn(|_| (rng.unit() * 16_777_215.0) as u32),
            breath: rng.unit() * TAU,
            round: rng.unit() * TAU,
            effort: 0.0,
            leg: 0,
            next_leg: t.weight_every[0] * (0.3 + 0.5 * rng.unit()),
            shift: Osc::default(),
            step: None,
            seat: [Osc::default(); 3],
            seat_to: Vec3::ZERO,
            slid: [Osc::default(); 4],
            slid_to: [0.0; 4],
            heave: Osc::default(),
            rolls: [None; 2],
            ride: [Osc::default(); 2],
            road: 0.0,
            next_seat: rng.between(t.seat_shift_every),
            speed: 0.0,
            lean: Osc::default(),
            sink: Osc::default(),
            arms: [Osc::default(); 2],
            bank: 0.0,
            lead: [0.0; 3],
            head: [Osc::default(); 2],
            shrug: Osc::default(),
            idle: 0.0,
            now: Moves::default(),
        }
    }

    /// Before the pose is worked out: the breath, the weight and the feet it is to have.
    pub fn stand(
        &mut self,
        ch: &Character,
        pose: &mut Pose,
        rig: &Rig,
        rng: &mut Rng,
        time: f64,
        dt: f32,
    ) {
        let t = &ch.tuning;
        let standing = pose.sit <= 0.0 && !pose.gait && pose.walk < 0.1;
        // --- breath: a breath in four seconds, two in a second and a half after a run
        let hard = smoothstep(2.4, 3.6, pose.speed) * pose.walk;
        self.effort +=
            (hard - self.effort) * ease_k(dt, if hard > self.effort { 5.0 } else { 13.0 });
        let long = (4.3 + (1.35 - 4.3) * self.effort.powf(0.7))
            * (1.0 + 0.16 * noise(self.seeds[0], time * 0.083));
        self.breath = (self.breath + dt * TAU / long) % (TAU * 64.0);
        // (in quicker than out)
        pose.breath = self.breath + 0.38 * self.breath.sin();

        // --- the ways of standing of a passer-by are not hers
        pose.fidget_t = 1e3;
        pose.shift_t = 1e3;
        if standing {
            self.next_leg -= dt;
            if self.next_leg <= 0.0 && self.step.is_none() && pose.feet.iter().all(|f| f.planted) {
                self.next_leg = rng.between(t.weight_every);
                let r = rng.unit();
                // (never the same again: most often over to the other leg)
                let next = match self.leg {
                    0 => {
                        if r < 0.5 {
                            -1
                        } else {
                            1
                        }
                    }
                    l => {
                        if r < 0.72 {
                            -l
                        } else {
                            0
                        }
                    }
                };
                self.leg = next;
                let free = match next {
                    0 => (rng.unit() < 0.5) as usize,
                    l => (l < 0) as usize,
                };
                if rng.unit() < t.replant {
                    // (in a bus that goes she stands wider)
                    let wide = if pose.hold > 0.3 {
                        rng.between([0.02, 0.06])
                    } else if next == 0 {
                        rng.between([-0.01, 0.03])
                    } else {
                        rng.between([0.0, 0.055])
                    };
                    let ahead = if next == 0 {
                        rng.between([-0.03, 0.03])
                    } else {
                        rng.between([-0.035, 0.1])
                    };
                    self.step = Some((free, Vec2::new(SIDE[free] * wide, ahead) * rig.scale, 0.28));
                }
            }
        } else {
            // (out of a walk she comes to stand on both, and soon on one)
            self.leg = 0;
            self.next_leg = self.next_leg.min(1.2 + t.weight_every[0] * 0.4);
            self.step = None;
        }
        if let Some((side, to, wait)) = &mut self.step {
            *wait -= dt;
            if *wait <= 0.0 && pose.feet.iter().all(|f| f.planted) {
                let (side, to) = (*side, *to);
                pose.fidget[side] = to;
                pose.step_aside(rig, side, 0.36, 0.035 * rig.scale);
                self.step = None;
            }
        }
        // (nobody stands still: the weight goes round and round over the feet, never through a
        // moment of rest)
        self.round = (self.round
            + dt * TAU / (4.7 * (1.0 + 0.22 * noise(self.seeds[3], time * 0.061))))
            % (TAU * 64.0);
        let quiet = 0.008 * noise(self.seeds[1], time * 0.37)
            + 0.0045 * noise(self.seeds[2], time * 0.93)
            + 0.0075 * t.drift * self.round.sin();
        // (into the pose at once, then only what never stops)
        self.shift
            .go(self.leg as f32 * t.weight_shift, 8.5, 0.68, dt);
        pose.shift = (self.shift.x + quiet) * rig.scale;
        pose.shift_to = pose.shift;
    }

    /// Everything else, once the pose has moved on. `head`: the tilt and nod the face goes with
    /// (degrees), `fright` 0 … 1.
    #[allow(clippy::too_many_arguments)]
    pub fn advance(
        &mut self,
        ch: &Character,
        pose: &Pose,
        input: &CharacterInput,
        head: Vec2,
        fright: f32,
        rng: &mut Rng,
        time: f64,
        dt: f32,
    ) {
        let t = &ch.tuning;
        let seed = self.seeds;
        let n = |k: usize, rate: f64| noise(seed[k], time * rate);
        // (hands on a wheel hold her where she is)
        let free = 1.0 - pose.grip.clamp(0.0, 1.0);
        let still = 1.0 - pose.walk;
        let on_foot = 1.0 - smoothstep(0.0, 0.7, pose.sit);
        let seated = smoothstep(0.6, 1.0, pose.sit);
        self.idle = if pose.gait
            || input.bus == Bus::Moving
            || input.shock > 0.1
            || input.face.talking.is_some()
            || input.boarding
        {
            0.0
        } else {
            self.idle + dt
        };

        // --- momentum: a change of speed is a push, the same one at any frame rate
        let h = input.pose.heading.to_radians();
        let ahead = input.pose.velocity.dot(DVec2::new(h.sin(), h.cos())) as f32;
        let push = if pose.sit > 0.0 {
            0.0
        } else {
            (ahead - self.speed).clamp(-4.0, 4.0)
        };
        self.speed = ahead;
        self.lean.kick(push * 58.0 * t.weight);
        self.lean.go(0.0, 6.6, 0.3, dt);
        self.sink.kick(if push < 0.0 {
            push * 0.16 * t.weight
        } else {
            0.0
        });
        self.sink.go(0.0, 8.5, 0.42, dt);
        for (side, a) in self.arms.iter_mut().enumerate() {
            // (a pendulum left behind, and each arm its own)
            a.kick(-push * 62.0 * t.weight * (1.0 + 0.12 * SIDE[side]));
            a.go(0.0, 5.6 + 0.5 * side as f32, 0.24, dt);
            a.x = a.x.clamp(-38.0, 38.0);
        }
        // --- a turn: the head first, the hips last, the whole body leaning into it
        let turn = pose.turn.clamp(-260.0, 260.0) * on_foot;
        let go = pose.walk;
        let want = [
            (turn * 0.2).clamp(-34.0, 34.0) * (0.35 + 0.65 * go),
            (turn * 0.06).clamp(-9.0, 9.0) * go,
            (-turn * 0.085).clamp(-15.0, 15.0) * go,
        ];
        for ((x, to), late) in self.lead.iter_mut().zip(want).zip([0.06, 0.16, 0.24]) {
            *x += (to - *x) * ease_k(dt, late);
        }
        let bend = (ahead * turn.to_radians() / 9.81).atan().to_degrees() * 0.5 * t.weight;
        self.bank += (bend.clamp(-11.0, 11.0) * go - self.bank) * ease_k(dt, 0.2);

        // --- on a seat
        if seated > 0.0 {
            self.next_seat -= dt;
            if self.next_seat <= 0.0 {
                self.next_seat = rng.between(t.seat_shift_every);
                let r = |rng: &mut Rng| rng.unit() * 2.0 - 1.0;
                self.seat_to =
                    Vec3::new(r(rng) * 5.0, r(rng) * 4.2, -4.5 + 7.5 * rng.unit()) * t.seat_shift;
                self.slid_to = [
                    r(rng) * 0.014,
                    0.012 * rng.unit(),
                    r(rng) * 3.0,
                    r(rng) * 2.0,
                ]
                .map(|v| v * t.seat_shift);
                self.heave.kick(0.07 * t.seat_shift * free);
                // (often she rolls a shoulder at it, or both)
                let which = rng.unit();
                for (side, roll) in self.rolls.iter_mut().enumerate() {
                    if which < 0.2 || (which < 0.6 && (which < 0.4) == (side == 0)) {
                        *roll = Some(-0.15 * side as f32);
                    }
                }
            }
        }
        for k in 0..3 {
            self.seat[k].go(self.seat_to[k] * seated, 3.4, 0.7, dt);
        }
        for (o, to) in self.slid.iter_mut().zip(self.slid_to) {
            o.go(to * seated * free, 4.2, 0.75, dt);
        }
        self.heave.go(0.0, 8.0, 0.6, dt);
        for roll in &mut self.rolls {
            *roll = roll.map(|s| s + dt).filter(|s| *s < ROLL && seated > 0.0);
        }

        // --- standing in a bus: she goes with its pull, and knees and hips give
        let in_bus = input.bus != Bus::None;
        let pull = if in_bus {
            -input.accel.truncate().clamp_length_max(4.0)
        } else {
            Vec2::ZERO
        };
        for (o, to) in self.ride.iter_mut().zip([pull.x, pull.y]) {
            o.go(to * on_foot, 6.0, 0.4, dt);
        }
        let rolls = if input.bus == Bus::Moving {
            on_foot
        } else {
            0.0
        };
        self.road += (rolls - self.road) * ease_k(dt, 0.5);
        for (o, to) in self.head.iter_mut().zip([head.x, head.y]) {
            o.go(to, 9.0, 0.62, dt);
        }
        self.shrug.go(
            fright,
            if fright > self.shrug.x { 24.0 } else { 5.0 },
            0.8,
            dt,
        );

        // --- and all together
        let d = t.drift;
        let breath = pose.breath.sin();
        let deep = 0.8 + 1.7 * self.effort;
        let (lean, bank) = (self.lean.x, self.bank);
        let leg = self.shift.x / t.weight_shift.max(0.01) * still * on_foot;
        let quiet = 0.45 + 0.55 * still;
        let aloud = input.face.talking.unwrap_or(0.0).clamp(0.0, 1.0);
        let ride = Vec2::new(self.ride[0].x, self.ride[1].x) * t.weight;
        let give = ride.length();
        let jolts = self.road * (0.6 + 0.4 * n(5, 0.13));
        let slid = self.slid.map(|o| o.x);
        let m = &mut self.now;
        m.leg = self.leg;
        m.hips = Vec3::new(
            self.lead[2] + d * (1.4 * n(3, 0.19) + leg * 3.0) * still + slid[2],
            // (the hip out over the leg that carries: the other side drops)
            bank * 0.35 - leg * t.weight_roll + d * 0.7 * n(4, 0.27) * still * on_foot + slid[3]
                - ride.x * 1.3,
            0.25 * lean + self.seat[2].x * 0.3 - ride.y * 1.5,
        );
        let height = ch.rig.hip[1].z;
        m.shift = Vec3::new(
            bank.to_radians().sin() * height * 0.55 + slid[0] + ride.x * 0.013,
            lean * 0.0032
                + d * (0.008 * n(5, 0.31) + 0.004 * n(4, 0.79) + 0.0075 * self.round.cos())
                    * still
                    * on_foot
                + slid[1]
                + ride.y * 0.012,
            // (the knees take the road's bumps)
            self.sink.x.clamp(-0.06, 0.03) + self.heave.x
                - 0.013 * give
                - jolts * (0.012 + 0.005 * n(6, 1.3) + 0.003 * n(7, 2.9)),
        );
        m.chest = Vec3::new(
            self.lead[1] + self.seat[0].x + d * 1.9 * n(6, 0.17) * quiet,
            bank + self.seat[1].x
                + leg * t.weight_roll * 0.45
                + d * (1.2 * n(7, 0.13) + (0.62 + 0.83 * seated) * (self.round * 0.73).sin())
                    * quiet,
            lean + self.seat[2].x + d * (0.62 + 0.83 * seated) * (self.round * 0.73).cos() * quiet
                - 0.75 * deep * breath
                + d * 0.9 * n(8, 0.29) * quiet
                - (6.0 + 5.0 * on_foot) * self.shrug.x,
        );
        m.neck = Vec3::new(
            self.lead[0] + d * (2.6 * n(9, 0.27) + 1.5 * n(10, 0.71)) * quiet,
            self.head[0].x - bank * 0.5 + d * 4.6 * n(11, 0.21) * quiet,
            // (up is less of a lean)
            -self.head[1].x
                + 0.35 * deep * breath
                + d * (1.7 * n(0, 0.33) + 0.6 * n(1, 0.89)) * quiet
                + aloud * 3.5 * n(2, 1.7)
                + 7.0 * self.shrug.x,
        );
        for side in 0..2 {
            let own = |k: usize, rate: f64| noise(seed[k] ^ (0x51 + side as u32), time * rate);
            let s = SIDE[side];
            m.shoulders[side] = Vec2::new(
                0.9 * deep * breath + d * 1.3 * own(0, 0.16) + (9.0 + 6.0 * on_foot) * self.shrug.x
                    - s * leg * 1.6,
                d * 1.5 * own(1, 0.22) * quiet,
            );
            if let Some(at) = self.rolls[side] {
                let u = (at / ROLL).clamp(0.0, 1.0);
                let on = (PI * u).sin().powi(2);
                m.shoulders[side] += Vec2::new(7.5 * on, 7.0 * on * (TAU * u).cos()) * d.min(1.0);
            }
            // (hanging arms go on when the body stops, and out in a spin)
            m.arms[side] = Vec2::new(
                self.arms[side].x + 9.0 * self.shrug.x + ride.y * 3.0,
                (turn.abs() * 0.022).min(6.0)
                    + d * 1.2 * own(2, 0.24) * still
                    + 7.0 * self.shrug.x
                    + 2.6 * give,
            );
            m.knees[side] = d
                * seated
                * (1.5 * own(3, 0.12)
                    + free * (3.0 * own(6, 0.16) + 0.9 * (self.round * 0.61 + side as f32).sin()));
            m.elbows[side] = d * (2.6 * own(4, 0.14) + 1.0 * own(5, 0.43)) * seated;
        }
    }
}
