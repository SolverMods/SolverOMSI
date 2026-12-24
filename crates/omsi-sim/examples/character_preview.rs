//! Moves a character (a `.hum` with a `character.json` beside it) through a scene and writes
//! every frame's skinned mesh, for `character/preview/render_preview.py` to draw as a contact
//! sheet, or measures how long that takes.
//!
//! usage: character_preview <folder> <scenario> <fps> <seconds> <out.bin> [warm-up seconds]
//!        character_preview <folder> bench
//!        character_preview <folder> measure [scenario...]
//!        character_preview <folder> pose <scenario> <out.json>
//!
//! Scenarios: stand, gesture:<name> (walking for one that belongs there), idle (with gestures as
//! they come), walk[:<gait>], brisk[:<gait>], run[:<gait>], go (standing, off at a run and back
//! to a stand), stop, turn, sit[:<coil>], wait[:<coil>] (at the wheel of a bus that stands),
//! drive[:<coil>], sitdown[:<coil>] (and up again), ride (standing in a bus that sets off, bends and
//! brakes), shock. Beside `<out.bin>` a `<out.bin>.json` says what is in it.

use glam::{DVec2, DVec3, Quat, Vec3};
use omsi_sim::human::character::{Bus, Character, CharacterInput, CharacterState};
use omsi_sim::human::{Activity, HumanType, PoseInput};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// The hip joints over the floor on the seat (m), as in many a cab.
const SEAT: f32 = 0.52;
/// The steering wheel: its middle seen from between the hip joints, its tilt from lying flat
/// (degrees), radius and the rim's own radius (m).
const WHEEL: Vec3 = Vec3::new(0.0, 0.47, 0.36);
const TILT: f32 = 28.0;
const RIM: f32 = 0.225;
const TUBE: f32 = 0.016;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!(
            "usage: character_preview <folder> <scenario>|bench <fps> <seconds> <out.bin> [warm-up seconds]"
        );
        std::process::exit(2);
    }
    let folder = PathBuf::from(&args[0]);
    let hum = std::fs::read_dir(&folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("hum")));
    let Some(hum) = hum else {
        panic!("no .hum in {}", folder.display())
    };
    let ty = HumanType::load(&hum).unwrap_or_else(|e| panic!("{e:#}"));
    let Some(ch) = ty.character.clone() else {
        panic!("{} is not a character", hum.display())
    };
    println!(
        "{} joints, gestures: {:?}, coils: {:?}",
        ch.joints().len(),
        ch.gestures().collect::<Vec<_>>(),
        ch.coils().collect::<Vec<_>>()
    );
    if args[1] == "bench" {
        bench(&ty, &ch);
        return;
    }
    if args[1] == "pose" && args.len() > 3 {
        pose(&ch, &args[2], Path::new(&args[3]));
        return;
    }
    if args[1] == "measure" {
        for s in if args.len() > 2 {
            args[2..].to_vec()
        } else {
            ["stand", "walk", "run"].map(String::from).to_vec()
        } {
            measure(&ch, &s);
        }
        return;
    }
    let number = |k: usize, d: f32| args.get(k).and_then(|s| s.parse::<f32>().ok()).unwrap_or(d);
    let (fps, seconds) = (number(2, 30.0).max(1.0), number(3, 4.0));
    let out = args.get(4).cloned().unwrap_or_else(|| "preview.bin".into());
    preview(
        &ty,
        &ch,
        &args[1],
        fps,
        seconds,
        number(5, 3.0),
        Path::new(&out),
    );
}

/// One moment of a scenario.
struct Scene<'a> {
    kind: &'a str,
    option: Option<&'a str>,
    place: DVec3,
    heading: f64,
    speed: f64,
    theta: f32,
    elbows: Option<[Vec3; 2]>,
}

impl<'a> Scene<'a> {
    fn new(scenario: &'a str) -> Scene<'a> {
        let (kind, option) = match scenario.split_once(':') {
            Some((a, b)) => (a, Some(b)),
            None => (scenario, None),
        };
        Scene {
            kind,
            option,
            place: DVec3::ZERO,
            heading: 0.0,
            speed: 0.0,
            theta: 0.0,
            elbows: None,
        }
    }

    /// Move on; `t` counts from the end of the warm-up (negative within it).
    fn step(&mut self, ch: &Character, t: f32, dt: f32) -> CharacterInput<'a> {
        let (speed, turn) = match self.kind {
            "walk" => (1.4, 0.0),
            "brisk" => (2.0, 0.0),
            "gesture" if self.option.is_some_and(|n| n.starts_with("walk")) => (1.4, 0.0),
            "go" => (if (0.4..3.0).contains(&t) { 3.8 } else { 0.0 }, 0.0),
            "run" => (3.8, 0.0),
            "stop" => (if t < 1.2 { 3.8 } else { 0.0 }, 0.0),
            "turn" => (
                if (0.5..3.0).contains(&t) { 1.4 } else { 0.0 },
                if (0.5..1.5).contains(&t) || t > 3.4 && t < 4.4 {
                    170.0
                } else {
                    0.0
                },
            ),
            _ => (0.0, 0.0),
        };
        // (a person takes a moment to get going and to stop)
        let most = if speed > self.speed { 5.0 } else { 7.0 } * dt as f64;
        self.speed += (speed - self.speed).clamp(-most, most);
        self.heading += turn * dt as f64;
        let h = self.heading.to_radians();
        let v = DVec2::new(h.sin(), h.cos()) * self.speed;
        self.place += (v * dt as f64).extend(0.0);
        let mut input = CharacterInput {
            pose: PoseInput {
                activity: if self.speed > 0.05 {
                    Activity::Walk
                } else {
                    Activity::Stand
                },
                origin: self.place,
                heading: self.heading,
                velocity: v,
                ..Default::default()
            },
            gestures: ["idle", "wait", "ride"].contains(&self.kind),
            ..Default::default()
        };
        if ["walk", "brisk", "run"].contains(&self.kind) {
            input.gait = self.option;
        }
        input.face.hour = 12.0;
        input.face.walking = self.speed > 0.1;
        if self.kind == "ride" {
            let on = |from: f32, to: f32| smooth((t - from) / 0.6) * (1.0 - smooth((t - to) / 0.6));
            input.bus = Bus::Moving;
            input.pose.hold = 0.6;
            input.accel = Vec3::new(2.2 * on(4.0, 6.5), 1.3 * on(0.5, 2.5) - 3.0 * on(8.0, 10.0), 0.0);
        }
        if self.kind == "shock" {
            input.shock = (1.4 - t).clamp(0.0, 1.0) * (t > 0.0) as u8 as f32;
        }
        if ["sit", "drive", "wait"].contains(&self.kind)
            || self.kind == "sitdown" && (0.3..4.0).contains(&t)
        {
            let hip = Vec3::new(0.0, -0.34 + 0.03, SEAT);
            input.pose.activity = Activity::Sit;
            input.pose.seat = Some(Vec3::new(0.0, -0.34, SEAT - ch.rig().seat_lift));
            input.pose.seat_pelvis = Some(hip);
            input.pose.look = Some(Vec3::new(0.0, 20.0, 1.3));
            input.coil = self.option;
            input.bus = Bus::Standing;
        }
        if self.kind == "drive" || self.kind == "wait" {
            self.theta = if self.kind == "drive" {
                38.0 * (t * 1.3).sin()
            } else {
                0.0
            };
            let hip = Vec3::new(0.0, -0.31, SEAT);
            let (centre, axis) = (hip + WHEEL, axis());
            let up = (Vec3::Z - axis * axis.z).normalize();
            let right = up.cross(axis);
            let (mut grips, mut frames) = ([Vec3::ZERO; 2], [(Vec3::Y, Vec3::NEG_Z); 2]);
            for k in 0..2 {
                // the right hand lets go once and takes the rim again further up
                let again = k == 1 && self.kind == "drive";
                let shift = if again {
                    smooth((t - 2.0) / 0.5) * -25.0
                } else {
                    0.0
                };
                let lift = if again {
                    (smooth((t - 2.0) / 0.25) * (1.0 - smooth((t - 2.25) / 0.25))).max(0.0)
                } else {
                    0.0
                };
                input.grip_open[k] = lift;
                let a = ([-70.0, 70.0][k] + self.theta + shift).to_radians();
                let radial = up * a.cos() + right * a.sin();
                let along = right * a.cos() - up * a.sin();
                let tube = centre + radial * RIM + (axis * 0.85 + radial * 0.3) * 0.05 * lift;
                let elbow = self
                    .elbows
                    .map(|e| e[k])
                    .unwrap_or(hip + Vec3::new([-0.25, 0.25][k], 0.1, 0.2));
                let fore = (tube - elbow).normalize();
                // (as `omsi-scene`'s driver turns the fist round the rim)
                let proj = fore - along * along.dot(fore);
                let roll = proj.dot(-axis).atan2(proj.dot(radial)).clamp(-0.5, 2.0);
                let roll = 0.52 + (roll - 0.52) * smooth((proj.length() - 0.2) / 0.4);
                let across = radial * roll.cos() - axis * roll.sin();
                let angle = across.dot(fore).clamp(-1.0, 1.0).acos();
                let dir = across
                    .lerp(fore, (0.7 / angle.max(0.7)).min(1.0))
                    .normalize();
                let palm = dir.cross(along).normalize();
                grips[k] = ch.wrist_for(k, tube, dir, palm, TUBE);
                frames[k] = (dir, palm);
            }
            input.pose.grips = Some(grips);
            input.pose.grip_frames = Some(frames);
            input.grip_bar = TUBE;
            input.bus = if self.kind == "drive" {
                Bus::Moving
            } else {
                Bus::Standing
            };
            if self.kind == "wait" {
                input.pose.look = None;
            }
        }
        input
    }
}

/// The wheel's axis, towards the driver.
fn axis() -> Vec3 {
    Quat::from_rotation_x(TILT.to_radians()) * Vec3::Z
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn preview(
    ty: &HumanType,
    ch: &Character,
    scenario: &str,
    fps: f32,
    seconds: f32,
    warm: f32,
    out: &Path,
) {
    let mut state = CharacterState::new(ch, 7);
    let mut scene = Scene::new(scenario);
    // (simulated at 60 frames a second whatever is written)
    let per = (60.0 / fps).round().max(1.0) as usize;
    let dt = 1.0 / (fps * per as f32);
    let mut t = -warm;
    while t < 0.0 {
        let input = scene.step(ch, t, dt);
        state.advance(ch, &input, dt);
        scene.elbows = state.posed().map(|p| p.elbow);
        t += dt;
    }
    if scene.kind == "gesture" && !state.play(ch, scene.option.unwrap_or("")) {
        panic!("no gesture {:?}", scene.option);
    }
    let frames = (seconds * fps) as usize;
    let mut bin: Vec<u8> = Vec::new();
    let mut info = Vec::new();
    let (mut pos, mut nrm) = (Vec::new(), Vec::new());
    for _ in 0..frames {
        for _ in 0..per {
            let input = scene.step(ch, t, dt);
            state.advance(ch, &input, dt);
            scene.elbows = state.posed().map(|p| p.elbow);
            t += dt;
        }
        for k in 0..ty.meshes.len() {
            state.skin(ch, k, &mut pos, &mut nrm);
            for p in &pos {
                for c in p.to_array() {
                    bin.extend_from_slice(&c.to_le_bytes());
                }
            }
        }
        let planted = [state.pose().planted(0), state.pose().planted(1)];
        info.push(format!("{{\"t\":{t:.3},\"x\":{:.4},\"y\":{:.4},\"heading\":{:.2},\"planted\":{planted:?},\"theta\":{:.2}}}", scene.place.x, scene.place.y, scene.heading, scene.theta));
    }
    let vertices: usize = ty.meshes.iter().map(|m| m.data.positions.len()).sum();
    let (mut faces, mut mats, mut uvs, mut materials) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut base = 0u32;
    for (k, m) in ty.meshes.iter().enumerate() {
        for &(first, count, slot) in &m.data.ranges {
            faces.extend(
                m.data.indices[first as usize..(first + count) as usize]
                    .iter()
                    .map(|i| i + base),
            );
            mats.extend(std::iter::repeat_n(
                materials.len() as u32 + slot,
                count as usize / 3,
            ));
        }
        uvs.extend(m.data.uvs.iter().flat_map(|u| u.to_array()));
        for (s, mat) in m.materials.iter().enumerate() {
            // (a picture packed into the model is written out for Blender to read)
            let mut file = omsi_cfg::model_texture(&mat.texture).unwrap_or_default();
            if let Some(b) = omsi_cfg::vfs::read(&file).ok().filter(|_| !file.is_file()) {
                file = std::env::temp_dir().join(file.file_name().unwrap_or_default());
                let _ = std::fs::write(&file, b);
            }
            let glow = ch.emissive(k).get(s).copied().unwrap_or(false);
            materials.push(format!(
                "{{\"texture\":{:?},\"glow\":{glow}}}",
                file.display().to_string().replace('\\', "/")
            ));
        }
        base += m.data.positions.len() as u32;
    }
    let mut f = std::io::BufWriter::new(std::fs::File::create(out).expect("cannot write"));
    f.write_all(&bin).unwrap();
    f.write_all(
        &faces
            .iter()
            .flat_map(|i| i.to_le_bytes())
            .collect::<Vec<u8>>(),
    )
    .unwrap();
    f.write_all(
        &mats
            .iter()
            .flat_map(|i| i.to_le_bytes())
            .collect::<Vec<u8>>(),
    )
    .unwrap();
    f.write_all(
        &uvs.iter()
            .flat_map(|i| i.to_le_bytes())
            .collect::<Vec<u8>>(),
    )
    .unwrap();
    f.flush().unwrap();
    let props = match scene.kind {
        "drive" | "wait" => {
            let (c, a) = (Vec3::new(0.0, -0.31, SEAT) + WHEEL, axis());
            format!(
                "{{\"seat\":{:.3},\"wheel\":{{\"centre\":[{},{},{}],\"axis\":[{},{},{}],\"radius\":{RIM},\"tube\":{TUBE}}}}}",
                SEAT, c.x, c.y, c.z, a.x, a.y, a.z
            )
        }
        "sit" => format!("{{\"seat\":{SEAT:.3}}}"),
        _ => "{}".into(),
    };
    let names: Vec<&str> = ch.joints().iter().map(|j| j.name.as_str()).collect();
    let owner: Vec<usize> = (0..ty.meshes.len())
        .flat_map(|k| ch.vertex_joints(k))
        .collect();
    let json = format!(
        "{{\"scenario\":{scenario:?},\"fps\":{fps},\"frames\":{frames},\"vertices\":{vertices},\"triangles\":{},\"materials\":[{}],\"props\":{props},\"joints\":{names:?},\"owner\":{owner:?},\"info\":[{}]}}",
        faces.len() / 3,
        materials.join(","),
        info.join(",")
    );
    std::fs::write(format!("{}.json", out.display()), json).unwrap();
    println!(
        "{scenario}: {frames} frames of {vertices} vertices in {}",
        out.display()
    );
}

/// How long a frame takes, walking and at the wheel.
fn bench(ty: &HumanType, ch: &Character) {
    let vertices: usize = ty.meshes.iter().map(|m| m.data.positions.len()).sum();
    for scenario in ["stand", "walk", "run", "ride", "sit", "wait", "drive"] {
        let mut state = CharacterState::new(ch, 3);
        let mut scene = Scene::new(scenario);
        let dt = 1.0 / 60.0;
        let (mut think, mut skin, mut worst) = (0.0f64, 0.0f64, 0.0f64);
        let (mut pos, mut nrm) = (Vec::new(), Vec::new());
        let n = 1500;
        for i in 0..n + 60 {
            let input = scene.step(ch, i as f32 * dt, dt);
            let a = Instant::now();
            state.advance(ch, &input, dt);
            let b = Instant::now();
            for k in 0..ty.meshes.len() {
                state.skin(ch, k, &mut pos, &mut nrm);
            }
            let c = Instant::now();
            scene.elbows = state.posed().map(|p| p.elbow);
            if i >= 60 {
                think += (b - a).as_secs_f64();
                skin += (c - b).as_secs_f64();
                worst = worst.max((c - a).as_secs_f64());
            }
        }
        println!(
            "{scenario:6} {vertices} vertices: advance {:.3} ms, skin {:.3} ms, slowest frame {:.3} ms",
            think / n as f64 * 1e3,
            skin / n as f64 * 1e3,
            worst * 1e3
        );
    }
}

/// How far the end of the tail goes within about a stride, from the middle to the most, and where
/// it is on the whole: numbers to set the springs by without looking at a picture each time.
fn measure(ch: &Character, scenario: &str) {
    let Some(can) = ch.joint_index("Canister") else {
        return;
    };
    let dt = 1.0 / 60.0;
    let (mut state, mut scene) = (CharacterState::new(ch, 3), Scene::new(scenario));
    let mut at = Vec::new();
    for i in 0..60 * 63 {
        let input = scene.step(ch, i as f32 * dt - 3.0, dt);
        state.advance(ch, &input, dt);
        scene.elbows = state.posed().map(|p| p.elbow);
        if i >= 180 {
            at.extend(state.joint(can).map(|j| j.0));
        }
    }
    let mean = at.iter().sum::<Vec3>() / at.len() as f32;
    let (lo, hi) = at
        .iter()
        .fold((mean, mean), |(l, h), p| (l.min(*p), h.max(*p)));
    let mut spans: Vec<Vec3> = at
        .windows(66)
        .step_by(20)
        .map(|w| w.iter().fold(w[0], |a, p| a.max(*p)) - w.iter().fold(w[0], |a, p| a.min(*p)))
        .collect();
    let fast = at
        .windows(2)
        .map(|w| (w[1] - w[0]).length() / dt)
        .fold(0.0, f32::max);
    let mut of = |axis: usize| {
        spans.sort_by(|a, b| a[axis].total_cmp(&b[axis]));
        [spans[spans.len() / 2][axis], spans[spans.len() - 1][axis]]
    };
    let (x, y, z) = (of(0), of(1), of(2));
    println!(
        "{scenario:6} canister about {mean:.2} within {lo:.2} .. {hi:.2}; within 1.1 s sideways {x:.2?}, ahead {y:.2?}, up {z:.2?} m; fastest {fast:.1} m/s"
    );
}

/// Every joint after five seconds of a scenario, in the person's frame (place, then rotation as
/// x y z w), for `character/preview/make_coils.py` to wind the tail round.
fn pose(ch: &Character, scenario: &str, out: &Path) {
    let dt = 1.0 / 60.0;
    let (mut state, mut scene) = (CharacterState::new(ch, 3), Scene::new(scenario));
    for i in 0..300 {
        let input = scene.step(ch, i as f32 * dt - 5.0, dt);
        state.advance(ch, &input, dt);
        scene.elbows = state.posed().map(|p| p.elbow);
    }
    let rows: Vec<String> = ch
        .joints()
        .iter()
        .enumerate()
        .filter_map(|(k, j)| {
            let (p, r) = state.joint(k)?;
            let (n, e) = (&j.name, j.end);
            Some(format!("{n:?}:{{\"p\":[{},{},{}],\"r\":[{},{},{},{}],\"rest\":[{},{},{}],\"end\":[{},{},{}]}}", p.x, p.y, p.z, r.x, r.y, r.z, r.w, j.rest.x, j.rest.y, j.rest.z, e.x, e.y, e.z))
        })
        .collect();
    std::fs::write(out, format!("{{{}}}", rows.join(",\n"))).unwrap();
}
