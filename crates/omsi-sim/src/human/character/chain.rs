//! A chain of stiff pieces that hangs on the body and follows a shape it is meant to have: the
//! tail, a lock of hair, a column of the cape. Each piece is a point at its far end with a speed
//! of its own, pulled to where the shape wants it by a damped spring, by its weight and by the
//! air, and kept at its length, within its bend, above the floor and outside the body.
//!
//! The points live in the floor's frame, so a chain is left behind when she sets off, swings on
//! when she stops and trails in a turn without anybody telling it to. [`Mover`] keeps the books:
//! time runs in fixed steps of [`STEP`] whatever the frame rate, the body moving evenly through
//! the steps of a frame; and motion no body makes - a teleport, a heading that jumps, the bus
//! floor instead of the street, a frame that took half a second - carries the chain along whole
//! instead of cracking it like a whip.

use super::*;

/// The length of a simulation step (s).
pub(super) const STEP: f32 = 1.0 / 240.0;
/// The most of a frame that is simulated (s); of a longer one only the end.
pub(super) const LONGEST: f32 = 0.1;
/// The fastest a body turns as far as the chains can tell (degrees/s; what is more they go along
/// with: the game whirls her round to a seat at 600), from where on it was no turn, but the
/// heading was set anew, and the fastest it goes (m/s).
const TURN: f32 = 420.0;
const ANEW: f32 = 720.0;
const FASTEST: f32 = 9.0;
/// The fastest a piece goes seen from the body (m/s), and the most it is pushed out of a leg
/// that is suddenly where it was, a step (m).
const WHIP: f32 = 6.0;
const OUT: f32 = 0.02;
/// The most speed a step gives a piece that is held back or pushed (m/s).
const NUDGE: f32 = 0.3;

/// How the body's frame moved since the last frame, and the steps of time to simulate.
#[derive(Debug, Clone)]
pub(super) struct Mover {
    last: Option<(u64, DVec3, f64)>,
    first: bool,
    /// Takes what was in the person's frame a frame ago to where it is seen from now, as far as
    /// the chains are to feel the motion.
    pub carry: Xf,
    /// How fast the body turns (degrees/s, clockwise); nothing where the heading was set anew.
    pub turn: f32,
    /// The heading was set anew: she stands another way round all at once.
    pub anew: bool,
    left: f32,
    time: f32,
    /// Where in the frame each step ends (0 the last frame … 1 this one).
    pub steps: Vec<f32>,
}

impl Default for Mover {
    fn default() -> Mover {
        Mover {
            last: None,
            first: true,
            carry: Xf::REST,
            turn: 0.0,
            anew: false,
            left: 0.0,
            time: 0.0,
            steps: Vec::new(),
        }
    }
}

impl Mover {
    /// Nothing is known of a frame before this one.
    pub fn first(&self) -> bool {
        self.first
    }

    /// How much of a step has gone by since the last one (0 … 1).
    pub fn on(&self) -> f32 {
        (self.left / STEP).clamp(0.0, 1.0)
    }

    pub fn advance(&mut self, input: &PoseInput, dt: f32) {
        self.steps.clear();
        self.carry = Xf::REST;
        self.turn = 0.0;
        self.anew = false;
        let now = (input.frame, input.origin, input.heading);
        self.first = self.last.is_none();
        let last = self.last.replace(now).unwrap_or(now);
        if dt <= 0.0 {
            return;
        }
        let time = dt.min(LONGEST);
        self.time = time;
        let moved = last.1 - now.1;
        let jumped = last.0 != now.0 || moved.truncate().length() > 1.5 || moved.z.abs() > 1.0;
        if !jumped {
            let share = time / dt;
            let turn = angle_diff(last.2, now.2) as f32 * share;
            if turn.abs() < ANEW * time {
                self.turn = -turn / time;
            } else {
                self.anew = true;
            }
            let h = now.2.to_radians();
            let (s, c) = (h.sin(), h.cos());
            // (world to local, as `Pose::to_local`)
            let back = Vec3::new(
                (moved.x * c - moved.y * s) as f32,
                (moved.x * s + moved.y * c) as f32,
                moved.z as f32,
            );
            self.carry = Xf {
                r: Quat::from_rotation_z(turn.clamp(-TURN * time, TURN * time).to_radians()),
                p: (back * share).clamp_length_max(FASTEST * time),
            };
        }
        let total = self.left + time;
        let n = (total / STEP).floor() as usize;
        self.steps
            .extend((1..=n).map(|k| ((k as f32 * STEP - self.left) / time).clamp(0.0, 1.0)));
        self.left = total - n as f32 * STEP;
    }
}

impl Mover {
    /// What a chain hangs on may be somewhere else at once as well (she is turned about where
    /// she stands and her hips are brought round in one frame): what of the way from `before`
    /// to `now` no body goes in that time, for the chain to be carried by.
    pub fn leap(&self, before: &Xf, now: &Xf) -> Option<Xf> {
        let turn = (now.r * before.r.inverse()).to_scaled_axis();
        let way = now.p - before.p;
        let (most_turn, most_way) = (TURN.to_radians() * self.time, FASTEST * self.time);
        let (angle, far) = (turn.length(), way.length());
        if angle <= most_turn && far <= most_way {
            return None;
        }
        let r = Quat::from_scaled_axis(turn * (1.0 - most_turn / angle.max(1e-6)).max(0.0));
        let p = way * (1.0 - most_way / far.max(1e-6)).max(0.0);
        Some(Xf {
            r,
            p: before.p + p - r * before.p,
        })
    }
}

/// Whether a [`Mover::leap`] is one to start over after, rather than to be carried through.
pub(super) fn far(leap: &Xf) -> bool {
    leap.r.w.abs() < 0.991 || leap.p.length() > 0.5
}

/// A part of the body that is in the way: a line with a thickness, thinner or thicker at the end.
#[derive(Debug, Clone, Copy)]
pub(super) struct Capsule {
    pub a: Vec3,
    pub b: Vec3,
    pub ra: f32,
    pub rb: f32,
}

impl Capsule {
    /// The nearest point of the line and the thickness there.
    fn near(&self, p: Vec3) -> (Vec3, f32) {
        let ab = self.b - self.a;
        let t = ((p - self.a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
        (self.a + ab * t, self.ra + (self.rb - self.ra) * t)
    }

    /// How deep a ball of radius `r` at `p` is inside (negative: how far off).
    pub fn depth(&self, p: Vec3, r: f32) -> f32 {
        let (c, thick) = self.near(p);
        thick + r - (p - c).length()
    }

    /// Which way out of it is from here.
    pub fn out(&self, p: Vec3) -> Vec3 {
        (p - self.near(p).0).normalize_or(Vec3::Z)
    }

    /// What moves such a ball just outside; the deeper it is, the more by way of the back, `back`
    /// times its depth.
    fn push(&self, p: Vec3, r: f32, back: f32) -> Option<Vec3> {
        let (c, thick) = self.near(p);
        let d = p - c;
        let len = d.length();
        let deep = thick + r - len;
        (deep > 0.0)
            .then(|| (d - Vec3::Y * deep * back).normalize_or(Vec3::NEG_Y) * (thick + r) - d)
    }

    pub fn carried(&self, by: &Xf) -> Capsule {
        Capsule {
            a: by.point(self.a),
            b: by.point(self.b),
            ..*self
        }
    }

    pub fn towards(&self, o: &Capsule, f: f32) -> Capsule {
        Capsule {
            a: self.a.lerp(o.a, f),
            b: self.b.lerp(o.b, f),
            ra: o.ra,
            rb: o.rb,
        }
    }
}

/// The pieces of a chain: what never changes of it.
#[derive(Debug, Clone)]
pub(super) struct Links {
    /// The joint it hangs on, and the chain's own.
    pub anchor: usize,
    pub joints: Vec<usize>,
    /// The first joint seen from the anchor, and each piece's direction and length at rest.
    pub head: Vec3,
    pub dirs: Vec<Vec3>,
    pub lens: Vec<f32>,
    pub radii: Vec<f32>,
    /// What sticks out beyond the last piece (the needle).
    pub over: f32,
    /// How much of the body's turning it goes along with, the rest it is late by.
    pub along: f32,
    /// How much what is in its way sends it behind the body instead of just aside: a tail that
    /// a thigh has passed belongs behind that thigh, not on the other side of it.
    pub back: f32,
    /// From which piece on it rather rises than goes on into what is in its way.
    pub rises: usize,
    pub spring: Spring,
    /// Which capsules are in its way (indices), and how much thinner each is for piece k: a
    /// lock of hair that lies on the head at rest is not to be pushed off it.
    pub hits: Vec<usize>,
    slack: Vec<f32>,
}

impl Links {
    pub fn new(
        ch: &[CharJoint],
        joints: Vec<usize>,
        spring: Spring,
        radius: impl Fn(usize) -> f32,
    ) -> Option<Links> {
        let first = *joints.first()?;
        let anchor = ch[first].parent?;
        let (mut dirs, mut lens) = (Vec::new(), Vec::new());
        for (i, &k) in joints.iter().enumerate() {
            let to = joints.get(i + 1).map(|&n| ch[n].rest).unwrap_or(ch[k].end) - ch[k].rest;
            let len = to.length();
            if !(len > 1e-4) {
                return None;
            }
            dirs.push(to / len);
            lens.push(len);
        }
        let radii = (0..joints.len()).map(radius).collect();
        Some(Links {
            anchor,
            head: ch[first].rest - ch[anchor].rest,
            joints,
            dirs,
            lens,
            radii,
            over: 0.0,
            along: 0.75,
            back: 0.0,
            rises: usize::MAX,
            spring,
            hits: Vec::new(),
            slack: Vec::new(),
        })
    }

    /// Let these capsules (of the body at rest) be in the way.
    pub fn collide(&mut self, hits: Vec<usize>, rest: &[Capsule], ch: &[CharJoint]) {
        self.slack.clear();
        for i in 0..self.joints.len() {
            let end = ch[self.joints[i]].rest + self.dirs[i] * self.lens[i];
            for &c in &hits {
                self.slack.push(rest[c].depth(end, self.radii[i]).max(0.0));
            }
        }
        self.hits = hits;
    }

    /// Let the first pieces go this much further into what they grow out of (m).
    pub fn free(&mut self, by: &[f32]) {
        let n = self.hits.len().max(1);
        for (slack, by) in self.slack.chunks_mut(n).zip(by) {
            slack.iter_mut().for_each(|s| *s = s.max(*by));
        }
    }

    pub fn len(&self) -> usize {
        self.joints.len()
    }

    /// Where piece `i` that begins at `from` would go if nothing were in its way (`want`), raised
    /// up and back just as far as it takes to stay outside: the end of a curl that came round
    /// her hip was held in the thigh by its own spring, against every push out of it.
    fn raised(&self, i: usize, from: Vec3, want: Vec3, around: &Around) -> Vec3 {
        let len = self.lens[i];
        let over = if i + 1 == self.len() { self.over } else { 0.0 };
        let inside = |dir: Vec3| {
            let ends = [
                (0.5, self.radii[i]),
                (1.0, self.radii[i]),
                ((len + over) / len, self.radii[i] * 0.4),
            ];
            ends.iter().any(|(at, r)| {
                let probe = from + dir * len * *at;
                let mut hits = self.hits.iter().filter_map(|&k| around.capsules.get(k));
                hits.any(|c| c.depth(probe, r + 0.01) > 0.0)
            })
        };
        if !inside(want) {
            return want;
        }
        let ahead = (around.anchor.r * Vec3::Y)
            .with_z(0.0)
            .normalize_or(Vec3::Y);
        let clear = (Vec3::Z * 0.87 - ahead * 0.5).normalize();
        let (mut least, mut most) = (0.0f32, 1.0f32);
        for _ in 0..6 {
            let f = (least + most) * 0.5;
            if inside(want.lerp(clear, f).normalize_or(clear)) {
                least = f;
            } else {
                most = f;
            }
        }
        want.lerp(clear, most).normalize_or(clear)
    }
}

/// What is around a chain in one step of time.
pub(super) struct Around<'a> {
    pub anchor: Xf,
    pub capsules: &'a [Capsule],
    /// Height of the floor under the root and under the tip.
    pub floor: [f32; 2],
    /// What pulls on everything besides its weight (a braking bus), m/s².
    pub pull: Vec3,
    /// What the body gives each piece on its way (m/s²): a swing it is taken along in.
    pub push: &'a [Vec3],
}

/// A chain as it is now.
#[derive(Debug, Clone, Default)]
pub(super) struct Chain {
    /// The root and the end of each piece, in the person's frame of the last frame drawn.
    pub x: Vec<Vec3>,
    v: Vec<Vec3>,
    /// The same places a step earlier, as seen from the anchor then.
    was: Vec<Vec3>,
    /// The anchor at the moment the points were worked out (within a step of now).
    at: Option<Xf>,
    /// Just started: it goes as fast as what it hangs on, which the first step will tell.
    fresh: bool,
    /// Nothing moves it, it goes with what it hangs on as it is.
    held: bool,
}

impl Chain {
    pub fn started(&self) -> bool {
        self.at.is_some()
    }

    /// Stay in this shape from now on, seen from the anchor, until it is started again.
    pub fn hold(&mut self) {
        if self.started() {
            self.held = true;
            self.was.clear();
        }
    }

    pub fn held(&self) -> bool {
        self.held
    }

    /// Each piece's direction as it is, seen from the anchor.
    pub fn shape(&self) -> Vec<Vec3> {
        let back = self.at.map_or(Quat::IDENTITY, |a| a.r.inverse());
        (self.x.windows(2))
            .map(|w| back * (w[1] - w[0]).normalize_or(Vec3::NEG_Z))
            .collect()
    }

    /// Start over in the shape `dirs` (seen from the anchor), at rest.
    pub fn start(&mut self, links: &Links, anchor: Xf, dirs: &[Vec3]) {
        self.x.clear();
        self.x.push(anchor.point(links.head));
        for (d, len) in dirs.iter().zip(&links.lens) {
            let p = self.x[self.x.len() - 1] + anchor.r * *d * *len;
            self.x.push(p);
        }
        self.v = vec![Vec3::ZERO; self.x.len()];
        self.was.clear();
        self.at = Some(anchor);
        self.fresh = true;
        self.held = false;
    }

    /// [`Self::start`], each piece going as fast as this already (seen from the anchor, m/s).
    pub fn start_going(&mut self, links: &Links, anchor: Xf, dirs: &[Vec3], speeds: &[Vec3]) {
        self.start(links, anchor, dirs);
        for (v, s) in self.v.iter_mut().skip(1).zip(speeds) {
            *v = *s;
        }
    }

    /// Start over from the joints as they are drawn.
    pub fn start_from(&mut self, links: &Links, anchor: Xf, joints: &[Xf]) {
        self.x.clear();
        self.x.extend(links.joints.iter().map(|&k| joints[k].p));
        let last = links.len() - 1;
        let j = joints[links.joints[last]];
        self.x.push(j.p + j.r * links.dirs[last] * links.lens[last]);
        self.v = vec![Vec3::ZERO; self.x.len()];
        self.was.clear();
        self.at = Some(anchor);
        self.fresh = true;
    }

    /// Into the person's frame of this frame.
    pub fn carry(&mut self, by: &Xf) {
        for x in &mut self.x {
            *x = by.point(*x);
        }
        for v in &mut self.v {
            *v = by.r * *v;
        }
        if let Some(a) = &mut self.at {
            *a = by.then(a);
        }
    }

    /// One step of time towards the shape `dirs` (each piece's direction seen from the anchor).
    pub fn step(&mut self, links: &Links, around: &Around, dirs: &[Vec3]) {
        let n = links.len();
        if self.x.len() != n + 1 || dirs.len() < n {
            return;
        }
        if let Some(at) = &self.at {
            let back = at.r.inverse();
            self.was.clear();
            self.was.extend(self.x.iter().map(|x| back * (*x - at.p)));
        }
        let s = &links.spring;
        let a = around.anchor;
        let fall = Vec3::new(0.0, 0.0, -9.81 * s.gravity) + around.pull;
        let head = a.point(links.head);
        let now = ((head - self.x[0]) / STEP).clamp_length_max(FASTEST * 2.0);
        if std::mem::take(&mut self.fresh) {
            self.v.iter_mut().for_each(|v| *v += now);
        }
        let gone = std::mem::replace(&mut self.v[0], now);
        // what of the body's jolt it does not feel, it is given
        let spared = Vec3::new(1.0 - s.inertia[0], 1.0 - s.inertia[0], 1.0 - s.inertia[1]);
        let jolt = (self.v[0] - gone) * spared;
        let spin = self
            .at
            .map(|was| (a.r * was.r.inverse()).to_scaled_axis() / STEP)
            .unwrap_or(Vec3::ZERO)
            .clamp_length_max(12.0);
        self.x[0] = head;
        let mut before = Vec3::ZERO;
        for i in 0..n {
            let part = i as f32 / (n.max(2) - 1) as f32;
            let w = s.stiff[0] + (s.stiff[1] - s.stiff[0]) * part;
            let mut want = a.r * dirs[i];
            // (which way it may bend: round what it is meant to do there, a shape that turns
            // much already has little left, or the chain rolls up when something hits it)
            let (mut axis, mut most) = (want, s.bend);
            if i > 0 {
                // partly as the body wants it, partly as the piece before it really lies: the
                // first alone is a flag on a pole, the second alone never comes back
                let as_bent =
                    Quat::from_rotation_arc((a.r * dirs[i - 1]).normalize_or(before), before)
                        * want;
                axis = as_bent;
                most = (s.bend - dirs[i - 1].angle_between(dirs[i]).to_degrees()).max(s.bend * 0.6);
                want = want.lerp(as_bent, s.follow).normalize_or(want);
            }
            let (from, len) = (self.x[i], links.lens[i]);
            if i >= links.rises {
                let up = links.raised(i, from, want, around);
                if up != want {
                    want = bent(before, up, s.bend);
                    axis = want;
                }
            }
            let (p, v0) = (self.x[i + 1], self.v[i + 1] + jolt);
            let pull = (from + want * len - p) * (w * w);
            let along = self.v[0] + spin.cross(p - head) * links.along;
            // (like the air's, this grows with the speed: a sway is let be, a whip is not)
            let stray = v0 - along;
            let calm = (v0 - self.v[i]) * (2.0 * s.damping * w)
                + stray * (2.0 * s.hold * w * (1.0 + 0.6 * stray.length()));
            let given = around.push.get(i).copied().unwrap_or(Vec3::ZERO);
            let v = (v0 + (pull - calm - v0 * s.drag + fall + given) * STEP)
                .clamp_length_max(FASTEST * 2.0);
            let mut q = p + v * STEP;
            let free = q;
            let (r, over) = (links.radii[i], if i + 1 == n { links.over } else { 0.0 });
            let floor = around.floor[0] + (around.floor[1] - around.floor[0]) * part;
            for _ in 0..3 {
                q = from + bent(axis, (q - from).normalize_or(want), most) * len;
                let mut hit = false;
                let mut out = |at: f32, r: f32, slack: bool| {
                    let probe = from + (q - from) * at;
                    let mut push = Vec3::ZERO;
                    for (c, &k) in links.hits.iter().enumerate() {
                        let thin = if slack {
                            links
                                .slack
                                .get(i * links.hits.len() + c)
                                .copied()
                                .unwrap_or(0.0)
                        } else {
                            0.0
                        };
                        if let Some(d) = around
                            .capsules
                            .get(k)
                            .and_then(|b| b.push(probe + push, r - thin, links.back))
                        {
                            push += d;
                        }
                    }
                    let under = floor + r - (probe + push).z;
                    if under > 0.0 {
                        push.z += under;
                    }
                    if push != Vec3::ZERO {
                        // (a push on the middle of a long piece turns it about its root)
                        q += (push / at.max(0.3)).clamp_length_max(OUT);
                        hit = true;
                    }
                };
                if len > 0.12 {
                    out(0.5, r, true);
                }
                if over > 0.0 {
                    out((len + over) / len, r * 0.4, false);
                }
                out(1.0, r, true);
                if !hit {
                    break;
                }
            }
            // (whatever it was that hit or bent it, a tail is no whip)
            let gone = p + self.v[0] * STEP;
            q = gone + (q - gone).clamp_length_max(WHIP * STEP);
            let dir = (q - from).normalize_or(want);
            let q = from + dir * len;
            // (what holds it or is in its way gives it little speed: a tail pushed aside by a leg
            // is not shot away)
            let v = v + ((q - free) / STEP).clamp_length_max(NUDGE);
            self.v[i + 1] = self.v[0] + (v - self.v[0]).clamp_length_max(WHIP);
            self.x[i + 1] = q;
            before = dir;
        }
        self.at = Some(a);
        // (a speed that is none leaves the places alone, and the chain stiff for good)
        if !self.x.iter().chain(&self.v).all(|x| x.is_finite()) {
            self.start(links, a, dirs);
        }
    }

    /// Put the joints where the chain is: its shape as seen from the anchor, on the anchor as it
    /// is drawn. Each piece is turned from the one before it without a twist. `on` is how much of
    /// a step has gone by since the last one ([`Mover::on`]): it goes on as it went, or a frame
    /// that holds one step and the next that holds two make a swing stutter.
    pub fn place(&self, links: &Links, joints: &mut [Xf], on: f32) {
        let now = joints[links.anchor];
        let Some(at) = self.at else { return };
        let back = at.r.inverse();
        let to = |i: usize| {
            let x = back * (self.x[i] - at.p);
            now.point(x + self.was.get(i).map_or(Vec3::ZERO, |w| x - *w) * on)
        };
        let mut r = now.r;
        for (i, &k) in links.joints.iter().enumerate() {
            let (p, q) = (to(i), to(i + 1));
            let dir = (q - p).normalize_or(r * links.dirs[i]);
            r = (Quat::from_rotation_arc((r * links.dirs[i]).normalize_or(dir), dir) * r)
                .normalize();
            joints[k] = Xf { r, p };
        }
    }

    /// Move the end of piece `i` (used to hold the columns of the cape together).
    pub fn nudge(&mut self, i: usize, by: Vec3) {
        if let Some(x) = self.x.get_mut(i + 1) {
            *x += by;
        }
    }

    /// Every piece at its length again after [`Self::nudge`].
    pub fn tighten(&mut self, links: &Links) {
        for i in 0..links.len().min(self.x.len().saturating_sub(1)) {
            let d = (self.x[i + 1] - self.x[i]).normalize_or(links.dirs[i]);
            self.x[i + 1] = self.x[i] + d * links.lens[i];
        }
    }
}

/// `dir` turned back to within `max` degrees of `axis`.
fn bent(axis: Vec3, dir: Vec3, max: f32) -> Vec3 {
    let c = axis.dot(dir).clamp(-1.0, 1.0);
    let limit = max.to_radians();
    if c >= limit.cos() {
        return dir;
    }
    let side = (dir - axis * c).normalize_or(axis.any_orthonormal_vector());
    axis * limit.cos() + side * limit.sin()
}
