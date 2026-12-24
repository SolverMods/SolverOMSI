//! Whatever she does, one thing after the other as somebody at the keys has her do it: nothing
//! of her is anywhere else all at once.

use super::tests::{Walker, drone};
use super::*;

/// The way the game steers a body (see `OnFoot::steer` of the app): it turns to the way it is to
/// go and goes the way it faces, its heading between -180 and 180 degrees.
struct Steered {
    w: Walker,
    turn: f64,
}

fn wrap(a: f64) -> f64 {
    (a + 180.0).rem_euclid(360.0) - 180.0
}

impl Steered {
    fn new(ch: &Character, seed: u32, heading: f64) -> Steered {
        let mut w = Walker::new(ch, seed);
        w.heading = wrap(heading);
        Steered { w, turn: 0.0 }
    }

    /// Towards this course at this pace; none: she stops.
    fn steer(&mut self, course: Option<f64>, pace: f64, dt: f32) -> f64 {
        let (w, t) = (&mut self.w, dt as f64);
        let (turn, speed) = match course {
            Some(c) => {
                let off = wrap(c - w.heading);
                let most = (9.0 / w.speed.max(0.1)).to_degrees().min(320.0);
                let along = ((off.to_radians().cos() + 0.25) / 1.25).max(0.0);
                ((off * 6.5).clamp(-most, most), pace * along)
            }
            None => (0.0, 0.0),
        };
        self.turn += (turn - self.turn) * (1.0 - (-t * 13.0).exp());
        w.heading = wrap(w.heading + self.turn * t);
        speed
    }
}

/// The furthest a joint goes in a sixtieth of a second, everything that hangs on her as well.
fn furthest(ch: &Character, was: &[Vec3], s: &CharacterState, dt: f32) -> (f32, String) {
    let mut most = (0.0, String::new());
    for (k, (a, b)) in was.iter().zip(&s.joints).enumerate() {
        let d = (b.p - *a).length() * 1e2 / (dt * 60.0).max(1.0);
        if d > most.0 {
            most = (d, ch.joints[k].name.clone());
        }
    }
    most
}

#[test]
fn character_turns_on_the_spot_in_one_piece() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    let mut worst = (0.0f32, String::new());
    for before in ["standing", "stopping", "in a bus", "a gesture"] {
        let mut here = (0.0f32, String::new());
        for by in [60.0, 90.0, 120.0, 170.0, 180.0] {
            for side in [-1.0, 1.0] {
                for seed in 1..=8u32 {
                    let mut s = Steered::new(ch, seed, seed as f64 * 77.0);
                    let dt = 1.0 / 60.0;
                    let mut was: Vec<Vec3> = Vec::new();
                    let start = 150 + 9 * seed as usize;
                    let course = {
                        let go = s.w.heading;
                        wrap(go + by * side)
                    };
                    for n in 0..start + 180 {
                        let walks = before == "stopping" && n < start - 24;
                        let to = if n >= start && wrap(course - s.w.heading).abs() > 25.0 {
                            Some(course)
                        } else if walks {
                            Some(s.w.heading)
                        } else {
                            None
                        };
                        let speed = s.steer(to, 1.4, dt);
                        if before == "a gesture" && n + 40 == start {
                            s.w.state.play(ch, "idle_tail");
                        }
                        s.w.go_as(ch, speed, 0.0, dt, |i| {
                            if before == "in a bus" {
                                i.bus = Bus::Moving;
                                i.pose.hold = 0.6;
                                i.accel = Vec3::new((n as f32 * 0.03).sin(), 1.0, 0.0);
                            }
                        });
                        let (d, what) = furthest(ch, &was, &s.w.state, dt);
                        if d > here.0 && n > 5 {
                            here = (
                                d,
                                format!(
                                    "{what}, by {by} to {side} seed {seed}, {:.2} s on, heading {:.1}",
                                    (n as f32 - start as f32) * dt,
                                    s.w.heading
                                ),
                            );
                        }
                        was = s.w.state.joints.iter().map(|x| x.p).collect();
                    }
                }
            }
        }
        println!("turning, {before}: {:.1} cm {}", here.0, here.1);
        if here.0 > worst.0 {
            worst = here;
        }
    }
    assert!(worst.0 < 20.0, "{worst:?}");
}

/// What somebody at the keys has her do for a while.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Act {
    Stand,
    /// Pace, and the bend of the way (degrees a second).
    Go(f64, f64),
    /// By so many degrees, on the spot.
    Turn(f64),
    /// Going at this pace.
    Jump(f64),
    Kneel,
    /// On a passenger seat that looks another way by so much, or at the wheel.
    Sit(f64),
    Drive(f64),
    /// Standing in a bus that goes, walking about in it at this pace.
    Ride(f64),
}

/// A game round her: it moves her and tells her what the app does (`Live::step` there), with
/// its springs.
struct Game<'a> {
    ch: &'a Character,
    s: Steered,
    rng: Rng,
    act: Act,
    left: f32,
    /// The way she is to go, or to face on a seat.
    course: f64,
    /// As it is drawn: the heading and the speed after the app's smoothing, the crouch.
    heading: f64,
    vel: DVec2,
    low: f32,
    kneel: (f32, f32),
    dip: (f32, f32),
    /// Off the ground: height, speed up, since when, and the way her legs go on there.
    air: Option<(f64, f64, f64, DVec3)>,
    /// How long something is in her way yet, and how much of her pace it leaves her.
    wall: (f32, f64),
    accel: Vec2,
    pull: Vec2,
    /// The floor's frame: 0 the street, with a kerb here and there.
    frame: u64,
    hold: f32,
    t: f32,
    log: Vec<String>,
}

const JUMP: f64 = 4.0;

impl<'a> Game<'a> {
    fn new(ch: &'a Character, seed: u32) -> Game<'a> {
        let s = Steered::new(ch, seed, seed as f64 * 131.0);
        Game {
            ch,
            heading: s.w.heading,
            course: s.w.heading,
            s,
            rng: Rng::new(seed ^ 0x5bd1),
            act: Act::Stand,
            left: 2.0,
            vel: DVec2::ZERO,
            low: 0.0,
            kneel: (0.0, 0.0),
            dip: (0.0, 0.0),
            air: None,
            wall: (0.0, 1.0),
            accel: Vec2::ZERO,
            pull: Vec2::ZERO,
            frame: 0,
            hold: 0.0,
            t: 0.0,
            log: Vec::new(),
        }
    }

    fn unit(&mut self) -> f64 {
        self.rng.unit() as f64
    }

    /// The next thing she does.
    fn next(&mut self) {
        let u = self.unit();
        let side = if self.unit() < 0.5 { -1.0 } else { 1.0 };
        let bend = if self.unit() < 0.4 {
            0.0
        } else {
            side * self.unit() * 70.0
        };
        let in_bus = self.frame != 0;
        let (act, long) = match (in_bus, u) {
            (_, u) if u < 0.12 => (Act::Stand, 0.3 + 4.0 * self.unit()),
            (_, u) if u < 0.34 => (
                Act::Turn(side * (30.0 + 150.0 * self.unit())),
                0.3 + 2.2 * self.unit(),
            ),
            (false, u) if u < 0.5 => (
                Act::Go([0.7, 1.4, 2.0][(self.unit() * 3.0) as usize % 3], bend),
                0.4 + 4.0 * self.unit(),
            ),
            (false, u) if u < 0.66 => (Act::Go(3.8, bend), 0.4 + 4.0 * self.unit()),
            (false, u) if u < 0.74 => (
                Act::Jump([0.0, 1.4, 3.8][(self.unit() * 3.0) as usize % 3]),
                1.0 + self.unit(),
            ),
            (false, u) if u < 0.8 => (Act::Kneel, 1.0 + 3.0 * self.unit()),
            (true, u) if u < 0.6 => (Act::Ride(0.0), 1.0 + 4.0 * self.unit()),
            (true, u) if u < 0.8 => (Act::Ride(1.4), 0.5 + 2.0 * self.unit()),
            (_, u) if u < 0.93 => (
                Act::Sit(side * 180.0 * self.unit()),
                0.6 + 8.0 * self.unit(),
            ),
            _ => (
                Act::Drive(side * 180.0 * self.unit()),
                0.6 + 6.0 * self.unit(),
            ),
        };
        // now and then into a bus or out of it: another floor, where everything lies otherwise
        if self.air.is_none() && self.unit() < 0.08 {
            self.frame = if in_bus {
                0
            } else {
                1 + (self.unit() * 3.0) as u64
            };
            let by = self.unit() * 360.0;
            self.s.w.at = DVec3::new(self.unit() * 40.0, self.unit() * 40.0, self.unit());
            (self.s.w.heading, self.heading) =
                (wrap(self.s.w.heading + by), wrap(self.heading + by));
            (self.vel, self.s.w.speed) = (DVec2::ZERO, 0.0);
        }
        // (from one seat to another she gets up, and jumps when she stands)
        let seat = |a: Act| matches!(a, Act::Sit(_)) as u8 + 2 * matches!(a, Act::Drive(_)) as u8;
        let act = if seat(self.act) != 0 && seat(act) != 0 && seat(act) != seat(self.act)
            || matches!(act, Act::Jump(_)) && self.s.w.state.pose.sit > 0.0
        {
            Act::Stand
        } else {
            act
        };
        self.act = act;
        self.left = long as f32;
        self.course = self.s.w.heading
            + match act {
                Act::Turn(by) | Act::Sit(by) | Act::Drive(by) => by,
                Act::Go(..) if self.unit() < 0.3 => side * 180.0 * self.unit(),
                _ => 0.0,
            };
        if matches!(act, Act::Jump(_)) && self.air.is_none() {
            self.air = Some((0.0, JUMP, 0.0, DVec3::ZERO));
        }
        if self.unit() < 0.3 {
            let k =
                (self.unit() * self.ch.clips.len() as f64) as usize % self.ch.clips.len().max(1);
            if let Some(c) = self.ch.clips.get(k) {
                self.s.w.state.play(self.ch, &c.name);
            }
        }
        if self.unit() < 0.15 {
            self.wall = (0.05 + 0.4 * self.rng.unit(), self.unit());
        }
        self.log.push(format!("{:.1} {act:?}", self.t));
    }

    /// One frame.
    fn advance(&mut self, dt: f32) {
        self.t += dt;
        self.left -= dt;
        if self.left <= 0.0 && self.air.is_none() {
            self.next();
        }
        let d = dt as f64;
        let sits = matches!(self.act, Act::Sit(_) | Act::Drive(_));
        let rising = !sits && self.s.w.state.pose.sit > 0.02;
        let (course, pace) = match self.act {
            Act::Go(pace, bend) => {
                self.course += bend * d;
                (Some(self.course), pace)
            }
            Act::Jump(pace) if pace > 0.0 => (Some(self.course), pace),
            Act::Ride(pace) if pace > 0.0 => (Some(self.course), pace),
            Act::Turn(_) if wrap(self.course - self.s.w.heading).abs() > 25.0 => {
                (Some(self.course), 1.4)
            }
            _ => (None, 0.0),
        };
        if sits {
            // (she is put onto it, and the app brings her round)
            (self.s.w.heading, self.s.w.speed, self.s.turn) = (wrap(self.course), 0.0, 0.0);
        } else if self.air.is_none() && !rising {
            let to = self.s.steer(course, pace, dt);
            let most = if to < self.s.w.speed { 6.5 } else { 3.6 } * d;
            self.s.w.speed += (to - self.s.w.speed).clamp(-most, most);
        } else if rising {
            self.s.w.speed = 0.0;
        }
        let k = |tau: f64| 1.0 - (-d / tau).exp();
        self.wall.0 -= dt;
        let real = self.s.w.speed * if self.wall.0 > 0.0 { self.wall.1 } else { 1.0 };
        let h = self.s.w.heading.to_radians();
        let way = DVec2::new(h.sin(), h.cos()) * real;
        self.s.w.at += (way * d).extend(0.0);
        self.vel += (way - self.vel) * k(0.05);
        if !rising {
            let turn = angle_diff(self.heading, self.s.w.heading) * k(0.045);
            self.heading = wrap(self.heading + turn.clamp(-600.0 * d, 600.0 * d));
        }
        // --- the jump, the knees that give, kneeling
        let mut lift = 0.0;
        let mut stride = 1.0;
        if let Some((z, v, since, along)) = &mut self.air {
            *v -= 9.81 * d;
            *z += *v * d;
            *since += d;
            lift = z.max(0.0);
            let left = (*v + (*v * *v + 2.0 * 9.81 * lift).sqrt()) / 9.81;
            let ease = |u: f64| {
                let u = u.clamp(0.0, 1.0);
                u * u * (3.0 - 2.0 * u)
            };
            stride = ease(1.0 - *since / 0.24).max(if *v < 0.0 {
                ease((0.4 - left) / 0.36)
            } else {
                0.0
            });
            *along += (self.vel * stride * d).extend(0.0);
        }
        let flies = self.air.is_some() && lift > 0.0;
        if self.air.is_some() && !flies {
            self.dip.1 += 2.8;
            self.air = None;
        }
        for _ in 0..4 {
            let h = dt * 0.25;
            self.dip.1 += (-self.dip.0 * 85.0 - self.dip.1 * 13.0) * h;
            self.dip.0 += self.dip.1 * h;
        }
        let tuck = 0.2 * ((lift as f32 - 0.14) / 0.41).clamp(0.0, 1.0);
        let kneel = if self.act == Act::Kneel { 0.42 } else { 0.0 };
        self.kneel.0 += (kneel - self.kneel.0) * (1.0 - (-dt * 9.0).exp());
        self.kneel.1 += (self.kneel.0 - self.kneel.1) * ease_k(dt, 0.07);
        let want = self.kneel.1 + self.dip.0.max(0.0) + tuck;
        self.low += (want - self.low) * ease_k(dt, 0.022);
        // --- the bus: it sets off, brakes, goes round a corner
        let moves = self.frame != 0 && !matches!(self.act, Act::Stand);
        if self.rng.unit() < dt * 0.7 {
            self.accel = if moves {
                Vec2::new(self.rng.unit() - 0.5, self.rng.unit() - 0.6) * 5.0
            } else {
                Vec2::ZERO
            };
        }
        if !moves {
            self.accel = Vec2::ZERO;
        }
        self.pull += (self.accel - self.pull) * ease_k(dt, 0.12);
        self.hold = if moves && !sits { 0.6 } else { 0.0 };
        let hip = Vec3::new(0.0, -0.3, 0.52);
        let ground = |q: DVec2| Some(if (q.x * 0.37).sin() > 0.8 { 0.14 } else { 0.0 });
        let floor: &dyn Fn(DVec2) -> Option<f64> = &ground;
        let mut at = self.s.w.at;
        if self.frame == 0 {
            at.z = ground(at.truncate()).unwrap_or(0.0);
        }
        let wheel = [0, 1].map(|s| Vec3::new(SIDE[s] * 0.2, 0.18, 0.92));
        let state = &mut self.s.w.state;
        let feet = state
            .posed()
            .filter(|_| state.pose.sit > 0.0 || sits)
            .map(|q| q.ankle.map(|a| a - Vec3::Z * self.ch.rig.ankle_h));
        let i = CharacterInput {
            pose: PoseInput {
                activity: if sits {
                    Activity::Sit
                } else if self.vel.length() > 0.1 {
                    Activity::Walk
                } else {
                    Activity::Stand
                },
                origin: self.air.filter(|_| flies).map_or(at, |a| a.3),
                heading: self.heading,
                velocity: self.vel * stride,
                frame: if flies { u64::MAX } else { self.frame },
                seat: sits.then_some(hip - Vec3::Z * self.ch.rig.seat_lift),
                seat_pelvis: sits.then_some(hip),
                grips: matches!(self.act, Act::Drive(_)).then_some(wheel),
                hold: self.hold,
                sway: self.pull,
                floor: (self.frame == 0 && !flies).then_some(floor),
                ..Default::default()
            },
            feet: feet.filter(|_| matches!(self.act, Act::Sit(_)) || !sits),
            coil: sits.then_some(if matches!(self.act, Act::Drive(_)) {
                "belt_left"
            } else {
                "lap_left"
            }),
            bus: match (self.frame, moves) {
                (0, _) => Bus::None,
                (_, true) => Bus::Moving,
                _ => Bus::Standing,
            },
            accel: if flies {
                Vec3::Z * -9.81
            } else {
                self.pull.extend((self.dip.1 * 5.0).clamp(0.0, 9.0))
            },
            crouch: self.low.clamp(0.0, 0.56),
            ..Default::default()
        };
        state.advance(self.ch, &i, dt);
    }
}

/// The furthest anything of her went in a sixtieth, and the furthest a tip slid that stood (cm;
/// what, when).
type Worst = [Vec<(f32, String)>; 2];

/// `minutes` of a session.
fn play(ch: &Character, seed: u32, minutes: f32) -> Worst {
    let mut g = Game::new(ch, seed);
    let mut was: Vec<Vec3> = Vec::new();
    let mut most: Vec<(f32, String)> = Vec::new();
    // (where each tip was put down, how far it has slid from there)
    let mut stood: [Option<(DVec3, f32)>; 2] = [None; 2];
    let mut slid: Vec<(f32, String)> = Vec::new();
    let mut last = -9.0f32;
    let mut level = (0, 0.0);
    while g.t < minutes * 60.0 {
        // (a minute at 60 pictures a second, a minute at 30, and now and then a hitch)
        let mut dt = if (g.t / 60.0) as u32 % 2 == 0 {
            1.0 / 60.0
        } else {
            1.0 / 30.0
        };
        if g.rng.unit() < dt / 15.0 {
            dt = 0.2;
        }
        g.advance(dt);
        // (up a kerb the game puts her in one frame, and her body comes after)
        let now = (g.s.w.state.pose.frame, g.s.w.state.pose.origin.z);
        if now.0 == level.0 {
            was.iter_mut().for_each(|p| p.z += (level.1 - now.1) as f32);
        }
        let (d, what) = furthest(ch, &was, &g.s.w.state, dt);
        was.clear();
        was.extend(g.s.w.state.joints.iter().map(|x| x.p));
        let was_frame = level.0;
        level = (g.s.w.state.pose.frame, g.s.w.state.pose.origin.z);
        for (side, stood) in stood.iter_mut().enumerate() {
            let (p, k) = (&g.s.w.state.pose, ch.body.tip[side]);
            // (within a hitch it may have been up and down again)
            if !p.planted(side)
                || p.sit > 0.0
                || g.air.is_some()
                || was_frame != level.0
                || dt > 0.1
            {
                if let Some((_, far)) = stood.take().filter(|s| s.1 > 1.0) {
                    slid.push((
                        far,
                        format!(
                            "seed {seed} until {:.2} s ({:.0} ms), {side}, v {:.1} turn {:.0}, {} times drawn along, after {}",
                            g.t,
                            dt * 1e3,
                            p.speed,
                            p.turn,
                            p.shuffles,
                            g.log[g.log.len().saturating_sub(3)..].join(", ")
                        ),
                    ));
                }
                continue;
            }
            let end = g.s.w.state.joints[k].point(ch.end(k) - ch.joints[k].rest);
            let h = glam::DQuat::from_rotation_z(-p.heading.to_radians());
            let at = p.origin + h * end.as_dvec3();
            let (from, far) = stood.get_or_insert((at, 0.0));
            *far = far.max((at - *from).truncate().length() as f32 * 1e2);
        }
        if d > 12.0 && g.t > 1.0 {
            let p = &g.s.w.state.pose;
            let line = (
                d,
                format!(
                    "seed {seed} {:.2} s {what} ({:.0} ms, sit {:.2} walk {:.2} v {:.1} turn {:.0} {}{}) after {}",
                    g.t,
                    dt * 1e3,
                    p.sit,
                    p.walk,
                    p.speed,
                    p.turn,
                    if g.air.is_some() { "air " } else { "" },
                    g.s.w.state.playing(ch).unwrap_or("-"),
                    g.log[g.log.len().saturating_sub(4)..].join(", ")
                ),
            );
            // (one line for each thing that happens, not for each frame of it)
            if g.t - last > 0.4 {
                most.push(line);
            } else if most.last().is_some_and(|m| m.0 < d) {
                *most.last_mut().unwrap() = line;
            }
            last = g.t;
        }
    }
    [most, slid]
}

#[test]
fn character_is_never_anywhere_else_at_once() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    let set = |n: &str, d: u32| {
        std::env::var(n)
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(d)
    };
    let (first, minutes) = (set("SESSION_SEED", 1), set("SESSION_MINUTES", 10));
    let mut all = Worst::default();
    std::thread::scope(|s| {
        let runs: Vec<_> = (first..first + 4)
            .map(|seed| s.spawn(move || play(ch, seed, minutes as f32)))
            .collect();
        for r in runs {
            for (all, one) in all.iter_mut().zip(r.join().unwrap()) {
                all.extend(one);
            }
        }
    });
    for (what, all) in ["went in a sixtieth", "a tip slid"].iter().zip(&mut all) {
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        let over = |cm: f32| all.iter().filter(|a| a.0 > cm).count();
        println!(
            "{what}: over 2 cm {}, 5 {}, 12 {}, 20 {}",
            over(2.0),
            over(5.0),
            over(12.0),
            over(20.0)
        );
        for (d, what) in all.iter().take(set("SESSION_LINES", 8) as usize) {
            println!("{d:.1} cm {what}");
        }
    }
    let [far, slid] = &all;
    assert!(far.first().is_none_or(|a| a.0 < 20.0), "{:?}", far[0]);
    // (a tip that stands stays where it is; a leg that cannot reach it any more, the keys turned
    // about at a run, draws it along. It was up to 2.8 m)
    assert!(slid.first().is_none_or(|a| a.0 < 15.0), "{:?}", slid[0]);
}
