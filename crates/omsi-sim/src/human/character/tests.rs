//! The drone driver of `character/` put through what a day brings her. Her model is made here
//! from the skeleton of the specification, a box for every joint, so that the tests need no
//! artist's file; where the real one lies built beside it, it is looked at too.

use super::*;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

fn sources() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../character")
}

/// The model as a glTF: a box for every joint of `skeleton.json`, facing the way it is drawn in
/// Blender, with two display shapes on the head and a seam between forearm and hand.
fn boxes(skeleton: &serde_json::Value) -> (String, Vec<u8>) {
    let list = skeleton["joints"].as_array().unwrap();
    let v3 = |v: &serde_json::Value| {
        Vec3::from_array(std::array::from_fn(|i| v[i].as_f64().unwrap() as f32))
    };
    // (Blender to glTF, as its exporter does)
    let out = |v: Vec3| Vec3::new(v.x, v.z, -v.y);
    let name = |j: &serde_json::Value| j["name"].as_str().unwrap().to_string();
    let index = |n: &str| list.iter().position(|j| name(j) == n);
    let (mut nodes, mut binds) = (Vec::new(), Vec::new());
    let (mut pos, mut nrm, mut uv, mut jo, mut we) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut parts: [Vec<u16>; 2] = Default::default();
    let mut blink = Vec::new();
    for (k, j) in list.iter().enumerate() {
        let (head, tail) = (v3(&j["head"]), v3(&j["tail"]));
        let parent = j["parent"].as_str().and_then(index);
        let from = parent.map(|p| v3(&list[p]["head"])).unwrap_or(Vec3::ZERO);
        let t = out(head - from);
        let kids: Vec<String> = list
            .iter()
            .enumerate()
            .filter(|(_, c)| c["parent"].as_str() == j["name"].as_str())
            .map(|(i, _)| i.to_string())
            .collect();
        let kids = if kids.is_empty() {
            String::new()
        } else {
            format!(",\"children\":[{}]", kids.join(","))
        };
        nodes.push(format!(
            "{{\"name\":{:?},\"translation\":[{},{},{}]{kids}}}",
            name(j),
            t.x,
            t.y,
            t.z
        ));
        let h = out(head);
        binds.extend([
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, -h.x, -h.y, -h.z, 1.0f32,
        ]);
        let r = j["radius"].as_f64().unwrap_or(0.02) as f32;
        let along = (tail - head).normalize_or(Vec3::Z);
        let a = along.any_orthonormal_vector();
        let b = along.cross(a);
        let base = pos.len() as u16;
        for (end, s, t) in [
            (0, -1, -1),
            (0, 1, -1),
            (0, 1, 1),
            (0, -1, 1),
            (1, -1, -1),
            (1, 1, -1),
            (1, 1, 1),
            (1, -1, 1),
        ] {
            let side = (a * s as f32 + b * t as f32) * 0.7;
            pos.push(out([head, tail][end] + side * r));
            nrm.push(out(side.normalize()));
            uv.push([s as f32, t as f32]);
            // a hand's back end goes half with the forearm
            let soft = end == 0 && name(j).starts_with("Hand");
            jo.push([k as u16, parent.unwrap_or(0) as u16, 0, 0]);
            we.push(if soft {
                [0.5, 0.5, 0.0, 0.0]
            } else {
                [1.0, 0.0, 0.0, 0.0f32]
            });
            blink.push(if name(j) == "Head" && end == 1 {
                out(Vec3::new(0.0, 0.0, -0.05))
            } else {
                Vec3::ZERO
            });
        }
        let glows = matches!(name(j).as_str(), "Canister" | "Head") as usize;
        for f in [
            [0, 1, 2, 3],
            [4, 7, 6, 5],
            [0, 4, 5, 1],
            [1, 5, 6, 2],
            [2, 6, 7, 3],
            [3, 7, 4, 0],
        ] {
            parts[glows].extend([f[0], f[1], f[2], f[0], f[2], f[3]].map(|i: u16| base + i));
        }
    }
    let (mut bin, mut views, mut accessors) = (Vec::new(), Vec::new(), Vec::new());
    let mut put = |bytes: Vec<u8>, kind: &str, ty: u32, count: usize, extra: &str| {
        views.push(format!(
            "{{\"buffer\":0,\"byteOffset\":{},\"byteLength\":{}}}",
            bin.len(),
            bytes.len()
        ));
        accessors.push(format!("{{\"bufferView\":{},\"componentType\":{ty},\"count\":{count},\"type\":{kind:?}{extra}}}", views.len() - 1));
        bin.extend(bytes);
        while bin.len() % 4 != 0 {
            bin.push(0);
        }
        accessors.len() - 1
    };
    let floats = |v: &[f32]| v.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<u8>>();
    let threes = |v: &[Vec3]| floats(&v.iter().flat_map(|p| p.to_array()).collect::<Vec<f32>>());
    let n = pos.len();
    let lo = pos.iter().fold(Vec3::MAX, |a, p| a.min(*p));
    let hi = pos.iter().fold(Vec3::MIN, |a, p| a.max(*p));
    let bounds = format!(
        ",\"min\":[{},{},{}],\"max\":[{},{},{}]",
        lo.x, lo.y, lo.z, hi.x, hi.y, hi.z
    );
    let p = put(threes(&pos), "VEC3", 5126, n, &bounds);
    let nr = put(threes(&nrm), "VEC3", 5126, n, "");
    let u = put(floats(&uv.concat()), "VEC2", 5126, n, "");
    let j = put(
        jo.iter().flatten().flat_map(|v| v.to_le_bytes()).collect(),
        "VEC4",
        5123,
        n,
        "",
    );
    let w = put(floats(&we.concat()), "VEC4", 5126, n, "");
    let m = put(
        threes(&blink),
        "VEC3",
        5126,
        n,
        ",\"min\":[-1,-1,-1],\"max\":[1,1,1]",
    );
    let i = parts.map(|l| {
        put(
            l.iter().flat_map(|v| v.to_le_bytes()).collect(),
            "SCALAR",
            5123,
            l.len(),
            "",
        )
    });
    let b = put(floats(&binds), "MAT4", 5126, list.len(), "");
    let prim = |k: usize| {
        format!(
            "{{\"attributes\":{{\"POSITION\":{p},\"NORMAL\":{nr},\"TEXCOORD_0\":{u},\"JOINTS_0\":{j},\"WEIGHTS_0\":{w}}},\"indices\":{},\"material\":{k},\"targets\":[{{\"POSITION\":{m}}},{{\"POSITION\":{m}}}]}}",
            i[k]
        )
    };
    let all: Vec<String> = (0..list.len()).map(|k| k.to_string()).collect();
    let roots: Vec<String> = list
        .iter()
        .enumerate()
        .filter(|(_, j)| j["parent"].is_null())
        .map(|(k, _)| k.to_string())
        .collect();
    nodes.push("{\"name\":\"Drone\",\"mesh\":0,\"skin\":0}".into());
    let json = format!(
        "{{\"asset\":{{\"version\":\"2.0\"}},\"scene\":0,\"scenes\":[{{\"nodes\":[{},{}]}}],\"nodes\":[{}],\"meshes\":[{{\"primitives\":[{},{}],\"extras\":{{\"targetNames\":[\"eyeBlinkLeft\",\"eyeBlinkRight\"]}}}}],\"skins\":[{{\"joints\":[{}],\"inverseBindMatrices\":{b}}}],\"materials\":[{{\"name\":\"Body\"}},{{\"name\":\"Glow\",\"emissiveFactor\":[1,1,1]}}],\"buffers\":[{{\"uri\":\"drone.bin\",\"byteLength\":{}}}],\"bufferViews\":[{}],\"accessors\":[{}]}}",
        roots.join(","),
        list.len(),
        nodes.join(","),
        prim(0),
        prim(1),
        all.join(","),
        bin.len(),
        views.join(","),
        accessors.join(",")
    );
    (json, bin)
}

/// Her folder, put together in the temporary files; `None` (and the test passes) where the
/// sources of the character are not there.
fn folder(name: &str) -> Option<PathBuf> {
    let from = sources();
    let skeleton = std::fs::read(from.join("spec/skeleton.json")).ok()?;
    let dir =
        std::env::temp_dir().join(format!("openomsi-character-{name}-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("model")).ok()?;
    let (json, bin) = boxes(&serde_json::from_slice(&skeleton).unwrap());
    std::fs::write(dir.join("model/drone.gltf"), json).unwrap();
    std::fs::write(dir.join("model/drone.bin"), bin).unwrap();
    for f in ["drone_driver.hum", "character.json", "model/drone.cfg"] {
        std::fs::copy(from.join("content").join(f), dir.join(f)).ok()?;
    }
    let _ = std::fs::copy(from.join("clips/clips.json"), dir.join("clips.json"));
    Some(dir)
}

pub(super) fn drone() -> Option<&'static HumanType> {
    static TYPE: OnceLock<Option<HumanType>> = OnceLock::new();
    let t = TYPE.get_or_init(|| {
        folder("tests").map(|d| {
            let ty = HumanType::load(&d.join("drone_driver.hum")).unwrap();
            // (all of it is read: nothing is left behind by a run)
            let _ = std::fs::remove_dir_all(&d);
            ty
        })
    });
    if t.is_none() {
        println!("(the character's sources are not here: skipped)");
    }
    t.as_ref()
}

/// Somebody on her way: where she is, which way she looks, how fast she goes.
pub(super) struct Walker {
    pub at: DVec3,
    pub heading: f64,
    pub speed: f64,
    pub state: CharacterState,
}

impl Walker {
    pub fn new(ch: &Character, seed: u32) -> Walker {
        Walker {
            at: DVec3::new(100.0, 50.0, 3.0),
            heading: 30.0,
            speed: 0.0,
            state: CharacterState::new(ch, seed),
        }
    }

    pub fn input<'a>(&self) -> CharacterInput<'a> {
        let h = self.heading.to_radians();
        let velocity = DVec2::new(h.sin(), h.cos()) * self.speed;
        let activity = if self.speed > 0.05 {
            Activity::Walk
        } else {
            Activity::Stand
        };
        CharacterInput {
            pose: PoseInput {
                activity,
                origin: self.at,
                heading: self.heading,
                velocity,
                ..Default::default()
            },
            gestures: false,
            ..Default::default()
        }
    }

    /// Go on towards this speed (m/s) and turning (degrees/s).
    pub fn go(&mut self, ch: &Character, speed: f64, turn: f64, dt: f32) {
        self.go_as(ch, speed, turn, dt, |_| ());
    }

    pub fn go_as<'a>(
        &mut self,
        ch: &Character,
        speed: f64,
        turn: f64,
        dt: f32,
        with: impl FnOnce(&mut CharacterInput<'a>),
    ) {
        self.speed += (speed - self.speed).clamp(-6.0 * dt as f64, 6.0 * dt as f64);
        self.heading += turn * dt as f64;
        let h = self.heading.to_radians();
        self.at += (DVec2::new(h.sin(), h.cos()) * self.speed * dt as f64).extend(0.0);
        let mut i = self.input();
        with(&mut i);
        self.state.advance(ch, &i, dt);
    }

    pub fn world(&self, local: Vec3) -> DVec3 {
        let h = self.heading.to_radians();
        let (x, y) = (local.x as f64, local.y as f64);
        self.at
            + DVec3::new(
                x * h.cos() + y * h.sin(),
                -x * h.sin() + y * h.cos(),
                local.z as f64,
            )
    }
}

/// The end of the canister in the person's frame.
pub(super) fn tip(ch: &Character, s: &CharacterState) -> Vec3 {
    let c = ch.body.canister.unwrap();
    s.joints[c].point(ch.end(c) - ch.joints[c].rest)
}

pub(super) fn seated<'a>(ch: &Character, coil: &'a str) -> CharacterInput<'a> {
    let hip = Vec3::new(0.0, -0.3, 0.52);
    let pose = PoseInput {
        activity: Activity::Sit,
        seat: Some(hip - Vec3::Z * ch.rig.seat_lift),
        seat_pelvis: Some(hip),
        ..Default::default()
    };
    CharacterInput {
        pose,
        coil: Some(coil),
        gestures: false,
        bus: Bus::Moving,
        ..Default::default()
    }
}

#[test]
fn character_rest_pose_gives_the_mesh_back() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    assert_eq!(ch.joints.len(), 77);
    let mut s = CharacterState::new(ch, 1);
    let (mut pos, mut nrm) = (Vec::new(), Vec::new());
    for (k, m) in ty.meshes.iter().enumerate() {
        s.skin(ch, k, &mut pos, &mut nrm);
        assert_eq!(pos.len(), m.data.positions.len());
        for ((p, q), (n, o)) in pos
            .iter()
            .zip(&m.data.positions)
            .zip(nrm.iter().zip(&m.data.normals))
        {
            assert!((*p - *q).length() < 1e-5 && (*n - *o).length() < 1e-4);
        }
        assert_eq!(ch.emissive(k), [false, true]);
    }
}

#[test]
fn character_is_turned_round_not_mirrored() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    let at = |n: &str| ch.joints[ch.joint_index(n).unwrap()].rest;
    // her left is at -x, the tail behind her, the head on top
    assert!(
        at("Hand.L").x < -0.6
            && at("Hand.R").x > 0.6
            && at("Canister").y < -0.5
            && at("Head").z > 1.4
    );
    // (the lace is on one side only: mirrored, it would be on the other)
    assert!(at("LaceR1").x > 0.1);
    // the mesh went the same way as the joints
    for (k, m) in ty.meshes.iter().enumerate() {
        for (p, j) in m.data.positions.iter().zip(ch.vertex_joints(k)) {
            let j = &ch.joints[j];
            if j.name == "Root" {
                continue;
            }
            assert!(
                (*p - j.rest.lerp(j.end, 0.5)).length() < 0.45,
                "{} {p}",
                j.name
            );
            assert!(
                !(j.name.ends_with(".L") && p.x > 0.05 || j.name.ends_with(".R") && p.x < -0.05),
                "{} {p}",
                j.name
            );
        }
    }
    // the ordinary figure underneath has its hands where they belong as well
    assert!(ty.rig.wrist[0].x < 0.0 && ty.rig.wrist[1].x > 0.0);
}

#[test]
fn an_ordinary_figure_knows_nothing_of_it() {
    let Some(dir) = folder("plain") else { return };
    std::fs::remove_file(dir.join("character.json")).unwrap();
    let ty = HumanType::load(&dir.join("drone_driver.hum")).unwrap();
    assert!(ty.character.is_none());
    // (no gait of her own: she walks by the rules for people, whatever the numbers of ours are)
    assert!(ty.rig.gait.is_none());
    // nothing that is wrong with the character's file stops her from being shown
    for bad in [
        "",
        "{",
        "[1,2]",
        "{\"tail\":\"long\",\"gait\":{\"step\":\"x\"},\"coils\":{\"a\":{\"Tail01\":[0,0,0,0],\"No\":[0,0,0,1]}},\"clips\":7}",
    ] {
        std::fs::write(dir.join("character.json"), bad).unwrap();
        let ty = HumanType::load(&dir.join("drone_driver.hum")).unwrap();
        let ch = ty.character.as_ref().expect("the skeleton is in the model");
        let mut w = Walker::new(ch, 2);
        (0..60).for_each(|_| w.go(ch, 1.4, 0.0, 1.0 / 30.0));
        assert!(w.state.joints.iter().all(Xf::is_finite));
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn character_file_says_what_the_code_says() {
    let Ok(file) = std::fs::read(sources().join("content/character.json")) else {
        return println!("(not here: skipped)");
    };
    let j = Json(load::parse_json(&file).unwrap());
    let (mut told, own) = (
        Tuning::read(&j),
        Tuning::read(&Json(serde_json::json!({"seat": {"coil": "lap_left"}}))),
    );
    // (the code knows one way of going, the file more)
    told.gaits.retain(|g| g.name == "default");
    let lines = |t: &Tuning| {
        format!("{t:#?}")
            .lines()
            .map(str::to_string)
            .collect::<Vec<_>>()
    };
    for (a, b) in lines(&told).iter().zip(&lines(&own)) {
        assert_eq!(a, b, "the shipped file against the defaults");
    }
    // every number of a gait is in there, and none that means nothing
    for key in ["walk", "brisk", "run"] {
        let k = j.0["gaits"]["default"][key].as_object().unwrap();
        for n in GaitKey::NAMES {
            assert!(k.contains_key(*n), "{key} does not say {n}");
        }
        assert_eq!(
            k.len(),
            GaitKey::NAMES.len(),
            "{key}: {:?}",
            k.keys()
                .filter(|n| !GaitKey::NAMES.contains(&n.as_str()))
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn character_tips_do_not_slip() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    for (speed, most) in [(1.4, 0.012), (3.8, 0.02)] {
        let mut w = Walker::new(ch, 5);
        (0..240).for_each(|_| w.go(ch, speed, 0.0, 1.0 / 60.0));
        let (mut from, mut worst, mut stances, mut air) = ([None; 2], 0.0f64, 0, 0);
        let mut low = f64::MAX;
        for _ in 0..600 {
            w.go(ch, speed, 0.0, 1.0 / 60.0);
            let down = [0, 1].map(|s| w.state.pose().planted(s));
            air += (!down[0] && !down[1]) as usize;
            for side in 0..2 {
                let t = ch.body.tip[side];
                let end = w.world(w.state.joints[t].point(ch.end(t) - ch.joints[t].rest));
                low = low.min(end.z - w.at.z);
                if !down[side] {
                    from[side] = None;
                    continue;
                }
                let start = *from[side].get_or_insert_with(|| {
                    stances += 1;
                    end
                });
                worst = worst.max((end - start).truncate().length());
            }
        }
        println!(
            "{speed} m/s: tips slip {:.1} mm at the most, lowest {:.1} mm, {stances} stances, {} % in the air",
            worst * 1e3,
            low * 1e3,
            air / 6
        );
        assert!(worst < most, "{worst}");
        assert!(low > -0.012, "{low}");
        // she runs at the one and never leaves the ground at the other
        assert!(if speed > 3.0 { air > 60 } else { air == 0 }, "{air}");
    }
}

#[test]
fn character_tail_is_the_same_at_any_frame_rate() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    let mut ends = Vec::new();
    for hz in [20, 60, 200] {
        let dt = 1.0 / hz as f32;
        let mut w = Walker::new(ch, 9);
        let mut most = 0.0f32;
        let mut last = None;
        let mut at = Vec::new();
        for i in 0..hz * 14 {
            let t = i as f32 * dt;
            let turn = if (4.0..5.0).contains(&t) { 180.0 } else { 0.0 };
            w.go(
                ch,
                if (2.0..7.0).contains(&t) {
                    1.4
                } else if (9.0..11.0).contains(&t) {
                    3.8
                } else {
                    0.0
                },
                turn,
                dt,
            );
            let end = tip(ch, &w.state);
            assert!(w.state.joints.iter().all(Xf::is_finite));
            most = most.max(last.map(|l: Vec3| (end - l).length() / dt).unwrap_or(0.0));
            last = Some(end);
            if (i + 1) % (hz / 4) == 0 {
                at.push(end);
            }
        }
        println!("{hz} frames/s: the canister goes {most:.1} m/s at the most (seen from her)");
        // (running it is thrown up and down with every step)
        assert!(most < 6.5, "{most}");
        ends.push(at);
    }
    let far = |a: &[Vec3], b: &[Vec3]| {
        a.iter()
            .zip(b)
            .map(|(a, b)| (*a - *b).length())
            .fold(0.0, f32::max)
    };
    let (a, b) = (far(&ends[0], &ends[2]), far(&ends[1], &ends[2]));
    // (the steps themselves fall a little differently at another frame rate, and the tail goes
    // with them: before she sets off it is the same tail)
    let still = |a: &[Vec3], b: &[Vec3]| far(&a[..8], &b[..8]);
    println!(
        "against 200 frames/s: standing, 20 is off by {:.3} m, 60 by {:.3} m; in all {a:.3} and {b:.3} m",
        still(&ends[0], &ends[2]),
        still(&ends[1], &ends[2])
    );
    assert!(
        still(&ends[0], &ends[2]) < 0.05 && still(&ends[1], &ends[2]) < 0.03 && a < 0.6 && b < 0.6
    );
}

#[test]
fn character_chains_take_the_same_steps_at_any_frame_rate() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    let t = &ch.tuning.tail;
    let links =
        chain::Links::new(&ch.joints, ch.body.tail.clone(), t.spring, |_| t.radius).unwrap();
    // a wild ride: to and fro, up and down, round and round
    let place = |t: f64| DVec3::new((t * 2.1).sin() * 0.8, t * 1.5, (t * 9.0).sin() * 0.04);
    let mut ends = Vec::new();
    for hz in [20, 60, 200] {
        let (mut mover, mut c) = (chain::Mover::default(), chain::Chain::default());
        let anchor = Xf {
            r: Quat::IDENTITY,
            p: ch.joints[links.anchor].rest,
        };
        c.start(&links, anchor, &links.dirs);
        let mut at = Vec::new();
        for i in 0..=hz * 10 {
            let t = i as f64 / hz as f64;
            let input = PoseInput {
                origin: place(t),
                heading: 90.0 * (t * 1.3).sin(),
                ..Default::default()
            };
            mover.advance(&input, 1.0 / hz as f32);
            c.carry(&mover.carry);
            let before = mover.carry.then(&anchor);
            for &f in &mover.steps {
                c.step(
                    &links,
                    &chain::Around {
                        anchor: before.towards(&anchor, f),
                        capsules: &[],
                        floor: [-9.0; 2],
                        pull: Vec3::ZERO,
                        push: &[],
                    },
                    &links.dirs,
                );
            }
            if i > 0 && i % (hz / 4) == 0 {
                at.push(*c.x.last().unwrap());
            }
        }
        ends.push(at);
    }
    let far = |a: &[Vec3], b: &[Vec3]| {
        a.iter()
            .zip(b)
            .map(|(a, b)| (*a - *b).length())
            .fold(0.0, f32::max)
    };
    let (a, b) = (far(&ends[0], &ends[2]), far(&ends[1], &ends[2]));
    println!(
        "the chain alone, against 200 frames/s: 20 is off by {a:.3} m at the most, 60 by {b:.3} m"
    );
    assert!(a < 0.06 && b < 0.02, "{a} {b}");
}

#[test]
fn character_tail_survives_hitches_and_teleports() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    let length: f32 = ch
        .body
        .tail
        .iter()
        .map(|&k| (ch.end(k) - ch.joints[k].rest).length())
        .sum();
    for event in ["hitch", "teleport", "about turn", "other frame", "lift"] {
        let dt = 1.0 / 60.0;
        let mut w = Walker::new(ch, 4);
        (0..180).for_each(|_| w.go(ch, 1.4, 0.0, dt));
        let mut frame = 0;
        match event {
            "hitch" => w.go(ch, 1.4, 0.0, 0.5),
            "teleport" => w.at += DVec3::new(300.0, -40.0, 2.0),
            "about turn" => w.heading += 180.0,
            "other frame" => {
                w.at = DVec3::new(0.5, 7.0, 0.3);
                w.heading = -80.0;
                frame = 7;
            }
            _ => w.at.z += 1.6,
        }
        // (the frame of the jump itself is hers, not the tail's: it stays where it was)
        let (mut most, mut last) = (0.0f32, None);
        for _ in 0..90 {
            let h = w.heading.to_radians();
            w.at += (DVec2::new(h.sin(), h.cos()) * w.speed * dt as f64).extend(0.0);
            let mut i = w.input();
            i.pose.frame = frame;
            w.state.advance(ch, &i, dt);
            let end = tip(ch, &w.state);
            let root = w.state.joints[ch.body.tail[0]].p;
            assert!(
                end.is_finite() && (end - root).length() < length + 0.01,
                "{event}: {end}"
            );
            most = most.max(last.map(|l: Vec3| (end - l).length() / dt).unwrap_or(0.0));
            last = Some(end);
        }
        println!("{event}: the canister's end goes {most:.1} m/s at the most");
        assert!(most < 5.0, "{event}: {most}");
    }
}

#[test]
fn character_tail_keeps_out_of_floor_and_legs() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    use solve::*;
    let (mut floor, mut legs, mut trunk, mut bent) = (0.0f32, (0.0f32, 0.0), (0.0f32, 0.0), 0.0f32);
    for seed in [3, 8] {
        let mut w = Walker::new(ch, seed);
        let mut rng = Rng::new(seed);
        let (mut speed, mut turn) = (0.0, 0.0);
        for i in 0..60 * 60 {
            if i % 90 == 0 {
                speed = [0.0, 0.0, 1.4, 1.4, 3.8, 0.7][(rng.unit() * 6.0) as usize % 6];
                turn = if rng.unit() < 0.5 {
                    0.0
                } else {
                    (rng.unit() as f64 - 0.5) * 400.0
                };
            }
            w.go(ch, speed, turn, 1.0 / 60.0);
            let t = i as f32 / 60.0;
            let j = &w.state.joints;
            let caps = capsules(ch, j);
            let mut before: Option<Vec3> = None;
            for (n, &k) in ch.body.tail.iter().enumerate() {
                let end = j[k].point(ch.end(k) - ch.joints[k].rest);
                let r = if Some(k) == ch.body.canister {
                    ch.tuning.tail.canister_radius
                } else {
                    ch.tuning.tail.radius
                };
                floor = floor.max(r - end.z);
                let dir = (end - j[k].p).normalize();
                if let Some(b) = before {
                    bent = bent.max(b.dot(dir).clamp(-1.0, 1.0).acos().to_degrees());
                }
                before = Some(dir);
                if n < 2 {
                    continue;
                }
                for c in [THIGHS[0], THIGHS[1], SHINS[0], SHINS[1]] {
                    let d = caps[c].depth(end, r);
                    if d > legs.0 {
                        legs = (d, t);
                    }
                }
                for c in [HIPS, WAIST, CHEST] {
                    let d = caps[c].depth(end, r);
                    if d > trunk.0 {
                        trunk = (d, t);
                    }
                }
            }
        }
    }
    println!(
        "in two minutes: floor {:.1} mm, legs {:.1} mm (at {:.1} s), trunk {:.1} mm (at {:.1} s), sharpest bend {bent:.0} degrees",
        floor * 1e3,
        legs.0 * 1e3,
        legs.1,
        trunk.0 * 1e3,
        trunk.1
    );
    assert!(floor < 0.01 && legs.0 < 0.01 && trunk.0 < 0.01);
    // (what it is meant to bend there and a bit over half of the most on top of it)
    assert!(bent < ch.tuning.tail.spring.bend * 1.35);
}

#[test]
fn character_tail_is_never_still_nor_a_pendulum() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    let mut w = Walker::new(ch, 6);
    let mut at = Vec::new();
    for i in 0..30 * 90 {
        w.go(ch, 0.0, 0.0, 1.0 / 30.0);
        if i > 90 && i % 3 == 0 {
            at.push(tip(ch, &w.state));
        }
    }
    // (ten a second)
    let least = at
        .windows(40)
        .map(|w| w.iter().fold(0.0f32, |m, p| m.max((*p - w[0]).length())))
        .fold(f32::MAX, f32::min);
    // the best match of any ten seconds with ten others: a loop would match itself
    let mut closest = f32::MAX;
    for a in (0..at.len() - 100).step_by(50) {
        for b in (a + 30..at.len() - 100).step_by(1) {
            let off = (0..100)
                .step_by(4)
                .map(|k| (at[a + k] - at[b + k]).length_squared())
                .sum::<f32>()
                / 25.0;
            closest = closest.min(off.sqrt());
        }
    }
    println!(
        "standing: in any 4 s the tail's end gets {:.1} cm away at least; the two most alike 10 s differ by {:.1} cm on average",
        least * 100.0,
        closest * 100.0
    );
    assert!(least > 0.03, "{least}");
    assert!(closest > 0.03, "{closest}");
}

/// How far a ball at `p` is inside an upright ellipse of these half axes about `c`.
fn in_ellipse(p: Vec3, r: f32, c: Vec3, half: [f32; 2]) -> f32 {
    let d = (p - c).truncate();
    let k = Vec2::new(d.x / half[0], d.y / half[1]).length();
    if k < 1e-3 {
        return half[1] + r;
    }
    d.length() / k + r - d.length()
}

#[test]
fn character_coils_fit_the_seat() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    assert!(
        ch.coils().count() >= 4,
        "{:?}",
        ch.coils().collect::<Vec<_>>()
    );
    let b = &ch.body;
    for coil in ch.coils() {
        let mut s = CharacterState::new(ch, 3);
        s.settle(ch, &seated(ch, coil));
        let j = &s.joints;
        let hip = (j[b.thigh[0]].p + j[b.thigh[1]].p) * 0.5;
        let thighs = j[b.thigh[0]].p.z.max(j[b.shin[0]].p.z) + 0.08;
        let ribs = j[b.chest].p.z + 0.03;
        let mut at = Vec::new();
        for (n, &k) in b.tail.iter().enumerate() {
            let r = if Some(k) == b.canister {
                0.055
            } else {
                ch.tuning.tail.radius
            };
            let end = ch.end(k) - ch.joints[k].rest;
            at.extend([0.17, 0.5, 0.83].map(|f| (n, r, j[k].point(end * f))));
        }
        let most = |f: &dyn Fn(Vec3, f32) -> f32, from: usize| {
            at.iter()
                .filter(|a| a.0 >= from)
                .map(|a| f(a.2, a.1))
                .fold(f32::MIN, f32::max)
        };
        let side = most(&|p, r| (p.x - hip.x).abs() + r, 0);
        let back = most(&|p, r| hip.y - p.y + r, 2);
        let top = most(&|p, r| p.z + r - ribs, 0);
        let wheel = most(
            &|p, r| (p.y + r - hip.y - 0.24).min(p.z + r - thighs - 0.16),
            0,
        );
        // the body as the specification has it, seen from the hips and the waist
        let (h, w) = (j[b.hips], j[b.spine]);
        let hips = most(
            &|p, r| {
                let q = h.r.inverse() * (p - h.p) + ch.joints[b.hips].rest;
                if (0.98..1.05).contains(&q.z) {
                    in_ellipse(q, r, Vec3::ZERO, [0.155, 0.115])
                } else {
                    -1.0
                }
            },
            2,
        );
        let waist = most(
            &|p, r| {
                let q = w.r.inverse() * (p - w.p) + ch.joints[b.spine].rest;
                if (1.13..1.2).contains(&q.z) {
                    in_ellipse(q, r, Vec3::ZERO, [0.09, 0.075])
                } else {
                    -1.0
                }
            },
            2,
        );
        let mut own = f32::MIN;
        for (i, a) in at.iter().enumerate() {
            for c in &at[i + 1..] {
                if c.0 > a.0 + 2 {
                    own = own.max(a.1 + c.1 - (a.2 - c.2).length());
                }
            }
        }
        println!(
            "{coil:10} sideways {side:.3}, behind {back:.3}, over the ribs {top:.3}, in the wheel's room {wheel:.3}, in the hips {hips:.3}, the waist {waist:.3}, itself {own:.3} m"
        );
        assert!(
            side <= 0.275 && back <= 0.155 && top <= 0.0 && wheel <= 0.0,
            "{coil}"
        );
        assert!(hips < 0.01 && waist < 0.01 && own < 0.003, "{coil}");
        // the needle is in, the cape is gone
        let (c, n) = (b.canister.unwrap(), b.needle.unwrap());
        let along = j[c].r * (ch.end(c) - ch.joints[c].rest).normalize();
        assert!(
            (j[n].point(ch.end(n) - ch.joints[n].rest) - j[c].p).dot(along)
                < (ch.end(c) - ch.joints[c].rest).length() + 0.005
        );
        let (mut pos, mut nrm) = (Vec::new(), Vec::new());
        for k in 0..ty.meshes.len() {
            s.skin(ch, k, &mut pos, &mut nrm);
            let gone: Vec<Vec3> = pos
                .iter()
                .zip(ch.folds_away(k))
                .filter(|(_, c)| **c)
                .map(|(p, _)| *p)
                .collect();
            assert!(gone.windows(2).all(|w| (w[0] - w[1]).length() < 0.005));
        }
        // and it lives, a little
        let a = tip(ch, &s);
        let mut i = seated(ch, coil);
        let mut far = 0.0f32;
        i.face.hour = 12.0;
        for _ in 0..600 {
            s.advance(ch, &i, 1.0 / 60.0);
            far = far.max((tip(ch, &s) - a).length());
        }
        assert!((0.002..0.04).contains(&far), "{coil}: {far}");
    }
}

#[test]
fn character_gestures_come_and_are_cut_when_she_walks() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    if ch.clips.is_empty() {
        return println!("(no clips.json: skipped)");
    }
    let dt = 1.0 / 30.0;
    let mut w = Walker::new(ch, 12);
    let (mut made, mut now, mut quiet) = (Vec::new(), None, 0.0f32);
    for _ in 0..30 * 400 {
        let mut i = w.input();
        i.gestures = true;
        w.state.advance(ch, &i, dt);
        let p = w.state.player.playing();
        if p.is_some() && now.is_none() {
            made.push((p.unwrap(), quiet));
            quiet = 0.0;
        }
        if p.is_none() {
            quiet += dt;
        }
        now = p;
    }
    println!(
        "{} gestures in 400 s standing: {:?}",
        made.len(),
        made.iter()
            .map(|m| (ch.clips[m.0].name.as_str(), m.1.round()))
            .collect::<Vec<_>>()
    );
    assert!((22..60).contains(&made.len()));
    assert!(made.windows(2).all(|p| p[0].0 != p[1].0), "twice the same");
    assert!(
        made.iter().skip(1).all(|m| (4.9..=14.2).contains(&m.1)),
        "{made:?}"
    );
    assert!(made.iter().all(|m| ch.clips[m.0].name.starts_with("idle")));
    // off she goes in the middle of one
    for name in ch
        .gestures()
        .filter(|n| n.starts_with("idle"))
        .map(str::to_string)
        .collect::<Vec<_>>()
    {
        let mut w = Walker::new(ch, 1);
        (0..90).for_each(|_| w.go(ch, 0.0, 0.0, dt));
        assert!(w.state.play(ch, &name));
        (0..30).for_each(|_| w.go(ch, 0.0, 0.0, dt));
        assert_eq!(w.state.playing(ch), Some(name.as_str()));
        let mut most = 0.0f32;
        let mut hand = w.state.joints[ch.body.hand[1]].p;
        let mut t = 0.0;
        while w.state.playing(ch).is_some() {
            w.go(ch, 1.4, 0.0, dt);
            let h = w.state.joints[ch.body.hand[1]].p;
            most = most.max((h - hand).length() / dt);
            hand = h;
            t += dt;
            assert!(t < 0.6, "{name} goes on while she walks");
        }
        assert!(most < 9.0, "{name}: the hand jumps, {most} m/s");
    }
    // at the wheel: only what may be made there
    let mut s = CharacterState::new(ch, 2);
    for (bus, may) in [
        (Bus::Moving, &[clips::Where::Seat][..]),
        (
            Bus::Standing,
            &[clips::Where::Seat, clips::Where::SeatStopped][..],
        ),
    ] {
        let mut i = seated(ch, "");
        i.gestures = true;
        i.bus = bus;
        s.play(ch, "none of that name");
        (0..30 * 6).for_each(|_| s.advance(ch, &i, dt));
        let mut seen = 0;
        for _ in 0..30 * 200 {
            s.advance(ch, &i, dt);
            if let Some(k) = s.player.playing() {
                assert!(may.contains(&ch.clips[k].place), "{}", ch.clips[k].name);
                seen += 1;
            }
        }
        assert!(seen > 100, "{bus:?}: {seen}");
    }
}

#[test]
fn character_arms_keep_off_the_hips() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    for speed in [0.0, 1.4, 3.8] {
        let mut w = Walker::new(ch, 21);
        let mut worst = 0.0f32;
        for i in 0..60 * 40 {
            w.go(ch, speed, if i % 600 < 60 { 90.0 } else { 0.0 }, 1.0 / 60.0);
            if i < 60 {
                continue;
            }
            let j = &w.state.joints;
            let hips = solve::capsules(ch, j)[solve::HIPS];
            for side in 0..2 {
                let (e, h) = (j[ch.body.fore[side]].p, j[ch.body.hand[side]].p);
                for f in [0.5, 0.75, 1.0] {
                    let r = ch.tuning.forearm_radius;
                    worst = worst.max(hips.depth(e.lerp(h, f), r[0] + (r[1] - r[0]) * f));
                }
            }
        }
        println!(
            "{speed} m/s: a cuff is {:.1} mm in the hips at the most",
            worst * 1e3
        );
        assert!(worst < 0.035, "{speed}: {worst}");
    }
}

#[test]
fn character_hands_close_round_the_wheel() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    let bar = 0.016;
    let mut s = CharacterState::new(ch, 3);
    let mut i = seated(ch, "");
    let hip = Vec3::new(0.0, -0.3, 0.52);
    let at = [-1.0, 1.0].map(|k: f32| hip + Vec3::new(0.2 * k, 0.45, 0.36));
    let (dir, palm) = (
        Vec3::new(0.0, 0.9, 0.2).normalize(),
        Vec3::new(0.0, 0.2, -0.9).normalize(),
    );
    i.pose.grips = Some([0, 1].map(|k| ch.wrist_for(k, at[k], dir, palm, bar)));
    i.pose.grip_frames = Some([(dir, palm); 2]);
    i.grip_bar = bar;
    let mut curl = [0.0f32; 2];
    for (k, open) in [0.0, 1.0].into_iter().enumerate() {
        i.grip_open = [open; 2];
        s.settle(ch, &i);
        for side in 0..2 {
            let h = s.joints[ch.body.hand[side]];
            let held = h.point(ch.grip_centres(bar)[side] - ch.joints[ch.body.hand[side]].rest);
            assert!(
                (held - at[side]).length() < 0.012,
                "side {side}: {held} for {}",
                at[side]
            );
            let f = ch.body.fingers[side][1];
            curl[k] = (s.joints[f[1]].r * Vec3::X)
                .angle_between(h.r * Vec3::X)
                .to_degrees();
        }
        // the elbows bend the way elbows do, and swivel when asked
        let e = s.joints[ch.body.fore[1]].p;
        i.elbow_swivel = [40.0; 2];
        s.settle(ch, &i);
        assert!(s.joints[ch.body.fore[1]].p.x > e.x + 0.03);
        i.elbow_swivel = [0.0; 2];
    }
    println!(
        "the end joints of the fingers: {:.0} degrees closed, {:.0} open",
        curl[0], curl[1]
    );
    assert!(curl[0] > 100.0 && curl[1] < curl[0] - 50.0);
}

#[test]
fn character_takes_any_nonsense() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    let mut s = CharacterState::new(ch, 0);
    let mut rng = Rng::new(77);
    let odd = [f32::NAN, f32::INFINITY, -1e9, 0.0, 1e9, 0.3];
    let (mut pos, mut nrm) = (Vec::new(), Vec::new());
    for n in 0..3000 {
        let mut any = || odd[(rng.unit() * 6.0) as usize % 6];
        let mut i = CharacterInput::default();
        if n % 3 == 0 {
            i.pose.origin = DVec3::new(any() as f64, 3.0, 0.0);
            i.pose.velocity = DVec2::new(any() as f64, any() as f64);
            i.pose.heading = any() as f64;
        }
        if n % 5 == 0 {
            i.pose.activity = Activity::Sit;
            i.pose.seat = Some(Vec3::new(any(), 0.0, 0.5));
            i.pose.seat_pelvis = Some(Vec3::new(0.0, any(), 0.5));
            i.pose.grips = Some([Vec3::new(any(), any(), 1.0); 2]);
            i.pose.grip_frames = Some([(Vec3::splat(any()), Vec3::X); 2]);
        }
        i.pose.look = Some(Vec3::new(any(), any(), any()));
        i.grip_bar = any();
        i.grip_open = [any(); 2];
        i.elbow_swivel = [any(); 2];
        i.knee_spread = Some(any());
        i.accel = Vec3::splat(any());
        i.shock = any();
        i.coil = [None, Some("lap_left"), Some("no such")][n % 3];
        let dt = any();
        s.advance(ch, &i, dt);
        for k in 0..ty.meshes.len() {
            s.skin(ch, k, &mut pos, &mut nrm);
        }
        assert!(
            s.joints.iter().all(Xf::is_finite) && pos.iter().all(|p| p.is_finite()),
            "round {n}"
        );
    }
    // and is herself again afterwards
    let mut w = Walker {
        at: DVec3::ZERO,
        heading: 0.0,
        speed: 0.0,
        state: s,
    };
    (0..600).for_each(|_| w.go(ch, 0.0, 0.0, 1.0 / 60.0));
    let head = w.state.joints[ch.body.head].p;
    assert!(
        (head - ch.joints[ch.body.head].rest).length() < 0.12,
        "{head}"
    );
}

#[test]
fn character_blinks_win() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    let mut s = CharacterState::new(ch, 5);
    let blink = ch.meshes[0]
        .morphs
        .iter()
        .position(|m| m.name == "eyeBlinkLeft")
        .unwrap();
    let (mut shut, mut was, mut times) = (0.0f32, 0.0, 0);
    let mut i = CharacterInput {
        shock: 0.0,
        ..Default::default()
    };
    i.face.hour = 12.0;
    for n in 0..60 * 40 {
        i.shock = if n % 600 < 60 { 1.0 } else { 0.0 };
        s.advance(ch, &i, 1.0 / 60.0);
        let now = s.face.weights()[blink];
        times += (now > 0.8 && was <= 0.8) as usize;
        was = now;
        shut = shut.max(now);
    }
    println!("{times} blinks in 40 s");
    assert!(shut > 0.9 && (4..40).contains(&times));
}

#[test]
fn character_the_real_model() {
    let hum = sources().join("out/Humans_Drone_test/drone_driver.hum");
    if !hum.is_file() || !hum.with_file_name("model").join("drone.gltf").is_file() {
        return println!("(not built: skipped)");
    }
    let ty = match HumanType::load(&hum) {
        Ok(t) => t,
        Err(e) => return println!("(does not load at the moment, {e:#}: skipped)"),
    };
    let ch = ty.character.as_ref().unwrap();
    let at = |n: &str| ch.joints[ch.joint_index(n).unwrap()].rest;
    assert!(at("Hand.L").x < 0.0 && at("Hand.R").x > 0.0 && at("Canister").y < 0.0);
    let mut w = Walker::new(ch, 3);
    let (mut pos, mut nrm) = (Vec::new(), Vec::new());
    let mut time = std::time::Duration::ZERO;
    let n: usize = ty.meshes.iter().map(|m| m.data.positions.len()).sum();
    for _ in 0..300 {
        w.go(ch, 1.4, 0.0, 1.0 / 60.0);
        let t = std::time::Instant::now();
        for k in 0..ty.meshes.len() {
            w.state.skin(ch, k, &mut pos, &mut nrm);
        }
        time += t.elapsed();
        assert!(pos.iter().all(|p| p.is_finite() && p.length() < 3.0));
    }
    println!(
        "{n} vertices skinned in {:.3} ms; {} joints, {} clips, coils {:?}",
        time.as_secs_f64() / 300.0 * 1e3,
        ch.joints.len(),
        ch.clips.len(),
        ch.coils().collect::<Vec<_>>()
    );
}

/// The type with numbers of its own (the one of the file is shared by all tests).
pub(super) fn with(ch: &Character, tuning: Tuning) -> Character {
    Character {
        joints: ch.joints.clone(),
        body: ch.body.clone(),
        meshes: Vec::new(),
        chains: dangle::find_chains(&ch.joints, &tuning),
        tuning,
        clips: Vec::new(),
        coils: ch.coils.clone(),
        shapes: ch.shapes.clone(),
        rig: ch.rig.clone(),
    }
}

/// One frame of nonsense is gone with that frame: hair, tail and breath go on as those of a twin
/// who never saw it, and do not stop for good on a speed or a phase that is no number.
#[test]
fn character_gets_over_a_moment_of_nonsense() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    let hair = ch.joint_index("HairBackL2").unwrap();
    let chest = ch.body.chest;
    type Slip = fn(&mut CharacterInput);
    let slips: [(&str, Slip); 5] = [
        ("nothing", |_| ()),
        ("talking", |i| i.face.talking = Some(f32::NAN)),
        ("velocity", |i| i.pose.velocity = DVec2::new(1e300, 0.0)),
        ("speed", |i| i.pose.velocity = DVec2::new(3e25, 0.0)),
        ("look", |i| i.pose.look = Some(Vec3::splat(1e30))),
    ];
    for sits in [false, true] {
        let mut twin = [0.0f32; 3];
        for (what, slip) in slips {
            let mut s = CharacterState::new(ch, 4);
            let mut film: [Vec<Vec3>; 3] = Default::default();
            for n in 0..60 * 9 {
                let mut i = if sits {
                    seated(ch, "lap_left")
                } else {
                    CharacterInput {
                        gestures: false,
                        ..Default::default()
                    }
                };
                if n == 60 {
                    slip(&mut i);
                }
                s.advance(ch, &i, 1.0 / 60.0);
                if n > 60 * 5 {
                    let head = s.joints[ch.body.head];
                    film[0].push(head.r.inverse() * (s.joints[hair].r * Vec3::NEG_Z));
                    film[1].push(s.joints[chest].r * Vec3::Y);
                    film[2].push(tip(ch, &s));
                }
            }
            let swing = film.map(|f| {
                let mid = f.iter().copied().sum::<Vec3>() / f.len() as f32;
                f.iter().map(|x| (*x - mid).length()).fold(0.0f32, f32::max)
            });
            if what == "nothing" {
                twin = swing;
            }
            for (part, (a, b)) in ["hair", "chest", "tail"]
                .iter()
                .zip(swing.iter().zip(&twin))
            {
                assert!(
                    *b > 1e-4 && *a > 0.25 * b,
                    "{what} (seated: {sits}): the {part} moves {a}, that of a twin {b}"
                );
            }
        }
    }
}

/// A slip of the exponent in the file is a value that is not there, not an infinite one.
#[test]
fn character_file_with_numbers_beyond_all_bounds() {
    let wild = serde_json::json!({
        "tail": {"ease": [1e300, -1e300, 5.0], "walk": [-1e300], "wander": [1e300, 3.0], "elbow_room": 1e300, "flick_every": [1e300, 1e300]},
        "gestures": {"every": [1e300, 1e300], "walk_every": [2.0, 1e39]},
        "arms": {"hang": [1e300, 12.0]}, "hands": {"curl": [1e300]}, "trunk": {"clavicle": [-1e300]},
        "stances": {"every": [1e300, 1e300], "weights": [1e300, 0.5]},
    });
    let (t, d) = (
        Tuning::read(&Json(wild)),
        Tuning::read(&Json(serde_json::json!({}))),
    );
    assert_eq!(t.tail.ease[..2], d.tail.ease[..2]);
    assert_eq!((t.tail.ease[2], t.tail.walk[0]), (5.0, d.tail.walk[0]));
    assert_eq!(t.tail.wander, [d.tail.wander[0], 3.0]);
    assert_eq!(
        (t.tail.elbow_room, t.tail.flick_every),
        (d.tail.elbow_room, d.tail.flick_every)
    );
    assert_eq!(
        (t.gesture_every, t.stance_every),
        (d.gesture_every, d.stance_every)
    );
    assert_eq!(t.walk_every, [2.0, d.walk_every[1]]);
    assert_eq!(
        (t.arm, t.finger_curl, t.clavicle),
        ([d.arm[0], 12.0], d.finger_curl, d.clavicle)
    );
    assert_eq!(t.stances[..2], [d.stances[0], 0.5]);

    // and she lives with such a file
    let Some(ty) = drone() else { return };
    let mut own = with(ty.character.as_ref().unwrap(), t);
    let coils = serde_json::json!({"coils": {"wild": {"Tail03": [1e30, 0, 0, 1], "Tail04": [1e300, 0, 0, 1], "Tail05": [0, 0, 0, 0], "Tail06": [0, 0, 0.6, 0.8]}}});
    own.coils = clips::read_coils(&Json(coils), &own.joints, Path::new("test"));
    assert!(own.coils.len() == 1 && own.coils[0].turns.len() == 1);
    assert!(own.coils[0].turns[0].1.is_normalized());
    let mut w = Walker::new(&own, 3);
    let mut way = 0.0;
    for n in 0..60 * 6 {
        let was = tip(&own, &w.state);
        w.go(&own, if n < 180 { 0.0 } else { 1.4 }, 0.0, 1.0 / 60.0);
        way += (tip(&own, &w.state) - was).length();
        assert!(w.state.joints.iter().all(Xf::is_finite) && tip(&own, &w.state).length() < 2.6);
    }
    assert!(way > 1.0, "the tail has gone {way} m in six seconds");
}

/// The keys of a clip in any order, and some no gesture can have.
#[test]
fn character_clips_take_wild_keys() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    // (all the way round: the middle key is on the other half of the sphere)
    let key = |t: f32, deg: f32| {
        let [x, y, z, w] = Quat::from_rotation_x(deg.to_radians()).to_array();
        serde_json::json!([t, x, y, z, w])
    };
    let far = [
        serde_json::json!([1e38, 3e38, 3e38, 3e38, 3e38]),
        serde_json::json!([-1e38, -3e38, 3e38, 1, 1]),
    ];
    let clip = |keys: Vec<serde_json::Value>, curl: serde_json::Value| {
        let file = serde_json::json!({"clips": {"x": {"where": "stand", "length": 4.0, "joints": {"Chest": {"keys": keys}}, "tail": curl}}});
        let mut own = with(ch, ch.tuning.clone());
        own.clips = clips::read(&file, &ch.joints, "test");
        let mut s = CharacterState::new(&own, 1);
        assert!(s.play(&own, "x"));
        let mut film = Vec::new();
        for _ in 0..240 {
            s.advance(
                &own,
                &CharacterInput {
                    gestures: false,
                    ..Default::default()
                },
                1.0 / 60.0,
            );
            film.push(s.joints[ch.body.chest].r);
        }
        assert!(s.joints.iter().all(Xf::is_finite));
        film
    };
    let calm = serde_json::json!([[0, {"curl": 10}], [4, {"curl": 0}]]);
    let wild = serde_json::json!([[0, {"curl": 10, "speed": 1e300, "sway": 1e38}], [1e300, {"curl": 1e300}], [4, {"curl": 0, "sway": -1e38}]]);
    let turns = [
        key(0.0, 0.0),
        key(1.3, 120.0),
        key(2.7, 240.0),
        key(4.0, 360.0),
    ];
    let sorted = clip(turns.to_vec(), calm.clone());
    let mixed = clip(
        [2, 0, 1, 3].map(|k| turns[k].clone()).to_vec(),
        calm.clone(),
    );
    for (n, (a, b)) in sorted.iter().zip(&mixed).enumerate() {
        assert!(
            a.angle_between(*b).to_degrees() < 0.2,
            "frame {n}: {}",
            a.angle_between(*b).to_degrees()
        );
    }
    let more = clip(turns.iter().chain(&far).cloned().collect(), wild);
    assert!(
        sorted
            .iter()
            .zip(&more)
            .all(|(a, b)| a.angle_between(*b).to_degrees() < 4.0)
    );
    // (nothing is left of a track of such keys: the chest is as without it, and not lost)
    let (none, lost) = (clip(Vec::new(), calm.clone()), clip(far.to_vec(), calm));
    assert!(
        none.iter()
            .zip(&lost)
            .all(|(a, b)| a.angle_between(*b).to_degrees() < 0.2)
    );
}

/// A second gesture asked for in the middle of the first: the first is let go of, then the other
/// is made, and no hand is anywhere at once.
#[test]
fn character_goes_from_one_gesture_to_the_next() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    let dt = 1.0 / 60.0;
    for (first, then, at) in [
        ("idle_stretch", "idle_neck", 2.4),
        ("idle_arms_folded", "idle_point", 1.5),
        ("idle_peace", "idle_goggles", 1.9),
    ] {
        let mut w = Walker::new(ch, 5);
        (0..120).for_each(|_| w.go(ch, 0.0, 0.0, dt));
        assert!(w.state.play(ch, first));
        let mut fastest = 0.0f32;
        let mut comes = None;
        for n in 0..600 {
            let was = ch.body.hand.map(|k| w.state.joints[k].p);
            if n == (at * 60.0) as usize {
                assert!(w.state.play(ch, then));
            }
            w.go(ch, 0.0, 0.0, dt);
            for (k, was) in ch.body.hand.iter().zip(was) {
                fastest = fastest.max((w.state.joints[*k].p - was).length() / dt);
            }
            if comes.is_none() && w.state.playing(ch) == Some(then) {
                comes = Some(n as f32 * dt - at);
            }
        }
        println!(
            "{first}, then {then}: {:.2} s later, hands {fastest:.1} m/s at the most",
            comes.unwrap_or(-1.0)
        );
        // (at once it was a leap of half a metre: 30 m/s)
        assert!(
            comes.is_some_and(|c| c < 0.4) && fastest < 11.0,
            "{first} {then}: {comes:?} {fastest}"
        );
    }
}

/// Backwards and sideways she puts her feet that way, too, and no tip is dragged along.
#[test]
fn character_goes_any_way_without_a_slip() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    let dt = 1.0 / 60.0;
    for speed in [0.8, 1.4, 3.8] {
        for off in [0.0, 45.0, 90.0, -90.0, 180.0] {
            let mut w = Walker::new(ch, 3);
            let mut down: [Option<DVec3>; 2] = [None; 2];
            let (mut slid, mut time) = (0.0f64, 0.0);
            for n in 0..60 * 8 {
                w.speed = f64::min(speed, w.speed + 6.0 * dt as f64);
                let way = (w.heading + off).to_radians();
                let velocity = DVec2::new(way.sin(), way.cos()) * w.speed;
                w.at += (velocity * dt as f64).extend(0.0);
                let mut i = w.input();
                i.pose.velocity = velocity;
                w.state.advance(ch, &i, dt);
                for (side, was) in down.iter_mut().enumerate() {
                    let tip = w.world(w.state.joints[ch.body.tip[side]].p);
                    let now = w.state.pose.planted(side).then_some(tip);
                    if let (Some(a), Some(b), true) = (*was, now, n > 90) {
                        slid += (b - a).truncate().length();
                        time += dt as f64;
                    }
                    *was = now;
                }
            }
            println!(
                "{speed} m/s, {off} degrees off the way she looks: tips slide {:.3} m/s",
                slid / time
            );
            assert!(slid / time < 0.05 * speed, "{speed} {off}: {}", slid / time);
        }
    }
}

/// From a gait whose first key point is at one speed to one with another: no step changes its
/// length from one frame to the next.
#[test]
fn character_gaits_may_begin_at_any_speed() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    let j = r#"{"gaits": {"default": {"walk": {"speed": 0.7}, "run": {}}, "late": {"walk": {"speed": 2.4}, "run": {}},
        "up/down ~": {"walk": {"speed": 0.9, "step": 0.5}, "stances": [1, 0, 0, 0, 0]}}}"#;
    let mut t = ch.tuning.clone();
    t.gaits = Tuning::read(&Json(serde_json::from_str(j).unwrap())).gaits;
    // (whatever it is called, it is read)
    let odd = t.gaits.iter().find(|g| g.name == "up/down ~").unwrap();
    assert_eq!(
        (odd.keys[0].speed, odd.keys[0].step, odd.stances),
        (0.9, 0.5, Some([1.0, 0.0, 0.0, 0.0, 0.0]))
    );
    let own = with(ch, t);
    let mut w = Walker::new(&own, 3);
    let (mut last, mut most) = (None, 0.0f32);
    for n in 0..60 * 9 {
        let gait = if (n / 180) % 2 == 0 {
            "default"
        } else {
            "late"
        };
        w.go_as(&own, 1.2, 0.0, 1.0 / 60.0, |i| i.gait = Some(gait));
        let step = w.state.rig.gait.unwrap().step;
        if let Some(l) = last.filter(|_| n > 60) {
            most = most.max((step - l) / l).max((l - step) / l);
        }
        last = Some(step);
    }
    println!(
        "a step changes by {:.1} % in a frame at the most",
        most * 100.0
    );
    assert!(most < 0.03, "{most}");
}

/// A coil that is changed while the tail is still on its way to the one before.
#[test]
fn character_coil_may_change_at_any_time() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    let mut s = CharacterState::new(ch, 3);
    let input = |name| CharacterInput {
        coil_stir: Some(0.0),
        ..seated(ch, name)
    };
    s.settle(ch, &input("lap_left"));
    let (dt, mut fastest) = (1.0 / 60.0, 0.0f32);
    for n in 0..60 * 8 {
        let name = match n {
            0..40 => "lap_right",
            40..70 => "hug_left",
            70..90 => "lap_left",
            _ => "belt_right",
        };
        let was = tip(ch, &s);
        s.advance(ch, &input(name), dt);
        fastest = fastest.max((tip(ch, &s) - was).length() / dt);
    }
    println!("the canister goes {fastest:.1} m/s at the most");
    assert!(fastest < 6.0, "{fastest}");
    let mut there = CharacterState::new(ch, 3);
    there.settle(ch, &input("belt_right"));
    let off = (tip(ch, &s) - tip(ch, &there)).length();
    assert!(off < 0.05, "it lies {off} m from where it is to lie");
}

/// At a rate the steps of the chains do not go into, a frame holds one of them and the next two:
/// what is drawn swings evenly all the same.
#[test]
fn character_chains_do_not_stutter() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    for fps in [60.0f32, 75.0, 100.0, 144.0, 165.0] {
        let dt = 1.0 / fps;
        let mut w = Walker::new(ch, 5);
        (0..(4.0 * fps) as usize).for_each(|_| w.go(ch, 1.4, 0.0, dt));
        let (mut was, mut speed) = (tip(ch, &w.state), Vec3::ZERO);
        let mut jolts = Vec::new();
        for n in 0..(6.0 * fps) as usize {
            w.go(ch, 1.4, 0.0, dt);
            let now = tip(ch, &w.state);
            let v = (now - was) / dt;
            if n > 0 {
                jolts.push((v - speed).length() / dt);
            }
            (was, speed) = (now, v);
        }
        jolts.sort_by(f32::total_cmp);
        let mid = jolts[jolts.len() / 2];
        println!("{fps} fps: the canister's speed changes by {mid:.0} m/s2");
        // (stuttering it was 100 at 144 fps)
        assert!(mid < 35.0, "{fps} fps: {mid}");
    }
}
