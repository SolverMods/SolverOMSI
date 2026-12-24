//! The walk itself: the way the keys ask for, the turn of the body, walls, vehicles, doors and
//! the jump. The game's tick calls it with the keys held, `OMSI_FOOT_DEMO` with a script.

use super::*;

/// The way to go this tick.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Go {
    /// Level, in the world; nothing to stop, at most 1 long.
    pub way: DVec2,
    pub run: bool,
    /// Where the body faces whatever way it goes (out of its eyes: to where they look); `None`
    /// it turns to the way it goes, as one sees it from outside.
    pub face: Option<f64>,
}

/// What there is to walk on and into.
pub(crate) struct Around<'a> {
    pub world: Option<&'a crate::scene::World>,
    pub humans: Option<&'a Humans>,
    /// The ways the map gives its people.
    pub paths: Option<&'a omsi_sim::traffic::Network>,
    /// The boxes of the vehicles within so many metres.
    pub vehicles: &'a dyn Fn(DVec2, f64) -> Vec<Obb>,
}

/// How the body goes when it turns by itself.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Gait {
    /// Its turn (degrees a second).
    turn: f64,
    /// Drawn in for a jump: seconds until the feet leave the ground.
    leap: f32,
}

/// How long the knees bend before a jump (s), seen from outside.
const LEAP: f32 = 0.14;
/// A body's turn: how hard it goes for the way (1/s), how fast at most (degrees a second), how
/// quickly the turn itself starts and stops (1/s).
const TURN_GAIN: f64 = 6.5;
const TURN_MAX: f64 = 320.0;
const TURN_EASE: f64 = 13.0;
/// The hardest curve one runs (m/s² to the side).
const CURVE: f64 = 9.0;

impl OnFoot {
    /// Off the ground, as soon as the knees have bent when one sees it.
    pub(crate) fn jump(&mut self) {
        // (on the knees: up first)
        if self.kneel {
            self.kneel = false;
        } else if self.seat.is_none() && self.grounded() && self.gait.leap <= 0.0 {
            if self.cam.follows() {
                self.gait.leap = LEAP;
            } else {
                self.vz = JUMP;
            }
        }
    }

    /// How far bent for a jump about to come (0 … 1): down, and up again ever quicker, so that
    /// the legs are nearly straight as they leave the ground.
    pub(crate) fn drawn_in(&self) -> f32 {
        if self.gait.leap <= 0.0 {
            return 0.0;
        }
        const DOWN: f32 = 0.5;
        let u = (1.0 - self.gait.leap / LEAP).clamp(0.0, 1.0);
        let (down, up) = ((u / DOWN).min(1.0), ((u - DOWN) / (1.0 - DOWN)).max(0.0));
        down * down * (3.0 - 2.0 * down) * (1.0 - up * up)
    }

    /// A step taken by itself (through a door, out of the cab): walked there.
    pub(crate) fn transit_step(&mut self, dt: f32) {
        let f = self;
        let Some(mut tr) = f.transit else { return };
        let dt64 = dt as f64;
        tr.t += dt;
        let k = (tr.t / tr.dur).clamp(0.0, 1.0) as f64;
        f.inside = None;
        f.seat = None;
        f.lift = 0.0;
        f.vz = 0.0;
        f.footing = None;
        f.gait = Gait::default();
        f.pos = tr.from.lerp(tr.to, k);
        f.vel = (tr.to - tr.from).truncate() / tr.dur as f64;
        if f.vel.length() > 0.1 {
            let course = f.vel.x.atan2(f.vel.y).to_degrees();
            let d = wrap(course - f.heading);
            f.heading = if f.cam == FootCam::Third {
                orbit::turned(f.heading, course, dt64)
            } else {
                wrap(f.heading + d.clamp(-220.0 * dt64, 220.0 * dt64))
            };
        }
        if k >= 1.0 {
            f.transit = None;
            f.inside = tr.after;
            f.vel = DVec2::ZERO;
            if tr.then != Then::Nothing {
                f.arrive = Some(tr.then);
            }
        } else {
            f.transit = Some(tr);
        }
    }

    /// The body turned towards the way it is to go, and going the way it faces: a walk in
    /// curves, never sideways.
    fn steer(&mut self, go: &Go, dt: f64) {
        let ahead = |h: f64| DVec2::new(h.to_radians().sin(), h.to_radians().cos());
        let pace = go.way.length().min(1.0) * self.pace(go.run);
        if !self.grounded() {
            // (in the air nothing but what is left of the turn)
            self.gait.turn *= (-dt * 1.5).exp();
            self.heading = wrap(self.heading + self.gait.turn * dt);
            let want = if pace > 0.0 { go.way.normalize_or_zero() * pace } else { self.vel };
            self.vel = approach_velocity(self.vel, want, dt, false);
            return;
        }
        let (turn, speed) = if pace > 0.0 {
            let off = wrap(go.way.x.atan2(go.way.y).to_degrees() - self.heading);
            let most = TURN_MAX.min((CURVE / self.vel.length().max(0.1)).to_degrees()) * if self.kneel { 0.4 } else { 1.0 };
            // (off the way it goes slower, and turns on the spot when that lies behind)
            let along = ((off.to_radians().cos() + 0.25) / 1.25).max(0.0);
            ((off * TURN_GAIN).clamp(-most, most), pace * along)
        } else {
            (0.0, 0.0)
        };
        self.gait.turn += (turn - self.gait.turn) * (1.0 - (-dt * TURN_EASE).exp());
        if turn == 0.0 && self.gait.turn.abs() < 0.5 {
            self.gait.turn = 0.0;
        }
        self.heading = wrap(self.heading + self.gait.turn * dt);
        let dir = ahead(self.heading);
        let side = DVec2::new(dir.y, -dir.x);
        let along = approach_velocity(DVec2::new(self.vel.dot(dir), 0.0), DVec2::new(speed, 0.0), dt, true).x;
        // (what it went to the side, looking out of the eyes, or in the curve just walked)
        let across = self.vel.dot(side) * (-dt * 12.0).exp();
        self.vel = dir * along + side * across;
    }

    /// One tick on the feet.
    pub(crate) fn walk(&mut self, go: &Go, on: &Around, dt: f32) {
        let f = self;
        let dt64 = dt as f64;
        if f.gait.leap > 0.0 {
            f.gait.leap -= dt;
            if f.gait.leap <= 0.0 && f.inside.is_none() {
                f.vz = JUMP;
            }
        }
        let third = f.cam == FootCam::Third;
        match go.face {
            // seen by the camera of `orbit` the body turns to where it goes and goes where it
            // faces (S comes towards the camera); standing it stays as it is, whichever way the
            // camera looks
            None if third => {
                let course = (go.way != DVec2::ZERO).then(|| go.way.x.atan2(go.way.y).to_degrees());
                if let Some(c) = course {
                    f.heading = orbit::turned(f.heading, c, dt64);
                }
                f.vel = orbit::stride(f.vel, f.heading, course, f.pace(go.run), f.grounded(), dt64);
            }
            None => f.steer(go, dt64),
            Some(face) => {
                let want = go.way * f.pace(go.run);
                f.vel = approach_velocity(f.vel, want, dt64, f.grounded());
                f.gait.turn = 0.0;
                // the body turns to where it goes (out of its eyes: to where they look)
                let d = wrap(face - f.heading);
                // (a person turns at most ~220°/s: the body spun round its planted feet)
                let step = if f.vel.length() < 0.3 { 110.0 } else { 220.0 } * dt64;
                f.heading = if third {
                    orbit::turned(f.heading, face, dt64)
                } else {
                    wrap(f.heading + d.clamp(-step, step))
                };
            }
        }
        if f.vel.length() < 0.02 && go.way == DVec2::ZERO {
            f.vel = DVec2::ZERO;
        }
        // inside a bus: along its cabin, with it as it drives, out through an open door
        let mut stepped_in = false;
        if let (Some((bus, local)), Some(h)) = (f.inside, on.humans) {
            let hd = h.cabin_world(bus, local).map(|x| x.1).unwrap_or(0.0).to_radians();
            let (bf, br) = (DVec2::new(hd.sin(), hd.cos()), DVec2::new(hd.cos(), -hd.sin()));
            let step = glam::Vec2::new((f.vel.dot(br) * dt64) as f32, (f.vel.dot(bf) * dt64) as f32);
            if let Some((l, w)) = h.cabin_walk(bus, local, step) {
                f.pos = w;
                f.inside = Some((bus, l));
                f.lift = 0.0;
                f.vz = 0.0;
                // at an open door, heading out of it: down onto the pavement
                let out = h.cabin_doors(bus).into_iter().find(|(inside, _, side, open)| {
                    *open && (inside.truncate() - l.truncate()).length() < 1.0 && step.x * side > 0.0005
                });
                if let Some((_, outside, _, _)) = out {
                    let z = on.world.and_then(|w| w.walk_height_near(outside.x, outside.y, outside.z)).unwrap_or(outside.z);
                    // down the step onto the pavement, walked (it was a jump of a metre)
                    f.transit = Some(Transit::walk(w, DVec3::new(outside.x, outside.y, z), None));
                }
            }
            stepped_in = true;
        } else if let Some(h) = on.humans {
            // on the pavement at an open door of the own bus, walking towards it: in
            let moving = f.vel.length() > 0.3;
            if moving {
                'buses: for bus in h.bus_ids_near(f.pos, 25.0) {
                    for (inside, outside, _, open) in h.cabin_doors(bus) {
                        // (only through a door that is open, whoever's bus it is)
                        if !open || (outside.truncate() - f.pos.truncate()).length() > 0.9 {
                            continue;
                        }
                        let Some((wi, _)) = h.cabin_world(bus, inside) else { continue };
                        if (wi.truncate() - outside.truncate()).dot(f.vel) > 0.0 {
                            // up the step into the bus, walked
                            f.transit = Some(Transit::walk(f.pos, wi, Some((bus, inside))));
                            f.lift = 0.0;
                            f.vz = 0.0;
                            stepped_in = true;
                            break 'buses;
                        }
                    }
                }
            }
        }
        // on: the ground where the feet come, a step up to 45 cm, never through walls
        // or vehicles
        let mut next = if stepped_in { f.pos.truncate() } else { f.pos.truncate() + f.vel * dt64 };
        if stepped_in {
            // (inside: the cabin said where)
        } else if let Some(w) = on.world {
            let z = f.pos.z;
            let probe = Obb { center: next, half: DVec2::splat(3.0), heading: 0.0, z0: z - 1.0, z1: z + 2.5, velocity: DVec2::ZERO, mass: 0.0, pole: None, id: -1 };
            let walls = w.data.peek().lists.collision.obstacles_near(&probe);
            // The ways the map gives the passengers are the walker's too (a gate in a fence, a
            // doorway, a staircase, a ramp): a wall a people's path goes through is no wall
            // there, and the path's height is the floor where the ground says otherwise.
            let net = on.paths;
            // (only at the crossing next to the step: a long fence with a gate at its far end
            // stays a wall along the rest of its length)
            let mut boxes: Vec<Obb> = walls
                .into_iter()
                .filter(|o| o.z0 < z + 1.6 + f.lift && o.z1 > z + 0.45 + f.lift)
                .filter(|o| {
                    let (s, c) = o.heading.sin_cos();
                    !net.is_some_and(|n| n.path_through_box(o.center, o.half + DVec2::splat(RADIUS), DVec2::new(c, -s), DVec2::new(s, c), z + f.lift, PATH_REACH, next, GATE_REACH))
                })
                .collect();
            boxes.extend((on.vehicles)(next, 20.0));
            for _ in 0..2 {
                for o in &boxes {
                    next = push_out(next, o, RADIUS);
                }
            }
            ground::settle_on_ground(f, w, net, z, &mut next);
        }
        f.pos.x = next.x;
        f.pos.y = next.y;
        // the jump (not inside a bus)
        if f.inside.is_some() {
            f.vz = 0.0;
            f.lift = 0.0;
            f.footing = None;
        }
        if f.vz > 0.0 || f.lift > 0.0 {
            f.vz -= 9.81 * dt64;
            f.lift += f.vz * dt64;
            if f.lift <= 0.0 {
                f.lift = 0.0;
                f.vz = 0.0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::walker;
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn alone() -> Around<'static> {
        Around { world: None, humans: None, paths: None, vehicles: &|_, _| Vec::new() }
    }

    fn off_the_way(f: &OnFoot) -> f64 {
        wrap(f.vel.x.atan2(f.vel.y).to_degrees() - f.heading).abs()
    }

    /// Seen from outside the walker turns to where it goes and goes where it faces: a quarter
    /// turn within a second, never sideways (but what it slides in the bend), no jump in its heading or pace.
    #[test]
    fn from_outside_the_body_turns_to_the_way_it_goes() {
        let mut f = walker();
        f.cam = FootCam::Behind;
        let east = Go { way: DVec2::X, run: false, face: None };
        let (mut last, mut speed) = (f.heading, 0.0);
        for k in 0..150 {
            f.walk(&east, &alone(), DT);
            assert!(wrap(f.heading - last).abs() < 6.0, "turned {} in a tick", wrap(f.heading - last));
            assert!((f.vel.length() - speed).abs() <= BRAKE * DT as f64 + 1e-6);
            if f.vel.length() > 0.3 {
                assert!(off_the_way(&f) < 20.0, "sideways by {} after {k} ticks", off_the_way(&f));
            }
            (last, speed) = (f.heading, f.vel.length());
        }
        assert!(wrap(f.heading - 90.0).abs() < 1.0 && (f.vel.length() - WALK).abs() < 0.01, "{} {}", f.heading, f.vel.length());
        // back the other way at a run: round in a second or so, then at the run's pace
        let west = Go { way: -DVec2::X, run: true, face: None };
        for _ in 0..180 {
            f.walk(&west, &alone(), DT);
        }
        assert!(wrap(f.heading + 90.0).abs() < 1.0 && (f.vel.length() - f.pace(true)).abs() < 0.05, "{} {}", f.heading, f.vel.length());
        // and nothing asked for: it stops, and stays facing that way
        for _ in 0..90 {
            f.walk(&Go::default(), &alone(), DT);
        }
        assert_eq!(f.vel, DVec2::ZERO);
        assert!(wrap(f.heading + 90.0).abs() < 1.0);
    }

    /// Out of the eyes nothing has changed: the body faces where they look and steps sideways.
    #[test]
    fn out_of_the_eyes_the_body_faces_where_they_look() {
        let mut f = walker();
        for _ in 0..120 {
            f.walk(&Go { way: DVec2::X, run: false, face: Some(0.0) }, &alone(), DT);
        }
        assert!(f.heading.abs() < 1e-9 && (f.vel.x - WALK).abs() < 1e-6 && f.vel.y.abs() < 1e-9);
    }

    #[test]
    fn the_knees_bend_before_a_jump_only_where_one_sees_it() {
        let mut f = walker();
        f.jump();
        assert!(f.vz > 0.0 && f.drawn_in() == 0.0);
        let mut f = walker();
        f.cam = FootCam::Behind;
        f.jump();
        assert!(f.vz == 0.0);
        let (mut top, mut bent) = (0.0f64, 0.0f32);
        for _ in 0..90 {
            f.walk(&Go::default(), &alone(), DT);
            (top, bent) = (top.max(f.lift), bent.max(f.drawn_in()));
        }
        assert!(top > 0.6 && bent > 0.8 && f.grounded() && f.drawn_in() == 0.0, "{top} {bent}");
    }
}
