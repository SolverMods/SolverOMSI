//! `OMSI_CHECK_CAB`: whether a character at the wheel is anywhere in the bus round her. Sat
//! down, the wheel turned from lock to lock, the bus braked hard and thrown into bends, and every
//! gesture she may make on a seat played, each part of her is held against the bus's triangles: as
//! the lines with a thickness the fit reckons with, and vertex by vertex as she is drawn. The
//! deepest places are written to the log, with what she is in there.
//!
//! What counts as seen ([`Report::seen`]) is her skin in the bus as it is drawn - the steering
//! wheel with its spokes where they are, not the shape they sweep - and her arms and tail in the
//! rest of her. (In a switch or a stalk nothing is deeper than that is thick.) Not counted, for nobody can see it: the body in its cushion (an upper arm or the
//! tail as far as cushions give way), a hand round the rim, the hub or the lever, a foot on a pedal
//! and the soles on the floor.

use super::body::{place, Limb, Stand};
use super::cab::{Cab, Part, Parts, Tri};
use super::fit::Fit;
use super::surround::mesh_name;
use super::*;
use omsi_sim::human::character::Character;
use omsi_sim::VehicleType;
use rayon::prelude::*;
use std::collections::BTreeMap;

/// The deepest a part went (m), what into, where (bus frame) and when.
#[derive(Clone, Debug)]
pub struct Deep {
    pub depth: f32,
    pub into: String,
    pub at: Vec3,
    pub when: String,
}

/// What she is doing when she is looked at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Phase {
    Rest,
    Steering,
    Braking,
    Gesture,
}

impl Phase {
    pub const ALL: [Phase; 4] = [Phase::Rest, Phase::Steering, Phase::Braking, Phase::Gesture];
}

/// What was found, for her sitting one way.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub slide: f32,
    /// How far she leans forward over her hips (degrees), and how much of it is the seat's doing.
    pub lean: f32,
    pub extra_lean: f32,
    /// The farthest she leans after the wheel in a turn of it (degrees more).
    pub most_lean: f32,
    pub coil: String,
    pub rest: [f32; 2],
    /// Per part: as a line with a thickness, and by her skin.
    pub lines: BTreeMap<Limb, Deep>,
    pub skin: BTreeMap<Limb, Deep>,
    /// The deepest anybody can see, by what she is doing, in the bus and in herself.
    pub seen: BTreeMap<(Phase, Limb), Deep>,
    pub own: BTreeMap<(Phase, Limb), Deep>,
    /// The deepest place of each gesture.
    pub gestures: Vec<(String, Limb, Deep)>,
    /// The gestures that could not be made, so nothing is known of them.
    pub not_made: Vec<String>,
    /// The farthest a closed hand's bar was from the rim it holds (m).
    pub off_rim: f32,
    pub off_when: String,
    /// How straight an arm got (1: held out).
    pub stretch: f32,
    /// Milliseconds a frame took on average: posed, skinned.
    pub took: [f32; 2],
}

impl Report {
    /// One line for each part that is anywhere near the bus.
    pub fn rows(&self) -> Vec<String> {
        let cm = |d: Option<&Deep>| d.map_or("    -".to_string(), |d| format!("{:5.1}", d.depth * 100.0));
        Limb::ALL
            .iter()
            .filter(|l| self.lines.contains_key(l) || self.skin.contains_key(l))
            .map(|l| {
                let (a, b) = (self.lines.get(l), self.skin.get(l));
                let w = b.or(a);
                let place = w.map_or(String::new(), |w| format!("{} at ({:.2}, {:.2}, {:.2}), {}", w.into, w.at.x, w.at.y, w.at.z, w.when));
                format!("{:<16} lines {} cm, skin {} cm  {}", l.name(), cm(a), cm(b), place)
            })
            .collect()
    }

    /// The deepest her skin is in anything (m).
    pub fn worst(&self) -> f32 {
        self.skin.values().map(|d| d.depth).fold(0.0, f32::max)
    }
}

/// The vehicle with its steering wheel turned by the check.
struct Turned<'a, C> {
    car: &'a C,
    var: String,
    value: f32,
    mesh: usize,
    turn: Mat4,
    /// How far it has gone.
    at: DVec3,
}

impl<C: DriverCar> DriverCar for Turned<'_, C> {
    fn ty(&self) -> &VehicleType {
        self.car.ty()
    }
    fn position(&self) -> DVec3 {
        self.at
    }
    fn body_rotation(&self) -> Mat4 {
        Mat4::IDENTITY
    }
    fn var(&self, name: &str) -> Option<f32> {
        if name == self.var { Some(self.value) } else { self.car.var(name) }
    }
    fn seat_travel(&self) -> f32 {
        self.car.seat_travel()
    }
    fn mesh_transform(&self, i: usize) -> Option<Mat4> {
        let t = self.car.mesh_transform(i);
        if i == self.mesh { Some(self.turn * t.unwrap_or(Mat4::IDENTITY)) } else { t }
    }
    fn anim_factor(&self, i: usize, anim: usize) -> Option<f32> {
        self.car.anim_factor(i, anim)
    }
    fn shared_ty(&self) -> Arc<VehicleType> {
        self.car.shared_ty()
    }
    fn drawn(&self, i: usize, slot: Option<usize>) -> bool {
        self.car.drawn(i, slot)
    }
    fn transforms_with(&self, moves: &dyn Fn(&str) -> bool, value: f32) -> Option<Vec<Mat4>> {
        self.car.transforms_with(moves, value)
    }
}

/// What a part of the bus is, for the log.
fn named(p: Part) -> &'static str {
    match p {
        Part::Fixed => "",
        Part::Seat => " (seat)",
        Part::Door => " (door)",
        Part::Pedal => " (pedal)",
        Part::Rim => " (rim)",
        Part::Hub => " (hub)",
        Part::Lever => " (lever)",
    }
}

/// Every vertex that counts: its mesh and number, limb and joint, and the middle of the limb
/// beside it (rest frame).
struct Skin {
    points: Vec<(usize, usize, Limb, usize, Vec3)>,
    /// Her own triangles, by the joint that carries them (rest frame).
    parts: Vec<(Limb, usize, Cab)>,
}

impl Skin {
    fn of(ty: &HumanType, ch: &Character, body: &super::body::Body) -> Skin {
        let mut points = Vec::new();
        let mut own: BTreeMap<usize, Vec<Tri>> = BTreeMap::new();
        for (k, m) in ty.meshes.iter().enumerate() {
            let away = ch.folds_away(k);
            let joints = ch.vertex_joints(k);
            for t in m.data.indices.chunks_exact(3) {
                let t = [t[0] as usize, t[1] as usize, t[2] as usize];
                let j = joints[t[0]];
                if t.iter().all(|i| joints[*i] == j && !away.get(*i).copied().unwrap_or(false)) {
                    own.entry(j).or_default().push(Tri { v: t.map(|i| m.data.positions[i]), part: Part::Fixed, thick: 0.0, mesh: k as u32, most: f32::MAX });
                }
            }
            for (i, j) in joints.into_iter().enumerate() {
                let rest = m.data.positions[i];
                let Some(p) = body.pieces.iter().find(|p| p.joint == j).filter(|_| !away.get(i).copied().unwrap_or(false)) else { continue };
                // (what the leg stands on is no obstacle)
                if matches!(p.limb, Limb::Shin(_)) && rest.z < 0.03 {
                    continue;
                }
                points.push((k, i, p.limb, j, p.middle(rest)));
            }
        }
        let parts = own.into_iter().filter_map(|(j, t)| Some((Limb::of(&ch.joints()[j].name)?, j, Cab::new(t)))).collect();
        Skin { points, parts }
    }

    /// The deepest point of each limb in another part of herself it must keep clear of
    /// ([`Limb::minds`]), by her own triangles.
    fn in_herself(&self, f: &DriverFigure, ch: &Character, stand: &Stand) -> BTreeMap<Limb, (Limb, f32, Vec3)> {
        let Some(her) = &f.her else { return BTreeMap::new() };
        let places: Vec<_> = (0..ch.joints().len()).map(|j| place(&her.state, stand, j)).collect();
        let skins = &f.skins;
        let deepest = |points: &[(usize, usize, Limb, usize, Vec3)]| {
            let mut own: BTreeMap<Limb, (Limb, f32, Vec3)> = BTreeMap::new();
            for &(k, i, limb, joint, mid) in points {
                let (Some(at), Some(p)) = (places[joint], skins.get(k).and_then(|s| s.0.get(i))) else { continue };
                let (mid, p) = (at.p + at.r * (mid - ch.joints()[joint].rest), stand.point(*p));
                for (other, j, tris) in self.parts.iter().filter(|o| limb.minds(o.0)) {
                    let Some(o) = places[*j] else { continue };
                    let back = |q: Vec3| ch.joints()[*j].rest + o.r.inverse() * (q - o.p);
                    if let Some(c) = tris.crossing(back(mid), back(p), Parts::ALL) {
                        if own.get(&limb).is_none_or(|d| c.depth > d.1) {
                            own.insert(limb, (*other, c.depth, p));
                        }
                    }
                }
            }
            own
        };
        let all: Vec<_> = self.points.par_chunks(512).map(deepest).collect();
        let mut out: BTreeMap<Limb, (Limb, f32, Vec3)> = BTreeMap::new();
        for (l, c) in all.into_iter().flatten() {
            if out.get(&l).is_none_or(|o| c.1 > o.1) {
                out.insert(l, c);
            }
        }
        out
    }

    /// The deepest point of each limb in the cab and in the steering `wheel` (its own triangles as
    /// its mesh has them, and the way from there into the bus).
    fn worst(&self, cab: &Cab, wheel: Option<(&Cab, Mat4)>, f: &DriverFigure, ch: &Character, stand: &Stand, mut each: impl FnMut(Limb, super::cab::Contact, bool)) {
        let Some(her) = &f.her else { return };
        let wheel = wheel.map(|(c, xf)| (c, xf, xf.inverse()));
        let places: Vec<_> = (0..ch.joints().len()).map(|j| place(&her.state, stand, j)).collect();
        let skins = &f.skins;
        let deepest = |points: &[(usize, usize, Limb, usize, Vec3)]| {
            let mut own: BTreeMap<(Limb, bool), super::cab::Contact> = BTreeMap::new();
            for &(k, i, limb, joint, mid) in points {
                let (Some(at), Some(p)) = (places[joint], skins.get(k).and_then(|s| s.0.get(i))) else { continue };
                let mid = at.p + at.r * (mid - ch.joints()[joint].rest);
                let p = stand.point(*p);
                let parts = limb.clear_of();
                let mut found = [cab.crossing(mid, p, parts.without(Part::Hub).without(Part::Rim)).map(|c| (c, false)), None];
                if let (Some((w, xf, back)), true) = (wheel, parts.has(Part::Hub)) {
                    found[1] = w.crossing(back.transform_point3(mid), back.transform_point3(p), Parts::ALL).map(|c| (super::cab::Contact { at: xf.transform_point3(c.at), ..c }, true));
                }
                for (c, w) in found.into_iter().flatten() {
                    if own.get(&(limb, w)).is_none_or(|d| c.depth > d.depth) {
                        own.insert((limb, w), c);
                    }
                }
            }
            own
        };
        let all: Vec<_> = self.points.par_chunks(1024).map(deepest).collect();
        for ((limb, w), c) in all.into_iter().flatten() {
            each(limb, c, w);
        }
    }
}

/// How far the wheel is turned each way (radians of the road wheels), when the bus does not say.
const LOCK: f32 = 0.75;
const DT: f32 = 1.0 / 30.0;

impl DriverFigure {
    fn check_way(&mut self, v: &impl DriverCar, cab: &Cab, skin: &Skin, fit: Fit) -> Option<Report> {
        let ch = self.ty.character.clone()?;
        let stand = {
            let mut s = self.her_seat(v).stand(fit.slide);
            s.heading = self.heading;
            s
        };
        let mut r = Report { slide: fit.slide, extra_lean: fit.lean, coil: fit.coil.clone().unwrap_or_else(|| ch.tuning().default_coil.clone()), rest: fit.rest, ..Default::default() };
        let gestures: Vec<String> = ch.gestures().filter(|g| g.starts_with("seat")).map(str::to_string).collect();
        self.her.as_mut()?.sit(fit);
        self.settled = false;
        self.shift = ShiftState::default();

        let frame = self.wheel.as_ref().map(|w| (w.mesh, w.var.clone(), v.anim_factor(w.mesh, w.anim).unwrap_or(w.factor), Self::wheel_frame(w, v)));
        let lock = v.lock().unwrap_or(LOCK);
        let turned = |x: f32| {
            let (mesh, var, factor, (_, centre, axis, ..)) = frame.clone().unwrap_or((usize::MAX, String::new(), 0.0, Default::default()));
            let from = v.var(&var).unwrap_or(0.0);
            let angle = -((x - from) * factor).to_radians();
            let turn = Mat4::from_translation(centre) * Mat4::from_axis_angle(axis.normalize_or(Vec3::Z), angle) * Mat4::from_translation(-centre);
            Turned { car: v, var, value: x, mesh, turn, at: DVec3::ZERO }
        };
        let mut frames = 0u32;
        // the wheel as it is drawn, to be turned with its mesh
        let drawn_wheel = frame.as_ref().and_then(|w| {
            let d = v.ty().mesh_data(w.0)?;
            let at = |i: u32| d.positions[i as usize];
            Some((w.0, Cab::new(d.indices.chunks_exact(3).map(|t| Tri { v: [at(t[0]), at(t[1]), at(t[2])], part: Part::Hub, thick: 0.0, mesh: w.0 as u32, most: f32::MAX }).collect())))
        });
        let mut look = |f: &mut DriverFigure, car: &Turned<_>, phase: Phase, when: &str, near: bool, r: &mut Report| {
            let t0 = std::time::Instant::now();
            f.pose_her(car, DT);
            let t1 = std::time::Instant::now();
            f.skins.resize_with(f.ty.meshes.len(), Default::default);
            if let Some(her) = &mut f.her {
                for (k, (pos, nrm)) in f.skins.iter_mut().enumerate() {
                    her.state.skin(&ch, k, pos, nrm);
                }
            }
            r.took[0] += (t1 - t0).as_secs_f32() * 1000.0;
            r.took[1] += t1.elapsed().as_secs_f32() * 1000.0;
            frames += 1;
            if !near {
                return;
            }
            let Some(her) = &f.her else { return };
            r.most_lean = r.most_lean.max(f.lean);
            // (where the hands are on the rim, and which is on its way to another hold)
            let hold = if phase != Phase::Gesture { [0, 1].map(|k| format!(", {} at {:.0}{}", ["left", "right"][k], f.hands[k].seen(f.theta).0, if f.hands[k].mv.is_some() { " (moving)" } else { "" })).concat() } else { String::new() };
            // (what she does by herself meanwhile)
            let doing = if phase == Phase::Gesture { None } else { her.state.playing(&ch) }.map_or(String::new(), |g| format!(", {g}"));
            let when = &format!("{when}{hold}{doing}");
            let deeper = |all: &mut BTreeMap<Limb, Deep>, limb: Limb, c: super::cab::Contact| {
                if all.get(&limb).is_none_or(|d| c.depth > d.depth) {
                    let t = &cab.tris()[c.tri as usize];
                    all.insert(limb, Deep { depth: c.depth, into: format!("{}{}", mesh_name(v.ty(), t.mesh), named(t.part)), at: c.at, when: when.to_string() });
                }
            };
            let state = &her.state;
            let touches: Vec<_> = her.body.pieces.par_iter().filter_map(|p| Some((p.limb, p.touch(cab, &place(state, &stand, p.joint)?, 0.0)?))).collect();
            for (l, c) in touches {
                deeper(&mut r.lines, l, c);
            }
            let wheel = drawn_wheel.as_ref().map(|(mesh, cab)| (cab, car.mesh_transform(*mesh).unwrap_or(Mat4::IDENTITY)));
            let fists = [0, 1].map(|k| f.grip_rest[k].zip(her.state.posed().and_then(|p| p.bones.get(hand_slot(k)).copied())).map(|(rest, b)| stand.point(Vec3::from(b.transform_point3a(rest.into())))));
            skin.worst(cab, wheel, f, &ch, &stand, |l, c, in_wheel| {
                let (part, into) = if in_wheel {
                    // (how far that is from the fist that holds it)
                    let fist = if let Limb::Forearm(k) = l { fists[k as usize].map(|p| p.distance(c.at)) } else { None };
                    (Part::Hub, format!("steering wheel{}", fist.map_or(String::new(), |d| format!(" {:.0} cm from her fist", d * 100.0))))
                } else {
                    let t = &cab.tris()[c.tri as usize];
                    (t.part, format!("{}{}", mesh_name(v.ty(), t.mesh), named(t.part)))
                };
                let found = Deep { depth: c.depth - l.sinks(part), into, at: c.at, when: when.to_string() };
                if r.skin.get(&l).is_none_or(|d| found.depth > d.depth) {
                    r.skin.insert(l, found.clone());
                }
                if r.seen.get(&(phase, l)).is_none_or(|d| found.depth > d.depth) {
                    r.seen.insert((phase, l), found);
                }
            });
            for (l, (into, depth, at)) in skin.in_herself(f, &ch, &stand) {
                if r.own.get(&(phase, l)).is_none_or(|d| depth > d.depth) {
                    r.own.insert((phase, l), Deep { depth, into: format!("her {}", into.name()), at, when: when.to_string() });
                }
            }
            // the hands on the rim
            let off = her.state.hand_off();
            let (away, posed) = (f.away(), her.state.posed());
            if let (Some(posed), Some(t)) = (posed, f.rim_points(car)) {
                for k in (0..2).filter(|&k| !away[k] && off[k] < 0.02 && f.hands[k].mv.is_none()) {
                    if let (Some(rest), Some(b)) = (f.grip_rest[k], posed.bones.get(hand_slot(k))) {
                        let off = (stand.point(Vec3::from(b.transform_point3a(rest.into()))) - t[k]).length();
                        if off > r.off_rim {
                            let doing = her.state.playing(&ch).map_or(String::new(), |g| format!(" in {g}"));
                            (r.off_rim, r.off_when) = (off, format!("{when}{doing}, the {} hand at {:.0} deg", ["left", "right"][k], f.hands[k].seen(f.theta).0));
                        }
                    }
                    let rig = ch.rig();
                    let at = |n: &str| ch.joint_index(&format!("{n}.{}", ["L", "R"][k])).and_then(|j| her.state.joint(j)).map(|j| j.0).unwrap_or_default();
                    r.stretch = r.stretch.max((at("Hand") - at("UpperArm")).length() / (rig.upper_arm + rig.forearm));
                }
            }
        };
        let straight = v.var(&frame.as_ref().map(|f| f.1.clone()).unwrap_or_default()).unwrap_or(0.0);
        let car = turned(straight);
        for k in 0..45 {
            look(self, &car, Phase::Rest, &format!("sat down for {:.1} s", k as f32 * DT), k % 9 == 0, &mut r);
        }
        if let Some(her) = &self.her {
            let at = |n: &str| ch.joint_index(n).and_then(|j| her.state.joint(j)).map(|j| j.0).unwrap_or_default();
            let up = at("Neck") - at("Hips");
            r.lean = up.y.atan2(up.z).to_degrees();
        }
        if let Some((.., factor, _)) = &frame {
            // a turn of the wheel a second and a half, there and back again
            let step = (240.0 / factor.abs()).max(1e-4) * DT;
            let mut x = straight;
            let mut n = 0;
            for to in [lock, -lock, 0.0] {
                while (x - to).abs() > step * 0.5 {
                    x += (to - x).clamp(-step, step);
                    n += 1;
                    let car = turned(x);
                    look(self, &car, Phase::Steering, &format!("wheel at {:.0} deg", x * factor), n % 5 == 0, &mut r);
                }
            }
        }
        // braked and thrown about (m/s2): what hangs loose on her goes on its way
        for (when, a) in [("in a full brake", Vec3::Y * -7.0), ("driving off", Vec3::Y * 2.0), ("in a bend to the left", Vec3::X * -3.0), ("in a bend to the right", Vec3::X * 3.0)] {
            for k in 0..45 {
                let t = k as f32 * DT;
                let mut car = turned(straight);
                car.at = (a * (0.5 * t * t)).as_dvec3();
                look(self, &car, Phase::Braking, when, k % 3 == 0, &mut r);
            }
        }
        for k in 0..120 {
            look(self, &car, Phase::Rest, &format!("at rest again for {:.1} s", k as f32 * DT), k > 60 && k % 9 == 0, &mut r);
        }
        let made: Vec<String> = gestures.into_iter().filter(|g| self.her.as_ref().is_some_and(|h| h.has_room(g))).collect();
        for g in made {
            let before = std::mem::take(&mut r.skin);
            if !self.her.as_mut().is_some_and(|her| her.play(&ch, &g)) {
                log::error!("cab check: {g} cannot be made: nothing of it was looked at");
                r.not_made.push(g);
                r.skin = before;
                continue;
            }
            for k in 0..420 {
                look(self, &car, Phase::Gesture, &format!("{g} {:.1} s", k as f32 * DT), k % 3 == 0 || k < 15, &mut r);
                if k > 20 && self.her.as_ref().is_none_or(|h| h.state.playing(&ch).is_none()) {
                    break;
                }
            }
            if let Some((l, d)) = r.skin.iter().max_by(|a, b| a.1.depth.total_cmp(&b.1.depth)) {
                r.gestures.push((g.clone(), *l, d.clone()));
            }
            for (l, d) in before {
                if r.skin.get(&l).is_none_or(|o| d.depth > o.depth) {
                    r.skin.insert(l, d);
                }
            }
        }
        r.took = r.took.map(|t| t / frames.max(1) as f32);
        Some(r)
    }

    /// The points of the rim the hands hold now.
    fn rim_points(&self, v: &impl DriverCar) -> Option<[Vec3; 2]> {
        let w = self.wheel.as_ref()?;
        let (_, centre, _, up, right) = Self::wheel_frame(w, v);
        Some([0, 1].map(|k| centre + rim_at(up, right, self.hands[k].seen(self.theta).0.to_radians()).0 * w.radius))
    }
}

/// Hold the character at the wheel of `v` against its cab, sat down as she sits anywhere and as
/// the fit has her: both reports (the first only when `anywhere`), or `None` for an ordinary
/// figure.
pub fn check(f: &mut DriverFigure, v: &impl DriverCar, anywhere: bool) -> Option<(Option<Report>, Report)> {
    let ch = f.ty.character.clone()?;
    f.her_wait(v);
    let fitted = f.her.as_ref()?.fit.clone();
    let (cab, _) = f.surround(v).build(true);
    let skin = Skin::of(&f.ty, &ch, &f.her.as_ref()?.body);
    // (`None` when that is not asked for: how she would sit anywhere)
    let before = if anywhere { Some(f.check_way(v, &cab, &skin, Fit::plain(&ch))?) } else { None };
    let after = f.check_way(v, &cab, &skin, fitted.clone())?;
    for (name, r) in before.iter().map(|b| ("as anywhere", b)).chain([("as fitted", &after)]) {
        log::info!(
            "cab check, {name}: seat slid {:.2} m, leaning {:.1} deg ({:.1} for the wheel, {:.1} at most while steering), tail {}, hands at {:.0} {:.0}, arm {:.2} straight, {:.1} cm off the rim at most ({}), {:.2} + {:.2} ms a frame",
            r.slide,
            r.lean,
            r.extra_lean,
            r.most_lean,
            r.coil,
            r.rest[0],
            r.rest[1],
            r.stretch,
            r.off_rim * 100.0,
            r.off_when,
            r.took[0],
            r.took[1]
        );
        for row in r.rows() {
            log::info!("cab check, {name}: {row}");
        }
        for ((what, of), kind) in r.seen.iter().map(|s| (s, "in the bus")).chain(r.own.iter().map(|s| (s, "in herself"))).filter(|((_, d), _)| d.depth > 0.01) {
            log::info!("cab check, {name}, seen {kind}: {:?} | {} | {:.1} cm | {} | {}", what.0, what.1.name(), of.depth * 100.0, of.into, of.when);
        }
        for (g, l, d) in &r.gestures {
            log::info!("cab check, {name}: {g}: {} {:.1} cm in {}", l.name(), d.depth * 100.0, d.into);
        }
    }
    // (as she was)
    if let Some(her) = &mut f.her {
        her.sit(fitted);
    }
    f.settled = false;
    f.shift = ShiftState::default();
    Some((before, after))
}

impl DriverFigure {
    /// The figure on the seat of `v` with nothing to draw it with: for the tools that look at
    /// cabs.
    pub fn undrawn(v: &impl DriverCar, ty: Arc<HumanType>) -> Option<DriverFigure> {
        let seat = seat_of(v).or_else(|| seat_by_view(v.ty()))?;
        Some(DriverFigure::bare(v, seat, ty))
    }

    /// Where the figure's hips are (model frame).
    pub fn hips(&self) -> Vec3 {
        self.hip
    }

    /// The triangles round the seat (their mesh and whether they are the seat's, a door's, the
    /// steering wheel's: 0 fixed, 1 seat, 2 door, 3 the rest).
    pub fn cab_triangles(&self, v: &impl DriverCar) -> Vec<([Vec3; 3], u8, u32)> {
        let kind = |p: Part| match p {
            Part::Fixed => 0,
            Part::Seat => 1,
            Part::Door => 2,
            _ => 3,
        };
        let mut all: Vec<_> = self.surround(v).build(true).0.tris().iter().filter(|t| t.mesh != u32::MAX).map(|t| (t.v, kind(t.part), t.mesh)).collect();
        // (the steering wheel as it is, not as the check has it)
        if let Some(w) = &self.wheel {
            let xf = v.mesh_transform(w.mesh).unwrap_or(Mat4::IDENTITY);
            if let Some(d) = v.ty().mesh_data(w.mesh) {
                let at = |i: u32| xf.transform_point3(d.positions[i as usize]);
                all.extend(d.indices.chunks_exact(3).map(|t| ([at(t[0]), at(t[1]), at(t[2])], 3, w.mesh as u32)));
            }
        }
        all
    }

    /// Pose the character for a frame of `dt` seconds and skin her: every mesh's points and
    /// normals in the bus's frame.
    pub fn posed_in_bus(&mut self, v: &impl DriverCar, dt: f32) -> Vec<(Vec<Vec3>, Vec<Vec3>)> {
        let Some(ch) = self.ty.character.clone() else { return Vec::new() };
        self.pose_her(v, dt);
        let mut stand = self.her_seat(v).stand(self.slide);
        stand.heading = self.heading;
        let n = self.ty.meshes.len();
        let Some(her) = &mut self.her else { return Vec::new() };
        (0..n)
            .map(|k| {
                let (mut p, mut m) = (Vec::new(), Vec::new());
                her.state.skin(&ch, k, &mut p, &mut m);
                (p.into_iter().map(|p| stand.point(p)).collect(), m.into_iter().map(|d| stand.turn() * d).collect())
            })
            .collect()
    }

    /// Make a gesture now (a character's; for pictures and tools).
    pub fn play(&mut self, name: &str) -> bool {
        match (self.ty.character.clone(), &mut self.her) {
            (Some(ch), Some(her)) => her.play(&ch, name),
            _ => false,
        }
    }

    /// How she sits.
    pub fn fitted(&self) -> Option<&Fit> {
        self.her.as_ref().map(|h| &h.fit)
    }
}
