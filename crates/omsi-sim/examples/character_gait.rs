//! Measures how a character really goes - her own steps, knees, hips and tail as they come out of
//! the engine and lie on the mesh, not what `character.json` asks for - so that a gait can be put
//! beside the footage it was taken from (`character/spec/GAIT.md`).
//!
//! usage: character_gait <folder> [gait...]
//!        character_gait <folder> at <gait> <speed>      (the first of the two lines only)
//!        character_gait <folder> phase <gait> <speed>   (a stride in twenty lines)

use glam::{DVec2, DVec3, Vec3};
use omsi_sim::human::character::{Character, CharacterInput, CharacterState};
use omsi_sim::human::{Activity, HumanType, PoseInput};
use std::path::PathBuf;

const HZ: f32 = 240.0;
const SPEEDS: [f64; 3] = [1.4, 2.0, 3.8];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(folder) = args.first().map(PathBuf::from) else {
        panic!("usage: character_gait <folder> [gait...]")
    };
    let hum = std::fs::read_dir(&folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("hum")));
    let ty = HumanType::load(&hum.expect("no .hum there")).unwrap_or_else(|e| panic!("{e:#}"));
    let ch = ty.character.clone().expect("not a character");
    if args.get(1).is_some_and(|a| a == "phase") {
        let speed = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(1.4);
        stride(
            &ch,
            args.get(2).map(String::as_str).unwrap_or("default"),
            speed,
        );
        return;
    }
    if args.get(1).is_some_and(|a| a == "at") {
        let (n, speed) = (
            args.get(2).map(String::as_str).unwrap_or("default"),
            args.get(3).and_then(|s| s.parse().ok()).unwrap_or(1.4),
        );
        println!("{}", go(&ch, n, speed).line(n, speed));
        return;
    }
    let names: Vec<String> = if args.len() > 1 {
        args[1..].to_vec()
    } else {
        ch.gaits().map(String::from).collect()
    };
    for n in &names {
        for speed in SPEEDS {
            let r = go(&ch, n, speed);
            println!("{}", r.line(n, speed));
            println!("{}", near(&ty, &ch, n, speed));
        }
    }
}

/// One moment.
struct Moment {
    t: f32,
    down: [bool; 2],
    /// The stride, 0 as the left tip lands.
    phase: f32,
    hips: Vec3,
    thigh: [Vec3; 2],
    knee: [Vec3; 2],
    /// The joint over the tip, and its end on the floor.
    ankle: [Vec3; 2],
    tip: [Vec3; 2],
    can: Vec3,
    /// How far the canister leans from upright: to the right, backwards (degrees).
    lean: [f32; 2],
    miss: f32,
    /// Heights and places in the world.
    at: DVec3,
}

struct Walk {
    all: Vec<Moment>,
}

fn walk(
    ch: &Character,
    gait: &str,
    speed: f64,
    seconds: f32,
    mut each: impl FnMut(&mut CharacterState, f32),
) -> Walk {
    let mut state = CharacterState::new(ch, 5);
    let k = |n: &str| ch.joint_index(n).unwrap_or_else(|| panic!("no {n}"));
    let (hips, can) = (k("Hips"), k("Canister"));
    let (thigh, shin, foot) = (
        [k("Thigh.L"), k("Thigh.R")],
        [k("Shin.L"), k("Shin.R")],
        [k("Tip.L"), k("Tip.R")],
    );
    let dt = 1.0 / HZ;
    let mut at = DVec3::ZERO;
    let (mut all, mut last, mut gone) = (Vec::new(), [f32::NAN; 2], 0.0f64);
    let warm = 4.0;
    let mut were = [true; 2];
    for i in 0..((seconds + warm) * HZ) as usize {
        gone = (gone + 5.0 * dt as f64).min(speed);
        at.y += gone * dt as f64;
        let input = CharacterInput {
            pose: PoseInput {
                activity: Activity::Walk,
                origin: at,
                velocity: DVec2::new(0.0, gone),
                ..Default::default()
            },
            gait: Some(gait),
            ..Default::default()
        };
        state.advance(ch, &input, dt);
        let t = i as f32 * dt - warm;
        let down = [0, 1].map(|s| state.pose().planted(s));
        for s in 0..2 {
            if down[s] && !were[s] {
                last[s] = t;
            }
        }
        were = down;
        if t < 0.0 {
            continue;
        }
        let j = |k: usize| state.joint(k).unwrap();
        let end = |k: usize| {
            let (p, r) = j(k);
            p + r * (ch.joints()[k].end - ch.joints()[k].rest)
        };
        let up = (end(can) - j(can).0).normalize_or(Vec3::Z);
        all.push(Moment {
            t,
            down,
            phase: 0.0,
            hips: j(hips).0,
            thigh: thigh.map(|k| j(k).0),
            knee: shin.map(|k| j(k).0),
            ankle: foot.map(|k| j(k).0),
            tip: foot.map(end),
            can: (j(can).0 + end(can)) * 0.5,
            lean: [
                up.x.atan2(up.z).to_degrees(),
                (-up.y).atan2(up.z).to_degrees(),
            ],
            miss: state
                .posed()
                .map(|p| p.leg_miss[0].max(p.leg_miss[1]))
                .unwrap_or(0.0),
            at,
        });
        each(&mut state, t);
    }
    // the phase from the landings of the left tip
    let lands: Vec<usize> = (1..all.len())
        .filter(|&i| all[i].down[0] && !all[i - 1].down[0])
        .collect();
    for w in lands.windows(2) {
        for i in w[0]..w[1] {
            all[i].phase = (i - w[0]) as f32 / (w[1] - w[0]) as f32;
        }
    }
    let (a, b) = (lands[0], lands[lands.len() - 1]);
    Walk {
        all: all.drain(a..b).collect(),
    }
}

fn bend(m: &Moment, s: usize) -> f32 {
    let (a, b) = (m.knee[s] - m.thigh[s], m.ankle[s] - m.knee[s]);
    a.normalize()
        .dot(b.normalize())
        .clamp(-1.0, 1.0)
        .acos()
        .to_degrees()
}

#[derive(Default)]
struct Report {
    steps: f32,
    step: f32,
    both: f32,
    air: f32,
    bob: f32,
    hip: [f32; 2],
    track: f32,
    knee: [f32; 4],
    sway: f32,
    can: [f32; 4],
    late: f32,
    up: f32,
    lean: f32,
    slip: f32,
    miss: f32,
    /// How near the two boots come, and when.
    boots: (f32, f32),
}

/// The way between the two boots, as cones as wide as the model's (m; below nothing: how deep).
fn boots(m: &Moment) -> f32 {
    let wide = |f: f32| 0.104 - 0.062 * f;
    let at = |s: usize, f: f32| m.knee[s].lerp(m.ankle[s], f);
    let of = |k: usize| 0.08 + 0.92 * k as f32 / 12.0;
    let mut least = f32::MAX;
    for a in 0..=12 {
        for b in 0..=12 {
            least = least.min((at(0, of(a)) - at(1, of(b))).length() - wide(of(a)) - wide(of(b)));
        }
    }
    least
}

/// The mean over all strides of what `f` says, in `n` pieces of the stride.
fn mean(all: &[Moment], n: usize, f: impl Fn(&Moment) -> f32) -> Vec<f32> {
    let mut sum = vec![(0.0f32, 0); n];
    for m in all {
        let k = ((m.phase * n as f32) as usize).min(n - 1);
        sum[k].0 += f(m);
        sum[k].1 += 1;
    }
    sum.iter().map(|s| s.0 / s.1.max(1) as f32).collect()
}

/// How far a wave goes to a side, and when in the stride it is furthest to the right.
fn first(w: &[f32]) -> (f32, f32) {
    let n = w.len() as f32;
    let (mut c, mut s) = (0.0, 0.0);
    for (i, v) in w.iter().enumerate() {
        let a = (i as f32 + 0.5) / n * std::f32::consts::TAU;
        c += v * a.cos();
        s += v * a.sin();
    }
    (
        (c * c + s * s).sqrt() * 2.0 / n,
        (s.atan2(c) / std::f32::consts::TAU).rem_euclid(1.0),
    )
}

fn span(w: &[f32]) -> [f32; 2] {
    w.iter()
        .fold([f32::MAX, f32::MIN], |a, v| [a[0].min(*v), a[1].max(*v)])
}

fn go(ch: &Character, gait: &str, speed: f64) -> Report {
    let w = walk(ch, gait, speed, 20.0, |_, _| {});
    let all = &w.all;
    let time = all[all.len() - 1].t - all[0].t;
    let mut r = Report::default();
    // (the one it begins with)
    let (mut lands, mut slip, mut from) = (1, 0.0f64, [None; 2]);
    let (mut knee, mut counts) = ([0.0f32; 4], [0u32; 4]);
    let (mut track, mut swing) = ((0.0f32, 0u32), [0.0f32; 2]);
    for p in all.windows(2) {
        let (a, b) = (&p[0], &p[1]);
        for s in 0..2 {
            let end = |m: &Moment| m.at + m.tip[s].as_dvec3();
            if b.down[s] {
                let f = *from[s].get_or_insert_with(|| end(b));
                slip = slip.max((end(b) - f).truncate().length());
            } else {
                from[s] = None;
                swing[s] = swing[s].max(bend(b, s));
            }
            let mut add = |k: usize, v: f32| {
                knee[k] += v;
                counts[k] += 1;
            };
            if b.down[s] && !a.down[s] {
                lands += 1;
                add(0, bend(b, s));
                add(2, swing[s]);
                swing[s] = 0.0;
            }
            if a.down[s] && !b.down[s] {
                add(3, bend(a, s));
            }
            let over = |m: &Moment| m.ankle[s].y - m.thigh[s].y;
            if a.down[s] && b.down[s] && over(a) >= 0.0 && over(b) < 0.0 {
                add(1, bend(b, s));
                track.0 += b.tip[s].x * [-1.0, 1.0][s];
                track.1 += 1;
            }
        }
        r.both += (b.down[0] && b.down[1]) as u8 as f32 / HZ;
        r.air += (!b.down[0] && !b.down[1]) as u8 as f32 / HZ;
        r.miss = r.miss.max(b.miss);
        let near = boots(b);
        if near < r.boots.0 {
            r.boots = (near, b.phase);
        }
    }
    r.steps = lands as f32 / time;
    r.step = speed as f32 / r.steps;
    r.both /= lands as f32;
    r.air /= lands as f32;
    for k in 0..4 {
        r.knee[k] = knee[k] / counts[k].max(1) as f32;
    }
    r.track = track.0 / track.1.max(1) as f32;
    r.slip = slip as f32;
    let hip = mean(all, 48, |m| (m.thigh[0].z + m.thigh[1].z) * 0.5);
    r.hip = span(&hip);
    r.bob = r.hip[1] - r.hip[0];
    r.sway = first(&mean(all, 48, |m| m.hips.x)).0;
    let (side, right) = first(&mean(all, 48, |m| m.can.x));
    let up = span(&mean(all, 48, |m| m.can.z));
    // (twice a stride: both halves laid over each other)
    let z = mean(all, 48, |m| m.can.z);
    r.up = ((first(
        &(0..24)
            .map(|i| (z[i] + z[i + 24]) * 0.5)
            .collect::<Vec<_>>(),
    )
    .1 + 0.5)
        .rem_euclid(1.0)
        - 0.5)
        / r.steps;
    let back = mean(all, 48, |m| m.can.y - m.hips.y);
    r.can = [
        side,
        up[1] - up[0],
        back.iter().sum::<f32>() / 48.0,
        (up[0] + up[1]) * 0.5,
    ];
    // (the right tip lands at 0.5)
    let late = (right - 0.5 + 0.5).rem_euclid(1.0) - 0.5;
    r.late = late * 2.0 / r.steps;
    r.lean = first(&mean(all, 48, |m| m.lean[0])).0;
    r
}

impl Report {
    fn line(&self, name: &str, speed: f64) -> String {
        format!(
            "{name:8} {speed:.1} m/s: {:.2} steps/s of {:.2} m, both down {:.3} s, in the air {:.3} s, hips {:.2}-{:.2} bob {:.1} cm sway {:.1} cm, track {:.1} cm, knee landing {:.0} mid {:.0} swing {:.0} leaving {:.0}, canister {:.2} m to a side {:+.2} s after that tip, leans {:.0}, up and down {:.1} cm (up {:+.2} s after a tip), {:.2} m behind at {:.2} m, boots {:.1} cm apart (at {:.2}), slip {:.1} mm, out of reach {:.1} mm",
            self.steps,
            self.step,
            self.both,
            self.air,
            self.hip[0],
            self.hip[1],
            self.bob * 100.0,
            self.sway * 100.0,
            self.track * 100.0,
            self.knee[0],
            self.knee[1],
            self.knee[2],
            self.knee[3],
            self.can[0],
            self.late,
            self.lean,
            self.can[1] * 100.0,
            self.up,
            -self.can[2],
            self.can[3],
            self.boots.0 * 100.0,
            self.boots.1,
            self.slip * 1e3,
            self.miss * 1e3
        )
    }
}

/// A stride in twenty lines.
fn stride(ch: &Character, gait: &str, speed: f64) {
    let w = walk(ch, gait, speed, 20.0, |_, _| {});
    let n = 20;
    let of = |f: &dyn Fn(&Moment) -> f32| mean(&w.all, n, f);
    let rows = [
        ("left down", of(&|m| m.down[0] as u8 as f32)),
        ("right", of(&|m| m.down[1] as u8 as f32)),
        ("hips up", of(&|m| m.hips.z * 100.0)),
        ("hips x", of(&|m| m.hips.x * 100.0)),
        ("L hip", of(&|m| m.thigh[0].z * 100.0)),
        ("L knee", of(&|m| bend(m, 0))),
        ("L tip x", of(&|m| m.tip[0].x * 100.0)),
        ("L tip y", of(&|m| (m.tip[0].y - m.hips.y) * 100.0)),
        ("L tip z", of(&|m| m.tip[0].z * 100.0)),
        ("can x", of(&|m| m.can.x * 100.0)),
        ("can z", of(&|m| m.can.z * 100.0)),
        ("leans", of(&|m| m.lean[0])),
        ("back", of(&|m| m.lean[1])),
        ("boots", of(&|m| boots(m) * 100.0)),
        ("knees x", of(&|m| (m.knee[1].x - m.knee[0].x) * 100.0)),
        ("miss", of(&|m| m.miss * 1e3)),
    ];
    println!(
        "phase {}",
        rows.iter()
            .map(|r| format!("{:>9}", r.0))
            .collect::<String>()
    );
    for i in 0..n {
        println!(
            "{:.2}  {}",
            (i as f32 + 0.5) / n as f32,
            rows.iter()
                .map(|r| format!("{:9.1}", r.1[i]))
                .collect::<String>()
        );
    }
}

/// How near parts of the mesh come to each other (m; below nothing: how deep one is in the
/// other), over six seconds.
fn near(ty: &HumanType, ch: &Character, gait: &str, speed: f64) -> String {
    let owner: Vec<Vec<usize>> = (0..ty.meshes.len()).map(|k| ch.vertex_joints(k)).collect();
    let part = |names: &[&str]| -> Vec<(usize, usize)> {
        let is = |j: usize| names.iter().any(|n| ch.joints()[j].name.starts_with(n));
        owner
            .iter()
            .enumerate()
            .flat_map(|(k, o)| {
                o.iter()
                    .enumerate()
                    .filter(|o| is(*o.1))
                    .map(move |o| (k, o.0))
            })
            .collect()
    };
    let parts = [
        part(&["Shin.L", "Tip.L"]),
        part(&["Shin.R", "Tip.R"]),
        part(&[
            "Tail04", "Tail05", "Tail06", "Tail07", "Tail08", "Tail09", "Tail1", "Canister",
            "Needle",
        ]),
        part(&["Cape"]),
        part(&[
            "Forearm", "Hand", "Thumb", "Index", "Middle", "Ring", "Pinky", "Finger",
        ]),
        part(&["Hips", "Thigh"]),
        part(&["Lace"]),
    ];
    let pairs = [
        (0, 1, "shins"),
        (2, 0, "tail to left shin"),
        (2, 1, "to right shin"),
        (2, 3, "to cape"),
        (4, 5, "arms to hips"),
        (4, 6, "arms to lace"),
        (4, 3, "arms to cape"),
        (4, 2, "arms to tail"),
    ];
    let mut least = [(f32::MAX, 0.0f32); 8];
    let mut floor = f32::MAX;
    let (mut pos, mut nrm) = (
        vec![Vec::new(); ty.meshes.len()],
        vec![Vec::new(); ty.meshes.len()],
    );
    let mut n = 0;
    walk(ch, gait, speed, 6.0, |state, _| {
        n += 1;
        if n % 12 != 0 {
            return;
        }
        for k in 0..ty.meshes.len() {
            state.skin(ch, k, &mut pos[k], &mut nrm[k]);
        }
        floor = parts[2]
            .iter()
            .map(|&(k, v)| pos[k][v].z)
            .fold(floor, f32::min);
        for (i, &(a, b, _)) in pairs.iter().enumerate() {
            let d = apart(&parts[a], &parts[b], &pos, &nrm, b != 3 && b != 6);
            if d < least[i].0 {
                least[i] = (d, state.stride());
            }
        }
    });
    let mut out = format!("{:21}mesh, nearest:", "");
    for (p, l) in pairs.iter().zip(&least) {
        out += &if l.0 > 0.4 {
            format!(" {} far,", p.2)
        } else {
            format!(" {} {:.1} cm (at {:.2}),", p.2, l.0 * 100.0, l.1)
        };
    }
    out + &format!(" tail to floor {:.1} cm", floor * 100.0)
}

/// The least way from a vertex of one part to the skin of the other near it; less than nothing
/// inside it, if it is `solid` and its triangles look outwards (not so an ink outline's).
fn apart(
    a: &[(usize, usize)],
    b: &[(usize, usize)],
    pos: &[Vec<Vec3>],
    nrm: &[Vec<Vec3>],
    solid: bool,
) -> f32 {
    // (sorted by height, so that only what is level with a vertex is looked at)
    let mut b: Vec<(Vec3, Vec3)> = b.iter().map(|&(k, v)| (pos[k][v], nrm[k][v])).collect();
    b.sort_by(|p, q| p.0.z.total_cmp(&q.0.z));
    let mut least = f32::MAX;
    for &(k, v) in a.iter().step_by(2) {
        let p = pos[k][v];
        let reach = least.clamp(0.03, 0.4);
        let from = b.partition_point(|q| q.0.z < p.z - reach);
        let mut best = (f32::MAX, 0.0);
        for (q, n) in b[from..].iter().take_while(|q| q.0.z < p.z + reach) {
            let d = (p - *q).length_squared();
            if d < best.0 {
                best = (d, (p - *q).dot(*n));
            }
        }
        if best.0 < f32::MAX {
            let d = best.0.sqrt();
            // (inside when it is behind the nearest bit of skin, straight enough below it)
            least = least.min(if solid && best.1 < -0.7 * d && d < 0.08 {
                -d
            } else {
                d
            });
        }
    }
    least
}
