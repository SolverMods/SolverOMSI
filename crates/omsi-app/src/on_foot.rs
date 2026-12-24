//! Getting up from the driver's seat (the `get_up` setting) and walking about
//! as the passengers do: W A S D walk (relative to where the camera looks), Shift runs,
//! Space jumps, C kneels (and stands up again), the right mouse button (or the arrows) looks
//! round. How the walker is seen from outside depends on the player's figure: most have the
//! camera of `orbit` (F2: it swings freely round the walker, whose body turns to where it goes;
//! left Ctrl locks the mouse to the view and the body to where it looks), one with a skeleton
//! of its own (`HumanType::character`) those of `camera` (F2 from behind, F3 from the front) and
//! gestures (E). F1 looks out of the walker's eyes (the body turns with the view), and the wheel
//! goes from one to the other;
//! F4 lets the free camera go (the walker waits), F1 comes back. G by a bus's door takes a free
//! passenger seat in it (the player's own bus, a timetable bus, another player's), G again
//! gets up and out by the nearest door; G at the own bus's front door sits back at the
//! wheel. Other buses are never driven.
//!
//! The walker is an avatar of the people's animation (`Humans::avatar`): the gait with its
//! feet on the ground, turning, sitting down on a seat and getting up are the passengers'
//! own, eased as theirs are; the camera eases into each new view instead of cutting.

pub(crate) mod camera;
mod door_requests;
mod ground;
mod orbit;
mod parked;
mod placed;
mod third;
pub(crate) mod walk;
mod wheel;
pub(crate) use parked::{ParkedTransfer, parked_drawn};
pub(crate) use placed::{Figure, Placed, Spot, View};
pub(crate) use wheel::{change_driving_end, seat_in_cab, sit_at_the_wheel, take_placed};

use crate::App;
use crate::humans::{AvatarCmd, BusId, Humans};
use crate::view_sync::people::{Ask, Cue, CueCamera};
use glam::{DVec2, DVec3};
use omsi_sim::collision::Obb;
use omsi_sim::human::HumanType;
use std::sync::Arc;
use winit::keyboard::KeyCode;

/// The local player's avatar key (other players' walkers are `REMOTE_KEY + id`).
pub(crate) const AVATAR_KEY: u32 = 0;
pub(crate) const REMOTE_KEY: u32 = 1_000_000;

/// Walking and sprinting pace (m/s: a walk is 1.45, a hurried walk 1.8, a jog 3 and a sprint
/// 4 or more), how quickly the walker gets up to it and how quickly it stops (m/s^2: a
/// person needs a second to reach a run and a few steps to stop, they do not start and stop
/// at once), steering in the air (1/s). `OMSI_FOOT_WALK` and `OMSI_FOOT_RUN` set the paces.
const WALK: f64 = 1.45;
const RUN: f64 = 4.2;
/// The paces the gait of a figure with a skeleton of its own is made for.
const CHARACTER_WALK: f64 = 1.4;
const CHARACTER_RUN: f64 = 3.8;
const ACCEL: f64 = 3.6;
const BRAKE: f64 = 6.5;
const AIR_STEER: f64 = 1.0;
const JUMP: f64 = 4.0;
/// How far the eyes go down kneeling (m: from a standing person's 1.6 to about a metre), and
/// the shuffle on the knees (m/s).
const KNEEL_DROP: f64 = 0.6;
const KNEEL_WALK: f64 = 0.5;
/// How near a door (m) G gets in.
const DOOR_REACH: f64 = 3.2;
/// The walker's radius against walls and vehicles (m).
const RADIUS: f64 = 0.28;
/// The highest step the feet take (m).
const STEP: f64 = 0.45;
/// The steepest ground walked up as ground, as a gradient (tan 50 degrees); anything
/// steeper is climbed no more than a step above the walker's last footing.
const MAX_WALK_GRADIENT: f64 = 1.191_753_6;
/// The gradient is taken between points this far either side (m), so that a kerb's edge
/// reads as a step and not as a wall.
const GRADIENT_HALF_SPAN: f64 = 0.25;
/// How far (m) a people's path may be above or below the walker's feet and still lead
/// them: a staircase's step, not the street under a bridge.
const PATH_REACH: f64 = 1.0;
/// How near (m) the step must be to the place a people's path crosses a collision box for
/// the box to be no wall there: the gate, not the fence.
const GATE_REACH: f64 = 1.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FootCam {
    /// Out of the walker's eyes (F1).
    First,
    /// From behind them, over the shoulder (F2).
    Behind,
    /// From the front, into their face (F3).
    Front,
    /// The free camera (F4): the walker stands where it was.
    Free,
    /// From outside (F2): the camera swings round the walker (see `orbit`).
    Third,
}

thread_local! {
    /// The view last walked with in this run of the game (the eyes or from outside; None: not
    /// walked yet) and the outside camera's distance: the next walk starts with them.
    static LAST_VIEW: std::cell::Cell<(Option<FootCam>, f64)> = const { std::cell::Cell::new((None, orbit::USUAL)) };
}

/// Seconds after the wheel came all the way in to the eyes in which it does nothing more: the
/// rest of the same turn of it went on zooming the eyes' view.
const WHEEL_REST: f32 = 0.35;

impl crate::app::App {
    /// The mouse wheel on foot, seen from outside: nearer (up; all the way is into the eyes) or
    /// further; true when taken.
    pub(crate) fn foot_wheel(&mut self, amount: f32) -> bool {
        let Some(f) = self.session.on_foot.as_mut().filter(|_| self.view == "foot") else {
            return false;
        };
        f.orbit.lock_tap = None;
        if amount == 0.0 {
            return false;
        }
        if f.cam == FootCam::First && f.wheel_rest > 0.0 && amount > 0.0 {
            f.wheel_rest = WHEEL_REST;
            return true;
        }
        if f.cam != FootCam::Third {
            return false;
        }
        match orbit::zoomed(f.orbit.want, amount) {
            Some(d) => {
                f.orbit.want = d;
                f.remember_view();
            }
            None => {
                f.set_cam(FootCam::First);
                f.wheel_rest = WHEEL_REST;
            }
        }
        true
    }

    /// The mouse wheel back (down) in the walker's own eyes: out of them; true when taken (a
    /// view zoomed in widens first).
    pub(crate) fn foot_wheel_out(&mut self, amount: f32) -> bool {
        let zoomed_in = self.cam.view_zoom.get("foot").is_some_and(|z| *z < 0.99);
        // (not on a phone: see `first_view`)
        if amount >= 0.0 || zoomed_in || crate::platform::touch_controls() {
            return false;
        }
        let Some(f) = self.session.on_foot.as_mut().filter(|f| f.cam == FootCam::First) else {
            return false;
        };
        f.see_from(FootCam::Third);
        if f.cam == FootCam::Third {
            f.orbit.out_of_the_eyes(Some(orbit::NEAREST * 1.3));
        }
        f.remember_view();
        self.cam.view_zoom.remove("foot");
        true
    }

    /// Whether the mouse turns the walker's view with no button held (left Ctrl): the cursor
    /// is held and hidden meanwhile (`sync_look_hold`), and let go for whatever wants it.
    pub(crate) fn foot_mouse_locked(&self) -> bool {
        self.session.on_foot.as_ref().is_some_and(|f| f.orbit.lock)
            && self.input.window_focused
            && !self.input.input_away
            && self.foot_has_mouse()
    }

    /// Whether the mouse is the walker's to look round with: nothing on top wants its cursor.
    fn foot_has_mouse(&self) -> bool {
        self.view == "foot"
            && self
                .session
                .on_foot
                .as_ref()
                .is_some_and(|f| f.cam != FootCam::Free)
            && !self.input.touch.enabled
            && !self.paused
            && !self.vr_active()
            && !self.shell_takes_mouse()
            && self.menus.game_menu.is_none()
            && self.menus.chooser.is_none()
            && self.menus.placing.is_none()
            && self.menus.editor.is_none()
            && !self.menus.navigator.as_ref().is_some_and(|n| n.map_open())
            && !crate::lan::chat_open(&self.net.remotes)
            && !self.integrations.plugin_focus()
            && !self.game_panels_mouse()
    }

    /// The mouse's own movement on foot (counts), with its button held or locked to the view.
    pub(crate) fn foot_mouse(&mut self, dx: f32, dy: f32) {
        let (dx, dy) = orbit::by_mouse(dx, dy, self.settings.look_sens);
        self.look_by(dx, dy);
    }

    /// Left Ctrl held now is half of something else (another key, a click, the wheel, a window
    /// that has the keyboard now): its way up does not lock the mouse.
    pub(crate) fn foot_tap_over(&mut self) {
        if let Some(f) = self.session.on_foot.as_mut() {
            f.orbit.lock_tap = None;
        }
    }
}

impl FootCam {
    /// The walker is seen, and the camera goes with them.
    pub(crate) fn follows(self) -> bool {
        matches!(self, FootCam::Behind | FootCam::Front)
    }
}

pub(crate) struct OnFoot {
    /// The feet on the ground.
    pub pos: DVec3,
    pub heading: f64,
    pub vel: DVec2,
    /// Height of the feet over the ground and its rate (a jump).
    pub lift: f64,
    pub vz: f64,
    /// Sitting on this seat of this bus.
    pub seat: Option<(BusId, usize)>,
    /// Standing or walking inside this bus, at this point of its cabin (bus frame): the
    /// walker goes with the bus, on its floor, and in and out through its open doors.
    pub inside: Option<(BusId, glam::Vec3)>,
    pub cam: FootCam,
    /// The figure has a skeleton of its own (`HumanType::character`): its own paces, and the
    /// cameras of `camera` instead of the one of `orbit`.
    pub character: bool,
    /// The camera outside the walker, and the mouse's lock on it.
    pub orbit: orbit::Orbit,
    /// Seconds the wheel rests for, having just come in to the eyes.
    pub wheel_rest: f32,
    /// Where the camera looks (degrees).
    pub yaw: f32,
    pub pitch: f32,
    /// The camera as it eases towards where it belongs.
    pub eye: Option<DVec3>,
    pub eye_yaw: f32,
    /// How far the eyes' glide out of the cab's camera was behind the walker's head when it
    /// ended: let go of over a third of a second, so that the camera does not jump the
    /// last bit onto the head (the bus's own placement of the eyes takes over there).
    pub lag: DVec3,
    /// Just got up from the driver's seat: seconds (1 → 0) the eyes take to leave the cab's
    /// camera, slowly at first, instead of jumping to where the walker's head is.
    pub settle: f32,
    /// The view the player had in the bus (back to it at the wheel).
    pub view_before: String,
    /// The figure (a human type index, taken modulo their number).
    pub kind: u64,
    /// Just sat down: the view turns to where the seat faces.
    pub face_seat: bool,
    /// Stepping through a door or out of the cab: walked over a moment, not jumped.
    pub transit: Option<Transit>,
    /// Arrived at the end of a walk that had somewhere to go (the wheel): done next frame.
    pub arrive: Option<Then>,
    /// Down on the knees (C, #1148): the eyes low, for a picture from below.
    pub kneel: bool,
    /// How far down the eyes are on their way (0 standing .. 1 kneeling).
    pub crouch: f32,
    pub door_request: Option<omsi_sim::people::DoorRequest>,
    pub door_request_send: f32,
    /// Height of the last ground the walker stood on that was not too steep to walk; None
    /// out of a bus or the cab until the ground stepped onto gives it.
    pub footing: Option<f64>,
    /// The bus the walker rides in and its heading when last looked at: the view turns with
    /// the bus by what it turned since (#3093), the walker's own look on top of that.
    pub bus_turn: Option<(BusId, f64)>,
    /// The camera that shows the walker, and the way the body goes then.
    pub follow: camera::Follow,
    pub gait: walk::Gait,
}

/// What a walk leads to once walked.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Then {
    Nothing,
    /// the own bus's wheel
    Wheel,
    /// the wheel in the cab of the own train's coupled part with this index (the NF6D's
    /// rear cab: the other end of the tram)
    RearCab(usize),
    /// the wheel of the placed vehicle with this uid
    Placed(u64),
}

/// A step the walker takes by itself: from `from` to `to` (world, feet) over `dur` seconds,
/// then inside `after` (a bus and the cabin point) or on the ground.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Transit {
    pub from: DVec3,
    pub to: DVec3,
    pub t: f32,
    pub dur: f32,
    pub after: Option<(BusId, glam::Vec3)>,
    pub then: Then,
}

impl Transit {
    /// At walking pace, but never a jump nor a crawl.
    fn walk(from: DVec3, to: DVec3, after: Option<(BusId, glam::Vec3)>) -> Transit {
        let d = (to - from).length() as f32;
        Transit {
            from,
            to,
            t: 0.0,
            dur: (d / WALK as f32).clamp(0.35, 2.0),
            after,
            then: Then::Nothing,
        }
    }

    /// A walk in to the driver's place, then `then` (getting in is walked, not jumped).
    fn walk_in(from: DVec3, to: DVec3, then: Then) -> Transit {
        let d = (to - from).length() as f32;
        Transit {
            from,
            to,
            t: 0.0,
            dur: (d / WALK as f32).clamp(0.6, 2.5),
            after: None,
            then,
        }
    }
}

impl OnFoot {
    /// The camera is outside the walker and goes with them.
    pub(crate) fn seen_from_outside(&self) -> bool {
        self.cam.follows() || self.cam == FootCam::Third
    }

    pub(crate) fn can_touch_sit(&self) -> bool {
        self.cam != FootCam::Free
            && self.seat.is_none()
            && self.inside.is_some()
            && self.transit.is_none()
    }

    /// On the feet at `pos`, looking out of the eyes, as the figure `kind`.
    pub(crate) fn at(pos: DVec3, heading: f64, kind: u64) -> OnFoot {
        OnFoot {
            pos,
            heading,
            vel: DVec2::ZERO,
            lift: 0.0,
            vz: 0.0,
            seat: None,
            inside: None,
            cam: FootCam::First,
            character: false,
            orbit: orbit::Orbit::new(orbit::USUAL),
            wheel_rest: 0.0,
            yaw: heading as f32,
            pitch: -5.0,
            eye: None,
            eye_yaw: heading as f32,
            lag: DVec3::ZERO,
            settle: 0.0,
            view_before: "driver".into(),
            kind,
            face_seat: false,
            transit: None,
            arrive: None,
            kneel: false,
            crouch: 0.0,
            door_request: None,
            door_request_send: 0.0,
            footing: None,
            bus_turn: None,
            follow: Default::default(),
            gait: Default::default(),
        }
    }

    /// After the people's tick, aboard a bus: the walker and the eyes where the bus is
    /// this frame. The walk above placed them on the bus as the people had it a frame
    /// before, and the camera eased after that: at speed the saloon trembled round the
    /// eyes and every stop jerked them forwards.
    pub(crate) fn after_humans(
        &mut self,
        humans: Option<&Humans>,
        camera: Option<&mut omsi_render::Camera>,
    ) {
        let f = self;
        if f.settle > 0.0 || f.cam == FootCam::Free || (f.seat.is_none() && f.inside.is_none()) {
            return;
        }
        let Some(h) = humans else { return };
        if let Some((bus, l)) = f.inside {
            if let Some((w, _)) = h.cabin_world(bus, l) {
                f.pos = w;
            }
        }
        // (these cameras are placed with the picture, see `camera`)
        if f.cam.follows() {
            return;
        }
        let body = h.avatar_body(AVATAR_KEY);
        let at = if f.cam == FootCam::Third {
            f.head(body) + f.orbit.from_head
        } else {
            let eye = body.map(|b| b.2).unwrap_or(f.pos + DVec3::new(0.0, 0.0, 1.62)) + f.eye_drop();
            let y = (f.eye_yaw as f64).to_radians();
            eye + DVec3::new(y.sin(), y.cos(), 0.0) * 0.08 + f.lag
        };
        f.eye = Some(at);
        if let Some(cam) = camera {
            cam.position = at;
        }
    }

    pub(crate) fn ridden_ai(&self) -> Option<u64> {
        match self
            .seat
            .map(|s| s.0)
            .or(self.inside.map(|i| i.0))
            .or(self.transit.and_then(|t| t.after).map(|a| a.0))
        {
            // (from outside too: the camera stays inside the bus's body)
            Some(BusId::Ai(id)) if self.settle <= 0.0 && self.cam != FootCam::Free => Some(id),
            _ => None,
        }
    }

    pub(crate) fn eye_aboard(&self) -> Option<DVec3> {
        let aboard = self.settle <= 0.0
            && self.cam != FootCam::Free
            && (self.seat.is_some() || self.inside.is_some());
        self.eye.filter(|_| aboard)
    }

    /// Another camera on the walker, from the one it has now.
    fn set_cam(&mut self, cam: FootCam) {
        match (self.cam, cam) {
            (FootCam::First, FootCam::Third) => self.orbit.out_of_the_eyes(None),
            // (the eyes glide in from where the camera was; aboard a bus with it)
            (FootCam::Third, FootCam::First) => self.lag = self.orbit.from_head,
            (_, FootCam::First) => self.eye = None,
            _ => {}
        }
        self.cam = cam;
        // (each view its own limits up and down)
        self.look(0.0, 0.0);
        self.remember_view();
    }

    /// The view a walk starts with: from outside, or as the last one was seen.
    fn start_view(&mut self) {
        let (cam, dist) = LAST_VIEW.get();
        self.orbit = orbit::Orbit::new(dist);
        // (on a phone the buttons to sit down and to kneel come with the eyes: `touch/layout.rs`)
        let eyes = cam.map_or(crate::platform::touch_controls(), |c| c == FootCam::First);
        match (eyes, self.character) {
            (true, _) => self.cam = FootCam::First,
            (false, true) => self.show_from(FootCam::Behind),
            (false, false) => self.cam = FootCam::Third,
        }
    }

    /// The camera `cam`, by the way this figure's cameras go from one to another. Asked for one
    /// that is not this figure's, its own from outside.
    fn see_from(&mut self, cam: FootCam) {
        let cam = match cam {
            FootCam::Third if self.character => FootCam::Behind,
            FootCam::Behind | FootCam::Front if !self.character => FootCam::Third,
            c => c,
        };
        match cam {
            FootCam::Behind | FootCam::Front => {
                self.orbit.leave();
                self.orbit.lock = false;
                self.show_from(cam);
            }
            FootCam::First if self.cam.follows() => self.look_out(),
            _ => {
                if self.cam.follows() {
                    self.look_out();
                }
                self.set_cam(cam);
                return;
            }
        }
        self.remember_view();
    }

    /// Another figure for the walker (`character`: with a skeleton of its own): drawn anew, and
    /// seen by that figure's camera where it was seen from outside.
    fn change_figure(&mut self, kind: u64, character: bool) {
        self.kind = kind;
        self.character = character;
        self.gait = Default::default();
        if !matches!(self.cam, FootCam::First | FootCam::Free) {
            self.see_from(if character { FootCam::Behind } else { FootCam::Third });
        }
    }

    fn remember_view(&self) {
        if self.cam != FootCam::Free {
            LAST_VIEW.set((Some(self.cam), self.orbit.want));
        }
    }

    /// Turn the view by `dx` degrees to the right and `up`.
    fn look(&mut self, dx: f32, up: f32) {
        self.yaw = (self.yaw + dx).rem_euclid(360.0);
        let (down, most) = self.pitch_range();
        self.pitch = (self.pitch + up).clamp(down, most);
    }

    /// The walker's head where the figure is drawn this frame: its feet are where `pos` is by
    /// now, the people's `body` (feet, heading, eyes) is of their last tick and gives the height.
    fn head(&self, body: Option<(DVec3, f64, DVec3)>) -> DVec3 {
        let over = |h: f64| self.pos + DVec3::new(0.0, 0.0, h + self.lift);
        let head = match (body, self.seat) {
            (Some((_, _, eye)), Some(_)) => eye,
            (Some((feet, _, eye)), None) => over(eye.z - feet.z),
            (None, _) => over(1.62),
        };
        head + self.eye_drop()
    }

    /// Whether the feet are on the ground.
    fn grounded(&self) -> bool {
        self.lift <= 1e-4 && self.vz <= 0.0
    }

    /// Down on the knees, or up again; not on a seat. True when it did.
    pub(crate) fn toggle_kneel(&mut self) -> bool {
        if self.seat.is_some() {
            return false;
        }
        self.kneel = !self.kneel;
        true
    }

    /// The eyes on their way down or up, over about a third of a second.
    pub(crate) fn ease_crouch(&mut self, dt: f32) {
        let want = if self.kneel && self.seat.is_none() {
            1.0
        } else {
            0.0
        };
        self.crouch += (want - self.crouch) * (1.0 - (-dt * 9.0).exp());
        if (want - self.crouch).abs() < 1e-3 {
            self.crouch = want;
        }
    }

    /// The walker's figure put where the walker is: drawn (`show`) or not, seen by `camera`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn present(
        &self,
        h: &mut Humans,
        world: &crate::scene::World,
        renderer: &omsi_render::Renderer,
        scene: &mut omsi_render::Scene,
        people: &mut crate::view_sync::people::PeopleView,
        show: bool,
        camera: Option<&omsi_render::Camera>,
    ) {
        let f = self;
        // (stepping through a door the feet keep to the step, not to the road under it)
        let cmd = AvatarCmd {
            pos: f.pos,
            heading: f.heading,
            vel: f.vel,
            lift: f.lift,
            seat: f.seat,
            floor: f.inside.map(|_| f.pos.z).or(f.transit.map(|_| f.pos.z)),
            aboard: f.inside,
        };
        h.avatar(AVATAR_KEY, world, cmd, f.kind);
        crate::view_sync::apply_people(h, people, world, renderer, scene);
        h.avatar_show(AVATAR_KEY, show);
        // (a cue has the figure drawn for every picture, between the ticks, as the cameras of
        // `camera` are placed; the one of `orbit` goes with the ticks and so does its walker)
        if let Some(id) = h.avatars.get(&AVATAR_KEY).filter(|_| f.character || f.cam.follows()) {
            people.cue(*id, f.cue(camera));
        }
    }

    /// Seated, the walker is where the seat is; just sat down the view turns to where it faces.
    pub(crate) fn sit_down(&mut self, humans: Option<&Humans>, dt: f32) {
        let f = self;
        let body = humans.and_then(|h| h.avatar_body(AVATAR_KEY));
        if let (Some((feet, heading, _)), Some(_)) = (body, f.seat) {
            f.pos = feet;
            f.heading = heading;
            // (by the camera of `orbit` the view stays where the player has it)
            f.face_seat &= f.cam != FootCam::Third;
            if f.face_seat {
                // (from the front: into their face)
                let d = wrap(
                    heading + if f.cam == FootCam::Front { 180.0 } else { 0.0 } - f.yaw as f64,
                );
                f.yaw = (f.yaw as f64 + d * (1.0 - (-dt as f64 * 4.0).exp())) as f32;
                f.pitch += (-5.0 - f.pitch) * (1.0 - (-dt * 4.0).exp());
                if d.abs() < 2.0 {
                    f.face_seat = false;
                }
            }
        }
    }

    /// What the figure drawn for the walker is to know of them.
    pub(crate) fn cue(&self, camera: Option<&omsi_render::Camera>) -> Cue {
        let camera = camera.map(|c| CueCamera {
            at: c.position,
            yaw: c.yaw,
            pitch: c.pitch,
            eyes: self.cam == FootCam::First,
        });
        Cue {
            lift: self.lift,
            kneel: self.crouch,
            spring: self.drawn_in(),
            camera,
        }
    }

    /// How much lower than a standing person's the eyes are.
    fn eye_drop(&self) -> DVec3 {
        DVec3::new(0.0, 0.0, -(self.crouch as f64) * KNEEL_DROP)
    }

    /// The pace W A S D ask for: a walk, a run (Shift), on the knees a shuffle.
    fn pace(&self, run: bool) -> f64 {
        if self.kneel {
            KNEEL_WALK
        } else if run {
            omsi_cfg::flags::OMSI_FOOT_RUN
                .parse::<f64>()
                .filter(|v| v.is_finite())
                .map_or(if self.character { CHARACTER_RUN } else { RUN }, |v| v.clamp(1.0, 12.0))
        } else {
            omsi_cfg::flags::OMSI_FOOT_WALK
                .parse::<f64>()
                .filter(|v| v.is_finite())
                .map_or(if self.character { CHARACTER_WALK } else { WALK }, |v| v.clamp(0.3, 6.0))
        }
    }
}

/// The ground's gradient at `at` (rise over run, any direction), from the heights
/// `height_at` finds `GRADIENT_HALF_SPAN` east, west, north and south of it; where it finds
/// none, the height `at` has (`here`) stands in.
fn ground_gradient(height_at: impl Fn(f64, f64) -> Option<f64>, at: DVec2, here: f64) -> f64 {
    let span = GRADIENT_HALF_SPAN;
    let [east, west, north, south] = [(span, 0.0), (-span, 0.0), (0.0, span), (0.0, -span)]
        .map(|(dx, dy)| height_at(at.x + dx, at.y + dy).unwrap_or(here));
    (east - west).hypot(north - south) / (2.0 * span)
}

/// Ground at height `g` with gradient `gradient` is too steep for the feet when it is
/// steeper than walkable ground and higher than a step over the last `footing`.
fn too_steep_to_climb(g: f64, gradient: f64, footing: f64) -> bool {
    gradient > MAX_WALK_GRADIENT && g > footing + STEP
}

/// The view turns with the bus the walker rides in, by what the bus turned since the last
/// look; the walker's own look stays an offset from the bus's heading.
pub(crate) fn turn_with_bus(f: &mut OnFoot, heading: Option<(BusId, f64)>) {
    if let (Some((b, h)), Some((was, h0))) = (heading, f.bus_turn) {
        if b == was {
            let d = wrap(h - h0);
            f.yaw = (f.yaw + d as f32).rem_euclid(360.0);
            f.eye_yaw = (f.eye_yaw + d as f32).rem_euclid(360.0);
            // (and the body, which stands on the bus's floor)
            f.heading = wrap(f.heading + d);
        }
    }
    f.bus_turn = heading;
}

/// What the eyes' glide is still behind by (`behind`) is kept while it lasts and let go of
/// after.
fn keep_lag(f: &mut OnFoot, settling: bool, behind: DVec3, dt: f64) {
    if settling {
        f.lag = behind;
    } else {
        f.lag *= (-dt * 9.0).exp();
        if f.lag.length() < 0.001 {
            f.lag = DVec3::ZERO;
        }
    }
}

/// The walker's velocity a step nearer `want`: at a limited acceleration (the steps a person
/// takes to get going and to stop, the same in any direction, so that a turn is a curve
/// and not a snap), less steering still in the air.
fn approach_velocity(vel: DVec2, want: DVec2, dt: f64, grounded: bool) -> DVec2 {
    let dv = want - vel;
    let len = dv.length();
    if len < 1e-9 {
        return want;
    }
    if !grounded {
        return vel + dv * (1.0 - (-dt * AIR_STEER).exp());
    }
    // (slowing down, or turning against the way one goes, takes the stronger push)
    let rate = if want.length() < vel.length() - 1e-6 || want.dot(vel) < 0.0 {
        BRAKE
    } else {
        ACCEL
    };
    let step = rate * dt;
    if len <= step {
        want
    } else {
        vel + dv / len * step
    }
}

fn wrap(a: f64) -> f64 {
    (a + 180.0).rem_euclid(360.0) - 180.0
}

/// How near a door (its outside point) the walker must be to be let out through it.
const DOOR_OUT_REACH: f64 = 3.2;

/// Push `p` (plan view) out of box `o` grown by `r`.
fn push_out(p: DVec2, o: &Obb, r: f64) -> DVec2 {
    let (s, c) = o.heading.sin_cos();
    let right = DVec2::new(c, -s);
    let fwd = DVec2::new(s, c);
    let d = p - o.center;
    let (lx, ly) = (d.dot(right), d.dot(fwd));
    let (hx, hy) = (o.half.x + r, o.half.y + r);
    if lx.abs() >= hx || ly.abs() >= hy {
        return p;
    }
    // out through the nearer side
    if hx - lx.abs() < hy - ly.abs() {
        o.center + right * (hx * lx.signum()) + fwd * ly
    } else {
        o.center + right * lx + fwd * (hy * ly.signum())
    }
}

/// Where one can stand outside vehicle `v` on side `side` (+1 its right): by its door on
/// that side nearest `near` (within reach of it: out through a door, never through the
/// wall beside the seat); None where there is no such door, or a wall or another vehicle is
/// in the way.
fn outside_spot(
    h: &mut Humans,
    world: Option<&crate::scene::World>,
    v: &omsi_sim::VehicleInstance,
    others: &[Obb],
    side: f64,
    near: DVec3,
) -> Option<DVec3> {
    let hd = v.heading.to_radians();
    let (fwd, right) = (
        DVec2::new(hd.sin(), hd.cos()),
        DVec2::new(hd.cos(), -hd.sin()),
    );
    let half_w =
        v.ty.def
            .bounding_box
            .map(|b| b[0] as f64 * 0.5)
            .unwrap_or(1.25);
    let door = h
        .vehicle_doors(v)
        .into_iter()
        .filter(|d| (*d - v.position).truncate().dot(right) * side > 0.0)
        .min_by(|a, b| (*a - near).length().total_cmp(&(*b - near).length()));
    let door = door.filter(|d| (*d - near).truncate().length() < DOOR_OUT_REACH)?;
    let _ = (fwd, half_w);
    outside_at(world, v, others, door)
}

/// Where one stands outside vehicle `v` by its door (outside point) `door`: clear of the
/// body, on the ground; None where a wall or another vehicle is in the way.
fn outside_at(
    world: Option<&crate::scene::World>,
    v: &omsi_sim::VehicleInstance,
    others: &[Obb],
    door: DVec3,
) -> Option<DVec3> {
    let own =
        v.ty.def
            .bounding_box
            .map(|bb| Obb::from_box(bb, v.position, v.heading));
    let mut p = door.truncate();
    // clear of the own bus's body
    if let Some(o) = own.as_ref() {
        p = push_out(p, o, RADIUS + 0.15);
    }
    let z = world
        .and_then(|w| w.walk_height_near(p.x, p.y, v.position.z))
        .unwrap_or(v.position.z);
    // room: no wall, no other vehicle
    let blocked = |q: DVec2| -> bool {
        let walls = world
            .map(|w| {
                let probe = Obb {
                    center: q,
                    half: DVec2::splat(1.0),
                    heading: 0.0,
                    z0: z - 1.0,
                    z1: z + 2.5,
                    velocity: DVec2::ZERO,
                    mass: 0.0,
                    pole: None,
                    id: -1,
                };
                w.data.peek().lists.collision.obstacles_near(&probe)
            })
            .unwrap_or_default();
        walls
            .iter()
            .filter(|o| o.z0 < z + 1.6 && o.z1 > z + 0.45)
            .chain(others.iter())
            .any(|o| (push_out(q, o, RADIUS) - q).length() > 0.05)
    };
    if blocked(p) {
        return None;
    }
    // (not up a wall nor down a drop)
    if (z - v.position.z).abs() > 1.5 {
        return None;
    }
    Some(DVec3::new(p.x, p.y, z))
}

impl App {
    /// The boxes of the vehicles within `r` of `at` (see [`vehicle_boxes`]).
    fn vehicle_boxes(&self, at: DVec2, r: f64) -> Vec<Obb> {
        vehicle_boxes(
            at,
            r,
            self.player.as_ref(),
            &self.session.placed,
            self.session.traffic.as_ref(),
            &self.net.remotes,
        )
    }

    /// The get-up key (`get_up`, Ctrl+Shift+G by default) at the wheel: up and out of the front door.
    pub(crate) fn get_up(&mut self) {
        if self.session.on_foot.is_some() {
            return;
        }
        if !self.settings.get_up {
            self.service_msg = Some((
                "Getting up is off: turn on \"Ability to get up\" in the settings".into(),
                5.0,
            ));
            return;
        }
        // the other vehicles round the own bus (room to step out)
        let others: Vec<Obb> = {
            let at = self
                .player
                .as_ref()
                .map(|p| p.vehicle.position.truncate())
                .unwrap_or_default();
            let own = self
                .player
                .as_ref()
                .map(|p| p.vehicle.train_boxes())
                .unwrap_or_default();
            self.vehicle_boxes(at, 30.0)
                .into_iter()
                .filter(|o| not_own(&own, o))
                .collect()
        };
        let Some(p) = self.player.as_mut() else {
            return;
        };
        p.release_engine_keys();
        // the people's animation carries the walker: without passengers, a crowd of one
        if self.session.humans.is_none() {
            let mut h = crate::humans::Humans::new(&self.args.root, &mut self.gfx.sim_view.people);
            h.avatar_only = true;
            h.set_cabin(&mut p.vehicle);
            self.session.humans = Some(h);
        }
        let v = &p.vehicle;
        // the driver's own figure walks off, not a passenger's
        let driver_ty = p.driver.as_ref().map(|d| d.human_type());
        // out by the door by the driver's seat, else beside the seat
        let doors: Vec<DVec3> = self
            .session
            .humans
            .as_mut()
            .and_then(|h| h.vehicle_driver_door(v))
            .into_iter()
            .collect();
        let h = v.heading.to_radians();
        let (fwd, right) = (DVec2::new(h.sin(), h.cos()), DVec2::new(h.cos(), -h.sin()));
        let half =
            v.ty.def
                .bounding_box
                .map(|b| (b[0] as f64 * 0.5, b[1] as f64 * 0.5 + b[4] as f64))
                .unwrap_or((1.25, 5.5));
        let pos = doors.first().copied().unwrap_or_else(|| {
            let xy = v.position.truncate() + fwd * (half.1 - 1.8) + right * (half.0 + 0.6);
            DVec3::new(xy.x, xy.y, v.position.z)
        });
        let pos = match self
            .world
            .as_ref()
            .and_then(|w| w.walk_height_near(pos.x, pos.y, v.position.z))
        {
            Some(z) if (z - pos.z).abs() < 2.0 => DVec3::new(pos.x, pos.y, z),
            _ => pos,
        };
        // facing away from the bus
        let away = (pos.truncate() - v.position.truncate()).dot(right).signum();
        let face = (right * away).x.atan2((right * away).y).to_degrees();
        let kind = Self::figure_kind(
            self.world.as_deref(),
            self.session.humans.as_mut(),
            &self.args.root,
            driver_ty,
        );
        // up beside the seat inside, facing where the driver looks, as in OMSI 2 - a second
        // press of the get-up key steps out (`step_out`). Only a bus with no standing place by the seat
        // puts the driver out of the side looked at (by a door there, else beside the cab):
        // with the camera turned, getting up pushed the driver out of the door (#1725).
        let look_yaw = self
            .camera
            .as_ref()
            .map(|c| c.yaw as f64)
            .unwrap_or(v.heading);
        let ly = look_yaw.to_radians();
        let look = DVec2::new(ly.sin(), ly.cos());
        let stand = self.session.humans.as_mut().and_then(|h| h.driver_stand(v));
        let seat_w = stand
            .and_then(|l| {
                self.session
                    .humans
                    .as_mut()
                    .and_then(|h| h.vehicle_cabin_world(v, l))
            })
            .unwrap_or(v.position);
        let side = look.dot(right);
        // a van's cab door by the seat (the W906): out of it, as a van driver gets out -
        // there is no standing room in such a cab, the driver who got up stood with their
        // head in the roof over the windscreen
        let cab_door = self
            .session
            .humans
            .as_mut()
            .and_then(|h| h.vehicle_cab_door(v));
        let outside = match (
            cab_door,
            stand.is_none() && side.abs() > 0.45,
            self.session.humans.as_mut(),
        ) {
            (Some(d), _, Some(_)) => outside_at(self.world.as_deref(), v, &others, d),
            (None, true, Some(h)) => {
                outside_spot(h, self.world.as_deref(), v, &others, side.signum(), seat_w)
            }
            _ => None,
        };
        let _ = face;
        let rear = v.active_cab.and_then(|k| {
            let ((from, xy), base) = (v.cab_exit(k, look)?, v.trailers[k].position.z);
            let z = self
                .world
                .as_ref()
                .and_then(|w| w.walk_height_near(xy.x, xy.y, base))
                .unwrap_or(base);
            Some((
                from,
                look_yaw,
                None,
                Some(Transit::walk(from, DVec3::new(xy.x, xy.y, z), None)),
            ))
        });
        // up from the seat where one stands beside it, and out (where there is room) on
        // foot: walked, not put down outside at once
        let (pos, face, inside, transit) = match (rear, outside, stand) {
            (Some(r), _, _) => r,
            (None, Some(o), Some(l)) => (
                seat_w,
                look_yaw,
                Some((BusId::Player, l)),
                Some(Transit::walk(seat_w, o, None)),
            ),
            (None, Some(o), None) => (pos, look_yaw, None, Some(Transit::walk(pos, o, None))),
            (None, None, Some(l)) => (seat_w, look_yaw, Some((BusId::Player, l)), None),
            (None, None, None) => (pos, look_yaw, None, None),
        };
        let mut f = OnFoot {
            pos,
            heading: face,
            vel: DVec2::ZERO,
            lift: 0.0,
            vz: 0.0,
            seat: None,
            inside,
            cam: FootCam::First,
            character: self.is_character(kind),
            orbit: orbit::Orbit::new(orbit::USUAL),
            wheel_rest: 0.0,
            yaw: face as f32,
            pitch: -8.0,
            eye: self.camera.as_ref().map(|c| c.position),
            eye_yaw: self.camera.as_ref().map(|c| c.yaw).unwrap_or(face as f32),
            lag: DVec3::ZERO,
            // (only with the bus standing: at speed the eyes have to stay with it)
            settle: if self
                .player
                .as_ref()
                .is_some_and(|p| p.vehicle.physics.velocity_kmh().abs() < 3.0)
            {
                1.0
            } else {
                0.0
            },
            view_before: if self.view == "foot" {
                "driver".into()
            } else {
                self.view.clone()
            },
            kind,
            face_seat: false,
            transit,
            arrive: None,
            kneel: false,
            crouch: 0.0,
            door_request: None,
            door_request_send: 0.0,
            footing: None,
            bus_turn: None,
            follow: Default::default(),
            gait: Default::default(),
        };
        f.start_view();
        self.session.on_foot = Some(f);
        self.view = "foot".into();
        let help = match crate::situation::key_name(&self.args.root, &self.input.game_keys, "get_up") {
            Some(k) => omsi_ui::i18n::tr_fill("On foot: W A S D walk, Shift runs, Space jumps, C kneels; the right mouse button turns the camera, the wheel zooms (all the way in: the eyes), F1 eyes / F2 from outside / F4 free camera, left Ctrl locks the mouse; G sits down (by the driver's place: back at the wheel), {key} steps out of the bus", &[("{key}", &k)]),
            None => omsi_ui::tr("On foot: W A S D walk, Shift runs, Space jumps, C kneels; the right mouse button turns the camera, the wheel zooms (all the way in: the eyes), F1 eyes / F2 from outside / F4 free camera, left Ctrl locks the mouse; G sits down (by the driver's place: back at the wheel)").into_owned(),
        };
        let help = if self.walks_as_character() {
            let help = match crate::situation::key_name(&self.args.root, &self.input.game_keys, "get_up") {
                Some(k) => omsi_ui::i18n::tr_fill("On foot: W A S D walk, Shift runs, C kneels, F4 free camera / F1 back, G sits down (by the driver's place: back at the wheel), {key} steps out of the bus", &[("{key}", &k)]),
                None => omsi_ui::tr("On foot: W A S D walk, Shift runs, C kneels, F4 free camera / F1 back, G sits down (by the driver's place: back at the wheel)").into_owned(),
            };
            format!(
                "{help}. {}",
                omsi_ui::tr(
                    "F2 follow camera / F3 from the front, E makes a gesture, Shift+E the peace sign"
                )
            )
        } else {
            help
        };
        self.service_msg = Some((help, 9.0));
    }

    /// The get-up key inside a bus: out by its nearest door, open or shut (getting up now
    /// stands the driver up inside, and a shut door kept them in).
    pub(crate) fn step_out(&mut self) {
        let Some(f) = self.session.on_foot.as_ref() else {
            return;
        };
        let Some((bus, _)) = f.inside else { return };
        let (pos, yaw) = (f.pos, f.yaw as f64);
        let spot = if bus == BusId::Player {
            // out of the side the walker looks at (else the side of the nearest door)
            let others: Vec<Obb> = {
                let own = self
                    .player
                    .as_ref()
                    .map(|p| p.vehicle.train_boxes())
                    .unwrap_or_default();
                self.vehicle_boxes(pos.truncate(), 30.0)
                    .into_iter()
                    .filter(|o| not_own(&own, o))
                    .collect()
            };
            match (self.player.as_ref(), self.session.humans.as_mut()) {
                (Some(p), Some(h)) => {
                    let v = &p.vehicle;
                    let hd = v.heading.to_radians();
                    let right = DVec2::new(hd.cos(), -hd.sin());
                    let ly = yaw.to_radians();
                    let look_side = DVec2::new(ly.sin(), ly.cos()).dot(right);
                    let near_side = h
                        .vehicle_doors(v)
                        .into_iter()
                        .min_by(|a, b| (*a - pos).length().total_cmp(&(*b - pos).length()))
                        .map(|d| (d - v.position).truncate().dot(right).signum())
                        .unwrap_or(1.0);
                    let first = if look_side.abs() > 0.3 {
                        look_side.signum()
                    } else {
                        near_side
                    };
                    outside_spot(h, self.world.as_deref(), v, &others, first, pos)
                        .or_else(|| outside_spot(h, self.world.as_deref(), v, &others, -first, pos))
                }
                _ => None,
            }
        } else {
            self.session.humans.as_ref().and_then(|h| {
                h.cabin_doors(bus)
                    .into_iter()
                    .map(|d| d.1)
                    .filter(|d| (*d - pos).truncate().length() < DOOR_OUT_REACH)
                    .min_by(|a, b| (*a - pos).length().total_cmp(&(*b - pos).length()))
            })
        };
        if let Some(d) = spot {
            let z = self
                .world
                .as_ref()
                .and_then(|w| w.walk_height_near(d.x, d.y, d.z))
                .unwrap_or(d.z);
            let f = self.session.on_foot.as_mut().unwrap();
            // (walked out, not put down outside)
            f.transit = Some(Transit::walk(f.pos, DVec3::new(d.x, d.y, z), None));
            f.vel = DVec2::ZERO;
        } else {
            self.service_msg = Some((
                "No door within reach here (or no room outside it): walk to a door first".into(),
                3.0,
            ));
        }
    }

    /// Esc → Remove this vehicle: the bus driven goes (its riders step out where they are)
    /// and the player stands beside where its driver's door was, on foot; another bus is
    /// taken by walking up to its driver's door (G), or placed from the menu.
    pub(crate) fn remove_driven_vehicle(&mut self) {
        if self.player.is_none() {
            self.service_msg = Some(("There is no vehicle to remove: you are on foot".into(), 3.0));
            return;
        }
        // where to stand: by the driver's door, else beside the cab
        let stand = {
            let p = self.player.as_ref().unwrap();
            let v = &p.vehicle;
            if self.session.humans.is_none() {
                let mut h =
                    crate::humans::Humans::new(&self.args.root, &mut self.gfx.sim_view.people);
                h.avatar_only = true;
                self.session.humans = Some(h);
            }
            let door = self
                .session
                .humans
                .as_mut()
                .and_then(|h| h.vehicle_driver_door(v));
            let h = v.heading.to_radians();
            let (fwd, right) = (DVec2::new(h.sin(), h.cos()), DVec2::new(h.cos(), -h.sin()));
            let half =
                v.ty.def
                    .bounding_box
                    .map(|b| (b[0] as f64 * 0.5, b[1] as f64 * 0.5 + b[4] as f64))
                    .unwrap_or((1.25, 5.5));
            let p = door.unwrap_or_else(|| {
                let xy = v.position.truncate() + fwd * (half.1 - 1.8) - right * (half.0 + 0.8);
                DVec3::new(xy.x, xy.y, v.position.z)
            });
            let z = self
                .world
                .as_ref()
                .and_then(|w| w.walk_height_near(p.x, p.y, p.z))
                .unwrap_or(p.z);
            (DVec3::new(p.x, p.y, z), v.heading)
        };
        if let Some(f) = self.session.on_foot.take() {
            if let Some(h) = self.session.humans.as_mut() {
                h.avatar_remove(AVATAR_KEY);
            }
            let _ = f;
        }
        let mut p = self.player.take().unwrap();
        if let (Some(a), Some(mut ss)) = (self.sound.audio.as_ref(), p.sounds.take()) {
            ss.stop_all(a);
        }
        if let (Some(w), Some(r), Some(scene)) = (
            self.world.clone(),
            self.renderer.as_ref(),
            self.scene.as_mut(),
        ) {
            if let Some(d) = p.driver.take() {
                d.release(&w, r, scene);
            }
            if let Some(h) = self.session.humans.as_mut() {
                h.evict(BusId::Player, &w);
            }
            w.release_vehicle(r, scene, p.render);
            for t in p.trailer_renders {
                w.release_vehicle(r, scene, t);
            }
        }
        let name = format!(
            "{} {}",
            p.vehicle.ty.def.manufacturer, p.vehicle.ty.def.type_name
        );
        self.start_on_foot(stand.0, stand.1);
        self.service_msg = Some((
            omsi_ui::i18n::tr_fill(
                "{} removed: you are on foot (Esc menu: Place a vehicle, or G at a bus's driver's door)",
                &[("{}", &name.trim())],
            ),
            6.0,
        ));
    }

    /// On foot at `pos` without a bus of one's own (the vehicle removed, or the session
    /// started as a pedestrian).
    pub(crate) fn start_on_foot(&mut self, pos: DVec3, heading: f64) {
        if self.session.humans.is_none() {
            let mut h = crate::humans::Humans::new(&self.args.root, &mut self.gfx.sim_view.people);
            h.avatar_only = true;
            self.session.humans = Some(h);
        }
        let kind = Self::figure_kind(
            self.world.as_deref(),
            self.session.humans.as_mut(),
            &self.args.root,
            None,
        );
        let mut f = OnFoot::at(pos, heading, kind);
        f.character = self.is_character(kind);
        f.start_view();
        self.session.on_foot = Some(f);
        self.view = "foot".into();
    }

    /// A placed vehicle whose driver's door (or cab) is within reach of `pos`: its index.
    fn placed_cab_near(&mut self, pos: DVec3) -> Option<usize> {
        let h = self.session.humans.as_mut()?;
        let mut best: Option<(usize, f64)> = None;
        for (k, q) in self.session.placed.iter().enumerate() {
            let v = &q.vehicle;
            let door = h
                .vehicle_driver_door(v)
                .or_else(|| h.driver_stand(v).and_then(|l| h.vehicle_cabin_world(v, l)));
            if let Some(d) = door {
                let dist = (d - pos).truncate().length();
                if dist < DOOR_REACH + 0.6 && best.map(|b| dist < b.1).unwrap_or(true) {
                    best = Some((k, dist));
                }
            }
        }
        best.map(|b| b.0)
    }

    /// Take the wheel of placed vehicle `k` (the one driven now, if any, stays placed).
    pub(crate) fn take_placed(&mut self, k: usize) {
        SeatCx::of(&mut self.parts()).take_placed(k);
    }

    /// Esc → Back to my bus: wherever the walker has got to, back at the wheel.
    pub(crate) fn back_to_bus(&mut self) {
        if self.session.on_foot.is_some() && self.player.is_some() {
            self.sit_at_the_wheel();
            self.service_msg = Some(("Back at the wheel".into(), 3.0));
        }
    }

    /// G by the driver's seat of another cab of the own train (the NF6D's rear cab, nearer
    /// than the front one's): walked in to it, then at that wheel. True when it did.
    fn walk_to_rear_cab(&mut self, pos: DVec3) -> bool {
        let Some(p) = self.player.as_ref() else {
            return false;
        };
        let Some((k, seat)) = p.vehicle.cab_near(pos, 3.8) else {
            return false;
        };
        let front = self.session.humans.as_mut().and_then(|h| {
            h.driver_stand(&p.vehicle)
                .and_then(|l| h.vehicle_cabin_world(&p.vehicle, l))
        });
        if front.is_some_and(|s| (s - pos).truncate().length() < (seat - pos).truncate().length()) {
            return false;
        }
        self.walk_in(seat - DVec3::new(0.0, 0.0, 0.45), Then::RearCab(k));
        true
    }

    /// In through the cab to the own bus's driver's place, walked, then at the wheel.
    fn walk_to_wheel(&mut self) {
        let to = self.player.as_ref().and_then(|p| {
            let v = &p.vehicle;
            let h = self.session.humans.as_mut()?;
            h.driver_stand(v).and_then(|l| h.vehicle_cabin_world(v, l))
        });
        match to {
            Some(to) => self.walk_in(to, Then::Wheel),
            None => {
                if let Some(p) = self.player.as_mut() {
                    seat_in_cab(p, None);
                }
                self.sit_at_the_wheel()
            }
        }
    }

    /// Walk from where the walker is to `to`, then `then`.
    fn walk_in(&mut self, to: DVec3, then: Then) {
        if let Some(f) = self.session.on_foot.as_mut() {
            f.transit = Some(Transit::walk_in(f.pos, to, then));
            f.seat = None;
            f.inside = None;
            f.vel = DVec2::ZERO;
        }
    }

    /// Back at the wheel of the own bus.
    fn sit_at_the_wheel(&mut self) {
        WheelCx::of(&mut self.parts()).sit_at_the_wheel();
    }

    /// G on foot: into a seat by the nearest door (the own bus's front door: the wheel),
    /// or up from the seat and out.
    pub(crate) fn use_seat(&mut self) {
        let Some(f) = self.session.on_foot.as_ref() else {
            return;
        };
        let Some(h) = self.session.humans.as_ref() else {
            return;
        };
        if let Some((bus, k)) = f.seat {
            // up beside the seat, inside the bus (out of it through a door, as the
            // passengers go)
            if let Some(l) = h.seat_stand(bus, k) {
                if let Some((w, hd)) = h.cabin_world(bus, l) {
                    let f = self.session.on_foot.as_mut().unwrap();
                    f.pos = w;
                    f.seat = None;
                    f.inside = Some((bus, l));
                    f.vel = DVec2::ZERO;
                    f.heading = hd;
                    return;
                }
            }
            // up, and out by the door nearest the seat
            let at = h.avatar_body(AVATAR_KEY).map(|b| b.0).unwrap_or(f.pos);
            let door = h
                .bus_doors(bus)
                .into_iter()
                .min_by(|a, b| (*a - at).length().total_cmp(&(*b - at).length()));
            let Some(door) = door else { return };
            let z = self
                .world
                .as_ref()
                .and_then(|w| w.walk_height_near(door.x, door.y, door.z))
                .unwrap_or(door.z);
            // out of the door, facing away from the bus
            let away = h
                .bus_center(bus)
                .map(|c| door.truncate() - c.truncate())
                .unwrap_or(DVec2::Y);
            let face = away.x.atan2(away.y).to_degrees();
            let f = self.session.on_foot.as_mut().unwrap();
            f.transit = Some(Transit::walk(at, DVec3::new(door.x, door.y, z), None));
            f.pos = at;
            f.seat = None;
            f.vel = DVec2::ZERO;
            f.heading = face;
            // (seen from outside the camera stays where the player has it)
            if f.cam != FootCam::Third {
                f.yaw = face as f32;
            }
            return;
        }
        let (pos, inside) = (f.pos, f.inside);
        let in_own = inside.is_some_and(|(bus, _)| bus == BusId::Player);
        if (in_own || inside.is_none()) && self.walk_to_rear_cab(pos) {
            return;
        }
        // inside a bus: the wheel of the own bus by the driver's place, else the free seat
        // nearest by
        if let Some((bus, _)) = inside {
            if bus == BusId::Player {
                let stand = self.player.as_ref().and_then(|p| {
                    self.session.humans.as_mut().and_then(|h| {
                        h.driver_stand(&p.vehicle)
                            .and_then(|l| h.vehicle_cabin_world(&p.vehicle, l))
                    })
                });
                if stand
                    .map(|s| (s - pos).truncate().length() < 2.5)
                    .unwrap_or(true)
                {
                    if let Some(p) = self.player.as_mut() {
                        seat_in_cab(p, None);
                    }
                    self.sit_at_the_wheel();
                    return;
                }
            }
            let Some(h) = self.session.humans.as_ref() else {
                return;
            };
            // (any bus: the own, a timetable bus, another player's)
            match h.seat_nearest(bus, pos, 2.5) {
                Some(k) => {
                    let f = self.session.on_foot.as_mut().unwrap();
                    f.seat = Some((bus, k));
                    f.inside = None;
                    f.face_seat = true;
                    f.vel = DVec2::ZERO;
                    f.kneel = false;
                }
                None => self.service_msg = Some(("No free seat near: walk up to one".into(), 3.0)),
            }
            return;
        }
        if let Some(id) = self.parked_cab_near(pos) {
            return self.ask_for_parked(id);
        }
        // at the cab of a vehicle one placed (or with no bus of one's own): its wheel
        if let Some(k) = self.placed_cab_near(pos) {
            let own_near = self
                .player
                .as_ref()
                .and_then(|p| {
                    self.session
                        .humans
                        .as_mut()
                        .and_then(|h| h.vehicle_driver_door(&p.vehicle))
                })
                .map(|d| (d - pos).truncate().length() < DOOR_REACH)
                .unwrap_or(false);
            if !own_near {
                let uid = self.session.placed[k].uid;
                let seat = {
                    let v = &self.session.placed[k].vehicle;
                    self.session
                        .humans
                        .as_mut()
                        .and_then(|h| h.driver_stand(v).and_then(|l| h.vehicle_cabin_world(v, l)))
                };
                match seat {
                    Some(to) => self.walk_in(to, Then::Placed(uid)),
                    None => self.take_placed(k),
                }
                return;
            }
        }
        // (the door by the driver's seat, not the first door of the list: next to it the
        // walker was put in the seat behind the driver)
        let own_front = self.player.as_ref().and_then(|p| {
            self.session
                .humans
                .as_mut()
                .and_then(|h| h.vehicle_driver_door(&p.vehicle))
        });
        let Some(h) = self.session.humans.as_ref() else {
            return;
        };
        if omsi_cfg::flags::OMSI_DEBUG_FOOT.is_set() {
            log::info!(
                "on foot at ({:.1}, {:.1}): G - own bus doors {:?}, a seat near: {:?}",
                pos.x,
                pos.y,
                h.bus_doors(BusId::Player)
                    .iter()
                    .map(|d| ((d.x * 10.0).round() / 10.0, (d.y * 10.0).round() / 10.0))
                    .collect::<Vec<_>>(),
                h.seat_near(pos, DOOR_REACH, None).map(|s| (s.bus, s.seat))
            );
        }
        if let Some(d) = own_front {
            if (d - pos).truncate().length() < DOOR_REACH {
                self.walk_to_wheel();
                return;
            }
        }
        // beside the own bus's cab, on either side (a bus without a door by its driver, or
        // one got out of on the other side): back at the wheel too
        let cab = self.player.as_ref().and_then(|p| {
            let v = &p.vehicle;
            let h = self.session.humans.as_mut()?;
            h.driver_stand(v).and_then(|l| h.vehicle_cabin_world(v, l))
        });
        if cab
            .map(|c| (c - pos).truncate().length() < 3.8)
            .unwrap_or(false)
        {
            self.walk_to_wheel();
            return;
        }
        // Another bus is got into through one of its open doors, on foot (G at an open door
        // steps in): never into a seat straight from the pavement, through its side.
        let Some(h) = self.session.humans.as_ref() else {
            return;
        };
        let mut door: Option<(BusId, glam::Vec3, f64)> = None;
        for bus in h.bus_ids_near(pos, 25.0) {
            for (inside, outside, _, open) in h.cabin_doors(bus) {
                let d = (outside.truncate() - pos.truncate()).length();
                if open && d < 1.4 && door.map(|x| d < x.2).unwrap_or(true) {
                    door = Some((bus, inside, d));
                }
            }
        }
        match door
            .and_then(|(bus, inside, _)| h.cabin_world(bus, inside).map(|w| (bus, inside, w.0)))
        {
            Some((bus, inside, w)) => {
                let f = self.session.on_foot.as_mut().unwrap();
                f.transit = Some(Transit::walk(f.pos, w, Some((bus, inside))));
                f.vel = DVec2::ZERO;
                f.lift = 0.0;
                f.vz = 0.0;
            }
            None => {
                self.service_msg = Some((
                    "Get in through an open door of the bus, then G by a seat sits down".into(),
                    4.0,
                ));
            }
        }
    }

    /// The keys on foot; true when the key was taken.
    pub(crate) fn foot_key(
        &mut self,
        code: KeyCode,
        pressed: bool,
        repeat: bool,
        ctrl: bool,
        shift: bool,
    ) -> bool {
        if self.session.on_foot.is_none() {
            return false;
        }
        let alt = self.input.keys.contains(&KeyCode::AltLeft)
            || self.input.keys.contains(&KeyCode::AltRight);
        // (left Ctrl with another key is a shortcut, not the mouse's lock)
        if pressed && code != KeyCode::ControlLeft {
            self.foot_tap_over();
        }
        match code {
            // the game's own keys stay (menu, pause, screenshots, chat)
            KeyCode::Escape | KeyCode::F12 | KeyCode::KeyV | KeyCode::Slash => false,
            KeyCode::KeyP if ctrl && shift => false,
            _ if omsi_input::actions::is_pause_key(
                &self.input.game_keys,
                code,
                shift,
                ctrl,
                alt,
                &self.input.own_keys,
            ) =>
            {
                false
            }
            KeyCode::F1 => {
                if pressed && !repeat {
                    if let Some(f) = self.session.on_foot.as_mut() {
                        f.see_from(FootCam::First);
                    }
                    self.view = "foot".into();
                }
                true
            }
            // from outside; of a figure seen by `orbit` F2 once more is back into the eyes, and
            // there is no F3 (that camera goes round to the front by itself)
            KeyCode::F2 | KeyCode::F3 => {
                if pressed && !repeat {
                    let to = match (code, self.session.on_foot.as_ref()) {
                        (KeyCode::F2, Some(f)) if f.character => Some(FootCam::Behind),
                        (KeyCode::F3, Some(f)) if f.character => Some(FootCam::Front),
                        (KeyCode::F2, Some(f)) if f.cam == FootCam::Third => Some(FootCam::First),
                        (KeyCode::F2, _) => Some(FootCam::Third),
                        _ => None,
                    };
                    if let Some(to) = to {
                        self.show_walker(to);
                    }
                }
                true
            }
            KeyCode::F4 => {
                if pressed && !repeat {
                    if let Some(f) = self.session.on_foot.as_mut() {
                        f.see_from(FootCam::Free);
                        f.vel = DVec2::ZERO;
                    }
                    self.view = "free".into();
                    self.cam.ego = false;
                }
                true
            }
            // the city map (Shift+M) and the navigator (Shift+N) go on foot as well (#705)
            KeyCode::KeyM if shift && !ctrl => {
                if pressed && !repeat {
                    if let Some(n) = self.menus.navigator.as_mut() {
                        n.toggle_map();
                    }
                }
                true
            }
            KeyCode::KeyN if shift && !ctrl => {
                if pressed && !repeat {
                    self.cycle_navigator();
                }
                true
            }
            // the free camera's keys are its own
            _ if self
                .session
                .on_foot
                .as_ref()
                .map(|f| f.cam == FootCam::Free)
                .unwrap_or(false) =>
            {
                false
            }
            KeyCode::KeyG => {
                if get_up_chord(&self.input.game_keys, ctrl, shift) {
                    return false;
                }
                if pressed && !repeat {
                    self.use_seat();
                }
                true
            }
            KeyCode::Space => {
                if let (true, false, Some(f)) = (pressed, repeat, self.session.on_foot.as_mut()) {
                    f.jump();
                }
                true
            }
            KeyCode::KeyE => {
                if pressed && !repeat {
                    self.gesture(shift);
                }
                true
            }
            KeyCode::KeyC => {
                if pressed && !repeat {
                    self.kneel();
                }
                true
            }
            // Roblox's shift lock (Shift runs here): the mouse turns the view with no button
            // held, and the body looks where the view does. On the key's way up, when it was
            // pressed alone: Ctrl is half of other shortcuts too.
            // (the camera of `orbit` alone has it)
            KeyCode::ControlLeft if self.walks_as_character() => true,
            KeyCode::ControlLeft => {
                let held = self.input.keys.len();
                // (under a map or a chat line that has the mouse it changes nothing unseen)
                if !self.foot_has_mouse() {
                    self.foot_tap_over();
                } else if let Some(f) = self.session.on_foot.as_mut() {
                    if pressed && !repeat {
                        f.orbit.lock_tap = Some(held);
                    } else if !pressed && f.orbit.lock_tap.take().is_some() {
                        f.orbit.lock = !f.orbit.lock;
                        let msg = if f.orbit.lock {
                            "The mouse turns the camera: left Ctrl lets it go"
                        } else {
                            "The mouse is free"
                        };
                        self.service_msg = Some((msg.into(), 2.5));
                    }
                }
                true
            }
            // everything else is the walker's, not the bus's (no switch is worked from the
            // pavement)
            _ => true,
        }
    }

    /// The walker is a figure with a skeleton of its own (`HumanType::character`): one to look
    /// at, and that makes gestures.
    fn walks_as_character(&self) -> bool {
        self.session.on_foot.as_ref().is_some_and(|f| f.character)
    }

    /// Whether the figure `kind` (`figure_kind`) is one of those.
    fn is_character(&self, kind: u64) -> bool {
        self.session.humans.as_ref().is_some_and(|h| {
            h.types
                .get(kind as usize % h.types.len().max(1))
                .is_some_and(|t| t.character.is_some())
        })
    }

    /// The player has chosen another figure of their own (the setting `player_figure`): at the
    /// wheels of their vehicles and on foot at once. The others in a LAN game see it with the
    /// next message about this player.
    pub(crate) fn change_player_figure(&mut self) {
        let (Some(w), Some(r), Some(scene)) =
            (self.world.clone(), self.renderer.as_ref(), self.scene.as_mut())
        else {
            return;
        };
        for p in self.player.iter_mut().chain(self.session.placed.iter_mut()) {
            renew_driver(p, &w, r, scene);
        }
        if self.session.on_foot.is_none() {
            return;
        }
        let kind =
            Self::figure_kind(Some(&*w), self.session.humans.as_mut(), &self.args.root, None);
        let character = self.is_character(kind);
        if let Some(f) = self.session.on_foot.as_mut().filter(|f| f.kind != kind) {
            f.change_figure(kind, character);
            // (made again, as the new one, by the next tick)
            if let Some(h) = self.session.humans.as_mut() {
                h.avatar_remove(AVATAR_KEY);
            }
        }
    }

    /// F2, F3: the walker seen from behind, from the front.
    fn show_walker(&mut self, cam: FootCam) {
        let Some(f) = self.session.on_foot.as_mut() else {
            return;
        };
        f.see_from(cam);
        self.view = "foot".into();
        // (the wheel moves this camera: what it narrowed the eyes' view to is not kept)
        self.cam.view_zoom.remove("foot");
    }

    /// E on foot: a gesture that suits what the walker does, with Shift the peace sign. Only a
    /// figure with a skeleton of its own (`HumanType::character`) makes any.
    fn gesture(&mut self, peace: bool) {
        let Some(id) = self
            .session
            .humans
            .as_ref()
            .and_then(|h| h.avatars.get(&AVATAR_KEY))
        else {
            return;
        };
        let ask = if peace {
            Ask::Named("idle_peace".into())
        } else {
            Ask::Any
        };
        self.gfx.sim_view.people.ask(*id, ask);
    }

    /// C on foot (or the screen's button): down on the knees for a picture from low down, or
    /// up again (#1148).
    pub(crate) fn kneel(&mut self) {
        let Some(f) = self.session.on_foot.as_mut() else {
            return;
        };
        if f.toggle_kneel() {
            let msg = match (f.kneel, crate::platform::touch_controls()) {
                (true, false) => "Kneeling: C (or Space) stands up again",
                (true, true) => "Kneeling: the button again stands up",
                (false, _) => "Standing",
            };
            self.service_msg = Some((msg.into(), 2.5));
        }
    }

    /// Turn the walker's view (right mouse button, arrows).
    pub(crate) fn foot_look(&mut self, dx: f32, dy: f32) {
        if let Some(f) = self.session.on_foot.as_mut() {
            f.look(dx, -dy);
        }
    }

    /// The bus the player on foot is in (standing or sitting), if any.
    pub(crate) fn foot_bus(&self) -> Option<BusId> {
        let f = self.session.on_foot.as_ref()?;
        f.seat.map(|s| s.0).or(f.inside.map(|i| i.0))
    }

    /// The pose other players see of this one on foot (None at the wheel).
    pub(crate) fn walker_pose(&self) -> Option<omsi_net::Walker> {
        let f = self.session.on_foot.as_ref()?;
        // aboard a player's bus (ours or another's): where in it, so that the others draw
        // us in that bus as it drives
        let my_id = self.net.lan.as_ref().map(|l| l.my_id).filter(|i| *i != 0);
        let owner = |b: BusId| match b {
            BusId::Player => my_id,
            BusId::Ai(x) => crate::humans::remote_bus_player(x),
        };
        let aboard = match (f.seat, f.inside) {
            (Some((b, k)), _) => owner(b).map(|o| omsi_net::Aboard {
                owner: o,
                local: self
                    .session
                    .humans
                    .as_ref()
                    .and_then(|h| h.seat_stand(b, k))
                    .map(|l| l.to_array())
                    .unwrap_or_default(),
                seat: Some(k as u16),
            }),
            (None, Some((b, l))) => owner(b).map(|o| omsi_net::Aboard {
                owner: o,
                local: l.to_array(),
                seat: None,
            }),
            _ => None,
        };
        // (the way it goes, which is not where the body faces when it steps sideways)
        let course = if f.vel.length() > 0.05 {
            f.vel.x.atan2(f.vel.y).to_degrees() as f32
        } else {
            f.heading as f32
        };
        // Resolve the walker's current world position while aboard a moving bus.
        let pos = self
            .session
            .humans
            .as_ref()
            .and_then(|h| {
                let (bus, local) = match (f.seat, f.inside) {
                    (Some((b, k)), _) => (b, h.seat_floor(b, k)?),
                    (None, Some((b, l))) => (b, l),
                    _ => return None,
                };

                h.cabin_world(bus, local).map(|(at, _)| at)
            })
            .filter(|at| at.is_finite())
            .unwrap_or(f.pos);
        Some(omsi_net::Walker {
            x: pos.x,
            y: pos.y,
            z: pos.z + f.lift,
            heading: f.heading as f32,
            speed: f.vel.length() as f32,
            course,
            seated: f.seat.is_some(),
            aboard,
        })
    }

    /// The player's figure on foot: `driver`, the figure at the wheel, else the player's
    /// own or the one the map gives their driver (`player_type`) - the same clothes in and out of the
    /// bus, here and in the other players' games -, else a passenger fixed by the install.
    pub(crate) fn figure_kind(
        world: Option<&crate::scene::World>,
        humans: Option<&mut Humans>,
        root: &std::path::Path,
        driver: Option<Arc<HumanType>>,
    ) -> u64 {
        let ty = driver.or_else(|| world.and_then(crate::driver::player_type));
        match (ty, humans) {
            (Some(t), Some(h)) => {
                // (the map's own list of people first: it takes the place of everybody
                // installed, and an index from before it would be a passenger's)
                if let Some(w) = world {
                    h.use_map_humans(&*w.data());
                }
                h.type_index(t) as u64
            }
            _ => root.to_string_lossy().len() as u64 * 7 + 3,
        }
    }
}

crate::app::stage_ctx!(
    /// Taking the wheel of a placed vehicle: its part of the game.
    SeatCx {
        reads: [sound],
        writes: [people, player, ui, view]
    }
);

crate::app::stage_ctx!(
    /// Back at the own bus's wheel: its part of the game.
    WheelCx {
        reads: [player],
        writes: [people, ui, view]
    }
);

crate::app::stage_ctx!(
    /// The on-foot stage's part of the game: the walker, the other players' walkers.
    OnFootCx {
        reads: [input, clock, world, traffic, sound, perf],
        writes: [people, player, ui, view, gfx, net]
    }
);

impl SeatCx<'_, '_> {
    fn take_placed(self, k: usize) {
        take_placed(
            k,
            self.player,
            self.people,
            self.view,
            self.ui,
            self.sound,
            self.common.settings,
        );
    }
}

impl WheelCx<'_, '_> {
    fn sit_at_the_wheel(self) {
        sit_at_the_wheel(self.people, self.view, self.ui, self.player);
    }
}

/// The player's figure at the wheel of `p` made anew, as the one chosen now.
pub(crate) fn renew_driver(
    p: &mut crate::player::Player,
    world: &crate::scene::World,
    renderer: &omsi_render::Renderer,
    scene: &mut omsi_render::Scene,
) {
    if let Some(old) = p.driver.take() {
        old.release(world, renderer, scene);
        p.driver = crate::driver::DriverFigure::new_player(world, renderer, scene, &p.vehicle);
    }
}

/// Whether box `o` is none of `own` (the boxes of the walker's own train,
/// `VehicleInstance::train_boxes`): only the others stand in the way of stepping out.
fn not_own(own: &[Obb], o: &Obb) -> bool {
    own.iter().all(|w| (w.center - o.center).length() > 0.01)
}

/// The boxes of the vehicles within `r` of `at`: the own bus, the traffic, the other players'
/// buses, each with the parts coupled behind it.
pub(crate) fn vehicle_boxes(
    at: DVec2,
    r: f64,
    player: Option<&crate::player::Player>,
    placed: &[crate::player::Player],
    traffic: Option<&crate::traffic::Traffic>,
    others: &crate::lan::LanGame,
) -> Vec<Obb> {
    let mut boxes = Vec::new();
    each_vehicle(player, placed, traffic, others, |v| {
        boxes.extend(
            v.train_boxes()
                .into_iter()
                .filter(|o| (o.center - at).length() <= r),
        );
    });
    boxes
}

/// Every vehicle there is: the own bus, the placed ones, the traffic, the other players' buses.
fn each_vehicle(
    player: Option<&crate::player::Player>,
    placed: &[crate::player::Player],
    traffic: Option<&crate::traffic::Traffic>,
    others: &crate::lan::LanGame,
    mut add: impl FnMut(&omsi_sim::VehicleInstance),
) {
    if let Some(p) = player {
        add(&p.vehicle);
    }
    // (and the vehicles one placed: walked through before)
    for q in placed {
        add(&q.vehicle);
    }
    if let Some(t) = traffic {
        for c in &t.cars {
            add(&c.vehicle);
        }
    }
    for rm in others.remotes.values() {
        add(rm.vehicle());
    }
}

/// One frame on foot: the walk, the avatar, the camera.
pub(crate) fn tick(cx: &mut OnFootCx, dt: f32) {
    // walked in to a driver's place: at the wheel now
    match cx.people.on_foot.as_mut().and_then(|f| f.arrive.take()) {
        Some(Then::Wheel) if cx.player.player.is_some() => {
            if let Some(p) = cx.player.player.as_mut() {
                seat_in_cab(p, None);
            }
            sit_at_the_wheel(cx.people, cx.view, cx.ui, cx.player);
            *cx.ui.service_msg = Some(("Back at the wheel".into(), 2.0));
            return;
        }
        Some(Then::RearCab(k)) if cx.player.player.is_some() => {
            if let Some(p) = cx.player.player.as_mut() {
                seat_in_cab(p, Some(k));
            }
            sit_at_the_wheel(cx.people, cx.view, cx.ui, cx.player);
            *cx.ui.service_msg = Some((
                omsi_ui::tr("At the wheel in the other cab").into_owned(),
                2.5,
            ));
            return;
        }
        Some(Then::Placed(uid)) => {
            if let Some(k) = cx.player.placed.iter().position(|q| q.uid == uid) {
                take_placed(
                    k,
                    cx.player,
                    cx.people,
                    cx.view,
                    cx.ui,
                    cx.sound,
                    cx.common.settings,
                );
                return;
            }
        }
        _ => {}
    }
    let Some(mut f) = cx.people.on_foot.take() else {
        omsi_sim::human::drone::set_player(Default::default());
        return;
    };
    let dt64 = dt as f64;
    f.ease_crouch(dt);
    f.wheel_rest = (f.wheel_rest - dt).max(0.0);
    // (a shortcut with Ctrl that never came by `foot_key`)
    if f.orbit.lock_tap.is_some_and(|held| cx.input.keys.len() > held) {
        f.orbit.lock_tap = None;
    }
    let shift =
        cx.input.keys.contains(&KeyCode::ShiftLeft) || cx.input.keys.contains(&KeyCode::ShiftRight);
    let ctrl = cx.input.keys.contains(&KeyCode::ControlLeft)
        || cx.input.keys.contains(&KeyCode::ControlRight);
    let alt =
        cx.input.keys.contains(&KeyCode::AltLeft) || cx.input.keys.contains(&KeyCode::AltRight);
    let modifier = omsi_content::input::chord(shift, ctrl, alt);
    let key = |k: KeyCode| {
        cx.input.keys.contains(&k)
            && !omsi_input::keys::dik_code(k).is_some_and(|scan| {
                cx.input.game_keys.iter().any(|b| {
                    b.action == "pax_door_request"
                        && crate::input_script::binding_is_key(
                            b,
                            k,
                            scan,
                            modifier & !omsi_input::keys::own_modifier_bit(k),
                        )
                })
            })
    };
    let turn = key(KeyCode::ArrowRight) as i32 - key(KeyCode::ArrowLeft) as i32;
    let tilt = key(KeyCode::ArrowUp) as i32 - key(KeyCode::ArrowDown) as i32;
    if turn != 0 || tilt != 0 {
        let (across, up) = orbit::ARROWS;
        f.look(turn as f32 * across * dt, tilt as f32 * up * dt);
    }
    // the seat's bus went away (out of range): up where the seat was
    if let (Some((bus, _)), Some(h)) = (f.seat, cx.people.humans.as_ref()) {
        if !h.bus_here(bus) {
            f.seat = None;
        }
    }
    if let (Some((bus, _)), Some(h)) = (f.inside, cx.people.humans.as_ref()) {
        // (the own bus is there while there is one: the people's list of buses is
        // filled at their next tick, not yet in the frame the player got up)
        if !h.bus_here(bus) && !(bus == BusId::Player && cx.player.player.is_some()) {
            f.inside = None;
        }
    }
    let free = f.cam == FootCam::Free;
    let third = f.cam == FootCam::Third;
    if !*cx.clock.paused {
        f.transit_step(dt);
    }
    if f.seat.is_none() && !*cx.clock.paused && !free && f.transit.is_none() {
        // where the keys go, as the camera looks
        let y = (f.yaw as f64).to_radians();
        let (fwd, right) = (DVec2::new(y.sin(), y.cos()), DVec2::new(y.cos(), -y.sin()));
        let mut dir = DVec2::ZERO;
        if key(KeyCode::KeyW) {
            dir += fwd;
        }
        if key(KeyCode::KeyS) {
            dir -= fwd;
        }
        if key(KeyCode::KeyD) {
            dir += right;
        }
        if key(KeyCode::KeyA) {
            dir -= right;
        }
        let run = key(KeyCode::ShiftLeft) || key(KeyCode::ShiftRight);
        // (out of the eyes, and with the mouse locked to the view, the body faces where they
        // look; seen from outside where it goes)
        let faces = !f.cam.follows() && !(third && !f.orbit.lock);
        let go = walk::Go {
            way: dir.normalize_or_zero(),
            run,
            face: faces.then_some(f.yaw as f64),
        };
        let (player, placed, traffic, others) = (
            cx.player.player.as_ref(),
            &cx.player.placed[..],
            cx.traffic.traffic.as_ref(),
            &cx.net.remotes,
        );
        let vehicles =
            |at: DVec2, r: f64| vehicle_boxes(at, r, player, placed, traffic, others);
        let on = walk::Around {
            world: cx.world.world.as_deref(),
            humans: cx.people.humans.as_ref(),
            paths: traffic.map(|t| &t.net),
            vehicles: &vehicles,
        };
        f.walk(&go, &on, dt);
    }
    // the avatar (drawn whenever the picture is not out of its own eyes)
    // (and whenever the photo mode's camera has flown out of its head)
    let flown = cx.ui.photo.is_some()
        && cx.view.camera.as_ref().is_some_and(|c| {
            let head = f.eye_aboard().unwrap_or(f.pos + DVec3::Z * 1.5);
            (c.position - head).length() > 0.9
        });
    let seen = |f: &OnFoot| {
        free || flown || (f.cam.follows() && !f.follow.too_near()) || (third && f.orbit.shown)
    };
    let show = seen(&f);
    if let (Some(h), Some(w), Some(r), Some(scene)) = (
        cx.people.humans.as_mut(),
        cx.world.world.as_ref(),
        cx.gfx.renderer.as_ref(),
        cx.gfx.scene.as_mut(),
    ) {
        f.present(
            h,
            w,
            r,
            scene,
            &mut cx.gfx.gfx.sim_view.people,
            show,
            cx.view.camera.as_ref(),
        );
    }
    f.sit_down(cx.people.humans.as_ref(), dt);
    // riding, the view is fixed to the bus, not to the world: it turns with the bus (the
    // walker's own look stays an offset from the bus's heading)
    let riding = f.inside.or_else(|| {
        f.seat
            .and_then(|(b, k)| cx.people.humans.as_ref()?.seat_floor(b, k).map(|l| (b, l)))
    });
    let bus_heading = riding.and_then(|(b, l)| {
        cx.people
            .humans
            .as_ref()?
            .cabin_world(b, l)
            .map(|(_, h)| (b, h))
    });
    turn_with_bus(&mut f, bus_heading);
    if f.cam.follows() {
        // (placed for every picture, see `App::foot_camera`)
        f.settle = 0.0;
        f.eye = None;
    }
    // the camera, from outside or out of the eyes (the free camera moves by itself)
    let body = cx
        .people
        .humans
        .as_ref()
        .and_then(|h| h.avatar_body(AVATAR_KEY));
    if third {
        third::camera(&mut f, cx, body, dt64);
    } else {
        f.orbit.leave();
    }
    let show = seen(&f);
    if let Some(h) = cx.people.humans.as_mut() {
        h.avatar_show(AVATAR_KEY, show);
    }
    omsi_sim::human::drone::set_player(omsi_sim::human::drone::PlayerFoot {
        kneel: f.crouch,
        lift: f.lift as f32,
        rise: f.vz as f32,
        camera: cx.view.camera.as_ref().filter(|_| show).map(|c| c.position),
        feet: Some(f.pos + DVec3::new(0.0, 0.0, f.lift)),
        heading: f.heading,
        ..Default::default()
    });
    if let (Some(cam), true) = (cx.view.camera.as_mut(), f.cam == FootCam::First) {
        let eye = body
            .map(|b| b.2)
            .unwrap_or(f.pos + DVec3::new(0.0, 0.0, 1.62 + f.lift))
            + f.eye_drop();
        let y = (f.yaw as f64).to_radians();
        let (want, want_yaw, want_pitch) = (eye + DVec3::new(y.sin(), y.cos(), 0.0) * 0.08, f.yaw, f.pitch);
        // just got up: 4 per second at first (a glide out of the cab's camera), then up to
        // the walk's 18 over the second
        let settling = f.settle > 0.0;
        f.settle = (f.settle - dt).max(0.0);
        let u = (1.0 - f.settle as f64).clamp(0.0, 1.0);
        let ease = u * u * (3.0 - 2.0 * u);
        let rate = 4.0 + 14.0 * ease;
        let k = 1.0 - (-dt64 * rate).exp();
        // across the ground the eyes follow the head closely; up and down a kerb, a step
        // or a bus's stair they glide (a third of a second), as eyes do on a person's
        // stride, so that the picture does not jump with each step the legs take
        let k_up = 1.0 - (-dt64 * (4.0 + 6.0 * ease)).exp();
        let at = match f.eye {
            Some(e) if (e - want).length() < 60.0 => {
                let d = want - e;
                DVec3::new(
                    e.x + d.x * k,
                    e.y + d.y * k,
                    e.z + d.z
                        * if f.inside.is_some() || f.seat.is_some() {
                            k
                        } else {
                            k_up
                        },
                )
            }
            _ => want,
        };
        f.eye = Some(at);
        // (what the glide is still behind by is kept while it lasts and let go of after:
        // `foot_after_humans` puts the eyes on the head from then on, and without this
        // the last bit of the way was one jump)
        keep_lag(&mut f, settling, at - want, dt64);
        let dy = ((want_yaw - f.eye_yaw + 540.0).rem_euclid(360.0)) - 180.0;
        f.eye_yaw = (f.eye_yaw + dy * k as f32).rem_euclid(360.0);
        cam.position = at;
        cam.yaw = f.eye_yaw;
        cam.pitch += (want_pitch - cam.pitch) * k as f32;
        // (the cab's camera leans with the bus: the lean goes out of the picture with the
        // rest of the glide)
        cam.roll += (0.0 - cam.roll) * k as f32;
    }
    if omsi_cfg::flags::OMSI_DEBUG_FOOT.is_set() && (cx.perf.total_frames % 30 == 0) {
        let body = cx
            .people
            .humans
            .as_ref()
            .and_then(|h| h.avatar_body(AVATAR_KEY));
        log::info!(
            "foot: inside {:?} eye {:?} pos ({:.2}, {:.2}, {:.2}) heading {:.0} yaw {:.0} vel ({:.2}, {:.2}) lift {:.2} seat {:?} cam {:?} cam_pos {:?} cam_yaw {:.0} body {:?}",
            f.inside,
            body.map(|b| b.2),
            f.pos.x,
            f.pos.y,
            f.pos.z,
            f.heading,
            f.yaw,
            f.vel.x,
            f.vel.y,
            f.lift,
            f.seat,
            f.cam,
            cx.view.camera.as_ref().map(|c| c.position),
            cx.view.camera.as_ref().map(|c| c.yaw).unwrap_or(0.0),
            body
        );
    }
    *cx.people.on_foot = Some(f);
}

/// Other players on foot: their avatars.
pub(crate) fn remote_walkers(cx: &mut OnFootCx) {
    draw_remote_walkers(
        &cx.common.args.root,
        &cx.net.remotes,
        cx.net.lan.as_ref(),
        cx.people.humans,
        (cx.world.world.as_deref(), cx.gfx.renderer.as_ref(), cx.gfx.scene.as_mut()),
        &mut cx.gfx.gfx.sim_view,
        &mut cx.net.remote_walkers,
    );
}

/// The avatars of the players of `remotes` and `lan` who are on foot; `drawn`: who had one the
/// frame before, as what.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_remote_walkers(
    root: &std::path::Path,
    remotes: &crate::lan::LanGame,
    lan: Option<&omsi_net::LanSession>,
    humans: &mut Option<Humans>,
    (world, renderer, scene): (
        Option<&crate::scene::World>,
        Option<&omsi_render::Renderer>,
        Option<&mut omsi_render::Scene>,
    ),
    sim_view: &mut crate::view_sync::SimView,
    drawn: &mut Vec<(u32, u64)>,
) {
    let mut walkers: Vec<(
        u32,
        Option<omsi_net::Walker>,
        String,
        Option<Arc<HumanType>>,
    )> = remotes
        .remotes
        .iter()
        .map(|(id, r)| {
            (
                *id,
                r.last.walker,
                r.last.figure.clone(),
                sim_view.lan.figure_type(*id),
            )
        })
        .collect();
    // A player who deletes their vehicle still has a walker in the session.
    if let Some(lan) = lan {
        walkers.extend(
            omsi_lan::game::walkers_without_remote(remotes, lan).map(|pose| {
                (
                    pose.id,
                    pose.walker,
                    pose.figure.clone(),
                    sim_view.lan.figure_type(pose.id),
                )
            }),
        );
    }
    if walkers.iter().all(|w| w.1.is_none()) && drawn.is_empty() {
        return;
    }
    if walkers.iter().any(|w| w.1.is_some()) && humans.is_none() {
        let mut h = Humans::new(root, &mut sim_view.people);
        h.avatar_only = true;
        *humans = Some(h);
    }
    let (Some(h), Some(w), Some(r), Some(scene)) = (humans.as_mut(), world, renderer, scene) else {
        return;
    };
    let my_id = lan.map(|l| l.my_id).unwrap_or(0);
    // (as in `figure_kind`)
    h.use_map_humans(&*w.data());
    let mut now = Vec::new();
    for (id, wk, figure, at_wheel) in walkers {
        let Some(wk) = wk else { continue };
        // (the way it goes: an older game sends none, then its facing)
        let hh = (if wk.course.is_finite() {
            wk.course
        } else {
            wk.heading
        } as f64)
            .to_radians();
        // the figure they are drawn as at their wheel: their own, as their game draws
        // them, or the one of the map's drivers that stands in for it here - not a
        // passenger picked by their id, who got off the bus in someone else's clothes
        let kind = at_wheel
            .or_else(|| {
                omsi_net::human_path(&figure)
                    .and_then(|rel| crate::driver::figure_file(root, &rel))
                    .and_then(|p| crate::driver::cached_type(&p))
            })
            // (on foot with no bus: the map's driver their bus would get here)
            .or_else(|| crate::driver::driver_type(w, 1000 + id as u64))
            .map(|t| h.type_index(t) as u64)
            .unwrap_or(id as u64 * 13 + 5);
        // (the figure is chosen when the avatar is made: one that changed - their INFO
        // naming theirs after the first steps - makes it again)
        if drawn
            .iter()
            .any(|&(i, k)| i == id && k != kind)
        {
            h.avatar_remove(REMOTE_KEY + id);
        }
        // aboard a player's bus (ours, or a third player's): in that bus's frame as it
        // is drawn here, on its seat or its floor
        let aboard = wk.aboard.and_then(|a| {
            let bus = if a.owner == my_id {
                BusId::Player
            } else {
                BusId::Ai(crate::humans::remote_bus_id(a.owner))
            };
            let (at, bh) = h.cabin_world(bus, glam::Vec3::from(a.local))?;
            Some((bus, a.seat, at, bh))
        });
        let cmd = match aboard {
            Some((bus, Some(k), at, _)) => AvatarCmd {
                pos: at,
                heading: wk.heading as f64,
                vel: DVec2::ZERO,
                lift: 0.0,
                seat: Some((bus, k as usize)),
                floor: Some(at.z),
                aboard: None,
            },
            Some((bus, None, at, _)) => AvatarCmd {
                pos: at,
                heading: wk.heading as f64,
                vel: DVec2::new(hh.sin(), hh.cos()) * wk.speed as f64,
                lift: 0.0,
                seat: None,
                floor: Some(at.z),
                aboard: wk.aboard.map(|a| (bus, glam::Vec3::from(a.local))),
            },
            // (sitting in a bus that is not a player's: not drawn - its seat is not known)
            None if wk.seated => continue,
            None => AvatarCmd {
                pos: DVec3::new(wk.x, wk.y, wk.z),
                heading: wk.heading as f64,
                vel: DVec2::new(hh.sin(), hh.cos()) * wk.speed as f64,
                lift: 0.0,
                seat: None,
                floor: w
                    .walk_height(wk.x, wk.y)
                    .filter(|g| wk.z > g + 0.25)
                    .map(|_| wk.z),
                aboard: None,
            },
        };
        h.avatar(REMOTE_KEY + id, w, cmd, kind);
        crate::view_sync::apply_people(h, &mut sim_view.people, w, r, scene);
        if !drawn.iter().any(|&(i, _)| i == id) {
            log::info!(
                "LAN: player {id} got up and walks at ({:.1}, {:.1})",
                wk.x,
                wk.y
            );
        }
        now.push((id, kind));
    }
    for (id, _) in std::mem::take(drawn) {
        if !now.iter().any(|&(i, _)| i == id) {
            h.avatar_remove(REMOTE_KEY + id);
        }
    }
    *drawn = now;
}

/// How far in from the bus's walls (m) the eyes have to be to hear the cab alone: about the
/// stride from the doorway's step onto the floor.
const CAB_SOUND_DEPTH: f32 = 0.4;

/// Seconds the sound takes to follow the eyes in or out (a camera eased onto the head can
/// still jump a little).
const CAB_SOUND_EASE: f32 = 0.12;

/// How far `eye` is inside the bodies of `v` - the front part's `[boundingbox]` and its
/// coupled parts' -, 0 at or outside the walls, 1 from `CAB_SOUND_DEPTH` in.
fn inside_amount(v: &omsi_sim::VehicleInstance, eye: DVec3) -> f32 {
    let depth = |bb: Option<[f32; 6]>, xf: glam::Mat4| -> f32 {
        let Some(bb) = bb else { return f32::MIN };
        let at = xf.inverse().transform_point3(eye.as_vec3());
        let d = at - glam::Vec3::new(bb[3], bb[4], bb[5]);
        (bb[0] * 0.5 - d.x.abs())
            .min(bb[1] * 0.5 - d.y.abs())
            .min(bb[2] * 0.5 - d.z.abs())
    };
    let mut deepest = depth(v.ty.def.bounding_box, v.world_transform());
    for t in &v.trailers {
        deepest = deepest.max(depth(t.ty.def.bounding_box, t.world_transform()));
    }
    (deepest / CAB_SOUND_DEPTH).clamp(0.0, 1.0)
}

impl App {
    /// How far the walker's eyes are inside the player's own bus, for its sound and the
    /// traffic's (`omsi_audio::soundset::set_cab_amount`): stepping in through a door the
    /// street fades into the cab by how far in the eyes are, instead of switching at the
    /// moment the feet are on the floor. 1 on a seat of it; None while nobody walks about
    /// it (in the driver's seat, in the free camera, in another bus).
    pub(crate) fn foot_sound_amount(&mut self, dt: f32) -> Option<f32> {
        let want = match (
            self.view.as_str(),
            self.player.as_ref(),
            self.session.on_foot.as_ref(),
            self.camera.as_ref(),
        ) {
            ("foot", Some(p), Some(f), Some(cam)) => match (f.seat, f.inside) {
                (Some((BusId::Player, _)), _) => Some(1.0),
                (Some(_), _) | (None, Some((BusId::Ai(_), _))) => None,
                _ => Some(inside_amount(&p.vehicle, cam.position)),
            },
            _ => None,
        };
        let now = want.map(|w| match self.sound.foot_in {
            Some(was) => was + (w - was) * (1.0 - (-dt.max(0.0) / CAB_SOUND_EASE).exp()),
            None => w,
        });
        self.sound.foot_in = now;
        now
    }
}

fn get_up_chord(game: &[omsi_content::KeyBinding], ctrl: bool, shift: bool) -> bool {
    use omsi_content::input::{KEY_ALT, KEY_CTRL, KEY_SHIFT};
    let want = if ctrl { KEY_CTRL } else { 0 } | if shift { KEY_SHIFT } else { 0 };
    want != 0
        && game.iter().any(|b| {
            b.action.eq_ignore_ascii_case("get_up")
                && b.scan_code == 34
                && b.modifier & (KEY_CTRL | KEY_SHIFT | KEY_ALT) == want
        })
}

#[cfg(test)]
pub(crate) mod tests;
#[cfg(all(test, windows))]
mod mouse_tests;
