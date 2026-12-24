//! A character read from its model and `character.json`: the joints with their rest places, the
//! weights of every vertex over all of them, the blend shapes by their full names, and what of
//! the mesh is what.
//!
//! The model is made facing -y with her left at +x (Blender's front view) and the mesh loader
//! keeps that; a person of the engine faces +y with the left at -x. [`face_forward`] turns the
//! model half round about the vertical, never mirrors it, and only when its own joints say it
//! is needed - a model that was turned before it was saved is left alone.

use super::super::Rig;
use super::*;
use omsi_content::Human;
use omsi_o3d::Mesh;
use std::collections::HashMap;
use std::path::Path;

/// `Forearm.L` as the code names it (`Forearm.L`), whatever the exporter made of the dot.
fn canonical(name: &str) -> String {
    let n = name.trim();
    match n
        .len()
        .checked_sub(2)
        .and_then(|k| n.is_char_boundary(k).then(|| n.split_at(k)))
    {
        Some((stem, ".L" | "_L" | "-L")) => format!("{stem}.L"),
        Some((stem, ".R" | "_R" | "-R")) => format!("{stem}.R"),
        _ => n.to_string(),
    }
}

/// The mesh frame (x right, y up, z forward) with y and z swapped, as `mesh_from_o3d` does.
fn swap(v: Vec3) -> Vec3 {
    Vec3::new(v.x, v.z, v.y)
}

/// Turn the model of a character half round when her left hand is on the right.
pub(in crate::human) fn face_forward(m: &mut Mesh) {
    let x = |n: &str| {
        m.joints
            .iter()
            .find(|j| canonical(&j.name) == n)
            .map(|j| j.position.x)
    };
    let backwards = match (x("Hand.L"), x("Hand.R")) {
        (Some(l), Some(r)) => l > r,
        _ => false,
    };
    if !backwards {
        return;
    }
    let turn = |v: Vec3| Vec3::new(-v.x, v.y, -v.z);
    for v in &mut m.vertices {
        v.position = turn(v.position);
        v.normal = turn(v.normal);
    }
    for j in &mut m.joints {
        j.position = turn(j.position);
    }
    for s in &mut m.morphs {
        for o in &mut s.offsets {
            o.1 = turn(o.1);
            o.2 = turn(o.2);
        }
    }
}

/// What a character needs of a mesh file beyond the ordinary [`super::super::HumanMesh`].
pub(in crate::human) struct Raw {
    joints: Vec<(String, Option<usize>, Vec3)>,
    /// Joint name and its (vertex, weight) list.
    bones: Vec<(String, Vec<(u32, f32)>)>,
    morphs: Vec<Morph>,
    emissive: Vec<bool>,
}

impl Raw {
    pub(in crate::human) fn of(m: &Mesh) -> Raw {
        Raw {
            joints: m
                .joints
                .iter()
                .map(|j| (canonical(&j.name), j.parent, swap(j.position)))
                .collect(),
            bones: m
                .bones
                .iter()
                .map(|b| {
                    (
                        canonical(&b.name),
                        b.weights.iter().map(|w| (w.vertex, w.weight)).collect(),
                    )
                })
                .collect(),
            morphs: m
                .morphs
                .iter()
                .map(|s| Morph {
                    name: s.name.clone(),
                    offsets: s
                        .offsets
                        .iter()
                        .map(|(v, p, n)| (*v, swap(*p).into(), swap(*n).into()))
                        .collect(),
                })
                .collect(),
            emissive: m
                .materials
                .iter()
                .map(|m| m.emissive.iter().any(|c| *c > 0.0))
                .collect(),
        }
    }
}

impl Character {
    /// The character beside a `.hum`: `None`, with a line in the log, when the model has no such
    /// skeleton (she is then the ordinary figure her `.cfg` makes of her).
    pub(in crate::human) fn load(
        file: &Path,
        raws: &[Raw],
        meshes: &[HumanMesh],
        def: &Human,
        measured: &Rig,
    ) -> Option<Character> {
        let warn = |what: &str| log::warn!("{}: {what}", file.display());
        let json = match omsi_cfg::vfs::read(file)
            .map_err(|e| e.to_string())
            .and_then(|b| parse_json(&b))
        {
            Ok(v) => Json(v),
            Err(e) => {
                // (the skeleton is in the model: she still moves as she should)
                warn(&format!("{e}; the character's defaults are used"));
                Json(serde_json::Value::Null)
            }
        };
        let (mut joints, order) = match joints_of(raws) {
            Ok(j) => j,
            Err(e) => {
                warn(&format!("{e}; shown as an ordinary figure"));
                return None;
            }
        };
        let index: HashMap<&str, usize> = joints
            .iter()
            .enumerate()
            .map(|(k, j)| (j.name.as_str(), k))
            .collect();
        let body = match Body::find(&index) {
            Ok(b) => b,
            Err(missing) => {
                warn(&format!(
                    "the model has no joint {missing}; shown as an ordinary figure"
                ));
                return None;
            }
        };
        let tuning = Tuning::read(&json);
        let hidden: Vec<bool> = {
            let mut h = vec![false; joints.len()];
            for k in 0..joints.len() {
                let up = joints[k].parent.is_some_and(|p| h[p]);
                h[k] = up
                    || tuning
                        .hide_seated
                        .iter()
                        .any(|n| canonical(n) == joints[k].name);
            }
            h
        };
        let mut out = Vec::new();
        for (raw, mesh) in raws.iter().zip(meshes) {
            out.push(CharMesh::build(raw, mesh, &order, &body, &hidden));
        }
        find_ends(&mut joints, &out, meshes, &json);
        let coils = clips::read_coils(&json, &joints, file);
        let dir = file.parent().unwrap_or(Path::new(""));
        let clip_file = omsi_cfg::resolve_path(dir, &json.text("/clips", "clips.json"));
        let clips = clips::read_file(&clip_file, &joints);
        let shapes = face::Shapes::find(
            out.iter()
                .flat_map(|m| m.morphs.iter().map(|s| s.name.as_str())),
        );
        let chains = dangle::find_chains(&joints, &tuning);
        let mut c = Character {
            joints,
            body,
            meshes: out,
            tuning,
            clips,
            coils,
            shapes,
            chains,
            rig: measured.clone(),
        };
        c.rig = c.own_rig(def, measured.clone());
        log::info!(
            "{}: a character with {} joints, {} shapes, {} clips, {} coils",
            file.display(),
            c.joints.len(),
            c.meshes.iter().map(|m| m.morphs.len()).sum::<usize>(),
            c.clips.len(),
            c.coils.len()
        );
        Some(c)
    }

    /// The rig her [`Pose`] walks on: the joints of the skeleton, and at the end of each shin a
    /// flat tip that neither has a heel to strike with nor toes to push off from.
    fn own_rig(&self, def: &Human, mut rig: Rig) -> Rig {
        let at = |k: usize| self.joints[k].rest;
        let b = &self.body;
        for side in 0..2 {
            rig.hip[side] = at(b.thigh[side]);
            rig.knee[side] = at(b.shin[side]);
            rig.ankle[side] = at(b.tip[side]);
            rig.shoulder[side] = at(b.upper[side]);
            rig.elbow[side] = at(b.fore[side]);
            rig.wrist[side] = at(b.hand[side]);
        }
        rig.pelvis = (rig.hip[0] + rig.hip[1]) * 0.5;
        // the trunk turns about the middle of the waist and the head about the middle of the
        // neck: the solver shares each turn between the two joints around it
        rig.waist = at(b.spine).lerp(at(b.chest), 0.4);
        rig.neck = at(b.neck);
        rig.head_pivot = at(b.neck).lerp(at(b.head), 0.5);
        rig.thigh = (rig.knee[1] - rig.hip[1]).length().max(0.05);
        rig.shin = (rig.ankle[1] - rig.knee[1]).length().max(0.05);
        rig.upper_arm = (rig.elbow[1] - rig.shoulder[1]).length().max(0.05);
        rig.forearm = (rig.wrist[1] - rig.elbow[1]).length().max(0.05);
        let tip = self.end(b.tip[1]);
        rig.sole = tip.z.min(rig.ankle[1].z - 0.005);
        rig.ankle_h = rig.ankle[1].z - rig.sole;
        // the tip's rim before and behind: all there is to tip over
        let half = self.tip_half();
        rig.heel = -half;
        rig.ball = half;
        rig.toe = half + 0.001;
        rig.ball_h = 0.0;
        rig.scale = if def.height > 0.5 {
            (def.height / 1.75).clamp(0.4, 1.6)
        } else {
            rig.scale
        };
        rig.seat_lift = if def.seat_height > 0.2 {
            (rig.hip[1].z - def.seat_height).clamp(0.03, 0.2)
        } else {
            self.tuning.thigh_radius
        };
        rig.arm_swing = 1.0;
        rig.gait = self
            .tuning
            .gaits
            .get(self.usual_gait())
            .and_then(|g| g.keys.first())
            .map(|k| gait::feet(self, k, k.speed, k.speed));
        rig
    }

    /// Half the width of the flat end of a leg, from the mesh.
    fn tip_half(&self) -> f32 {
        let k = self.body.tip[1];
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for m in &self.meshes {
            for (i, inf) in m.skin.iter().enumerate() {
                if inf.main() == k {
                    lo = lo.min(m.rest[i].y);
                    hi = hi.max(m.rest[i].y);
                }
            }
        }
        if hi > lo {
            ((hi - lo) * 0.5).clamp(0.01, 0.08)
        } else {
            0.036
        }
    }
}

pub(super) fn parse_json(bytes: &[u8]) -> std::result::Result<serde_json::Value, String> {
    // (editors on Windows like to begin a file with a byte order mark)
    let b = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    serde_json::from_slice(b).map_err(|e| format!("not JSON: {e}"))
}

type Order = HashMap<String, usize>;

/// The joints of all mesh files, every parent before its children, and where each name went.
fn joints_of(raws: &[Raw]) -> std::result::Result<(Vec<CharJoint>, Order), String> {
    let mut out: Vec<CharJoint> = Vec::new();
    let mut order = Order::new();
    for raw in raws {
        // (a chain of parents is never longer than there are joints; a loop just ends)
        for _ in 0..raw.joints.len() {
            let before = out.len();
            for (name, parent, rest) in &raw.joints {
                if order.contains_key(name) || !rest.is_finite() {
                    continue;
                }
                let up = match parent.and_then(|p| raw.joints.get(p)) {
                    None => None,
                    Some(p) => match order.get(&p.0) {
                        Some(k) => Some(*k),
                        None => continue,
                    },
                };
                order.insert(name.clone(), out.len());
                out.push(CharJoint {
                    name: name.clone(),
                    parent: up,
                    rest: *rest,
                    end: *rest,
                });
            }
            if out.len() == before {
                break;
            }
        }
    }
    if out.is_empty() {
        return Err("the model has no skeleton".into());
    }
    if out.len() > 250 {
        return Err(format!(
            "a skeleton of {} joints is more than a character may have",
            out.len()
        ));
    }
    Ok((out, order))
}

/// Where a joint without children ends: `character.json`'s `ends` (frame C) or, from the mesh,
/// as far as the vertices that go with it reach. (A glTF tells where joints begin, not how long
/// the last one of a chain is.)
fn find_ends(joints: &mut [CharJoint], meshes: &[CharMesh], human: &[HumanMesh], json: &Json) {
    for k in 0..joints.len() {
        let head = joints[k].rest;
        let kids: Vec<Vec3> = joints
            .iter()
            .filter(|j| j.parent == Some(k))
            .map(|j| j.rest)
            .collect();
        if let Some(first) = kids.first() {
            // (the middle of the children: the hand ends at the knuckles)
            let mid = kids.iter().copied().sum::<Vec3>() / kids.len() as f32;
            joints[k].end = if (mid - head).length() > 1e-4 {
                mid
            } else {
                *first
            };
            continue;
        }
        let key = format!("/ends/{}", joints[k].name);
        let given = json.nums::<3>(&key, [f32::NAN; 3]);
        if given.iter().all(|v| v.is_finite()) {
            joints[k].end = Vec3::from(given);
            continue;
        }
        let (mut sum, mut n) = (Vec3::ZERO, 0.0f32);
        let mut own: Vec<Vec3> = Vec::new();
        for (m, h) in meshes.iter().zip(human) {
            for (i, inf) in m.skin.iter().enumerate() {
                if inf.main() == k {
                    let p = h.data.positions[i];
                    sum += p;
                    n += 1.0;
                    own.push(p);
                }
            }
        }
        let up = joints[k]
            .parent
            .map(|p| head - joints[p].rest)
            .unwrap_or(-Vec3::Z);
        let mid = if n > 0.0 { sum / n - head } else { Vec3::ZERO };
        // (along the chain where the vertices do not say otherwise: a flat tuft's middle may lie
        // to the side)
        let dir = if mid.length() > 0.015 {
            mid.normalize()
                .lerp(up.normalize_or(mid.normalize()), 0.35)
                .normalize_or(-Vec3::Z)
        } else {
            up.normalize_or(-Vec3::Z)
        };
        let reach = own
            .iter()
            .map(|p| (*p - head).dot(dir))
            .fold(0.0f32, f32::max);
        let reach = if reach > 0.004 {
            reach
        } else {
            up.length().clamp(0.02, 0.1)
        };
        joints[k].end = head + dir * reach;
    }
}

impl CharMesh {
    fn build(raw: &Raw, mesh: &HumanMesh, order: &Order, body: &Body, hidden: &[bool]) -> CharMesh {
        let n = mesh.data.positions.len();
        let mut per: Vec<Vec<(u8, f32)>> = vec![Vec::new(); n];
        for (name, weights) in &raw.bones {
            let Some(&k) = order.get(name) else { continue };
            for (v, w) in weights {
                if let Some(list) = per
                    .get_mut(*v as usize)
                    .filter(|_| w.is_finite() && *w > 0.0)
                {
                    match list.iter_mut().find(|e| e.0 as usize == k) {
                        Some(e) => e.1 += *w,
                        None => list.push((k as u8, *w)),
                    }
                }
            }
        }
        let skin: Vec<JointInfluence> = per
            .into_iter()
            .map(|mut list| {
                list.sort_by(|a, b| b.1.total_cmp(&a.1));
                list.truncate(4);
                let total: f32 = list.iter().map(|e| e.1).sum();
                if total < 1e-5 {
                    // (a vertex nobody claims goes with the trunk, as in the ordinary figure)
                    return JointInfluence {
                        n: 1,
                        joint: [body.chest as u8, 0, 0, 0],
                        weight: [1.0, 0.0, 0.0, 0.0],
                    };
                }
                let mut inf = JointInfluence::default();
                for (k, w) in list {
                    // (a thousandth of a weight moves nothing and costs a matrix)
                    if w / total > 0.002 || inf.n == 0 {
                        inf.joint[inf.n as usize] = k;
                        inf.weight[inf.n as usize] = w;
                        inf.n += 1;
                    }
                }
                let sum: f32 = inf.weight.iter().sum();
                inf.weight.iter_mut().for_each(|w| *w /= sum);
                inf
            })
            .collect();
        let cape = hidden_part(mesh, &skin, hidden);
        CharMesh {
            rest: mesh.data.positions.iter().map(|p| (*p).into()).collect(),
            normals: mesh.data.normals.iter().map(|p| (*p).into()).collect(),
            skin,
            morphs: raw.morphs.clone(),
            emissive: raw.emissive.clone(),
            cape,
        }
    }
}

/// The vertices of the pieces that fold away with the hidden joints (the cape): the whole piece
/// a vertex on such a joint belongs to, for its hem at the shoulders hangs on the chest alone.
/// Pieces are what triangles join, vertices split at a texture seam counted as one.
fn hidden_part(mesh: &HumanMesh, skin: &[JointInfluence], hidden: &[bool]) -> Vec<bool> {
    fn root(up: &mut [u32], mut k: u32) -> u32 {
        while up[k as usize] != k {
            up[k as usize] = up[up[k as usize] as usize];
            k = up[k as usize];
        }
        k
    }
    let n = skin.len();
    let on = |i: usize| (0..skin[i].n as usize).any(|k| hidden[skin[i].joint[k] as usize]);
    if !(0..n).any(on) {
        return vec![false; n];
    }
    let mut up: Vec<u32> = (0..n as u32).collect();
    let mut at: HashMap<[i32; 3], u32> = HashMap::new();
    for (i, p) in mesh.data.positions.iter().enumerate() {
        let key = (*p * 20000.0).round().as_ivec3().to_array();
        let first = *at.entry(key).or_insert(i as u32);
        let (a, b) = (root(&mut up, first), root(&mut up, i as u32));
        up[b as usize] = a;
    }
    for t in mesh.data.indices.chunks_exact(3) {
        if t.iter().all(|&i| (i as usize) < n) {
            let a = root(&mut up, t[0]);
            for &i in &t[1..] {
                let b = root(&mut up, i);
                up[b as usize] = a;
            }
        }
    }
    let mut part = vec![false; n];
    for i in (0..n).filter(|&i| on(i)) {
        part[root(&mut up, i as u32) as usize] = true;
    }
    (0..n as u32)
        .map(|i| part[root(&mut up, i) as usize])
        .collect()
}
