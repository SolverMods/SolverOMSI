//! Writes what a figure's face does over time to a table: the jaw, the lips, the lids, the
//! gaze and the head's own turn, frame by frame, without the game (to measure its movement).
//!   face_trace <out.csv> <what> <seconds> <seed> <frames a second> [loudness.txt]
//! what: rest (on foot, nobody near), seen (a camera before it), talk (it says what the file
//! has: the loudness every 20 ms, a line each, `-` for nobody talking), drive.
//! (`J_FACE=tour` in the environment: every look, one after the other.)

use glam::{Affine3A, EulerRot, Quat, Vec2, Vec3};
use omsi_sim::human::SLOTS;
use omsi_sim::human::face::Channel;
use omsi_sim::human::figure::{Figure, FigureInput, FigureRig, Seen};
use std::io::Write;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let what = a[2].as_str();
    let (secs, seed, fps): (f32, u64, f32) = (a[3].parse().unwrap(), a[4].parse().unwrap(), a[5].parse().unwrap());
    let said: Vec<Option<f32>> = a.get(6).map_or(Vec::new(), |f| {
        std::fs::read_to_string(f).expect("the loudness").lines().map(|l| l.trim().parse().ok()).collect()
    });
    let rig = FigureRig { eyes: Vec3::new(0.0, 0.15, 1.41), lamps: Vec3::new(0.0, 0.0, 1.6), head: Vec3::new(0.0, 0.0, 1.4), tip: Vec3::ZERO, tip_slot: 0, tip_lit: true };
    let mut f = Figure::new(seed);
    let mut out = std::io::BufWriter::new(std::fs::File::create(&a[1]).expect("the table"));
    writeln!(out, "t,look,loud,jaw,smile_l,smile_r,frown,press,pucker,teeth,side,open_l,open_r,slant,gaze_x,gaze_y,nod,turn,tilt,shine").unwrap();
    // (awake and settled before anything is written)
    let before = 4.0;
    for n in 0..((secs + before) * fps) as usize {
        let t = n as f32 / fps - before;
        let talking = if what == "talk" && t >= 0.0 { said.get((t * 50.0) as usize).copied().flatten() } else { None };
        let seen = (what == "seen" || what == "talk").then_some(Seen { at: Vec2::new(10.0, 2.0), round: 10.0, far: 2.2 });
        let driving = (what == "drive").then_some((9.0, Vec2::ZERO));
        f.advance(&FigureInput { dt: 1.0 / fps, hour: 12.0, talking, seen, driving, ..Default::default() });
        if t < 0.0 {
            continue;
        }
        let m = f.mouth();
        let c = |c: Channel| m[c as usize];
        let v = f.look(&rig, &[Affine3A::IDENTITY; SLOTS], Quat::IDENTITY);
        let open = |e: usize| v[2 + e * 3][3] * (1.0 - v[3 + e * 3][0]) * (1.0 - v[3 + e * 3][2]);
        let (z, x, y) = f.head().to_euler(EulerRot::ZXY);
        writeln!(
            out,
            "{t:.4},{:?},{:.3},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4}",
            f.current(),
            talking.unwrap_or(-1.0),
            c(Channel::JawOpen),
            c(Channel::SmileL),
            c(Channel::SmileR),
            c(Channel::FrownL),
            c(Channel::PressL),
            c(Channel::Pucker),
            c(Channel::Funnel),
            c(Channel::NoseSneerR) - c(Channel::NoseSneerL),
            open(0),
            open(1),
            v[3][1],
            (v[2][0] + v[5][0]) * 0.5 / 0.017,
            (v[2][1] + v[5][1]) * 0.5 / 0.011,
            x.to_degrees(),
            -z.to_degrees(),
            y.to_degrees(),
            v[13][3],
        )
        .unwrap();
    }
}
