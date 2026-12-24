//! A tail: a chain of bones off the hips (`Tail_01` …, `[setbone]` ids -21 …) with a rigid
//! tip, for a player figure that has one. It is not part of OMSI's people: the figure's
//! thirteen bones are posed as ever, and the tail is laid over them here.
//!
//! - On foot the tail is a heavy cable: a chain of points that keep their way in the world for
//!   a moment, so it trails a start, swings out of a stop, comes after a turn, a little past it
//!   once, and gives when the figure lands. They are drawn towards a curve behind the figure:
//!   what it does ([`super::drone::BodyCue`]) and how it feels ([`super::figure::TailMood`])
//!   say what kind of curve it is - one wide bow with the syringe hanging from its end by its
//!   own weight, a scorpion's sting over the head, a hook, a tired droop, stretched out
//!   behind a run.
//! - Standing it is all but still: no waves, only a drift too slow to follow. Now and then it
//!   goes over to the other side without hurry (some four seconds, as in the show) and stays.
//! - What the body and the mood make it do is laid over the chain as it is: a slow swing
//!   against the hips in step with the gait, a wag, a tapping tip.
//! - It goes round the trunk, the head and the limbs, and stays above the floor.
//! - Sitting, it lies coiled on the lap: round the right hip, along the right thigh, across
//!   the knees and back along the left thigh; the end of it is lifted and looks about.

use super::drone::{Act, BodyCue, Gesture};
use super::figure::TailMood;
use super::hands::HandShape;
use super::*;

/// Seated, the cable ends this far round the left hip (degrees from the back).
const COIL_END: f32 = 100.0;

/// The tail of a human type, measured when it is loaded.
#[derive(Debug, Clone)]
pub struct TailRig {
    /// Rest positions of the bones' joints, root first (model frame).
    pub joints: Vec<Vec3>,
    /// The length of each bone; the last one is the rigid tip.
    pub len: Vec<f32>,
    /// The tail's radius, and the tip's.
    pub radius: f32,
    pub tip_r: f32,
    /// Between the hip joints, the hip joint's distance from the middle and the knees (rest).
    pub pelvis: Vec3,
    pub hip_x: f32,
    pub knee: [Vec3; 2],
    /// The other joints it goes round (rest): the shins' ends, the elbows, the hands' middles.
    pub foot: [Vec3; 2],
    pub elbow: [Vec3; 2],
    pub hand: [Vec3; 2],
    /// The hips at the root's height: half their width, their front and their back (y).
    pub half_w: f32,
    pub front: f32,
    pub back: f32,
    /// The thigh's radius: at its thickest, and near the knee.
    pub thigh_r: f32,
    pub thigh_r1: f32,
    /// Where the head sits on, and its radius.
    pub neck: Vec3,
    pub head_r: f32,
}

impl TailRig {
    /// From the file's joints (`tail_01` …, in the model frame) and the meshes.
    pub(super) fn measure(named: &[(String, Vec3)], meshes: &[HumanMesh], rig: &Rig) -> Option<TailRig> {
        let mut joints: Vec<(usize, Vec3)> = named
            .iter()
            .filter_map(|(n, p)| {
                let k = n.trim().to_ascii_lowercase().replace('_', "");
                let k = k.strip_prefix("tail")?.parse::<usize>().ok()?;
                (1..=TAIL_SLOTS).contains(&k).then_some((k, *p))
            })
            .collect();
        joints.sort_by_key(|j| j.0);
        joints.dedup_by_key(|j| j.0);
        if joints.len() < 2 || joints.iter().enumerate().any(|(i, j)| j.0 != i + 1) {
            return None;
        }
        let joints: Vec<Vec3> = joints.into_iter().map(|j| j.1).collect();
        let n = joints.len();
        let last_dir = (joints[n - 1] - joints[n - 2]).normalize_or(-Vec3::Y);
        let last_slot = TAIL0 + n - 1;
        let (mut tip, mut radius, mut rn) = (0.05f32, 0.0f32, 0u32);
        let mut tip_r = 0.0f32;
        let (mut half_w, mut front, mut back) = (0.0f32, f32::MIN, f32::MAX);
        let mut thigh_r = 0.0f32;
        let mut thigh_r1 = 0.0f32;
        let root = joints[0];
        for m in meshes {
            for (i, inf) in m.skin.iter().enumerate() {
                let p = m.data.positions[i];
                let w = |slot: usize| (0..inf.n as usize).filter(|&k| inf.slot[k] as usize == slot).map(|k| inf.weight[k]).sum::<f32>();
                if w(last_slot) > 0.5 {
                    let d = p - joints[n - 1];
                    tip = tip.max(d.dot(last_dir));
                    tip_r = tip_r.max((d - last_dir * d.dot(last_dir)).length());
                }
                // the cable's radius, from the middle bones
                if n > 3 && w(TAIL0 + 1) + w(TAIL0 + 2) > 0.9 {
                    let d = p - joints[1];
                    let along = (joints[2] - joints[1]).normalize_or(-Vec3::Y);
                    radius += (d - along * d.dot(along)).length();
                    rn += 1;
                }
                if w(HIP) > 0.4 && (p.z - root.z).abs() < 0.05 {
                    half_w = half_w.max(p.x.abs());
                    front = front.max(p.y);
                    back = back.min(p.y);
                }
                if w(THIGH[1]) > 0.9 && p.z < rig.hip[1].z - 0.06 && p.z > rig.knee[1].z + 0.05 {
                    thigh_r = thigh_r.max((p.y - rig.hip[1].y).abs());
                }
                if w(THIGH[1]) > 0.9 && p.z < rig.knee[1].z + 0.10 && p.z > rig.knee[1].z + 0.03 {
                    thigh_r1 = thigh_r1.max((p.y - rig.knee[1].y).abs());
                }
            }
        }
        let radius = if rn > 0 { (radius / rn as f32).clamp(0.005, 0.06) } else { 0.02 };
        if half_w < 0.03 || front <= back {
            (half_w, front, back) = (0.14 * rig.scale, 0.11 * rig.scale, -0.11 * rig.scale);
        }
        let mut len: Vec<f32> = joints.windows(2).map(|w| (w[1] - w[0]).length().max(1e-3)).collect();
        len.push(tip.max(0.02));
        Some(TailRig {
            len,
            radius,
            tip_r: tip_r.clamp(radius, 0.06),
            pelvis: rig.pelvis,
            foot: [rig.rest_foot(0), rig.rest_foot(1)],
            elbow: rig.elbow,
            hand: [0, 1].map(|k| rig.wrist[k] + (rig.wrist[k] - rig.elbow[k]).normalize_or(Vec3::X) * 0.09 * rig.scale),
            neck: rig.neck,
            head_r: ((rig.head_top - rig.neck.z) * 0.5).clamp(0.08, 0.24),
            hip_x: rig.hip[1].x.abs().max(0.02),
            knee: rig.knee,
            half_w,
            front,
            back: back.min(root.y + 0.02),
            thigh_r: thigh_r.clamp(0.03, 0.12),
            thigh_r1: if thigh_r1 > 0.0 { thigh_r1.clamp(0.015, 0.12) } else { thigh_r.clamp(0.03, 0.12) },
            joints,
        })
    }

    /// The cable's length (without the tip).
    pub fn cable(&self) -> f32 {
        self.len[..self.len.len() - 1].iter().sum()
    }

    /// The coil on the lap in the hips' own (rest) frame, for knees at `knee` there: the
    /// points of the chain (one more than bones).
    pub fn coil(&self, knee: [Vec3; 2]) -> Vec<Vec3> {
        let r = self.radius;
        let m = r + 0.014;
        let c = self.pelvis;
        let root = self.joints[0];
        let cy = (self.front + self.back) * 0.5;
        let a = self.half_w + m;
        let b = (self.front - self.back) * 0.5 + m;
        let top = self.thigh_r + r + 0.004;
        // a thigh's top line: from the hip joint to the knee, lifted onto the thigh
        let hip = |k: usize| Vec3::new(SIDE[k] * self.hip_x, c.y, c.z);
        let on_thigh = |k: usize, t: f32, out: f32| -> Vec3 {
            let h = hip(k);
            let d = knee[k] - h;
            let dir = d.normalize_or(Vec3::Y);
            let up = Vec3::X.cross(dir).normalize_or(Vec3::Z);
            // (a thigh may taper to the knee: the cable lies on it all the way)
            let top = top + (self.thigh_r1 - self.thigh_r) * smoothstep(0.2, 0.9, t);
            h + d * t + up * top + Vec3::X * (SIDE[k] * out)
        };
        // round the hips: an ellipse about them, the angle counted from the back over the
        // right side (negative: over the left)
        let z_top = c.z + top;
        let xo = (self.hip_x + (self.thigh_r - r).max(0.0) * 0.8).min(0.92 * a);
        let out = xo - self.hip_x;
        let th1 = PI - (xo / a).clamp(0.0, 1.0).asin();
        let round = |th: f32| -> Vec3 {
            let k = smoothstep(0.0, 1.0, (th.abs() / th1).min(1.0));
            Vec3::new(a * th.sin(), cy - b * th.cos(), root.z + (z_top - root.z) * k)
        };
        // where the thigh's line leaves the hips
        let ky = (knee[1].y - c.y).max(0.05);
        let t0 = ((round(th1).y - c.y) / ky + 0.10).clamp(0.1, 0.8);
        let th_end = COIL_END.to_radians().min(th1);
        let cable = self.cable();
        let path = |reach: f32| -> Vec<Vec3> {
            let way = [
                root,
                round(0.25 * th1),
                round(0.50 * th1),
                round(0.75 * th1),
                round(th1),
                on_thigh(1, t0, out),
                on_thigh(1, reach, out),
                on_thigh(0, reach, out),
                on_thigh(0, t0, out),
                round(-th1),
                round(-(th1 + th_end) * 0.5),
                round(-th_end),
            ];
            catmull_rom(&way, 20)
        };
        // as far along the thighs as the cable's length allows
        let (mut lo, mut hi) = (t0 + 0.1, 1.3f32);
        for _ in 0..18 {
            let mid = (lo + hi) * 0.5;
            if polyline_len(&path(mid)) > cable {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        let reach = (lo + hi) * 0.5;
        let line = path(reach);
        let mut pts = Vec::with_capacity(self.len.len() + 1);
        let mut s = 0.0;
        pts.push(line[0]);
        for l in &self.len[..self.len.len() - 1] {
            s += *l;
            pts.push(at_length(&line, s));
        }
        // the tip: laid across the coil to its far corner at the right knee, resting on the
        // cable it crosses
        let from = *pts.last().unwrap_or(&root);
        let to = on_thigh(1, reach, out) + Vec3::Z * (2.0 * r + 0.012);
        let dir = (to - from).normalize_or(Vec3::Y);
        pts.push(from + dir * self.len[self.len.len() - 1]);
        pts
    }
}

fn catmull_rom(way: &[Vec3], per: usize) -> Vec<Vec3> {
    let n = way.len();
    let get = |i: isize| way[i.clamp(0, n as isize - 1) as usize];
    let mut out = Vec::with_capacity((n - 1) * per + 1);
    for i in 0..n - 1 {
        let (p0, p1, p2, p3) = (get(i as isize - 1), get(i as isize), get(i as isize + 1), get(i as isize + 2));
        for k in 0..per {
            let t = k as f32 / per as f32;
            let (t2, t3) = (t * t, t * t * t);
            out.push(0.5 * ((2.0 * p1) + (p2 - p0) * t + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2 + (3.0 * p1 - p0 - 3.0 * p2 + p3) * t3));
        }
    }
    out.push(way[n - 1]);
    out
}

fn polyline_len(line: &[Vec3]) -> f32 {
    line.windows(2).map(|w| (w[1] - w[0]).length()).sum()
}

/// The point `s` along the line (beyond its end: on along its last direction).
fn at_length(line: &[Vec3], s: f32) -> Vec3 {
    let mut left = s;
    for w in line.windows(2) {
        let l = (w[1] - w[0]).length();
        if left <= l && l > 1e-6 {
            return w[0] + (w[1] - w[0]) * (left / l);
        }
        left -= l;
    }
    let n = line.len();
    if n < 2 {
        return line.first().copied().unwrap_or(Vec3::ZERO);
    }
    line[n - 1] + (line[n - 1] - line[n - 2]).normalize_or_zero() * left
}

/// What moves the tail this frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct TailInput {
    pub dt: f32,
    /// Sitting (on a seat, at the wheel).
    pub sit: bool,
    /// How far the figure moved since the last frame, in its own frame as it is now
    /// (x right, y forward), and how far it turned (radians, clockwise from above).
    pub moved: Vec3,
    pub turned: f32,
    /// Its speed over the floor (m/s).
    pub speed: f32,
    /// The floor is at the model's z = 0 (standing or walking on it): the tail stays above.
    pub floor: bool,
    /// The figure's mood, and how hard the seat under it is pushed about (m/s²: x right, y
    /// forwards).
    pub mood: TailMood,
    pub sway: Vec2,
    /// What the body is doing.
    pub cue: BodyCue,
    /// Where the syringe is to point (model frame), and how much it does (0 … 1).
    pub aim: Option<(Vec3, f32)>,
}

/// What the tail does with a gesture of the hands.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Way {
    /// A hand on the hip: it stays on that side, its end alive.
    Keep,
    /// Arms crossed: impatient, to and fro in strokes with a rest between them, as a cat's.
    Swish,
    /// Bent over somebody: over the shoulder, the needle on him.
    Aim,
}

const WAYS: usize = 3;

fn way_of(g: Gesture) -> Option<Way> {
    match g {
        Gesture::HandOnHip | Gesture::Present => Some(Way::Keep),
        Gesture::Crossed => Some(Way::Swish),
        Gesture::Lean => Some(Way::Aim),
        // (hands on both hips: as ever; the others only have it stir, see `take_on`)
        Gesture::None | Gesture::HandsOnHips | Gesture::Wave | Gesture::HairFlick => None,
    }
}

/// The tail swings at so many places, evenly along it from the root to the syringe; between
/// them it bends smoothly, so that it never kinks. How quickly each springs back (rad/s) and
/// how soon it stops swinging: the root is stiff, the syringe hangs from the end like a lamp.
const NODES: usize = 6;
/// It has weight: slow to go, and past its place no more than once.
const SPRING: [f32; NODES] = [15.0, 11.5, 8.8, 7.2, 6.1, 5.4];
const DAMPING: [f32; NODES] = [0.88, 0.80, 0.76, 0.72, 0.68, 0.64];
/// The quickest turn of the figure that flings it (rad/s).
const QUICKEST_TURN: f32 = 2.0 * TAU;

/// One figure's tail as drawn.
#[derive(Debug, Clone, Default)]
pub struct Tail {
    /// The way it goes at each of its nodes (model frame) and how that turns (rad/s, over the
    /// ground, not over the figure).
    way: [Vec3; NODES],
    turn: [Vec3; NODES],
    /// The curve's ways there last frame: within a frame the nodes are moved in short steps,
    /// and the curve goes evenly from there to where it is now.
    curve_was: [Vec3; NODES],
    /// How far the body has pushed each of its points aside.
    shove: Vec<Vec3>,
    /// How it last hung clear of the body (in the hips' frame).
    kept: Vec<Vec3>,
    /// Which way its hips are turned in the figure (radians).
    yaw: f32,
    /// Whether the nodes hang where they should already.
    hung: bool,
    /// The figure's own speed over the ground and its turning (rad/s), smoothed.
    ride: Vec3,
    spin: f32,
    /// The hips' rotation without the gait's swinging: what the curve is laid out in.
    base: Quat,
    time: f32,
    sit: f32,
    walk: f32,
    run: f32,
    air: f32,
    tuck: f32,
    kneel: f32,
    /// (`called`: on the way there, so that it goes into them and out of them softly)
    ways: [f32; WAYS],
    called: [f32; WAYS],
    /// The side it is on (-1 left … 1 right): it wanders from one to the other and rests there;
    /// where from, where to, how far on the way (s) and how long that takes.
    side: f32,
    side_from: f32,
    side_to: f32,
    side_t: f32,
    side_dur: f32,
    side_rest: f32,
    gesture: Gesture,
    /// Seconds since a leg came down, and since the figure did (from a jump), and how hard.
    step_t: f32,
    slam_t: f32,
    slam: f32,
    was_impact: f32,
    was_footfall: f32,
    /// Where the syringe points, followed quickly.
    aim: Vec3,
    aim_w: f32,
    /// The mood as the tail has taken it on: it follows the face's slowly, in and out softly
    /// (`felt` is on the way there).
    mood: TailMood,
    felt: TailMood,
    next_flick: f32,
    flick_t: f32,
    flick_dir: f32,
    flick_len: f32,
    wag_phase: f32,
    swayed: Vec2,
    rng: u32,
}

/// Smooth noise in time (-1 … 1), another one for each `k`.
pub(super) fn wander(t: f32, k: u32) -> f32 {
    let at = |i: i32| {
        let mut x = (i as u32).wrapping_mul(0x9E37_79B9) ^ k.wrapping_mul(0x85EB_CA6B).wrapping_add(0x1234_5677);
        x ^= x >> 15;
        x = x.wrapping_mul(0x2C1B_3C6D);
        x ^= x >> 12;
        x = x.wrapping_mul(0x297A_2D39);
        x ^= x >> 15;
        (x >> 8) as f32 / (1u32 << 23) as f32 - 1.0
    };
    let i = t.floor();
    let f = t - i;
    let u = f * f * (3.0 - 2.0 * f);
    let (a, b) = (at(i as i32), at(i as i32 + 1));
    a + (b - a) * u
}

/// `J_DUMP=<folder>` with `J_DUMP_FRAMES=<n>,<n>…`: the figure as posed (a type with a tail
/// only) written as `<tag>_<n>.obj` at those poses of it, model frame, a group per
/// material - for looking at it without the bus around it.
pub fn debug_dump(tag: &str, ty: &HumanType, skins: &[(Vec<Vec3>, Vec<Vec3>)]) {
    use std::io::Write;
    use std::sync::{Mutex, OnceLock};
    static CONF: OnceLock<Option<(PathBuf, Vec<u32>)>> = OnceLock::new();
    static COUNT: Mutex<Vec<(String, u32)>> = Mutex::new(Vec::new());
    if ty.tail.is_none() {
        return;
    }
    let Some((dir, frames)) = CONF.get_or_init(|| {
        let dir = PathBuf::from(std::env::var("J_DUMP").ok()?);
        let frames = std::env::var("J_DUMP_FRAMES").unwrap_or_else(|_| "30".into()).split(',').filter_map(|f| f.trim().parse().ok()).collect();
        Some((dir, frames))
    }) else {
        return;
    };
    let n = {
        let mut c = COUNT.lock().unwrap_or_else(|e| e.into_inner());
        match c.iter_mut().find(|e| e.0 == tag) {
            Some(e) => {
                e.1 += 1;
                e.1
            }
            None => {
                c.push((tag.to_string(), 1));
                1
            }
        }
    };
    if !frames.contains(&n) {
        return;
    }
    let mut out = String::new();
    let mut base = 1usize;
    for (m, (pos, _)) in ty.meshes.iter().zip(skins) {
        for p in pos {
            out.push_str(&format!("v {:.5} {:.5} {:.5}\n", p.x, p.y, p.z));
        }
        for (first, count, mat) in &m.data.ranges {
            let name = m.materials.get(*mat as usize).map(|x| x.texture.clone()).unwrap_or_default();
            out.push_str(&format!("g m{mat}_{}\nusemtl {}\n", name.replace(['.', ' '], "_"), name.replace(' ', "_")));
            let idx = &m.data.indices[*first as usize..(*first + *count) as usize];
            for t in idx.chunks_exact(3) {
                out.push_str(&format!("f {} {} {}\n", base + t[0] as usize, base + t[1] as usize, base + t[2] as usize));
            }
        }
        base += pos.len();
    }
    let file = dir.join(format!("{tag}_{n}.obj"));
    if let Ok(mut f) = std::fs::File::create(&file) {
        let _ = f.write_all(out.as_bytes());
        log::info!("dumped {}", file.display());
    }
}

/// The tail's bones as the hips', the hair's as the head's, the fingers' as the hands' (a
/// figure nobody poses them of).
pub fn follow_body(bones: &mut [Affine3A; SLOTS]) {
    for k in TAIL0..HAIR0 {
        bones[k] = bones[HIP];
    }
    for k in HAIR0..FINGER0 {
        bones[k] = bones[HEAD];
    }
    for k in 0..FINGER_SLOTS {
        bones[FINGER0 + k] = bones[HAND[(k * 2 / FINGER_SLOTS).min(1)]];
    }
}

/// What a free tail goes round, as posed: from, to, how thick, and the first of the tail's
/// points it keeps off (the root comes out of the hips themselves).
struct Body {
    parts: [(Vec3, Vec3, f32, usize); 8],
}

impl Body {
    fn of(rig: &TailRig, bones: &[Affine3A; SLOTS]) -> Body {
        let at = |slot: usize, p: Vec3| bones[slot].transform_point3(p);
        let low = at(HIP, rig.pelvis - Vec3::Z * 0.10);
        let high = at(MAIN, Vec3::new(0.0, 0.0, rig.neck.z));
        let head = at(HEAD, rig.neck + Vec3::Z * rig.head_r);
        let leg = |k: usize| at(THIGH[k], Vec3::new(SIDE[k] * rig.hip_x, rig.pelvis.y, rig.pelvis.z));
        let knee = [0, 1].map(|k| at(THIGH[k], rig.knee[k]));
        Body {
            parts: [
                (low, high, rig.half_w.max(0.05) + 0.015, 3),
                (head, head, rig.head_r + 0.02, 3),
                (leg(0), knee[0], rig.thigh_r + 0.012, 3),
                (leg(1), knee[1], rig.thigh_r + 0.012, 3),
                (knee[0], at(SHIN[0], rig.foot[0]), 0.050, 3),
                (knee[1], at(SHIN[1], rig.foot[1]), 0.050, 3),
                (at(FORE[0], rig.elbow[0]), at(HAND[0], rig.hand[0]), 0.045, 4),
                (at(FORE[1], rig.elbow[1]), at(HAND[1], rig.hand[1]), 0.045, 4),
            ],
        }
    }

    /// How far point `i` of the tail at `p`, `r` thick, has to go to be out of the body.
    fn push(&self, i: usize, p: Vec3, r: f32) -> Vec3 {
        let mut q = p;
        for (a, b, thick, first) in &self.parts {
            if i < *first {
                continue;
            }
            let ab = *b - *a;
            let k = ((q - *a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
            let c = *a + ab * k;
            let d = q - c;
            let want = thick + r;
            if d.length_squared() < want * want {
                q = c + d.normalize_or(-Vec3::Y) * want;
            }
        }
        q - p
    }

    /// The whole of `pts` out of the body, the rigid tip as a rod; whether any of it was in.
    fn clear(&self, pts: &mut [Vec3], rig: &TailRig) -> bool {
        let n = pts.len() - 1;
        let mut any = false;
        for i in 1..n {
            let d = self.push(i, pts[i], rig.radius);
            pts[i] += d;
            any |= d != Vec3::ZERO;
        }
        for k in [0.35, 0.7, 1.0] {
            let d = self.push(n, pts[n - 1].lerp(pts[n], k), rig.tip_r);
            if d != Vec3::ZERO {
                pts[n] += d;
                pts[n - 1] += d * (1.0 - k);
                any = true;
            }
        }
        any
    }
}

impl Body {
    /// Each bone in turn, from the root outwards, turned no further than it has to be to pass
    /// the body: whatever a quick turn has left in it is out of it.
    fn pass(&self, pts: &mut [Vec3], rig: &TailRig, floor: bool) {
        let n = pts.len() - 1;
        for i in 1..=n {
            let (from, len) = (pts[i - 1], rig.len[i - 1]);
            let r = if i == n { rig.tip_r } else { rig.radius };
            let mut d = (pts[i] - from).normalize_or(-Vec3::Y);
            for _ in 0..12 {
                let was = d;
                for (a, b, thick, first) in &self.parts {
                    let ab = *b - *a;
                    for k in [0.25, 0.5, 0.75, 1.0] {
                        // (the bone that leads up to the first point only has its end there)
                        if i < *first || (i == *first && k < 1.0) {
                            continue;
                        }
                        let (l, want) = (len * k, thick + r);
                        let p = from + d * l;
                        let c = *a + ab * ((p - *a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
                        let (to, far) = ((c - from).normalize_or(Vec3::Y), (c - from).length());
                        // (none of its turns takes it out from so deep: the next bone gets out)
                        if (p - c).length() >= want - 1e-4 || far + l <= want {
                            continue;
                        }
                        // at least so far off the way there
                        let off = ((far * far + l * l - want * want) / (2.0 * far * l)).clamp(-1.0, 1.0).acos();
                        let side = (d - to * d.dot(to)).normalize_or(to.any_orthonormal_vector());
                        d = to * off.cos() + side * off.sin();
                    }
                }
                pts[i] = from + d * len;
                if floor {
                    let low = floor_at(rig, i, pts);
                    if pts[i].z < low {
                        let up = ((low - from.z) / len).clamp(-1.0, 1.0);
                        d = Vec3::new(d.x, d.y, 0.0).normalize_or(-Vec3::Y) * (1.0 - up * up).sqrt() + Vec3::Z * up;
                        pts[i] = from + d * len;
                    }
                }
                if d.dot(was) > 0.999_999 {
                    break;
                }
            }
            // (what comes after goes along with it)
            for j in i + 1..=n {
                let d = (pts[j] - pts[j - 1]).normalize_or(d);
                pts[j] = pts[j - 1] + d * rig.len[j - 1];
            }
        }
    }
}

impl Body {
    /// The room the tail is to keep to each part, which `parts` have in their thickness.
    const SPARE: [f32; 8] = [0.015, 0.020, 0.012, 0.012, 0.008, 0.008, 0.005, 0.005];

    /// How deep the tail is in the body itself (m), measured where `pass` measures it.
    fn depth(&self, pts: &[Vec3], rig: &TailRig) -> f32 {
        let n = pts.len() - 1;
        let mut deepest = 0.0f32;
        for i in 1..=n {
            let r = if i == n { rig.tip_r } else { rig.radius };
            for ((a, b, thick, first), spare) in self.parts.iter().zip(Self::SPARE) {
                let ab = *b - *a;
                for k in [0.25, 0.5, 0.75, 1.0] {
                    if i < *first || (i == *first && k < 1.0) {
                        continue;
                    }
                    let p = pts[i - 1].lerp(pts[i], k);
                    let c = *a + ab * ((p - *a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
                    deepest = deepest.max(thick - spare + r - (p - c).length());
                }
            }
        }
        deepest
    }
}

/// How high over the floor point `i` of `n` stays: the needle may touch it, the syringe lies
/// on its barrel.
fn floor_at(rig: &TailRig, i: usize, pts: &[Vec3]) -> f32 {
    let n = pts.len() - 1;
    if i + 1 < n {
        return rig.radius;
    }
    if i < n {
        return rig.tip_r;
    }
    let d = (pts[n] - pts[n - 1]).normalize_or(-Vec3::Y);
    0.004 + rig.tip_r * (1.0 - d.z * d.z).max(0.0).sqrt()
}

/// The bones their own lengths again, from the root outwards, none under the floor.
fn relength(pts: &mut [Vec3], rig: &TailRig, floor: bool) {
    for i in 1..pts.len() {
        let len = rig.len[i - 1];
        let d = (pts[i] - pts[i - 1]).normalize_or(-Vec3::Y);
        pts[i] = pts[i - 1] + d * len;
        if floor {
            let low = floor_at(rig, i, pts);
            if pts[i].z < low {
                // (on along the floor, as far as the bone is long)
                let dz = (low - pts[i - 1].z).clamp(-len, len);
                let flat = Vec3::new(d.x, d.y, 0.0).normalize_or(-Vec3::Y);
                pts[i] = pts[i - 1] + flat * (len * len - dz * dz).max(0.0).sqrt() + Vec3::Z * dz;
            }
        }
    }
}

/// The cable's points (not the root nor the syringe) each a little towards its neighbours.
fn smooth(pts: &mut [Vec3]) {
    let n = pts.len() - 1;
    let was = pts.to_vec();
    for i in 1..n - 1 {
        pts[i] = was[i].lerp((was[i - 1] + was[i + 1]) * 0.5, 0.6);
    }
}

/// What is said at the nodes, smoothly between them at `u`.
fn along(at: &[Vec3; NODES], u: f32) -> Vec3 {
    let x = u.clamp(0.0, 1.0) * (NODES - 1) as f32;
    let i = (x as usize).min(NODES - 2);
    let (a, b) = (at[i], at[i + 1]);
    let (before, after) = (at[i.saturating_sub(1)], at[(i + 2).min(NODES - 1)]);
    let (f, m0, m1) = (x - i as f32, (b - before) * 0.5, (after - a) * 0.5);
    let (f2, f3) = (f * f, f * f * f);
    a * (2.0 * f3 - 3.0 * f2 + 1.0) + m0 * (f3 - 2.0 * f2 + f) + b * (3.0 * f2 - 2.0 * f3) + m1 * (f3 - f2)
}

fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

/// Softly from 0 to 1, without a jolt at either end.
fn soft(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * x * (x * (6.0 * x - 15.0) + 10.0)
}

/// Down and back up once, lowest (1) after `peak` seconds.
fn dip(t: f32, peak: f32) -> f32 {
    if t > 0.0 { (t / peak) * (1.0 - t / peak).exp() } else { 0.0 }
}

/// The lift of a tip that taps the floor, `t` in seconds (0 on the floor … 1 up): raised
/// without hurry, dropped, once to three times; then it lies there a while, never as long.
fn tapping(t: f32) -> f32 {
    const EVERY: f32 = 6.5;
    const ONE: f32 = 0.62;
    let k = (t / EVERY).floor();
    let some = |n: u32| 0.5 + 0.5 * wander(k, n);
    let x = (t - k * EVERY - 2.2 * some(41)) / ONE;
    if x < 0.0 || x >= 1.0 + (2.0 * some(42)).round() {
        return 0.0;
    }
    let x = x.fract();
    if x < 0.60 { smoothstep(0.0, 0.60, x) } else { (1.0 - ((x - 0.60) / 0.26).min(1.0).powi(2)).max(0.0) }
}

impl Tail {
    pub fn new(seed: u32) -> Tail {
        let mut t = Tail {
            rng: seed.wrapping_mul(0x9E37_79B9) | 1,
            base: Quat::IDENTITY,
            next_flick: 11.0,
            flick_t: -1.0,
            flick_len: 1.4,
            step_t: 9.0,
            slam_t: 9.0,
            side_dur: 4.0,
            side_rest: 5.0,
            ..Default::default()
        };
        t.side = if t.rand() < 0.5 { -1.0 } else { 1.0 };
        (t.side_from, t.side_to) = (t.side, t.side);
        t
    }

    /// A tail that starts coiled (a figure made seated: the driver at the wheel).
    pub fn seated(seed: u32) -> Tail {
        Tail { sit: 1.0, ..Tail::new(seed) }
    }

    fn rand(&mut self) -> f32 {
        let mut x = self.rng.max(1);
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }

    /// How much the figure sits (0 … 1, eased).
    pub fn sitting(&self) -> f32 {
        self.sit
    }

    fn way(&self, w: Way) -> f32 {
        self.ways[w as usize]
    }

    /// What the body does and how it feels, taken on at the tail's own pace.
    fn take_on(&mut self, input: &TailInput, dt: f32) {
        let cue = &input.cue;
        let to = if input.sit { 1.0 } else { 0.0 };
        self.sit = approach(self.sit, to, dt / if input.sit { 0.9 } else { 0.6 });
        let air = !input.sit && cue.act == Act::Air;
        let ease = |x: &mut f32, to: f32, up: f32, down: f32| *x += (to - *x) * ease_k(dt, if to > *x { up } else { down });
        let on_foot = !input.sit && !air;
        let speed = input.speed;
        // (standing already, it is on its way still for half a second)
        ease(&mut self.walk, if on_foot { smoothstep(0.15, 0.95, speed) } else { 0.0 }, 0.26, 0.42);
        ease(&mut self.run, if on_foot { run_factor(speed) } else { 0.0 }, 0.26, 0.36);
        ease(&mut self.air, if air { 1.0 } else { 0.0 }, 0.06, 0.12);
        // (off the ground it draws itself in, then stretches out)
        ease(&mut self.tuck, if air && cue.act_t < 0.24 && cue.rise > 0.0 { 1.0 } else { 0.0 }, 0.05, 0.13);
        ease(&mut self.kneel, if cue.act == Act::Kneel { 1.0 } else { 0.0 }, 0.25, 0.25);
        let way = way_of(cue.gesture).filter(|_| on_foot && cue.gesture_w > 0.05);
        for (k, (w, on)) in self.ways.iter_mut().zip(&mut self.called).enumerate() {
            let to = if way.is_some_and(|w| w as usize == k) { smoothstep(0.0, 0.8, cue.gesture_w) } else { 0.0 };
            ease(on, to, 0.36, 0.42);
            let to = *on;
            ease(w, to, 0.36, 0.42);
        }
        if cue.gesture != self.gesture {
            self.gesture = cue.gesture;
            match cue.gesture {
                // off with you
                Gesture::Wave => self.next_flick = self.time + 0.25,
                Gesture::HairFlick => (self.side_rest, self.side_t) = (0.0, self.side_dur),
                _ => {}
            }
        }
        // --- the mood, taken on in its own time: about a second, down slower
        let (m, on) = (&mut self.mood, &mut self.felt);
        for (x, on, to, up, down) in [
            (&mut m.wag, &mut on.wag, input.mood.wag, 0.32, 0.45),
            (&mut m.sting, &mut on.sting, input.mood.sting, 0.30, 0.50),
            (&mut m.droop, &mut on.droop, input.mood.droop, 0.50, 0.50),
            (&mut m.hook, &mut on.hook, input.mood.hook, 0.40, 0.50),
            (&mut m.tap, &mut on.tap, input.mood.tap, 0.50, 0.40),
            (&mut m.jolt, &mut on.jolt, input.mood.jolt, 0.07, 0.16),
        ] {
            ease(on, to.clamp(0.0, 1.0), up, down);
            let to = *on;
            ease(x, to, up, down);
        }
        // --- the steps, and coming down
        self.step_t += dt;
        self.slam_t += dt;
        if cue.footfall > self.was_footfall + 0.3 {
            self.step_t = 0.0;
        }
        if cue.impact > self.was_impact + 0.12 {
            self.slam_t = 0.0;
            self.slam = cue.impact;
        }
        (self.was_footfall, self.was_impact) = (cue.footfall, cue.impact);
        // --- where the syringe points
        let (to, w) = input.aim.map_or((self.aim, 0.0), |(d, w)| (d.normalize_or(Vec3::Y), w.clamp(0.0, 1.0)));
        if self.aim_w < 0.02 {
            self.aim = to;
        }
        self.aim = (self.aim + (to - self.aim) * ease_k(dt, 0.07)).normalize_or(Vec3::Y);
        ease(&mut self.aim_w, w, 0.45, 0.45);
        // --- from side to side, on its own: a few seconds on the way, then a long rest
        self.side_t += dt;
        // (a raised sting stays over its shoulder: on the other side of it is the head)
        let roused = self.mood.sting.max(self.ways[Way::Aim as usize]) > 0.25;
        let kept = (0..2)
            .find(|&k| cue.hands[k] == HandShape::Hip)
            .filter(|_| way == Some(Way::Keep))
            .map(|k| SIDE[k])
            .or(roused.then(|| {
                // (the one it is over; from the middle, the one it is on the way to)
                let s = if self.side.abs() > 0.2 { self.side } else { self.side_to };
                if s < 0.0 { -1.0 } else { 1.0 }
            }));
        let calm = 1.0 + 0.7 * self.mood.droop - 0.3 * self.mood.sting;
        if self.side_t >= self.side_dur + self.side_rest || kept.is_some_and(|k| k * self.side_to < 0.6) {
            let (a, b, c) = (self.rand(), self.rand(), self.rand());
            // (not always all the way, and not always to the other side)
            let to = -self.side_to.signum() * if a < 0.85 { 0.75 + 0.25 * b } else { 0.15 * b };
            self.side_to = kept.map_or(to, |k| k * (0.72 + 0.28 * b));
            self.side_from = self.side;
            self.side_t = 0.0;
            // (called over to a side it does not dawdle)
            self.side_dur = (3.6 + 1.4 * c) * calm * if kept.is_some() { 0.8 } else { 1.0 };
            self.side_rest = (8.0 + 14.0 * self.rand()) * calm;
        }
        self.side = mix(self.side_from, self.side_to, soft(self.side_t / self.side_dur));
        self.swayed += (input.sway - self.swayed) * ease_k(dt, 0.12);
    }

    /// What comes by itself, seldom: the end goes aside once and hangs back again.
    fn by_itself(&mut self, dt: f32) -> f32 {
        if self.flick_t < 0.0 && self.time >= self.next_flick {
            self.flick_t = 0.0;
            self.flick_dir = if self.rand() < 0.5 { -1.0 } else { 1.0 };
            self.flick_len = 1.3 + 0.5 * self.rand();
            self.next_flick = self.time + (13.0 + 22.0 * self.rand()) * (1.0 - 0.5 * self.mood.sting);
        }
        let mut flick = 0.0;
        if self.flick_t >= 0.0 {
            self.flick_t += dt;
            let k = self.flick_t / self.flick_len;
            if k >= 1.0 {
                self.flick_t = -1.0;
            } else {
                flick = (k * PI).sin().powi(2) * self.flick_dir;
            }
        }
        flick
    }

    /// The curve it is drawn to at `u` of its length (0 the root … 1 the tip): pitch (0 level
    /// behind, 90 up, past it forwards), yaw (right positive) and how far it leans to the right
    /// where it stands up, in degrees.
    fn shape(&self, u: f32, last: bool, rise: f32) -> [f32; 3] {
        let m = &self.mood;
        let t = self.time;
        let s = |a: f32, b: f32| smoothstep(a, b, u);
        let tip = |deg: f32| if last { deg } else { 0.0 };
        let side = self.side * (1.0 - 0.6 * self.way(Way::Swish));
        let far = side.abs();
        let blend = |a: [f32; 3], b: [f32; 3], k: f32| [mix(a[0], b[0], k), mix(a[1], b[1], k), mix(a[2], b[2], k)];
        // --- standing: out of the small of the back, a little down and round to a side, up beside
        // the body - behind the back on its way to the other side - and over in one wide even
        // bow, from which the syringe hangs like a lamp, about as high as the head or the
        // shoulders (hooked, the bow is tighter and the needle comes back in under it)
        let low = 1.0 - 0.55 * m.droop;
        // (how far round the bow it is at `u`, evenly bent from `from` on)
        let round = |from: f32| {
            let x = ((u - from) / (0.98 - from)).clamp(0.0, 1.0);
            0.6 * x + 0.4 * x * x * (3.0 - 2.0 * x)
        };
        let bow = round(mix(0.40, 0.30, m.hook));
        let easy = [
            -26.0 + 114.0 * low * s(0.0, 0.26) - (166.0 * low + 58.0 * m.hook) * bow - tip(6.0),
            side * (26.0 + 40.0 * s(0.0, 0.30) + 18.0 * s(0.55, 0.9)),
            side * mix(17.0, 9.0, far) * s(0.1, 0.4),
        ];
        // roused, a scorpion's: up over the shoulder, the needle forward beside the head
        let sting = [
            -20.0 + 108.0 * s(0.02, 0.36) + 82.0 * s(0.70, 1.0) + tip(16.0),
            side * 44.0 * (1.0 - s(0.1, 0.6)),
            side * (25.0 - 10.0 * s(0.62, 1.0)),
        ];
        // tired: hanging, the end and the syringe along the floor
        let droop = [-68.0 + 66.0 * s(0.42, 0.80), side * 30.0 * s(0.1, 0.8), 0.0];
        let mut c = blend(easy, droop, smoothstep(0.45, 0.85, m.droop).max(m.tap));
        // crossed arms: a low bow behind, free to swish, the syringe hanging from it all the same
        c = blend(c, [-28.0 + 88.0 * s(0.0, 0.30) - 138.0 * round(0.34), 14.0 * side, 0.0], self.way(Way::Swish));
        c = blend(c, sting, smoothstep(0.1, 0.75, m.sting).max(self.way(Way::Aim)));
        // --- on the move: up out of the small of the back and falling behind the figure
        // in a bow, the syringe hanging from its end
        let walk = [
            18.0 + 34.0 * s(0.04, 0.30) - 58.0 * s(0.38, 0.72) - 44.0 * s(0.74, 1.0) - tip(8.0),
            side * (18.0 + 14.0 * s(0.0, 0.6)),
            0.0,
        ];
        c = blend(c, walk, self.walk * (1.0 - 0.5 * m.sting));
        // running it is stretched out behind, the syringe drawing its end down a little
        c = blend(c, [10.0 + 12.0 * s(0.05, 0.4) - 32.0 * s(0.50, 1.0), 0.0, 0.0], self.run);
        // on a knee it lies low, its end up and awake
        c = blend(c, [24.0 - 40.0 * s(0.0, 0.35) + 74.0 * s(0.50, 0.85) - 40.0 * s(0.88, 1.0), -34.0 * s(0.0, 0.3) + 60.0 * s(0.5, 1.0), 0.0], self.kneel * (1.0 - self.walk));
        // in the air: drawn in under it, then streaming after the way it goes
        let stream = (12.0 - 11.0 * rise).clamp(-38.0, 52.0) * (0.55 + 0.45 * u);
        c = blend(c, [stream, 6.0 * side, 0.0], self.air);
        c = blend(c, [-64.0 + 190.0 * s(0.22, 0.92) + tip(14.0), 6.0 * side, 0.0], self.tuck * self.air);
        // --- it does not hang there like a rod: it drifts, too slowly to see it go
        let still = (1.0 - self.walk).max(0.0) * (1.0 - self.air);
        let live = (0.3 + 0.7 * still) * (1.0 - 0.5 * self.way(Way::Aim));
        c[0] += live * 2.4 * u * wander(t * 0.11 - 0.5 * u, 6);
        let across = 3.2 * u.powf(0.7) * wander(t * 0.09 - 0.4 * u, 7);
        c[1] += live * across;
        c[2] += 0.6 * live * across;
        c
    }

    /// The strokes quicker than the chain's springs, laid over it: pitch and yaw at `u`.
    fn strokes(&self, u: f32, wag: f32, flick: f32, input: &TailInput) -> (f32, f32) {
        let t = self.time;
        let m = &self.mood;
        let (mut pitch, mut yaw) = (0.0, 0.0);
        // the gait: the hips go over the leg that stands (left in the first half of the
        // cycle), the tail to the other side, its end a little after its root; and it gives
        // a little with every step
        let gait = self.walk * (1.0 - self.air);
        if gait > 0.001 {
            let ph = input.cue.phase;
            yaw += gait * mix(12.0, 7.0, self.run) * u.powf(0.7) * (TAU * ph - 0.9 * u).sin();
            pitch -= gait * mix(2.5, 5.0, self.run) * u.powf(0.7) * (2.0 * TAU * ph - 1.4 * u).sin();
        }
        // (a step out of the gait, too)
        pitch -= (1.0 - gait) * 2.0 * u * dip(self.step_t - 0.08 * u, 0.14);
        // coming down it sags and rises again
        pitch -= self.slam * 24.0 * u.powf(0.6) * dip(self.slam_t - 0.06 * u, 0.17);
        // a wag, slow and heavy, the end after the root, now more and now less
        let stroke = wag * (0.72 + 0.28 * wander(t * 0.33, 12));
        yaw += stroke * 25.0 * u.powf(0.8) * (self.wag_phase - 1.5 * u).sin();
        pitch += stroke * 2.0 * u * (2.0 * self.wag_phase - 1.0 * u).sin();
        yaw += 13.0 * (1.0 - 0.75 * self.way(Way::Swish)) * flick * u.powi(2);
        // a sting in the air is not quite still: it feels its way
        yaw += m.sting * 3.0 * smoothstep(0.45, 1.0, u) * wander(t * 0.45 - 0.6 * u, 8);
        // startled: one heave runs through it
        pitch += m.jolt * 20.0 * u.powf(0.8);
        // the bored tip: tap, and tap again
        pitch += m.tap * (1.0 - gait) * 17.0 * smoothstep(0.74, 1.0, u) * tapping(t);
        // the swish of a cat that has had enough: over, a rest, back
        let swish = self.way(Way::Swish) * (1.0 - 0.7 * m.sting);
        let x = TAU * 0.21 * t + 1.3 * wander(t * 0.17, 13) - 1.0 * u;
        yaw += swish * 17.0 * (0.75 + 0.25 * wander(t * 0.23, 14)) * u.powf(0.8) * (1.5 * x.sin()).tanh();
        (pitch, yaw)
    }

    /// Pose the tail's bones over the figure's (`bones`: the body is read, the tail's slots
    /// written).
    pub fn pose(&mut self, rig: &TailRig, bones: &mut [Affine3A; SLOTS], input: &TailInput) {
        let n = rig.len.len();
        let dt = input.dt.clamp(0.0, 0.1);
        let hipx = bones[HIP];
        if !hipx.is_finite() {
            return;
        }
        self.time += dt;
        let t = self.time;
        let rot = hipx.matrix3;
        let root = hipx.transform_point3(rig.joints[0]);
        let cable = rig.cable().max(1e-3);
        self.take_on(input, dt);
        let sit = smoothstep(0.0, 1.0, self.sit);
        let mood = self.mood;
        let flick = self.by_itself(dt);
        self.wag_phase = (self.wag_phase + dt * TAU * (0.72 + 0.14 * wander(t * 0.4, 2))) % TAU;
        let wag = mood.wag * (1.0 - 0.6 * self.walk.min(1.0)) * (1.0 - self.air);

        // --- the frame it is laid out in: the hips', without their swinging in the gait
        let jump = input.moved.length() > 0.6;
        // (by the keys the figure is turned about within a few frames: what of it is quicker
        // than two turns a second the tail does not feel, so far it goes with the figure)
        // (it is the hips that carry it round, and they come after where the figure is turned to;
        // their swing in its steps is no turn)
        let x = bones[HIP].transform_vector3(Vec3::X);
        let yaw = x.y.atan2(x.x);
        let on = if self.hung { (yaw - self.yaw + PI).rem_euclid(TAU) - PI } else { 0.0 };
        self.yaw = yaw;
        let on = on - on.clamp(-4.0 * dt, 4.0 * dt);
        let hips = (input.turned - on).clamp(-QUICKEST_TURN * dt, QUICKEST_TURN * dt);
        let turned = hips + on;
        let hip_q = Quat::from_mat3a(&rot).normalize();
        let back = Quat::from_rotation_z(turned);
        if jump || !self.hung {
            self.base = hip_q;
        } else {
            self.base = (back * self.base).slerp(hip_q, ease_k(dt, 0.05 + 0.27 * self.walk)).normalize();
        }
        // --- the curve, and the same with the quick strokes over it
        let at_u = |i: usize, s: f32| ((s + 0.5 * rig.len[i]) / cable).min(1.0);
        let frame = |u: f32| hip_q.slerp(self.base, smoothstep(0.0, 0.18, u));
        let dir = |q: Quat, [pitch, yaw, lean]: [f32; 3]| -> Vec3 {
            let (pr, yr) = (pitch.to_radians(), yaw.to_radians());
            // (where the tail stands up a turn about the upright moves nothing: there it leans)
            q * (Quat::from_rotation_y(lean.to_radians() * pr.sin().max(0.0)) * Vec3::new(yr.sin() * pr.cos().max(0.0), -yr.cos() * pr.cos(), pr.sin()))
        };
        let aim_w = smoothstep(0.0, 1.0, self.aim_w) * (1.0 - self.air) * (1.0 - 0.8 * self.walk);
        let mut free = Vec::with_capacity(n);
        let mut over = Vec::with_capacity(n);
        let mut s = 0.0;
        let curve = |u: f32, last: bool| {
            let q = frame(u);
            let c = self.shape(u, last, input.cue.rise);
            let mut d = dir(q, c);
            let k = aim_w * smoothstep(0.50, 0.92, u);
            if k > 0.001 {
                d = Quat::IDENTITY.slerp(Quat::from_rotation_arc(d, self.aim), k) * d;
            }
            (q, c, d.normalize_or(-Vec3::Y))
        };
        for i in 0..n {
            let u = at_u(i, s);
            let (q, c, d) = curve(u, i + 1 == n);
            let (dp, dy) = self.strokes(u, wag, flick, input);
            over.push(Quat::from_rotation_arc(dir(q, c), dir(q, [c[0] + dp, c[1] + dy, c[2] + dy])));
            free.push((u, d));
            s += rig.len[i];
        }
        let now: [Vec3; NODES] = std::array::from_fn(|k| curve(k as f32 / (NODES - 1) as f32, k + 1 == NODES).2);
        let body = Body::of(rig, bones);
        // --- the coil on the lap
        let coil: Option<Vec<Vec3>> = (sit > 0.001).then(|| {
            let inv = hipx.inverse();
            let knee = [0, 1].map(|k| inv.transform_point3(bones[THIGH[k]].transform_point3(rig.knee[k])));
            // (standing up or sitting down the thighs are not yet level: the coil is laid
            // on thighs held out forwards, where they will be)
            let knee = [0, 1].map(|k| {
                let h = Vec3::new(SIDE[k] * rig.hip_x, rig.pelvis.y, rig.pelvis.z);
                let d = knee[k] - h;
                let len = d.length().max(0.05);
                let level = Vec3::new(d.x, d.y.max(0.0), 0.0).normalize_or(Vec3::Y);
                let dir = d / len;
                // no steeper than 25 degrees either way
                let dz = dir.z.clamp(-0.42, 0.42);
                let flat = (1.0 - dz * dz).sqrt();
                h + (level * flat + Vec3::Z * dz) * len
            });
            rig.coil(knee).into_iter().map(|p| hipx.transform_point3(p)).collect()
        });
        // --- how it swings about that curve
        if !self.hung || jump || sit > 0.999 {
            (self.way, self.curve_was, self.turn) = (now, now, [Vec3::ZERO; NODES]);
            (self.ride, self.spin, self.hung) = (Vec3::ZERO, 0.0, true);
        }
        let floor = input.floor && sit < 0.5;
        // (put somewhere else it has not been flung there)
        if dt > 1e-6 && !jump {
            self.swing(&now, input.moved, turned, hips, dt);
        }
        self.curve_was = now;
        // --- what is drawn: the curve bent as its nodes are, with the quick strokes over it,
        // the coil, or on the way between them
        let bent: [Vec3; NODES] = std::array::from_fn(|k| Quat::from_rotation_arc(now[k], self.way[k]).to_scaled_axis());
        let mut pts = Vec::with_capacity(n + 1);
        pts.push(root);
        for (i, (u, d)) in free.iter().enumerate() {
            pts.push(pts[i] + over[i] * (Quat::from_scaled_axis(along(&bent, *u)) * *d) * rig.len[i]);
        }
        if sit < 0.5 {
            relength(&mut pts, rig, floor);
            let through = pts.clone();
            for round in 0..8 {
                if !body.clear(&mut pts, rig) {
                    break;
                }
                // (it bends round what it lies against, it has no corners)
                if round < 3 {
                    smooth(&mut pts);
                }
                relength(&mut pts, rig, floor);
            }
            // (from one side of an arm to the other it goes round, it does not jump)
            if self.shove.len() != n + 1 || jump {
                self.shove = pts.iter().zip(&through).map(|(p, q)| *p - *q).collect();
            } else {
                for ((p, q), was) in pts.iter_mut().zip(&through).zip(&mut self.shove) {
                    let to = *p - *q;
                    // (pushed on the same way it follows at once)
                    let quick = if to.dot(*was) >= 0.0 { 14.0 } else { 4.0 };
                    *was += (to - *was).clamp_length_max(quick * dt);
                    *p = *q + *was;
                }
                relength(&mut pts, rig, floor);
            }
            body.pass(&mut pts, rig, floor);
            // (turned about in a frame or two it may find no way out of the body, or for that one
            // frame the way round its other side: it then goes round with the hips as it last hung)
            let hips = bones[HIP];
            let mut deep = body.depth(&pts, rig);
            if self.kept.len() == n + 1 && !jump {
                let mut held: Vec<Vec3> = self.kept.iter().map(|p| hips.transform_point3(*p)).collect();
                let leapt = pts.iter().zip(&held).any(|(p, k)| (*p - *k).length() > (38.0 * dt).max(0.10));
                if deep > 0.004 || leapt {
                    held[0] = root;
                    relength(&mut held, rig, floor);
                    body.pass(&mut held, rig, floor);
                    let d = body.depth(&held, rig);
                    if d < deep || d <= 0.004 {
                        (pts, deep) = (held, d);
                    }
                }
            }
            if deep <= 0.004 {
                let back = hips.inverse();
                self.kept.clear();
                self.kept.extend(pts.iter().map(|p| back.transform_point3(*p)));
            }
        }
        if let Some(coil) = &coil {
            for i in 0..=n {
                pts[i] = pts[i].lerp(coil[i.min(coil.len() - 1)], sit);
            }
            self.on_the_lap(&mut pts, rot, sit, wag, flick);
            // between the two the bones keep their lengths as well
            pts[0] = root;
            relength(&mut pts, rig, false);
        }
        // --- the bones: each turned from the one before by the shortest way (no twist)
        let rest_dir = |i: usize| -> Vec3 {
            if i + 1 < n {
                (rig.joints[i + 1] - rig.joints[i]).normalize_or(-Vec3::Y)
            } else {
                (rig.joints[n - 1] - rig.joints[n - 2]).normalize_or(-Vec3::Y)
            }
        };
        let mut q = hip_q;
        for i in 0..n {
            // (the rest chain may bend: the bone's own rest direction, as turned so far)
            let had = q * rest_dir(i);
            let d = (pts[i + 1] - pts[i]).normalize_or(had);
            q = (Quat::from_rotation_arc(had, d) * q).normalize();
            let xf = joint_xf(rig.joints[i], pts[i], Mat3A::from_quat(q));
            if xf.is_finite() {
                bones[TAIL0 + i] = xf;
            }
        }
    }

    /// Move the nodes on by `dt` about the curve `now`: in steps short enough for their springs,
    /// the figure's own way and turn spread over them, so that it swings the same at any frame
    /// rate.
    fn swing(&mut self, now: &[Vec3; NODES], moved: Vec3, turned: f32, hips: f32, dt: f32) {
        let steps = (dt * 240.0 - 0.01).ceil().max(1.0) as usize;
        let h = dt / steps as f32;
        let (going, turning, hips) = (moved / dt, turned / dt, hips / dt);
        let back = Quat::from_rotation_z(turning * h);
        // (a raised sting is held, it does not dangle)
        let taut = self.way(Way::Aim).max(smoothstep(0.1, 0.6, self.mood.sting)) * (1.0 - self.air);
        for k in 0..steps {
            let f = (k + 1) as f32 / steps as f32;
            // what the figure gained of speed, which the tail did not
            self.ride = back * self.ride;
            let gained = (going - self.ride) * ease_k(h, 0.05);
            self.ride += gained;
            self.spin += (hips - self.spin) * ease_k(h, 0.05);
            // (spun round quickly it goes along with the figure, or it would wind about it)
            let along = 0.70 + 0.22 * smoothstep(3.0, 9.0, self.spin.abs());
            let carried = Vec3::new(0.0, 0.0, -along * self.spin);
            let mut bent = Quat::IDENTITY;
            for i in 0..NODES {
                // (it stays as it was in the world while the figure turns)
                let d = back * self.way[i];
                let mut w = back * self.turn[i];
                let at = self.curve_was[i].lerp(now[i], f).normalize_or(now[i]);
                // drawn to its place on the curve as the part before it is bent: a jerk at
                // the root runs out to the tip as in a whip
                let to = Quat::IDENTITY.slerp(bent, 0.55) * at;
                let (o, z) = (SPRING[i] * (1.0 + 0.25 * taut), mix(DAMPING[i], 0.85, taut));
                w += Quat::from_rotation_arc(d, to).to_scaled_axis() * (o * o * h);
                w -= d.cross(gained) * 1.15;
                w = carried + (w - carried) * (-2.0 * z * o * h).exp();
                // (no twist, and never faster than a whip)
                w = (w - d * w.dot(d)).clamp_length_max(16.0);
                let mut d = (Quat::from_scaled_axis(w * h) * d).normalize_or(at);
                // (nor bent right back on itself)
                let off = Quat::from_rotation_arc(at, d).to_scaled_axis();
                let far = off.length() - 1.9;
                if far > 0.0 {
                    // (drawn after it, not thrown there: the curve may be quicker than it)
                    d = (Quat::from_scaled_axis(-off.normalize() * (far * ease_k(h, 0.05)).min(11.0 * h)) * d).normalize_or(at);
                    w *= (-6.0 * h).exp();
                }
                // (hanging, its end swings behind the figure and beside it, never forwards past
                // the arms: there it is stopped, softly)
                let ahead = (d.y - 0.12).max(0.0) * (1.0 - taut) * smoothstep(0.10, 0.45, -d.z) * if i >= 2 { 1.0 } else { 0.0 };
                if ahead > 0.0 {
                    d = Vec3::new(d.x, d.y - ahead * ease_k(h, 0.02), d.z).normalize_or(at);
                    let into = Vec3::X * d.z - Vec3::Z * d.x;
                    // (`into`: the turn that takes it back)
                    w += into.normalize_or_zero() * ahead * 260.0 * h;
                    w *= (-9.0 * h).exp();
                }
                bent = Quat::from_rotation_arc(at, d);
                (self.way[i], self.turn[i]) = (d, w);
            }
        }
    }

    /// Coiled on the lap it is not dead: the coil gives a little, and its end is lifted off the
    /// lap and looks about without hurry - higher when it is roused, flat when it is tired -
    /// and swings with the bus.
    fn on_the_lap(&self, pts: &mut [Vec3], rot: Mat3A, sit: f32, wag: f32, flick: f32) {
        let n = pts.len() - 1;
        let (t, mood) = (self.time, &self.mood);
        let up = Vec3::from(rot * Vec3A::Z);
        let side = Vec3::from(rot * Vec3A::X);
        for (i, p) in pts.iter_mut().enumerate().skip(4) {
            let u = i as f32 / n as f32;
            *p += up * (0.0025 * sit * (1.0 + wander(t * 0.25 - 1.4 * u, 11)));
        }
        let lifted = 5.min(n - 1);
        let lift = (7.0 + 9.0 * mood.sting + 6.0 * mood.hook + 4.0 * mood.wag - 5.0 * mood.droop).max(1.0);
        let gz = (self.swayed.x * 1.3).clamp(-9.0, 9.0);
        for j in 0..lifted {
            // the joint `k` turns what comes after it
            let k = n - lifted + j;
            let w = (j + 1) as f32 / lifted as f32;
            let turn = 3.0 * wander(t * 0.17 - 0.25 * w, 9) * (1.0 - 0.6 * mood.droop)
                + 3.0 * flick * w
                + wag * 4.0 * (self.wag_phase - 1.3 * w).sin()
                - gz * 0.35 * w;
            let nod = lift + 1.8 * wander(t * 0.14 - 0.3 * w, 10) + 5.0 * mood.jolt;
            let dir = (pts[k + 1] - pts[k]).normalize_or(Vec3::Y);
            let hinge = dir.cross(up).normalize_or(side);
            let q = Quat::from_axis_angle(up, (turn * sit).to_radians()) * Quat::from_axis_angle(hinge, (nod * sit).to_radians());
            let pivot = pts[k];
            for p in &mut pts[k + 1..] {
                *p = pivot + q * (*p - pivot);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rig() -> TailRig {
        let n = 11;
        let joints: Vec<Vec3> = (0..n).map(|i| Vec3::new(0.0, -0.046 - 0.104 * i as f32, 0.912)).collect();
        let mut len = vec![0.104; n - 1];
        len.push(0.458);
        TailRig {
            joints,
            len,
            radius: 0.0135,
            tip_r: 0.026,
            foot: [Vec3::new(-0.076, 0.0, 0.0), Vec3::new(0.076, 0.0, 0.0)],
            elbow: [Vec3::new(-0.342, 0.0, 1.163), Vec3::new(0.342, 0.0, 1.163)],
            hand: [Vec3::new(-0.70, 0.0, 1.163), Vec3::new(0.70, 0.0, 1.163)],
            pelvis: Vec3::new(0.0, -0.008, 0.843),
            hip_x: 0.076,
            knee: [Vec3::new(-0.076, -0.009, 0.583), Vec3::new(0.076, -0.009, 0.583)],
            half_w: 0.14,
            front: 0.12,
            back: -0.105,
            thigh_r: 0.057,
            thigh_r1: 0.057,
            neck: Vec3::new(0.0, 0.0, 1.25),
            head_r: 0.18,
        }
    }

    #[test]
    fn the_coil_keeps_the_bones_lengths_and_lies_on_the_lap() {
        let r = rig();
        let knee = [Vec3::new(-0.076, 0.252, 0.843), Vec3::new(0.076, 0.252, 0.843)];
        let c = r.coil(knee);
        assert_eq!(c.len(), r.len.len() + 1);
        for (i, p) in c.iter().enumerate() {
            eprintln!("{i:2} {:+.3} {:+.3} {:+.3}", p.x, p.y, p.z);
        }
        // the sampled chain is close to the bones' lengths (chords of a curve are shorter)
        for i in 0..r.len.len() - 1 {
            let d = (c[i + 1] - c[i]).length();
            assert!(d > r.len[i] * 0.7 && d <= r.len[i] * 1.001, "bone {i}: {d}");
        }
        // nothing under the thighs' tops in front of the hips, nothing far off the lap
        for p in &c[4..] {
            assert!(p.z > 0.843 + 0.05, "{p}");
            assert!(p.x.abs() < 0.30 && p.y < 0.60, "{p}");
        }
    }

    #[test]
    fn a_standing_tail_settles_and_stays_finite() {
        let r = rig();
        let mut t = Tail::new(7);
        let mut bones = [Affine3A::IDENTITY; SLOTS];
        for k in 0..600 {
            let input = TailInput { dt: 1.0 / 60.0, sit: k > 300, moved: Vec3::new(0.0, 0.02, 0.0), turned: 0.01, speed: 1.2, floor: true, ..Default::default() };
            t.pose(&r, &mut bones, &input);
            assert!(bones.iter().all(|b| b.is_finite()));
        }
        assert!(t.sitting() > 0.99);
        // seated: the tip's joint lies on the lap, not behind the figure
        let tip = bones[TAIL0 + 10].transform_point3(r.joints[10]);
        assert!(tip.y > 0.0, "{tip}");
    }

    /// How far the cable's end goes from side to side over `secs` of standing still.
    fn sway(mood: TailMood, secs: f32) -> f32 {
        let mut o = Outing { quiet: true, ..Outing::new(7) };
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for k in 0..(secs * 60.0) as usize {
            o.step(1.0 / 60.0, 0.0, 0.0, 0.0, mood);
            assert!(o.bones.iter().all(|b| b.is_finite()));
            if k > 120 {
                let x = o.points()[10].x;
                lo = lo.min(x);
                hi = hi.max(x);
            }
        }
        hi - lo
    }

    #[test]
    fn a_standing_tail_all_but_hangs_still_and_wags_when_pleased() {
        let (idle, pleased) = (sway(TailMood::default(), 5.0), sway(TailMood { wag: 1.0, ..Default::default() }, 5.0));
        eprintln!("idle {idle:.3} m, pleased {pleased:.3} m");
        // (it drifts a little, it is no rod)
        assert!(idle > 0.002 && idle < 0.06, "{idle}");
        assert!(pleased > 0.15 && pleased < 0.60, "{pleased}");
    }

    /// Stood about for two minutes it hangs still most of the time; now and then it goes over
    /// to the other side, without hurry, and never after the same while.
    #[test]
    fn it_seldom_goes_over_to_the_other_side_and_slowly() {
        for seed in 1..5 {
            let r = rig();
            let mut t = Tail::new(seed);
            let mut bones = [Affine3A::IDENTITY; SLOTS];
            let (mut was, mut fastest, mut still, mut all) = (Vec3::ZERO, 0.0f32, 0, 0);
            let (mut side, mut over) = (0.0f32, Vec::new());
            for k in 0..60 * 120 {
                t.pose(&r, &mut bones, &TailInput { dt: 1.0 / 60.0, floor: true, ..Default::default() });
                let p = bones[TAIL0 + 10].transform_point3(r.joints[10]);
                if k > 120 {
                    let v = (p - was).length() * 60.0;
                    fastest = fastest.max(v);
                    still += (v < 0.05) as u32;
                    all += 1;
                    if p.x.abs() > 0.15 && p.x.signum() != side {
                        side = p.x.signum();
                        over.push(k as f32 / 60.0);
                    }
                }
                was = p;
            }
            eprintln!("seed {seed}: {fastest:.2} m/s at most, still {:.0}% of the time, over at {over:.0?}", 100.0 * still as f32 / all as f32);
            assert!(fastest < 0.9, "seed {seed}: {fastest} m/s");
            assert!(still * 10 > all * 6, "seed {seed}: still {still} of {all}");
            let gaps: Vec<f32> = over.windows(2).map(|w| w[1] - w[0]).collect();
            assert!(gaps.len() >= 2 && gaps.iter().all(|g| *g > 7.0), "seed {seed}: {over:?}");
            assert!(gaps.iter().fold(0.0f32, |a, g| a.max(*g)) > 1.15 * gaps.iter().fold(f32::MAX, |a, g| a.min(*g)), "seed {seed}: {over:?}");
        }
    }

    /// Where the tip's joint comes to in a mood, standing.
    fn tip_in(mood: TailMood) -> Vec3 {
        let r = rig();
        let mut t = Tail::new(3);
        let mut bones = [Affine3A::IDENTITY; SLOTS];
        let mut sum = Vec3::ZERO;
        for k in 0..480 {
            let input = TailInput { dt: 1.0 / 60.0, floor: true, mood, ..Default::default() };
            t.pose(&r, &mut bones, &input);
            let tip = bones[TAIL0 + 10].transform_point3(r.joints[10]);
            assert!(bones.iter().all(|b| b.is_finite()) && tip.z > 0.0);
            if k >= 240 {
                sum += tip / 240.0;
            }
        }
        sum
    }

    #[test]
    fn the_moods_carry_the_tail_differently() {
        let sting = tip_in(TailMood { sting: 1.0, ..Default::default() });
        let droop = tip_in(TailMood { droop: 1.0, ..Default::default() });
        let easy = tip_in(TailMood::default());
        eprintln!("sting {sting} droop {droop} easy {easy}");
        assert!(sting.z > easy.z + 0.1 && droop.z < easy.z - 0.2, "{sting} {easy} {droop}");
        // (the sting never through the head)
        assert!(sting.y < -0.05, "{sting}");
    }

    /// The skeleton of `J_MurderDrones`.
    fn skeleton() -> Rig {
        let pair = |x: f32, y: f32, z: f32| [Vec3::new(-x, y, z), Vec3::new(x, y, z)];
        Rig {
            gait: None,
            hip: pair(0.0762, -0.0076, 0.8433),
            knee: pair(0.0762, -0.0089, 0.5829),
            ankle: pair(0.0762, -0.0062, 0.0739),
            shoulder: pair(0.1587, 0.0, 1.1627),
            elbow: pair(0.3416, 0.0, 1.1627),
            wrist: pair(0.5969, 0.0, 1.1627),
            waist: Vec3::new(0.0, 0.0, 1.0109),
            neck: Vec3::new(0.0, 0.0051, 1.2548),
            head_pivot: Vec3::new(0.0, 0.0063, 1.2548),
            pelvis: Vec3::new(0.0, -0.0076, 0.8433),
            thigh: 0.2604,
            shin: 0.509,
            upper_arm: 0.1829,
            forearm: 0.2553,
            sole: 0.0005,
            ankle_h: 0.0735,
            heel: -0.0713,
            ball: 0.112,
            toe: 0.1833,
            ball_h: 0.0215,
            head_top: 1.7142,
            seat_lift: 0.0853,
            scale: 0.9794,
            walk_step: 0.6,
            arm_swing: 0.5,
            hip_sway: 1.0,
        }
    }

    /// The tail behind a body on foot: how fast it goes, how far off the floor it is and how
    /// that changes, at a time.
    struct Outing {
        rig: TailRig,
        skeleton: Rig,
        body: super::super::drone::Drone,
        tail: Tail,
        at: glam::DVec2,
        heading: f64,
        cue: BodyCue,
        bones: [Affine3A; SLOTS],
        /// The tail is told nothing of the gestures.
        quiet: bool,
    }

    impl Outing {
        fn new(seed: u32) -> Outing {
            Outing {
                rig: rig(),
                skeleton: skeleton(),
                body: super::super::drone::Drone::new(seed),
                tail: Tail::new(seed),
                at: glam::DVec2::ZERO,
                heading: 0.0,
                cue: BodyCue::default(),
                bones: [Affine3A::IDENTITY; SLOTS],
                quiet: false,
            }
        }

        fn step(&mut self, dt: f32, speed: f32, lift: f32, rise: f32, mood: TailMood) {
            self.step_turned(dt, 0.0, speed, lift, rise, mood);
        }

        /// The same, turned by `turn` degrees first: it goes where it faces.
        fn step_turned(&mut self, dt: f32, turn: f64, speed: f32, lift: f32, rise: f32, mood: TailMood) {
            let by = speed as f64 * dt as f64;
            self.heading += turn;
            let (s, c) = self.heading.to_radians().sin_cos();
            let ahead = glam::DVec2::new(s, c);
            self.at += ahead * by;
            let input = PoseInput {
                origin: self.at.extend(lift as f64),
                heading: self.heading,
                velocity: ahead * speed as f64,
                ..Default::default()
            };
            let foot = super::super::drone::PlayerFoot { lift, rise, ..Default::default() };
            self.body.advance(&self.skeleton, &input, &foot, dt);
            self.bones = self.body.bones(&self.skeleton).bones;
            self.cue = self.body.cue();
            if self.quiet {
                (self.cue.gesture, self.cue.gesture_w) = (Gesture::None, 0.0);
            }
            let turned = turn.to_radians() as f32;
            let input = TailInput { dt, moved: Vec3::new(0.0, by as f32, 0.0), turned, speed, floor: true, mood, cue: self.cue, ..Default::default() };
            self.tail.pose(&self.rig, &mut self.bones, &input);
        }

        /// The joints and the needle's point.
        fn points(&self) -> Vec<Vec3> {
            let n = self.rig.len.len();
            let at = |i: usize| self.bones[TAIL0 + i];
            let mut p: Vec<Vec3> = (0..n).map(|i| at(i).transform_point3(self.rig.joints[i])).collect();
            p.push(at(n - 1).transform_point3(self.rig.joints[n - 1] - Vec3::Y * self.rig.len[n - 1]));
            p
        }
    }

    /// How deep the tail is in the body (m): the cable's and the syringe's own surface in the
    /// trunk's, the head's and the limbs' as they are, without the room it is to keep to them;
    /// at the joints and between them. And which of the parts it is.
    fn depth(o: &Outing) -> (f32, usize) {
        let p = o.points();
        let n = p.len() - 1;
        let body = Body::of(&o.rig, &o.bones);
        let mut deepest = (0.0f32, 0);
        for i in 3..=n {
            let r = if i == n { o.rig.tip_r } else { o.rig.radius };
            for k in [0.25, 0.5, 0.75, 1.0] {
                let q = p[i - 1].lerp(p[i], k);
                for (part, (a, b, thick, first)) in body.parts.iter().enumerate() {
                    if i < *first + if k < 1.0 { 1 } else { 0 } {
                        continue;
                    }
                    let k = ((q - *a).dot(*b - *a) / (*b - *a).length_squared().max(1e-9)).clamp(0.0, 1.0);
                    let deep = thick - Body::SPARE[part] + r - (q - a.lerp(*b, k)).length();
                    if deep > deepest.0 {
                        deepest = (deep, part);
                    }
                }
            }
        }
        deepest
    }

    /// A turn as the keys make it (`on_foot::orbit::turned`): most of it at once.
    fn key_turn(left: f64, dt: f64) -> f64 {
        let step = (left.abs() * (1.0 - (-dt * 18.0).exp())).max(300.0 * dt).min(left.abs());
        step * left.signum()
    }

    /// Turned about quickly, on the spot, at a walk and a run, by turns at a steady rate and as
    /// the keys turn it (0 here): it never goes into the body, nor is it flung about by the keys
    /// (over the ground: the figure's own frame turns at once, its hips and the tail come after).
    #[test]
    fn turned_quickly_it_stays_out_of_the_body() {
        for (speed, rate) in [(0.0f32, 360.0f64), (0.0, 720.0), (0.0, 0.0), (1.45, 720.0), (1.45, 0.0), (4.2, 720.0), (4.2, 0.0)] {
            for fps in [30, 60, 144] {
                let dt = 1.0 / fps as f64;
                for seed in 1..5u32 {
                    let mut o = Outing::new(seed);
                    let turns = [180.0, -180.0, 90.0, 360.0, -90.0, -180.0, 180.0, 720.0];
                    let (mut left, mut was) = (0.0f64, None::<Vec<Vec3>>);
                    for k in 0..fps * 13 {
                        let t = k as f64 * dt;
                        // (a turn every second and a half, some of them on top of each other)
                        let turn = ((t - 1.0) / 1.5).floor();
                        if t >= 1.0 && ((t - dt - 1.0) / 1.5).floor() < turn {
                            left += turns[turn as usize % turns.len()];
                        }
                        let by = if rate > 0.0 { left.clamp(-rate * dt, rate * dt) } else { key_turn(left, dt) };
                        left -= by;
                        // (it slows while it comes about, as the walker does)
                        let v = speed * left.to_radians().cos().max(0.0) as f32;
                        o.step_turned(dt as f32, by, v, 0.0, 0.0, TailMood::default());
                        let (deep, part) = depth(&o);
                        assert!(deep < 0.005, "{speed} m/s, {rate} deg/s, {fps} fps, seed {seed} at {t:.2}: {deep:.4} m in part {part}");
                        let to_ground = Quat::from_rotation_z(-o.heading.to_radians() as f32);
                        let p: Vec<Vec3> = o.points().iter().map(|q| to_ground * *q + o.at.extend(0.0).as_vec3()).collect();
                        let quick = was.map_or(0.0, |w| p.iter().zip(&w).map(|(a, b)| (*a - *b).length()).fold(0.0, f32::max)) / dt as f32;
                        assert!(t < 0.5 || quick < 38.0, "{speed} m/s, {rate} deg/s, {fps} fps, seed {seed} at {t:.2}: {quick:.1} m/s");
                        was = Some(p);
                    }
                }
            }
        }
    }

    /// A jump from a standstill or a run: the lift and the speed upwards at `t`.
    fn leap(t: f32) -> (f32, f32) {
        if (0.0..0.8155).contains(&t) { (4.0 * t - 4.905 * t * t, 4.0 - 9.81 * t) } else { (0.0, 0.0) }
    }

    #[test]
    fn it_keeps_off_the_floor_and_the_body_whatever_the_body_does() {
        for seed in 1..13 {
            for (speed, jumps) in [(1.45f32, false), (4.2, false), (0.0, true), (3.4, true)] {
                let mut o = Outing::new(seed);
                let dt = 1.0 / 60.0;
                for k in 0..420 {
                    let t = k as f32 * dt;
                    let (lift, rise) = if jumps { leap(t % 2.2 - 0.8) } else { (0.0, 0.0) };
                    // (on its way, and at last standing again)
                    let v = if t < 0.4 || t > 5.5 { 0.0 } else { speed };
                    o.step(dt, v, lift, rise, TailMood::default());
                    let p = o.points();
                    let n = p.len() - 1;
                    for (i, q) in p.iter().enumerate() {
                        assert!(q.is_finite() && q.z > 0.0, "seed {seed} at {t:.2}, {speed} m/s: point {i} at {q}");
                    }
                    for i in 0..n {
                        let l = (p[i + 1] - p[i]).length();
                        assert!((l - o.rig.len[i]).abs() < 2e-3, "bone {i} is {l} long");
                    }
                    let body = Body::of(&o.rig, &o.bones);
                    for i in 4..=n {
                        let deep = body.push(i, p[i], 0.0).length();
                        let part = body.parts.iter().position(|(a, b, r, _)| {
                            let k = ((p[i] - *a).dot(*b - *a) / (*b - *a).length_squared().max(1e-9)).clamp(0.0, 1.0);
                            (p[i] - a.lerp(*b, k)).length() < *r
                        });
                        assert!(deep < 0.02, "seed {seed} at {t:.2}, {speed} m/s, jumps {jumps}: point {i} at {} is {deep:.3} m in the body's part {part:?}, {:?}", p[i], o.cue);
                    }
                }
            }
        }
    }

    #[test]
    fn it_swings_the_same_at_any_frame_rate() {
        // off, along, and to a stop: where the syringe hangs
        let run = |fps: usize| {
            let mut o = Outing::new(3);
            let mut at = Vec::new();
            for k in 0..fps * 5 {
                let t = k as f32 / fps as f32;
                o.step(1.0 / fps as f32, if (1.0..3.0).contains(&t) { 1.45 } else { 0.0 }, 0.0, 0.0, TailMood::default());
                if (k + 1) % (fps / 6) == 0 {
                    at.push(o.points()[o.rig.len.len() - 1]);
                }
            }
            at
        };
        let (slow, fast) = (run(30), run(144));
        let off = slow.iter().zip(&fast).map(|(a, b)| (*a - *b).length()).fold(0.0, f32::max);
        eprintln!("30 and 144 frames a second: {off:.3} m apart at most");
        assert_eq!(slow.len(), fast.len());
        assert!(off < 0.16, "{off}");
    }

    #[test]
    fn walking_it_goes_against_the_hips_and_after_a_stop_comes_late() {
        let mut o = Outing::new(5);
        let dt = 1.0 / 60.0;
        let (mut with, mut before) = (0.0f32, Vec3::ZERO);
        for _ in 0..240 {
            o.step(dt, 1.45, 0.0, 0.0, TailMood::default());
            let p = o.points();
            // the cable's middle from side to side against the hips' own way there
            let (hips, tail) = (o.bones[HIP].transform_point3(o.rig.pelvis).x, p[p.len() - 2].x);
            with += (hips - before.x) * (tail - before.y);
            before = Vec3::new(hips, tail, 0.0);
        }
        assert!(with < 0.0, "it swings with the hips: {with}");
        // the body stands: the tail comes on, is there about half a second later
        let start = o.points()[10].y;
        let mut way = Vec::new();
        for _ in 0..120 {
            o.step(dt, 0.0, 0.0, 0.0, TailMood::default());
            way.push(o.points()[10].y);
        }
        let end = way[119];
        let there = way.iter().position(|y| (y - start).abs() > 0.8 * (end - start).abs()).map(|k| k as f32 * dt);
        eprintln!("from {start:.2} to {end:.2} within {there:?} s, now {:.2}", o.points()[10].y);
        assert!(there.is_some_and(|t| (0.15..0.9).contains(&t)), "{there:?}");
    }

    #[test]
    fn raised_for_a_sting_it_does_not_swing_through_the_head() {
        for seed in 1..17 {
            let mut o = Outing::new(seed);
            let dt = 1.0 / 60.0;
            let (mut was, mut fast) = (None::<Vec3>, 0.0f32);
            for k in 0..600 {
                let up = (k / 150) % 2 == 1;
                o.step(dt, 0.0, 0.0, 0.0, TailMood { sting: if up { 0.85 } else { 0.0 }, ..Default::default() });
                let p = o.points();
                let tip = p[p.len() - 1];
                let deep = Body::of(&o.rig, &o.bones).push(p.len() - 1, tip, 0.0).length();
                assert!(tip.y < 0.6 && deep < 0.04, "seed {seed}, {k}: {tip}, {deep:.3} m deep");
                if let Some(w) = was.filter(|_| k > 60) {
                    let v = (tip - w).length() / dt;
                    assert!(v < 12.0, "seed {seed}, {k}: the needle goes {v:.1} m/s to {tip}");
                    // (nor from standing to flying within a frame)
                    assert!((v - fast).abs() < 6.0, "seed {seed}, {k}: from {fast:.1} to {v:.1} m/s");
                    fast = v;
                }
                was = Some(tip);
            }
        }
    }

    /// Stopped or turned, the syringe swings out, past its place once at most, and hangs still
    /// again within a second and a half.
    #[test]
    fn after_a_stop_or_a_turn_it_swings_past_once_at_most() {
        for (what, speed, turn) in [("a walk", 1.45f32, 0.0f64), ("a run", 4.2, 0.0), ("a turn", 0.0, 90.0)] {
            for seed in 1..5 {
                let mut o = Outing { quiet: true, ..Outing::new(seed) };
                let dt = 1.0 / 60.0;
                let mut at = Vec::new();
                // (later the arms change their hold and move it: that is not its swinging)
                for k in 0..258 {
                    let t = k as f32 * dt;
                    let v = speed * (1.0 - ((t - 2.5) / 0.25).clamp(0.0, 1.0));
                    let by = if (150..167).contains(&k) { turn / 17.0 } else { 0.0 };
                    o.step_turned(dt, by, v, 0.0, 0.0, TailMood::default());
                    if k >= 150 {
                        at.push(o.points()[10]);
                    }
                }
                // (it swings about its way to where it comes to hang: that is behind the body
                // on the move and beside it standing)
                let rest = at[at.len() - 1];
                let far = at.iter().map(|p| (*p - rest).length()).fold(0.0, f32::max);
                let first = at.iter().position(|p| (*p - rest).length() >= far).unwrap_or(0);
                let way = (at[first] - rest).normalize_or(Vec3::Y);
                let (mut swings, mut side) = (0, 1.0);
                for p in &at[first..] {
                    if (*p - rest).dot(way) * side < -0.12 * far {
                        swings += 1;
                        side = -side;
                    }
                }
                let secs = at.iter().rposition(|p| (*p - rest).length() > 0.12 * far).unwrap_or(0) as f32 * dt;
                eprintln!("after {what}, seed {seed}: {far:.2} m, {secs:.2} s, {swings} swings past");
                assert!(swings <= 1, "after {what}, seed {seed}: {swings} swings");
                assert!(secs < 1.6, "after {what}, seed {seed}: {secs} s");
            }
        }
    }

    #[test]
    fn put_through_a_door_it_hangs_as_it_did() {
        let mut o = Outing::new(2);
        let dt = 1.0 / 60.0;
        for _ in 0..120 {
            o.step(dt, 0.0, 0.0, 0.0, TailMood::default());
        }
        let before = o.points();
        let moved = Vec3::splat(9.0);
        o.tail.pose(&o.rig, &mut o.bones, &TailInput { dt, moved, floor: true, cue: o.cue, ..Default::default() });
        for _ in 0..12 {
            o.step(dt, 0.0, 0.0, 0.0, TailMood::default());
            for (p, q) in o.points().iter().zip(&before) {
                assert!((*p - *q).length() < 0.35, "{p} from {q}");
            }
        }
    }

    #[test]
    fn it_never_jerks_while_it_stands() {
        let mut o = Outing::new(9);
        let dt = 1.0 / 60.0;
        let (mut was, mut fastest) = (None::<Vec3>, (0.0f32, 0.0, Gesture::None));
        for k in 0..60 * 40 {
            o.step(dt, 0.0, 0.0, 0.0, TailMood::default());
            let end = o.points()[10];
            if let Some(w) = was.filter(|_| k > 60) {
                let v = (end - w).length() / dt;
                if v > fastest.0 {
                    fastest = (v, k as f32 * dt, o.cue.gesture);
                }
            }
            was = Some(end);
        }
        eprintln!("fastest {fastest:?}");
        assert!(fastest.0 < 1.9, "{fastest:?}");
    }
}
