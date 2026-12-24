//! `OMSI_FOOT_DEMO`: the player's figure gets up and walks a script beside the bus, through the
//! game's own walking (`on_foot`), posing (`PeopleView`) and cameras, so that it can be filmed
//! (`OMSI_RECORD`), photographed (`--snapshots`) and measured (`view_sync::people::meter`). Or
//! she stays at the wheel and makes gestures there.
//!
//! Words with commas. The cameras, any number of them; all film, the first into `<out>_frames`,
//! each other one into a folder of its name in it (on foot she looks into the first when she
//! looks into one):
//! - `behind`, `front`, `side`, `face`;
//! - `cam=<name>:<round>:<pitch>:<far>:<fov>[:<height>]`: goes with her and looks `round` degrees
//!   to the right of the way she faces (0: from behind, 90: from her left, 180: into her face,
//!   270: from her right), `far` metres off, at `height` over her feet (without it: at the face
//!   from near, at the middle of her from far away);
//! - `tripod=<name>:<ahead>:<aside>:<height>:<fov>[:<height looked at>]`: stands so many metres
//!   ahead and to the right of where she starts, `height` over the ground, and looks after her;
//! - `buscam=<name>:<x>:<y>:<z>:<yaw>:<pitch>[:<fov>]`: fixed in the player's bus, the numbers of
//!   `OMSI_CAM_VEHICLE`.
//!
//! `script=<name>`:
//! - `all`: standing, a gesture, a walk, a turn, a run, jumps, the knees; `moves`: that without
//!   the gesture;
//! - `stand`, `walk`, `run`; `gestures`, `walks`: every one there is for standing and for walking;
//! - `bus`, `seat`, `sitting` (gestures on a seat until the run ends): aboard the player's bus,
//!   which `OMSI_DRIVE_PROFILE` may drive;
//! - `wheel`: at the wheel of it, every gesture there is room for in this cab.
//!
//! `gesture=<name>`: the one of the scripts that have one; `only=<a>+<b>+…`: those of the reels
//! (`gestures`, `walks`, `sitting`, `wheel`), in that order; `curve=<degrees a second>`: how much
//! the ways bend to the right; `seat=<n>`: the seat she takes, counted from 0 as the bus's
//! passenger cabin file has them (else the free one nearest the driver).
//!
//! With `OMSI_RECORD` the acts are written to `<out>_acts.tsv`: when each began, in seconds from
//! the first picture, and its name.

mod script;
mod shots;

use super::*;
use crate::on_foot::camera::{Body, Obstacles};
use crate::on_foot::walk::{Around, Go};
use crate::on_foot::{OnFoot, AVATAR_KEY};
use crate::view_sync::people::{Ask, Shown};
use crate::view_sync::{self, ViewSync};
use glam::DVec2;
use omsi_sim::collision::Obb;
use omsi_sim::human::HumanType;
use omsi_sim::people::BusId;
use script::{Act, Clip, Do, Wishes};
use shots::{Seen, Shot};

/// The pace of a walk (m/s, as `on_foot` has it), for the curve that stays on the free ground.
const WALK: f64 = 1.4;
/// How long the cab is waited for until it is known what her hands may do there (s).
const PATIENCE: f32 = 120.0;
/// Her eyes over the driver's seat, about (m).
const SEATED_EYES: f32 = 0.65;
/// How much room (m) a walk leaves beside it for the cameras.
const CAMERA_ROOM: f64 = 4.0;

pub(super) struct FootDemo {
    shots: Vec<Shot>,
    /// The camera of the next picture; whether they have been put anywhere yet.
    turn: usize,
    placed: bool,
    script: String,
    wishes: Wishes,
    seat: Option<usize>,
    foot: Option<OnFoot>,
    /// Where the first act began, and the way she faced.
    start: Option<(DVec3, f64)>,
    /// The curve a long walk stays on the free ground with (degrees a second).
    gentle: f64,
    acts: std::collections::VecDeque<Act>,
    /// Time left of the act, the way gone (degrees).
    left: f32,
    course: f64,
    /// How far the run is (s), and the acts begun until now.
    time: f32,
    begun: Vec<(f32, String)>,
    /// Nowhere to walk, no figure: given up.
    off: bool,
}

/// The gestures of a character and how long each takes, as its `clips.json` has it (one whose
/// length is not found there: as most).
fn clips(ty: &HumanType) -> Vec<Clip> {
    let Some(ch) = ty.character.as_ref() else { return Vec::new() };
    let told = ty.def.path.parent().and_then(|dir| std::fs::read(dir.join("clips.json")).ok()).and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()).unwrap_or_default();
    ch.gestures().map(|g| (g.to_string(), told["clips"][g]["length"].as_f64().map_or(5.0, |s| s as f32))).collect()
}

impl FootDemo {
    pub(super) fn from_env() -> Option<FootDemo> {
        Some(FootDemo::of(&omsi_cfg::flags::OMSI_FOOT_DEMO.var()?))
    }

    fn of(words: &str) -> FootDemo {
        let (mut shots, mut name, mut wishes) = (Vec::<Shot>::new(), "all".to_string(), Wishes::default());
        let mut seat = None;
        for w in words.split(',').map(str::trim).filter(|w| !w.is_empty()) {
            match w.split_once('=') {
                Some(("gesture", g)) => wishes.gesture = Some(g.to_string()),
                Some(("only", list)) => wishes.only = list.split('+').map(str::trim).filter(|g| !g.is_empty()).map(str::to_string).collect(),
                Some(("script", s)) if script::SCRIPTS.contains(&s) => name = s.to_string(),
                Some(("seat", n)) if n.parse::<usize>().is_ok() => seat = n.parse().ok(),
                Some(("curve", c)) if c.parse::<f64>().is_ok_and(f64::is_finite) => wishes.curve = c.parse().ok(),
                _ => match Shot::of(w) {
                    Some(s) if shots.iter().any(|o| o.name == s.name) => log::warn!("OMSI_FOOT_DEMO: a second camera \"{}\" is left out: each needs a name of its own", s.name),
                    Some(s) => shots.push(s),
                    None => log::warn!("OMSI_FOOT_DEMO: what is \"{w}\"? (see docs/DEBUG_FLAGS.md)"),
                },
            }
        }
        // (at the wheel the run has a camera of its own: OMSI_CAM_VEHICLE, --view)
        if shots.is_empty() && name != "wheel" {
            shots.extend(Shot::of("behind"));
        }
        FootDemo { shots, turn: 0, placed: false, script: name, wishes, seat, foot: None, start: None, gentle: 24.0, acts: Default::default(), left: 0.0, course: 0.0, time: 0.0, begun: Vec::new(), off: false }
    }

    /// She stays the driver of the bus?
    fn drives(&self) -> bool {
        self.script == "wheel"
    }

    /// The acts, now that the gestures there are are known.
    fn set_acts(&mut self, gestures: &[Clip]) {
        self.acts = script::script(&self.script, &self.wishes, gestures, self.gentle).into();
        log::info!("foot demo: gestures {}", gestures.iter().map(|g| g.0.as_str()).collect::<Vec<_>>().join(" "));
        log::info!("foot demo: script {} of {}", self.script, script::plan(self.acts.make_contiguous()));
        self.left = self.acts.front().map_or(0.0, |a| a.secs);
    }

    /// On to the next act when this one is over? (The last one goes on.)
    fn next_act(&mut self) -> bool {
        if self.left > 0.0 || self.acts.len() < 2 {
            return false;
        }
        self.acts.pop_front();
        self.left += self.acts.front().map_or(0.0, |a| a.secs);
        true
    }

    /// Note for the captions what begins now.
    fn note(&mut self) {
        let Some(a) = self.acts.front() else { return };
        if self.begun.last().is_none_or(|b| b.1 != a.name) {
            log::info!("foot demo: {:.2} s {}", self.time, a.name);
            self.begun.push((self.time, a.name.clone()));
        }
    }

    /// The camera of the next picture (`like`: its planes).
    pub(super) fn camera(&self, like: &Camera) -> Option<Camera> {
        let s = self.shots.get(self.turn).filter(|_| self.placed)?;
        Some(Camera { position: s.placed.at, yaw: s.placed.yaw, pitch: s.placed.pitch, roll: 0.0, fov_deg: s.fov, near: s.near(), ..*like })
    }

    fn place(&mut self, on: &Seen, dt: f32) {
        for s in &mut self.shots {
            s.place(on, dt);
        }
        self.placed = true;
    }

    /// The way to go now.
    fn go(&mut self, now: &Do, dt: f32) -> Go {
        let on = |c: f64, run| Go { way: DVec2::new(c.to_radians().sin(), c.to_radians().cos()), run, face: None };
        match now {
            Do::Go { run, curve } => {
                self.course += curve * dt as f64;
                on(self.course, *run)
            }
            Do::Turn(_) => {
                // (a tap of a key: until it faces there)
                let off = self.foot.as_ref().map_or(0.0, |f| (self.course - f.heading + 180.0).rem_euclid(360.0) - 180.0);
                if off.abs() > 25.0 { on(self.course, false) } else { Go::default() }
            }
            Do::Jump { run: true } => on(self.course, true),
            _ => Go::default(),
        }
    }
}

/// The height of the ground at `at` near `z`, and how far off (m, 14 at the most) the next thing
/// in the way of a walker or a slope is.
fn clear(world: &World, at: DVec2, z: f64, boxes: &dyn Fn(DVec2, f64) -> Vec<Obb>) -> Option<(f64, f64)> {
    let z = world.walk_height_near(at.x, at.y, z)?;
    let mut clear = 14.0f64;
    let probe = Obb { center: at, half: DVec2::splat(14.0), heading: 0.0, z0: z + 0.2, z1: z + 2.0, velocity: DVec2::ZERO, mass: 0.0, pole: None, id: -1 };
    let walls = world.data.peek().lists.collision.obstacles_near(&probe);
    for o in walls.iter().filter(|o| o.z1 > z + 0.3 && o.z0 < z + 2.0).chain(&boxes(at, 30.0)) {
        let (s, c) = o.heading.sin_cos();
        let d = at - o.center;
        let off = DVec2::new(d.x * c - d.y * s, d.x * s + d.y * c).abs() - o.half;
        clear = clear.min(off.max(DVec2::ZERO).length());
    }
    for j in 0..12 {
        let a = j as f64 * 30f64.to_radians();
        for r in [3.0, 6.0, 9.0, 12.0] {
            let q = at + DVec2::new(a.sin(), a.cos()) * r;
            if world.walk_height_near(q.x, q.y, z).is_none_or(|g| (g - z).abs() > 0.12 * r) {
                clear = clear.min(r - 1.0);
            }
        }
    }
    Some((z, clear))
}

/// Room for the script near vehicle `v`: level ground without walls or vehicles within some
/// metres, the nearest there is of a ring of places, and the way to face there.
fn room(world: &World, v: &omsi_sim::VehicleInstance, boxes: &dyn Fn(DVec2, f64) -> Vec<Obb>) -> Option<(DVec3, f64)> {
    let half = v.ty.def.bounding_box.map_or(6.0, |b| b[1] as f64 * 0.5);
    let mut best: Option<(f64, DVec3, f64)> = None;
    for k in 0..24 {
        for far in [7.0, 11.0, 16.0, 22.0, 28.0] {
            let h = v.heading + k as f64 * 15.0;
            let at = v.position.truncate() + DVec2::new(h.to_radians().sin(), h.to_radians().cos()) * (half + far);
            let Some((z, clear)) = clear(world, at, v.position.z, boxes) else { continue };
            let score = clear - far * 0.05;
            if best.is_none_or(|b| score > b.0) {
                best = Some((score, at.extend(z), h + 90.0));
            }
        }
    }
    best.map(|b| (b.1, b.2))
}

/// The gentlest curve (degrees a second to the right) that brings a walk back to `at` with room
/// all the way for a camera beside her.
fn round_walk(world: &World, at: DVec3, heading: f64, boxes: &dyn Fn(DVec2, f64) -> Vec<Obb>) -> f64 {
    let h = heading.to_radians();
    let right = DVec2::new(h.cos(), -h.sin());
    let fits = |r: f64| clear(world, at.truncate() + right * r, at.z, boxes).is_some_and(|c| c.1 >= r.abs() + CAMERA_ROOM);
    let r = [9.0, 8.0, 7.0, 6.0, 5.0, 4.0].into_iter().flat_map(|r| [-r, r]).find(|r| fits(*r)).unwrap_or(-3.0);
    (WALK / r).to_degrees()
}

impl Offscreen<'_> {
    /// The walker's step, `t_s` into the run, before the people's: what the script has it do.
    pub(super) fn foot_demo_walk(&mut self, t_s: f32) {
        let Some(mut demo) = self.foot.take() else { return };
        demo.time = t_s;
        if !demo.off {
            let done = if demo.drives() { self.foot_demo_drive(&mut demo) } else { self.foot_demo_step(&mut demo) };
            if done.is_none() {
                log::warn!("OMSI_FOOT_DEMO: no bus, no room beside it, no figure or nobody at the wheel: nothing is done");
                demo.off = true;
            }
        }
        self.foot = Some(demo);
    }

    /// The script `wheel`: she drives on as she does without it, only asked for gestures.
    fn foot_demo_drive(&mut self, demo: &mut FootDemo) -> Option<()> {
        self.settings.driver = true;
        let (hands, at_eyes) = (self.settings.hands_in_cab, self.args.view == "driver");
        let p = self.player.as_mut()?;
        let d = p.driver.as_mut()?;
        d.patient = true;
        d.moment = crate::driver::Moment::At(demo.time as f64);
        if demo.acts.is_empty() {
            // (what her hands may do in this cab is found out beside the game, which goes on
            // meanwhile: not in a film)
            let ty = d.human_type();
            let asked = Instant::now();
            let left_out = loop {
                p.sync_driver_hands(&self.renderer, &mut self.scene, 0.0, true, at_eyes, hands, false);
                let fit = p.driver.as_ref()?.fitted()?;
                if !fit.gestures.is_empty() || !fit.left_out.is_empty() || asked.elapsed().as_secs_f32() > PATIENCE {
                    break fit.left_out.clone();
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            };
            if !left_out.is_empty() {
                log::info!("foot demo: no room in this cab for {}", left_out.join(" "));
            }
            let gestures: Vec<Clip> = clips(&ty).into_iter().filter(|g| g.0.starts_with("seat_") && !left_out.contains(&g.0)).collect();
            demo.set_acts(&gestures);
            demo.note();
        } else if demo.next_act() {
            demo.note();
            if let (Some(Do::Gesture(g)), Some(d)) = (demo.acts.front().map(|a| &a.what), p.driver.as_mut()) {
                d.play(g);
            }
        }
        demo.left -= self.dt;
        // --- the cameras, round the driver's seat
        let v = &p.vehicle;
        let seat = crate::driver::cabin_of(&v.ty.def)?.driver_positions.first()?.clone();
        let floor = Vec3::from(seat.pos) - Vec3::Z * seat.height.max(0.3);
        let body = Body { feet: v.position + v.body_rotation().transform_point3(floor).as_dvec3(), eyes: (seat.height.max(0.3) + SEATED_EYES) as f64, aboard: Some(BusId::Player) };
        let heading = v.heading + seat.rot as f64;
        let start = *demo.start.get_or_insert((body.feet, heading));
        let world = &self.world;
        let ground = |at: DVec3| world.walk_height_near(at.x, at.y, at.z).unwrap_or(v.position.z);
        demo.place(&Seen { body, heading, start, obstacles: &Obstacles { world: Some(world), boxes: &[], inside: Some(v) }, bus: Some(v), ground: &ground }, self.dt);
        // (whoever films her she may notice, as the window tells her)
        let eye = demo.camera(&self.camera).map(|c| c.position);
        if let Some(d) = p.driver.as_mut() {
            d.eye = eye;
        }
        p.sync_driver_hands(&self.renderer, &mut self.scene, self.dt, true, at_eyes, hands, false);
        Some(())
    }

    fn foot_demo_step(&mut self, demo: &mut FootDemo) -> Option<()> {
        let dt = self.dt;
        let (world, traffic, others) = (&self.world, self.traffic.as_ref(), &self.remotes_off);
        if self.humans_off.is_none() {
            let mut h = humans::Humans::new(&self.args.root, &mut self.sim_view.people);
            h.avatar_only = true;
            h.set_cabin(&mut self.player.as_mut()?.vehicle);
            self.humans_off = Some(h);
        }
        let h = self.humans_off.as_mut()?;
        let player = self.player.as_ref();
        let boxes = |at: DVec2, r: f64| crate::on_foot::vehicle_boxes(at, r, player, &[], traffic, others);
        if demo.foot.is_none() {
            let v = &player?.vehicle;
            let (at, heading) = room(world, v, &boxes)?;
            demo.gentle = round_walk(world, at, heading, &boxes);
            let kind = App::figure_kind(Some(world), Some(h), &self.args.root, None);
            let mut f = OnFoot::at(at, heading, kind);
            f.cam = crate::on_foot::FootCam::Behind;
            f.character = h.types.get(kind as usize).is_some_and(|t| t.character.is_some());
            log::info!("foot demo: on foot at ({:.1}, {:.1}, {:.2}) heading {:.0}, a walk round bends by {:.0} degrees a second", at.x, at.y, at.z, heading.rem_euclid(360.0), demo.gentle);
            demo.course = heading;
            demo.foot = Some(f);
            // (nobody at the wheel meanwhile)
            self.settings.driver = false;
            // (her face knows the hour and the sun: the window's frame says them)
            let daylight = omsi_sim::Daylight::compute(&self.run_clock, self.envir.as_ref());
            view_sync::people::set_hour((self.run_clock.time / 3600.0).rem_euclid(24.0) as f32);
            view_sync::people::set_sun(&daylight, 0.0);
        }
        let id = h.avatars.get(&AVATAR_KEY).copied();
        // --- the next act
        if demo.acts.is_empty() && demo.left <= 0.0 {
            if let Some(ty) = id.and_then(|id| h.people.iter().find(|p| p.id == id)).map(|p| p.ty.clone()) {
                demo.set_acts(&clips(&ty));
                self.begin(demo, id)?;
                demo.start = demo.foot.as_ref().map(|f| (f.pos, f.heading));
            }
        } else if demo.next_act() {
            self.begin(demo, id)?;
        }
        demo.left -= dt;
        let now = demo.acts.front().map_or(Do::Stand, |a| a.what.clone());
        // (gestures made walking: on along the curve)
        let usual = match demo.script.as_str() {
            "walk" => Some(24.0),
            "walks" => Some(demo.gentle),
            _ => None,
        };
        let walks = usual.filter(|_| matches!(now, Do::Gesture(_))).map(|c| Do::Go { run: false, curve: demo.wishes.curve.unwrap_or(c) });
        let go = demo.go(&walks.unwrap_or(now), dt);
        // --- the walk itself, the game's own
        let (world, traffic, others) = (&self.world, self.traffic.as_ref(), &self.remotes_off);
        let h = self.humans_off.as_mut()?;
        let player = self.player.as_ref();
        let boxes = |at: DVec2, r: f64| crate::on_foot::vehicle_boxes(at, r, player, &[], traffic, others);
        let camera = demo.camera(&self.camera);
        let f = demo.foot.as_mut()?;
        f.ease_crouch(dt);
        f.transit_step(dt);
        if f.seat.is_none() && f.transit.is_none() {
            f.walk(&go, &Around { world: Some(world), humans: Some(h), paths: traffic.map(|t| &t.net), vehicles: &boxes }, dt);
        }
        f.present(h, world, &self.renderer, &mut self.scene, &mut self.sim_view.people, true, camera.as_ref());
        f.sit_down(Some(h), dt);
        let riding = f.inside.or_else(|| f.seat.and_then(|(b, k)| h.seat_floor(b, k).map(|l| (b, l))));
        crate::on_foot::turn_with_bus(f, riding.and_then(|(b, l)| h.cabin_world(b, l).map(|(_, h)| (b, h))));
        Some(())
    }

    /// The act at the front begins.
    fn begin(&mut self, demo: &mut FootDemo, id: Option<u32>) -> Option<()> {
        demo.note();
        let a = demo.acts.front()?.clone();
        let f = demo.foot.as_mut()?;
        let people = &mut self.sim_view.people;
        if let Some(id) = id {
            people.measure(id, Some(&a.name));
        }
        match a.what {
            Do::Go { .. } => demo.course = f.heading,
            Do::Turn(by) => demo.course = f.heading + by,
            Do::Jump { .. } => f.jump(),
            Do::Kneel | Do::Rise => {
                f.toggle_kneel();
            }
            Do::Gesture(name) => {
                if let Some(id) = id {
                    people.ask(id, Ask::Named(name));
                }
            }
            Do::Sit => {
                let h = self.humans_off.as_ref()?;
                let k = demo.seat.filter(|k| h.seat_floor(BusId::Player, *k).is_some()).or_else(|| h.seat_nearest(BusId::Player, f.pos, 8.0));
                log::info!("foot demo: seat {k:?}");
                (f.seat, f.inside, f.vel) = (k.map(|k| (BusId::Player, k)), None, DVec2::ZERO);
            }
            Do::Aboard => {
                let h = self.humans_off.as_mut()?;
                let at = match f.seat.take().map(|s| s.1).or(demo.seat.filter(|k| h.seat_floor(BusId::Player, *k).is_some())) {
                    Some(k) => h.seat_stand(BusId::Player, k),
                    // (in the aisle, some way behind the driver)
                    None => h.driver_stand(&self.player.as_ref()?.vehicle).and_then(|l| h.cabin_walk(BusId::Player, l, glam::Vec2::new(0.0, -0.05)).map(|w| w.0).or(Some(l))),
                };
                if let Some((l, (w, heading))) = at.and_then(|l| Some((l, h.cabin_world(BusId::Player, l)?))) {
                    (f.pos, f.heading, f.inside) = (w, heading, Some((BusId::Player, l)));
                }
            }
            Do::Stand | Do::Drive => {}
        }
        Some(())
    }

    /// The figure drawn, as the window's frame draws it, and the cameras put round it.
    pub(super) fn foot_demo_draw(&mut self) {
        let Some(mut demo) = self.foot.take() else { return };
        if let (Some(f), Some(h)) = (demo.foot.as_mut(), self.humans_off.as_mut()) {
            f.after_humans(Some(h), None);
            let camera = demo.shots.first().filter(|_| demo.placed).map_or(f.pos, |s| s.placed.at);
            view_sync::sync(ViewSync::people(h, None, camera), &mut self.sim_view, &self.world, &self.renderer, &mut self.scene);
            let (player, traffic) = (self.player.as_ref(), self.traffic.as_ref());
            let vehicle_of = |b: BusId| match b {
                BusId::Player => player.map(|p| &p.vehicle),
                BusId::Ai(id) => traffic.and_then(|t| t.cars.iter().find(|c| c.id == id)).map(|c| &c.vehicle),
            };
            let shown = Shown { world: &self.world, renderer: &self.renderer, camera, behind: 0.0, vehicle_of: &vehicle_of };
            self.sim_view.people.draw(&shown, &mut self.scene);
            let Some(drawn) = h.avatars.get(&AVATAR_KEY).and_then(|id| self.sim_view.people.drawn(*id)) else {
                self.foot = Some(demo);
                return;
            };
            let body = f.body(h, drawn.at);
            let boxes = if body.aboard.is_some() { Vec::new() } else { crate::on_foot::vehicle_boxes(drawn.at.truncate(), 30.0, player, &[], traffic, &self.remotes_off) };
            let obstacles = Obstacles { world: Some(&self.world), boxes: &boxes, inside: body.aboard.and_then(vehicle_of) };
            let bus = player.map(|p| &p.vehicle);
            let start = demo.start.unwrap_or((f.pos, f.heading));
            let world = &self.world;
            let ground = |at: DVec3| world.walk_height_near(at.x, at.y, at.z).unwrap_or(at.z);
            if demo.start.is_some() {
                demo.place(&Seen { body, heading: drawn.heading, start, obstacles: &obstacles, bus, ground: &ground }, self.dt);
            }
        }
        self.foot = Some(demo);
    }

    /// The cameras a picture of the film is to be taken with: its folder's name, none for the
    /// first (and only one).
    pub(super) fn foot_demo_cameras(&self) -> Vec<Option<String>> {
        match self.foot.as_ref().filter(|d| !d.off && !d.shots.is_empty()) {
            Some(d) => d.shots.iter().enumerate().map(|(k, s)| (k > 0).then(|| s.name.clone())).collect(),
            None => vec![None],
        }
    }

    pub(super) fn foot_demo_next_camera(&mut self) {
        if let Some(d) = self.foot.as_mut() {
            d.turn = (d.turn + 1) % d.shots.len().max(1);
        }
    }

    /// The acts for the captions of a film whose first picture is of `from` s into the run.
    pub(super) fn foot_demo_acts(&self, from: f32) -> Option<String> {
        self.foot.as_ref().map(|d| script::acts_tsv(&d.begun, from)).filter(|a| !a.is_empty())
    }

    /// The other cameras' pictures of a snapshot due at `t`.
    pub(super) fn foot_demo_snapshots(&mut self, t: f32) -> Result<()> {
        for name in self.foot_demo_cameras().into_iter().flatten() {
            self.foot_demo_next_camera();
            let (pixels, _) = self.picture_now()?;
            let path = self.out.with_file_name(format!("{}_{t:.1}_{name}.png", self.out.file_stem().and_then(|s| s.to_str()).unwrap_or("snap")));
            image::save_buffer(&path, &pixels, self.w, self.h, image::ColorType::Rgba8)?;
        }
        if let Some(d) = self.foot.as_mut() {
            d.turn = 0;
        }
        Ok(())
    }

    /// The end of the run: what was measured.
    pub(super) fn finish_foot_demo(&mut self) {
        if let Some(id) = self.humans_off.as_ref().filter(|_| self.foot.is_some()).and_then(|h| h.avatars.get(&AVATAR_KEY)) {
            self.sim_view.people.measure(*id, None);
        }
    }

    /// The first camera for the run's last picture.
    pub(super) fn foot_demo_last_camera(&mut self) {
        if let Some(c) = self.foot.as_ref().and_then(|d| d.camera(&self.camera)) {
            self.camera = c;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_make_cameras_a_script_and_wishes() {
        let d = FootDemo::of("cam=whole:160:-6:3.4:45, face,tripod=by:6:4:1.4:35,buscam=cab:0.6:5.4:2:250:-14:70,script=walks,only=walk_look+walk_back,curve=-8,seat=10");
        assert_eq!(d.shots.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["whole", "face", "by", "cab"]);
        assert_eq!(d.seat, Some(10));
        assert_eq!((d.script.as_str(), d.wishes.only.join(" ").as_str(), d.wishes.curve), ("walks", "walk_look walk_back", Some(-8.0)));
        // nothing said: from behind, the whole script; twice the same name or nonsense: left out
        let d = FootDemo::of("face,cam=face:0:0:2:40,script=dance,curve=x");
        assert_eq!((d.shots.len(), d.script.as_str(), d.wishes.curve), (1, "all", None));
        assert_eq!(FootDemo::of("").shots[0].name, "behind");
        // at the wheel the run's own camera films when no other is asked for
        let d = FootDemo::of("script=wheel");
        assert!(d.drives() && d.shots.is_empty());
    }

    #[test]
    fn the_acts_follow_each_other_and_the_last_goes_on() {
        let mut d = FootDemo::of("script=gestures");
        d.set_acts(&[("idle_stretch".into(), 5.0), ("walk_look".into(), 4.6)]);
        d.note();
        for i in 0..60 * 60 {
            d.time = i as f32 / 60.0;
            if d.next_act() {
                d.note();
            }
            d.left -= 1.0 / 60.0;
        }
        let when: Vec<(String, f32)> = d.begun.iter().map(|(t, n)| (n.clone(), (t * 10.0).round() / 10.0)).collect();
        assert_eq!(when, [("standing".to_string(), 0.0), ("idle_stretch".into(), 2.0), ("standing".into(), 8.2)]);
    }

    #[test]
    fn a_gesture_takes_as_long_as_its_clip() {
        let hum = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../character/out/content/Humans/Drone/drone_driver.hum");
        let Some(ty) = hum.exists().then(|| HumanType::load(&hum).unwrap()) else {
            println!("(the character's files are not here: skipped)");
            return;
        };
        let clips = clips(&ty);
        assert!(clips.len() > 40 && clips.iter().all(|c| (2.0..8.0).contains(&c.1)));
        assert!(clips.iter().any(|c| c.1 != 5.0));
    }
}
