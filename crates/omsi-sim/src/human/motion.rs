//! How a person moves from frame to frame: the gait with its planted and swinging feet,
//! sitting, reaching, looking round, and landing on the floor below.

use super::*;

impl Pose {
    /// The ways of standing this figure takes (`mask`: bits of [`Idle::bit`]; a figure whose
    /// hands or arms do not suit some of them) and how long it keeps one (`pace`: 1 as
    /// everybody, less changes sooner). One way alone is taken at once.
    pub fn allow_idles(&mut self, mask: u8, pace: f32) {
        if self.idle_allowed == mask && self.idle_pace == pace {
            return;
        }
        // (told at once, before the figure was ever drawn: it stands so from the start)
        let fresh = self.idle_allowed == 0xff;
        self.idle_allowed = mask;
        self.idle_pace = pace.clamp(0.1, 4.0);
        let single = Idle::ALL.iter().copied().find(|i| i.bit() == mask);
        if let Some(only) = single {
            self.idle_from = self.idle_to;
            self.idle_to = only;
            self.idle_mix = 0.0;
        } else if self.idle_to.bit() & mask == 0 {
            self.idle_from = self.idle_to;
            self.idle_to = self.pick_idle();
            self.idle_mix = 0.0;
        }
        if fresh {
            self.idle_from = self.idle_to;
            self.idle_mix = 1.0;
        }
        self.idle_t = self.idle_t.min(40.0 * self.idle_pace);
    }

    fn pick_idle(&mut self) -> Idle {
        for _ in 0..12 {
            let next = Idle::pick(self.rand());
            if next.bit() & self.idle_allowed != 0 {
                return next;
            }
        }
        Idle::ALL.iter().copied().find(|i| i.bit() & self.idle_allowed != 0).unwrap_or(Idle::Hang)
    }
}

impl Pose {
    pub fn new(seed: u32) -> Pose {
        let mut p = Pose {
            rng: seed.wrapping_mul(0x9E37_79B9) | 1,
            init: false,
            frame: 0,
            origin: DVec3::ZERO,
            heading: 0.0,
            phase: 0.0,
            slip: 0.0,
            gait: false,
            walk: 0.0,
            speed: 0.0,
            accel: 0.0,
            turn: 0.0,
            vel: DVec2::ZERO,
            feet: [Foot::new(), Foot::new()],
            fidget: [Vec2::ZERO; 2],
            fidget_t: 0.0,
            sit: 0.0,
            seat: Vec3::ZERO,
            seat_pelvis: None,
            reach: 0.0,
            reach_at: Vec3::new(0.3, 0.5, 1.1),
            grip: 0.0,
            grip_at: [Vec3::new(-0.2, 0.4, 1.0), Vec3::new(0.2, 0.4, 1.0)],
            grip_frame: None,
            grip_extra: 0.0,
            hold: 0.0,
            head: Vec2::ZERO,
            glance: Vec2::ZERO,
            glance_t: 0.0,
            shift: 0.0,
            shift_to: 0.0,
            shift_t: 0.0,
            breath: 0.0,
            lean: Vec2::ZERO,
            lean_v: Vec2::ZERO,
            drop: 0.0,
            body_floor: 0.0,
            style: [0.0; 4],
            pace: 1.0,
            idle_from: Idle::Hang,
            idle_to: Idle::Hang,
            idle_mix: 1.0,
            idle_t: 0.0,
            idle_allowed: 0xff,
            idle_pace: 1.0,
            lap_shift: Vec3::ZERO,
            catch_ups: 0,
            shuffles: 0,
            landed: false,
        };
        for k in 0..4 {
            p.style[k] = p.rand() * 2.0 - 1.0;
        }
        p.breath = p.rand() * TAU;
        p.glance_t = p.rand() * 3.0;
        p.shift_t = p.rand() * 5.0;
        p.pace = 0.88 + 0.24 * p.rand();
        p.idle_to = Idle::pick(p.rand());
        p.idle_from = p.idle_to;
        p.idle_t = 12.0 + p.rand() * 28.0;
        p.fidget_t = 8.0 + p.rand() * 10.0;
        p
    }

    fn rand(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }

    /// 0 standing … 1 seated.
    pub fn sit_amount(&self) -> f32 {
        self.sit
    }

    /// Sitting down or getting up is under way: the person should not walk off yet.
    pub fn settling(&self) -> bool {
        self.sit > 0.02 && self.sit < 0.98
    }

    /// The state in a line, for `OMSI_DEBUG_POSE`.
    pub fn describe(&self) -> String {
        let foot = |f: &Foot| {
            if f.planted {
                format!("down at ({:.2}, {:.2}, {:.2})", f.pos.x, f.pos.y, f.pos.z)
            } else {
                format!(
                    "in the air {:.0}%{}",
                    f.t * 100.0,
                    if f.walk { " (walk)" } else { "" }
                )
            }
        };
        format!(
            "origin ({:.2}, {:.2}, {:.2}) heading {:.0} turning {:.0}/s frame {} speed {:.2} gait {} walk {:.2} phase {:.2} sit {:.2} reach {:.2} hold {:.2} head ({:.0}, {:.0}) floor {:.2} drop {:.3} catch-ups {} shuffles {}; left {}; right {}",
            self.origin.x,
            self.origin.y,
            self.origin.z,
            self.heading,
            self.turn,
            self.frame,
            self.speed,
            self.gait,
            self.walk,
            self.phase,
            self.sit,
            self.reach,
            self.hold,
            self.head.x,
            self.head.y,
            self.body_floor,
            self.drop,
            self.catch_ups,
            self.shuffles,
            foot(&self.feet[0]),
            foot(&self.feet[1])
        )
    }

    /// Whether foot `side` (0 left, 1 right) is on the floor.
    pub fn planted(&self, side: usize) -> bool {
        self.feet[side.min(1)].planted
    }

    /// A foot was put down during the last [`Pose::advance`]: one footfall, for the step
    /// sound. (The gait plants a foot only while walking, so standing still is silent.)
    pub fn landed(&self) -> bool {
        self.landed
    }

    /// Nothing quick is going on (standing or sitting still: breathing, shifting, glancing),
    /// so a lower update rate will not show.
    pub fn calm(&self) -> bool {
        !self.gait
            && self.walk < 0.05
            && self.feet.iter().all(|f| f.planted)
            && (self.sit == 0.0 || self.sit == 1.0)
            && (self.reach == 0.0 || self.reach == 1.0)
            && (self.hold == 0.0 || self.hold == 1.0)
    }

    /// Quick steps taken so far to catch up with a foot left behind.
    pub fn catch_ups(&self) -> u32 {
        self.catch_ups
    }

    pub(super) fn to_local(&self, p: DVec3) -> Vec3 {
        let d = p - self.origin;
        let h = self.heading.to_radians();
        let (s, c) = (h.sin(), h.cos());
        // inverse of local → frame (x' = x cos + y sin, y' = -x sin + y cos)
        Vec3::new(
            (d.x * c - d.y * s) as f32,
            (d.x * s + d.y * c) as f32,
            d.z as f32,
        )
    }

    fn place(origin: DVec3, heading: f64, l: Vec3) -> DVec3 {
        let h = heading.to_radians();
        let (s, c) = (h.sin(), h.cos());
        let (x, y) = (l.x as f64, l.y as f64);
        origin + DVec3::new(x * c + y * s, -x * s + y * c, l.z as f64)
    }

    pub(super) fn sample_floor(input: &PoseInput, at: DVec2, fallback: f64) -> f64 {
        match input.floor {
            Some(f) => f(at)
                .filter(|z| (z - fallback).abs() < 1.2)
                .unwrap_or(fallback),
            None => fallback,
        }
    }

    /// Where a foot's resting place is in the floor frame for the body at `origin`/`heading`.
    pub(super) fn rest_target(
        &self,
        rig: &Rig,
        side: usize,
        origin: DVec3,
        heading: f64,
        walking: bool,
    ) -> (DVec3, f64) {
        let r = rig.rest_foot(side);
        let (x, y) = if walking {
            let stride = self.speed / (rig.cadence(self.speed) * self.pace * 0.5);
            let beta = stance_fraction(rig, self.speed);
            match &rig.gait {
                Some(g) => {
                    let to = self.way() * (g.ahead * beta * stride);
                    (SIDE[side] * g.track + to.x, r.y + to.y)
                }
                None => (r.x * 0.62, r.y + 0.4 * beta * stride),
            }
        } else {
            (
                r.x + SIDE[side] * 0.035 * self.style[2] + self.fidget[side].x,
                r.y + self.fidget[side].y,
            )
        };
        let toe_out = SIDE[side] as f64
            * if walking {
                rig.gait.map_or(5.0, |g| g.turn_out as f64)
            } else {
                9.0
            };
        (
            Self::place(origin, heading, Vec3::new(x, y, 0.0)),
            heading + toe_out,
        )
    }

    /// Which way a character goes as she sees it (x right, y ahead), for her to put her feet down
    /// on that side of her: straight on, unless it is not where she looks. A foot that lands before
    /// her while she goes backwards, or along a wall she has run into at an angle, would be
    /// dragged along all its time on the floor.
    fn way(&self) -> Vec2 {
        let (s, c) = self.heading.to_radians().sin_cos();
        let v = DVec2::new(
            self.vel.x * c - self.vel.y * s,
            self.vel.x * s + self.vel.y * c,
        )
        .normalize_or(DVec2::Y)
        .as_vec2();
        let off = v.x.atan2(v.y).to_degrees().abs();
        Vec2::Y
            .lerp(v, smoothstep(8.0, 30.0, off))
            .normalize_or(Vec2::Y)
    }

    fn reset_feet(&mut self, rig: &Rig, input: &PoseInput) {
        for side in 0..2 {
            let (p, yaw) = self.rest_target(rig, side, input.origin, input.heading, false);
            let f = &mut self.feet[side];
            *f = Foot::new();
            f.pos = DVec3::new(
                p.x,
                p.y,
                Self::sample_floor(input, p.truncate(), input.origin.z),
            );
            f.yaw = yaw;
        }
        self.body_floor = 0.0;
    }

    /// Ankle of a planted foot pitched by `pitch` degrees (toes up positive), floor frame.
    pub(super) fn stance_ankle(rig: &Rig, f: &Foot, pitch: f32) -> DVec3 {
        let h = f.yaw.to_radians();
        let (s, c) = (h.sin(), h.cos());
        let dir = DVec3::new(s, c, 0.0);
        let p = pitch.to_radians();
        let ah = rig.ankle_h as f64;
        // pivot on the heel when the toes are up, on the toe joint when the heel is up (the
        // toes stay flat)
        let (pivot, ph) = if p > 0.0 {
            (rig.heel as f64, 0.0)
        } else {
            (rig.ball as f64, rig.ball_h as f64)
        };
        let (sp, cp) = (p.sin() as f64, p.cos() as f64);
        // the ankle seen from the pivot, turned by the pitch
        let (a, u) = (-pivot, ah - ph);
        let along = a * cp - u * sp;
        let up = a * sp + u * cp;
        f.pos + dir * (pivot + along) + DVec3::Z * (ph + up)
    }

    /// Advance the animation by `dt` seconds.
    pub fn advance(&mut self, rig: &Rig, input: &PoseInput, dt: f32) {
        // (a frame that took long is several for a character: her body was half a metre further and
        // her feet had one go at coming after it, so that the one she stood on was dragged along)
        let dt = if dt.is_finite() {
            dt.clamp(0.0, 0.25)
        } else {
            dt
        };
        let n = (dt / LONG).ceil().max(1.0) as u32;
        let (way, turn) = (
            input.origin - self.origin,
            angle_diff(self.heading, input.heading),
        );
        let near = way.is_finite() && way.length() < 1.5 && turn.abs() < 90.0;
        if rig.gait.is_none() || n < 2 || !self.init || !near || input.frame != self.frame {
            return self.step(rig, input, dt);
        }
        let mut landed = false;
        for k in (0..n).rev() {
            let left = k as f64 / n as f64;
            let mut at = *input;
            at.origin -= way * left;
            at.heading -= turn * left;
            self.step(rig, &at, dt / n as f32);
            landed |= self.landed;
        }
        self.landed = landed;
    }

    fn step(&mut self, rig: &Rig, input: &PoseInput, dt: f32) {
        // nothing sensible to follow: keep the last state
        if !input.origin.is_finite() || !input.heading.is_finite() || !dt.is_finite() {
            return;
        }
        let mut clean = *input;
        if !clean.velocity.is_finite() {
            clean.velocity = DVec2::ZERO;
        }
        if !clean.sway.is_finite() {
            clean.sway = Vec2::ZERO;
        }
        clean.seat = clean.seat.filter(|v| v.is_finite());
        clean.look = clean.look.filter(|v| v.is_finite());
        clean.reach = clean.reach.filter(|v| v.is_finite());
        clean.grips = clean.grips.filter(|g| g[0].is_finite() && g[1].is_finite());
        if !clean.hold.is_finite() {
            clean.hold = 0.0;
        }
        let input = &clean;
        let dt = dt.clamp(0.0, 0.25);
        let floor_changed = self.init
            && ((input.origin.z - self.origin.z).abs() > 1e-6 || input.frame != self.frame);
        self.landed = false;
        // a new floor frame (boarding, getting off): keep the feet where they are
        if self.init && input.frame != self.frame {
            // (she has gone on over them since the last frame, as in any other: carried along for
            // that one, her feet stood still under her at a run, 6 cm, whenever she took off or
            // came down)
            let gone = if rig.gait.is_some() {
                input.velocity * dt as f64
            } else {
                DVec2::ZERO
            };
            self.follow_floor_frame(input, gone);
        }
        // first frame, or a jump no step could follow: stand where they are
        let jumped = self.init
            && ((input.origin - self.origin).truncate().length() > 1.5
                || (input.origin.z - self.origin.z).abs() > 1.0
                // (set down facing the other way, her legs would cross and catch her tail)
                || rig.gait.is_some() && angle_diff(self.heading, input.heading).abs() > 90.0);
        if !self.init || jumped {
            self.init = true;
            self.frame = input.frame;
            self.origin = input.origin;
            self.heading = input.heading;
            self.vel = input.velocity;
            self.reset_feet(rig, input);
            if input.activity == Activity::Sit && input.seat.is_some() {
                self.sit = 1.0;
            }
            self.gait = false;
        }
        let turned = angle_diff(self.heading, input.heading);
        if dt > 1e-5 {
            self.turn += ((turned / dt as f64) as f32 - self.turn) * ease_k(dt, 0.15);
            let v_now = input.velocity.length() as f32;
            let fwd = {
                let h = input.heading.to_radians();
                DVec2::new(h.sin(), h.cos())
            };
            let a = ((input.velocity - self.vel).dot(fwd) as f32) / dt;
            self.accel += (a.clamp(-4.0, 4.0) - self.accel) * ease_k(dt, 0.25);
            self.speed += (v_now - self.speed) * ease_k(dt, 0.12);
        }
        self.vel = input.velocity;
        if rig.gait.is_some() && !jumped {
            // (up a kerb the game puts her all at once: a character's body stays as high as it
            // was and comes up over the foot that is on it. Her tail had stayed where it was
            // while she stood 14 cm higher)
            let up = (input.origin.z - self.origin.z) as f32;
            let walked = 1.2 * dt;
            self.body_floor = (self.body_floor - (up - up.clamp(-walked, walked))).clamp(-0.6, 0.6);
        }
        self.origin = input.origin;
        self.heading = input.heading;
        if rig.gait.is_some() {
            // (before anything steps: in a frame that took long she has turned a good way)
            self.pivot(dt);
        }
        if floor_changed || self.feet.iter().any(|f| f.uneven) {
            // (coming down from a jump with one tip over a kerb a character's was up on it in a
            // frame)
            self.refresh_support(
                input,
                if rig.gait.is_some() {
                    1.8 * dt as f64
                } else {
                    f64::INFINITY
                },
            );
        }
        let v_in = input.velocity.length() as f32;

        // sitting down and getting up
        let wants_sit = input.activity == Activity::Sit && input.seat.is_some();
        if let Some(s) = input.seat {
            self.seat = s;
            self.seat_pelvis = input.seat_pelvis.filter(|p| p.is_finite());
        }
        if wants_sit {
            self.sit = approach(self.sit, 1.0, dt / 1.3);
        } else {
            self.sit = approach(self.sit, 0.0, dt / 1.1);
        }
        let seated = self.sit > 0.0;
        // A seat turns with its occupant, but a sitting foot takes no steps to turn with
        // it: pivot the planted feet (and a swing still on its way) by the body's turn,
        // or their shoes stay pointed where the passenger boarded (#4057). This includes
        // the turn into the seat on the first frame of sitting down.
        if wants_sit || seated {
            for f in &mut self.feet {
                f.yaw += turned;
                f.from_yaw += turned;
                f.to_yaw += turned;
            }
        }

        self.ease_hands(input, seated, dt);

        self.idle_motion(rig, input, dt);

        // the gait: on while moving, off when stopped or sitting
        let moving = if self.gait {
            self.speed > 0.06 || v_in > 0.08
        } else {
            self.speed > 0.12 || v_in > 0.2
        };
        let gait_now = moving && !seated;
        let walk_to = if gait_now {
            (self.speed / 1.1).clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.walk += (walk_to - self.walk) * ease_k(dt, 0.2);
        let speed = self.speed.max(0.08);
        let cadence = rig.cadence(speed) * self.pace * 0.5;
        let beta = stance_fraction(rig, speed);
        if gait_now && !self.gait {
            let had = self.phase;
            // start with the foot that is further back (or the one already in the air)
            let back = |f: &Foot| {
                if f.planted {
                    self.to_local(f.pos).y
                } else {
                    f32::MIN
                }
            };
            let first = if back(&self.feet[0]) <= back(&self.feet[1]) {
                0
            } else {
                1
            };
            // (a character's tip peels off the floor first)
            let peel = if rig.gait.is_some() { PEEL } else { 0.0 };
            self.phase = (beta - peel - 0.001 + if first == 1 { 0.5 } else { 0.0 }) % 1.0;
            // (one that is in the air already, she turned on the spot, is where it is in its
            // swing. Taken for one about to leave, it came down and went up a second time, and
            // the other stood through half a turn of hers)
            let up = (0..2)
                .filter(|&k| !self.feet[k].planted)
                .max_by(|&a, &b| self.feet[a].t.total_cmp(&self.feet[b].t));
            if let (Some(k), true) = (up, rig.gait.is_some()) {
                let f = &self.feet[k];
                let u = (1.0 - (1.0 - f.t) * f.dur * cadence).clamp(beta + 0.001, 0.999);
                self.phase = (u + 0.5 * k as f32) % 1.0;
            }
            self.slipped(had);
        }
        if !gait_now && self.gait {
            // stopping: a foot in the air lands beside the other one, in the time its
            // swing had left
            for f in self.feet.iter_mut() {
                if !f.planted && f.walk {
                    f.walk = false;
                    f.dur = (1.0 - beta) / cadence;
                    if rig.gait.is_some() {
                        // (she has slowed down until a step took ages: a turn on the spot does
                        // not wait for that)
                        f.dur = f.dur.min(0.42);
                    }
                }
            }
        }
        self.gait = gait_now;
        if self.gait {
            self.catch_up(rig, beta);
        }
        let prev_phase = self.phase;
        if self.gait {
            let hurry = if rig.gait.is_some() {
                self.hurry(rig, beta, speed / cadence)
            } else {
                1.0
            };
            let mut on = dt * cadence * hurry;
            if rig.gait.is_some() {
                // (in a frame that took long no foot misses its time to leave: it stood through
                // the whole of the next stride, half a metre behind her at the end)
                on = on.min(0.25);
                // (and one that left late has time to come round: in what was left of the stride
                // it was there in two frames)
                for f in self.feet.iter().filter(|f| !f.planted && f.walk) {
                    let far = (f.to - f.from_ankle).truncate().length() as f32;
                    on = on.min((1.0 - f.t0) * dt / SWING.max(far / FASTEST));
                }
            }
            self.phase = (self.phase + on) % 1.0;
            if rig.gait.is_some() && dt > 0.0 {
                // (a leg that has to come round in half the time, the stride being hurried or
                // its way begun late, does not hurry through the middle of that as well)
                for f in self.feet.iter_mut() {
                    let whole = if f.planted {
                        1.0
                    } else {
                        (1.0 - beta) / (1.0 - f.t0).max(0.05)
                    };
                    let to = smoothstep(1.0, 1.4, whole * on / (dt * cadence));
                    let k = if f.planted || f.t <= 0.0 {
                        1.0
                    } else {
                        ease_k(dt, 0.06)
                    };
                    f.quick += (to - f.quick) * k;
                }
            }
        }
        self.slip *= 1.0 - ease_k(dt, 0.15);
        for side in 0..2 {
            let offset = if side == 0 { 0.0 } else { 0.5 };
            let u0 = (prev_phase + offset) % 1.0;
            let u1 = (self.phase + offset) % 1.0;
            let (origin, heading) = (self.origin, self.heading);
            if !self.gait {
                if !self.feet[side].planted {
                    self.fly(rig, input, side, dt, origin, heading);
                }
                continue;
            }
            // lift off at the end of the stance (or a little late, when the other foot
            // was still in the air), from the push-off pitch
            // (a character's also when she has sped up and it is as far behind her as it gets: until
            // its time came it was dragged half a metre behind her, and flicked up from there)
            let due = if rig.gait.is_some() && u1 < beta && self.feet[side].walk {
                u1 > beta * 0.5 && self.left_behind(rig, side, beta, beta, speed / cadence) > 0.05
            } else {
                u1 >= beta
            };
            if self.feet[side].planted
                && due
                && u1 < beta + 0.3
                && (self.feet[1 - side].planted
                    || run_factor(speed) > 0.5
                    || rig.gait.is_some_and(|g| g.stance < 0.5))
            {
                let from_pitch = if self.feet[side].walk {
                    toe_pitch(rig, beta, beta, self.walk)
                } else {
                    0.0
                };
                let f = &mut self.feet[side];
                f.from_ankle = Self::stance_ankle(rig, f, from_pitch);
                f.from_yaw = f.yaw;
                f.from_pitch = from_pitch;
                f.from_floor = f.pos.z;
                f.planted = false;
                f.walk = true;
                f.strode = true;
                // the swing starts at its beginning even when the lift-off came late (the
                // other foot still in the air): begun at the phase's own progress, up to
                // 0.3 of the way, the foot jumped 15-22 cm towards its landing in a frame
                // (a character's leaves without a halt when it is only late by a part of a frame)
                f.t0 = if rig.gait.is_none() {
                    ((u1 - beta) / (1.0 - beta)).clamp(0.0, 0.9)
                } else if u0 >= beta || u1 < beta {
                    u1
                } else {
                    beta
                };
                f.t = 0.0;
                f.to_sampled = DVec2::splat(f64::MAX);
                f.asked = DVec3::MAX;
                f.land_z = f.pos.z;
                f.land_wait = 0.0;
                f.lift = match &rig.gait {
                    Some(g) => g.lift,
                    None => {
                        (0.035 + 0.035 * (speed / 1.3).min(1.3) + 0.11 * run_factor(speed))
                            * rig.scale
                    }
                };
            }
            if self.feet[side].planted {
                continue;
            }
            if !self.feet[side].walk {
                // a shuffle step still in the air when the walk began
                self.fly(rig, input, side, dt, origin, heading);
                continue;
            }
            // (how long a foot stands goes with the speed. A character that slowed down just after
            // a tip had left was told that it stood again, and it was put down where its swing
            // would have ended, 88 cm on; and one that sped up had half its swing in three frames.
            // Hers lands when its time comes, and has what is left of the stride for what is left
            // of its way: at an even speed that is the same)
            let own = rig.gait.is_some();
            if u1 < beta && !own || u1 < u0 {
                self.land(input, side);
                continue;
            }
            // on its way: to where the body will be when it lands
            let tp = ((u1 - beta) / (1.0 - beta)).clamp(0.0, 1.0);
            let (remain, t) = if own {
                let f = &self.feet[side];
                let left = (1.0 - u0.max(f.t0)).max(1e-3);
                (
                    (1.0 - u1) / cadence,
                    1.0 - (1.0 - f.t) * ((1.0 - u1) / left).min(1.0),
                )
            } else {
                let t0 = self.feet[side].t0;
                (
                    (1.0 - tp) * (1.0 - beta) / cadence,
                    ((tp - t0) / (1.0 - t0).max(0.1)).clamp(0.0, 1.0),
                )
            };
            let pred_origin = origin + (self.vel * remain as f64).extend(0.0);
            // (the turn to come, but not more than a step's worth: at a quick turn the whole
            // remaining swing's turn rate put the landing half a metre to the side, and the
            // legs were flung out sideways)
            let pred_heading = heading + (self.turn * remain).clamp(-25.0, 25.0) as f64;
            let (to, yaw) = self.rest_target(rig, side, pred_origin, pred_heading, true);
            let to = if own {
                self.within_reach(rig, input, side, to, pred_origin, pred_heading)
            } else {
                to
            };
            self.aim(rig, side, to, yaw, remain, dt);
            let f = &mut self.feet[side];
            f.t = f.t.max(t);
        }
        // standing: step when a foot is left too far from where it belongs
        if !self.gait && !seated && self.feet.iter().all(|f| f.planted) {
            self.step_to_rest(rig);
        }
        // last resort: a planted foot the legs cannot reach (pushed away while the other
        // one was in the air) shuffles along the floor until they can
        if !seated {
            self.shuffle_unreachable(rig, beta);
        }
        if rig.gait.is_some() {
            self.peel(beta, dt);
        }
        self.follow_feet_floor(dt);
        // the pelvis may rise again only gradually
        self.drop = approach(self.drop, 0.0, dt * 0.4);
        self.swing_floor(input, dt);
    }

    /// The stride goes on from another place than `had`, for a foot that has to go first: a
    /// character's arms and hips swing on from where they were and come after it. (Her hands
    /// were half a metre further in that frame.)
    fn slipped(&mut self, had: f32) {
        let off = self.slip + had - self.phase;
        self.slip = if self.walk > 0.03 {
            off - off.round()
        } else {
            0.0
        };
    }

    /// How much quicker the step has to be than the speed asks (1 as it is): she has sped up over
    /// a foot that was put down for a shorter step, and it is further behind than it would be by
    /// now. Left to its time it would have to be dragged along.
    fn hurry(&self, rig: &Rig, beta: f32, stride: f32) -> f32 {
        let mut late = 0.0f32;
        for side in (0..2).filter(|&k| self.feet[k].planted) {
            let u = (self.phase + 0.5 * side as f32) % 1.0;
            if u < beta {
                late = late.max(self.left_behind(rig, side, u, beta, stride));
            }
        }
        1.0 + (late / (0.16 * stride).max(0.05) - 0.12).clamp(0.0, 1.6)
    }

    /// How much further behind her (m) a character's tip is than it belongs at `u` of the stride.
    fn left_behind(&self, rig: &Rig, side: usize, u: f32, beta: f32, stride: f32) -> f32 {
        let (ahead, track) = rig.gait.map_or((0.4, 0.0), |g| (g.ahead, g.track));
        let at = self.to_local(self.feet[side].pos).truncate();
        let from = Vec2::new(SIDE[side] * track, rig.rest_foot(side).y);
        (ahead * beta - u) * stride - (at - from).dot(self.way())
    }

    /// The tips that are about to leave the floor come up off it (see [`PEEL`]); one that stays
    /// after all, because she has stopped, sinks back.
    fn peel(&mut self, beta: f32, dt: f32) {
        for side in 0..2 {
            let u = (self.phase + 0.5 * side as f32) % 1.0;
            let up = if self.gait && (beta - PEEL..beta + 0.3).contains(&u) {
                tip_rise(
                    ((u - beta) / (1.0 - beta).max(0.2)).min(0.0),
                    peel_time(beta),
                )
            } else {
                0.0
            };
            let f = &mut self.feet[side];
            if f.planted {
                f.peel = up.max(f.peel - dt * 4.0);
            }
        }
    }

    /// A tip that stands turns on its place once she has turned further than a leg twists: she
    /// goes on two pegs. Left as it was put down it came round to point behind her, and in the
    /// frame it passed there her hips, that look between the two, were on the other side.
    fn pivot(&mut self, dt: f32) {
        let free = if self.sit >= 1.0 { 5.0 } else { TWIST };
        for f in self.feet.iter_mut().filter(|f| f.planted) {
            let off = angle_diff(self.heading, f.yaw);
            let over = off.abs() - free;
            if over > 0.0 {
                let by = (over * ease_k(dt, 0.1) as f64).max(off.abs() - 2.0 * TWIST);
                f.yaw -= by * off.signum();
            }
        }
    }

    /// Where foot `side` can land when `to` is asked for and the body is at `origin` by then: down
    /// a kerb a leg does not reach as far ahead as on the level. (Put down there all the same, the
    /// tip was drawn in by 25 cm in the frame it stood.)
    fn within_reach(
        &mut self,
        rig: &Rig,
        input: &PoseInput,
        side: usize,
        to: DVec3,
        origin: DVec3,
        heading: f64,
    ) -> DVec3 {
        // (the floor where it was asked for: with the one where it goes the two took turns, down
        // the kerb it was too far and up on it again it was not)
        if (to.truncate() - self.feet[side].asked.truncate()).length() > 0.05 {
            self.feet[side].asked =
                to.truncate()
                    .extend(Self::sample_floor(input, to.truncate(), self.origin.z));
        }
        let floor = self.feet[side].asked.z;
        // (the hips come down with it, to halfway between the two feet)
        let between = (0.5 * (floor + self.feet[1 - side].pos.z) - self.origin.z) as f32;
        let hip = Self::place(
            origin,
            heading,
            rig.hip[side] + Vec3::Z * between.min(self.body_floor),
        );
        let reach = ((rig.thigh + rig.shin) * 0.99) as f64;
        let down = hip.z - floor - (rig.ankle_h + MAX_DROP) as f64;
        let most = (reach * reach - down * down).max(0.0).sqrt();
        let off = (to - hip).truncate();
        let back = off * (1.0 - most / off.length().max(most).max(1e-3));
        to - back.extend(0.0)
    }

    /// Where a foot in the air is to land. A character's goes over to another place when that
    /// changes under way (she stops, or turns): moved at once, the foot, most of its way there
    /// already, jumped as far.
    fn aim(&mut self, rig: &Rig, side: usize, to: DVec3, yaw: f64, remain: f32, dt: f32) {
        let f = &mut self.feet[side];
        let k = if rig.gait.is_none() || f.t <= 0.0 {
            1.0
        } else {
            // (one that is nearly down comes down where it was going to, and steps from there)
            (ease_k(dt, 0.045) * smoothstep(0.0, 0.06, remain)) as f64
        };
        if k >= 1.0 {
            f.to = to;
        } else {
            f.to += (to - f.to) * k;
        }
        if rig.gait.is_none() {
            f.to_yaw = yaw;
        } else {
            // (counted on from where it left: in one swing she may turn by more than half a
            // turn, and the shorter way there is then the wrong way round)
            let from = if f.t <= 0.0 { f.from_yaw } else { f.to_yaw };
            f.to_yaw = from + angle_diff(from, yaw) * k;
        }
    }

    /// A new floor frame (boarding, getting off): the feet stay where they are in the world, and
    /// the body has `gone` on from there since.
    fn follow_floor_frame(&mut self, input: &PoseInput, gone: DVec2) {
        let origin = input.origin - gone.extend(0.0);
        let dyaw = angle_diff(self.heading, input.heading);
        for k in 0..2 {
            let f = self.feet[k];
            let (lp, la, lt) = (
                self.to_local(f.pos),
                self.to_local(f.from_ankle),
                self.to_local(f.to),
            );
            let floor = f.to_floor - self.origin.z + input.origin.z;
            let from_floor = f.from_floor - self.origin.z + input.origin.z;
            let land_z = f.land_z - self.origin.z + input.origin.z;
            let g = &mut self.feet[k];
            g.pos = Self::place(origin, input.heading, lp);
            g.from_ankle = Self::place(origin, input.heading, la);
            g.to = Self::place(origin, input.heading, lt);
            g.to_floor = floor;
            g.from_floor = from_floor;
            g.land_z = land_z;
            g.yaw += dyaw;
            g.from_yaw += dyaw;
            g.to_yaw += dyaw;
            g.to_sampled = DVec2::splat(f64::MAX);
            g.asked = DVec3::MAX;
        }
        self.frame = input.frame;
        self.origin = origin;
        self.heading = input.heading;
        self.vel = input.velocity;
    }

    /// The hands on their way to the cash desk or a grip, and back.
    fn ease_hands(&mut self, input: &PoseInput, seated: bool, dt: f32) {
        // reaching for the cash desk
        match input.reach {
            Some(r) if !seated => {
                // the hand moves on to a new target, it does not jump there
                if self.reach <= 0.0 {
                    self.reach_at = r;
                } else {
                    self.reach_at += (r - self.reach_at) * ease_k(dt, 0.22);
                }
                self.reach = approach(self.reach, 1.0, dt / 0.55);
            }
            _ => self.reach = approach(self.reach, 0.0, dt / 0.6),
        }
        match input.grips {
            Some(g) => {
                self.grip_at = g;
                self.grip_frame = input.grip_frames;
                self.grip_extra += (input.grip_lean - self.grip_extra) * ease_k(dt, 0.3);
                self.grip = approach(self.grip, 1.0, dt / 0.8);
            }
            None => self.grip = approach(self.grip, 0.0, dt / 0.8),
        }
        let hold_to = if seated {
            0.0
        } else {
            input.hold.clamp(0.0, 1.0)
        };
        self.hold = approach(
            self.hold,
            hold_to,
            dt / if hold_to > self.hold { 0.7 } else { 1.3 },
        );
    }

    /// What a body does whatever its feet do: the balance against the bus, breathing, weight
    /// shifts, fidgeting, glances and the head turning to what it looks at.
    fn idle_motion(&mut self, rig: &Rig, input: &PoseInput, dt: f32) {
        // balance against the bus: a damped spring pulled by the floor's acceleration
        let pull = -input.sway.clamp(Vec2::splat(-4.0), Vec2::splat(4.0));
        let k = 38.0;
        let damp = 7.5;
        let acc = (pull - self.lean) * k - self.lean_v * damp;
        self.lean_v += acc * dt;
        self.lean += self.lean_v * dt;

        // the way of standing: kept a while, then another, changed over a second (only while
        // standing: walking, the arms swing)
        self.idle_mix = approach(self.idle_mix, 1.0, dt / 1.1);
        if self.walk < 0.2 && self.sit <= 0.0 {
            self.idle_t -= dt;
            if self.idle_t <= 0.0 && self.idle_mix >= 1.0 {
                self.idle_t = (12.0 + self.rand() * 28.0) * self.idle_pace;
                let next = self.pick_idle();
                if next != self.idle_to {
                    self.idle_from = self.idle_to;
                    self.idle_to = next;
                    self.idle_mix = 0.0;
                }
            }
        }
        // breathing, weight shifts, fidgeting, glances
        self.breath = (self.breath + dt * TAU / (3.6 + 0.6 * self.style[0])) % (TAU * 64.0);
        self.shift_t -= dt;
        if self.shift_t <= 0.0 {
            self.shift_t = 4.0 + self.rand() * 7.0;
            self.shift_to = (self.rand() * 2.0 - 1.0) * 0.03 * rig.scale;
        }
        self.shift += (self.shift_to - self.shift) * ease_k(dt, 1.2);
        self.fidget_t -= dt;
        if self.fidget_t <= 0.0 {
            self.fidget_t = 9.0 + self.rand() * 14.0;
            let side = (self.rand() * 2.0) as usize % 2;
            self.fidget[side] =
                Vec2::new((self.rand() - 0.5) * 0.05, (self.rand() - 0.5) * 0.12) * rig.scale;
        }
        self.glance_t -= dt;
        if self.glance_t <= 0.0 {
            let walking = self.walk > 0.3;
            self.glance_t = if walking {
                2.0 + self.rand() * 4.0
            } else {
                1.5 + self.rand() * 5.0
            };
            self.glance = if self.rand() < 0.35 {
                Vec2::ZERO
            } else if walking {
                Vec2::new((self.rand() - 0.5) * 50.0, -4.0 - self.rand() * 8.0)
            } else {
                Vec2::new((self.rand() - 0.5) * 110.0, (self.rand() - 0.6) * 18.0)
            };
        }
        let look_to = match input.look {
            Some(p) => {
                let from = rig.neck + Vec3::Z * 0.08;
                let d = p - from;
                let yaw = d.x.atan2(d.y).to_degrees();
                let pitch = d.z.atan2(d.truncate().length()).to_degrees();
                if yaw.abs() > 125.0 {
                    Vec2::new(0.0, pitch.clamp(-35.0, 25.0))
                } else {
                    Vec2::new(yaw.clamp(-80.0, 80.0), pitch.clamp(-38.0, 28.0))
                }
            }
            // (on the phone: looking down at it, glancing up now and then)
            None if self.idle_to == Idle::Phone
                && self.walk < 0.2
                && self.sit <= 0.0
                && self.glance.x.abs() < 40.0 =>
            {
                Vec2::new(self.glance.x * 0.15, -32.0)
            }
            None if self.walk > 0.3 => Vec2::new(self.glance.x.clamp(-25.0, 25.0), self.glance.y),
            None => self.glance,
        };
        let step = 220.0 * dt;
        let k_head = ease_k(dt, 0.14);
        let want = self.head + (look_to - self.head) * k_head;
        self.head.x = approach(self.head.x, want.x, step);
        self.head.y = approach(self.head.y, want.y, step);
    }

    /// Walking: a foot left too far behind takes its own step now (a quick step when stranded on another floor; see the comment inside).
    fn catch_up(&mut self, rig: &Rig, beta: f32) {
        // a foot left too far behind (the body was pushed on or sped up faster than the
        // stride): a quick step catches up rather than the hips sinking to reach it. A
        // foot left on another floor (a stair the body has gone down from, the bus floor
        // after stepping off) goes first: it lifts the body's floor, so the other foot
        // could never reach down and stepped again and again while this one was dragged
        // along a flight up.
        if self.feet.iter().all(|f| f.planted) {
            let reach = (rig.thigh + rig.shin) * 0.997;
            let mut worst: Option<(usize, f32)> = None;
            let ahead = |k: usize| self.to_local(self.feet[k].pos).truncate().dot(self.way());
            for side in 0..2 {
                let f = &self.feet[side];
                let u = (self.phase + if side == 0 { 0.0 } else { 0.5 }) % 1.0;
                let soon = if rig.gait.is_some() { PEEL } else { 0.04 };
                if f.walk && u >= beta - soon {
                    // lifts now anyway
                    continue;
                }
                if rig.gait.is_some() && f.walk && u < beta * 0.5 && ahead(side) > ahead(1 - side) {
                    // it has only just come down in front: down a kerb the hips are still to
                    // follow it, and lifted again it left the other, about to go, to stand on
                    // far behind her and to be dragged along
                    continue;
                }
                let pitch = if f.walk {
                    stance_pitch(rig, u, beta, self.walk)
                } else {
                    0.0
                };
                let a = self.to_local(Self::stance_ankle(rig, f, pitch));
                let hip = rig.hip[side] + Vec3::Z * self.body_floor;
                let horiz = (a - hip).truncate().length();
                let stranded = (f.pos.z - self.origin.z).abs() as f32;
                let need = if stranded > STRANDED {
                    1.0 + stranded
                } else {
                    (hip.z - a.z) - (reach * reach - horiz * horiz).max(0.0).sqrt()
                };
                if need > CATCH_UP && worst.map(|w| need > w.1).unwrap_or(true) {
                    worst = Some((side, need));
                }
            }
            if let Some((side, need)) = worst {
                if need <= 1.0 {
                    let had = self.phase;
                    self.phase = (beta + if side == 0 { 0.0 } else { 0.5 }) % 1.0;
                    self.slipped(had);
                    self.catch_ups += 1;
                    return;
                }
                let f = &mut self.feet[side];
                f.from_ankle = Self::stance_ankle(rig, f, 0.0);
                f.from_yaw = f.yaw;
                f.from_pitch = 0.0;
                f.from_floor = f.pos.z;
                f.planted = false;
                f.walk = false;
                f.strode = false;
                f.t = 0.0;
                f.dur = 0.26;
                f.lift = 0.05 * rig.scale;
                f.to_sampled = DVec2::splat(f64::MAX);
                f.land_z = f.pos.z;
                f.land_wait = 0.0;
                self.catch_ups += 1;
            }
        }
    }

    /// The feet are on the floor under these places (as she sees them) from now on: somebody on a
    /// seat has her legs elsewhere than she stood.
    pub(super) fn stand_at(&mut self, input: &PoseInput, ankles: [Vec3; 2]) {
        for (side, at) in ankles.into_iter().enumerate().filter(|a| a.1.is_finite()) {
            let p = Self::place(self.origin, self.heading, at);
            let f = &mut self.feet[side];
            let yaw = f.yaw;
            let moved = (p.truncate() - f.pos.truncate()).length() > 1e-4;
            let floor = if moved || !f.planted {
                Self::sample_floor(input, p.truncate(), self.origin.z)
            } else {
                f.pos.z
            };
            *f = Foot::new();
            f.pos = DVec3::new(p.x, p.y, floor);
            f.yaw = yaw;
        }
    }

    /// Standing: a step for the foot furthest from where it belongs.
    fn step_to_rest(&mut self, rig: &Rig) {
        let mut worst: Option<(usize, f32)> = None;
        for side in 0..2 {
            let (rp, ryaw) = self.rest_target(rig, side, self.origin, self.heading, false);
            let off = (self.feet[side].pos - rp).truncate().length() as f32;
            let yaw_off = angle_diff(self.feet[side].yaw, ryaw).abs() as f32;
            let reach = self.to_local(self.feet[side].pos).truncate().length();
            let stranded = (self.feet[side].pos.z - self.origin.z).abs() as f32;
            let bad = (off / 0.13)
                .max(yaw_off / 12.0)
                .max(reach / (0.6 * rig.leg()))
                .max(stranded / STRANDED);
            if bad > 1.0 && worst.map(|w| bad > w.1).unwrap_or(true) {
                worst = Some((side, bad));
            }
        }
        if let Some((side, bad)) = worst {
            let mut dur = if bad > 2.5 { 0.28 } else { 0.38 };
            if rig.gait.is_some() {
                dur += (0.2 - dur) * smoothstep(40.0, 130.0, self.turn.abs());
            }
            self.step_aside(rig, side, dur, 0.045 * rig.scale);
        }
    }

    /// Standing: foot `side` steps to where it belongs, in `dur` seconds and `lift` high.
    pub(super) fn step_aside(&mut self, rig: &Rig, side: usize, dur: f32, lift: f32) {
        let f = &mut self.feet[side];
        f.from_ankle = Self::stance_ankle(rig, f, 0.0);
        f.from_yaw = f.yaw;
        f.from_pitch = 0.0;
        f.from_floor = f.pos.z;
        f.planted = false;
        f.walk = false;
        f.strode = false;
        f.t = 0.0;
        f.dur = dur;
        f.lift = lift;
        f.to_sampled = DVec2::splat(f64::MAX);
        f.land_z = f.pos.z;
        f.land_wait = 0.0;
    }

    /// A planted foot the legs cannot reach slides along the floor until they can.
    fn shuffle_unreachable(&mut self, rig: &Rig, beta: f32) {
        let reach = (rig.thigh + rig.shin) * 0.997;
        // (how far a character's pelvis comes down is not the pose's affair, and she takes
        // longer steps for her legs)
        let drop = if rig.gait.is_some() {
            MAX_DROP * 1.2
        } else {
            MAX_DROP
        };
        for side in 0..2 {
            let f = self.feet[side];
            if !f.planted {
                continue;
            }
            let u = (self.phase + if side == 0 { 0.0 } else { 0.5 }) % 1.0;
            let pitch = if f.walk && self.gait && u < beta + 0.3 {
                stance_pitch(rig, u.min(beta), beta, self.walk)
            } else {
                0.0
            };
            let a = self.to_local(Self::stance_ankle(rig, &f, pitch));
            let hip = rig.hip[side] + Vec3::Z * self.body_floor;
            let off = (a - hip).truncate();
            let down = hip.z - a.z - drop;
            let horiz_max = (reach * reach - down * down).max(0.0).sqrt();
            if off.length() > horiz_max + 0.01 && off.length() > 1e-3 {
                let pull = off.normalize() * (off.length() - horiz_max);
                let h = self.heading.to_radians();
                let (sn, cs) = (h.sin(), h.cos());
                let (px, py) = (pull.x as f64, pull.y as f64);
                self.feet[side].pos -= DVec3::new(px * cs + py * sn, -px * sn + py * cs, 0.0);
                self.shuffles += 1;
            }
        }
    }

    /// The floor under the body follows the planted feet.
    fn follow_feet_floor(&mut self, dt: f32) {
        // the floor under the body follows the planted feet
        let mut floor_sum = 0.0;
        let mut floor_n = 0.0;
        for f in &self.feet {
            let z = if f.planted {
                f.pos.z
            } else {
                f.land_z.max(f.pos.z.min(f.land_z))
            };
            floor_sum += (z - self.origin.z) as f32;
            floor_n += 1.0;
        }
        let floor_to = if floor_n > 0.0 {
            floor_sum / floor_n
        } else {
            0.0
        };
        let floor_to = floor_to.clamp(-0.6, 0.6);
        self.body_floor += (floor_to - self.body_floor) * ease_k(dt, 0.18);
    }

    fn fly(
        &mut self,
        rig: &Rig,
        input: &PoseInput,
        side: usize,
        dt: f32,
        origin: DVec3,
        heading: f64,
    ) {
        // to beside the other foot, or in the walk to where the body will be
        let remain = ((1.0 - self.feet[side].t) * self.feet[side].dur) as f64;
        let ahead = if self.gait { remain } else { 0.15 };
        // (a character spins on the spot over feet that land ahead of the turn: they came further
        // behind with every step otherwise, until her hips flew round to the other side)
        let turned = if rig.gait.is_none() {
            self.turn * 0.25
        } else {
            (self.turn * (remain as f32 + 0.16)).clamp(-60.0, 60.0)
        };
        let (to, yaw) = self.rest_target(
            rig,
            side,
            origin + (self.vel * ahead).extend(0.0),
            heading + turned as f64,
            self.gait,
        );
        self.aim(rig, side, to, yaw, remain as f32, dt);
        let f = &mut self.feet[side];
        f.t = (f.t + dt / f.dur.max(0.05)).min(1.0);
        if f.t >= 1.0 {
            // a foot whose landing height is still on its way stays up a moment longer
            // (put down at once it would drop or jump the rest)
            if (f.to_floor - f.land_z).abs() > 0.01 && f.land_wait < 0.2 {
                f.land_wait += dt;
                return;
            }
            self.land(input, side);
        }
    }

    fn land(&mut self, input: &PoseInput, side: usize) {
        let fallback = self.origin.z;
        let f = &mut self.feet[side];
        let floor = if (f.to.truncate() - f.to_sampled).length() < 0.05 {
            f.to_floor
        } else {
            Self::sample_floor(input, f.to.truncate(), fallback)
        };
        // (within a centimetre of where the swing brought it, or it gave up waiting)
        let floor = if (floor - f.land_z).abs() < 0.05 {
            floor
        } else {
            f.land_z + (floor - f.land_z).clamp(-0.05, 0.05)
        };
        f.pos = DVec3::new(f.to.x, f.to.y, floor);
        f.yaw = f.to_yaw;
        f.planted = true;
        f.t = 0.0;
        f.peel = 0.0;
        self.landed = true;
    }

    /// Update the landing floor height of the swinging feet.
    fn swing_floor(&mut self, input: &PoseInput, dt: f32) {
        let fallback = self.origin.z;
        for f in self.feet.iter_mut() {
            if !f.planted && (f.to.truncate() - f.to_sampled).length() > 0.05 {
                f.to_floor = Self::sample_floor(input, f.to.truncate(), fallback);
                f.to_sampled = f.to.truncate();
            }
            if !f.planted {
                let gap = f.to_floor - f.land_z;
                let step = (gap * ease_k(dt, 0.05) as f64).clamp(-1.8 * dt as f64, 1.8 * dt as f64);
                f.land_z = if gap.abs() < 0.002 {
                    f.to_floor
                } else {
                    f.land_z + step
                };
            }
        }
    }
}
