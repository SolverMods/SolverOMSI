//! Films the face of a character (a `.hum` with a `character.json` beside it) through a scene, for
//! `character/preview/render_faces.py` to draw as a time strip.
//!
//! usage: face_preview <folder> <scene> <pictures a second> <seconds> <out.bin> [seconds before] [seed]
//!
//! Scenes: calm, watched, drive, run, crash, hard, board, bored, talk, night. Only the head and what is
//! round it is written, seen from the head joint, in the layout of `character_preview`.

use glam::{DVec3, Vec3};
use omsi_sim::human::character::{Bus, CharacterInput, CharacterState};
use omsi_sim::human::{Activity, HumanType, PoseInput};
use std::path::PathBuf;

/// The scene `t` seconds after the first picture.
fn scene(name: &str, t: f32, place: &mut DVec3, dt: f32) -> CharacterInput<'static> {
    let mut i = CharacterInput { pose: PoseInput { activity: Activity::Stand, ..Default::default() }, gestures: false, ..Default::default() };
    i.face.hour = if name == "night" { 23.5 } else { 12.0 };
    let camera = Vec3::new(0.0, 3.0, 1.62);
    match name {
        "watched" => i.viewer = Some(camera),
        "talk" => {
            i.person = Some(camera);
            i.face.talking = (t.rem_euclid(7.0) < 5.0).then(|| 0.45 + 0.4 * (t * 4.3).sin());
        }
        "run" => {
            let v = if t < 9.0 { 3.8 } else { 0.0 };
            i.pose.activity = if v > 0.0 { Activity::Walk } else { Activity::Stand };
            i.pose.velocity.y = v;
            i.face.walking = v > 0.0;
            place.y += v * dt as f64;
        }
        "calm" | "bored" | "night" => {}
        _ => {
            i.pose.activity = Activity::Sit;
            i.pose.seat = Some(Vec3::new(0.0, -0.34, 0.5));
            i.pose.seat_pelvis = Some(Vec3::new(0.0, -0.31, 0.52));
            i.pose.look = Some(Vec3::new(0.0, 20.0, 1.3));
            i.bus = Bus::Moving;
            match name {
                "drive" => {
                    i.bus_turn = if (4.0..7.0).contains(&t) { 16.0 } else { 0.0 };
                    i.accel.y = if (9.0..9.6).contains(&t) { -5.5 } else { 0.0 };
                }
                "crash" => i.shock = if (1.0..1.05).contains(&t) { 0.8 } else { 0.0 },
                "hard" => i.shock = if (1.0..1.05).contains(&t) { 1.0 } else { 0.0 },
                "board" => {
                    i.bus = Bus::Standing;
                    i.boarding = t > 1.0;
                }
                _ => panic!("no scene {name}"),
            }
        }
    }
    i.pose.origin = *place;
    i
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 5 {
        eprintln!("usage: face_preview <folder> <scene> <pictures a second> <seconds> <out.bin> [seconds before] [seed]");
        std::process::exit(2);
    }
    let folder = PathBuf::from(&args[0]);
    let hum = std::fs::read_dir(&folder).into_iter().flatten().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("hum"))).expect("no .hum");
    let ty = HumanType::load(&hum).unwrap_or_else(|e| panic!("{e:#}"));
    let ch = ty.character.clone().expect("not a character");
    let number = |k: usize, d: f32| args.get(k).and_then(|s| s.parse::<f32>().ok()).unwrap_or(d);
    let (name, rate, seconds, before) = (args[1].as_str(), number(2, 3.0), number(3, 12.0), number(5, if args[1] == "bored" { 62.0 } else { 6.0 }));
    let mut state = CharacterState::new(&ch, number(6, 7.0) as u32);
    let head = ch.joint_index("Head").unwrap();
    // the triangles of the head and the shoulders
    let near = |k: usize| -> Vec<bool> { ty.meshes[k].data.positions.iter().map(|p| p.z > 1.42 && p.x.abs() < 0.26).collect() };
    let (mut faces, mut mats, mut uvs, mut materials, mut base) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), 0u32);
    for (k, m) in ty.meshes.iter().enumerate() {
        let near = near(k);
        for &(first, count, slot) in &m.data.ranges {
            for f in m.data.indices[first as usize..(first + count) as usize].chunks(3).filter(|f| f.iter().all(|i| near[*i as usize])) {
                faces.extend(f.iter().map(|i| i + base));
                mats.push(materials.len() as u32 + slot);
            }
        }
        uvs.extend(m.data.uvs.iter().flat_map(|u| u.to_array()));
        for (s, mat) in m.materials.iter().enumerate() {
            let file = omsi_cfg::model_texture(&mat.texture).unwrap_or_default();
            let glow = ch.emissive(k).get(s).copied().unwrap_or(false);
            materials.push(format!("{{\"texture\":{:?},\"glow\":{glow}}}", file.display().to_string().replace('\\', "/")));
        }
        base += m.data.positions.len() as u32;
    }
    let dt = 1.0 / 60.0;
    let (mut place, mut n) = (DVec3::ZERO, 0usize);
    let (mut bin, mut info): (Vec<u8>, Vec<String>) = Default::default();
    let (mut pos, mut nrm) = (Vec::new(), Vec::new());
    let mut t = -before;
    let frames = (seconds * rate).round() as usize;
    while n < frames {
        let input = scene(name, t, &mut place, dt);
        state.advance(&ch, &input, dt);
        t += dt;
        if t < n as f32 / rate {
            continue;
        }
        let at = state.joint(head).unwrap().0;
        for k in 0..ty.meshes.len() {
            state.skin(&ch, k, &mut pos, &mut nrm);
            bin.extend(pos.iter().flat_map(|p| (*p - at).to_array()).flat_map(|c| c.to_le_bytes()));
        }
        info.push(format!("{{\"t\":{t:.2},\"what\":{:?}}}", state.feels()));
        n += 1;
    }
    bin.extend(faces.iter().flat_map(|i| i.to_le_bytes()));
    bin.extend(mats.iter().flat_map(|i| i.to_le_bytes()));
    bin.extend(uvs.iter().flat_map(|f: &f32| f.to_le_bytes()));
    std::fs::write(&args[4], bin).expect("cannot write");
    let json = format!("{{\"scenario\":{name:?},\"fps\":{rate},\"frames\":{frames},\"vertices\":{base},\"triangles\":{},\"materials\":[{}],\"info\":[{}]}}", mats.len(), materials.join(","), info.join(","));
    std::fs::write(format!("{}.json", args[4]), json).unwrap();
    println!("{name}: {frames} pictures in {}", args[4]);
}
