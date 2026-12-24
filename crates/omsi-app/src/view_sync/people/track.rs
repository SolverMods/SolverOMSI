//! Where somebody is between two ticks. The people move in the simulation's ticks (60 a
//! second), the picture comes when it comes: whoever the camera follows, and a character with a
//! skeleton of her own, is drawn at the moment the picture shows, between the last two places
//! the simulation gave - as the player's bus is (`omsi_sim::tick`). Everybody else stays with
//! the last tick.

use super::*;

/// A place in the frame of what one stands on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Moment {
    pub t: f64,
    /// `None` on the ground (world coordinates), else in the cabin's frame of this bus.
    pub bus: Option<BusId>,
    /// Where the floor under the feet is.
    pub at: DVec3,
    /// Facing (degrees; in a bus against it).
    pub heading: f64,
    /// How high over the floor (m).
    pub lift: f64,
}

/// More than this in a tick is no step but another place (m).
const JUMP: f64 = 0.3;
/// Farther than this nobody glides: they are somewhere else (m).
const ELSEWHERE: f64 = 3.0;
/// The pace at which a jump is made up for (m/s): somebody sitting down from the aisle.
const GLIDE: f64 = 1.3;
/// Not farther behind than this while getting up (m).
const HELD: f64 = 1.6;

/// Another player's walker: how quickly it goes to where the network has it (1/s), and for how
/// long the last place heard of is carried on at its speed (s).
const CATCH_UP: f64 = 9.0;
const CARRY_ON: f64 = 0.3;

/// The last two moments, and what is left of a jump.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Track {
    prev: Option<Moment>,
    cur: Option<Moment>,
    /// Drawn this much beside the place, less from moment to moment.
    glide: DVec3,
    /// Where they were drawn last (with it).
    seen: Option<(Option<BusId>, DVec3)>,
    /// What the network said last (somebody else's walker) and how long ago.
    heard: Option<(Option<BusId>, DVec3, f64)>,
}

impl Track {
    /// The simulation's new place. The same moment again (a second sync of a paused game)
    /// takes the place of the last.
    pub fn push(&mut self, m: Moment) {
        match self.cur {
            Some(c) if m.t <= c.t + 1e-9 => self.cur = Some(Moment { t: c.t, ..m }),
            Some(c) => {
                let way = m.at - c.at;
                let dt = m.t - c.t;
                if c.bus != m.bus {
                    self.glide = DVec3::ZERO;
                } else if way.length() > ELSEWHERE {
                    self.glide = DVec3::ZERO;
                    self.prev = None;
                    self.cur = Some(m);
                    return;
                } else if way.truncate().length() > JUMP.max(9.0 * dt) {
                    // (across the floor only: up and down the pose follows by itself)
                    self.glide -= way.with_z(0.0);
                    self.prev = Some(Moment { t: c.t, ..m });
                    self.cur = Some(m);
                    return;
                }
                self.prev = Some(c);
                self.cur = Some(m);
            }
            None => self.cur = Some(m),
        }
    }

    /// The place the network gives (`at`, going at `vel`) made even: it comes a few times a
    /// second and is carried on in between.
    pub fn heard(&mut self, bus: Option<BusId>, at: DVec3, vel: DVec3, dt: f64) -> DVec3 {
        let age = match self.heard {
            Some((b, was, age)) if b == bus && was == at => age + dt,
            _ => 0.0,
        };
        self.heard = Some((bus, at, age));
        let there = at + vel * age.min(CARRY_ON);
        match self.cur {
            Some(c) if c.bus == bus && (c.at - there).length() < ELSEWHERE => {
                let on = c.at + vel * if age < CARRY_ON { dt } else { 0.0 };
                on + (there - on) * (1.0 - (-dt * CATCH_UP).exp())
            }
            _ => there,
        }
    }

    pub fn latest(&self) -> Option<Moment> {
        self.cur
    }

    /// The moment the picture shows, `behind` seconds before the last tick's.
    pub fn shown(&self, behind: f64) -> Option<Moment> {
        let c = self.cur?;
        let Some(p) = self.prev.filter(|p| p.bus == c.bus && c.t > p.t) else { return Some(Moment { t: c.t - behind, ..c }) };
        let t = (c.t - behind.max(0.0)).max(p.t);
        let k = ((t - p.t) / (c.t - p.t)).clamp(0.0, 1.0);
        Some(Moment { t, bus: c.bus, at: p.at.lerp(c.at, k), heading: p.heading + angle(p.heading, c.heading) * k, lift: p.lift + (c.lift - p.lift) * k })
    }

    /// The rest of a jump as drawn, `dt` later. `held`: getting up from a seat, one does not
    /// walk off yet - drawn where they were, the way is made up for after it.
    pub fn glide(&mut self, m: &Moment, dt: f64, held: bool) -> DVec3 {
        let len = self.glide.length();
        match self.seen.filter(|s| held && s.0 == m.bus) {
            Some((_, was)) => self.glide = (was - m.at).with_z(0.0).clamp_length_max(HELD),
            None if len > 0.0 => self.glide *= ((len - GLIDE * dt) / len).max(0.0),
            None => {}
        }
        self.seen = Some((m.bus, m.at + self.glide));
        self.glide
    }
}

/// From `a` to `b` the short way (degrees).
pub(super) fn angle(a: f64, b: f64) -> f64 {
    (b - a + 180.0).rem_euclid(360.0) - 180.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(t: f64, x: f64) -> Moment {
        Moment { t, bus: None, at: DVec3::new(x, 0.0, 0.0), heading: 0.0, lift: 0.0 }
    }

    /// A walk in ticks, looked at whenever a picture comes: even steps, never back.
    #[test]
    fn the_picture_lies_between_the_last_two_ticks() {
        let tick = 1.0 / 60.0;
        let mut track = Track::default();
        let (mut now, mut done, mut last) = (0.0, 0u32, None::<f64>);
        for _ in 0..500 {
            now += 1.0 / 144.0;
            while (done + 1) as f64 * tick <= now {
                done += 1;
                let t = done as f64 * tick;
                track.push(at(t, 1.4 * t));
            }
            let behind = tick - (now - done as f64 * tick);
            let Some(m) = track.shown(behind).filter(|_| done > 2) else { continue };
            if let Some(l) = last {
                assert!((m.at.x - l - 1.4 / 144.0).abs() < 1e-6, "a step of {}", m.at.x - l);
            }
            last = Some(m.at.x);
        }
    }

    /// Onto a seat from the aisle: the place jumps, the body goes over at a walk.
    #[test]
    fn a_jump_is_made_up_for() {
        let mut track = Track::default();
        track.push(at(0.0, 0.0));
        track.push(at(1.0 / 60.0, 0.8));
        let glided = |t: &mut Track, dt: f64, held: bool| {
            let m = t.shown(0.0).unwrap();
            m.at.x + t.glide(&m, dt, held).x
        };
        let seen = |t: &mut Track, dt: f64| glided(t, dt, false);
        let mut was = seen(&mut track, 0.0);
        assert!(was.abs() < 1e-9, "{was}");
        for _ in 0..60 {
            let x = seen(&mut track, 1.0 / 60.0);
            assert!(x >= was && x - was < 0.03);
            was = x;
        }
        assert!((was - 0.8).abs() < 1e-9);
        // up from the seat: not off it before they stand
        track.push(at(1.1, 0.0));
        for _ in 0..40 {
            assert!((glided(&mut track, 1.0 / 60.0, true) - 0.8).abs() < 1e-9);
        }
        assert!((seen(&mut track, 0.1) - 0.67).abs() < 1e-9);
        // somewhere else altogether: there at once
        track.push(at(2.0, 50.0));
        assert_eq!(seen(&mut track, 0.0), 50.0);
    }

    /// Another player's walker heard of ten times a second goes evenly all the same.
    #[test]
    fn a_walker_from_the_network_goes_evenly() {
        let mut track = Track::default();
        let vel = DVec3::new(1.4, 0.0, 0.0);
        let dt = 1.0 / 60.0;
        let (mut said, mut was) = (0.0, None::<f64>);
        for k in 0..600 {
            let t = k as f64 * dt;
            if k % 6 == 0 {
                said = 1.4 * t;
            }
            let p = track.heard(None, DVec3::new(said, 0.0, 0.0), vel, dt);
            track.push(Moment { t, bus: None, at: p, heading: 0.0, lift: 0.0 });
            if let (Some(w), true) = (was, k > 60) {
                let v = (p.x - w) / dt;
                assert!((1.0..1.8).contains(&v), "{v} m/s");
            }
            was = Some(p.x);
        }
    }
}
