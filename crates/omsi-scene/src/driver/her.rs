//! A character (`omsi_sim::human::character`) at the wheel: what the driver figure does for
//! everybody - the hands on the rim, shuffling it round, the gear lever - with a body that has a
//! skeleton of its own, sits in the cab the way [`super::fit`] found for it and lives: she feels
//! the bus brake and corner, looks into the mirrors and into the turn, minds who gets in.

use super::body::{Body, Limb, Stand};
use super::ease::Eased;
use super::fit::{fit, gestures, sitting, Fit, Rim, Seat};
use super::surround::Surround;
use super::*;
use glam::Quat;
use omsi_sim::human::character::{Bus, Character, CharacterInput, CharacterState, Detail};
use std::collections::HashMap;
use std::sync::{mpsc, Mutex};

/// How long (s) a cab is waited for where a picture must not be without her (`patient`: the
/// pictures taken without a window, the check). The largest cabs take some seconds on a busy
/// machine, and a worker that is gone says so at once: this is only so that nothing waits for
/// ever.
const PATIENCE: f32 = 120.0;
/// The steering column has been put somewhere else: by more than this (m; and as much of the axis,
/// some two degrees), and it stands still for so long (s). Then it is looked once more how she
/// sits.
const COLUMN: f32 = 0.025;
const COLUMN_STILL: f32 = 1.0;
/// No more cabs than this are remembered.
const CABS: usize = 64;
/// How often a second she is posed and skinned when only the mirrors show her, and far away.
const MIRROR_HZ: f32 = 30.0;
/// From how far (m) her hair and laces, and then the tail, are not worked out any more.
const MIDDLE: f32 = 14.0;
const FAR: f32 = 45.0;
/// How much of an arm's length may be used before she leans after the wheel, and how far she
/// does (degrees more than she always sits).
const REACHED: f32 = 0.955;
const MOST_LEAN: f32 = 5.0;
/// How far a hand of an ordinary driver opens to let go (`Hand::open`); hers opens wholly.
const LET_GO: f32 = 0.45;

/// The bus, the figure, and what is round the seat and in her hands ([`Surround::mark`]).
type Key = (std::path::PathBuf, std::path::PathBuf, u64);
/// Every cab a character has sat in: the next bus of the same type is known at once.
static KNOWN: Mutex<Option<HashMap<Key, Arc<Fit>>>> = Mutex::new(None);

enum Place {
    /// Nothing asked yet.
    Unknown,
    Asked(mpsc::Receiver<Found>),
    Known,
}

/// What the worker says about a cab: how she sits in it, and a moment later what her hands may
/// do there.
enum Found {
    Seat(Arc<Fit>),
    Hands(Vec<Eased>, Vec<String>),
}

/// Where the steering wheel is (its middle and its axis): when her place was looked for, and now,
/// and for how long it has been there (s).
#[derive(Default)]
struct Column {
    tried: Option<(Vec3, Vec3)>,
    now: Option<(Vec3, Vec3)>,
    still: f32,
}

impl Column {
    /// It is seen at `at` now; whether it has been put somewhere else and stands there.
    fn moved(&mut self, at: Option<(Vec3, Vec3)>, dt: f32) -> bool {
        let apart = |a: Option<(Vec3, Vec3)>, b: Option<(Vec3, Vec3)>, by: f32| match (a, b) {
            (Some(a), Some(b)) => a.0.distance(b.0) > by || a.1.distance(b.1) > by * 1.5,
            _ => false,
        };
        self.still = if apart(self.now, at, 0.0005) { 0.0 } else { self.still + dt };
        self.now = at;
        self.still > COLUMN_STILL && apart(self.tried, at, COLUMN)
    }
}

/// The part of a cab's [`Key`] that is the seat, the wheel, the lever and what is round them.
fn marked(seat: &Seat, around: &Surround) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let round = |p: Vec3, by: f32| (p / by).round().to_array().map(|x| x as i32);
    (round(seat.hip, 0.02), seat.heading.round() as i32).hash(&mut h);
    seat.rim.map(|r| (round(r.centre, 0.02), round(r.axis, 0.05), (r.radius * 100.0).round() as i32)).hash(&mut h);
    seat.lever.map(|(side, knob, axis)| (side, round(knob, 0.04), round(axis, 0.25))).hash(&mut h);
    around.mark(&mut h);
    h.finish()
}

pub(super) struct Her {
    pub state: CharacterState,
    pub body: Arc<Body>,
    pub fit: Fit,
    place: Place,
    pub settled: bool,
    /// She sits as this cab has room for her, not as anywhere.
    fitted: bool,
    motion: Motion,
    /// The turn of each elbow now (degrees).
    swivel: [f32; 2],
    /// Where the right leg is between the throttle (0) and the brake (1).
    foot: f32,
    column: Column,
    /// How the wheel was seen turned a moment ago, and how far its variable had it (degrees).
    pub wheel_was: Option<(f32, f32)>,
    /// The bus stands still for so long (s).
    stood: f32,
    crashes: Option<u32>,
    shock: f32,
    /// A crash is under way for so long yet (s): the bus may stop at once.
    hit: f32,
    /// What of the time has not been posed yet (s).
    owed: f32,
    /// The gesture under way and since when (s).
    playing: Option<(String, f32)>,
    /// Whether she is skinned as forearms and hands alone (not yet: neither).
    folded: Option<Cut>,
    /// Which arm each vertex stays with in the cab view (0, 1; -1: folded away), per mesh.
    arm_of: Vec<Vec<i8>>,
    /// Whether each vertex is the head's (its hair, cap and goggles with it) or of what she wears
    /// round her neck, right under her own eyes, per mesh.
    head_of: Vec<Vec<bool>>,
    /// How long posing and skinning (with the way to the card) took (ms), over so many frames.
    took: ([f32; 2], u32),
}

impl Her {
    /// She, if the figure is a character.
    pub fn on_seat(ty: &HumanType, seed: u32) -> Option<Box<Her>> {
        let ch = ty.character.as_ref()?;
        let arm_of = (0..ty.meshes.len())
            .map(|k| {
                ch.vertex_joints(k)
                    .into_iter()
                    .map(|j| match Limb::of(&ch.joints()[j].name) {
                        Some(Limb::Forearm(s) | Limb::Hand(s)) => s as i8,
                        _ => -1,
                    })
                    .collect()
            })
            .collect();
        let head_of = (0..ty.meshes.len())
            .map(|k| {
                let joints = ch.vertex_joints(k);
                let worn = round_the_neck(ch, &joints, &ty.meshes[k].data);
                joints
                    .into_iter()
                    .zip(worn)
                    .map(|(j, worn)| {
                        worn || std::iter::successors(Some(j), |&j| ch.joints()[j].parent)
                            .any(|j| ch.joints()[j].name == "Head")
                    })
                    .collect()
            })
            .collect();
        Some(Box::new(Her {
            state: CharacterState::new(ch, seed),
            body: body_of(ty, ch),
            fit: Fit::plain(ch),
            place: Place::Unknown,
            settled: false,
            fitted: false,
            motion: Motion::default(),
            swivel: [0.0; 2],
            foot: 0.0,
            column: Column::default(),
            wheel_was: None,
            stood: 0.0,
            crashes: None,
            shock: 0.0,
            hit: 0.0,
            owed: 0.0,
            playing: None,
            folded: None,
            arm_of,
            head_of,
            took: ([0.0; 2], 0),
        }))
    }

    pub fn hand_off(&self) -> [f32; 2] {
        self.state.hand_off()
    }

    /// Nobody sees her now: what the bus does until somebody does again, she does not feel.
    pub fn unseen(&mut self) {
        self.motion = Motion::default();
    }

    /// Whether there is room for a gesture where she sits.
    pub fn has_room(&self, name: &str) -> bool {
        !self.fit.left_out.iter().any(|g| g == name)
    }

    /// The gestures made with both hands on the wheel that there is room for.
    fn quiet<'a>(&'a self, ch: &'a Character) -> impl Iterator<Item = &'a str> {
        ch.gestures().filter(|g| g.starts_with("seat") && *g != "seat_wince" && self.has_room(g) && !self.fit.gestures.iter().any(|e| e.name == *g))
    }

    /// Take note of the gesture she is making; one there is no room for here becomes another
    /// before anything of it is seen, and so does one that takes a hand off the wheel while a
    /// hand is `busy` at the gear lever: it was tried from where the hands rest.
    fn mind_gesture(&mut self, ch: &Character, busy: bool, dt: f32) {
        let now = self.state.playing(ch);
        if now == self.playing.as_ref().map(|p| p.0.as_str()) {
            if let Some(p) = &mut self.playing {
                p.1 += dt;
            }
            return;
        }
        self.playing = now.map(|n| (n.to_string(), 0.0));
        let Some(name) = now.filter(|n| !self.has_room(n) || busy && self.fit.gestures.iter().any(|g| g.name == *n)) else { return };
        // (which one: by how far she has turned the wheel and the like, anything will do)
        let pick = (self.stood * 7.0) as usize + name.len();
        let others: Vec<&str> = self.quiet(ch).collect();
        if let Some(other) = others.get(pick % others.len().max(1)).map(|o| o.to_string()) {
            self.play(ch, &other);
        }
    }

    pub fn play(&mut self, ch: &Character, name: &str) -> bool {
        let known = self.state.play(ch, name);
        // (one under way is let go of first, and its arm is turned on by its own time until then)
        if known && self.state.playing(ch) == Some(name) {
            self.playing = Some((name.to_string(), 0.0));
        }
        known
    }

    /// How far apart shoulder and wrist are (m).
    fn stretch(&self, ch: &Character, side: usize) -> f32 {
        let at = |n: &str| ch.joint_index(&format!("{n}.{}", ["L", "R"][side])).and_then(|j| self.state.joint(j)).map(|j| j.0).unwrap_or_default();
        (at("Hand") - at("UpperArm")).length()
    }

    /// How the gesture under way turns her arm on, `dt` from now.
    fn eased(&self, dt: f32) -> Option<[(usize, Quat); 2]> {
        let (name, t) = self.playing.as_ref()?;
        let g: &Eased = self.fit.gestures.iter().find(|g| g.name == *name)?;
        Some(g.now(&self.state, *t, dt))
    }

    /// Sit as `fit` says from now on (the check sits her down both ways).
    pub fn sit(&mut self, fit: Fit) {
        self.fit = fit;
        self.settled = false;
    }
}

/// A type's body, measured once.
fn body_of(ty: &HumanType, ch: &Character) -> Arc<Body> {
    static BODIES: Mutex<Option<HashMap<std::path::PathBuf, Arc<Body>>>> = Mutex::new(None);
    let mut all = BODIES.lock().unwrap_or_else(|e| e.into_inner());
    all.get_or_insert_with(Default::default).entry(ty.def.path.clone()).or_insert_with(|| Arc::new(Body::of(ty, ch))).clone()
}

impl DriverFigure {
    /// The seat as the bus has it now.
    pub(super) fn her_seat(&self, v: &impl DriverCar) -> Seat {
        let rim = self.wheel.as_ref().map(|w| {
            let (_, centre, axis, up, right) = Self::wheel_frame(w, v);
            Rim { centre, axis, up, right, radius: w.radius, tube: w.tube }
        });
        let lever = self.shifter.as_ref().map(|s| {
            let turn = v.mesh_transform(s.mesh).unwrap_or(Mat4::IDENTITY);
            (s.hand, turn.transform_point3(s.grab), turn.transform_vector3(s.axis).normalize_or(s.axis))
        });
        Seat { hip: self.hip, floor: self.floor, heading: self.heading, rim, lever, pedals: [None; 2] }
    }

    pub(super) fn surround(&self, v: &impl DriverCar) -> Surround {
        let wheel = self.wheel.as_ref().map(|w| {
            let (_, centre, axis, up, right) = Self::wheel_frame(w, v);
            (w, centre, axis, up, right)
        });
        Surround::of(v, self.hip, self.heading, wheel, self.shifter.as_ref())
    }

    /// Ask for the cab the first time, and take over what was found out about it when it is
    /// known.
    fn her_place(&mut self, v: &impl DriverCar) {
        let (Some(ch), Some(her)) = (self.ty.character.clone(), &self.her) else { return };
        if matches!(her.place, Place::Unknown) {
            let seat = self.her_seat(v);
            let around = self.surround(v);
            let key: Key = (v.ty().def.path.clone(), self.ty.def.path.clone(), marked(&seat, &around));
            let column = seat.rim.map(|r| (r.centre, r.axis));
            let known = KNOWN.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&key).cloned());
            let body = her.body.clone();
            let (tell, asked) = mpsc::channel();
            match known {
                Some(f) => {
                    let hands = Found::Hands(f.gestures.clone(), f.left_out.clone());
                    drop(tell.send(Found::Seat(f)).and_then(|_| tell.send(hands)));
                }
                None => {
                    let work = move || {
                        let t = std::time::Instant::now();
                        let (cab, pedals) = around.build(false);
                        let read = t.elapsed();
                        let mut seat = seat;
                        seat.pedals = pedals;
                        let mut fit = fit(&ch, &body, &cab, &seat);
                        log::debug!(
                            "driver: cab of {} triangles read in {:.0} ms, she sits in it after {:.0} ms: seat slid {:.2} m, {:.1} deg more lean, knees {:?}, tail {}, hands at {:.0} {:.0} (arms {:.2}, range {:?})",
                            cab.tris().len(),
                            read.as_secs_f32() * 1000.0,
                            t.elapsed().as_secs_f32() * 1000.0,
                            fit.slide,
                            fit.lean,
                            fit.spread,
                            fit.coil.as_deref().unwrap_or("-"),
                            fit.rest[0],
                            fit.rest[1],
                            fit.stretch,
                            fit.range
                        );
                        let _ = tell.send(Found::Seat(Arc::new(fit.clone())));
                        (fit.gestures, fit.left_out) = gestures(&ch, &body, &cab, &seat, &fit);
                        let _ = tell.send(Found::Hands(fit.gestures.clone(), fit.left_out.clone()));
                        let found = Arc::new(fit);
                        let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
                        let known = known.get_or_insert_with(Default::default);
                        if known.len() >= CABS {
                            known.clear();
                        }
                        known.insert(key, found);
                    };
                    if let Err(e) = std::thread::Builder::new().name("driver-cab".into()).spawn(work) {
                        log::warn!("driver: no thread to look at the cab with: {e}");
                    }
                }
            }
            if let Some(her) = &mut self.her {
                her.place = Place::Asked(asked);
                her.column = Column { tried: column, now: column, still: 0.0 };
            }
        }
        let patient = self.patient;
        let Some(her) = &mut self.her else { return };
        while let Place::Asked(rx) = &her.place {
            let answer = if patient && !her.fitted {
                rx.recv_timeout(std::time::Duration::from_secs_f32(PATIENCE)).map_err(|e| e == mpsc::RecvTimeoutError::Timeout)
            } else {
                rx.try_recv().map_err(|e| e == mpsc::TryRecvError::Empty)
            };
            match answer {
                Ok(Found::Seat(f)) => {
                    her.sit(Fit::clone(&f));
                    her.fitted = true;
                }
                Ok(Found::Hands(g, left_out)) => {
                    (her.fit.gestures, her.fit.left_out) = (g, left_out);
                    her.place = Place::Known;
                }
                Err(true) => break,
                // (the worker is gone: her usual way it is)
                Err(false) => her.place = Place::Known,
            }
        }
    }

    /// Whether she may be seen: it is known how she sits here, or never will be. Anybody but a
    /// character always may.
    pub(super) fn her_ready(&mut self, v: &impl DriverCar, own_eyes: bool) -> bool {
        self.own_eyes = own_eyes;
        self.her_place(v);
        self.her.as_ref().is_none_or(|h| h.fitted || matches!(h.place, Place::Known))
    }

    /// Wait until everything about the cab is known: for a check or a picture.
    pub(super) fn her_wait(&mut self, v: &impl DriverCar) {
        self.patient = true;
        // (a cab of many triangles on a busy machine: her gestures alone took a quarter of a minute,
        // and a check that did not wait for them looked at ones she never makes there)
        let asked = std::time::Instant::now();
        loop {
            self.pose_her(v, 0.0);
            if self.her.as_ref().is_none_or(|h| matches!(h.place, Place::Known)) {
                break;
            }
            if asked.elapsed().as_secs_f32() > PATIENCE {
                log::error!("driver: the cab is not known after {PATIENCE:.0} s: she is looked at as she is without it");
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }

    /// Everything she is given this frame; `dt` 0 takes it at once.
    fn her_input<'a>(&mut self, ch: &Character, fit: &'a Fit, v: &impl DriverCar, dt: f32) -> (CharacterInput<'a>, Option<Targets>, Stand) {
        let seat = Seat { hip: self.hip, floor: self.floor, heading: self.heading, rim: None, lever: None, pedals: [None; 2] };
        let stand = seat.stand(self.slide);
        let mut targets = self.hand_targets(v, dt);
        let bar = self.wheel.as_ref().map_or(0.016, |w| w.tube);
        let feet = fit.feet.map(|f| [f[0], fit.brake.map_or(f[1], |b| f[1].lerp(b, smooth(self.her.as_ref().map_or(0.0, |h| h.foot))))]);
        let mut input = sitting(&seat, &stand, self.lean, fit.spread, feet, (fit.coil.as_deref(), &fit.turns));
        input.grip_bar = bar;
        // (on the sprung seat she goes up and down with it from the hips, #4353: her hands stay on
        // the rim and her feet on the floor)
        if let Some(seat) = &mut input.pose.seat {
            seat.z += v.seat_travel();
        }
        if let Some(t) = &mut targets {
            let back = stand.turn().inverse();
            for k in 0..2 {
                let (dir, palm) = t.frames[k];
                t.grips[k] = ch.wrist_for(k, t.tubes[k], dir, palm, bar);
            }
            input.pose.grips = Some([0, 1].map(|k| stand.back(t.grips[k]) + self.grip_fix[k]));
            input.pose.grip_frames = Some(t.frames.map(|(d, p)| (back * d, back * p)));
            input.grip_open = [0, 1].map(|k| (self.hands[k].open().max(self.shift_open(k)) / LET_GO).min(1.0));
        }
        (input, targets, stand)
    }

    /// What her elbows are to be turned by where the hands are now.
    fn her_swivel(&self, fit: &Fit) -> [f32; 2] {
        [0, 1].map(|k| {
            let on_rim = fit.swivel(k, self.hands[k].seen(self.theta).0);
            match &self.shifter {
                Some(s) if s.hand == k => on_rim + (fit.lever_swivel - on_rim) * smooth(self.shift.w),
                _ => on_rim,
            }
        })
    }

    /// Sit her down with her hands on the wheel, everything come to rest.
    fn settle_her(&mut self, ch: &Character, v: &impl DriverCar) {
        let Some(fit) = self.her.as_ref().map(|h| h.fit.clone()) else { return };
        (self.slide, self.lean, self.base_lean) = (fit.slide, fit.lean, fit.lean);
        (self.rest, self.range) = (fit.rest, fit.range);
        self.hands_placed = false;
        self.grip_fix = [Vec3::ZERO; 2];
        self.elbows = None;
        self.frames = [None; 2];
        self.rolls = [None; 2];
        self.grip_rest = ch.grip_centres(self.wheel.as_ref().map_or(0.016, |w| w.tube)).map(Some);
        if let Some(theta) = self.wheel_angle(v) {
            self.steer_hands(theta, 0.0);
        }
        let swivel = self.her_swivel(&fit);
        if let Some(her) = &mut self.her {
            // (a coil taken from another seat unwinds slowly: a new life on a new seat)
            her.state = CharacterState::new(ch, 0x5eed_d71e);
            her.playing = None;
            her.swivel = swivel;
        }
        // the hands' frames follow the forearms and those the hands: a few rounds
        for round in 0..5 {
            let (mut input, targets, stand) = self.her_input(ch, &fit, v, 0.0);
            input.elbow_swivel = swivel;
            input.gestures = false;
            let Some(her) = &mut self.her else { return };
            if round == 0 {
                her.state.settle(ch, &input);
            } else {
                her.state.advance(ch, &input, 0.0);
            }
            let posed = her.state.posed().map(|p| (p.elbow, p.bones.to_vec()));
            if let Some((elbow, bones)) = posed {
                self.keep_elbows(&elbow);
                if let (Some(t), true) = (&targets, round > 0) {
                    self.correct_grips(&bones, t.tubes.map(|q| stand.back(q)), 1.0, [true; 2]);
                }
            }
        }
        if let Some(her) = &mut self.her {
            her.settled = true;
        }
        self.settled = true;
        log::debug!("driver: {} sits with the seat slid {:.2} m, {:.1} deg of extra lean", self.ty.def.path.file_name().unwrap_or_default().to_string_lossy(), self.slide, self.lean);
    }

    /// Pose her for a frame that took `dt`: hands with the wheel, body with the bus.
    pub(super) fn pose_her(&mut self, v: &impl DriverCar, dt: f32) {
        let Some(ch) = self.ty.character.clone() else { return };
        let rim = self.her_seat(v).rim.map(|r| (r.centre, r.axis));
        if let Some(her) = self.her.as_mut().filter(|h| matches!(h.place, Place::Known)) {
            // (she sits on as she does until it is known how she sits with the wheel there)
            if her.column.moved(rim, dt) {
                log::debug!("driver: the steering wheel has been adjusted, her place is looked for again");
                her.place = Place::Unknown;
            }
        }
        self.her_place(v);
        if !self.her.as_ref().is_some_and(|h| h.settled) {
            self.settle_her(&ch, v);
        }
        self.update_shift(v, dt);
        if let Some(theta) = self.wheel_angle(v) {
            self.steer_hands(theta, dt);
        }
        let eased = self.her.as_ref().and_then(|h| h.eased(dt));
        let Some(fit) = self.her.as_mut().map(|h| std::mem::replace(&mut h.fit, Fit::plain(&ch))) else { return };
        let (mut input, targets, stand) = self.her_input(&ch, &fit, v, dt);
        let swivel = self.her_swivel(&fit);
        let busy = self.shift.w > 0.0 || self.shift.pending;
        let holding = [0, 1].map(|k| self.hands[k].mv.is_none());
        let at_home = (0..2).all(|k| holding[k] && wrap(self.hands[k].seen(self.theta).0 - self.rest[k]).abs() < 6.0);
        let (theta, rate, still, eye) = (self.theta, self.rate, self.still, self.eye.filter(|_| !self.own_eyes));
        let (turns, talking) = (self.wheel.is_some(), self.talking);
        // (how far the road wheels are turned, degrees to the right)
        let steered = self.wheel.as_ref().map_or(0.0, |w| (theta / v.anim_factor(w.mesh, w.anim).unwrap_or(w.factor).abs().max(200.0)).to_degrees());
        let Some(her) = &mut self.her else { return };

        let k = 1.0 - (-dt / 0.09).exp();
        for (now, to) in her.swivel.iter_mut().zip(swivel) {
            *now += (to - *now) * k;
        }
        input.elbow_swivel = her.swivel;
        input.turned = eased.as_ref().map_or(&[], |e| e.as_slice());
        // what the bus does with her
        let body = v.body_rotation() * Mat4::from_quat(stand.turn());
        let at = v.position() + v.body_rotation().transform_point3(stand.floor).as_dvec3();
        input.shock = her.shock(v.crashes(), dt);
        input.accel = her.motion.feel(at, &body, dt, her.hit > 0.0);
        let speed = her.motion.speed;
        her.stood = if speed < 0.3 { her.stood + dt } else if speed > 0.8 { 0.0 } else { her.stood };
        // (a hand is not taken off a wheel that is being turned)
        let moving = her.stood < 0.8 || (turns && (rate.abs() > 15.0 || still < 0.8));
        input.bus = if moving { Bus::Moving } else { Bus::Standing };
        // (what a hand does off the wheel has been tried from where the hands rest)
        let known = matches!(her.place, Place::Known);
        // (and nothing before it is known what there is room for, nor where there is for nothing)
        input.gestures = known && (moving || her.playing.is_some() || at_home || !turns) && her.quiet(&ch).next().is_some();
        input.coil_stir = Some(fit.stir);
        // the right leg: on the brake while it is braked
        let braking = v.var("Brake").is_some_and(|b| b > 0.04);
        her.foot += (if braking { 1.0f32 } else { 0.0 } - her.foot).clamp(-dt / 0.22, dt / 0.22);
        // whom and what she looks at (when, she knows herself)
        input.boarding = ["PAX_Entry0_Req", "PAX_Entry1_Req"].iter().any(|n| v.var(n).is_some_and(|x| x > 0.5)) && speed < 0.5;
        if input.boarding {
            // (whoever gets in stands at the desk)
            input.person = cabin_of(&v.ty().def).and_then(|c| c.ticket_sales.first().map(|p| stand.back(Vec3::from(p.pos)))).filter(|p| p.length() < 3.0).map(|p| p.with_z(1.6));
        }
        input.mirrors = mirrors(v, &stand);
        input.viewer = eye.map(|e| body.inverse().transform_vector3((e - at).as_vec3()));
        // (before the bus turns, its wheels do)
        let steered = steered.clamp(-45.0, 45.0) * 0.45 * smooth((speed - 0.2) / 1.5);
        let turning = her.motion.turning(&body, dt);
        input.bus_turn = if turning.abs() > steered.abs() { turning } else { steered };
        // (nobody is tired at noon: where the time is not known)
        input.face.hour = v.sky().map_or(12.0, |s| s.1.rem_euclid(24.0));
        input.face.talking = talking;
        let distance = eye.map_or(0.0, |e| (e - at).length() as f32);
        input.detail = if distance > FAR { Detail::Far } else if distance > MIDDLE { Detail::Middle } else { Detail::Near };

        her.state.advance(&ch, &input, dt);
        her.fit = fit;
        her.mind_gesture(&ch, busy, dt);
        let off = her.state.hand_off();
        let posed = her.state.posed().map(|p| (p.elbow, p.bones.to_vec()));
        if let Some((elbow, bones)) = posed {
            self.keep_elbows(&elbow);
            if let Some(t) = &targets {
                let tubes = t.tubes.map(|q| stand.back(q));
                // (an arm held out as far as it goes cannot be put right: what would be added
                // there stayed with the hand wherever it took the rim next)
                let rig = ch.rig();
                let used = [0, 1].map(|k| self.her.as_ref().map_or(0.0, |h| h.stretch(&ch, k)) / (rig.upper_arm + rig.forearm));
                let bent = used.map(|u| u < 0.97);
                // (the far side of a big wheel: she goes after it with her shoulders a little)
                let most = (0..2).filter(|&k| off[k] < 0.02).map(|k| used[k]).fold(0.0, f32::max);
                let goal = (self.lean + (most - REACHED) * 120.0).clamp(self.base_lean, MOST_LEAN.max(self.base_lean));
                self.lean += (goal - self.lean) * (1.0 - (-dt / 0.2).exp());
                let which = [0, 1].map(|k| holding[k] && off[k] < 0.02 && bent[k]);
                self.correct_grips(&bones, tubes, 1.0 - (-dt / FIX_EASE).exp(), which);
                // (one away for a gesture comes back to where it held)
                for k in (0..2).filter(|&k| !which[k] && off[k] < 0.02) {
                    self.grip_fix[k] *= (-dt / 0.15).exp();
                }
            }
        }
    }

    pub(super) fn update_her(&mut self, renderer: &Renderer, scene: &mut Scene, v: &impl DriverCar, render: &crate::VehicleRender, dt: f32, mirror_only: bool) {
        let Some(ch) = self.ty.character.clone() else { return };
        let cut = match mirror_only {
            true if self.show_body_in_cab => Cut::Head,
            true if self.show_hands_in_cab => Cut::AllButArms,
            _ => Cut::Nothing,
        };
        let far = self.eye.map_or(0.0, |e| (e - v.position()).length() as f32);
        let every = match (mirror_only && cut == Cut::Nothing, far) {
            (_, f) if f > FAR * 4.0 => 0.25,
            (true, _) => 1.0 / MIRROR_HZ,
            (_, f) if f > FAR => 1.0 / MIRROR_HZ,
            _ => 0.0,
        };
        let moment = self.moment;
        let Some(her) = &mut self.her else { return };
        let dt = her.motion.passed(moment, dt);
        her.owed += dt;
        if her.owed > 0.3 {
            // (longer than she is posed for at once)
            her.owed = 0.3;
            her.motion.lose_sight();
        }
        if !her.settled {
            if let Some(wish) = omsi_cfg::flags::OMSI_CHECK_CAB.var() {
                self.asked_to_check(v, &wish);
            }
        }
        let Some(her) = &mut self.her else { return };
        // (no time goes by while the game is paused, but the view may change)
        let due = !her.settled || (dt > 0.0 && her.owed + 1e-4 >= every);
        if due || her.folded != Some(cut) {
            her.folded = Some(cut);
            let t0 = std::time::Instant::now();
            if due {
                let owed = std::mem::take(&mut her.owed);
                self.pose_her(v, owed);
            }
            let t1 = std::time::Instant::now();
            self.skins.resize_with(self.ty.meshes.len(), Default::default);
            let elbows = self.elbows.map(|e| e.map(|p| self.to_person(p))).unwrap_or_default();
            let Some(her) = &mut self.her else { return };
            for (k, m) in self.ty.meshes.iter().enumerate() {
                let (pos, nrm) = &mut self.skins[k];
                her.state.skin(&ch, k, pos, nrm);
                if cut == Cut::Head {
                    fold_away(&her.head_of[k], pos);
                }
                if cut == Cut::AllButArms {
                    // (forearms and hands stay; everything else is drawn together in the
                    // nearer elbow, so that no triangle of it is left)
                    for (p, arm) in pos.iter_mut().zip(&her.arm_of[k]) {
                        if *arm < 0 {
                            *p = if elbows[0].distance_squared(*p) < elbows[1].distance_squared(*p) { elbows[0] } else { elbows[1] };
                        }
                    }
                }
                if let Some((id, _)) = self.meshes.get(k) {
                    renderer.update_mesh(scene, *id, pos, nrm, &m.data.uvs);
                }
            }
            if matches!(her.place, Place::Known) {
                let (sum, n) = &mut her.took;
                sum[0] += (t1 - t0).as_secs_f32() * 1000.0;
                sum[1] += t1.elapsed().as_secs_f32() * 1000.0;
                *n += 1;
                if *n == 300 {
                    log::debug!("driver: 300 frames of her took {:.2} ms each to pose and {:.2} ms to skin and hand over", sum[0] / 300.0, sum[1] / 300.0);
                    her.took = ([0.0; 2], 0);
                }
            }
        }
        self.place_her(renderer, scene, v, render);
    }

    /// `OMSI_CHECK_CAB`: once per seat, before she is first seen there.
    fn asked_to_check(&mut self, v: &impl DriverCar, wish: &str) {
        self.her_wait(v);
        match wish.strip_prefix("play=") {
            Some(play) => {
                let (name, t) = play.split_once('@').unwrap_or((play, "1"));
                if !self.play(name) {
                    log::warn!("driver: no gesture {name}");
                }
                for _ in 0..(t.trim().parse::<f32>().unwrap_or(1.0).clamp(0.0, 30.0) * 60.0) as usize {
                    self.pose_her(v, 1.0 / 60.0);
                }
            }
            None => {
                super::check(self, v, true);
                self.pose_her(v, 0.0);
            }
        }
    }

    fn place_her(&self, renderer: &Renderer, scene: &mut Scene, v: &impl DriverCar, render: &crate::VehicleRender) {
        let h = self.heading.to_radians();
        let floor = self.floor + Vec3::new(h.sin(), h.cos(), 0.0) * self.slide;
        let body = v.body_rotation();
        let at = v.position() + body.transform_point3(floor).as_dvec3();
        let xf = body * Mat4::from_rotation_z(-h);
        let (first, count) = render.seat_lamps(v.ty().model.interior_lights.len(), &self.lamps).unwrap_or((0, 0));
        for (_, inst) in &self.meshes {
            renderer.set_transform(scene, *inst, at, xf);
            renderer.set_interior(scene, *inst, 0.0);
            renderer.set_interior_lamps(scene, *inst, first, count);
        }
    }
}

impl Her {
    /// How hard she has been shaken by a crash lately (0 … 1).
    fn shock(&mut self, (count, energy): (u32, f32), dt: f32) -> f32 {
        let fresh = self.crashes.is_some_and(|c| count > c);
        self.crashes = Some(count);
        self.hit = if fresh { 0.3 } else { (self.hit - dt).max(0.0) };
        self.shock = (self.shock - dt / 1.4).max(0.0);
        // (a kerb or a post brushed is no crash: from some 15 kJ on, a wall at walking pace)
        if fresh && energy > 15_000.0 {
            self.shock = self.shock.max((energy / 120_000.0).sqrt().clamp(0.35, 1.0));
        }
        self.shock
    }
}

/// What is not drawn of her in her own eyes' view: nothing left out (the mirrors show her whole),
/// all but the forearms and hands (`show_hands_in_cab`), or her head alone (`show_body_in_cab`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Cut {
    Nothing,
    AllButArms,
    Head,
}

/// Which vertices of a mesh are of a piece worn round the neck (a collar, a scarf): one that hangs
/// on the chest and the neck alone, begins no lower than the shoulders and reaches up to the neck.
fn round_the_neck(ch: &Character, joints: &[usize], mesh: &omsi_geometry::MeshData) -> Vec<bool> {
    let height = |name: &str| ch.joint_index(name).map(|j| ch.joints()[j].rest.z);
    let (Some(neck), Some(shoulder)) = (height("Neck"), height("UpperArm.L")) else {
        return vec![false; joints.len()];
    };
    // (vertices in one place are one, whatever their normals)
    let mut first = HashMap::new();
    let mut of: Vec<usize> =
        mesh.positions.iter().enumerate().map(|(i, p)| *first.entry((*p * 1e4).round().as_ivec3()).or_insert(i)).collect();
    fn piece(of: &mut [usize], mut i: usize) -> usize {
        while of[i] != i {
            of[i] = of[of[i]];
            i = of[i];
        }
        i
    }
    for t in mesh.indices.chunks_exact(3) {
        let a = piece(&mut of, t[0] as usize);
        for &i in &t[1..] {
            let b = piece(&mut of, i as usize);
            of[b] = a;
        }
    }
    // from where to where each piece reaches, and whether something else than the trunk carries it
    let mut reach: HashMap<usize, (f32, f32, bool)> = HashMap::new();
    for (i, (p, &j)) in mesh.positions.iter().zip(joints).enumerate() {
        let r = reach.entry(piece(&mut of, i)).or_insert((f32::MAX, f32::MIN, true));
        *r = (r.0.min(p.z), r.1.max(p.z), r.2 && matches!(ch.joints()[j].name.as_str(), "Chest" | "Neck"));
    }
    (0..joints.len())
        .map(|i| reach.get(&piece(&mut of, i)).is_some_and(|r| r.2 && r.0 > shoulder - 0.07 && r.1 > neck))
        .collect()
}

/// Draw the vertices `which` together in their middle: nothing is left of their triangles.
fn fold_away(which: &[bool], pos: &mut [Vec3]) {
    let (sum, n) = pos.iter().zip(which).filter(|x| *x.1).fold((Vec3::ZERO, 0u32), |(s, n), (p, _)| (s + *p, n + 1));
    let middle = sum / n.max(1) as f32;
    for (p, _) in pos.iter_mut().zip(which).filter(|x| *x.1) {
        *p = middle;
    }
}

/// How the bus moves under her, from where it is frame by frame.
#[derive(Default)]
struct Motion {
    last: Option<DVec3>,
    /// When it was there, where the caller knows ([`Moment::At`]).
    when: Option<f64>,
    /// None: not known yet.
    velocity: Option<Vec3>,
    accel: Vec3,
    speed: f32,
    /// It has just gone a way no bus drives: once, it was put there; twice, it goes on so.
    odd: bool,
    /// Which way she faced, and how fast that changes (degrees a second, to the right).
    faced: Option<f32>,
    turn: f32,
}

impl Motion {
    /// How much time (s) the bus has moved on by since the last frame, one that took `dt`.
    fn passed(&mut self, now: Moment, dt: f32) -> f32 {
        match now {
            Moment::After => dt.max(0.0),
            Moment::At(now) => self.when.replace(now).map_or(dt, |was| (now - was) as f32).max(0.0),
            Moment::Paused => {
                self.lose_sight();
                0.0
            }
        }
    }

    /// Where the bus is next, it has not been driven to from here.
    fn lose_sight(&mut self) {
        (self.last, self.when, self.faced) = (None, None, None);
    }

    fn turning(&mut self, body: &Mat4, dt: f32) -> f32 {
        let ahead = body.transform_vector3(Vec3::Y);
        let now = ahead.x.atan2(ahead.y).to_degrees();
        if let (Some(was), true) = (self.faced.replace(now), dt > 1e-4) {
            let rate = wrap(now - was) / dt;
            self.turn += (rate.clamp(-90.0, 90.0) - self.turn) * (1.0 - (-dt / 0.2).exp());
        }
        self.turn
    }

    /// The acceleration she feels, in her own frame (`body`: from hers to the world's); `hit`:
    /// in a crash.
    fn feel(&mut self, at: DVec3, body: &Mat4, dt: f32, hit: bool) -> Vec3 {
        let felt = |a: Vec3| body.inverse().transform_vector3(a).clamp_length_max(14.0);
        if !(dt > 1e-4) {
            // (the way it has gone meanwhile counts with the next)
            self.last.get_or_insert(at);
            return felt(self.accel);
        }
        let Some(last) = self.last.replace(at) else { return felt(self.accel) };
        let v = ((at - last) / dt as f64).as_vec3();
        if !v.is_finite() || v.length() > 90.0 {
            // (put somewhere else, not driven there)
            (self.velocity, self.accel, self.speed, self.odd) = (None, Vec3::ZERO, 0.0, false);
            return Vec3::ZERO;
        }
        // (first seen while it drives)
        let before = *self.velocity.get_or_insert(v);
        // (harder than any brake, and no crash: a bus set right by a metre)
        let odd = !hit && (v - before).length() > 1.2 + 12.0 * dt;
        if odd {
            if std::mem::replace(&mut self.odd, true) {
                self.velocity = Some(v);
            }
        } else {
            self.odd = false;
            let now = before + (v - before) * (1.0 - (-dt / 0.06).exp());
            let a = (now - before) / dt;
            self.velocity = Some(now);
            self.accel += (a - self.accel) * (1.0 - (-dt / 0.07).exp());
        }
        self.speed = self.velocity.map_or(0.0, Vec3::length);
        felt(self.accel)
    }
}

/// The mirrors a driver looks into: left, right and inside (person's frame).
fn mirrors(v: &impl DriverCar, stand: &Stand) -> [Option<Vec3>; 3] {
    let eyes = Vec3::new(0.0, 0.0, 1.2);
    let all: Vec<Vec3> = v
        .ty()
        .def
        .cameras_reflexion
        .iter()
        .filter(|c| !c.fixed)
        .map(|c| stand.back(Vec3::from(c.pos)))
        // (the driver's, not the door's or the back's)
        .filter(|p| p.y > 0.15 && p.length() < 5.0 && p.z > 0.6)
        .collect();
    [(f32::MIN, -0.25), (1.2, f32::MAX), (-0.25, 1.2)].map(|(a, b)| all.iter().copied().filter(|p| p.x > a && p.x <= b).min_by(|a, b| a.distance(eyes).total_cmp(&b.distance(eyes))))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_gesture_without_room_or_from_the_gear_lever_becomes_another_before_it_is_seen() {
        let Some(ty) = super::super::fit::tests::her() else { return };
        let ch = ty.character.as_ref().unwrap();
        let all: Vec<&str> = ch.gestures().filter(|g| g.starts_with("seat") && *g != "seat_wince").collect();
        let (wave, quiet): (Vec<&str>, Vec<&str>) = all.iter().partition(|g| **g == "seat_wave");
        assert!(wave.len() == 1 && quiet.len() > 3);
        let mut wave_eased = Eased::default();
        wave_eased.name = "seat_wave".into();
        let seen = |busy: bool, left_out: &[&str], play: &str| {
            let mut her = Her::on_seat(&ty, 5).unwrap();
            her.fit.gestures = vec![wave_eased.clone()];
            her.fit.left_out = left_out.iter().map(|g| g.to_string()).collect();
            assert!(her.state.play(ch, play));
            her.mind_gesture(ch, busy, 0.01);
            her.state.playing(ch).map(str::to_string)
        };
        // there is room, and both hands are on the wheel
        assert_eq!(seen(false, &[], "seat_wave").as_deref(), Some("seat_wave"));
        assert_eq!(seen(true, &[], quiet[0]).as_deref(), Some(quiet[0]));
        // from the lever no hand waves
        let other = seen(true, &[], "seat_wave").unwrap();
        assert!(quiet.contains(&other.as_str()), "{other}");
        // without room, by none of those there is no room for either
        let other = seen(false, &["seat_wave", quiet[1], quiet[2]], quiet[1]).unwrap();
        assert!(quiet.contains(&other.as_str()) && other != quiet[1] && other != quiet[2], "{other}");
    }

    #[test]
    fn a_steering_column_put_elsewhere_is_noticed_once_it_stands_still() {
        let at = |z: f32| Some((Vec3::new(-0.7, 5.0, z), Vec3::new(0.0, -0.5, 0.85).normalize()));
        let mut c = Column { tried: at(1.4), now: at(1.4), still: 0.0 };
        let mut see = |z: f32, n: usize| (0..n).filter(|_| c.moved(at(z), 0.1)).count();
        // where it was, or as good as there
        assert_eq!(see(1.4, 30) + see(1.41, 30), 0);
        // on its way
        assert_eq!((0..40).map(|k| see(1.41 + 0.002 * k as f32, 1)).sum::<usize>(), 0);
        assert_eq!(see(1.49, 8), 0);
        assert!(see(1.49, 10) > 0);
        // (a bus whose wheel is not found has nothing to put elsewhere)
        assert!(!Column::default().moved(None, 5.0));
    }

    use super::*;

    #[test]
    fn the_collar_goes_with_the_head_and_the_trunk_and_the_arms_stay() {
        let Some(ty) = super::super::fit::tests::her() else { return };
        let ch = ty.character.as_ref().unwrap();
        let her = Her::on_seat(&ty, 5).unwrap();
        let shoulder = ch.joints()[ch.joint_index("UpperArm.L").unwrap()].rest.z;
        let (mut gone, mut trunk) = (0, 0);
        for (k, m) in ty.meshes.iter().enumerate() {
            for (i, j) in ch.vertex_joints(k).into_iter().enumerate() {
                let (name, z) = (ch.joints()[j].name.as_str(), m.data.positions[i].z);
                let away = her.head_of[k][i];
                match name {
                    "Chest" if away => gone += 1,
                    "Chest" => trunk += 1,
                    "Head" => assert!(away),
                    "Neck" => {}
                    n if n.starts_with("Hair") || n.starts_with("Bang") => assert!(away, "{n}"),
                    n => assert!(!away, "{n}"),
                }
                // (nothing of the trunk below the shoulders is missed)
                assert!(!(name == "Chest" && away && z < shoulder - 0.07));
            }
        }
        assert!(gone > 500 && trunk > 300, "{gone} {trunk}");
    }

    #[test]
    fn braking_is_felt_from_the_front_and_a_bend_from_the_side() {
        // heading 90 degrees (east): the world's x is her forward
        let body = Mat4::from_rotation_z(-90f32.to_radians());
        let mut m = Motion::default();
        let dt = 1.0 / 60.0;
        let mut felt = Vec3::ZERO;
        for k in 0..120 {
            let t = k as f64 * dt as f64;
            felt = m.feel(DVec3::new(15.0 * t - 1.5 * t * t, 0.0, 0.0), &body, dt, false);
        }
        assert!((felt - Vec3::new(0.0, -3.0, 0.0)).length() < 0.05, "{felt}");
        // a bend to the left pulls her to the left
        let mut m = Motion::default();
        for k in 0..240 {
            let a = k as f64 * dt as f64 * 0.2;
            let heading = a as f32;
            // (going north at first, turning towards the west: 10 m/s at a radius of 50 m)
            let at = DVec3::new(50.0 * a.cos(), 50.0 * a.sin(), 0.0);
            felt = m.feel(at, &Mat4::from_rotation_z(heading), dt, false);
        }
        assert!((felt.x + 2.0).abs() < 0.08 && felt.y.abs() < 0.3, "{felt}");
    }

    #[test]
    fn a_bus_put_somewhere_else_does_not_throw_her_about() {
        let mut m = Motion::default();
        let dt = 1.0 / 60.0;
        for k in 0..30 {
            m.feel(DVec3::new(0.0, k as f64 * 0.1, 0.0), &Mat4::IDENTITY, dt, false);
        }
        assert_eq!(m.feel(DVec3::new(4000.0, 0.0, 0.0), &Mat4::IDENTITY, dt, false), Vec3::ZERO);
        assert!(m.feel(DVec3::new(4000.0, 0.1, 0.0), &Mat4::IDENTITY, dt, false).length() < 14.1);
    }

    /// What she feels at the most in a bus going on at a steady 15 m/s, over frames as long as
    /// these (none: the game is paused for one).
    fn felt_at_a_steady_speed(frames: impl Iterator<Item = Option<f32>>) -> f32 {
        let mut step = omsi_sim::tick::FixedStep::new(omsi_sim::tick::RATE_HZ);
        let mut m = Motion::default();
        let (mut stood, mut most) = (0.0, 0.0f32);
        for (k, frame) in frames.enumerate() {
            let dt = frame.unwrap_or(1.0 / 90.0);
            let before = step.sim_time();
            let ticks = step.advance(dt);
            if frame.is_none() {
                // (the ticks run on, the bus stands where the last one had it)
                stood += step.sim_time() - before;
            }
            let behind = if frame.is_none() { 0.0 } else { (1.0 - ticks.alpha as f64) * step.dt() as f64 };
            let at = DVec3::new(0.0, 15.0 * (step.sim_time() - stood - behind), 0.0);
            let now = frame.map_or(Moment::Paused, |_| Moment::At(step.sim_time() - behind));
            let dt = m.passed(now, dt);
            let a = if dt > 0.0 { m.feel(at, &Mat4::IDENTITY, dt, false) } else { Vec3::ZERO };
            if k > 100 {
                most = most.max(a.length());
            }
        }
        most
    }

    #[test]
    fn a_frame_that_took_long_is_no_emergency_stop() {
        // (once, and frames of 10 to 40 ms that take one tick, two and three by turns)
        let most = felt_at_a_steady_speed((0..400).map(|k| Some(if k == 200 { 0.1 } else { 1.0 / 90.0 })));
        assert!(most < 0.2, "{most} m/s2");
        let most = felt_at_a_steady_speed((0..400).map(|k| Some(0.01 + 0.03 * ((k * 7 % 11) as f32 / 10.0))));
        assert!(most < 0.2, "{most} m/s2");
    }

    #[test]
    fn the_game_paused_is_no_emergency_stop() {
        let most = felt_at_a_steady_speed((0..600).map(|k| if (200..400).contains(&k) { None } else { Some(1.0 / 90.0) }));
        assert!(most < 0.2, "{most} m/s2");
    }

    #[test]
    fn a_bus_put_a_metre_further_does_not_throw_her_about() {
        let mut m = Motion::default();
        let dt = 1.0 / 60.0;
        let mut most = 0.0f32;
        for k in 0..200 {
            let jump = if k >= 100 { 1.0 } else { 0.0 };
            most = most.max(m.feel(DVec3::new(jump, k as f64 * 0.1, 0.0), &Mat4::IDENTITY, dt, false).length());
        }
        assert!(most < 0.1, "{most} m/s2");
    }

    #[test]
    fn a_wall_is_felt_and_so_is_a_full_brake() {
        let dt = 1.0 / 60.0;
        let mut m = Motion::default();
        let mut most = 0.0f32;
        for k in 0..120 {
            let y = (k as f64).min(60.0) * 0.1;
            most = most.max(m.feel(DVec3::new(0.0, y, 0.0), &Mat4::IDENTITY, dt, k >= 60).length());
        }
        assert!(most > 10.0, "{most} m/s2");
        // (8 m/s2 from 15 m/s, seen every frame and 30 times a second)
        for every in [1, 2] {
            let mut m = Motion::default();
            let mut most = 0.0f32;
            for k in (0..90).step_by(every) {
                let t = k as f64 * dt as f64;
                most = most.max(m.feel(DVec3::new(0.0, 15.0 * t - 4.0 * t * t, 0.0), &Mat4::IDENTITY, dt * every as f32, false).length());
            }
            assert!((most - 8.0).abs() < 0.1, "{most} m/s2");
        }
    }
}
