//! The tail: what it wants, for `chain` to follow.
//!
//! Standing it sways slowly in a wave that runs out to the canister, its pace and its width
//! drifting with noise that never repeats, now carried low, now alert; once in a while it flicks
//! or curls up at the end. Walking it swings against the hips, running it is lifted and streams.
//! It is late in a turn, swings up when she brakes. On a seat it lies in a coil round her that
//! the character's file gives joint by joint, and only breathes.

use super::chain::{self, Around, Chain, Links, Mover};
use super::clips::Sample;
use super::gait::Carriage;
use super::life::Osc;
use super::*;

pub(super) struct Tail {
    links: Option<Links>,
    chain: Chain,
    /// The sway's own phase (turns) and that of its slower up and down.
    phase: [f64; 2],
    walk: f32,
    run: f32,
    alert: f32,
    turn: f32,
    /// How far it is left behind in a turn, thrown up by a stop, and swings to and fro when she
    /// has stopped walking (degrees): each goes on for a while by itself.
    trail: Osc,
    thrown: Osc,
    after: Osc,
    /// The pull of the bus she stands in (m/s²) as she answers it.
    against: [Osc; 2],
    /// A flick under way: how long since it began and how far it goes (degrees, right positive).
    flick: Option<(f32, f32)>,
    next_flick: f32,
    /// A curl: how long since, how long in all, how far up and how far to the side.
    curl: Option<(f32, f32, f32, f32)>,
    next_curl: f32,
    seeds: [u32; 8],
    /// The coil it lies in, the one before it and how far it has come from there.
    coil: Option<usize>,
    coil_from: Option<usize>,
    coil_mix: f32,
    /// The caller's own turns, instead of the coil's.
    coil_own: Vec<(usize, Quat)>,
    dirs: Vec<Vec3>,
    pushes: Vec<Vec3>,
    speeds: Vec<Vec3>,
    stir: Stir,
}

/// The life in the coil: its end lies down differently now and then, flicks when she is startled
/// or cross, and all of it goes with her breath.
#[derive(Default)]
struct Stir {
    /// How far its end is raised (0 … 1) and to a side (-1 … 1), where that goes, and when next.
    at: [Osc; 2],
    to: [f32; 2],
    next: f32,
    /// Time until it may flick again, and whether something frightened her a moment ago.
    rest: f32,
    afraid: bool,
    much: f32,
}

/// The joints of the body as the model has them.
pub(super) fn at_rest(ch: &Character) -> Vec<Xf> {
    ch.joints
        .iter()
        .map(|j| Xf {
            p: j.rest,
            ..Xf::REST
        })
        .collect()
}

/// The swing with the steps, worked out against the springs: a chain that is told where to be
/// comes there late, every piece more than the one before it, and at a run not at all. The steps
/// are known, so it is given the pushes that take it along.
struct Led {
    /// A hundredth of a stride, in strides and in seconds.
    step: f32,
    dt: f32,
    /// The end of the piece before, seen from the root: that long ago, now and that long on.
    at: [Vec3; 3],
    speed: Vec3,
    root: [Vec3; 2],
    spin: Vec3,
}

impl Led {
    fn new(car: &Carriage) -> Led {
        let step = 0.01;
        let dt = step * TAU / car.rate.max(0.5);
        let r = [-step, 0.0, step].map(|p| car.tail_root(p));
        Led {
            step,
            dt,
            at: [Vec3::ZERO; 3],
            speed: Vec3::ZERO,
            root: [
                (r[2] - r[0]) / (2.0 * dt),
                (r[2] - r[1] * 2.0 + r[0]) / (dt * dt),
            ],
            spin: car.hips_spin(),
        }
    }

    /// The push the next piece needs (m/s²), see [`Chain::step`]; `up` is how it rises without
    /// the step.
    fn next(&mut self, car: &Carriage, spring: &Spring, s: f32, len: f32, up: f32) -> Vec3 {
        for (k, at) in self.at.iter_mut().enumerate() {
            let (side, more) = car.tail(s, (k as f32 - 1.0) * self.step);
            *at += towards(side, up + more) * len;
        }
        let [a, b, c] = self.at;
        let speed = (c - a) / (2.0 * self.dt);
        let w = spring.stiff[0] + (spring.stiff[1] - spring.stiff[0]) * s;
        let felt = (c - b * 2.0 + a) / (self.dt * self.dt)
            + self.root[1] * Vec3::new(spring.inertia[0], spring.inertia[0], spring.inertia[1]);
        // (the chain goes along with the turning hips, see there)
        let stray = speed - self.spin.cross(b);
        let push = felt
            + stray * (2.0 * spring.hold * w * (1.0 + 0.6 * stray.length()))
            + (speed + self.root[0]) * spring.drag
            + (speed - self.speed) * (2.0 * spring.damping * w);
        self.speed = speed;
        push.clamp_length_max(160.0)
    }
}

/// A direction by its lean to the side and its rise (degrees; none of either: straight back).
fn towards(side: f32, up: f32) -> Vec3 {
    let ((ls, lc), (us, uc)) = (side.to_radians().sin_cos(), up.to_radians().sin_cos());
    Vec3::new(ls, -lc * uc, lc * us)
}

impl Tail {
    pub fn new(ch: &Character, rng: &mut Rng) -> Tail {
        let t = &ch.tuning.tail;
        let n = ch.body.tail.len();
        let can = ch.body.canister.is_some();
        let links = (n >= 2)
            .then(|| {
                Links::new(&ch.joints, ch.body.tail.clone(), t.spring, |i| {
                    // (the last of the tube carries the canister's wide end)
                    if can && i + 2 == n {
                        (t.canister_radius + t.radius) * 0.5
                    } else if can && i + 1 == n {
                        t.canister_radius
                    } else {
                        t.radius
                    }
                })
            })
            .flatten()
            .map(|mut l| {
                l.over = ch
                    .body
                    .needle
                    .map(|k| (ch.end(k) - ch.joints[k].rest).length())
                    .unwrap_or(0.0);
                use solve::*;
                l.collide(
                    vec![
                        HIPS, WAIST, CHEST, THIGHS[0], THIGHS[1], SHINS[0], SHINS[1], SKULL,
                    ],
                    &capsules(ch, &at_rest(ch)),
                    &ch.joints,
                );
                // (its root grows out of the hips and drops down close behind them)
                l.free(&[0.06, 0.035, 0.012]);
                // (what it is late by in a turn it is told, see `trail`)
                l.along = 1.0;
                l.back = 3.0;
                l.rises = 4;
                l
            });
        Tail {
            links,
            chain: Chain::default(),
            phase: [rng.unit() as f64, rng.unit() as f64],
            walk: 0.0,
            run: 0.0,
            alert: 0.5,
            turn: 0.0,
            trail: Osc::default(),
            thrown: Osc::default(),
            after: Osc::default(),
            against: [Osc::default(); 2],
            flick: None,
            next_flick: rng.between(t.flick_every),
            curl: None,
            next_curl: rng.between(t.curl_every),
            seeds: std::array::from_fn(|_| (rng.unit() * 16_777_215.0) as u32),
            coil: None,
            coil_from: None,
            coil_mix: 1.0,
            coil_own: Vec::new(),
            dirs: Vec::new(),
            pushes: Vec::new(),
            speeds: Vec::new(),
            stir: Stir {
                next: rng.between(ch.tuning.coil_every),
                ..Default::default()
            },
        }
    }

    /// What moves the coil she sits in; `mood`: how frightened she is, and whether she is cross.
    #[allow(clippy::too_many_arguments)]
    pub fn feel(
        &mut self,
        ch: &Character,
        input: &CharacterInput,
        clip: &Sample,
        mood: (f32, bool),
        seated: bool,
        rng: &mut Rng,
        dt: f32,
    ) {
        let t = &ch.tuning;
        let s = &mut self.stir;
        s.much = t.coil_life * input.coil_stir.unwrap_or(1.0);
        s.next -= dt;
        if s.next <= 0.0 {
            s.next = rng.between(t.coil_every);
            // (up a little or down again, never pressed into what it lies on)
            s.to = [
                if rng.unit() < 0.35 { 0.0 } else { rng.unit() },
                rng.unit() * 2.0 - 1.0,
            ];
        }
        // a gesture that swings the tail is a stir here
        let ask = clip.tail();
        let asked = [
            ((ask.curl.abs() + ask.lift.abs()) / 60.0).min(1.0),
            (-ask.side / 40.0).clamp(-1.0, 1.0),
        ];
        s.rest -= dt;
        let afraid = mood.0 > 0.35;
        let startled = afraid && !s.afraid;
        if seated && (startled || mood.1 && s.rest <= 0.0) {
            s.at[0].kick(9.0 + 4.0 * rng.unit());
            s.at[1].kick(if rng.unit() < 0.5 { -14.0 } else { 14.0 });
            s.rest = 0.7 + 2.6 * rng.unit() * rng.unit();
        }
        s.afraid = afraid;
        if startled && !seated {
            // (it goes up like a cat's)
            self.thrown.kick(210.0);
            self.next_flick = 0.0;
        }
        for k in 0..2 {
            s.at[k].go(s.to[k] * 0.7 + asked[k] * 0.6, [4.6, 3.7][k], t.tail.settle, dt);
            s.at[k].x = s.at[k].x.clamp(-1.6, 1.6);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn advance(
        &mut self,
        ch: &Character,
        pose: &Pose,
        car: &Carriage,
        input: &CharacterInput,
        clip: &Sample,
        mover: &Mover,
        was: &[Xf],
        joints: &mut [Xf],
        rng: &mut Rng,
        time: f64,
        dt: f32,
    ) {
        let Some(links) = self.links.take() else {
            return;
        };
        self.wish(
            ch,
            &links,
            pose,
            car,
            clip,
            mover.turn,
            if input.bus == Bus::None {
                Vec2::ZERO
            } else {
                input.accel.truncate()
            },
            joints[links.anchor].r,
            rng,
            time,
            dt,
        );
        self.choose_coil(ch, input, dt);
        let sit = pose.sit;
        if sit < 1.0 {
            let now = solve::capsules(ch, joints);
            if !self.chain.started() || mover.first() {
                // out of the coil it lay in, or in the shape it wants
                if self.coil.is_some() && sit > 0.5 {
                    self.lie(ch, &links, joints, 1.0, pose.breath, time);
                    self.chain.start_from(&links, joints[links.anchor], joints);
                } else {
                    self.chain.start(&links, joints[links.anchor], &self.dirs);
                }
            } else if input.detail == Detail::Far || dt > chain::LONGEST || mover.anew {
                // (after a hitch of the game it is where she would have it by now, and when she
                // is set down another way round it was never anywhere else)
                self.chain
                    .start_going(&links, joints[links.anchor], &self.dirs, &self.speeds);
            } else {
                self.chain.carry(&mover.carry);
                let mut before = mover.carry.then(&was[links.anchor]);
                let mut old: Vec<_> = solve::capsules(ch, was)
                    .iter()
                    .map(|c| c.carried(&mover.carry))
                    .collect();
                if let Some(leap) = mover.leap(&before, &joints[links.anchor]) {
                    before = leap.then(&before);
                    if chain::far(&leap) {
                        // (she was brought round in one frame: so is it, at rest, and no leg
                        // sweeps through it on its way)
                        self.chain.start(&links, before, &self.dirs);
                        old.clone_from(&now);
                    } else {
                        self.chain.carry(&leap);
                    }
                }
                let floor = self.floor(pose, input);
                let mut around = now.clone();
                for &f in &mover.steps {
                    for ((a, o), n) in around.iter_mut().zip(&old).zip(&now) {
                        *a = o.towards(n, f);
                    }
                    let a = Around {
                        anchor: before.towards(&joints[links.anchor], f),
                        capsules: &around,
                        floor,
                        pull: -input.accel,
                        push: &self.pushes,
                    };
                    self.chain.step(&links, &a, &self.dirs);
                }
            }
            self.chain.place(&links, joints, mover.on());
        }
        if sit > 0.0 {
            self.lie(ch, &links, joints, sit, pose.breath, time);
            if sit >= 1.0 {
                self.chain = Chain::default();
            }
        }
        self.links = Some(links);
    }

    /// Height of the floor under the root and under the end of the tail, in the person's frame.
    fn floor(&self, pose: &Pose, input: &CharacterInput) -> [f32; 2] {
        let here = pose.body_floor;
        let (Some(_), Some(tip)) = (input.pose.floor, self.chain.x.last()) else {
            return [here.min(0.0), 0.0f32.min(here)];
        };
        let h = input.pose.heading.to_radians();
        let (s, c) = (h.sin(), h.cos());
        let (x, y) = (tip.x as f64, tip.y as f64);
        let at = input.pose.origin.truncate() + DVec2::new(x * c + y * s, -x * s + y * c);
        let z = Pose::sample_floor(&input.pose, at, input.pose.origin.z);
        [here, ((z - input.pose.origin.z) as f32).clamp(-1.0, 0.7)]
    }

    /// The direction every piece should have now, as seen from the hips.
    #[allow(clippy::too_many_arguments)]
    fn wish(
        &mut self,
        ch: &Character,
        links: &Links,
        pose: &Pose,
        car: &Carriage,
        clip: &Sample,
        turn: f32,
        bus: Vec2,
        hips: Quat,
        rng: &mut Rng,
        time: f64,
        dt: f32,
    ) {
        let t = &ch.tuning.tail;
        let ask = clip.tail();
        let run_to = car.key.tail_run * pose.walk;
        self.run += (run_to - self.run) * ease_k(dt, 0.35);
        self.walk += (pose.walk * (1.0 - run_to) - self.walk) * ease_k(dt, 0.4);
        self.turn += (turn.clamp(-360.0, 360.0) - self.turn) * ease_k(dt, 0.12);
        let behind = (self.turn * t.turn_lag).clamp(-t.turn_max, t.turn_max);
        self.trail.go(behind, 9.0, t.settle, dt);
        self.thrown
            .go((-pose.accel).clamp(-4.0, 6.0) * 3.0, 5.6, t.settle, dt);
        // (the bus pulls at her: the tail goes out on the other side, straight back when it brakes
        // and closer when it sets off)
        for (o, to) in self.against.iter_mut().zip([bus.x, bus.y]) {
            o.go(to.clamp(-3.5, 3.5), 8.0, t.settle, dt);
        }
        let [bend, brake] = self.against.map(|o| o.x);
        if car.walk > 0.6 && pose.gait {
            let (now, soon) = (car.tail(1.0, 0.0).0, car.tail(1.0, 0.01).0);
            self.after.x = now;
            self.after.v = ((soon - now) * car.rate / (0.01 * TAU)).clamp(-160.0, 160.0);
        } else {
            self.after.go(0.0, 3.7, t.settle, dt);
        }
        let seed = self.seeds;
        let wave = |k: usize, rate: f64| noise(seed[k], time * rate);
        let (walk, run) = (self.walk, self.run);
        let still = (1.0 - walk - run).clamp(0.0, 1.0);
        let alert_to = (0.5 + 0.85 * wave(0, 0.052)).clamp(0.0, 1.0);
        self.alert += (alert_to - self.alert) * ease_k(dt, 1.0);
        let rate = t.sway_rate * (1.0 + 0.45 * wave(1, 0.071)) * ask.speed;
        self.phase[0] = (self.phase[0] + (rate * dt) as f64) % 4096.0;
        self.phase[1] =
            (self.phase[1] + (rate * 0.618 * (1.0 + 0.3 * wave(2, 0.063)) * dt) as f64) % 4096.0;
        let ph = [
            self.phase[0].fract() as f32 * TAU,
            self.phase[1].fract() as f32 * TAU,
        ];
        let sway =
            t.sway * (0.74 + 0.36 * wave(3, 0.087)) * ask.sway * (1.0 - 0.72 * walk - 0.6 * run);

        // --- now and then something quicker
        let quick = if pose.sit > 0.0 { 0.0 } else { 1.0 };
        self.next_flick -= dt * quick * (0.5 + 0.5 * ask.speed);
        if self.next_flick <= 0.0 && self.flick.is_none() {
            let side = if rng.unit() < 0.5 { -1.0 } else { 1.0 };
            self.flick = Some((0.0, side * t.flick * (0.6 + 0.5 * rng.unit())));
            // (often a second one right after)
            self.next_flick = if rng.unit() < 0.28 {
                1.1 * t.flick_time + 0.4 * rng.unit()
            } else {
                rng.between(t.flick_every)
            };
        }
        self.next_curl -= dt * quick * still;
        if self.next_curl <= 0.0 && self.curl.is_none() {
            let to_side = (rng.unit() - 0.5) * 60.0;
            self.curl = Some((
                0.0,
                1.8 + 2.4 * rng.unit(),
                t.curl * (0.55 + 0.45 * rng.unit()),
                to_side,
            ));
            self.next_curl = rng.between(t.curl_every);
        }
        if let Some(f) = &mut self.flick {
            f.0 += dt;
        }
        if let Some(c) = &mut self.curl {
            c.0 += dt * (1.0 + 3.0 * (1.0 - still));
        }
        self.flick = self.flick.filter(|f| f.0 < t.flick_time * 1.6);
        self.curl = self.curl.filter(|c| c.0 < c.1);

        let mut led = Led::new(car);
        let (lift, curl_up) = (car.key.tail_lift * pose.walk, car.key.tail_curl * pose.walk);
        let level = solve::heading(hips);
        let n = links.len();
        self.dirs.clear();
        self.pushes.clear();
        self.speeds.clear();
        for i in 0..n {
            let s = (i + 1) as f32 / n as f32;
            // (the shapes are given for thirteen pieces, whatever the model has)
            let at = i as f32 * (TAIL_SEGMENTS - 1) as f32 / (n - 1).max(1) as f32;
            let shape = |a: &[f32; TAIL_SEGMENTS]| {
                let k = (at as usize).min(TAIL_SEGMENTS - 1);
                let l = (k + 1).min(TAIL_SEGMENTS - 1);
                a[k] + (a[l] - a[k]) * (at - k as f32)
            };
            let stand = shape(&t.ease) + (shape(&t.alert) - shape(&t.ease)) * self.alert;
            let mut up = stand * still + shape(&t.walk) * walk + shape(&t.run) * run;
            let mut side = 0.0f32;
            // standing: the wave, the wander, a shiver of life
            side += sway * s.powf(1.15) * (ph[0] - t.sway_wave * s).sin();
            up += sway * 0.34 * s * (ph[1] - t.sway_wave * 0.8 * s).sin();
            let loose = 0.35 + 0.65 * still;
            side += t.wander[0] * s * wave(4, 0.093) * loose;
            up += t.wander[1] * s * wave(5, 0.117) * loose;
            side += 2.4 * s * noise(seed[6], time * 0.83 - s as f64 * 1.3);
            up += 2.0 * s * noise(seed[7], time * 0.71 - s as f64 * 1.1);
            // with the steps, see `Led`
            let (step_side, step_up) = car.tail(s, 0.0);
            // (an elbow that sticks out has its room)
            side -= t.elbow_room * car.held * car.key.arm_held * car.walk * s;
            self.pushes
                .push(led.next(car, &t.spring, s, links.lens[i], up));
            self.speeds.push(led.speed);
            up += step_up;
            side += step_side;
            side += self.after.x * s * (1.0 - smoothstep(0.1, 0.6, car.walk));
            // left behind in a turn, thrown up when she brakes
            let trail = self.trail.x * smoothstep(0.0, 0.42, s);
            up += self.thrown.x * s;
            side += bend * 10.0 * s;
            up = if brake < 0.0 {
                up * (1.0 + 0.11 * brake).max(0.4)
            } else {
                up + brake * 5.0 * s
            };
            if let Some((ft, far)) = self.flick {
                let u = (ft / t.flick_time - 0.5 * s).clamp(0.0, 1.0);
                // (dragged round in a sharp turn it is at the end of its bend already)
                let free = 1.0 - 0.8 * smoothstep(12.0, 40.0, self.trail.x.abs());
                side += far
                    * free
                    * s.powf(0.8)
                    * (PI * u).sin()
                    * (TAU * u).sin()
                    * 1.3
                    * (1.0 - 0.4 * run);
            }
            if let Some((ct, len, far, aside)) = self.curl {
                let on = smoothstep(0.0, 0.7, ct) * smoothstep(0.0, 0.9, len - ct);
                let tip = ((s - 0.4) / 0.6).max(0.0).powf(1.2);
                up += far * tip * on;
                side += aside * tip * on;
            }
            // what a gesture asks: `lift` bends the root up, `curl` the rest, `side` to her left
            up += (ask.lift + lift) * ((i + 1) as f32 / 4.0).min(1.0);
            up += (ask.curl + curl_up) * ((i as f32 - 3.0) / 8.0).clamp(0.0, 1.0);
            side -= ask.side * ((i + 1) as f32 / 12.0).min(1.0);
            // the root goes with the hips, the rest is carried level
            let to_level = (i as f32 / 5.0).min(1.0) * 0.8;
            side -= car.tail_with_hips(up, 1.0 - to_level);
            let dir = Quat::from_rotation_z(trail.to_radians())
                * towards(side.clamp(-78.0, 78.0), up.clamp(-88.0, 215.0));
            let frame = hips.slerp(level, to_level);
            self.dirs
                .push((hips.inverse() * (frame * dir)).normalize_or(links.dirs[i]));
        }
    }

    fn choose_coil(&mut self, ch: &Character, input: &CharacterInput, dt: f32) {
        let name = input.coil.unwrap_or(&ch.tuning.default_coil);
        let want = ch
            .coils
            .iter()
            .position(|c| c.name == name)
            .or(if ch.coils.is_empty() { None } else { Some(0) });
        // (one change after the other: it is laid from the coil it lies in, not from half way)
        if want != self.coil && (self.coil_mix >= 1.0 || self.coil.is_none()) {
            self.coil_from = self.coil;
            self.coil = want;
            self.coil_mix = if self.coil_from.is_some() { 0.0 } else { 1.0 };
        }
        self.coil_mix = approach(self.coil_mix, 1.0, dt / 1.6);
        let own = input.coil_turns.unwrap_or(&[]);
        if self.coil_own != own {
            self.coil_own = own.to_vec();
        }
    }

    /// Lay the tail into its coil, by how far she sits: the root first, the canister last.
    fn lie(
        &self,
        ch: &Character,
        links: &Links,
        joints: &mut [Xf],
        sit: f32,
        breath: f32,
        time: f64,
    ) {
        let Some(coil) = self.coil.and_then(|k| ch.coils.get(k)) else {
            return;
        };
        let from = self.coil_from.and_then(|k| ch.coils.get(k)).unwrap_or(coil);
        let turn_in = |c: &clips::Coil, k: usize| {
            c.turns
                .iter()
                .find(|t| t.0 == k)
                .map(|t| t.1)
                .unwrap_or(Quat::IDENTITY)
        };
        let mix = smoothstep(0.0, 1.0, self.coil_mix);
        let n = links.len();
        // (all rotations against the joint before as they are now, before any is changed)
        let free: Vec<Quat> = links
            .joints
            .iter()
            .enumerate()
            .map(|(i, &k)| {
                (joints[if i == 0 {
                    links.anchor
                } else {
                    links.joints[i - 1]
                }]
                .r
                .inverse()
                    * joints[k].r)
                    .normalize()
            })
            .collect();
        let lain: Vec<Quat> = (links.joints.iter().enumerate())
            .map(|(i, &k)| {
                let s = i as f32 / (n - 1).max(1) as f32;
                let own = self
                    .coil_own
                    .iter()
                    .find(|t| t.0 == k && t.1.is_finite())
                    .map(|t| t.1.normalize());
                let lain = own.unwrap_or_else(|| turn_in(from, k).slerp(turn_in(coil, k), mix));
                free[i]
                    .slerp(lain, smoothstep(0.35 * s, 0.65 + 0.35 * s, sit))
                    .normalize()
            })
            .collect();
        // --- still first, then with the life in it, and that no further than there is room
        let anchor = joints[links.anchor];
        let mut lay = |much: f32| -> Vec<Vec3> {
            let mut up = anchor;
            let mut rest = ch.joints[links.anchor].rest;
            let mut ends = Vec::with_capacity(n);
            for (i, &k) in links.joints.iter().enumerate() {
                let r = (up.r * lain[i]).normalize();
                let x = Xf {
                    r: (self.stirred(i, n, r * links.dirs[i], breath, time, much) * r).normalize(),
                    p: up.point(ch.joints[k].rest - rest),
                };
                ends.push(x.p + x.r * links.dirs[i] * links.lens[i]);
                joints[k] = x;
                up = x;
                rest = ch.joints[k].rest;
            }
            ends
        };
        let much = self.stir.much * smoothstep(0.6, 1.0, sit);
        let still = lay(0.0);
        if much > 0.0 {
            let far = |ends: &[Vec3]| {
                ends.iter()
                    .zip(&still)
                    .map(|(a, b)| (*a - *b).length())
                    .fold(0.0, f32::max)
            };
            let room = ch.tuning.coil_room;
            let gone = far(&lay(much));
            if gone > room {
                lay(much * room / gone * 0.98);
            }
        }
    }

    /// The turn (seen from the person) piece `i` of `n`, that points along `dir`, has besides what
    /// the coil gives it.
    fn stirred(&self, i: usize, n: usize, dir: Vec3, breath: f32, time: f64, much: f32) -> Quat {
        if much <= 0.0 {
            return Quat::IDENTITY;
        }
        let from_end = (n - 1 - i) as f32;
        let end = (1.0 - from_end / 5.0).max(0.0);
        let own = |c: usize, rate: f64| noise(self.seeds[c] ^ i as u32, time * rate);
        // (round her it gives with her breath, its end lives by itself)
        let round = 0.32 * breath.sin() * (1.0 - end) * (i > 2) as u8 as f32;
        let side =
            round + 0.16 * own(4, 0.31) + end * (0.95 * self.stir.at[1].x + 0.5 * own(5, 0.43));
        let up = 0.1 * own(6, 0.23)
            + end * (1.2 * self.stir.at[0].x + 0.35 * (0.5 + 0.5 * own(7, 0.37)));
        let over = dir.cross(Vec3::Z).normalize_or(Vec3::X);
        Quat::from_rotation_z((side * much).to_radians())
            * Quat::from_axis_angle(over, (up * much).to_radians())
    }
}

#[cfg(test)]
impl Tail {
    /// Nothing quick by itself, no flick and no curl (for tests).
    pub fn no_quick(&mut self) {
        (self.flick, self.curl) = (None, None);
        (self.next_flick, self.next_curl) = (9.0, 9.0);
    }

    /// Curl its end up at the next moment (for tests).
    pub fn curl_now(&mut self) {
        self.next_curl = 0.0;
    }
}
