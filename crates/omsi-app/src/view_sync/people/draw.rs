//! The people drawn between the ticks (see `track`): once for every picture, after the buses
//! have been put where the picture shows them. A character with a skeleton of her own is posed
//! here and nowhere else; the player's ordinary figure is posed with the others and only carried
//! along, so that the camera behind it does not tremble.

use super::character::{ahead, on_a_seat, Around, Live, KNEES};
use super::track::Moment;
use super::*;
use omsi_sim::human::Activity;

/// What the picture is of.
pub(crate) struct Shown<'a> {
    pub world: &'a World,
    pub renderer: &'a Renderer,
    pub camera: DVec3,
    /// How long before the last tick it is (s).
    pub behind: f64,
    /// The vehicles as they are drawn in it.
    pub vehicle_of: &'a dyn Fn(BusId) -> Option<&'a VehicleInstance>,
}

/// Somebody else's walker that stands higher over the ground than this jumps (m): the network
/// says where the feet are, not why. Higher than `ROOF` it stands on something.
const HOP: f64 = 0.12;
const ROOF: f64 = 1.0;

/// Somebody who is drawn by a character's own skeleton.
pub(super) fn is_character(p: &PersonFrame, st: &PersonView) -> bool {
    p.ty.character.is_some() && st.avatar.is_none()
}

impl PersonView {
    /// The simulation's new place of somebody drawn between the ticks (`t`: its time).
    pub(super) fn follow(&mut self, p: &PersonFrame, world: &World, cue: Option<&Cue>, t: f64, dt: f32) {
        let (bus, at, heading) = match p.place {
            Place::Bus(b, l) => (Some(b), l.as_dvec3(), p.lheading),
            Place::Ground => (None, p.position, p.heading),
        };
        // (another player's walker comes from the network, a few times a second)
        let heard = p.puppet && cue.is_none();
        let at = if heard { self.track.heard(bus, at, if bus.is_none() { p.vel.extend(0.0) } else { DVec3::ZERO }, dt as f64) } else { at };
        // (she stands in front of a seat and sits back into it, the feet where they are)
        let at = if is_character(p, self) && on_a_seat(p) { at + ahead(heading) * KNEES } else { at };
        let lift = match (cue, bus) {
            (_, Some(_)) => 0.0,
            (Some(c), _) => c.lift,
            (None, None) if heard => {
                let over = animation::floor::sample(world, None, at.truncate(), at.z - 0.3).map_or(0.0, |z| at.z - z);
                if (HOP..ROOF).contains(&over) { over } else { 0.0 }
            }
            _ => 0.0,
        };
        self.track.push(Moment { t, bus, at: at - DVec3::Z * lift, heading, lift });
    }
}

impl PeopleView {
    /// What the game knows of person `id`, whom it moves itself (every tick).
    pub(crate) fn cue(&mut self, id: u32, cue: Cue) {
        self.cues.insert(id, cue);
    }

    /// A gesture for person `id`; `false` when they are no character that makes any.
    pub(crate) fn ask(&mut self, id: u32, what: Ask) -> bool {
        let live = self.people.get_mut(&id).and_then(|st| st.live.as_mut());
        live.map(|l| l.ask(what)).is_some()
    }

    /// Where person `id` was drawn in the last picture (somebody drawn between the ticks).
    pub(crate) fn drawn(&self, id: u32) -> Option<Drawn> {
        self.people.get(&id)?.drawn
    }

    /// `OMSI_FOOT_DEMO`: what person `id` does from now on; `None` ends the measuring.
    pub(crate) fn measure(&mut self, id: u32, phase: Option<&str>) {
        let t = self.frame.time;
        if let Some(m) = self.people.get_mut(&id).and_then(|st| st.live.as_mut()).and_then(|l| l.meter.as_mut()) {
            match phase {
                Some(name) => m.phase(name, t),
                None => m.finish(),
            }
        }
    }

    /// Draw the people who are drawn between the ticks.
    pub(crate) fn draw(&mut self, cx: &Shown, scene: &mut Scene) {
        if self.people.values().all(|st| st.track.latest().is_none()) {
            return;
        }
        let frame = std::mem::take(&mut self.frame);
        let (hour, sun) = (avatars::hour(), avatars::sun());
        self.drawn_frame = self.drawn_frame.wrapping_add(1);
        for p in &frame.people {
            let Some(st) = self.people.get_mut(&p.id) else { continue };
            let Some(m) = st.track.shown(cx.behind) else { continue };
            let character = p.ty.character.as_ref().filter(|_| is_character(p, st));
            let cue = self.cues.get(&p.id);
            if character.is_none() && cue.is_none() {
                continue;
            }
            let dt = st.drawn_t.map_or(0.0, |t| (m.t - t).clamp(0.0, 0.5));
            st.drawn_t = Some(m.t);
            let held = character.is_some() && p.facts.activity != Activity::Sit && st.live.as_ref().is_some_and(|l| l.sits() > 0.02);
            let over = st.track.glide(&m, dt, held);
            let at = m.at + over;
            let bus = m.bus.and_then(|b| frame.buses.iter().find(|x| x.id == b));
            let place = match (m.bus, bus) {
                (None, _) => Drawn { at, heading: m.heading, tilt: Mat4::IDENTITY },
                (Some(_), None) => continue,
                (Some(b), Some(bn)) => {
                    let l = at.as_vec3();
                    match (cx.vehicle_of)(b).map(|v| DrawnBus::of(v, &bn.cabin)) {
                        Some(d) => Drawn { at: d.world(l), heading: d.heading_at(l) + m.heading, tilt: d.tilt_at(l) },
                        None => Drawn { at: bn.world(l), heading: bn.heading_at(l) + m.heading, tilt: bn.tilt_at(l) },
                    }
                }
            };
            let hidden = p.hidden == Some(true);
            let Some(ch) = character else {
                // (posed at the tick, standing on the ground: carried on to the picture's moment)
                st.drawn = Some(Drawn { at: place.at + DVec3::Z * m.lift, ..place });
                if m.bus.is_none() && !hidden {
                    let xf = place.matrix();
                    for (_, inst) in &st.meshes {
                        cx.renderer.set_transform(scene, *inst, place.at + DVec3::Z * m.lift, xf);
                    }
                }
                continue;
            };
            for (_, inst) in &st.meshes {
                cx.renderer.set_params(scene, *inst, &[], !hidden, &[]);
            }
            if hidden {
                st.drawn = Some(Drawn { at: place.at + DVec3::Z * m.lift, ..place });
                continue;
            }
            let started = std::time::Instant::now();
            // --- is she due? (in every picture as long as anybody can make her out)
            let middle = place.at + DVec3::Z * 0.9;
            let from = cx.camera;
            let dist = (middle - from).length();
            let visible = frame.eye.is_none_or(|e| dist < 8.0 || (middle - from).dot(e.fwd) / dist > e.cos_half - 0.15);
            let every = match (visible, dist) {
                (true, d) if d < 45.0 => 1,
                (true, d) if d < 90.0 => 2,
                (true, _) => 4,
                (false, d) if d < 30.0 => 3,
                (false, _) => 12,
            };
            let live = st.live.get_or_insert_with(|| Box::new(Live::new(ch, p.id)));
            let due = (self.drawn_frame.wrapping_add(p.id)) % every == 0 || live.fresh_start();
            let out = if due {
                live.step(ch, p, &m, over, place, cue, &Around { frame: &frame, bus, world: Some(cx.world), eye: from, hour, sun })
            } else {
                live.carried(place)
            };
            if due {
                st.skins.resize_with(p.ty.meshes.len(), Default::default);
                for (k, (pos, nrm)) in st.skins.iter_mut().enumerate() {
                    live.skin(ch, k, pos, nrm);
                }
                for (k, (id, _)) in st.meshes.iter().enumerate() {
                    if let (Some((pos, nrm)), Some(m)) = (st.skins.get(k), p.ty.meshes.get(k)) {
                        cx.renderer.update_mesh(scene, *id, pos, nrm, &m.data.uvs);
                    }
                }
                st.skinned = true;
                st.ankles = live.ankles();
                self.pose_stats.1 += 1;
            }
            let lit = if m.bus.is_some() { p.interior } else { 0.0 };
            st.lit += (lit - st.lit) * (dt as f32 / 0.4).min(1.0);
            let xf = out.matrix();
            for (_, inst) in &st.meshes {
                cx.renderer.set_transform(scene, *inst, out.at, xf);
                cx.renderer.set_interior(scene, *inst, st.lit * 0.5);
            }
            // (the camera goes with the way she goes, not with every bend of the knees)
            let back = ahead(place.heading) * (KNEES * live.sits() as f64);
            st.drawn = Some(Drawn { at: place.at - back + DVec3::Z * m.lift, heading: out.heading, tilt: place.tilt });
            let ms = started.elapsed().as_secs_f64() * 1000.0;
            self.pose_stats.2 += ms;
            if let Some(m) = live.meter.as_mut().filter(|_| due) {
                m.took(ms);
            }
        }
        self.frame = frame;
    }
}
