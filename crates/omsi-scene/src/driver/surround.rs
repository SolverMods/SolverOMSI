//! What of a bus stands round its driver's seat, taken from the bus as it is now and made into
//! a [`Cab`]: what is drawn (hidden variants left out), each mesh where its animation has it,
//! the doors beside the seat shut and open, and the steering wheel as a ring.
//!
//! [`Surround::of`] only notes which meshes those are; [`Surround::build`] reads their
//! triangles and may run on another thread (a bus of the traffic keeps no vertices, they are
//! read from its files again).

use super::cab::{gather, thinned, wheel_profile, wheel_ring, Cab, Part, Parts, Round, Tri};
use super::{DriverCar, Shifter, Wheel};
use glam::{Mat4, Vec3};
use omsi_sim::VehicleType;
use std::sync::Arc;

/// How far round the seat point the bus is looked at (m: to the sides, back and forward, down
/// and up): her legs, arms, tail and head go no further.
const SIDES: f32 = 0.85;
const ALONG: (f32, f32) = (-0.6, 1.15);
const UPWARD: (f32, f32) = (-0.85, 1.05);
/// Corners this close (m) are one to the fit.
const CELL: f32 = 0.005;

struct Item {
    mesh: usize,
    xf: Mat4,
    part: Part,
    slots: Vec<bool>,
}

pub(super) struct Surround {
    ty: Arc<VehicleType>,
    hip: Vec3,
    fwd: Vec3,
    items: Vec<Item>,
    /// The steering wheel, its mesh and where that stands.
    wheel: Option<(Round, usize, Mat4)>,
    /// The throttle's and the brake's meshes.
    pedals: [Option<usize>; 2],
}

fn names(def: &omsi_model::MeshDef, words: &[&str]) -> bool {
    let has = |s: &str| {
        let s = s.to_lowercase();
        words.iter().any(|w| s.contains(w))
    };
    has(def.file.rsplit(['\\', '/']).next().unwrap_or(&def.file)) || def.mesh_ident.as_deref().is_some_and(has)
}

/// A variable that opens a door (or a hatch of the cab).
pub(super) fn door_var(name: &str) -> bool {
    let n = name.to_lowercase();
    ["door", "tuer", "tür", "drzwi", "kabin", "klappe_kab"].iter().any(|w| n.contains(w)) && !["light", "licht", "lamp", "taster", "button", "switch", "schalter", "sound", "snd", "release", "freigabe"].iter().any(|w| n.contains(w))
}

const SEAT_WORDS: &[&str] = &["sitz", "seat", "fotel", "siedz", "kreslo", "stuhl", "isri", "grammer", "asiento", "siege", "сиден", "кресл", "drivpos"];
const PEDAL_VARS: &[&str] = &["throttle", "brake", "clutch", "pedal", "gaspedal", "bremspedal", "kupplung"];

impl Surround {
    pub fn of(v: &impl DriverCar, hip: Vec3, heading: f32, wheel: Option<(&Wheel, Vec3, Vec3, Vec3, Vec3)>, shifter: Option<&Shifter>) -> Surround {
        let ty = v.shared_ty();
        let h = heading.to_radians();
        let fwd = Vec3::new(h.sin(), h.cos(), 0.0);
        let (from, to) = Self::place(hip, fwd);
        let mut items = Vec::new();
        let mut pedals = [None; 2];
        let open = v.transforms_with(&door_var, 1.0);
        let shut = v.transforms_with(&door_var, 0.0);
        let steers = |i: usize| ty.model.meshes[ty.meshes[i].def_index].animations.iter().any(|a| a.variable.to_ascii_lowercase().starts_with("axle_steering") && a.factor.abs() >= 200.0);
        for (i, vm) in ty.meshes.iter().enumerate() {
            let def = &ty.model.meshes[vm.def_index];
            // (4: only the traffic's copies show it)
            let seen = def.viewpoint == 0 || def.viewpoint & 3 != 0;
            if !seen || def.is_shadow || !vm.skin.is_empty() || !v.drawn(i, None) || steers(i) || wheel.is_some_and(|w| w.0.mesh == i) {
                continue;
            }
            let near = |xf: &Mat4| {
                let Some(&(lo, hi)) = ty.mesh_boxes.get(i) else { return true };
                let (mut a, mut b) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
                for k in 0..8 {
                    let p = xf.transform_point3(Vec3::new(if k & 1 == 0 { lo.x } else { hi.x }, if k & 2 == 0 { lo.y } else { hi.y }, if k & 4 == 0 { lo.z } else { hi.z }));
                    (a, b) = (a.min(p), b.max(p));
                }
                a.cmple(to).all() && b.cmpge(from).all()
            };
            let xf = v.mesh_transform(i).unwrap_or(Mat4::IDENTITY);
            let slots: Vec<bool> = (0..vm.materials.len().max(1)).map(|s| v.drawn(i, Some(s))).collect();
            let door = def.animations.iter().any(|a| door_var(&a.variable)) || vm_parent_door(&ty, i);
            if let (true, Some(open), Some(shut)) = (door, &open, &shut) {
                for x in [shut.get(i), open.get(i)].into_iter().flatten() {
                    if near(x) {
                        items.push(Item { mesh: i, xf: *x, part: Part::Door, slots: slots.clone() });
                    }
                }
                continue;
            }
            if !near(&xf) {
                continue;
            }
            let low = xf.transform_point3(ty.mesh_bounds.get(i).map(|b| b.0).unwrap_or(Vec3::ZERO)).z < hip.z - 0.12;
            let pedal = low && (names(def, &["pedal"]) || def.animations.iter().any(|a| PEDAL_VARS.contains(&a.variable.to_lowercase().as_str())));
            let part = if shifter.is_some_and(|s| s.mesh == i) {
                Part::Lever
            } else if pedal {
                Part::Pedal
            } else {
                Part::Fixed
            };
            if pedal {
                for (k, words) in [["throttle", "gas"], ["brake", "brems"]].iter().enumerate() {
                    if pedals[k].is_none() && def.animations.iter().any(|a| words.iter().any(|w| a.variable.to_lowercase().contains(w))) {
                        pedals[k] = Some(i);
                    }
                }
            }
            items.push(Item { mesh: i, xf, part, slots });
        }
        let wheel = wheel.map(|(w, centre, axis, up, right)| (Round { centre, axis, up, right, radius: w.radius, tube: w.tube }, w.mesh, v.mesh_transform(w.mesh).unwrap_or(Mat4::IDENTITY)));
        Surround { ty, hip, fwd, items, wheel, pedals }
    }

    /// What tells this cab from another of the same bus: which of its meshes are drawn round the
    /// seat and where they stand (to some centimetres) - another dashboard, a cash desk that is
    /// hidden, a sun blind pulled down - and whether its doors are known shut and open. Switches
    /// and lamps, smaller than a hand, count for nothing: they come and go all the time.
    pub fn mark(&self, to: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        for i in &self.items {
            let (lo, hi) = self.ty.mesh_boxes.get(i.mesh).copied().unwrap_or_default();
            if (hi - lo).max_element() < super::cab::SMALL && i.part != Part::Lever {
                continue;
            }
            let middle = i.xf.transform_point3((lo + hi) * 0.5);
            (i.mesh, i.part as u8, &i.slots, (middle * 20.0).round().to_array().map(|x| x as i32)).hash(to);
        }
    }

    /// The box round the seat that is looked at.
    fn place(hip: Vec3, fwd: Vec3) -> (Vec3, Vec3) {
        let right = Vec3::new(fwd.y, -fwd.x, 0.0);
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for (side, along) in [(-SIDES, ALONG.0), (SIDES, ALONG.0), (-SIDES, ALONG.1), (SIDES, ALONG.1)] {
            let p = hip + right * side + fwd * along;
            (lo, hi) = (lo.min(p), hi.max(p));
        }
        (lo + Vec3::Z * UPWARD.0, hi + Vec3::Z * UPWARD.1)
    }

    /// The cab - every triangle of it, or only what the fit needs - and where a foot goes on the
    /// throttle and on the brake.
    pub fn build(&self, whole: bool) -> (Cab, [Option<Vec3>; 2]) {
        let around = Self::place(self.hip, self.fwd);
        let mut tris: Vec<Tri> = Vec::new();
        for item in &self.items {
            let Some(data) = self.ty.mesh_data(item.mesh) else { continue };
            gather(&mut tris, &data, &item.xf, around, item.part, item.mesh as u32, |s| item.slots.get(s).copied().unwrap_or(true));
        }
        self.find_seat(&mut tris);
        if !whole {
            tris = thinned(&tris, CELL);
        }
        if let Some((round, mesh, xf)) = &self.wheel {
            let own = self.ty.mesh_data(*mesh);
            let inside = wheel_profile(round, own.iter().flat_map(|d| d.positions.iter().map(|p| xf.transform_point3(*p))));
            wheel_ring(&mut tris, round, &inside);
        }
        let cab = Cab::new(tris);
        let plate = |mesh: Option<usize>| {
            let own: Vec<Vec3> = cab.tris().iter().filter(|t| t.part == Part::Pedal && Some(t.mesh as usize) == mesh).flat_map(|t| t.v).collect();
            let (lo, hi) = own.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(a, b), p| (a.min(*p), b.max(*p)));
            let mid = (lo + hi) * 0.5;
            // (a pedal hanging from under the dashboard is stepped on at its lower end)
            let from = mid.with_z(hi.z + 0.02);
            (own.len() > 2).then(|| cab.floor_under(from, hi.z - lo.z + 0.05, Parts::only(Part::Pedal)).map(|c| c.at)).flatten()
        };
        let pedals = self.pedals.map(plate);
        (cab, pedals)
    }

    /// Mark the triangles of the driver's seat: the meshes named so (or moved by the seat's
    /// spring) round the seat point, and of whatever else the cushion under the hips and the
    /// back behind them are part of, what lies in the seat's own place.
    fn find_seat(&self, tris: &mut [Tri]) {
        let right = Vec3::new(self.fwd.y, -self.fwd.x, 0.0);
        let local = |p: Vec3| {
            let d = p - self.hip;
            Vec3::new(d.dot(right), d.dot(self.fwd), d.z)
        };
        // (across, along and up from the seat point: cushion, back, arm- and headrests)
        let inside = |p: Vec3, side: f32| {
            let q = local(p);
            q.x.abs() < side && q.y > -0.75 && q.y < 0.45 && q.z > -0.6 && q.z < 0.95
        };
        let named: Vec<bool> = self
            .ty
            .meshes
            .iter()
            .map(|m| {
                let def = &self.ty.model.meshes[m.def_index];
                names(def, SEAT_WORDS) || def.animations.iter().any(|a| a.variable.eq_ignore_ascii_case("Driver_Seat_VertTransl"))
            })
            .collect();
        let probe = Cab::new(tris.iter().filter(|t| t.part == Part::Fixed).copied().collect());
        let mut bears = std::collections::HashSet::new();
        for (dx, dy) in [(0.0, 0.0), (-0.08, 0.05), (0.08, 0.05), (0.0, 0.15), (0.0, -0.08)] {
            let from = self.hip + right * dx + self.fwd * dy + Vec3::Z * 0.12;
            if let Some(c) = probe.floor_under(from, 0.35, Parts::ALL) {
                bears.insert(probe.tris()[c.tri as usize].mesh);
            }
        }
        for (dx, dz) in [(0.0, 0.25), (-0.08, 0.35), (0.08, 0.35), (0.0, 0.45)] {
            let from = self.hip + right * dx + Vec3::Z * dz;
            if let Some(c) = probe.crossing(from, from - self.fwd * 0.5, Parts::ALL) {
                bears.insert(probe.tris()[c.tri as usize].mesh);
            }
        }
        for t in tris.iter_mut().filter(|t| t.part == Part::Fixed) {
            let k = t.mesh as usize;
            let named = named.get(k).copied().unwrap_or(false);
            if (named && t.v.iter().any(|p| inside(*p, 0.45))) || (bears.contains(&t.mesh) && t.v.iter().all(|p| inside(*p, 0.36))) {
                t.part = Part::Seat;
            }
        }
    }

}

pub(super) fn mesh_name(ty: &VehicleType, mesh: u32) -> String {
    match ty.meshes.get(mesh as usize) {
        Some(m) => m.file.file_name().unwrap_or_default().to_string_lossy().into_owned(),
        None => "steering wheel".into(),
    }
}

/// Whether mesh `i` hangs on (`[animparent]`) something a door variable moves.
fn vm_parent_door(ty: &VehicleType, mut i: usize) -> bool {
    for _ in 0..4 {
        let def = &ty.model.meshes[ty.meshes[i].def_index];
        let Some(name) = def.anim_parent.as_deref().map(str::trim).filter(|n| !n.is_empty()) else { return false };
        let Some(p) = ty.meshes.iter().position(|m| ty.model.meshes[m.def_index].mesh_ident.as_deref().is_some_and(|n| n.trim().eq_ignore_ascii_case(name))) else { return false };
        if p == i {
            return false;
        }
        if ty.model.meshes[ty.meshes[p].def_index].animations.iter().any(|a| door_var(&a.variable)) {
            return true;
        }
        i = p;
    }
    false
}
