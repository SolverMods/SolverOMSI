//! The camera round the walker and the way the body turns under it, as Roblox's "Classic"
//! camera and character do it: the view swings freely round the head and turns nobody, the
//! keys walk where the view looks, and the body turns to where it goes. Nothing here knows
//! the game: the walls come in as a question ("how far is it clear that way?").

use glam::{DVec2, DVec3};
use omsi_sim::collision::Obb;

/// How far the view looks down on the walker and up at them (degrees), as in Roblox.
pub(super) const PITCH: (f32, f32) = (-80.0, 80.0);
/// Roblox's own gains (`CameraInput` of its PlayerModule: `ROTATION_SPEED_MOUSE`, half a
/// degree across and 0.77 of that up and down; `ROTATION_SPEED_KEYS`, 120 degrees a second):
/// degrees across, up and down for each count of the mouse and for each second an arrow is
/// held. The counts are the mouse's own (raw input), so neither the frame rate, the window's
/// size nor the screen's scaling change them. (Its arrows turn across only.)
const MOUSE: (f32, f32) = (0.5, 0.5 * 0.77);
pub(super) const ARROWS: (f32, f32) = (120.0, 120.0 * 0.77);

/// What the mouse's own way of `dx`, `dy` counts turns the view by (degrees), at the game's
/// "mouse look sensitivity" `sens` (1: as in Roblox with its slider in the middle).
pub(super) fn by_mouse(dx: f32, dy: f32, sens: f32) -> (f32, f32) {
    (dx * MOUSE.0 * sens, dy * MOUSE.1 * sens)
}
/// The nearest the camera comes by the wheel (m; nearer still is the walker's own eyes), the
/// furthest it goes and where it is at first.
pub(super) const NEAREST: f64 = 1.0;
pub(super) const FURTHEST: f64 = 12.0;
pub(super) const USUAL: f64 = 3.2;
/// Out of the eyes with F2 the camera is never put nearer than this (m): the wheel, which
/// went in to the eyes, left the distance at the nearest.
const OUT_AT_LEAST: f64 = 2.5;
/// Where the camera starts from as it leaves the eyes (m).
const FROM_THE_EYES: f64 = 0.3;
/// Aboard a bus the camera stays this near (m): behind it are the other seats and people.
const ABOARD: f64 = 3.0;
/// The room kept between the camera and what is behind it (m): its near plane is 0.1.
const SKIN: f64 = 0.2;
/// The least height of the camera over the ground (m).
const OVER_GROUND: f64 = 0.25;
/// Nearer than this (m) the figure is not drawn (one would look into its head); it is drawn
/// again a little further out, so that it does not flicker between the two.
const HIDE: (f64, f64) = (0.45, 0.55);
/// How far to either side of the way back to the camera, and over and under it, walls are felt
/// (degrees), and the widest gap between two feelers (degrees, and m at the camera).
const FEEL: (f64, f64) = (25.0, 10.0);
const FEEL_STEP: (f64, f64) = (5.0, 0.4);
/// How far to the right of the head the camera is with the mouse locked (m).
const SHOULDER: f64 = 0.45;

/// How quickly the body turns to where it goes: a share of what is left per second, and at
/// least so many degrees a second. Half a turn takes 0.19 s, a quarter 0.15 s.
const TURN_SHARE: f64 = 18.0;
const TURN_LEAST: f64 = 300.0;
/// Getting going and stopping (m/s^2), on the ground and in the air.
const GO: (f64, f64) = (9.0, 5.0);
const STOP: (f64, f64) = (12.0, 2.0);

fn wrap(a: f64) -> f64 {
    (a + 180.0).rem_euclid(360.0) - 180.0
}

/// The share of the way gone in `dt` at `rate` per second.
fn share(rate: f64, dt: f64) -> f64 {
    1.0 - (-dt * rate).exp()
}

/// Unit vector the view looks along.
pub(super) fn looking(yaw: f64, pitch: f64) -> DVec3 {
    let (y, p) = (yaw.to_radians(), pitch.to_radians());
    DVec3::new(y.sin() * p.cos(), y.cos() * p.cos(), p.sin())
}

/// The heading a body has `dt` later that turns from `heading` to `face` (degrees), the
/// shorter way round.
pub(super) fn turned(heading: f64, face: f64, dt: f64) -> f64 {
    let left = wrap(face - heading);
    let step = (left.abs() * share(TURN_SHARE, dt)).max(TURN_LEAST * dt).min(left.abs());
    wrap(heading + step * left.signum())
}

/// The velocity `dt` later of a body that goes where it faces (`heading`, already turned this
/// frame) and wants to go towards `course` at `pace` (None: to stop). It never slides: the
/// speed is always along the heading, and builds up as the heading comes round.
pub(super) fn stride(vel: DVec2, heading: f64, course: Option<f64>, pace: f64, grounded: bool, dt: f64) -> DVec2 {
    let h = heading.to_radians();
    let want = course.map_or(0.0, |c| pace * wrap(c - heading).to_radians().cos().max(0.0));
    let speed = vel.length();
    let (ground, air) = if speed > want { STOP } else { GO };
    let step = if grounded { ground } else { air } * dt;
    DVec2::new(h.sin(), h.cos()) * (speed + (want - speed).clamp(-step, step))
}

/// The distance the wheel's `notches` (in: positive) make of `dist`; None: in to the eyes.
pub(super) fn zoomed(dist: f64, notches: f32) -> Option<f64> {
    let d = dist * (1.0 - 0.14 * notches.clamp(-4.0, 4.0) as f64);
    (d >= NEAREST).then_some(d.min(FURTHEST))
}

/// `from` and `dir` in the frame of box `o` (across, along, up from its middle) and its half
/// extents.
fn in_box(from: DVec3, dir: DVec3, o: &Obb) -> [(f64, f64, f64); 3] {
    let (s, c) = o.heading.sin_cos();
    let (right, fwd) = (DVec2::new(c, -s), DVec2::new(s, c));
    let (rel, d) = (from.truncate() - o.center, dir.truncate());
    [
        (rel.dot(right), d.dot(right), o.half.x),
        (rel.dot(fwd), d.dot(fwd), o.half.y),
        (from.z - (o.z0 + o.z1) * 0.5, dir.z, (o.z1 - o.z0) * 0.5),
    ]
}

/// How far `p` is out of box `o` (m, on the axis it is furthest out on); under 0 in it.
fn out_by(p: DVec3, o: &Obb) -> f64 {
    in_box(p, DVec3::ZERO, o)
        .iter()
        .map(|(p, _, h)| p.abs() - h)
        .fold(f64::MIN, f64::max)
}

/// Whether `p` is in box `o`.
pub(super) fn is_in(p: DVec3, o: &Obb) -> bool {
    out_by(p, o) < 0.0
}

/// How far the ray from `from` along the unit vector `dir` goes before it comes within `skin`
/// of box `o`; None when it does not within `len`. A box `from` is in is not in the way (a
/// station hall, a covered stop: their boxes are their outsides).
pub(super) fn ray_to_box(from: DVec3, dir: DVec3, len: f64, o: &Obb, skin: f64) -> Option<f64> {
    if is_in(from, o) {
        return None;
    }
    let axes = in_box(from, dir, o);
    // (already nearer than the skin: by the box itself, or every way would be shut)
    let close = out_by(from, o) < skin;
    let grow = if close { 0.0 } else { skin };
    let (mut t0, mut t1) = (0.0f64, f64::INFINITY);
    for (p, d, h) in axes {
        let h = h + grow;
        if d.abs() < 1e-9 {
            if p.abs() > h {
                return None;
            }
            continue;
        }
        let (a, b) = ((-h - p) / d, (h - p) / d);
        t0 = t0.max(a.min(b));
        t1 = t1.min(a.max(b));
    }
    let t = if close { (t0 - skin).max(0.0) } else { t0 };
    (t0 <= t1 && t <= len).then_some(t)
}

/// How far the ray from `from`, in box `o`, goes before it is out of it (0 when it is out on
/// the side it goes to).
pub(super) fn ray_out_of_box(from: DVec3, dir: DVec3, o: &Obb) -> f64 {
    in_box(from, dir, o)
        .iter()
        .filter(|(_, d, _)| d.abs() > 1e-9)
        .map(|(p, d, h)| ((h * d.signum() - p) / d).max(0.0))
        .fold(f64::INFINITY, f64::min)
}

/// How far the ray goes, `len` at most, through the bodies `rooms` before it leaves the last of
/// them (from one part of an articulated bus into the next). It starts in the one `from` is
/// in, or is least out of (leaning at a window).
pub(super) fn ray_within(from: DVec3, dir: DVec3, len: f64, rooms: &[Obb]) -> f64 {
    let Some(first) = rooms.iter().min_by(|a, b| out_by(from, a).total_cmp(&out_by(from, b))) else {
        return len;
    };
    let mut t = ray_out_of_box(from, dir, first);
    // (each part is entered once at most)
    for _ in 1..rooms.len() {
        let at = from + dir * (t + 1e-3);
        let on = rooms
            .iter()
            .filter(|o| is_in(at, o))
            .map(|o| ray_out_of_box(from, dir, o))
            .fold(t, f64::max);
        if on <= t + 1e-6 {
            break;
        }
        t = on;
    }
    t.min(len)
}

/// How far the ray goes before it is within `OVER_GROUND` of the ground; `floor(x, y, z)` is
/// the ground's height for something at height `z` there (None: no ground known).
pub(super) fn ray_over_ground(from: DVec3, dir: DVec3, len: f64, floor: impl Fn(f64, f64, f64) -> Option<f64>) -> f64 {
    const STEP: f64 = 0.25;
    let over = |t: f64| {
        let p = from + dir * t;
        floor(p.x, p.y, p.z).map_or(f64::INFINITY, |g| p.z - g - OVER_GROUND)
    };
    let mut before = over(0.0);
    if before <= 0.0 {
        // (the ground is over the walker, who goes by a people's path: it says nothing here)
        return len;
    }
    let steps = (len / STEP).ceil() as usize;
    for k in 1..=steps {
        let t = (k as f64 * STEP).min(len);
        let now = over(t);
        if now < 0.0 {
            let t0 = (k - 1) as f64 * STEP;
            // (between the two heights: on even ground exact, so that it does not go in steps)
            return if before.is_finite() { t0 + (t - t0) * before / (before - now) } else { t0 };
        }
        before = now;
    }
    len
}

/// The room there is along a way, `len` at most, with the walls beside it felt: `hit(a)` is how
/// far it is clear `a` degrees off the way, up to `feel`. A wall the way itself meets counts as
/// it stands, one beside it the less the further off it is - so the edge of a house that a turn
/// of the view brings behind the walker draws the camera in on the way there instead of all at
/// once. With `hit` steady but for such edges, so is this.
fn felt(len: f64, feel: f64, straight: f64, hit: impl Fn(f64) -> f64) -> f64 {
    let soft = |hit: f64, off: f64| hit + (len - hit) * (off / feel).min(1.0);
    let gap = FEEL_STEP.0.min((FEEL_STEP.1 / len.max(0.1)).to_degrees());
    let n = (feel / gap).ceil() as usize;
    let mut room = straight;
    for side in [-1.0, 1.0] {
        let mut before = (0.0, straight);
        for k in 1..=n {
            let off = feel * k as f64 / n as f64;
            let mut there = (off, hit(side * off));
            // (an edge between the two feelers: where it is, or it would come in steps)
            if there.1 < before.1 - 0.05 {
                let mut clear = before.0;
                for _ in 0..7 {
                    let mid = (clear + there.0) * 0.5;
                    let h = hit(side * mid);
                    if h - there.1 < before.1 - h {
                        there = (mid, h);
                    } else {
                        clear = mid;
                    }
                }
                room = room.min(soft(there.1, there.0));
                there = (off, hit(side * off));
            }
            room = room.min(soft(there.1, off));
            before = there;
        }
    }
    room
}

/// What stands round the walker's head this frame.
pub(super) struct Surroundings<'a> {
    /// The boxes of the vehicles and of what has no solid triangles.
    pub walls: Vec<Obb>,
    /// The solid scenery: how far a ball of this radius goes, at most so far.
    pub solids: &'a dyn Fn(DVec3, DVec3, f64, f64) -> f64,
    /// The bodies of the bus the walker is in; empty outside.
    pub rooms: Vec<Obb>,
    pub aboard: bool,
    /// The height of the feet.
    pub feet: f64,
    pub floor: &'a dyn Fn(f64, f64, f64) -> Option<f64>,
}

impl Surroundings<'_> {
    /// The room a camera has in a bus's body `o`: in from its walls, over the floor the
    /// walker is on and under the ceiling over it (the box is the outside, with the roof's
    /// ducts and, in a double-decker, the other deck).
    pub fn cabin(o: &Obb, feet: f64) -> Obb {
        // (so much over the floor is another deck: under it the ceiling is lower)
        let ceiling = if o.z1 - feet > 3.3 { 1.8 } else { 1.95 };
        Obb {
            half: (o.half - DVec2::splat(0.15)).max(DVec2::splat(0.1)),
            z0: feet + OVER_GROUND,
            z1: (feet + ceiling).min(o.z1 - 0.1).max(feet + 1.0),
            ..*o
        }
    }

    /// How far it is clear from `from` along `dir`, `len` at most.
    pub fn clear(&self, from: DVec3, dir: DVec3, len: f64) -> f64 {
        if self.aboard {
            if self.rooms.is_empty() {
                return len.min(1.5);
            }
            let rooms: Vec<Obb> = self.rooms.iter().map(|o| Self::cabin(o, self.feet)).collect();
            return ray_within(from, dir, len.min(ABOARD), &rooms);
        }
        ray_over_ground(from, dir, self.clear_of_walls(from, dir, len), self.floor)
    }

    /// The same of the walls alone.
    pub fn clear_of_walls(&self, from: DVec3, dir: DVec3, len: f64) -> f64 {
        let len = self
            .walls
            .iter()
            .filter_map(|o| ray_to_box(from, dir, len, o, SKIN))
            .fold(len, f64::min);
        (self.solids)(from, dir, len, SKIN)
    }
}

/// What the camera asks of what is round the walker.
pub(super) trait Around {
    /// How far it is clear from `from` along `dir`, `len` at most.
    fn clear(&self, from: DVec3, dir: DVec3, len: f64) -> f64;
    /// The same of what has edges that come into the way all at once (None: nothing has here -
    /// a bus's cabin, seen from within, is all one wall).
    fn beside(&self, from: DVec3, dir: DVec3, len: f64) -> Option<f64>;
}

impl Around for Surroundings<'_> {
    fn clear(&self, from: DVec3, dir: DVec3, len: f64) -> f64 {
        Surroundings::clear(self, from, dir, len)
    }

    fn beside(&self, from: DVec3, dir: DVec3, len: f64) -> Option<f64> {
        (!self.aboard).then(|| self.clear_of_walls(from, dir, len))
    }
}

/// How far the camera may go from `from`, `len` at most, the way (`yaw`, `pitch`) looks back.
fn room_behind(around: &impl Around, from: DVec3, (yaw, pitch): (f64, f64), len: f64) -> f64 {
    let straight = around.clear(from, -looking(yaw, pitch), len).clamp(0.0, len);
    let hit = |dy: f64, dp: f64| {
        around.beside(from, -looking(yaw + dy, (pitch + dp).clamp(-89.0, 89.0)), len)
    };
    if hit(0.0, 0.0).is_none() {
        return straight;
    }
    let across = felt(len, FEEL.0, straight, |a| hit(a, 0.0).unwrap_or(len));
    felt(len, FEEL.1, straight, |a| hit(0.0, a).unwrap_or(len)).min(across)
}

/// Whether box `o` hides the walker from the camera: not a post or a trunk, which the camera
/// passes instead of jumping in and out.
pub(super) fn hides(o: &Obb) -> bool {
    o.pole.is_none() && o.half.max_element() > 0.25
}

/// What the head's place is measured against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stand {
    Ground,
    /// On a bus's floor: heights are the cabin's.
    Aboard,
    Seat,
}

/// One frame of the walker, for the camera.
#[derive(Debug, Clone, Copy)]
pub(super) struct Walker {
    /// The head, where the figure is drawn this frame.
    pub head: DVec3,
    pub stand: Stand,
    /// The height of the feet in `stand`'s frame, and how fast a jump changes it (m/s).
    pub height: f64,
    pub vz: f64,
    pub yaw: f32,
    pub pitch: f32,
    /// Just got up from the wheel: out of the cab's camera slowly.
    pub settling: bool,
}

/// A camera's place and look: position, yaw, pitch, roll.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Look {
    pub at: DVec3,
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
}

/// The way from the view before to this one: what is left of the difference.
#[derive(Debug, Clone, Copy)]
struct Blend {
    from: Look,
    /// 1 at its start, 0 at its end.
    left: f64,
    per_s: f64,
}

/// The camera's state from frame to frame.
#[derive(Debug, Clone)]
pub(crate) struct Orbit {
    /// The distance asked for, and on its way there.
    pub(super) want: f64,
    dist: f64,
    /// How far the camera is from the head, walls allowing.
    at: f64,
    /// Held in by a wall, or on its way out again since.
    held: bool,
    /// The mouse turns the view with no button held and the body looks where the view does
    /// (Roblox's shift lock).
    pub(super) lock: bool,
    /// Left Ctrl is down and nothing else was pressed since: how many keys were held then.
    pub(super) lock_tap: Option<usize>,
    shoulder: f64,
    /// How far to the right of the head that puts it, walls allowing.
    aside: f64,
    /// What the head still has to rise or sink after a kerb or a step.
    step: f64,
    /// Where the head was: against what, how high the feet, and the point in the world.
    last: Option<(Stand, f64, DVec3)>,
    /// What is left of the way after sitting down, getting up or changing over into a bus.
    glide: DVec3,
    blend: Option<Blend>,
    /// The camera from the head, as of this frame (the bus takes both along).
    pub(super) from_head: DVec3,
    /// The figure is drawn (the camera is not in its head).
    pub(super) shown: bool,
}

impl Orbit {
    pub(super) fn new(dist: f64) -> Orbit {
        let dist = dist.clamp(NEAREST, FURTHEST);
        Orbit {
            want: dist,
            dist,
            at: dist,
            held: false,
            lock: false,
            lock_tap: None,
            shoulder: 0.0,
            aside: 0.0,
            step: 0.0,
            last: None,
            glide: DVec3::ZERO,
            blend: None,
            from_head: DVec3::ZERO,
            shown: false,
        }
    }

    /// Out of the eyes to `dist`, or with None to where the camera was.
    pub(super) fn out_of_the_eyes(&mut self, dist: Option<f64>) {
        self.want = dist.unwrap_or(self.want.max(OUT_AT_LEAST)).clamp(NEAREST, FURTHEST);
        self.dist = FROM_THE_EYES;
    }

    /// The furthest the camera may be from the head in its next frames (m).
    pub(super) fn reach(&self) -> f64 {
        self.dist.max(self.want)
    }

    /// Another camera has the view: the next frame here comes from it.
    pub(super) fn leave(&mut self) {
        self.last = None;
        self.shown = false;
        self.dist = self.want;
    }

    /// The camera `dt` on: `now` is where it is, `around` what stands round the walker.
    /// With `still` (the game is paused) everything is at once where it belongs.
    pub(super) fn frame(&mut self, w: &Walker, now: Option<Look>, still: bool, dt: f64, around: &impl Around) -> Look {
        let ease = |rate: f64| if still { 1.0 } else { share(rate, dt) };
        self.dist += (self.want - self.dist) * ease(12.0);
        // the head, without the jolts: up and down a kerb it glides, a jump it follows
        self.step -= self.step * ease(10.0);
        self.glide -= self.glide * ease(8.0);
        let first = self.last.is_none();
        match self.last {
            Some((stand, height, _)) if stand == w.stand => {
                let jolt = w.height - height - w.vz * dt;
                if jolt.abs() < 1.2 {
                    self.step -= jolt;
                }
            }
            Some((_, _, was)) => {
                let away = was - w.head;
                self.step = 0.0;
                self.glide = if away.length() < 5.0 { away } else { DVec3::ZERO };
            }
            None => (self.step, self.glide) = (0.0, DVec3::ZERO),
        }
        let head = w.head + DVec3::new(0.0, 0.0, self.step) + self.glide;
        self.last = Some((w.stand, w.height, head));
        // over the shoulder with the mouse locked (not from close by: there is no room)
        self.shoulder += (if self.lock { 1.0 } else { 0.0 } - self.shoulder) * ease(10.0);
        let mut pivot = head;
        let aside = SHOULDER * self.shoulder * (self.dist / 2.0).min(1.0);
        if aside > 1e-3 {
            let room = room_behind(around, head, (w.yaw as f64 - 90.0, 0.0), aside);
            self.aside = if first { room } else { room.min(self.aside + aside * ease(10.0)) };
            pivot += looking(w.yaw as f64 + 90.0, 0.0) * self.aside;
        } else {
            self.aside = 0.0;
        }
        // back from it as far as there is room: in at once, out again smoothly
        let back = -looking(w.yaw as f64, w.pitch as f64);
        let room = room_behind(around, pivot, (w.yaw as f64, w.pitch as f64), self.dist);
        if room < self.dist - 1e-6 {
            self.held = true;
        }
        if !self.held || room <= self.at || first {
            self.at = room;
        } else {
            self.at += (room - self.at) * ease(7.0);
        }
        if self.held && room >= self.dist - 1e-6 && self.at >= room - 0.01 {
            self.held = false;
            self.at = room;
        }
        let mut look = Look {
            at: pivot + back * self.at,
            yaw: w.yaw,
            pitch: w.pitch,
            roll: 0.0,
        };
        // from the view before (the cab's camera, the eyes): over a moment, turning with the
        // mouse all the while
        if first {
            self.blend = now.filter(|n| (n.at - look.at).length() < 20.0).map(|n| Blend {
                from: Look {
                    at: n.at - look.at,
                    yaw: wrap((n.yaw - look.yaw) as f64) as f32,
                    pitch: n.pitch - look.pitch,
                    roll: n.roll,
                },
                left: 1.0,
                per_s: if w.settling { 1.0 } else { 3.0 },
            });
        }
        if let Some(b) = self.blend.as_mut() {
            let k = b.left * b.left * (3.0 - 2.0 * b.left);
            look.at += b.from.at * k;
            look.yaw += b.from.yaw * k as f32;
            look.pitch += b.from.pitch * k as f32;
            look.roll += b.from.roll * k as f32;
            b.left -= if still { 1.0 } else { b.per_s * dt };
            if b.left <= 0.0 {
                self.blend = None;
            }
        }
        look.yaw = look.yaw.rem_euclid(360.0);
        self.from_head = look.at - w.head;
        let far = (look.at - head).length();
        self.shown = far > if self.shown { HIDE.0 } else { HIDE.1 };
        look
    }
}

#[cfg(test)]
mod tests;
