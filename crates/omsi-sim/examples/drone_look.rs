//! Draws a figure with a tail moving on foot, without the game: a contact sheet of frames
//! from a small software rasteriser, to see a change of its movement within seconds.
//!   drone_look <figure.hum> <out.ppm> <what> <seconds> <frames a second> <columns> [view]
//! what: stand walk run turn circle jump kneel stop; view: side front back quarter top, or
//! `yaw:pitch` (`J_GESTURE` as in the game). Prints how far the standing points slid, and the like.
//! `J_OVERLAP=1` prints for every frame drawn how deep the arms are in the body, in one another
//! and in the hair, as far as their meshes go.
//! what may also be a name of [`PLAYS`]: the player's keys through the game's own steering.
//!   drone_look <figure.hum> - measures [seed]
//! measures every one of those: speeds, accelerations and jerks of the body's points.

use glam::{DVec2, DVec3, Vec2, Vec3};
use omsi_sim::human::drone::{Drone, PlayerFoot};
use omsi_sim::human::figure::{Alive, AliveInput, FigureInput};
use omsi_sim::human::{HumanType, PoseInput, skin};

const W: usize = 600;
const H: usize = 660;

struct Sheet {
    w: usize,
    rgb: Vec<u8>,
}

/// Where the figure is at `t`: position, heading (degrees), speed, lift, rise, kneeling.
fn way(what: &str, t: f64) -> (DVec2, f64, f64, f64, f64, f32) {
    let from = 0.5;
    let run = (t - from).max(0.0);
    match what {
        "walk" | "stroll" | "run" | "stop" => {
            let v = match what {
                "run" => 4.2,
                "stroll" => 0.8,
                _ => 1.45,
            };
            if what == "stop" && t > 2.0 {
                return (DVec2::new(0.0, v * 1.5), 0.0, 0.0, 0.0, 0.0, 0.0);
            }
            (DVec2::new(0.0, v * run), 0.0, if t < from { 0.0 } else { v }, 0.0, 0.0, 0.0)
        }
        // (locked to the camera's heading: sideways, backwards, slantwise)
        "side" | "back" | "slant" => {
            let v = match what {
                "side" => DVec2::new(1.45, 0.0),
                "back" => DVec2::new(0.0, -1.45),
                _ => DVec2::new(1.0, 1.0),
            };
            (v * run, 0.0, if t < from { 0.0 } else { 1.45 }, 0.0, 0.0, 0.0)
        }
        "circle" => {
            let a = run * 1.45 / 1.2;
            (DVec2::new(1.2 - 1.2 * a.cos(), 1.2 * a.sin()), a.to_degrees(), if t < from { 0.0 } else { 1.45 }, 0.0, 0.0, 0.0)
        }
        // (there, about face within 0.2 s as the player's body does, and back)
        "about" => {
            let k = ((t - 1.7) / 0.2).clamp(0.0, 1.0);
            let y = 1.45 * (run.min(1.2) - (t - 1.9).max(0.0));
            (DVec2::new(0.0, y), 180.0 * k, if t < from { 0.0 } else { 1.45 * (1.0 - 2.0 * k).abs() }, 0.0, 0.0, 0.0)
        }
        "turn" => {
            let n = (t / 1.3).floor();
            (DVec2::ZERO, 90.0 * (n + ((t % 1.3) / 0.28).min(1.0)), 0.0, 0.0, 0.0, 0.0)
        }
        "jump" | "runjump" => {
            let r = t % 2.2 - 0.6;
            let v = if what == "jump" { 0.0 } else { 3.0 };
            let (l, u) = if (0.0..0.8155).contains(&r) { (4.0 * r - 4.905 * r * r, 4.0 - 9.81 * r) } else { (0.0, 0.0) };
            (DVec2::new(0.0, v * t), 0.0, v, l, u, 0.0)
        }
        "kneel" => (DVec2::ZERO, 0.0, 0.0, 0.0, 0.0, if (0.6..2.6).contains(&t) { 1.0 } else { 0.0 }),
        _ => (DVec2::ZERO, 0.0, 0.0, 0.0, 0.0, 0.0),
    }
}

/// What the player does, and how long it is looked at after the keys change (s).
const PLAYS: [(&str, f64); 18] = [
    ("stands", 40.0),
    ("walks", 4.0),
    ("runs", 4.0),
    ("walk_start", 1.0),
    ("walk_stop", 1.5),
    ("run_start", 1.2),
    ("run_stop", 1.6),
    ("dash", 1.6),
    ("walk_about", 1.2),
    ("run_about", 1.4),
    ("walk_corner", 1.2),
    ("slalom", 2.4),
    ("taps", 2.4),
    ("turns", 1.8),
    ("turns_slowly", 3.5),
    ("jumps", 2.4),
    ("run_jumps", 1.8),
    ("kneels", 3.2),
];

/// One frame of a figure that is steered: position, heading, velocity, lift, rise, kneeling.
#[derive(Clone, Copy, Default)]
struct Moved {
    at: DVec2,
    heading: f64,
    vel: DVec2,
    lift: f64,
    rise: f64,
    kneel: f32,
}

fn wrap(a: f64) -> f64 {
    (a + 180.0).rem_euclid(360.0) - 180.0
}

/// The keys of a play at `t` seconds after its event (before: negative): the way to go
/// (degrees), running, the way to face standing, up into a jump, kneeling.
fn keys(play: &str, t: f64) -> (Option<f64>, bool, Option<f64>, bool, bool) {
    let on = |d: f64| Some(d);
    match play {
        "walks" => (on(0.0), false, None, false, false),
        "runs" => (on(0.0), true, None, false, false),
        "walk_start" | "gesture_walk" => ((t >= 0.0).then_some(0.0), false, None, false, false),
        "walk_stop" => ((t < 0.0).then_some(0.0), false, None, false, false),
        "run_start" => ((t >= 0.0).then_some(0.0), true, None, false, false),
        "run_stop" => ((t < 0.0).then_some(0.0), true, None, false, false),
        "dash" => (on(0.0), (0.0..0.5).contains(&t), None, false, false),
        "walk_about" | "run_about" => (on(if t < 0.0 { 0.0 } else { 178.0 }), play == "run_about", None, false, false),
        "walk_corner" => (on(if t < 0.0 { 0.0 } else { 90.0 }), false, None, false, false),
        "slalom" => (on(if t < 0.0 { 0.0 } else { [90.0, 0.0, -90.0, 0.0][(t / 0.4) as usize % 4] }), false, None, false, false),
        "taps" => ((t >= 0.0 && t < 1.8 && t % 0.3 < 0.08).then_some(0.0), false, None, false, false),
        "turns" => (None, false, on(120.0 * (t / 0.4).clamp(0.0, 1.0)), false, false),
        "turns_slowly" => (None, false, on(50.0 * t.clamp(0.0, 3.0)), false, false),
        "jumps" => (None, false, None, (0.0..0.05).contains(&t), false),
        "run_jumps" => (on(0.0), true, None, (0.0..0.05).contains(&t), false),
        "kneels" => (None, false, None, false, (0.0..1.6).contains(&t)),
        _ => (None, false, None, false, false),
    }
}

/// The game's steering of the player seen from outside (`on_foot/orbit.rs`: `turned`,
/// `stride`; `on_foot.rs`: the jump and the kneeling), at 60 frames a second.
fn steered(play: &str, event: f64, secs: f64) -> Vec<Moved> {
    let dt = 1.0 / 60.0;
    let mut m = Moved::default();
    let turned = |h: f64, face: f64| {
        let left = wrap(face - h);
        let step = (left.abs() * (1.0 - (-dt * 18.0f64).exp())).max(300.0 * dt).min(left.abs());
        wrap(h + step * left.signum())
    };
    (0..(secs / dt).round() as usize)
        .map(|n| {
            let (course, run, face, jump, kneel) = keys(play, n as f64 * dt - event);
            if let Some(c) = course.or(face) {
                m.heading = turned(m.heading, c);
            }
            let pace = if m.kneel > 0.5 { 0.5 } else if run { 4.2 } else { 1.45 };
            let h = m.heading.to_radians();
            let want = course.map_or(0.0, |c| pace * wrap(c - m.heading).to_radians().cos().max(0.0));
            let speed = m.vel.length();
            let (ground, air) = if speed > want { (12.0, 2.0) } else { (9.0, 5.0) };
            let step = if m.lift <= 1e-4 { ground } else { air } * dt;
            m.vel = DVec2::new(h.sin(), h.cos()) * (speed + (want - speed).clamp(-step, step));
            m.at += m.vel * dt;
            if jump && m.lift <= 0.0 {
                m.rise = 4.0;
            }
            if m.rise != 0.0 || m.lift > 0.0 {
                m.rise -= 9.81 * dt;
                m.lift += m.rise * dt;
                if m.lift <= 0.0 {
                    (m.lift, m.rise) = (0.0, 0.0);
                }
            }
            m.kneel += (if kneel { 1.0 } else { 0.0 } - m.kneel) * (1.0 - (-dt as f32 * 9.0).exp());
            m
        })
        .collect()
}

/// The points looked at, and the turns.
const POINTS: [&str; 9] = ["hips", "torso", "head", "elbowL", "elbowR", "handL", "handR", "kneeL", "kneeR"];
const TURNS: [&str; 5] = ["hips", "torso", "head", "handL", "handR"];

/// Every play, some times over with its event at another moment of the gait: the most of each
/// number. Rows for a table: play, what, point, value.
fn measure(ty: &HumanType, seed: u32, play: &str, window: f64) -> String {
    use std::fmt::Write;
    let (dt, mut said) = (1.0 / 60.0, String::new());
    {
        let runs = if window > 3.6 { 4 } else { 10 };
        let mut v = [0.0f64; 9];
        let (mut a, mut j, mut jr) = (v, v, v);
        let (mut om, mut al) = ([0.0f64; 5], [0.0f64; 5]);
        let (mut root_a, mut slide, mut miss) = (0.0f64, 0.0f64, 0.0f32);
        let (mut knee_least, mut knee_rate, mut elbow_least, mut elbow_rate) = (f32::MAX, 0.0f32, f32::MAX, 0.0f32);
        let mut rms = [0.0f64; 9];
        let mut worst = [(0u32, 0.0f64, DVec3::ZERO); 9];
        let mut whirl = [(0u32, 0.0f64); 5];
        let (mut count, mut ends, mut hands_near) = (0.0f64, [0.0f64; 5], 0.0f64);
        for run in 0..runs {
            let event = match play {
                "gesture_walk" => 2.2 + 0.63 * run as f64,
                _ => 2.6 + 0.057 * run as f64,
            };
            let way = steered(play, event, event + window);
            let first = (event / dt) as usize;
            let mut drone = Drone::new(seed + run);
            let mut alive = Alive::new(seed + run);
            let mut was = Moved::default();
            let (mut world, mut rel, mut turn) = (Vec::new(), Vec::new(), Vec::new());
            let (mut flex, mut tips): (Vec<[f32; 4]>, _) = (Vec::new(), [(DVec3::ZERO, false); 2]);
            for (n, m) in way.iter().enumerate() {
                let origin = m.at.extend(m.lift);
                let input = PoseInput { origin, heading: m.heading, velocity: m.vel, ..Default::default() };
                let foot = PlayerFoot { kneel: m.kneel, lift: m.lift as f32, rise: m.rise as f32, ..Default::default() };
                drone.look_round(alive.trunk_turn());
                drone.advance(&ty.rig, &input, &foot, dt as f32);
                let p = drone.bones(&ty.rig);
                let (s, c) = m.heading.to_radians().sin_cos();
                let out = |l: Vec3| DVec3::new(l.x as f64 * c + l.y as f64 * s, -l.x as f64 * s + l.y as f64 * c, l.z as f64);
                let head = p.bones[10].transform_point3(Vec3::new(0.0, 0.0, 1.60));
                let at = [(p.hip[0] + p.hip[1]) * 0.5, p.neck, head, p.elbow[0], p.elbow[1], p.wrist[0], p.wrist[1], p.knee[0], p.knee[1]].map(out);
                // (the way the figure is moved, taken off: as the camera that goes with it sees it)
                rel.push(at.map(|p| p + DVec3::Z * m.lift));
                world.push(at.map(|p| p + origin));
                let yaw = glam::DQuat::from_rotation_z(-m.heading.to_radians());
                turn.push([8, 9, 10, 11, 12].map(|k| yaw * glam::Quat::from_mat3a(&p.bones[k].matrix3).normalize().as_dquat()));
                let elbow = [0, 1].map(|k| {
                    let sh = p.bones[4 + k].transform_point3(ty.rig.shoulder[k]);
                    (p.elbow[k] - sh).angle_between(p.wrist[k] - p.elbow[k]).to_degrees()
                });
                flex.push([p.knee_flex[0], p.knee_flex[1], elbow[0], elbow[1]]);
                // (`J_TRACE=<play>`: its first run, frame by frame)
                if run == std::env::var("J_TRY").ok().and_then(|r| r.parse().ok()).unwrap_or(0) && n + 6 >= first && std::env::var("J_TRACE").is_ok_and(|s| s == play) {
                    let (cue, h, k) = (drone.cue(), (p.hip[0] + p.hip[1]) * 0.5, p.knee_flex);
                    println!("#{:.3} v{:.2} g{:.4} u{:.3} hips {:.3} {:.3} {:.4} | L {} {:.3} {:.3} {:.3} k{:.0} | R {} {:.3} {:.3} {:.3} k{:.0}", n as f64 * dt - event, cue.speed, m.lift, cue.phase, h.x, h.y, h.z,
                        drone.stands(0) as u8, p.ankle[0].x, p.ankle[0].y, p.ankle[0].z, k[0], drone.stands(1) as u8, p.ankle[1].x, p.ankle[1].y, p.ankle[1].z, k[1]);
                }
                for side in 0..2 {
                    let w = out(p.ankle[side]) + origin;
                    let down = drone.stands(side);
                    if n >= first && down && tips[side].1 {
                        slide = slide.max((w - tips[side].0).truncate().length());
                    }
                    tips[side] = (w, down);
                    if n >= first && down {
                        miss = miss.max(p.leg_miss[side]);
                    }
                }
                let moved = m.at - was.at;
                let moved = Vec3::new((moved.x * c - moved.y * s) as f32, (moved.x * s + moved.y * c) as f32, 0.0);
                let mut bones = p.bones;
                alive.pose(
                    ty,
                    &mut bones,
                    &AliveInput {
                        face: FigureInput { dt: dt as f32, ..Default::default() },
                        moved,
                        turned: wrap(m.heading - was.heading).to_radians() as f32,
                        speed: m.vel.length() as f32,
                        floor: true,
                        cue: drone.cue(),
                        ..Default::default()
                    },
                );
                if n > first {
                    root_a = root_a.max((m.vel - was.vel).length() / dt);
                }
                was = *m;
            }
            let from = first.max(3);
            for i in from..rel.len() {
                for k in 0..9 {
                    let d = |s: &[[DVec3; 9]], o: usize| s[i - o][k];
                    v[k] = v[k].max((d(&rel, 0) - d(&rel, 1)).length() / dt);
                    let push = (d(&world, 0) - 2.0 * d(&world, 1) + d(&world, 2)) / dt.powi(2);
                    if push.length() > a[k] {
                        a[k] = push.length();
                        worst[k] = (run, i as f64 * dt - event, push);
                    }
                    let jerk = |s: &[[DVec3; 9]]| (d(s, 0) - 3.0 * d(s, 1) + 3.0 * d(s, 2) - d(s, 3)).length() / dt.powi(3);
                    j[k] = j[k].max(jerk(&world));
                    let r = jerk(&rel);
                    jr[k] = jr[k].max(r);
                    rms[k] += r * r;
                }
                count += 1.0;
                for k in 0..5 {
                    let w = |i: usize| {
                        let q = turn[i][k] * turn[i - 1][k].inverse();
                        let q = if q.w < 0.0 { -q } else { q };
                        q.to_scaled_axis() * (1.0f64.to_degrees() / dt)
                    };
                    om[k] = om[k].max(w(i).length());
                    let push = (w(i) - w(i - 1)).length() / dt;
                    if push > al[k] {
                        (al[k], whirl[k]) = (push, (run, i as f64 * dt - event));
                    }
                }
                if run == std::env::var("J_TRY").ok().and_then(|r| r.parse().ok()).unwrap_or(0) && std::env::var("J_TRACE").is_ok_and(|s| s == play) {
                    let w = |k: usize| (turn[i][k] * turn[i - 1][k].inverse()).to_axis_angle().1.to_degrees() / dt;
                    println!("@{:.3} hands turned L {:.0} R {:.0} | handL {:.3} handR {:.3} elbowR {:.3}", i as f64 * dt - event, w(3), w(4), rel[i][5], rel[i][6], rel[i][4]);
                }
                for k in 0..4 {
                    let (f, rate) = (flex[i][k], (flex[i][k] - flex[i - 1][k]).abs() / dt as f32);
                    if k < 2 {
                        (knee_least, knee_rate) = (knee_least.min(f), knee_rate.max(rate));
                    } else {
                        (elbow_least, elbow_rate) = (elbow_least.min(f), elbow_rate.max(rate));
                    }
                }
            }
            // when each of the chain has come to rest (the last tenth of its way): hips, trunk,
            // head, elbow, hand
            let last = rel.len() - 1;
            let rest = [0, 1, 2, 4, 6].map(|k| {
                let far = |i: usize| (rel[i][k] - rel[last][k]).length();
                let most = (from..last).map(far).fold(0.0, f64::max);
                (from..last).rev().find(|&i| far(i) > 0.12 * most).map_or(0.0, |i| (i - from) as f64 * dt)
            });
            for k in 0..5 {
                ends[k] += rest[k] / runs as f64;
            }
            hands_near += rest.iter().enumerate().any(|(i, x)| rest[..i].iter().any(|y| (x - y).abs() < 0.5 * dt)) as i32 as f64 / runs as f64;
        }
        for (k, w) in worst.iter().enumerate() {
            let _ = writeln!(said, "!{play} {} try {} t={:.3} ({:.0} {:.0} {:.0})", POINTS[k], w.0, w.1, w.2.x, w.2.y, w.2.z);
        }
        for (k, w) in whirl.iter().enumerate() {
            let _ = writeln!(said, "!{play} turn {} try {} t={:.3} {:.0}", TURNS[k], w.0, w.1, al[k]);
        }
        for (k, p) in POINTS.iter().enumerate() {
            let _ = writeln!(said, "{play};v;{p};{:.2}", v[k]);
            let _ = writeln!(said, "{play};accel;{p};{:.1}", a[k]);
            let _ = writeln!(said, "{play};jerk;{p};{:.0}", j[k]);
            let _ = writeln!(said, "{play};jerk_relative;{p};{:.0}", jr[k]);
            let _ = writeln!(said, "{play};jerk_rms;{p};{:.1}", (rms[k] / count).sqrt());
        }
        for (k, p) in TURNS.iter().enumerate() {
            let _ = writeln!(said, "{play};turn;{p};{:.0}", om[k]);
            let _ = writeln!(said, "{play};turn_accel;{p};{:.0}", al[k]);
        }
        for (k, p) in ["hips", "torso", "head", "elbowR", "handR"].iter().enumerate() {
            let _ = writeln!(said, "{play};end;{p};{:.2}", ends[k]);
        }
        let _ = writeln!(said, "{play};together;joints;{hands_near:.2}");
        let _ = writeln!(said, "{play};accel;player;{root_a:.1}");
        let _ = writeln!(said, "{play};slide;mm;{:.2}", slide * 1000.0);
        let _ = writeln!(said, "{play};out_of_reach;mm;{:.2}", miss * 1000.0);
        let _ = writeln!(said, "{play};bend;knee;{knee_least:.1}");
        let _ = writeln!(said, "{play};bend;elbow;{elbow_least:.1}");
        let _ = writeln!(said, "{play};bend_rate;knee;{knee_rate:.0}");
        let _ = writeln!(said, "{play};bend_rate;elbow;{elbow_rate:.0}");
    }
    said
}

use omsi_sim::human::FINGER0;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let ty = HumanType::load(std::path::Path::new(&a[1])).expect("load");
    if a[3] == "measures" {
        let seed = a.get(4).and_then(|s| s.parse().ok()).unwrap_or(7);
        let plays: Vec<_> = PLAYS.into_iter().chain([("gesture_walk", 1.0)]).collect();
        // (six at a time, printed in their order)
        for some in plays.chunks(6) {
            std::thread::scope(|on| {
                let work: Vec<_> = some.iter().map(|&(play, window)| on.spawn({ let ty = &ty; move || measure(ty, seed, play, window) })).collect();
                work.into_iter().for_each(|w| print!("{}", w.join().unwrap()));
            });
        }
        return;
    }
    if a[3] == "rig" {
        println!("{:#?}", ty.rig);
        return;
    }
    if a[3] == "sizes" {
        sizes(&ty);
        return;
    }
    let what = a[3].as_str();
    let (secs, fps, cols): (f64, f64, usize) = (a[4].parse().unwrap(), a[5].parse().unwrap(), a[6].parse().unwrap());
    let view = a.get(7).map_or("side", String::as_str);
    let skip: f64 = std::env::var("OD").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
    let zoom: f32 = std::env::var("ZOOM").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0);
    let frames = ((secs - skip) * fps).round() as usize;
    let rows = frames.div_ceil(cols);
    let mut sheet = Sheet { w: W * cols, rgb: vec![0; W * cols * H * rows * 3] };
    let colours: Vec<Vec<Vec3>> = ty
        .meshes
        .iter()
        .map(|m| {
            m.materials
                .iter()
                .map(|t| {
                    let n = t.texture.to_ascii_lowercase();
                    if n.contains("hair") {
                        Vec3::new(0.80, 0.82, 0.86)
                    } else if n.contains("glow") || n.contains("band") {
                        Vec3::new(0.95, 0.75, 0.10)
                    } else if n.contains("black") || n.contains("visor") || n.contains("metal") {
                        Vec3::new(0.16, 0.16, 0.19)
                    } else if n.contains("coat") {
                        Vec3::new(0.27, 0.28, 0.34)
                    } else {
                        Vec3::new(0.86, 0.87, 0.90)
                    }
                })
                .collect()
        })
        .collect();
    let (yaw, pitch): (f32, f32) = match view {
        "front" => (180.0, 4.0),
        "back" => (0.0, 4.0),
        "quarter" => (145.0, 8.0),
        "top" => (90.0, 80.0),
        v => match v.split_once(':') {
            Some((yaw, pitch)) => (yaw.parse().expect("yaw"), pitch.parse().expect("pitch")),
            None => (90.0, 2.0),
        },
    };
    let deep = std::env::var_os("J_OVERLAP").is_some();
    let mut drone = Drone::new(7);
    let mut alive = Alive::new(7);
    let sub = 60.0;
    let dt = 1.0 / sub;
    let mut k = 0;
    let (mut was, mut slid, mut worst, mut miss) = (None::<(DVec2, f64)>, 0.0f64, 0.0f64, 0.0f32);
    let mut miss_at = (0.0, 0.0, 0, false);
    let mut tips = [(DVec3::ZERO, false); 2];
    let (mut pos, mut nrm) = (Vec::new(), Vec::new());
    let played = (PLAYS.iter().any(|p| p.0 == what) || what == "gesture_walk").then(|| steered(what, 1.6, secs + 0.1));
    for n in 0..(secs * sub) as usize {
        let t = n as f64 * dt;
        let (at, heading, speed, lift, rise, kneel) = match &played {
            Some(p) => (p[n].at, p[n].heading, p[n].vel.length(), p[n].lift, p[n].rise, p[n].kneel),
            None => way(what, t),
        };
        let (s, c) = heading.to_radians().sin_cos();
        let velocity = match what {
            "side" => DVec2::X * speed,
            "back" => DVec2::NEG_Y * speed,
            "slant" => DVec2::new(0.707, 0.707) * speed,
            _ => DVec2::new(s, c) * speed,
        };
        let origin = DVec3::new(at.x, at.y, lift);
        let input = PoseInput { origin, heading, velocity, ..Default::default() };
        let foot = PlayerFoot { kneel, lift: lift as f32, rise: rise as f32, ..Default::default() };
        drone.look_round(alive.trunk_turn());
        drone.advance(&ty.rig, &input, &foot, dt as f32);
        let posed = drone.bones(&ty.rig);
        assert!(posed.ok, "bad pose at {t}");
        let mut bones = posed.bones;
        // what stands must not slide
        for side in 0..2 {
            let l = posed.ankle[side];
            let w = origin + DVec3::new(l.x as f64 * c + l.y as f64 * s, -l.x as f64 * s + l.y as f64 * c, l.z as f64);
            let down = drone.stands(side);
            if down && tips[side].1 {
                let d = (w - tips[side].0).truncate().length();
                slid += d;
                worst = worst.max(d);
            }
            tips[side] = (w, down);
            if posed.leg_miss[side] > miss {
                miss = posed.leg_miss[side];
                miss_at = (t, drone.cue().phase, side, down);
            }
        }
        let (moved, turned) = was.map_or((DVec2::ZERO, 0.0), |(p, h)| (at - p, heading - h));
        let moved = Vec3::new((moved.x * c - moved.y * s) as f32, (moved.x * s + moved.y * c) as f32, 0.0);
        was = Some((at, heading));
        alive.pose(
            &ty,
            &mut bones,
            &AliveInput {
                face: FigureInput { dt: dt as f32, ..Default::default() },
                moved,
                turned: (turned as f32).to_radians(),
                speed: speed as f32,
                floor: true,
                cue: drone.cue(),
                ..Default::default()
            },
        );
        if t < skip || (t - skip) * fps < k as f64 || k >= frames {
            continue;
        }
        let (x0, y0) = (k % cols * W, k / cols * H);
        k += 1;
        let mut z = vec![f32::MAX; W * H];
        let turn = if what == "turn" || what == "circle" { heading as f32 } else { 0.0 };
        let (sy, cy) = (yaw - turn).to_radians().sin_cos();
        let (sp, cp) = pitch.to_radians().sin_cos();
        let scale = H as f32 / 1.98 * zoom;
        let mid = std::env::var("SRODEK").ok().and_then(|v| v.parse().ok()).unwrap_or(0.93f32);
        let see = |p: Vec3| {
            let p = Vec3::new(p.x, p.y, p.z + lift as f32);
            let (x, d) = (p.x * cy - p.y * sy, p.x * sy + p.y * cy);
            let (y, d) = ((p.z - mid) * cp + d * sp, d * cp - (p.z - mid) * sp);
            Vec3::new(W as f32 * 0.5 + x * scale, H as f32 * 0.5 - y * scale, d)
        };
        // the floor, a line every half metre
        for j in 0..H {
            for i in 0..W {
                let o = ((y0 + j) * sheet.w + x0 + i) * 3;
                let g = if i == 0 || j == 0 { 90 } else { 52 };
                sheet.rgb[o..o + 3].copy_from_slice(&[g, g + 4, g + 10]);
            }
        }
        for i in -14..=14 {
            let y = (i as f64 * 0.25 - at.y.rem_euclid(0.25)) as f32;
            for j in 0..120 {
                let p = see(Vec3::new(j as f32 * 0.005 - 0.3, y, -lift as f32));
                put(&mut sheet, x0, y0, p, [95, 100, 110]);
            }
        }
        let mut parts: Vec<Part> = PARTS.iter().map(|_| Part::default()).collect();
        for (mi, m) in ty.meshes.iter().enumerate() {
            skin(m, &bones, &mut pos, &mut nrm);
            if deep {
                let of: Vec<Option<usize>> = m.skin.iter().map(part_of).collect();
                for (p, k) in pos.iter().zip(&of) {
                    if let Some(k) = *k {
                        parts[k].points.push(*p);
                    }
                }
                for t in m.data.indices.chunks_exact(3) {
                    if let Some(k) = of[t[0] as usize].filter(|k| t.iter().all(|i| of[*i as usize] == Some(*k))) {
                        parts[k].faces.push([pos[t[0] as usize], pos[t[1] as usize], pos[t[2] as usize]]);
                    }
                }
            }
            let tris = m.data.ranges.iter().flat_map(|&(first, count, slot)| {
                m.data.indices[first as usize..(first + count) as usize].chunks_exact(3).map(move |t| ([t[0], t[1], t[2]], slot))
            });
            for (tri, slot) in tris {
                let c = colours[mi].get(slot as usize).copied().unwrap_or(Vec3::splat(0.7));
                let v = tri.map(|i| see(pos[i as usize]));
                let nr = tri.iter().map(|i| nrm[*i as usize]).sum::<Vec3>().normalize_or_zero();
                let toward = Vec3::new(nr.x * cy - nr.y * sy, nr.z, -(nr.x * sy + nr.y * cy));
                let l = 0.35 + 0.65 * toward.dot(Vec3::new(-0.35, 0.62, 0.70)).max(0.0);
                let col = (c * l * 255.0).clamp(Vec3::ZERO, Vec3::splat(255.0));
                fill(&mut sheet, &mut z, x0, y0, v, [col.x as u8, col.y as u8, col.z as u8]);
            }
        }
        if deep {
            // (the skirt is open below: a floor in it, or nothing would be inside)
            let rim = |i: i32| {
                let a = i as f32 / 12.0 * std::f32::consts::PI;
                bones[8].transform_point3(Vec3::new(0.134 * a.cos(), 0.007 + 0.112 * a.sin(), 0.782))
            };
            let mid = bones[8].transform_point3(Vec3::new(0.0, 0.007, 0.782));
            parts[0].faces.extend((0..24).map(|i| [mid, rim(i + 1), rim(i)]));
            let e = posed.elbow.map(|p| format!("({:.3} {:.3} {:.3})", p.x, p.y, p.z)).join(" ");
            let w = posed.wrist.map(|p| format!("({:.3} {:.3} {:.3})", p.x, p.y, p.z)).join(" ");
            println!("t={t:.2} elbows {e} wrists {w}");
            // how far off each digit's three segments are (less than 0: in it)
            for side in 0..2 {
                let mut digits = vec![Vec::new(); 13];
                for m in &ty.meshes {
                    skin(m, &bones, &mut pos, &mut nrm);
                    for (p, inf) in pos.iter().zip(&m.skin) {
                        let slot = inf.slot[0] as usize;
                        if slot >= FINGER0 && (slot - FINGER0) / 12 == side {
                            digits[(slot - FINGER0) % 12].push(*p);
                        } else if slot == 11 + side {
                            digits[12].push(*p);
                        }
                    }
                }
                for on in [0, 2 - side, 4 - side] {
                    let far = digits.iter().map(|d| format!("{:.0}", parts[on].off(d) * 1000.0)).collect::<Vec<_>>();
                    let far = far.chunks(3).map(|c| c.join("/")).collect::<Vec<_>>().join("  ");
                    println!("  fingers {} from {}: {far}", ["L", "R"][side], PARTS[on]);
                }
            }
            for (a, b) in PAIRS {
                let (d, n, at) = parts[a].within(&parts[b]);
                if n > 0 {
                    println!("  {} in {}: {:.1} mm, {n} of {} points, deepest at ({:.3} {:.3} {:.3})", PARTS[a], PARTS[b], d * 1000.0, parts[a].points.len(), at.x, at.y, at.z);
                }
            }
        }
    }
    let mut out = format!("P6\n{} {}\n255\n", sheet.w, sheet.rgb.len() / 3 / sheet.w).into_bytes();
    out.extend_from_slice(&sheet.rgb);
    std::fs::write(&a[2], out).expect("write");
    println!("{what}: slid {slid:.4} m in all, {worst:.5} m at most in a frame; out of reach {miss:.4} m {miss_at:?}");
}

fn put(s: &mut Sheet, x0: usize, y0: usize, p: Vec3, c: [u8; 3]) {
    if p.x >= 0.0 && p.y >= 0.0 && (p.x as usize) < W && (p.y as usize) < H {
        let o = ((y0 + p.y as usize) * s.w + x0 + p.x as usize) * 3;
        s.rgb[o..o + 3].copy_from_slice(&c);
    }
}

fn fill(s: &mut Sheet, z: &mut [f32], x0: usize, y0: usize, v: [Vec3; 3], c: [u8; 3]) {
    let [a, b, d] = v.map(|p| Vec2::new(p.x, p.y));
    let area = (b - a).perp_dot(d - a);
    if area.abs() < 1e-6 {
        return;
    }
    let lo = a.min(b).min(d).floor().max(Vec2::ZERO);
    let hi = a.max(b).max(d).ceil().min(Vec2::new(W as f32 - 1.0, H as f32 - 1.0));
    for y in lo.y as usize..=hi.y.max(0.0) as usize {
        for x in lo.x as usize..=hi.x.max(0.0) as usize {
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
            let w = [(b - p).perp_dot(d - p) / area, (d - p).perp_dot(a - p) / area, (a - p).perp_dot(b - p) / area];
            if w.iter().any(|w| *w < 0.0) {
                continue;
            }
            let depth = w[0] * v[0].z + w[1] * v[1].z + w[2] * v[2].z;
            if depth < z[y * W + x] {
                z[y * W + x] = depth;
                let o = ((y0 + y) * s.w + x0 + x) * 3;
                s.rgb[o..o + 3].copy_from_slice(&c);
            }
        }
    }
}

/// What the figure is made of, as far as its arms could go into it.
const PARTS: [&str; 10] = ["body", "upper arm L", "upper arm R", "forearm L", "forearm R", "hand L", "hand R", "hair", "tail", "thighs"];
/// Which part must not be in which.
const PAIRS: [(usize, usize); 21] = [
    (1, 0), (2, 0), (3, 0), (4, 0), (5, 0), (6, 0), (5, 9), (6, 9),
    (5, 2), (6, 1), (3, 4), (4, 3), (5, 4), (6, 3), (3, 2), (4, 1), (5, 6), (6, 5), (1, 7), (2, 7), (8, 3),
];

/// How wide and deep the body is by height, how thick the arm along its length, the hand.
fn sizes(ty: &HumanType) {
    let mut parts: Vec<Part> = PARTS.iter().map(|_| Part::default()).collect();
    for m in &ty.meshes {
        for (p, inf) in m.data.positions.iter().zip(&m.skin) {
            if let Some(k) = part_of(inf) {
                parts[k].points.push(*p);
            }
        }
    }
    let span = |it: &mut dyn Iterator<Item = f32>| it.fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
    for k in (0..24).rev() {
        let (lo, hi) = (0.74 + 0.02 * k as f32, 0.76 + 0.02 * k as f32);
        let row: Vec<Vec3> = parts[0].points.iter().copied().filter(|p| (lo..hi).contains(&p.z) && p.x.abs() < 0.2).collect();
        let (x, y) = (span(&mut row.iter().map(|p| p.x)), span(&mut row.iter().map(|p| p.y)));
        let mid = span(&mut row.iter().filter(|p| p.x.abs() < 0.03).map(|p| p.y));
        println!("body z {lo:.2}: x {:.3} .. {:.3}  y {:.3} .. {:.3}  in the middle {:.3} .. {:.3}", x.0, x.1, y.0, y.1, mid.0, mid.1);
    }
    for (name, k) in [("upper arm R", 2), ("forearm R", 4), ("hand R", 6)] {
        for i in 0..30 {
            let (lo, hi) = (0.14 + 0.02 * i as f32, 0.16 + 0.02 * i as f32);
            let row: Vec<Vec3> = parts[k].points.iter().copied().filter(|p| (lo..hi).contains(&p.x)).collect();
            if !row.is_empty() {
                let (y, z) = (span(&mut row.iter().map(|p| p.y)), span(&mut row.iter().map(|p| p.z - ty.rig.wrist[1].z)));
                println!("{name} x {lo:.2}: y {:.3} .. {:.3}  z {:.3} .. {:.3}", y.0, y.1, z.0, z.1);
            }
        }
    }
}

fn part_of(inf: &omsi_sim::human::Influence) -> Option<usize> {
    let k = (0..inf.n.max(1) as usize).max_by(|a, b| inf.weight[*a].total_cmp(&inf.weight[*b]))?;
    use omsi_sim::human::{HAIR0, TAIL0};
    match inf.slot[k] as usize {
        0 | 1 => Some(9),
        8 | 9 => Some(0),
        s @ 4..=7 => Some(s - 3),
        s @ 11..=12 => Some(s - 6),
        s if s >= FINGER0 => Some(5 + (s - FINGER0) / 12),
        s if s >= HAIR0 => Some(7),
        s if s >= TAIL0 => Some(8),
        _ => None,
    }
}

#[derive(Default)]
struct Part {
    points: Vec<Vec3>,
    faces: Vec<[Vec3; 3]>,
}

impl Part {
    /// How far the nearest of `points` is from it (m); inside it, how deep the deepest is, less than 0.
    fn off(&self, points: &[Vec3]) -> f32 {
        let of = Part { points: points.to_vec(), ..Default::default() };
        let (deep, n, _) = of.within(self);
        if n > 0 {
            return -deep;
        }
        points.iter().step_by(3).map(|p| self.faces.iter().map(|f| apart(*p, f)).fold(f32::MAX, f32::min)).fold(f32::MAX, f32::min).sqrt()
    }

    /// How deep its points are inside `of` at most, how many are, and where the deepest is.
    fn within(&self, of: &Part) -> (f32, usize, Vec3) {
        let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
        for p in of.faces.iter().flatten() {
            (lo, hi) = (lo.min(*p), hi.max(*p));
        }
        let (mut most, mut count, mut at) = (0.0f32, 0, Vec3::ZERO);
        for p in self.points.iter().filter(|p| p.cmpge(lo).all() && p.cmple(hi).all()) {
            // (how often the faces go round it)
            let round: f32 = of
                .faces
                .iter()
                .map(|f| {
                    let [a, b, c] = f.map(|v| v - *p);
                    let (x, y, z) = (a.length(), b.length(), c.length());
                    2.0 * a.dot(b.cross(c)).atan2(x * y * z + a.dot(b) * z + b.dot(c) * x + c.dot(a) * y)
                })
                .sum::<f32>()
                / (4.0 * std::f32::consts::PI);
            if round.abs() < 0.5 {
                continue;
            }
            let d = of.faces.iter().map(|f| apart(*p, f)).fold(f32::MAX, f32::min).sqrt();
            count += 1;
            if d > most {
                (most, at) = (d, *p);
            }
        }
        (most, count, at)
    }
}

/// The square of how far a point is from a triangle.
fn apart(p: Vec3, [a, b, c]: &[Vec3; 3]) -> f32 {
    let n = (*b - *a).cross(*c - *a);
    let inside = [(a, b), (b, c), (c, a)].iter().all(|(u, v)| n.dot((**v - **u).cross(p - **u)) >= 0.0);
    if inside && n.length_squared() > 1e-14 {
        return (p - *a).dot(n).powi(2) / n.length_squared();
    }
    let edge = |u: Vec3, v: Vec3| {
        let e = v - u;
        let t = ((p - u).dot(e) / e.length_squared().max(1e-12)).clamp(0.0, 1.0);
        (p - u - e * t).length_squared()
    };
    edge(*a, *b).min(edge(*b, *c)).min(edge(*c, *a))
}
