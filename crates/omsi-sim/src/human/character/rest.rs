//! What her hands and her lower legs do of themselves on a seat: nobody sits for a minute with
//! both palms on the thighs like a statue.
//!
//! - On the lap each hand has its own time: it wanders a little, is put somewhere else on the
//!   thigh, turned over, stretched or half closed, rubs the thigh or taps it with the fingers.
//! - At a wheel that has nothing to do the hands stay where they hold it, and only the fingers
//!   take a new hold, or a thumb taps.
//! - A passenger's tips are put a little further on, tap the floor, one is crossed before the
//!   other, or swings.
//!
//! All of it is an offset from where hand or tip would be, on springs or along curves without a
//! corner; `solve` lays it on.

use super::life::Osc;
use super::*;

/// How a hand lies on the thigh, against its usual place there: along the thigh (a share of
/// it), outwards and up (m), the hand turned outwards, over (0 the palm down, 180 up) and closed
/// (degrees).
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Lap {
    pub along: f32,
    pub aside: f32,
    pub up: f32,
    pub yaw: f32,
    pub over: f32,
    pub curl: f32,
}

/// All of it for this frame.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Rest {
    pub lap: [Lap; 2],
    /// How far the fingers have let go of the wheel, and the thumb alone (0 … 1).
    pub open: [f32; 2],
    pub thumb: [f32; 2],
    /// Each tip from where it stands, as the hips look (m), and how much further the knees are
    /// apart, each outwards (degrees).
    pub tips: [Vec3; 2],
    pub knees: f32,
}

/// Along, aside, yaw, over, curl.
const WAYS: usize = 5;

#[derive(Debug, Clone, Default)]
struct Hand {
    at: [Osc; WAYS],
    to: [f32; WAYS],
    next: f32,
    /// Until it is turned back or let go again (s).
    back: Option<f32>,
    /// Rubbing: since when (s), and how many times to and fro.
    rub: Option<(f32, f32)>,
    /// At the wheel: a new hold or a thumb that taps, since when, how long, how many times.
    hold: Option<(bool, f32, f32, f32)>,
}

/// What one leg is at.
#[derive(Debug, Clone, Copy)]
enum Step {
    /// Taps the floor, this many times a second.
    Tap(f32),
    /// Hangs and swings.
    Swing,
    /// Is put from here to there, this high over the floor.
    Put(Vec2, Vec2, f32),
}

#[derive(Debug, Clone, Default)]
struct Leg {
    /// Where the tip stands, from where the seat has it.
    at: Vec2,
    does: Option<(Step, f32, f32)>,
}

pub(super) struct AtRest {
    seeds: [u32; 2],
    /// How much the hands are at it (0 … 1): they stop as she gets up, not from one frame to the
    /// next.
    lap: f32,
    hands: [Hand; 2],
    legs: [Leg; 2],
    next_leg: f32,
    next_hold: f32,
    /// Which leg is crossed before the other, and for how long yet.
    crossed: Option<(usize, f32)>,
    pub now: Rest,
}

/// What she may do now.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct May {
    /// The hands lie on the lap; they hold a wheel that has nothing to do.
    pub lap: bool,
    pub wheel: bool,
    /// Nothing holds the legs, and nothing pulls at her.
    pub legs: bool,
}

/// 0 … 1 … 0 without a corner.
fn bell(u: f32) -> f32 {
    (PI * u.clamp(0.0, 1.0)).sin().powi(2)
}

impl AtRest {
    pub fn new(ch: &Character, rng: &mut Rng) -> AtRest {
        let t = &ch.tuning;
        AtRest {
            seeds: std::array::from_fn(|_| (rng.unit() * 16_777_215.0) as u32),
            lap: 0.0,
            hands: std::array::from_fn(|_| Hand {
                next: rng.between(t.lap_every),
                ..Hand::default()
            }),
            legs: Default::default(),
            next_leg: rng.between(t.legs_every),
            next_hold: rng.between(t.lap_every),
            crossed: None,
            now: Rest::default(),
        }
    }

    /// `stand`: where the tips stand on this seat, from the hips and as they look.
    #[allow(clippy::too_many_arguments)]
    pub fn advance(
        &mut self,
        ch: &Character,
        may: May,
        stand: &[Vec3; 2],
        fingers: &mut hands::Fingers,
        rng: &mut Rng,
        breath: f32,
        time: f64,
        dt: f32,
    ) {
        let t = &ch.tuning;
        let d = t.drift;
        // (her breath goes through the arms into the hands)
        let (up, on_top) = breath.sin_cos();
        self.lap = approach(self.lap, if may.lap { 1.0 } else { 0.0 }, dt / 0.6);
        let on = smoothstep(0.0, 1.0, self.lap);
        for side in 0..2 {
            let (seed, h) = (self.seeds[0] ^ (0x31 + side as u32), &mut self.hands[side]);
            if may.lap {
                h.next -= dt;
                if h.next <= 0.0 && h.rub.is_none() {
                    h.next = rng.between(t.lap_every);
                    h.does(side, fingers, rng);
                }
            } else {
                // (as on the first day the next time she sits down)
                h.to = [0.0; WAYS];
                h.back = None;
            }
            if let Some(b) = &mut h.back {
                *b -= dt;
                if *b <= 0.0 {
                    (h.back, h.to[3], h.to[4]) = (None, 8.0 * rng.unit(), 0.0);
                }
            }
            let mut rubs = 0.0;
            if let Some((s, times)) = &mut h.rub {
                *s += dt * 1.15;
                let ends = smoothstep(0.0, 0.5, *s) * smoothstep(0.0, 0.5, *times - *s);
                rubs = ends * (TAU * *s).sin();
                if *s >= *times {
                    h.rub = None;
                }
            }
            for (k, (o, to)) in h.at.iter_mut().zip(h.to).enumerate() {
                // (a hand that is turned over takes its time)
                o.go(to, if k == 3 { 5.0 } else { 6.5 }, 0.85, dt);
            }
            let n = |k: u32, rate: f64| noise(seed ^ (k << 9), time * rate) * d;
            let [along, aside, yaw, over, curl] = h.at.map(|o| o.x);
            // (put down somewhere else it is lifted on its way)
            let quick = (h.at[0].v.abs() * 0.4 + h.at[1].v.abs()).min(0.4);
            self.now.lap[side] = Lap {
                along: along
                    + (0.036 * n(1, 0.21) + 0.012 * n(2, 0.57) - 0.009 * d * up) * on
                    + 0.055 * rubs * on,
                aside: aside + (0.013 * n(3, 0.17) + 0.0025 * d * on_top) * on,
                up: 0.07 * quick + 0.004 * over.abs().min(90.0) / 90.0,
                yaw: yaw + (9.0 * n(4, 0.19) + 3.0 * n(5, 0.63)) * on,
                over: over + (10.0 * n(6, 0.15) + 3.5 * n(7, 0.71) + 2.0 * d * up) * on,
                curl: curl + (9.0 * n(8, 0.24) - 2.5 * d * on_top) * on,
            };
        }
        self.hold(ch, may.wheel, fingers, rng, dt);
        self.legs(ch, may.legs, stand, rng, dt);
    }

    /// The hands on a wheel that waits: a new hold, a thumb. The wrists stay where they are.
    fn hold(
        &mut self,
        ch: &Character,
        may: bool,
        fingers: &hands::Fingers,
        rng: &mut Rng,
        dt: f32,
    ) {
        if may && fingers.rests() {
            self.next_hold -= dt;
        }
        if may && self.next_hold <= 0.0 {
            self.next_hold = rng.between(ch.tuning.lap_every);
            let new = rng.unit() < 0.55;
            let once = if new {
                (0.0, 0.7 + 0.5 * rng.unit(), 1.0)
            } else {
                let times = (1.0 + 3.0 * rng.unit()).floor();
                (0.0, 0.34 * times, times)
            };
            // (now and then both at once)
            let (one, both) = ((rng.unit() < 0.5) as usize, rng.unit() < 0.4);
            for side in 0..2 {
                if (side == one || both) && self.hands[side].hold.is_none() {
                    self.hands[side].hold = Some((new, once.0, once.1, once.2));
                }
            }
        }
        for side in 0..2 {
            let h = &mut self.hands[side];
            (self.now.open[side], self.now.thumb[side]) = (0.0, 0.0);
            if let Some((new, s, long, times)) = &mut h.hold {
                // (the bus sets off: the hand is round the rim at once)
                *s += dt * if may { 1.0 } else { 3.0 };
                let on = bell((*s / *long * *times).min(*times).fract());
                if *new {
                    self.now.open[side] = 0.32 * on;
                } else {
                    self.now.thumb[side] = 0.8 * on;
                }
                if *s >= *long {
                    h.hold = None;
                }
            }
        }
    }

    /// The lower legs: one thing at a time.
    fn legs(&mut self, ch: &Character, may: bool, stand: &[Vec3; 2], rng: &mut Rng, dt: f32) {
        let mut busy = self.legs.iter().any(|l| l.does.is_some());
        if let Some((side, left)) = &mut self.crossed {
            *left -= dt;
            if (*left <= 0.0 || !may) && !busy {
                let side = *side;
                self.crossed = None;
                self.legs[side].put(Vec2::ZERO, 0.055, 0.0, 0.8);
                self.legs[1 - side].put(Vec2::ZERO, 0.025, 0.4, 0.7);
                busy = true;
            }
        }
        if !may {
            // (whatever it was, both are put down)
            for l in &mut self.legs {
                match l.does {
                    Some((Step::Put(..), ..)) => (),
                    Some((s, at, long)) => {
                        let fades = (long - 0.35).max(at);
                        l.does = Some((s, fades, long));
                    }
                    None => (),
                }
            }
        } else if !busy {
            self.next_leg -= dt;
            if self.next_leg <= 0.0 {
                self.next_leg = rng.between(ch.tuning.legs_every);
                self.begin(stand, rng);
            }
        }
        // (crossed they need room above)
        let apart = if self.crossed.is_some() { 7.0 } else { 0.0 };
        self.now.knees += (apart - self.now.knees) * ease_k(dt, 0.22);
        for (side, l) in self.legs.iter_mut().enumerate() {
            let mut tip = l.at.extend(0.0);
            if let Some((what, s, long)) = &mut l.does {
                *s += dt;
                let u = (*s / *long).clamp(0.0, 1.0);
                match *what {
                    Step::Tap(rate) => {
                        let ends = smoothstep(0.0, 0.25, *s) * smoothstep(0.0, 0.25, *long - *s);
                        tip.z += 0.024 * ends * (PI * rate * *s).sin().powi(2);
                    }
                    Step::Swing => {
                        let ends = smoothstep(0.0, 0.6, *s) * smoothstep(0.0, 0.9, *long - *s);
                        tip.z += 0.042 * ends;
                        tip.y += 0.055 * ends * (TAU * 0.83 * *s).sin();
                    }
                    Step::Put(from, to, up) => {
                        let on = from.lerp(to, smoothstep(0.0, 1.0, u));
                        tip = on.extend(up * bell(u));
                        l.at = on;
                    }
                }
                if u >= 1.0 {
                    l.does = None;
                }
            }
            self.now.tips[side] = tip;
        }
    }

    fn begin(&mut self, stand: &[Vec3; 2], rng: &mut Rng) {
        let r = rng.unit();
        let one = (rng.unit() < 0.5) as usize;
        if let Some((side, _)) = self.crossed {
            // (the one that is before the other keeps time, nothing else has room)
            let rate = rng.between([1.6, 2.3]);
            let times = (2.0 + 4.0 * rng.unit()).floor();
            self.legs[side].does = Some((Step::Tap(rate), 0.0, times / rate));
        } else if r < 0.34 {
            let rate = rng.between([1.9, 3.1]);
            let times = (3.0 + 6.0 * rng.unit()).floor();
            self.legs[one].does = Some((Step::Tap(rate), 0.0, times / rate));
        } else if r < 0.62 {
            let s = SIDE[one];
            let to = Vec2::new(s * rng.between([-0.012, 0.04]), rng.between([-0.05, 0.06]));
            self.legs[one].put(to, 0.022, 0.0, 0.55);
        } else if r < 0.82 {
            self.legs[one].does = Some((Step::Swing, 0.0, rng.between([3.0, 7.0])));
        } else {
            // the lower legs crossed just over the floor, this one before the other, which goes back
            // to make room (the boots are wide)
            let (s, other) = (SIDE[one], 1 - one);
            let [a, b] = [one, other].map(|k| stand[k].truncate());
            let mid = (a + b) * 0.5;
            self.legs[other].put(mid + Vec2::new(s * 0.012, -0.085) - b, 0.02, 0.0, 0.7);
            self.legs[one].put(mid + Vec2::new(-s * 0.012, 0.11) - a, 0.055, 0.35, 0.95);
            self.crossed = Some((one, rng.between([7.0, 18.0])));
        }
    }

    /// She is up: the tips stand where the pose has them.
    pub fn up(&mut self) {
        self.legs = Default::default();
        self.crossed = None;
        (self.now.tips, self.now.knees) = ([Vec3::ZERO; 2], 0.0);
    }
}

impl Leg {
    /// Put the tip there, this high over the floor on its way, after a while and in a time (s).
    fn put(&mut self, to: Vec2, up: f32, after: f32, long: f32) {
        self.does = Some((Step::Put(self.at, to, up), -after, long));
    }
}

impl Hand {
    /// Something else to do on the lap.
    fn does(&mut self, side: usize, fingers: &mut hands::Fingers, rng: &mut Rng) {
        let r = rng.unit();
        if r < 0.3 {
            // (all fingers one after the other, or the forefinger alone)
            let alone = rng.unit() < 0.35;
            fingers.tap(
                side,
                (1.0 + 4.0 * rng.unit()).floor() + 1.0,
                rng.between([1.9, 3.6]),
                alone,
            );
        } else if r < 0.6 {
            self.to[0] = rng.between([-0.11, 0.1]);
            self.to[1] = rng.between([-0.022, 0.026]);
            self.to[2] = rng.between([-13.0, 15.0]);
            if self.back.is_none() {
                self.to[3] = rng.between([-6.0, 16.0]);
            }
        } else if r < 0.78 {
            // over on its back, half open, for a moment
            self.to[3] = rng.between([75.0, 128.0]);
            self.to[4] = rng.between([-4.0, 16.0]);
            self.back = Some(rng.between([1.8, 6.0]));
        } else if r < 0.9 {
            // stretched, or half a fist
            self.to[4] = if rng.unit() < 0.5 {
                rng.between([-20.0, -12.0])
            } else {
                rng.between([18.0, 34.0])
            };
            self.back = Some(rng.between([0.7, 2.4]));
        } else {
            self.rub = Some((0.0, (2.0 + 3.0 * rng.unit()).floor()));
        }
    }
}
