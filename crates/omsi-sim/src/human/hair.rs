//! Hair that moves: chains of bones off the head ([`CHAINS`], `[setbone]` ids -51 …) - two
//! pigtails, the locks at the cheeks and behind the ears, the fringe, the nape and the bows.
//! Each is a row of points drawn towards the shape the model has them in - near the head as
//! the head carries them, towards the ends hanging down whatever the head does - which keep
//! their place in the world for a moment: they lag behind a turn, swing on after a stop,
//! float while the figure falls and lean out of a curve on the driver's seat. The head with
//! its visor, the trunk, the shoulders and the arms keep them off. Everything runs in short
//! steps of its own, so that a slow picture moves them like a fast one.
//!
//! The pigtails have weight: thrown out once by a stop or a turn they come back softly, a
//! little past their place at most, and hang still again after about a second,
//! as in the show; a walk does not make them flutter. At rest they keep the shape the model
//! has, its bow up from the knot and its ends turned out. The rest of the hair only stirs,
//! and the bows are stiff.

use super::tail::wander;
use super::*;

/// How a kind of lock moves. Pairs: at its root, at its end.
#[derive(Debug, Clone, Copy)]
pub struct Soft {
    /// The pull towards its own shape (1/s²: the square of how fast it swings).
    pull: (f32, f32),
    /// How fast a swing dies down (1/s). Of twice the root of `pull` it is the part of what
    /// it takes not to swing past at all: 0.6 goes past by a tenth, once.
    damp: (f32, f32),
    /// How much of that is against the figure's way instead of the head's own turning (0 … 1,
    /// at the end): with it a turn leaves the lock behind until it is over, and it comes
    /// after without swinging past.
    loose: f32,
    /// How far the end hangs down instead of tilting with the head (0 … 1).
    hang: f32,
    /// How much a point follows the one before it instead of its own place: what makes a
    /// swing run down the lock as a wave.
    follow: f32,
    /// The hold the air has on it (1/s).
    air: f32,
    /// How a step shakes it (m/s at the end).
    bounce: f32,
    /// How far from its place a point may get at most, per metre of the lock before it.
    reach: f32,
    /// How far one bone bends against the one before it, from the shape the model has, before
    /// it springs back like a bent rod (rad).
    bend: f32,
    /// Its own half thickness (m).
    radius: f32,
    /// Whether the trunk and the arms can be in its way (the head always is).
    body: bool,
}

/// How hard a lock bent too far straightens (1/s²).
const ROD: f32 = 700.0;
/// How that dies down (1/s).
const ROD_DAMP: f32 = 9.0;

const PIGTAIL: Soft = Soft { pull: (130.0, 38.0), damp: (15.0, 10.0), loose: 0.90, hang: 0.55, follow: 0.62, air: 0.60, bounce: 0.12, reach: 1.0, bend: 0.45, radius: 0.040, body: true };
const CHEEK: Soft = Soft { pull: (420.0, 170.0), damp: (26.0, 16.0), loose: 0.0, hang: 0.25, follow: 0.40, air: 0.35, bounce: 0.05, reach: 0.30, bend: 0.30, radius: 0.012, body: true };
const FRINGE: Soft = Soft { pull: (1100.0, 620.0), damp: (45.0, 34.0), loose: 0.0, hang: 0.0, follow: 0.25, air: 0.30, bounce: 0.03, reach: 0.12, bend: 0.20, radius: 0.012, body: false };
const NAPE: Soft = Soft { pull: (520.0, 280.0), damp: (30.0, 21.0), loose: 0.0, hang: 0.15, follow: 0.30, air: 0.30, bounce: 0.05, reach: 0.25, bend: 0.30, radius: 0.012, body: true };
/// (stiff in the show: only the leaves' points give, a millimetre or two)
const BOW: Soft = Soft { pull: (8000.0, 8000.0), damp: (150.0, 150.0), loose: 0.0, hang: 0.0, follow: 0.0, air: 0.15, bounce: 0.02, reach: 0.04, bend: 0.20, radius: 0.010, body: false };

/// The chains a figure can have: the name of their bones (`Pig_L_01`, `Pig_L_02` …), how
/// many there are, how they move. Their bones' ids follow one another from
/// [`BONE_HAIR_FIRST`] in this order, [`HAIR_SLOTS`] in all.
pub const CHAINS: [(&str, usize, Soft); 15] = [
    ("pigl", 6, PIGTAIL),
    ("pigr", 6, PIGTAIL),
    ("cheekl", 3, CHEEK),
    ("cheekr", 3, CHEEK),
    ("sidel", 3, CHEEK),
    ("sider", 3, CHEEK),
    ("banga", 2, FRINGE),
    ("bangb", 2, FRINGE),
    ("bangc", 2, FRINGE),
    ("bangd", 2, FRINGE),
    ("napel", 2, NAPE),
    ("napem", 2, NAPE),
    ("naper", 2, NAPE),
    ("bowl", 1, BOW),
    ("bowr", 1, BOW),
];
/// The two pigtails of a model with nothing else that moves (`Hair_L_01` … `Hair_R_04`).
const PLAIN: [(&str, usize, Soft); 2] = [("hairl", 4, PIGTAIL), ("hairr", 4, PIGTAIL)];

/// The bone id of a hair bone's name (small letters, without its `_`).
pub(super) fn bone_id(name: &str) -> Option<i32> {
    for table in [&CHAINS[..], &PLAIN[..]] {
        let mut first = BONE_HAIR_FIRST;
        for (key, count, _) in table {
            if let Some(k) = name.strip_prefix(key).and_then(|k| k.parse::<i32>().ok()) {
                return (1..=*count as i32).contains(&k).then(|| first - (k - 1));
            }
            first -= *count as i32;
        }
    }
    None
}

/// One lock as the file has it (model frame, rest pose).
#[derive(Debug, Clone)]
pub struct HairChain {
    /// The bone transform slot of the first joint.
    pub slot: usize,
    /// The joints, and the end of the last bone.
    pub joints: Vec<Vec3>,
    pub len: Vec<f32>,
    pub soft: Soft,
    /// How near each point may come to the head (1: on its skin, in the head's own
    /// measure), to the trunk's and to the shoulders' middle (m): no nearer than its
    /// thickness allows, but never farther than the model has it.
    room: Vec<[f32; 3]>,
}

impl HairChain {
    fn new(slot: usize, joints: Vec<Vec3>, soft: Soft, body: &Body) -> HairChain {
        let len = joints.windows(2).map(|w| (w[1] - w[0]).length().max(1e-3)).collect();
        let r = soft.radius;
        let room = joints
            .iter()
            .map(|p| {
                let head = match body.head {
                    Some((c, size)) => (1.0 + r / size.min_element()).min(0.985 * ((*p - c) / size).length()),
                    None => 0.0,
                };
                let trunk = (body.trunk_r + r).min(to_line(*p, body.low, body.high));
                let shoulders = (body.shoulder_r + r).min(to_line(*p, body.shoulder[0], body.shoulder[1]));
                [head, trunk, shoulders]
            })
            .collect();
        HairChain { slot, joints, len, soft, room }
    }
}

/// What the hair must not get into (rest pose).
#[derive(Debug, Clone)]
pub struct Body {
    /// The head's shell and visor: middle and half sizes.
    head: Option<(Vec3, Vec3)>,
    /// The trunk (half its width at the chest) and the shoulders.
    trunk_r: f32,
    shoulder_r: f32,
    arm_r: f32,
    low: Vec3,
    high: Vec3,
    shoulder: [Vec3; 2],
    elbow: [Vec3; 2],
}

#[derive(Debug, Clone)]
pub struct HairRig {
    pub chains: Vec<HairChain>,
    pub body: Body,
}

impl HairRig {
    pub(super) fn measure(named: &[(String, Vec3)], meshes: &[HumanMesh], rig: &Rig) -> Option<HairRig> {
        let joint = |key: &str, k: usize| {
            let want = format!("{key}{k:02}");
            named.iter().find(|(n, _)| n.trim().to_ascii_lowercase().replace('_', "") == want).map(|(_, p)| *p)
        };
        let table = if joint(CHAINS[0].0, 1).is_some() { &CHAINS[..] } else { &PLAIN[..] };
        // the head: its shell and the visor's glass
        let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
        for m in meshes {
            for (first, count, mat) in &m.data.ranges {
                let kind = m.materials.get(*mat as usize).map_or(0, |x| super::figure::surface_kind(&x.texture));
                if kind != 1 && kind != 5 {
                    continue;
                }
                for i in &m.data.indices[*first as usize..(*first + *count) as usize] {
                    let i = *i as usize;
                    if m.skin[i].slot[0] as usize == HEAD {
                        lo = lo.min(m.data.positions[i]);
                        hi = hi.max(m.data.positions[i]);
                    }
                }
            }
        }
        let body = Body {
            head: (hi.x > lo.x).then(|| ((lo + hi) * 0.5, ((hi - lo) * 0.5).max(Vec3::splat(0.02)))),
            trunk_r: (rig.shoulder[1].x.abs() * 0.75).clamp(0.06, 0.2),
            shoulder_r: 0.058 * rig.scale,
            arm_r: 0.055,
            low: rig.pelvis,
            high: Vec3::new(0.0, 0.0, rig.neck.z - 0.04),
            shoulder: rig.shoulder,
            elbow: rig.elbow,
        };
        let mut chains = Vec::new();
        let mut slot = HAIR0;
        for (key, count, soft) in table {
            let first = slot;
            slot += count;
            let mut joints: Vec<Vec3> = (1..=*count).map_while(|k| joint(key, k)).collect();
            let Some(last) = joints.last().copied() else { continue };
            // the end: the farthest of the vertices the last bone carries
            let mine = first + joints.len() - 1;
            let mut end = (0.0f32, last - Vec3::Z * 0.04);
            for m in meshes {
                for (i, inf) in m.skin.iter().enumerate() {
                    if (0..inf.n as usize).any(|k| inf.slot[k] as usize == mine && inf.weight[k] > 0.5) {
                        let d = (m.data.positions[i] - last).length();
                        if d > end.0 {
                            end = (d, m.data.positions[i]);
                        }
                    }
                }
            }
            joints.push(end.1);
            chains.push(HairChain::new(first, joints, *soft, &body));
        }
        (!chains.is_empty()).then_some(HairRig { chains, body })
    }
}

/// What moves the hair this frame (see [`super::tail::TailInput`]).
#[derive(Debug, Clone, Copy, Default)]
pub struct HairInput {
    pub dt: f32,
    pub moved: Vec3,
    pub turned: f32,
    /// Its speed over the floor (m/s).
    pub speed: f32,
    /// How hard the seat under it is pushed about (m/s²: x right, y forwards).
    pub sway: Vec2,
}

#[derive(Debug, Clone, Default)]
struct Strand {
    p: Vec<Vec3>,
    /// (over the ground, not over the figure)
    v: Vec<Vec3>,
    /// Where the points belonged a frame ago.
    rest: Vec<Vec3>,
}

/// What stands in the hair's way, as posed.
#[derive(Debug, Clone, Copy)]
struct Posed {
    head: Vec3,
    /// The ends of the trunk, the shoulders and the two upper arms.
    low: Vec3,
    high: Vec3,
    shoulder: [Vec3; 2],
    elbow: [Vec3; 2],
}

impl Posed {
    fn map(self, f: impl Fn(Vec3) -> Vec3) -> Posed {
        Posed { head: f(self.head), low: f(self.low), high: f(self.high), shoulder: self.shoulder.map(&f), elbow: self.elbow.map(&f) }
    }

    fn lerp(&self, to: &Posed, k: f32) -> Posed {
        let pair = |a: [Vec3; 2], b: [Vec3; 2]| [a[0].lerp(b[0], k), a[1].lerp(b[1], k)];
        Posed {
            head: self.head.lerp(to.head, k),
            low: self.low.lerp(to.low, k),
            high: self.high.lerp(to.high, k),
            shoulder: pair(self.shoulder, to.shoulder),
            elbow: pair(self.elbow, to.elbow),
        }
    }
}

/// One figure's hair as drawn.
#[derive(Debug, Clone, Default)]
pub struct Hair {
    strands: Vec<Strand>,
    time: f32,
    posed: Option<Posed>,
    /// Where the wind comes from (an angle in the figure's frame: it stays put as the
    /// figure turns).
    wind: f32,
    outside: bool,
    cue: super::drone::BodyCue,
    /// The step and the landing already felt, and which leg is next.
    step_was: f32,
    impact_was: f32,
    leg: f32,
}

fn to_line(p: Vec3, a: Vec3, b: Vec3) -> f32 {
    let ab = b - a;
    let k = ((p - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
    (p - a - ab * k).length()
}

/// The direction `d`, but no farther than `most` (rad) from `from`.
fn toward(from: Vec3, d: Vec3, most: f32) -> Vec3 {
    let a = from.angle_between(d);
    if a <= most {
        return d;
    }
    let side = from.cross(d).normalize_or(from.any_orthonormal_vector());
    Quat::from_axis_angle(side, most) * from
}

/// `p` pushed out of the capsule from `a` to `b` of radius `r`.
fn out_of(p: Vec3, a: Vec3, b: Vec3, r: f32) -> Vec3 {
    let ab = b - a;
    let k = ((p - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
    let c = a + ab * k;
    let d = p - c;
    let l = d.length();
    if l >= r { p } else { c + d.normalize_or(-Vec3::Y) * r }
}

/// `p` pushed out of the head (turned by `q`, half sizes `size`) to `room` times its size.
fn out_of_head(p: Vec3, c: Vec3, q: Quat, size: Vec3, room: f32) -> Vec3 {
    let d = q.inverse() * (p - c) / size;
    let l = d.length();
    if l >= room { p } else { c + q * (d.normalize_or(-Vec3::Y) * room * size) }
}

impl Hair {
    /// What the body is doing (its steps and landings shake the hair) and whether it is out
    /// of doors, where there is a little wind. Before [`Hair::pose`]; a figure nobody tells
    /// hangs its hair in still air.
    pub fn feel(&mut self, cue: &super::drone::BodyCue, outside: bool) {
        self.cue = *cue;
        self.outside = outside;
    }

    /// Pose the hair's bones over the figure's (`bones`: the head, the trunk and the upper
    /// arms are read, the hair's slots written).
    pub fn pose(&mut self, rig: &HairRig, bones: &mut [Affine3A; SLOTS], input: &HairInput) {
        let head = bones[HEAD];
        if !head.is_finite() {
            return;
        }
        let dt = if input.dt.is_finite() { input.dt.clamp(0.0, 0.1) } else { 0.0 };
        self.time += dt;
        let t = self.time;
        self.strands.resize_with(rig.chains.len(), Default::default);
        let head_q = Quat::from_mat3a(&head.matrix3).normalize();
        // the head's turn about the upright alone
        let f = head_q * Vec3::Y;
        let yaw_q = Quat::from_rotation_z(f.y.atan2(f.x) - PI * 0.5);
        let b = &rig.body;
        let at = |slot: usize, p: Vec3| bones[slot].transform_point3(p);
        let now = Posed {
            head: b.head.map_or(Vec3::ZERO, |h| head.transform_point3(h.0)),
            low: at(HIP, b.low),
            high: at(MAIN, b.high),
            shoulder: [0, 1].map(|k| at(UPPER[k], b.shoulder[k])),
            elbow: [0, 1].map(|k| at(UPPER[k], b.elbow[k])),
        };
        // (carried off by a door or a jump of the game's: it hangs as if nothing had been)
        let torn = !input.moved.is_finite() || input.moved.length() > 0.6 || !input.turned.is_finite() || input.turned.abs() > 0.9;
        let (moved, turned) = if torn { (Vec3::ZERO, 0.0) } else { (input.moved, input.turned) };
        // where a point of the last frame is in this one's frame
        let back = Quat::from_rotation_z(turned);
        let was = match self.posed {
            Some(p) if !torn => p.map(|p| back * p - moved),
            _ => now,
        };
        self.posed = Some(now);
        // what shakes it: a leg coming down, a landing (each once, however long it shows)
        let cue = self.cue;
        let mut kick = Vec3::ZERO;
        if cue.footfall > self.step_was + 0.25 {
            self.leg = if self.leg > 0.0 { -1.0 } else { 1.0 };
            kick += Vec3::new(0.35 * self.leg, 0.0, -1.0) * cue.footfall.min(1.0);
        }
        if cue.impact > self.impact_was + 0.15 {
            kick -= Vec3::Z * 3.0 * cue.impact.min(1.0);
        }
        (self.step_was, self.impact_was) = (cue.footfall, cue.impact);
        // the wind, in gusts; and the wind of its own fall where the figure is not moved by
        // it (`rise` holds it then)
        self.wind = (self.wind + turned) % TAU;
        let gust = 0.60 + 0.35 * wander(0.13 * t, 21) + 0.15 * wander(0.31 * t, 22);
        let blow = if self.outside { 0.7 * gust.max(0.0) } else { 0.0 };
        let from = self.wind + 0.4 + 0.35 * wander(0.07 * t, 23);
        let mut wind = Vec3::new(from.cos(), from.sin(), 0.05) * blow;
        let mut float = 0.0;
        if cue.act == super::drone::Act::Air && dt > 0.0 {
            wind.z -= (cue.rise - moved.z / dt).clamp(-6.0, 6.0) * 1.5;
            float = 3.5;
        }
        let flutter = 0.05 + if self.outside { 0.18 * gust.max(0.0) } else { 0.0 } + 0.15 * (input.speed / 1.4).min(3.0);
        let push = Vec3::new(-input.sway.x, -input.sway.y, 0.0).clamp_length_max(12.0) * 0.9 + Vec3::Z * float;
        let steps = (dt / 0.0042 - 0.01).ceil().max(1.0) as usize;
        let h = dt / steps as f32;
        for (c, (chain, strand)) in rig.chains.iter().zip(self.strands.iter_mut()).enumerate() {
            let soft = &chain.soft;
            let n = chain.len.len();
            let total: f32 = chain.len.iter().sum::<f32>().max(1e-3);
            // where each point would come to rest: carried by the head at the root, hanging
            // as the model has it further down
            let mut rest = Vec::with_capacity(n + 1);
            rest.push(head.transform_point3(chain.joints[0]));
            let mut s = 0.0;
            for i in 0..n {
                s += chain.len[i];
                let d = chain.joints[i + 1] - chain.joints[i];
                let dir = (head_q * d).lerp(yaw_q * d, soft.hang * (0.25 + 0.75 * s / total)).normalize_or(-Vec3::Z);
                rest.push(rest[i] + dir * chain.len[i]);
            }
            let fresh = strand.p.len() != n + 1 || strand.p.iter().chain(&strand.v).any(|p| !p.is_finite());
            if fresh || torn {
                // (as if it had been carried along all the time)
                strand.p = rest.iter().map(|p| *p - moved).collect();
                strand.rest.clone_from(&strand.p);
                strand.v = vec![if dt > 0.0 { moved / dt } else { Vec3::ZERO }; n + 1];
            } else {
                for p in strand.p.iter_mut().chain(strand.rest.iter_mut()) {
                    *p = back * *p - moved;
                }
                for v in strand.v.iter_mut() {
                    *v = back * *v;
                }
            }
            if h > 0.0 {
                // what carries each point along
                let carry: Vec<Vec3> = rest.iter().zip(&strand.rest).map(|(a, b)| (*a - *b) / dt).collect();
                let going = moved / dt;
                let lock = 31 + 3 * c as u32;
                let mut s = 0.0;
                for i in 1..=n {
                    s += chain.len[i - 1];
                    strand.v[i] += kick * soft.bounce * (s / total);
                }
                for k in 1..=steps {
                    let part = k as f32 / steps as f32;
                    let time = t - dt + h * k as f32;
                    let place = |i: usize| strand.rest[i].lerp(rest[i], part);
                    let body = was.lerp(&now, part);
                    let old = strand.p.clone();
                    strand.p[0] = place(0);
                    strand.v[0] = carry[0];
                    // no kinks: bent too far it straightens, each bone turning against the one
                    // before it so that nothing is gained (the first hangs freely off its knot)
                    let mut q = head_q;
                    for i in 1..=n {
                        let had = q * (chain.joints[i] - chain.joints[i - 1]).normalize_or(-Vec3::Z);
                        let d = (old[i] - old[i - 1]).normalize_or(had);
                        q = (Quat::from_rotation_arc(had, d) * q).normalize();
                        let over = (toward(had, d, soft.bend) - d) * chain.len[i - 1];
                        if i > 1 && over != Vec3::ZERO {
                            let give = over * (ROD * h) - (strand.v[i] - 2.0 * strand.v[i - 1] + strand.v[i - 2]) * (ROD_DAMP * h);
                            strand.v[i] += give;
                            strand.v[i - 1] -= 2.0 * give;
                            strand.v[i - 2] += give;
                        }
                    }
                    let mut s = 0.0;
                    for i in 1..=n {
                        s += chain.len[i - 1];
                        let u = s / total;
                        let of = |x: (f32, f32)| x.0 + (x.1 - x.0) * u;
                        let own = place(i);
                        let along = strand.p[i - 1] + (own - place(i - 1));
                        let to = own.lerp(along, soft.follow * u);
                        // the air plays with it, never twice alike: slowly, from the root down
                        let w = 0.45 * time - 0.35 * u;
                        let play = Vec3::new(1.4 * wander(w, lock), wander(0.83 * w, lock + 1), 0.3 * wander(1.2 * w, lock + 2)) * (flutter * soft.air * u);
                        let mut v = strand.v[i] + ((to - old[i]) * of(soft.pull) + (push + play) * (0.3 + 0.7 * u)) * h;
                        let with = carry[i].lerp(going, soft.loose * u);
                        v = with + (v - with) * (-of(soft.damp) * h).exp();
                        v = wind + (v - wind) * (-soft.air * (0.4 + 0.6 * u) * h).exp();
                        strand.p[i] = old[i] + v * h;
                        // no farther from its place than it can go
                        let off = strand.p[i] - own;
                        strand.p[i] = own + off.clamp_length_max(soft.reach * s);
                    }
                    // the lengths, first both ends of a bone giving way, then exactly, from
                    // the root down, round whatever is in the way
                    for _ in 0..2 {
                        for i in 1..=n {
                            let d = strand.p[i] - strand.p[i - 1];
                            let l = d.length().max(1e-6);
                            let e = d * ((l - chain.len[i - 1]) / l);
                            let share = if i == 1 { 0.0 } else { 0.4 };
                            strand.p[i - 1] += e * share;
                            strand.p[i] -= e * (1.0 - share);
                        }
                    }
                    for i in 1..=n {
                        let from = strand.p[i - 1];
                        let mut p = strand.p[i];
                        for _ in 0..8 {
                            p = from + (p - from).normalize_or(-Vec3::Z) * chain.len[i - 1];
                            let was = p;
                            let [head_room, trunk, shoulders] = chain.room[i];
                            if let Some((_, size)) = b.head {
                                p = out_of_head(p, body.head, head_q, size, head_room);
                            }
                            if soft.body {
                                p = out_of(p, body.low, body.high, trunk);
                                p = out_of(p, body.shoulder[0], body.shoulder[1], shoulders);
                                for (a, e) in body.shoulder.iter().zip(&body.elbow) {
                                    p = out_of(p, *a, *e, b.arm_r.min(shoulders) + 0.5 * soft.radius);
                                }
                            }
                            if p == was {
                                break;
                            }
                        }
                        strand.p[i] = from + (p - from).normalize_or(-Vec3::Z) * chain.len[i - 1];
                        // (what is in its way pushes it aside, it does not throw it)
                        strand.v[i] = carry[i] + ((strand.p[i] - old[i]) / h - carry[i]).clamp_length_max(4.5);
                    }
                }
                strand.rest.clone_from(&rest);
            }
            // the bones: each turned on from the one before by the shortest way (no twist)
            let mut q = head_q;
            for i in 0..n {
                let had = q * (chain.joints[i + 1] - chain.joints[i]).normalize_or(-Vec3::Z);
                let d = (strand.p[i + 1] - strand.p[i]).normalize_or(had);
                q = (Quat::from_rotation_arc(had, d) * q).normalize();
                let xf = joint_xf(chain.joints[i], strand.p[i], Mat3A::from_quat(q));
                if xf.is_finite() {
                    bones[chain.slot + i] = xf;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The player's own figure (`J_MurderDrones`): its right locks and one of the fringe.
    fn rig() -> HairRig {
        let body = Body {
            head: Some((Vec3::new(0.0, 0.003, 1.403), Vec3::new(0.166, 0.156, 0.137))),
            trunk_r: 0.12,
            shoulder_r: 0.057,
            arm_r: 0.055,
            low: Vec3::new(0.0, 0.0, 0.84),
            high: Vec3::new(0.0, 0.0, 1.21),
            shoulder: [Vec3::new(-0.159, 0.0, 1.163), Vec3::new(0.159, 0.0, 1.163)],
            elbow: [Vec3::new(-0.17, 0.0, 0.98), Vec3::new(0.17, 0.0, 0.98)],
        };
        let chain = |k: usize, points: &[(f32, f32, f32)]| {
            let slot = HAIR0 + CHAINS[..k].iter().map(|c| c.1).sum::<usize>();
            HairChain::new(slot, points.iter().map(|p| Vec3::new(p.0, p.1, p.2)).collect(), CHAINS[k].2, &body)
        };
        let pig = [(0.232, -0.130, 1.592), (0.272, -0.152, 1.566), (0.279, -0.163, 1.489), (0.268, -0.169, 1.402), (0.258, -0.170, 1.318), (0.264, -0.171, 1.236), (0.357, -0.180, 1.134)];
        let left = pig.map(|p| (-p.0, p.1, p.2));
        let cheek = [(0.172, 0.078, 1.438), (0.173, 0.074, 1.362), (0.163, 0.080, 1.286), (0.145, 0.074, 1.207)];
        let fringe = [(0.005, 0.166, 1.556), (0.042, 0.182, 1.512), (0.068, 0.186, 1.481)];
        let chains = vec![chain(0, &left), chain(1, &pig), chain(3, &cheek), chain(6, &fringe)];
        HairRig { chains, body }
    }

    /// The end of chain `c` as posed.
    fn end(r: &HairRig, bones: &[Affine3A; SLOTS], c: usize) -> Vec3 {
        let chain = &r.chains[c];
        let n = chain.len.len();
        bones[chain.slot + n - 1].transform_point3(chain.joints[n])
    }

    /// Every joint and end of chain `c` as posed.
    fn points(r: &HairRig, bones: &[Affine3A; SLOTS], c: usize) -> Vec<Vec3> {
        let chain = &r.chains[c];
        let n = chain.len.len();
        let mut out: Vec<Vec3> = (0..n).map(|i| bones[chain.slot + i].transform_point3(chain.joints[i])).collect();
        out.push(end(r, bones, c));
        out
    }

    /// The bones with the head nodded and turned about the neck.
    fn nod(nod: f32, turn: f32) -> [Affine3A; SLOTS] {
        let mut b = [Affine3A::IDENTITY; SLOTS];
        let neck = Vec3::new(0.0, 0.0, 1.26);
        b[HEAD] = joint_xf(neck, neck, Mat3A::from_quat(Quat::from_rotation_z(turn) * Quat::from_rotation_x(nod)));
        b
    }

    /// Nothing inside the head, the trunk or the shoulders, and every bone as long as it is.
    fn check(r: &HairRig, bones: &[Affine3A; SLOTS], what: &str) {
        let q = Quat::from_mat3a(&bones[HEAD].matrix3);
        let (c, size) = r.body.head.unwrap();
        let c = bones[HEAD].transform_point3(c);
        for (k, chain) in r.chains.iter().enumerate() {
            let p = points(r, bones, k);
            for i in 1..p.len() {
                assert!(p[i].is_finite(), "{what}: chain {k} point {i}");
                let l = (p[i] - p[i - 1]).length();
                assert!((l - chain.len[i - 1]).abs() < 1e-3, "{what}: chain {k} bone {i} is {l} long, not {}", chain.len[i - 1]);
                let head = (q.inverse() * (p[i] - c) / size).length();
                assert!(head > 1.0, "{what}: chain {k} point {i} in the head ({head})");
                if chain.soft.body {
                    let t = to_line(p[i], r.body.low, r.body.high);
                    assert!(t > chain.room[i][1] - 0.012, "{what}: chain {k} point {i} in the trunk ({t})");
                }
            }
        }
    }

    const STILL: HairInput = HairInput { dt: 1.0 / 60.0, moved: Vec3::ZERO, turned: 0.0, speed: 0.0, sway: Vec2::ZERO };

    #[test]
    fn its_bones_have_ids_and_there_is_a_slot_for_each() {
        assert_eq!(CHAINS.iter().map(|c| c.1).sum::<usize>(), HAIR_SLOTS);
        assert_eq!(bone_id("pigl01"), Some(-51));
        assert_eq!(bone_id("pigr06"), Some(-62));
        assert_eq!(bone_id("cheekl01"), Some(-63));
        assert_eq!(bone_id("bowr01"), Some(-90));
        assert_eq!(bone_id("bowr02"), None);
        // (a model with pigtails alone)
        assert_eq!((bone_id("hairl01"), bone_id("hairr04")), (Some(-51), Some(-58)));
        assert_eq!(bone_id("head"), None);
    }

    #[test]
    fn at_rest_it_hangs_as_the_model_has_it() {
        let r = rig();
        let mut h = Hair::default();
        let mut bones = [Affine3A::IDENTITY; SLOTS];
        for _ in 0..400 {
            h.pose(&r, &mut bones, &STILL);
            check(&r, &bones, "at rest");
        }
        for c in 0..r.chains.len() {
            let d = (end(&r, &bones, c) - r.chains[c].joints[r.chains[c].len.len()]).length();
            assert!(d < 0.02, "chain {c}: {d}");
        }
    }

    #[test]
    fn it_lags_behind_a_turn_and_swings_on_after_it() {
        let r = rig();
        let mut h = Hair::default();
        let mut bones = [Affine3A::IDENTITY; SLOTS];
        for _ in 0..200 {
            h.pose(&r, &mut bones, &STILL);
        }
        let was = end(&r, &bones, 1);
        // a quarter to the right in a third of a second
        for _ in 0..20 {
            h.pose(&r, &mut bones, &HairInput { turned: 0.078, ..STILL });
            check(&r, &bones, "turning");
        }
        let behind = end(&r, &bones, 1) - was;
        assert!(behind.length() > 0.08, "{behind}");
        // it comes back, hardly past its place, and settles
        let mut far = 0.0f32;
        for _ in 0..90 {
            h.pose(&r, &mut bones, &STILL);
            far = far.max(-(end(&r, &bones, 1) - was).dot(behind.normalize()));
        }
        eprintln!("a quarter turn: {:.3} m behind, then {far:.3} m past", behind.length());
        assert!(far < 0.25 * behind.length(), "{far} after {behind}");
        for _ in 0..300 {
            h.pose(&r, &mut bones, &STILL);
        }
        assert!((end(&r, &bones, 1) - was).length() < 0.03);
        // the fringe hardly stirs
        assert!(r.chains[3].soft.reach < 0.25);
    }

    #[test]
    fn a_curve_pushes_it_out_and_a_step_makes_it_bounce() {
        let r = rig();
        let mut h = Hair::default();
        let mut bones = [Affine3A::IDENTITY; SLOTS];
        for _ in 0..200 {
            h.pose(&r, &mut bones, &STILL);
        }
        let was = end(&r, &bones, 1);
        // a left-hand bend: pushed to the left, the hair hangs out to the right
        for _ in 0..120 {
            h.pose(&r, &mut bones, &HairInput { sway: Vec2::new(-3.0, 0.0), ..STILL });
        }
        assert!(end(&r, &bones, 1).x > was.x + 0.02);
        for _ in 0..300 {
            h.pose(&r, &mut bones, &STILL);
        }
        let mut span = (f32::MAX, f32::MIN);
        for i in 0..40 {
            h.feel(&crate::human::drone::BodyCue { footfall: if i < 6 { 1.0 } else { 0.0 }, ..Default::default() }, false);
            h.pose(&r, &mut bones, &STILL);
            let z = end(&r, &bones, 1).z;
            span = (span.0.min(z), span.1.max(z));
        }
        assert!(span.1 - span.0 > 0.001 && span.1 - span.0 < 0.015, "{span:?}");
    }

    #[test]
    fn it_floats_up_in_a_fall() {
        let r = rig();
        let mut h = Hair::default();
        let mut bones = [Affine3A::IDENTITY; SLOTS];
        for _ in 0..200 {
            h.pose(&r, &mut bones, &STILL);
        }
        let was = end(&r, &bones, 1).z;
        let mut v = 0.0;
        for _ in 0..24 {
            v -= 9.8 / 60.0;
            let cue = crate::human::drone::BodyCue { act: crate::human::drone::Act::Air, rise: v, ..Default::default() };
            h.feel(&cue, false);
            h.pose(&r, &mut bones, &HairInput { moved: Vec3::Z * (v / 60.0), ..STILL });
            check(&r, &bones, "falling");
        }
        let up = end(&r, &bones, 1).z - was;
        assert!(up > 0.05, "{up}");
    }

    /// How a thing thrown out comes to rest, from its places every 60th of a second since:
    /// how far it goes (m), how long until it stays within a tenth of that (s) and how often
    /// it swings past its place by more.
    fn settling(at: &[Vec3], rest: Vec3) -> (f32, f32, usize) {
        let far = at.iter().map(|p| (*p - rest).length()).fold(0.0, f32::max);
        let first = at.iter().position(|p| (*p - rest).length() >= far).unwrap_or(0);
        let way = (at[first] - rest).normalize_or(Vec3::X);
        let mut swings = 0;
        let mut side = 1.0;
        for p in &at[first..] {
            if (*p - rest).dot(way) * side < -0.1 * far {
                swings += 1;
                side = -side;
            }
        }
        let last = at.iter().rposition(|p| (*p - rest).length() > 0.1 * far).unwrap_or(0);
        (far, last as f32 / 60.0, swings)
    }

    /// Going on at `speed` for three seconds, stopped (or turned by `turn` rad) within a
    /// quarter of a second: every chain's end since, and where it hung before.
    fn stopped(speed: f32, turn: f32) -> Vec<(f32, f32, usize)> {
        let r = rig();
        let mut h = Hair::default();
        let mut at = vec![Vec::new(); r.chains.len()];
        for i in 0..480 {
            let t = i as f32 / 60.0;
            let mut bones = [Affine3A::IDENTITY; SLOTS];
            let v = speed * (1.0 - ((t - 3.0) / 0.25).clamp(0.0, 1.0));
            let turned = if (180..195).contains(&i) { turn / 15.0 } else { 0.0 };
            h.pose(&r, &mut bones, &HairInput { moved: Vec3::Y * (v / 60.0), turned, speed: v, ..STILL });
            if i >= 180 {
                for (c, at) in at.iter_mut().enumerate() {
                    at.push(end(&r, &bones, c));
                }
            }
        }
        (0..r.chains.len()).map(|c| settling(&at[c], at[c][299])).collect()
    }

    #[test]
    fn thrown_out_it_swings_past_once_at_most_and_is_soon_at_rest() {
        for (what, speed, turn, least) in [("a walk", 1.45, 0.0, 0.05), ("a run", 4.2, 0.0, 0.14), ("a turn", 0.0, 1.57, 0.10)] {
            let ends = stopped(speed, turn);
            eprintln!("after {what}: {ends:.3?}");
            for (c, (far, secs, swings)) in ends.iter().enumerate() {
                // the pigtails: clearly out, back in about a second, one small swing past
                if c < 2 {
                    assert!(*far > least && *far < 0.45, "{what}, chain {c}: {far} m");
                    assert!(*secs < 1.3, "{what}, chain {c}: still going after {secs} s");
                }
                assert!(*swings <= 1, "{what}, chain {c}: {swings} swings");
            }
        }
    }

    #[test]
    fn standing_in_the_wind_it_hardly_moves_and_a_walk_does_not_flutter_it() {
        let r = rig();
        let cue = |k: f32| crate::human::drone::BodyCue { act: crate::human::drone::Act::Walk, footfall: k, speed: 1.45, ..Default::default() };
        for (speed, most) in [(0.0f32, 0.020), (1.45, 0.035)] {
            let mut h = Hair::default();
            let (mut lo, mut hi, mut quick) = (vec![Vec3::MAX; 4], vec![Vec3::MIN; 4], 0.0f32);
            let mut was = [Vec3::ZERO; 4];
            for i in 0..1200 {
                let mut bones = [Affine3A::IDENTITY; SLOTS];
                // (a step twice a second, felt for a tenth)
                let step = if speed > 0.0 && i % 30 < 5 { 1.0 } else { 0.0 };
                h.feel(&if speed > 0.0 { cue(step) } else { Default::default() }, true);
                h.pose(&r, &mut bones, &HairInput { moved: Vec3::Y * (speed / 60.0), speed, ..STILL });
                for c in 0..4 {
                    let p = end(&r, &bones, c);
                    // (in any five seconds)
                    if i >= 300 && i % 300 == 0 {
                        assert!(i == 300 || (hi[c] - lo[c]).length() < most, "{speed} m/s, chain {c}: {}", hi[c] - lo[c]);
                        (lo[c], hi[c]) = (p, p);
                    }
                    (lo[c], hi[c]) = (lo[c].min(p), hi[c].max(p));
                    if i > 300 && c < 2 {
                        quick = quick.max((p - was[c]).length() * 60.0);
                    }
                    was[c] = p;
                }
            }
            eprintln!("{speed} m/s: a pigtail's end goes {quick:.3} m/s at most");
            assert!(quick < if speed > 0.0 { 0.20 } else { 0.05 }, "{speed} m/s: {quick} m/s");
        }
    }

    #[test]
    fn at_rest_the_pigtails_keep_their_turned_out_ends() {
        // how far a pigtail's last bone points outwards from straight down (degrees)
        let r = rig();
        let out = |p: &[Vec3], side: f32| {
            let d = p[6] - p[5];
            (d.x * side).atan2(-d.z).to_degrees()
        };
        for tilt in [0.0f32, 0.12, -0.12] {
            let mut h = Hair::default();
            let mut bones = [Affine3A::IDENTITY; SLOTS];
            let neck = Vec3::new(0.0, 0.0, 1.26);
            for _ in 0..400 {
                bones[HEAD] = joint_xf(neck, neck, Mat3A::from_quat(Quat::from_rotation_y(tilt)));
                h.feel(&Default::default(), true);
                h.pose(&r, &mut bones, &STILL);
            }
            for (c, side) in [(0, -1.0), (1, 1.0)] {
                let (is, was) = (out(&points(&r, &bones, c), side), out(&r.chains[c].joints, side));
                // (tilting with the head, but about half as far)
                assert!((is - was).abs() < 5.0 + 0.8 * tilt.abs().to_degrees(), "tilted {tilt}, chain {c}: {is} from {was}");
                assert!(is > 28.0, "tilted {tilt}, chain {c}: {is}");
            }
        }
    }

    #[test]
    fn the_bows_hardly_give() {
        let mut r = rig();
        let k = CHAINS.len() - 1;
        let slot = HAIR0 + CHAINS[..k].iter().map(|c| c.1).sum::<usize>();
        let knot = Vec3::new(0.205, -0.115, 1.600);
        r.chains = vec![HairChain::new(slot, vec![knot, knot + Vec3::new(0.05, -0.02, 0.10)], CHAINS[k].2, &r.body)];
        let mut h = Hair::default();
        let mut most = 0.0f32;
        for i in 0..600 {
            // (a brisk look round, to and fro, and the steps of a run)
            let t = i as f32 / 60.0;
            let mut bones = nod(0.15 * (5.0 * t).sin(), 0.5 * (4.0 * t).sin());
            let cue = crate::human::drone::BodyCue { footfall: if i % 18 < 4 { 1.0 } else { 0.0 }, ..Default::default() };
            h.feel(&cue, true);
            h.pose(&r, &mut bones, &HairInput { moved: Vec3::Y * 0.07, speed: 4.2, ..STILL });
            let stiff = bones[HEAD].transform_point3(r.chains[0].joints[1]);
            most = most.max((end(&r, &bones, 0) - stiff).length());
        }
        eprintln!("a bow's point goes {:.1} mm", most * 1000.0);
        assert!(most < 0.006, "{most}");
    }

    /// A walk with a stop, turns and nods: the same a second time at another frame rate.
    fn walk(r: &HairRig, hz: f32) -> Vec<Vec<Vec3>> {
        let mut h = Hair::default();
        let dt = 1.0 / hz;
        let frames = (6.0 * hz) as usize;
        let speed = |t: f32| if (1.0..3.0).contains(&t) { 1.5 * ((t - 1.0) * 4.0).min(1.0) } else { 0.0 };
        let turn = |t: f32| 1.2 * ((t - 2.0).clamp(0.0, 0.5) * 2.0) - 1.6 * ((t - 3.5).clamp(0.0, 0.4) * 2.5);
        let mut out = Vec::new();
        let mut next = 0.0;
        for i in 0..frames {
            let t = i as f32 * dt;
            let mut bones = nod(0.25 * (2.0 * t).sin(), 0.4 * (1.3 * t).sin());
            // (what it did since the picture before)
            let mid = t - 0.5 * dt;
            let input = HairInput { dt, moved: Vec3::new(0.0, speed(mid) * dt, 0.0), turned: turn(t) - turn(t - dt), speed: speed(mid), sway: Vec2::ZERO };
            h.pose(r, &mut bones, &input);
            check(r, &bones, "walking");
            if t + 1e-4 >= next {
                next += 0.1;
                out.push((0..r.chains.len()).map(|c| end(r, &bones, c)).collect());
            }
        }
        out
    }

    #[test]
    fn slow_pictures_move_it_like_fast_ones() {
        let r = rig();
        let fast = walk(&r, 240.0);
        for hz in [30.0, 60.0, 144.0] {
            let slow = walk(&r, hz);
            let mut worst = (0.0f32, 0, 0);
            for (i, (a, b)) in slow.iter().zip(&fast).enumerate() {
                for c in 0..a.len() {
                    let d = (a[c] - b[c]).length();
                    if d > worst.0 {
                        worst = (d, i, c);
                    }
                }
            }
            assert!(worst.0 < 0.03, "{hz} Hz: {worst:?}");
        }
    }

    #[test]
    fn rough_handling_never_breaks_it() {
        let r = rig();
        let mut h = Hair::default();
        let mut k = 1u32;
        let mut rnd = || {
            k = k.wrapping_mul(1664525).wrapping_add(1013904223);
            (k >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
        };
        let (mut head, mut goal) = (Vec2::ZERO, Vec2::ZERO);
        for i in 0..3000 {
            let dt = [1.0 / 144.0, 1.0 / 30.0, 0.0, 0.1, 1.0 / 60.0][i % 5];
            // (the head thrown about, up to 10 rad/s; a halted game moves nothing)
            if i % 12 == 0 {
                goal = Vec2::new(0.5 * rnd(), 0.9 * rnd());
            }
            head += (goal - head).clamp_length_max(10.0 * dt);
            let still = if dt > 0.0 { 1.0 } else { 0.0 };
            let mut bones = nod(head.x, head.y);
            let cue = crate::human::drone::BodyCue { footfall: rnd().max(0.0), impact: rnd().max(0.0), rise: 5.0 * rnd(), act: if i % 90 < 30 { crate::human::drone::Act::Air } else { Default::default() }, ..Default::default() };
            h.feel(&cue, i % 200 < 100);
            let input = HairInput { dt, moved: Vec3::new(rnd(), rnd(), rnd()) * still * if i % 97 == 0 { 9.0 } else { 0.12 }, turned: 0.3 * rnd() * still, speed: 3.0, sway: Vec2::new(rnd(), rnd()) * 6.0 };
            h.pose(&r, &mut bones, &input);
            check(&r, &bones, "shaken");
        }
        // an input that is no number leaves it alone
        let mut bones = [Affine3A::IDENTITY; SLOTS];
        h.pose(&r, &mut bones, &HairInput { moved: Vec3::splat(f32::NAN), ..STILL });
        h.pose(&r, &mut bones, &STILL);
        check(&r, &bones, "after a NaN");
    }
}
