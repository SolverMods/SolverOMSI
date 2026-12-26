//! The driver of the player's bus: a person on the bus's `[drivpos]` with both hands on the
//! steering wheel, turning it as the wheel turns - seen from outside, from the passengers'
//! places and in the mirrors, left out of the driver's own view (the cab view shows him
//! only in the mirrors, as OMSI does).
//!
//! OMSI keeps driver figures of its own among the people (`Humans/*/..._driver.hum`, which
//! the passenger crowd leaves out). The wheel is the mesh the model turns with
//! `Axle_Steering_*` by a large factor (the LiAZ's -1680, the MANs' 1450); its turning axis
//! is its `[newanim]` origin frame, its rim the farthest ring of its vertices round that
//! axis and its centre the middle of that ring on the axis (the origin is often the foot of
//! the column: the Urbino's lies 12 cm under the hub, and the hands held the air under and
//! past the rim). Both hands hold the rim at ten to two, closed round it in fists whose
//! wrists continue the forearms (the hand turned onto a fixed frame on the rim bent the
//! wrists sharply), and turn with it, the wheel's angle read from its own animation
//! variable. Turned out of its reach a hand lets go and takes the rim again further back
//! while the other holds on, as drivers shuffle a bus's wheel through their hands; held
//! still, the wheel gets the hands back at their rest. (Before, the hands stopped at the
//! end of a small range and the rim slid on through them: the wheel seemed to turn by
//! itself under hands frozen in the air.)
//!
//! Manual buses also get their gear lever worked by the driver (`find_shifter`). The lever is
//! the mesh near the seat that a gear/shift/"Antrieb" variable animates (or, failing that, one whose
//! file name says so; `OMSI_DRIVER_SHIFTER=<part of a variable or file name>` forces it); its
//! knob is the far end of the mesh from its turning axis, and the hand that works it is the
//! one on the lever's side of the seat, so left- and right-hand-drive buses alike get the
//! right one. When the lever moves (or the clutch goes down) that hand lets go of the rim,
//! reaches over, rides the knob through the shift (a short push of its own when the model's
//! lever does not move) and goes back to the rim, the other hand keeping the wheel meanwhile.
//! With the bus stopped the hand waits on the knob and the other one holds the wheel; it goes
//! back to the rim when the bus moves off, or when the wheel is turned too far for one hand.
//! A bus with no lever (an automatic's selector is buttons, too small to be taken for one) gets
//! both hands on the wheel, always; `OMSI_DRIVER_SHIFTER=off` does that for any bus.
//!
//! The seat is slid up until the hands reach the wheel and then a little further, until the
//! elbows are bent as a driver's are at a wheel (an arm stretched out straight meant the seat
//! was too far back: the hands had just reached the rim). A hand turned out of its reach lets go
//! a moment before it gets there, the sooner the faster the wheel turns; with the other hand at
//! the gear lever the lone hand pushes the wheel round as far as it can and then takes it again
//! further back (palming it), rather than letting the rim slide through it.

use cab_fold::{fold_head, omsi_seat_fold};
use glam::{DVec3, Mat4, Quat, Vec3};
use omsi_render::{AlphaMode, MeshId, Renderer, Scene};
use omsi_sim::human::{
    Activity, HumanType, Pose, PoseInput, curl_hands, grip_centres, hand_slot, hands, skin, skin_from,
    slots_from_omsi,
};
use omsi_sim::human_omsi::{AnimInput, OmsiAnim};
use std::sync::Arc;

mod body;
mod cab;
mod cab_fold;
mod car;
mod check;
mod coil;
mod ease;
mod fit;
mod her;
pub mod own;
mod rig;
mod surround;
pub use body::Limb;
pub use car::{DriverCar, PartCar, SnapshotBus};
pub use check::{Report, check};
pub use fit::Fit;
pub use own::{figure_file, own_figure};

use rig::*;

/// Where the hands rest on the rim, from the top, clockwise seen by the driver (degrees):
/// a little above the sides, ten to two as bus drivers hold a flat wheel.
const REST: [f32; 2] = [-70.0, 70.0];
/// Where each hand can hold the rim (degrees from the top): the hands turn with the wheel
/// within it; a hand turned out of it lets go and takes the rim again further back (the
/// other hand holding on meanwhile), as a driver shuffles the wheel through his hands. (The
/// figure used to keep its hands still and let the rim slide through them past a small
/// range: the wheel seemed to turn by itself under hands frozen in the air.)
const RANGE: [(f32, f32); 2] = [(-150.0, -20.0), (20.0, 150.0)];
/// A hand lets go this far (degrees) past its range at most before the rim slides.
const SLIP: f32 = 25.0;
/// ... and a character's, whose arms were tried against the cab as far as they go.
const HER_SLIP: f32 = 8.0;
/// How fast a hand still goes with the rim as it lets go, at most (degrees over the whole move);
/// a character's goes on less far past where it was tried.
const GO_ON: f32 = 60.0;
const HER_GO_ON: f32 = 6.0;
/// How far a fist rolls round the rim (degrees, see `hand_targets`) and the time constant
/// (s) it rolls with.
const ROLL: (f32, f32) = (-30.0, 120.0);
/// The roll where the forearm says nothing about it.
const ROLL_PLAIN: f32 = 30.0;
const ROLL_EASE: f32 = 0.12;
/// How fast the wrists' targets are moved so that the fists hold the rim (time constant, s)
/// and the most they move for it in a frame (m).
const FIX_EASE: f32 = 0.25;
const FIX_STEP: f32 = 0.002;
/// Time constant (s) a hand turns into the frame its hold asks for.
const FRAME_EASE: f32 = 0.07;
/// How far a hand that lets go reaches back (degrees short of the far end of its range).
const REGRIP_BACK: f32 = 40.0;
/// Lifted off the rim while moving to its new hold (m).
const LIFT: f32 = 0.06;
/// The wheel held still this long (s): the hands go back to their rest one after the other.
const SETTLE_AFTER: f32 = 0.6;
/// The rim does not run exactly across the fist where the forearm comes along it: the hand
/// holds it diagonally (the rim from the base of the forefinger to the heel of the hand)
/// with up to this angle (degrees) between the rim and the knuckles, the wrist straight.
const DIAGONAL: f32 = 40.0;
/// A hip over the seat point stands this far in front of it (the feet under the knees).
const SEAT_FRONT: f32 = 0.34;
/// Radius the fingers close round: the rim's own (measured, see `find_wheel`; this one when
/// there is no wheel) and the fingers' half thickness.
const GRIP_RADIUS: f32 = 0.026;
const FINGER_HALF: f32 = 0.009;
/// The most the seat is slid forward to bring the hands to the wheel (m); what is still
/// missing is made up by leaning forward. Slid further, the driver sat in front of his seat
/// (the interior mirror showed the seat empty).
const SLIDE_MAX: f32 = 0.10;
/// A driver at a wheel does not hold his arms out straight: the seat is slid up (and then the
/// body leaned forward by at most `LEAN_COMFORT` degrees) until the wrist is this fraction of
/// the arm's length from the shoulder (1 is an arm stretched out, 0.9 an elbow bent about 130
/// degrees); `UPPER_ARM` is the shoulder-to-elbow length (m) of the stock figure.
const ARM_RATIO: f32 = 0.98;
const LEAN_COMFORT: f32 = 2.0;
const UPPER_ARM: f32 = 0.30;
/// A hand lets go this many seconds ahead of the moment it would leave its range (at most
/// `LEAD_MAX` degrees ahead), and a lone hand (the other at the gear lever) goes this far
/// (degrees) past its range before it lets go.
const REGRIP_LEAD: f32 = 0.08;
const LEAD_MAX: f32 = 14.0;
const ONE_HAND_OVER: f32 = 15.0;
/// What a gear lever measures (m, the diagonal of its parts' box): less is a button or a
/// switch (an automatic's selector), more a panel.

/// Time (s) the hand takes to reach the gear lever from the rim, and to come back.
const REACH_TIME: f32 = 0.22;
/// ... and when a gear is being engaged: the hand is on its way the moment the lever moves.
const REACH_FAST: f32 = 0.12;
const BACK_TIME: f32 = 0.25;
/// The hand stays on the knob this long (s) after the lever (or the clutch) last moved.
const HOLD_AFTER: f32 = 0.08;
/// Length (s) and reach (m) of the push the hand makes when the model's lever does not move
/// by itself, and the travel (m) of the lever from which that push fades out.
const STROKE_TIME: f32 = 0.45;
const STROKE: f32 = 0.035;
const STROKE_FADE: f32 = 0.025;
/// Speeds (m/s) below which the bus counts as stopped (for `STOP_AFTER` s) and above which
/// it counts as moving again.
const STOP_SPEED: f32 = 0.25;
const GO_SPEED: f32 = 0.8;
const STOP_AFTER: f32 = 0.6;
/// The lever's knob moves faster than this (m/s): a gear is being engaged.
const LEVER_MOVING: f32 = 0.015;
/// A shift waits at most this long (s) for the other hand to finish a regrip.
const SHIFT_WAIT: f32 = 2.0;
/// The lever must be within this reach (m) of the driver's shoulder.
const LEVER_REACH: f32 = 1.1;
/// Variables that may carry the gear (watched for changes when the lever has no variable of
/// its own) and the clutch pedal (the hand starts for the lever as the pedal goes down).
const GEAR_VARS: &[&str] = &["Gear", "Gearbox_Gear", "Gear_Selected", "Gang", "Antrieb"];
const CLUTCH_VARS: &[&str] = &["Clutch", "Clutch_Pedal", "Kupplung"];

/// The gear lever of a manual bus, as found in its model (`find_shifter`).
struct Shifter {
    /// The lever mesh (index into the vehicle's meshes).
    mesh: usize,
    /// Variables watched for gear changes: the lever's own and any gear variable the
    /// vehicle has.
    vars: Vec<String>,
    /// The clutch pedal's variable, if the vehicle has one.
    clutch: Option<String>,
    /// Where the hand holds the knob, and the lever's axis (foot to knob), at rest, model
    /// frame.
    grab: Vec3,
    axis: Vec3,
    /// The hand that works it (0 left, 1 right): the one on the lever's side of the seat.
    hand: usize,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum ShiftPhase {
    /// The hand is on the rim.
    Away,
    /// On its way to the knob.
    Reach,
    /// On the knob.
    Hold,
    /// On its way back to the rim.
    Back,
}

struct ShiftState {
    phase: ShiftPhase,
    /// 0 hand on the rim .. 1 hand on the knob (linear, eased where it is used).
    w: f32,
    /// How long (s) the hand takes over the way to the knob this time.
    reach: f32,
    /// The bus has stood still long enough (hysteresis on its speed).
    stopped: bool,
    still_for: f32,
    /// Time (s) the stopped bus's hand stays off the lever after the wheel was turned too
    /// far for one hand.
    cool: f32,
    last_pos: Option<glam::DVec3>,
    last_knob: Option<Vec3>,
    last_vars: Vec<f32>,
    last_clutch: f32,
    was_active: bool,
    /// Time (s) since the lever or the clutch last moved.
    idle: f32,
    /// A shift is under way and the hand has not started for the lever yet.
    pending: bool,
    waiting: f32,
    /// Progress (0..1) of the driver's own push on the knob; 1 when there is none.
    stroke: f32,
    /// Where the knob was when the shift began and how far it has moved since.
    event_from: Vec3,
    event_travel: f32,
}

impl Default for ShiftState {
    fn default() -> Self {
        ShiftState {
            phase: ShiftPhase::Away,
            w: 0.0,
            reach: REACH_TIME,
            stopped: false,
            still_for: 0.0,
            cool: 0.0,
            last_pos: None,
            last_knob: None,
            last_vars: Vec::new(),
            last_clutch: 0.0,
            was_active: false,
            idle: 10.0,
            pending: false,
            waiting: 0.0,
            stroke: 1.0,
            event_from: Vec3::ZERO,
            event_travel: 0.0,
        }
    }
}

struct Wheel {
    /// The steering wheel mesh (index into the vehicle's meshes).
    mesh: usize,
    /// Its `[newanim]` (index among the mesh's), variable and factor: the wheel's angle in
    /// degrees is their product (the factor as the bus has it now, see
    /// `DriverCar::anim_factor`: the player's own may be scaled by `cab_wheel_rotation`).
    anim: usize,
    var: String,
    factor: f32,
    /// The turning axis, pointing at the driver.
    axis: Vec3,
    /// Centre, axis (towards the driver) and the rim's up and right in the wheel's plane,
    /// at rest, in the model frame; the rim radius the hands hold.
    centre: Vec3,
    up: Vec3,
    right: Vec3,
    radius: f32,
    /// The rim's own thickness (its tube's radius, m).
    tube: f32,
}

/// When a bus stands where its driver finds it (see [`DriverFigure::moment`]).
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum Moment {
    /// As long after the time before as `update` is told.
    #[default]
    After,
    /// At this time (s) of a clock that runs as the bus moves.
    At(f64),
    /// The game is paused.
    Paused,
}

pub struct DriverFigure {
    ty: Arc<HumanType>,
    /// The figure's meshes with the fingers closed round the rim (`curl_hands`).
    curled: Vec<(Vec<Vec3>, Vec<Vec3>)>,
    /// Wrist to knuckles (m).
    knuckles: f32,
    /// Where the closed fingers hold their bar, rest frame (see `grip_centres`), and how far
    /// the wrists' targets are moved (person frame) so that the bar they hold is the rim:
    /// the hand does not always turn as far as the grip asks (its bend at the wrist is
    /// limited), and the fingers closed round the air beside the rim.
    grip_rest: [Option<Vec3>; 2],
    grip_fix: [Vec3; 2],
    /// The radius the fingers are closed round (the rim's tube and the fingers' half
    /// thickness) that `curled` and `grip_rest` are made for.
    grip_radius: f32,
    pose: Pose,
    /// The figure's own face, tail and hair, if its type has them (the player's figure), and
    /// how the seat it sits on moves. (With the bones as last posed.)
    alive: Option<(omsi_sim::human::figure::Alive, [glam::Affine3A; omsi_sim::human::SLOTS])>,
    /// Which figure's look its materials have (see `figure_material`).
    who: u32,
    ride: Ride,
    meshes: Vec<(MeshId, usize)>,
    skins: Vec<(Vec<Vec3>, Vec<Vec3>)>,
    /// Hip point, floor point in front of the seat, heading (model frame).
    hip: Vec3,
    floor: Vec3,
    heading: f32,
    /// The seat's four `[interiorlight]`s (see `PassPos::illumination`): the lamps that
    /// light the figure, as Omsi.exe lights a seated person (0x62f7b8).
    lamps: [i32; 4],
    wheel: Option<Wheel>,
    /// The sign that turns the wheel variable's angle into the angle seen from the seat
    /// (found by comparing it with the mesh as turned; 0 until then).
    sign: f32,
    /// Extra forward lean that brings the hands to the rim (degrees, see SLIDE_MAX), and
    /// what it is with the hands at their places.
    lean: f32,
    base_lean: f32,
    /// Whether hands/arms should remain visible in cab (first-person) view behind settings.
    pub show_hands_in_cab: bool,
    /// The body drawn in the cab view too, only the head folded away (#3893): the camera is
    /// at the eyes, the rest of the seated figure sits clear of it.
    pub show_body_in_cab: bool,
    /// Drawn for the driver's own view, its hands or body in the cab (see `place`).
    at_own_eyes: bool,
    /// Sits as Omsi.exe seats its people, instead of holding the wheel.
    original_pose: bool,
    /// That seated figure was skinned with its head folded (the cab view with the body).
    omsi_folded: bool,
    /// The coupled part whose cab the figure sits in (the NF6D's rear cab, see
    /// `VehicleInstance::active_cab`); None at the leading vehicle's wheel.
    pub cab: Option<usize>,
    shown: bool,
    /// Posed at least once (the first pose is settled, not eased in from standing).
    settled: bool,
    /// How far the seat is slid forward so that the hands reach the rim (m): a figure of
    /// the stock size on the LiAZ's `[drivpos]` sat 0.7 m behind its wheel with its arms
    /// stretched out in the air.
    slide: f32,
    /// Where each hand holds the rim, or is on its way to (see `steer_hands`).
    hands: [Hand; 2],
    hands_placed: bool,
    /// The wheel's angle seen from the seat (degrees, clockwise) now and a frame ago, and
    /// how long it has been held still (s).
    theta: f32,
    last_theta: f32,
    still: f32,
    /// How fast the wheel turns (degrees/s, smoothed).
    rate: f32,
    /// The elbows as last posed (model frame): the forearms the hands continue.
    elbows: Option<[Vec3; 2]>,
    /// How each hand lies now (wrist to knuckles, palm; model frame), eased.
    frames: [Option<(Vec3, Vec3)>; 2],
    /// How far each fist is rolled round the rim (degrees), eased.
    rolls: [Option<f32>; 2],
    /// Per mesh and vertex, the hand it belongs to (0 left, 1 right, -1 none), and a
    /// scratch copy of a mesh with a hand opening.
    hand_of: Vec<Vec<i8>>,
    /// Per mesh and vertex, the arm (upper arm and forearm) it belongs to (0 left, 1 right,
    /// -1 none): used to fold each upper arm onto its own elbow in the cab view.
    arm_of: Vec<Vec<i8>>,
    blend: (Vec<Vec3>, Vec<Vec3>),
    /// The gear lever, when the bus's model has one near the seat, and what the hand
    /// working it is doing.
    shifter: Option<Shifter>,
    shift: ShiftState,
    /// Where the hands rest and how far each goes with the rim (`REST`, `RANGE`; a character's
    /// as her cab has room).
    rest: [f32; 2],
    range: [(f32, f32); 2],
    /// A figure with a skeleton of her own (`omsi_sim::human::character`): what she does.
    her: Option<Box<her::Her>>,
    /// Where who looks at her is, in the world, as far as the caller knows: less is worked out of
    /// a character far away, and one near her she may notice.
    pub eye: Option<DVec3>,
    /// The time the bus is drawn at, where the caller knows it: a frame is not as long as what the
    /// bus moves in it (ticks held back after a hitch, none while paused), and a character feels
    /// each of those as a blow.
    pub moment: Moment,
    /// What the meshes are drawn with, its own.
    looks: (Vec<omsi_render::MaterialId>, Vec<omsi_render::TextureId>),
    /// How loud the player whose driver this is speaks now (0 … 1), if they do.
    pub talking: Option<f32>,
    /// Whether it is looked out of her own eyes.
    own_eyes: bool,
    /// Whether her place in the cab is waited for (a picture is one frame); in the window she is
    /// first seen when it is known, a second or two after a bus of a new type is.
    pub patient: bool,
    /// The seat the figure is on.
    seat: Option<omsi_vehicle::cabin::PassPos>,
    /// For how long (s) and how often the steering wheel has been looked for again.
    sought: (f32, u8),
}

/// The upper-arm and forearm bone slots of each side (0 left, 1 right) in `Posed::bones`,
/// numbered as in `omsi_sim::human` (thighs 0-1, shins 2-3, upper arms 4-5, forearms 6-7).
const UPPER_ARM_SLOT: [usize; 2] = [4, 5];
const FORE_ARM_SLOT: [usize; 2] = [6, 7];

/// A hand on the rim: the point it holds, as an angle on the wheel (the angle seen from the
/// seat less the wheel's), or its way to a new hold.
#[derive(Clone, Copy, Default)]
struct Hand {
    on_rim: f32,
    mv: Option<Regrip>,
}

/// A hand let go of the rim and moving to hold it again: from and to angles seen from the
/// seat (degrees), progress 0..1 and duration (s).
#[derive(Clone, Copy)]
struct Regrip {
    from: f32,
    to: f32,
    t: f32,
    dur: f32,
    /// How fast the hand moves along the rim as it lets go and as it takes hold (degrees
    /// over the whole move): it leaves the rim moving with it and meets it the same way,
    /// not stopping dead in one frame.
    v0: f32,
    v1: f32,
}

impl Regrip {
    fn new(from: f32, to: f32, dur: f32, rate: f32, go_on: f32) -> Regrip {
        let v = (rate * dur).clamp(-go_on, go_on);
        Regrip {
            from,
            to,
            t: 0.0,
            dur,
            v0: v,
            v1: v,
        }
    }
}

impl Hand {
    /// The angle the hand is at, seen from the seat, and how far it is lifted off the rim
    /// (0..1).
    fn seen(&self, theta: f32) -> (f32, f32) {
        match self.mv {
            Some(m) => {
                // a Hermite curve: from and to, leaving and arriving with the rim's speed
                let t = m.t.clamp(0.0, 1.0);
                let (t2, t3) = (t * t, t * t * t);
                let a = m.from * (2.0 * t3 - 3.0 * t2 + 1.0)
                    + m.v0 * (t3 - 2.0 * t2 + t)
                    + m.to * (3.0 * t2 - 2.0 * t3)
                    + m.v1 * (t3 - t2);
                (a, (t * std::f32::consts::PI).sin().powi(2))
            }
            None => (self.on_rim + theta, 0.0),
        }
    }

    /// How far its fingers are open (0 closed round the rim).
    fn open(&self) -> f32 {
        self.mv
            .map(|m| (m.t.clamp(0.0, 1.0) * std::f32::consts::PI).sin().powi(2) * 0.45)
            .unwrap_or(0.0)
    }
}

/// Ease in and out with no jolt at either end (smootherstep).
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// Where the hands go this frame (model frame): the wrists, how each hand lies (wrist to
/// knuckles, the way the palm faces) and the points of the rim they hold.
struct Targets {
    grips: [Vec3; 2],
    frames: [(Vec3, Vec3); 2],
    tubes: [Vec3; 2],
}

impl DriverFigure {
    /// Sit back on the seat with the hands off the wheel (OMSI 2's driver) or lean to hold it
    /// (openOMSI's); the figure is seated again when this changes.
    pub fn set_original_pose(&mut self, on: bool) {
        // (a character sits as her cab has room for her, whatever this says)
        if self.original_pose == on || self.her.is_some() {
            return;
        }
        self.original_pose = on;
        self.grip_fix = [Vec3::ZERO; 2];
        self.pose = Pose::new(0x5eed_d71e);
        self.settled = false;
        self.slide = 0.0;
        self.lean = 0.0;
        self.base_lean = 0.0;
        self.hands_placed = false;
        self.elbows = None;
        self.frames = [None; 2];
        self.rolls = [None; 2];
    }

    /// The driver for the player's bus, when it has a `[drivpos]` and a driver figure is
    /// installed.
    /// `pick` chooses among the map's drivers (`drivers.txt`): 0 for the player, a vehicle's
    /// own number for the traffic.
    pub fn new(
        world: &crate::World,
        renderer: &Renderer,
        scene: &mut Scene,
        v: &impl DriverCar,
        pick: u64,
    ) -> Option<DriverFigure> {
        let ty = driver_type(world, pick)?;
        Self::new_with(world, renderer, scene, v, seat_of(v)?, ty)
    }

    /// The player at the wheel of their own bus: see [`player_type`]. In a vehicle without a
    /// `[drivpos]` (most cars) they sit where its driver's view is seen from.
    pub fn new_player(
        world: &crate::World,
        renderer: &Renderer,
        scene: &mut Scene,
        v: &impl DriverCar,
    ) -> Option<DriverFigure> {
        let seat = seat_of(v).or_else(|| seat_by_view(v.ty()))?;
        Self::new_with(world, renderer, scene, v, seat, player_type(world)?)
    }

    /// The driver as another game has them (LAN): the figure it names by its `.hum` file
    /// (`hum`: relative to the installation, as `omsi_net::human_path` checked the name that
    /// came over the network), else one of the map's as `new` picks.
    pub fn new_named(
        world: &crate::World,
        renderer: &Renderer,
        scene: &mut Scene,
        v: &impl DriverCar,
        hum: Option<&str>,
        pick: u64,
    ) -> Option<DriverFigure> {
        let named = hum
            .and_then(|rel| figure_file(&world.root, rel))
            .and_then(|p| cached_type(&p));
        // (a player's own figure sits in a car that names no seat too, as in their own game)
        let own = named.as_ref().is_some_and(|t| own::shared_name(&t.def.path).is_some());
        let seat = seat_of(v).or_else(|| if own { seat_by_view(v.ty()) } else { None })?;
        let ty = named.or_else(|| driver_type(world, pick))?;
        Self::new_with(world, renderer, scene, v, seat, ty)
    }

    fn new_with(
        world: &crate::World,
        renderer: &Renderer,
        scene: &mut Scene,
        v: &impl DriverCar,
        seat: omsi_vehicle::cabin::PassPos,
        ty: Arc<HumanType>,
    ) -> Option<DriverFigure> {
        let mut f = Self::bare(v, seat, ty);
        let ty = f.ty.clone();
        let mut meshes = Vec::new();
        let dirs = ty.texture_dirs(&world.root);
        for (mi, hm) in ty.meshes.iter().enumerate() {
            let mut mats = Vec::new();
            for (k, m) in hm.materials.iter().enumerate() {
                let look: Vec<&std::path::Path> = dirs.iter().map(|p| p.as_path()).collect();
                let tex = omsi_texture::find_texture(&m.texture, &look).and_then(|path| {
                    let read = || world.textures.get_gpu_fast(&path).map(|(img, _)| img);
                    let img = if ty.character.is_some() || ty.figure.is_some() {
                        kept_image(&path, read)
                    } else {
                        read()
                    };
                    let t = img.map(|img| renderer.add_texture_data(scene, &img));
                    world.textures.release(&path);
                    // (a figure of another tool: its normal maps lie beside its textures)
                    if let (Some(t), true) = (t, ty.figure.is_some()) {
                        if let Some(set) = omsi_texture::pbr::load_set(&omsi_texture::pbr::find(&path)) {
                            renderer.add_pbr_maps(scene, t, &set);
                        }
                    }
                    t
                });
                let alpha = match hm.alpha.get(k).copied().unwrap_or(0) {
                    1 => AlphaMode::Test,
                    2 => AlphaMode::Blend,
                    _ => AlphaMode::Opaque,
                };
                mats.push(if ty.figure.is_some() {
                    figure_material(renderer, scene, &ty, m, tex, alpha, f.who)
                } else {
                    match tex.filter(|_| glows(&ty, mi, k)) {
                        Some(t) => shining_material(renderer, scene, t, alpha),
                        None => renderer.add_material(scene, tex, alpha, [1.0; 4], false),
                    }
                });
                f.looks.1.extend(tex);
            }
            f.looks.0.extend(&mats);
            let id = renderer.add_mesh(scene, &hm.data);
            let inst = renderer.add_instance(scene, id, v.position(), Mat4::IDENTITY, mats);
            // (hidden until `update` has posed and placed it: drawn as loaded, the figure
            // stood in the file's T-pose at the bus's origin, in the middle of the aisle)
            renderer.set_params(scene, inst, &[], false, &[]);
            meshes.push((id, inst));
        }
        f.meshes = meshes;
        Some(f)
    }

    /// The figure on the vehicle's seat without anything to draw it with.
    fn bare(v: &impl DriverCar, seat: omsi_vehicle::cabin::PassPos, ty: Arc<HumanType>) -> DriverFigure {
        let curled = curl_hands(&ty, GRIP_RADIUS);
        let knuckles = (ty.joints.finger - ty.joints.hand)
            .length()
            .clamp(0.12, 0.3)
            * 0.58;
        let hand_of = ty
            .meshes
            .iter()
            .map(|m| {
                m.skin
                    .iter()
                    .map(|inf| {
                        // (the fingers' own bones with their hand's: a joint's middle ring
                        // has half its weight on either side of it)
                        (0..2)
                            .find(|&side| {
                                (0..inf.n as usize)
                                    .filter(|&j| hands::hand_of_slot(inf.slot[j] as usize) == Some(side))
                                    .map(|j| inf.weight[j])
                                    .sum::<f32>()
                                    > 0.5
                            })
                            .map(|side| side as i8)
                            .unwrap_or(-1)
                    })
                    .collect()
            })
            .collect();
        let arm_of: Vec<Vec<i8>> = ty
            .meshes
            .iter()
            .map(|m| {
                m.skin
                    .iter()
                    .map(|inf| {
                        (0..2)
                            .find(|&side| {
                                let w: f32 = (0..inf.n.max(1) as usize)
                                    .filter(|&j| {
                                        let s = inf.slot[j] as usize;
                                        s == UPPER_ARM_SLOT[side] || s == FORE_ARM_SLOT[side]
                                    })
                                    .map(|j| if inf.n <= 1 { 1.0 } else { inf.weight[j] })
                                    .sum();
                                w > 0.5
                            })
                            .map(|side| side as i8)
                            .unwrap_or(-1)
                    })
                    .collect()
            })
            .collect();
        let grip_rest = held_bar(&ty, GRIP_RADIUS);
        let mut f = DriverFigure {
            ty,
            curled,
            knuckles,
            grip_rest,
            grip_fix: [Vec3::ZERO; 2],
            grip_radius: GRIP_RADIUS,
            pose: Pose::new(0x5eed_d71e),
            alive: None,
            who: NEXT_AT_A_WHEEL.fetch_add(2, std::sync::atomic::Ordering::Relaxed),
            ride: Ride::default(),
            meshes: Vec::new(),
            skins: Vec::new(),
            hip: Vec3::ZERO,
            floor: Vec3::ZERO,
            heading: 0.0,
            lamps: [-1; 4],
            wheel: None,
            sign: 0.0,
            lean: 0.0,
            base_lean: 0.0,
            show_hands_in_cab: false,
            show_body_in_cab: false,
            at_own_eyes: false,
            original_pose: false,
            omsi_folded: false,
            shown: false,
            settled: false,
            slide: 0.0,
            hands: [Hand::default(); 2],
            hands_placed: false,
            theta: 0.0,
            last_theta: 0.0,
            still: 0.0,
            rate: 0.0,
            elbows: None,
            frames: [None; 2],
            rolls: [None; 2],
            hand_of,
            arm_of,
            blend: Default::default(),
            shifter: None,
            shift: ShiftState::default(),
            cab: None,
            rest: REST,
            range: RANGE,
            her: None,
            eye: None,
            moment: Moment::After,
            looks: Default::default(),
            own_eyes: false,
            talking: None,
            patient: false,
            seat: None,
            sought: (0.0, 0),
        };
        f.seat_in(v, seat);
        f
    }

    /// Put the figure into (another) vehicle's driver's seat: `false` when it has none.
    /// The traffic keeps a few figures and moves them from bus to bus.
    pub fn attach(&mut self, v: &impl DriverCar) -> bool {
        match seat_of(v) {
            Some(seat) => {
                self.seat_in(v, seat);
                true
            }
            None => false,
        }
    }

    fn seat_in(&mut self, v: &impl DriverCar, seat: omsi_vehicle::cabin::PassPos) {
        self.seat = Some(seat.clone());
        let hip = Vec3::from(seat.pos);
        let r = seat.rot.to_radians();
        self.hip = hip;
        self.floor = Vec3::new(
            hip.x + r.sin() * SEAT_FRONT,
            hip.y + r.cos() * SEAT_FRONT,
            hip.z - seat.height.max(0.3),
        );
        self.heading = seat.rot;
        self.lamps = seat.illumination;
        self.wheel = find_wheel(v, hip, self.ty.character.is_some());
        self.shifter = find_shifter(v, hip, seat.rot, self.ty.character.is_some());
        self.shift = ShiftState::default();
        let r = self
            .wheel
            .as_ref()
            .map(|w| w.tube + FINGER_HALF)
            .unwrap_or(GRIP_RADIUS);
        if (r - self.grip_radius).abs() > 1e-4 {
            self.curled = curl_hands(&self.ty, r);
            self.grip_rest = held_bar(&self.ty, r);
            self.grip_radius = r;
        }
        self.sign = 0.0;
        self.grip_fix = [Vec3::ZERO; 2];
        self.pose = Pose::new(0x5eed_d71e);
        self.settled = false;
        self.slide = 0.0;
        self.lean = 0.0;
        self.base_lean = 0.0;
        self.hands_placed = false;
        self.elbows = None;
        self.frames = [None; 2];
        self.rolls = [None; 2];
        (self.rest, self.range) = (REST, RANGE);
        self.her = her::Her::on_seat(&self.ty, 0x5eed_d71e);
        if let Some(sh) = &self.shifter {
            log::debug!(
                "driver: gear lever (mesh {}, vars {:?}) worked with the {} hand",
                sh.mesh,
                sh.vars,
                if sh.hand == 0 { "left" } else { "right" }
            );
        }
        log::debug!(
            "driver: {} on [drivpos] ({:.2}, {:.2}, {:.2}){}",
            self.ty
                .def
                .path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy(),
            hip.x,
            hip.y,
            hip.z,
            self.wheel
                .as_ref()
                .map(|w| format!(
                    ", hands on the wheel (rim {:.2} m at ({:.2}, {:.2}, {:.2}))",
                    w.radius, w.centre.x, w.centre.y, w.centre.z
                ))
                .unwrap_or_else(|| ", no steering wheel found: hands on the lap".into())
        );
    }

    /// A character without a steering wheel looks for it a few times more: a dashboard that its
    /// animations bring within her reach stands there only once the bus's scripts have run.
    fn seek_wheel(&mut self, v: &impl DriverCar, dt: f32) {
        const TIMES: u8 = 4;
        if self.her.is_none() || self.wheel.is_some() || self.sought.1 >= TIMES {
            return;
        }
        self.sought.0 += dt;
        if self.sought.0 < 0.5 {
            return;
        }
        self.sought = (0.0, self.sought.1 + 1);
        if find_wheel(v, self.hip, true).is_some() {
            if let Some(seat) = self.seat.clone() {
                self.seat_in(v, seat);
            }
        }
    }

    /// Nobody drives this vehicle now: whoever sat at its wheel is not left behind there.
    pub fn put_away(&mut self, renderer: &Renderer, scene: &mut Scene) {
        if self.shown {
            self.hide(renderer, scene);
        }
    }

    /// Hide the figure (kept for another bus).
    pub fn hide(&mut self, renderer: &Renderer, scene: &mut Scene) {
        for (_, inst) in &self.meshes {
            renderer.set_params(scene, *inst, &[], false, &[]);
        }
        self.shown = false;
    }

    /// The figure is wanted no more: what it is drawn with goes back to the world. (Only hidden,
    /// every bus taken left a figure's meshes and textures on the card for good: a character's are
    /// some 28 MB.)
    pub fn release(mut self, world: &crate::World, renderer: &Renderer, scene: &mut Scene) {
        self.hide(renderer, scene);
        give_back(
            &mut world.gpu.lock(),
            renderer,
            scene,
            self.meshes,
            self.looks,
        );
    }

    pub fn follow(&self, renderer: &Renderer, scene: &mut Scene, position: DVec3, body: Mat4) {
        if !self.shown || !self.settled {
            return;
        }
        let h = self.heading.to_radians();
        let at = position + body.transform_point3(self.anchor()).as_dvec3();
        let xf = body * Mat4::from_rotation_z(-h);
        for (_, inst) in &self.meshes {
            renderer.set_transform(scene, *inst, at, xf);
        }
    }

    /// Where the figure's own origin stands in the vehicle: `[seatheight]` under the seat when it
    /// sits as in OMSI, else the floor at its feet.
    fn anchor(&self) -> Vec3 {
        if self.original_pose {
            return self.hip - Vec3::Z * self.ty.def.seat_height;
        }
        let h = self.heading.to_radians();
        self.floor + Vec3::new(h.sin(), h.cos(), 0.0) * self.slide
    }

    /// Advance the figure's own face, tail and hair, if its type has them, and lay them over
    /// its `bones`; the weights of the mouth's blend shapes.
    /// (`hold`: the rim its fingers are closed round, see `AliveInput::hold`; without one the
    /// hands lie on the lap.)
    fn liven(&mut self, v: &impl DriverCar, bones: &mut [glam::Affine3A; omsi_sim::human::SLOTS], hold: Option<(f32, [f32; 2])>, dt: f32) -> Option<[f32; omsi_sim::human::face::CHANNELS]> {
        use omsi_sim::human::figure::{self, Alive, AliveInput, FigureInput};
        if !Alive::suits(&self.ty) {
            return None;
        }
        let h = self.heading.to_radians();
        let fwd = Vec3::new(h.sin(), h.cos(), 0.0);
        let (speed, push) = self.ride.advance(v.position(), v.body_rotation(), fwd, dt);
        let turning = (self.theta / 200.0).clamp(-0.6, 0.6) + (self.rate / 220.0).clamp(-0.7, 0.7);
        let input = AliveInput {
            face: FigureInput { dt, hour: figure::hour(), driving: Some((speed, push)), turning, talking: self.talking, ..Default::default() },
            sit: true,
            sway: push,
            cue: omsi_sim::human::drone::BodyCue { hands: [hands::HandShape::Rest; 2], ..Default::default() },
            hold,
            ..Default::default()
        };
        let (alive, last) = self.alive.get_or_insert_with(|| (Alive::new(0x7a11), *bones));
        alive.pose(&self.ty, bones, &input);
        *last = *bones;
        alive.mouth().copied()
    }

    fn sit_as_omsi(&mut self, renderer: &Renderer, scene: &mut Scene, v: &impl DriverCar, fold: bool, dt: f32) {
        let mut anim = OmsiAnim::default();
        anim.advance(
            &self.ty.omsi,
            &AnimInput {
                kind: 2,
                room_height: 50.0,
                seat_height: self.hip.z - self.floor.z,
                ..Default::default()
            },
        );
        let mut bones = slots_from_omsi(&anim.bones(&self.ty.omsi));
        let face = self.liven(v, &mut bones, None, dt);
        self.skins
            .resize_with(self.ty.meshes.len(), Default::default);
        for (k, m) in self.ty.meshes.iter().enumerate() {
            let (pos, nrm) = &mut self.skins[k];
            match &face {
                Some(w) if self.ty.face_rest(k, w, &mut self.blend) => skin_from(m, &self.blend, &bones, pos, nrm),
                _ => skin(m, &bones, pos, nrm),
            }
            if fold {
                fold_head(m, pos);
            }
            renderer.update_mesh(scene, self.meshes[k].0, pos, nrm, &m.data.uvs);
        }
        self.settled = true;
        self.omsi_folded = fold;
    }

    /// Turn the hands with the wheel, pose, skin and place the figure; `show` false hides it,
    /// `mirror_only` keeps it out of the window's picture but in the mirrors (the driver's
    /// own view: OMSI shows the driver in the mirrors while one looks from his seat).
    pub fn update(
        &mut self,
        renderer: &Renderer,
        scene: &mut Scene,
        v: &impl DriverCar,
        render: &crate::VehicleRender,
        dt: f32,
        show: bool,
        mirror_only: bool,
    ) {
        self.seek_wheel(v, dt);
        // (a character is first seen when it is known how she sits in this cab: no jump from one
        // coil of the tail to another before everybody's eyes)
        let seen = show && self.her_ready(v, mirror_only);
        if seen != self.shown {
            for (_, inst) in &self.meshes {
                renderer.set_params(scene, *inst, &[], seen, &[]);
            }
            self.shown = seen;
        }

        // (in the cab with the hands shown: the figure is drawn in the window's picture too,
        // with everything but the hands folded away, see the skinning below)
        let force_visible_in_cab = mirror_only && (self.show_hands_in_cab || self.show_body_in_cab);
        self.at_own_eyes = force_visible_in_cab;
        for (_, inst) in &self.meshes {
            renderer.set_mirror_only(
                scene,
                *inst,
                if force_visible_in_cab {
                    false
                } else {
                    mirror_only
                },
            );
        }

        if !show {
            if let Some(her) = &mut self.her {
                her.unseen();
            }
            return;
        }
        if self.her.is_some() {
            // (nothing is worked out for one who cannot be seen yet)
            if seen {
                self.update_her(renderer, scene, v, render, dt, mirror_only);
            }
            return;
        }
        if self.original_pose {
            let want = (mirror_only, self.show_body_in_cab);
            // (a figure that lives moves on this seat too)
            let alive = omsi_sim::human::figure::Alive::suits(&self.ty).then_some(want.0 && want.1);
            if let Some(fold) = omsi_seat_fold(self.settled, self.omsi_folded, want).or(alive) {
                self.sit_as_omsi(renderer, scene, v, fold, dt);
            }
            self.place(renderer, scene, v, render);
            return;
        }
        if self.settled {
            self.update_shift(v, dt);
        }
        if let Some(theta) = self.wheel_angle(v) {
            self.steer_hands(theta, if self.settled { dt } else { 0.0 });
        }
        // the person's own frame: feet at `floor` (slid forward by `slide`), facing `heading`
        let h = self.heading.to_radians();
        let fwd = Vec3::new(h.sin(), h.cos(), 0.0);
        if !self.settled {
            // sat down already when first seen (an offscreen picture is one frame), the
            // seat slid up until the hands reach the rim
            // how much of the lean is for the elbows' sake, not the reach
            let mut comfort_extra = 0.0f32;
            for round in 0..28 {
                let mut p = Pose::new(0x5eed_d71e);
                let targets = self.hand_targets(v, 0.0);
                let try_input = self.pose_input(targets.as_ref(), fwd);
                for _ in 0..90 {
                    p.advance(&self.ty.rig, &try_input, 1.0 / 30.0);
                }
                let posed = p.bones(&self.ty.rig);
                let miss = match (try_input.grips, posed.ok) {
                    (Some(g), true) => (0..2)
                        .map(|k| (posed.wrist[k] - g[k]).length())
                        .fold(0.0f32, f32::max),
                    _ => 0.0,
                };
                // An arm stretched out straight to the rim says the seat is too far back (the
                // hands had just reached it): how far the wrists are from a driver's bent arms.
                let excess = if posed.ok {
                    self.arm_excess(&posed.elbow, &posed.wrist)
                } else {
                    0.0
                };
                if omsi_cfg::flags::OMSI_DEBUG_DRIVER.is_set() {
                    log::info!(
                        "driver settle {round}: excess {excess:.3} slide {:.2} grips {:?} wrists {:?} elbows {:?} neck {:?} hip {:?}",
                        self.slide,
                        try_input.grips,
                        posed.wrist,
                        posed.elbow,
                        posed.neck,
                        posed.hip
                    );
                }
                // the hand's frame follows the forearm: pose again until both settle
                let moved = if posed.ok {
                    self.keep_elbows(&posed.elbow)
                } else {
                    0.0
                };
                let off = match (&targets, posed.ok) {
                    (Some(t), true) => {
                        let tubes = t.tubes.map(|q| self.to_person(q));
                        self.correct_grips(&posed.bones, tubes, 1.0, [true; 2])
                    }
                    _ => 0.0,
                };
                let comfort_left = self.slide < SLIDE_MAX || comfort_extra < LEAN_COMFORT - 0.01;
                let still_posing = miss < 0.02 && off < 0.01 && moved < 0.01;
                if (still_posing && (excess < 0.02 || !comfort_left))
                    || (self.slide >= SLIDE_MAX && self.lean >= 30.0)
                    || round == 27
                {
                    self.pose = p;
                    break;
                }
                if miss >= 0.02 {
                    if self.slide < SLIDE_MAX {
                        self.slide = (self.slide + miss * 0.8).min(SLIDE_MAX);
                    } else {
                        // about 1.1 cm of reach per degree of lean for a seated adult
                        self.lean = (self.lean + (miss / 0.011).max(2.0)).min(30.0);
                    }
                } else if excess >= 0.02 && comfort_left {
                    // reached, but with the arms straighter than a driver holds them: the seat
                    // closer to the wheel first, then a little forward from the hips
                    if self.slide < SLIDE_MAX {
                        self.slide = (self.slide + excess * 0.8).min(SLIDE_MAX);
                    } else {
                        let add = (excess / 0.011)
                            .clamp(1.0, 3.0)
                            .min(LEAN_COMFORT - comfort_extra);
                        self.lean += add;
                        comfort_extra += add;
                    }
                }
                // (else only the fingers' hold or the forearm moved: pose again)
            }
            self.settled = true;
            self.base_lean = self.lean;
            log::debug!(
                "driver: seat slid {:.2} m forward and {:.0} deg of lean to reach the wheel ({:.0} of them for the elbows)",
                self.slide,
                self.lean,
                comfort_extra
            );
            return self.update(renderer, scene, v, render, dt, show, mirror_only);
        }
        let targets = self.hand_targets(v, dt);
        if let (Some(t), true) = (&targets, omsi_cfg::flags::OMSI_DEBUG_DRIVER.is_set()) {
            log::info!(
                "HANDT {dt:.4} {:?} {:?} {:?} {:?} seen {:.1} {}",
                t.grips[0].to_array(),
                t.frames[0].0.to_array(),
                t.frames[0].1.to_array(),
                t.grips[1].to_array(),
                self.hands[0].seen(self.theta).0,
                self.hands[0].mv.is_some()
            );
        }
        let input = self.pose_input(targets.as_ref(), fwd);
        self.pose.advance(&self.ty.rig, &input, dt);
        let posed = self.pose.bones(&self.ty.rig);
        if posed.ok {
            self.keep_elbows(&posed.elbow);
        }
        if omsi_cfg::flags::OMSI_DEBUG_DRIVER.is_set() {
            log::info!(
                "HANDP {dt:.4} {:?} {:?} {:?} lean {:.2}",
                posed.wrist[0].to_array(),
                posed.elbow[0].to_array(),
                self.grip_fix[0].to_array(),
                self.lean
            );
        }
        if let (Some(t), true) = (&targets, posed.ok) {
            // (drawn this frame as posed; the next frame holds the rim) - a hand on its way
            // to a new hold keeps the correction it had
            let tubes = t.tubes.map(|q| self.to_person(q));
            let holding = [0, 1].map(|k| self.hands[k].mv.is_none());
            let off =
                self.correct_grips(&posed.bones, tubes, 1.0 - (-dt / FIX_EASE).exp(), holding);
            if omsi_cfg::flags::OMSI_DEBUG_DRIVER.is_set() {
                log::info!(
                    "driver: grip off the rim {off:.3} m, fix {:?}",
                    self.grip_fix
                );
            }
        }
        // a hold the arms do not quite reach (the top of a tilted wheel is further off than
        // its sides): lean towards it, and back again when the hands are nearer
        if let (Some(g), true) = (input.grips, posed.ok && dt > 0.0) {
            let miss = (0..2)
                .map(|k| (posed.wrist[k] - g[k]).length())
                .fold(0.0f32, f32::max);
            if miss > 0.015 {
                self.lean = (self.lean + (miss / 0.011) * dt * 4.0)
                    .min(34.0)
                    .min(self.base_lean + 6.0);
            } else if miss < 0.006 {
                self.lean = (self.lean - 4.0 * dt).max(self.base_lean);
            }
        }
        if omsi_cfg::flags::OMSI_DEBUG_DRIVER.is_set() {
            if let Some(g) = input.grips {
                log::info!(
                    "driver: wheel {:.0} deg (sign {}), hands at {:.0} {:.0}{}{}, lean {:.1}, miss {:.3} {:.3}",
                    self.theta,
                    self.sign,
                    self.hands[0].seen(self.theta).0,
                    self.hands[1].seen(self.theta).0,
                    if self.hands[0].mv.is_some() {
                        " (left regrips)"
                    } else {
                        ""
                    },
                    if self.hands[1].mv.is_some() {
                        " (right regrips)"
                    } else {
                        ""
                    },
                    self.lean,
                    (posed.wrist[0] - g[0]).length(),
                    (posed.wrist[1] - g[1]).length()
                );
            }
        }
        if !posed.ok && !self.skins.is_empty() {
            return;
        }
        self.skins
            .resize_with(self.ty.meshes.len(), Default::default);
        let open = [0, 1].map(|k| self.hands[k].open().max(self.shift_open(k)));
        // the figure's own face, its tail coiled on the lap and its hair
        let mut bones = posed.bones;
        let hold = self.wheel.is_some().then_some((self.grip_radius - FINGER_HALF, open));
        let face = self.liven(v, &mut bones, hold, dt);
        let posed = omsi_sim::human::Posed { bones, ..posed };
        for (k, m) in self.ty.meshes.iter().enumerate() {
            let (pos, nrm) = &mut self.skins[k];
            if let (Some(w), 0) = (face.as_ref(), k) {
                let blend = &mut self.blend;
                blend.0.clone_from(&self.curled[k].0);
                blend.1.clone_from(&self.curled[k].1);
                for (i, side) in self.hand_of[k].iter().enumerate() {
                    if *side >= 0 && open[*side as usize] > 0.01 {
                        let o = open[*side as usize];
                        blend.0[i] = blend.0[i].lerp(m.data.positions[i], o);
                        blend.1[i] = blend.1[i].lerp(m.data.normals[i], o).normalize_or_zero();
                    }
                }
                self.ty.face_add(0, w, blend);
                skin_from(m, blend, &posed.bones, pos, nrm);
            } else if open.iter().any(|&o| o > 0.01) {
                // a hand on its way to a new hold opens its fingers
                let blend = &mut self.blend;
                blend.0.clone_from(&self.curled[k].0);
                blend.1.clone_from(&self.curled[k].1);
                for (i, side) in self.hand_of[k].iter().enumerate() {
                    if *side >= 0 && open[*side as usize] > 0.01 {
                        let o = open[*side as usize];
                        blend.0[i] = blend.0[i].lerp(m.data.positions[i], o);
                        blend.1[i] = blend.1[i].lerp(m.data.normals[i], o).normalize_or_zero();
                    }
                }
                skin_from(m, blend, &posed.bones, pos, nrm);
            } else {
                skin_from(m, &self.curled[k], &posed.bones, pos, nrm);
            }

            // Keep the hands and forearms in the cab. Collapse each upper arm onto its
            // posed elbow so the joining triangles close there instead of stretching back
            // towards the shoulder. Other views use the complete, freshly skinned figure.
            if mirror_only && self.show_body_in_cab {
                fold_head(m, pos);
            } else if mirror_only && self.show_hands_in_cab {
                let (hand_of, arm_of) = (&self.hand_of[k], &self.arm_of[k]);
                let count = pos.len().min(hand_of.len()).min(arm_of.len());
                for i in 0..count {
                    if hand_of[i] >= 0 {
                        continue;
                    }
                    let inf = &m.skin[i];
                    if arm_of[i] >= 0 {
                        let side = arm_of[i] as usize;
                        let upper: f32 = (0..inf.n.max(1) as usize)
                            .filter(|&j| inf.slot[j] as usize == UPPER_ARM_SLOT[side])
                            .map(|j| if inf.n <= 1 { 1.0 } else { inf.weight[j] })
                            .sum();
                        if upper > 0.5 {
                            pos[i] = posed.elbow[side];
                        }
                    } else {
                        let here = pos[i];
                        pos[i] = posed
                            .elbow
                            .iter()
                            .copied()
                            .min_by(|a, b| {
                                a.distance_squared(here)
                                    .total_cmp(&b.distance_squared(here))
                            })
                            .unwrap_or(here);
                    }
                }
            }

            renderer.update_mesh(scene, self.meshes[k].0, pos, nrm, &m.data.uvs);
        }
        omsi_sim::human::tail::debug_dump("driver", &self.ty, &self.skins);
        self.place(renderer, scene, v, render);
    }

    fn place(
        &self,
        renderer: &Renderer,
        scene: &mut Scene,
        v: &impl DriverCar,
        render: &crate::VehicleRender,
    ) {
        let h = self.heading.to_radians();
        let body = v.body_rotation();
        // (on the sprung seat: the driver rides up and down with it, as the seat's mesh and
        // the driver's eye do, as in OMSI 2, #4353)
        let anchor = self.anchor() + Vec3::Z * v.seat_travel();
        let at = v.position() + body.transform_point3(anchor).as_dvec3();
        let xf = body * Mat4::from_rotation_z(-h);
        if let Some(mut look) = self.alive.as_ref().and_then(|(a, bones)| a.look(&self.ty, bones, Quat::from_mat4(&xf))) {
            if self.at_own_eyes {
                // (seen from its own seat by night, a figure's eyes would light its arms up
                // before the driver's nose)
                look[10][3] *= 0.25;
            }
            for m in &self.looks.0 {
                renderer.set_figure_look(scene, *m, &look);
            }
        }
        // lit by the seat's four lamps as Omsi.exe lights a seated person (0x62f7b8 enables
        // them as Direct3D lights for the figure): the bus meshes' point lights, coloured,
        // falling off with distance and only on the side facing them. (A flat warm term of
        // the lamps' sum lit the figure evenly on every side, glowing in the dark cab.)
        let (first, count) = render
            .seat_lamps(v.ty().model.interior_lights.len(), &self.lamps)
            .unwrap_or((0, 0));
        for (_, inst) in &self.meshes {
            renderer.set_transform(scene, *inst, at, xf);
            renderer.set_interior(scene, *inst, 0.0);
            renderer.set_interior_lamps(scene, *inst, first, count);
        }
    }
}

impl DriverFigure {
    /// The wheel's frame as it stands now (model frame): centre, axis towards the driver, up
    /// and right in its plane. An adjustable column (the SD202's) tilts the whole wheel, and
    /// holds reckoned in the resting frame put the fists beside the tilted rim.
    fn wheel_frame(w: &Wheel, v: &impl DriverCar) -> (Mat4, Vec3, Vec3, Vec3, Vec3) {
        let turn = v.mesh_transform(w.mesh).unwrap_or(Mat4::IDENTITY);
        let centre = turn.transform_point3(w.centre);
        let axis = turn.transform_vector3(w.axis).normalize_or(w.axis);
        let mut up = (Vec3::Z - axis * axis.dot(Vec3::Z)).normalize_or_zero();
        if up.length_squared() < 0.5 {
            up = w.up;
        }
        let right = up.cross(axis).normalize_or(w.right);
        let right = if right.dot(w.right) < 0.0 {
            -right
        } else {
            right
        };
        (turn, centre, axis, up, right)
    }

    /// How far the wheel is turned, seen from the driver (degrees clockwise): from its
    /// variable (all the turns of a lock to lock), its sign found from the mesh as turned now
    /// (within one turn).
    fn wheel_angle(&mut self, v: &impl DriverCar) -> Option<f32> {
        let w = self.wheel.as_ref()?;
        let (turn, _, _, up, right) = Self::wheel_frame(w, v);
        let up_now = turn.transform_vector3(w.up).normalize_or(w.up);
        let seen = up_now.dot(right).atan2(up_now.dot(up)).to_degrees();
        let by_var =
            v.var(&w.var).unwrap_or(0.0) * v.anim_factor(w.mesh, w.anim).unwrap_or(w.factor);
        if let Some(her) = &mut self.her {
            let (way, was) = (self.sign, her.wheel_was.replace((seen, by_var)));
            self.sign = way_round(was, (seen, by_var), way);
            let theta = (by_var * self.sign).clamp(-3600.0, 3600.0);
            if self.sign != way && self.hands_placed {
                // (the other way round than it was taken to be: the hands stay where they are)
                let on = self.last_theta - theta;
                self.hands.iter_mut().for_each(|h| h.on_rim += on);
                self.last_theta = theta;
            }
            self.theta = theta;
            return Some(theta);
        }
        if seen.abs() > 10.0 && seen.abs() < 170.0 {
            self.sign = if wrap(by_var - seen).abs() <= wrap(-by_var - seen).abs() {
                1.0
            } else {
                -1.0
            };
        }
        let theta = if self.sign != 0.0 {
            by_var * self.sign
        } else {
            seen
        };
        self.theta = theta.clamp(-3600.0, 3600.0);
        Some(self.theta)
    }

    /// Move the hands with the wheel turned to `theta`: each turns with the rim while it
    /// stays within its range; one turned out of it lets go and takes the rim again further
    /// back while the other holds on (the rim slides through a hand only while the other is
    /// off it); held still a while, the wheel gets its hands back at their rest.
    fn steer_hands(&mut self, theta: f32, dt: f32) {
        // OMSI_DRIVER_HANDS=<left>,<right>: both hands held at these angles (grip close-ups)
        if let Some(a) = omsi_cfg::flags::OMSI_DRIVER_HANDS.var().and_then(|s| {
            let v: Vec<f32> = s.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            (v.len() == 2).then(|| [v[0], v[1]])
        }) {
            self.hands = [0, 1].map(|k| Hand {
                on_rim: a[k] - theta,
                mv: None,
            });
            self.hands_placed = true;
            return;
        }
        if !self.hands_placed {
            for k in 0..2 {
                self.hands[k] = Hand {
                    on_rim: self.rest[k] - theta,
                    mv: None,
                };
            }
            self.hands_placed = true;
            self.last_theta = theta;
            self.still = 0.0;
            return;
        }
        let turned = theta - self.last_theta;
        self.last_theta = theta;
        if dt > 0.0 {
            self.rate += (turned / dt - self.rate) * (dt / 0.15).min(1.0);
        }
        if turned.abs() < 12.0 * dt.max(1e-3) {
            self.still += dt;
        } else {
            self.still = 0.0;
        }
        for k in 0..2 {
            if let Some(m) = &mut self.hands[k].mv {
                m.t = (m.t + dt / m.dur).clamp(0.0, 1.0);
                if m.t >= 1.0 {
                    self.hands[k] = Hand {
                        on_rim: m.to - theta,
                        mv: None,
                    };
                }
            }
        }
        let (slip, go_on) = if self.her.is_some() {
            (HER_SLIP, HER_GO_ON)
        } else {
            (SLIP, GO_ON)
        };
        let range = self.range;
        let inside = |k: usize, a: f32| a >= range[k].0 && a <= range[k].1;
        // The hand that is off at the gear lever holds nothing: it takes no part in the
        // shuffling, and the other one must not let go meanwhile.
        let away = self.away();
        // With a shift waiting to start, no hand sets out on a new regrip (the one that
        // stays on the rim would be busy just when the other is to leave it).
        let freeze = self.shift.pending;
        // the hand furthest out of its range goes first
        let mut order = [0usize, 1];
        let out_by = |h: &Hand, k: usize| {
            let a = h.on_rim + theta;
            (range[k].0 - a).max(a - range[k].1)
        };
        if out_by(&self.hands[1], 1) > out_by(&self.hands[0], 0) {
            order = [1, 0];
        }
        // A driver lets go a moment before the hand gets to the end of its reach, not after it:
        // the faster the wheel turns, the sooner.
        let lead = (self.rate * REGRIP_LEAD).clamp(-LEAD_MAX, LEAD_MAX);
        for k in order {
            if self.hands[k].mv.is_some() || away[k] {
                if away[k] && self.her.is_some() {
                    // (what she comes back to is not left to go round with the wheel)
                    let (lo, hi) = range[k];
                    self.hands[k].on_rim =
                        (self.hands[k].on_rim + theta).clamp(lo - slip, hi + slip) - theta;
                }
                continue;
            }
            let a = self.hands[k].on_rim + theta;
            let ahead = a + lead;
            if inside(k, a) && inside(k, ahead) {
                continue;
            }
            let (lo, hi) = self.range[k];
            // With the other hand at the gear lever this one is the wheel's only: it pushes
            // the wheel round as far as it goes and only then takes it again further back.
            let lone = away[1 - k];
            // Always keep both hands on wheel unless shifting (rare and brief)
            let can_regrip = self.hands[1 - k].mv.is_none()
                && !freeze
                && (!lone || a > hi + ONE_HAND_OVER || a < lo - ONE_HAND_OVER);
            // (the other hand keeps hold meanwhile, sliding if it has to)
            if can_regrip {
                // back against the turn, towards the other end of the range
                let up = if a > hi {
                    true
                } else if a < lo {
                    false
                } else {
                    ahead > hi
                };
                let to = regrip_to((lo, hi), up);
                let to = if (to - self.rest[k]).abs() > 90.0 {
                    self.rest[k]
                } else {
                    to
                };
                // (from where the hand is now: a hand that slid is already past the range)
                let from = a;
                // an unhurried reach back, only a little quicker the faster the wheel turns
                // (at a tenth of a second a hand flew back to its hold); a lone hand is
                // quicker, the wheel has none else
                let dur = (0.38 + (to - from).abs() / 350.0) / (1.0 + self.rate.abs() / 2000.0);
                let dur = dur.max(0.32);
                self.hands[k] = Hand {
                    on_rim: self.hands[k].on_rim,
                    mv: Some(Regrip::new(from, to, dur, self.rate, go_on)),
                };
            } else {
                // the rim slides through the hand past its range: the hand goes on with it
                // less and less over SLIP degrees (stopped dead at a limit, it jumped)
                let (lo, hi) = self.range[k];
                let before = self.hands[k].on_rim + theta - turned;
                let over = (lo - before).max(before - hi).max(0.0);
                let outward = (before > hi && turned > 0.0) || (before < lo && turned < 0.0);
                let follow = if outward {
                    1.0 - smooth(over / slip)
                } else {
                    1.0
                };
                let now = (before + turned * follow).clamp(lo - slip, hi + slip);
                self.hands[k].on_rim = now - theta;
            }
        }
        if self.still > SETTLE_AFTER
            && self.hands.iter().all(|h| h.mv.is_none())
            && !away.iter().any(|&a| a)
        {
            let far = |k: usize| (self.hands[k].on_rim + theta - self.rest[k]).abs();
            let k = if far(0) >= far(1) { 0 } else { 1 };
            // (a character's gestures start from where her hands rest)
            if far(k) > if self.her.is_some() { 5.0 } else { 22.0 } {
                let from = self.hands[k].on_rim + theta;
                self.hands[k].mv = Some(Regrip::new(
                    from,
                    self.rest[k],
                    0.45 + (self.rest[k] - from).abs() / 300.0,
                    0.0,
                    go_on,
                ));
                self.still = 0.0;
            }
        }
    }

    /// Where the wrists go and how the hands lie: each fist closed round the rim at the angle
    /// its hand is at, the wrist continuing the forearm; a hand on its way to a new hold
    /// lifted off the rim towards the driver.
    /// `dt` eases each hand's frame towards the one its hold asks for (0 takes it at once).
    fn hand_targets(&mut self, v: &impl DriverCar, dt: f32) -> Option<Targets> {
        let w = self.wheel.as_ref()?;
        let (_, centre, axis, up, right) = Self::wheel_frame(w, v);
        let h = self.heading.to_radians();
        let fwd = Vec3::new(h.sin(), h.cos(), 0.0);
        let mut t = Targets {
            grips: [Vec3::ZERO; 2],
            frames: [(Vec3::ZERO, Vec3::ZERO); 2],
            tubes: [Vec3::ZERO; 2],
        };
        let lever = self.lever_target(v, fwd);
        for k in 0..2 {
            let (seen, lift) = self.hands[k].seen(self.theta);
            let a = seen.to_radians();
            let (radial, along) = rim_at(up, right, a);
            let tube = centre + radial * w.radius + (axis * 0.85 + radial * 0.3) * (LIFT * lift);
            // the forearm: from the elbow as last posed, else from about where it will be
            let elbow = self.elbows.map(|e| e[k]).unwrap_or(
                self.hip + Vec3::Z * 0.2 - fwd * 0.05 + (tube - centre).with_z(0.0) * 0.5,
            );
            let fore = (tube - elbow).normalize_or(fwd);
            let want = roll_for(fore, radial, along, axis);
            let roll = match self.rolls[k] {
                Some(r) if dt > 0.0 => r + (want - r) * (1.0 - (-dt / ROLL_EASE).exp()),
                _ => want,
            };
            self.rolls[k] = Some(roll);
            let (dir, palm) = fist_at(roll, fore, radial, along, axis);
            // The hand that works the gear lever leaves the rim for the knob (a little
            // lifted on the way) and turns into the hold the knob asks for.
            let mut tube = tube;
            let (mut dir, mut palm) = (dir, palm);
            if let Some((lh, e, knob, ldir, lpalm)) = lever {
                if lh == k {
                    tube = tube.lerp(knob, e) + Vec3::Z * (0.04 * (e * std::f32::consts::PI).sin());
                    let q = frame_quat(dir, palm)
                        .slerp(frame_quat(ldir, lpalm), e)
                        .normalize();
                    dir = q * Vec3::X;
                    palm = q * Vec3::Y;
                }
            }
            // the hand turns into its new frame over a moment, not in one frame
            let (dir, palm) = match self.frames[k] {
                Some((d0, p0)) if dt > 0.0 => {
                    let q0 = glam::Quat::from_mat3(&glam::Mat3::from_cols(d0, p0, d0.cross(p0)))
                        .normalize();
                    let q1 =
                        glam::Quat::from_mat3(&glam::Mat3::from_cols(dir, palm, dir.cross(palm)))
                            .normalize();
                    let q = q0.slerp(q1, 1.0 - (-dt / FRAME_EASE).exp()).normalize();
                    (q * Vec3::X, q * Vec3::Y)
                }
                _ => (dir, palm),
            };
            self.frames[k] = Some((dir, palm));
            let knuckle = tube - palm * self.grip_radius;
            t.grips[k] = knuckle - dir * self.knuckles;
            t.frames[k] = (dir, palm);
            t.tubes[k] = tube;
        }
        Some(t)
    }

    /// The pose input of the driver at the wheel (the grips in the person's frame).
    fn pose_input(&self, targets: Option<&Targets>, fwd: Vec3) -> PoseInput<'static> {
        let h = self.heading.to_radians();
        let turn_person = move |d: Vec3| {
            Vec3::new(
                d.x * h.cos() - d.y * h.sin(),
                d.x * h.sin() + d.y * h.cos(),
                d.z,
            )
        };
        let floor = self.floor + fwd * self.slide;
        let hip = self.hip + fwd * self.slide;
        PoseInput {
            activity: Activity::Sit,
            origin: floor.as_dvec3(),
            heading: self.heading as f64,
            frame: 1,
            seat: Some(self.to_person(hip)),
            look: Some(self.to_person(hip + fwd * 20.0 + Vec3::Z * 0.4)),
            grips: targets.map(|t| [0, 1].map(|k| self.to_person(t.grips[k]) + self.grip_fix[k])),
            grip_frames: targets.map(|t| t.frames.map(|(d, p)| (turn_person(d), turn_person(p)))),
            grip_lean: self.lean,
            ..Default::default()
        }
    }

    /// A model-frame point in the person's frame (feet at the slid floor point, facing the
    /// seat's heading), and back.
    fn to_person(&self, q: Vec3) -> Vec3 {
        let h = self.heading.to_radians();
        let d = q - (self.floor + Vec3::new(h.sin(), h.cos(), 0.0) * self.slide);
        Vec3::new(
            d.x * h.cos() - d.y * h.sin(),
            d.x * h.sin() + d.y * h.cos(),
            d.z,
        )
    }

    fn from_person(&self, d: Vec3) -> Vec3 {
        let h = self.heading.to_radians();
        let floor = self.floor + Vec3::new(h.sin(), h.cos(), 0.0) * self.slide;
        floor
            + Vec3::new(
                d.x * h.cos() + d.y * h.sin(),
                -d.x * h.sin() + d.y * h.cos(),
                d.z,
            )
    }

    /// Keep the posed elbows (person frame) for the next hands' frames; how far they moved.
    fn keep_elbows(&mut self, posed: &[Vec3; 2]) -> f32 {
        let now = posed.map(|e| self.from_person(e));
        let moved = self
            .elbows
            .map(|e| (0..2).map(|k| (e[k] - now[k]).length()).fold(0.0, f32::max))
            .unwrap_or(1.0);
        self.elbows = Some(now);
        moved
    }

    /// Move the wrists' targets by `gain` of what separates the bar the posed fingers hold
    /// from the rim (`tubes`, person frame); the largest distance left.
    fn correct_grips(
        &mut self,
        bones: &[glam::Affine3A],
        tubes: [Vec3; 2],
        gain: f32,
        which: [bool; 2],
    ) -> f32 {
        let mut worst = 0.0f32;
        for k in (0..2).filter(|&k| which[k]) {
            let Some(rest) = self.grip_rest[k] else {
                continue;
            };
            let Some(b) = bones.get(hand_slot(k)) else {
                continue;
            };
            let held = Vec3::from(b.transform_point3a(rest.into()));
            let err = tubes[k] - held;
            if !err.is_finite() {
                continue;
            }
            worst = worst.max(err.length());
            // (a few millimetres a frame at most: a larger step read as the hand jumping)
            let step = err * gain;
            let step = if gain < 1.0 {
                step.clamp_length_max(FIX_STEP)
            } else {
                step
            };
            let fix = self.grip_fix[k] + step;
            self.grip_fix[k] = fix.clamp_length_max(0.15);
        }
        worst
    }
}

impl DriverFigure {
    /// Which hands are off at the gear lever (and so hold nothing).
    /// How far the wrists are (m, the worst of the two) from where a driver's would be: the
    /// shoulder-to-wrist distance over what an arm bent as a driver holds it allows
    /// (`ARM_RATIO` of its length). The shoulders are taken from the hip and the lean; the
    /// elbows and wrists are as posed (person frame).
    fn arm_excess(&self, elbow: &[Vec3], wrist: &[Vec3]) -> f32 {
        let h = self.heading.to_radians();
        let fwd = Vec3::new(h.sin(), h.cos(), 0.0);
        let hip = self.to_person(self.hip + fwd * self.slide);
        let l = self.lean.to_radians();
        let up = Vec3::new(0.0, l.sin(), l.cos());
        let mut worst = 0.0f32;
        for k in 0..2 {
            if k >= elbow.len() || k >= wrist.len() {
                continue;
            }
            let side = if k == 1 { 1.0 } else { -1.0 };
            let shoulder = hip + up * 0.55 + Vec3::new(0.14 * side, 0.0, 0.0);
            let arm = UPPER_ARM + (wrist[k] - elbow[k]).length();
            let excess = (wrist[k] - shoulder).length() - ARM_RATIO * arm;
            if excess.is_finite() {
                worst = worst.max(excess);
            }
        }
        worst
    }

    fn away(&self) -> [bool; 2] {
        let mut a = [false; 2];
        if let Some(sh) = &self.shifter {
            a[sh.hand] = self.shift.w > 0.0;
        }
        if let Some(her) = &self.her {
            // (a gesture has taken it)
            for (a, off) in a.iter_mut().zip(her.hand_off()) {
                *a |= off > 0.05;
            }
        }
        a
    }

    /// How far the fingers of hand `k` are open on their way to the knob and back (0 closed).
    fn shift_open(&self, k: usize) -> f32 {
        match &self.shifter {
            Some(sh) if sh.hand == k && self.shift.w > 0.0 && self.shift.w < 1.0 => {
                0.45 * (smooth(self.shift.w) * std::f32::consts::PI).sin().powi(2)
            }
            _ => 0.0,
        }
    }

    /// Watches the lever, the clutch and the bus's speed and moves the shifting hand between
    /// the rim and the knob: `Away` -> `Reach` -> `Hold` -> `Back` -> `Away`.
    fn update_shift(&mut self, v: &impl DriverCar, dt: f32) {
        let Some(sh) = self.shifter.as_ref() else {
            return;
        };
        if !(dt > 0.0) {
            return;
        }
        let dt = dt.min(0.1);
        let (hand, grab) = (sh.hand, sh.grab);
        let turn = v.mesh_transform(sh.mesh).unwrap_or(Mat4::IDENTITY);
        let knob = turn.transform_point3(grab);
        let vars: Vec<f32> = sh.vars.iter().map(|n| v.var(n).unwrap_or(0.0)).collect();
        let clutch = sh.clutch.as_ref().and_then(|n| v.var(n)).unwrap_or(0.0);

        // The hand left on the rim: is the wheel being turned too much for one hand?
        let other = 1 - hand;
        let a = self.hands[other].on_rim + self.theta;
        let out = (self.range[other].0 - a).max(a - self.range[other].1);
        let busy = self.rate.abs() > 70.0 || out > 5.0;
        let calm = self.rate.abs() < 60.0 && out <= 0.0;
        let hands_free = self.hands[0].mv.is_none() && self.hands[1].mv.is_none();
        // A gear being engaged comes before the wheel: the hand that is to work the lever
        // drops whatever it was doing, only the hand that stays on the rim must not be in
        // the middle of a regrip (or the wheel would be left with no hand at all).
        let other_free = self.hands[other].mv.is_none();

        let st = &mut self.shift;

        // Speed from the position: stopped for a while / moving again (with hysteresis).
        let speed = st
            .last_pos
            .map(|p| ((v.position() - p).length() / dt as f64) as f32)
            .unwrap_or(0.0);
        st.last_pos = Some(v.position());
        if speed < STOP_SPEED {
            st.still_for += dt;
        } else if speed > GO_SPEED {
            st.still_for = 0.0;
            st.stopped = false;
        }
        if st.still_for > STOP_AFTER {
            st.stopped = true;
        }
        st.cool = (st.cool - dt).max(0.0);

        // A gear is being engaged: the knob moves, a watched variable changes.
        let knob_speed = st
            .last_knob
            .map(|k| (knob - k).length() / dt)
            .unwrap_or(0.0);
        st.last_knob = Some(knob);
        let var_moved = st.last_vars.len() == vars.len()
            && st
                .last_vars
                .iter()
                .zip(&vars)
                .any(|(a, b)| (a - b).abs() > 1e-3);
        st.last_vars = vars;
        let clutch_edge = clutch > 0.5 && st.last_clutch <= 0.5;
        st.last_clutch = clutch;
        let active = knob_speed > LEVER_MOVING || var_moved;
        if active || clutch_edge {
            st.idle = 0.0;
            if matches!(st.phase, ShiftPhase::Away | ShiftPhase::Back) {
                st.pending = true;
            }
        } else {
            st.idle += dt;
        }

        // The driver's own push on the knob, for levers that do not move by themselves: it
        // starts with the shift, runs once the hand is on the knob, and fades out by itself
        // as the model's lever moves (the hand follows that instead).
        if active && !st.was_active && st.stroke >= 1.0 {
            st.stroke = 0.0;
            st.event_from = knob;
            st.event_travel = 0.0;
        }
        st.was_active = active;
        if st.stroke < 1.0 {
            st.event_travel = st.event_travel.max((knob - st.event_from).length());
            if st.phase == ShiftPhase::Hold {
                st.stroke += dt / STROKE_TIME;
            }
        }

        let rests = self.her.as_ref().is_none_or(|h| h.fit.lever_rest);
        let want = (st.stopped && rests && st.cool <= 0.0 && calm) || st.pending;
        // Set when the hand sets out for the knob this frame: whether for a shift.
        let mut start: Option<bool> = None;
        match st.phase {
            ShiftPhase::Away => {
                if want {
                    let go = if st.pending { other_free } else { hands_free };
                    if go {
                        start = Some(st.pending);
                        st.phase = ShiftPhase::Reach;
                        st.pending = false;
                        st.waiting = 0.0;
                    } else {
                        st.waiting += dt;
                        if st.waiting > SHIFT_WAIT {
                            st.pending = false;
                            st.waiting = 0.0;
                        }
                    }
                } else {
                    st.waiting = 0.0;
                }
            }
            ShiftPhase::Reach => {
                st.w = (st.w + dt / st.reach).min(1.0);
                if st.w >= 1.0 {
                    st.phase = ShiftPhase::Hold;
                } else if busy && st.idle > 0.8 {
                    st.phase = ShiftPhase::Back;
                    st.cool = 1.5;
                }
            }
            ShiftPhase::Hold => {
                st.w = 1.0;
                // Very brief hold: hand on knob for minimal time, then back to wheel
                if busy && st.idle > 0.8 {
                    st.phase = ShiftPhase::Back;
                    st.cool = 1.5;
                } else if !(st.stopped && rests) && st.idle > HOLD_AFTER && st.stroke >= 1.0 {
                    st.phase = ShiftPhase::Back;
                }
            }
            ShiftPhase::Back => {
                if want {
                    start = Some(st.pending);
                    st.phase = ShiftPhase::Reach;
                    st.pending = false;
                } else {
                    st.w = (st.w - dt / BACK_TIME).max(0.0);
                    if st.w <= 0.0 {
                        st.phase = ShiftPhase::Away;
                        st.stroke = 1.0;
                    }
                }
            }
        }
        if let Some(event) = start {
            st.reach = if event { REACH_FAST } else { REACH_TIME };
            // (off the rim from this very frame: no regrip may start for this hand now)
            st.w = st.w.max(0.001);
            // A regrip under way is dropped where the hand is: it goes to the lever from
            // there, the wheel's shuffling not holding it back.
            if self.hands[hand].mv.is_some() {
                let (at, _) = self.hands[hand].seen(self.theta);
                self.hands[hand] = Hand {
                    on_rim: at - self.theta,
                    mv: None,
                };
            }
        }
    }

    /// Where the shifting hand is headed: its side, how far it has got (0..1, eased), the
    /// knob now, and the hand's frame there (wrist to knuckles, palm), or `None` with the
    /// hand on the rim.
    fn lever_target(
        &self,
        v: &impl DriverCar,
        fwd: Vec3,
    ) -> Option<(usize, f32, Vec3, Vec3, Vec3)> {
        let sh = self.shifter.as_ref()?;
        let st = &self.shift;
        if st.w <= 0.0 {
            return None;
        }
        let turn = v.mesh_transform(sh.mesh).unwrap_or(Mat4::IDENTITY);
        let mut knob = turn.transform_point3(sh.grab);
        let axis = turn.transform_vector3(sh.axis).normalize_or(sh.axis);
        if st.stroke < 1.0 {
            let amp = 1.0 - smooth(st.event_travel / STROKE_FADE);
            knob += fwd * (STROKE * amp * (st.stroke.clamp(0.0, 1.0) * std::f32::consts::PI).sin());
        }
        let h = self.heading.to_radians();
        let right = Vec3::new(h.cos(), -h.sin(), 0.0);
        let side = if sh.hand == 1 { 1.0 } else { -1.0 };
        let shoulder = self.hip + fwd * self.slide + Vec3::Z * 0.55 + right * (0.14 * side);
        // The palm lies on the knob's end; the fingers point the way the arm comes from.
        let palm = -axis;
        let reach = knob - shoulder;
        let mut dir = reach - palm * reach.dot(palm);
        if dir.length_squared() < 1e-4 {
            dir = fwd - palm * fwd.dot(palm);
        }
        let dir = dir.normalize_or(fwd);
        Some((sh.hand, smooth(st.w), knob, dir, palm))
    }
}

/// Where the closed hands hold a bar the fingers go round at `radius` (its own and their half
/// thickness), rest frame: fingers with bones of their own lie where they say.
fn held_bar(ty: &HumanType, radius: f32) -> [Option<Vec3>; 2] {
    match &ty.hands {
        Some(h) => h.bar(radius - FINGER_HALF),
        None => grip_centres(ty, radius),
    }
}

/// Out to the rim and along it at `a` (radians from the top, clockwise seen by the driver).
fn rim_at(up: Vec3, right: Vec3, a: f32) -> (Vec3, Vec3) {
    (
        (up * a.cos() + right * a.sin()).normalize_or(up),
        (right * a.cos() - up * a.sin()).normalize_or(right),
    )
}

/// How far the fist is rolled round the rim (0: the fingers out over the rim's outer edge, the
/// palm on it from the driver's side; 90: the knuckles turned away from the driver, the palm
/// towards the wheel's middle, as round an upright wheel's sides): as near the forearm's line
/// as it goes, within what a wrist does. Where the forearm runs along the rim (the sides of a
/// flat wheel) its line says nothing about the roll and the fist keeps to the plain grip over
/// the outer edge (taken from the line alone, the palm flipped over there from frame to frame).
fn roll_for(fore: Vec3, radial: Vec3, along: Vec3, axis: Vec3) -> f32 {
    let (e1, e2) = (radial, -axis);
    let proj = fore - along * along.dot(fore);
    let want = proj
        .dot(e2)
        .atan2(proj.dot(e1))
        .to_degrees()
        .clamp(ROLL.0, ROLL.1);
    ROLL_PLAIN + (want - ROLL_PLAIN) * smooth((proj.length() - 0.2) / 0.4)
}

/// How a hand rolled so far round the rim lies: wrist to knuckles, and the way its palm faces.
fn fist_at(roll: f32, fore: Vec3, radial: Vec3, along: Vec3, axis: Vec3) -> (Vec3, Vec3) {
    let (e1, e2) = (radial, -axis);
    let (sr, cr) = roll.to_radians().sin_cos();
    let across = (e1 * cr + e2 * sr).normalize_or(e1);
    // the rim held diagonally, the knuckles turned towards the forearm's line
    let dir = turn_towards(across, fore, DIAGONAL.to_radians());
    // a right hand's thumb lies towards the top of the wheel on its right side, a left hand's
    // likewise on its left: the fingers close round the rim the way that puts it there (the
    // other way round was a mirrored hand, the thumb pointing down the rim and the fingers held
    // in over the top)
    let palm = dir.cross(along).normalize_or(-axis);
    (dir, (palm - dir * dir.dot(palm)).normalize_or(palm))
}

fn frame_quat(d: Vec3, p: Vec3) -> glam::Quat {
    glam::Quat::from_mat3(&glam::Mat3::from_cols(d, p, d.cross(p))).normalize()
}

/// The vehicle's first `[drivpos]` (as the vehicle gives it, see `DriverCar::driver_seat`).
fn seat_of(v: &impl DriverCar) -> Option<omsi_vehicle::cabin::PassPos> {
    v.driver_seat()
}

/// A driver's seat for a vehicle that names none: under the eyes of its driver's view, as far as
/// it is in the buses that have both (the middle of 113).
fn seat_by_view(ty: &omsi_sim::VehicleType) -> Option<omsi_vehicle::cabin::PassPos> {
    let views = &ty.def.cameras_driver;
    let eye = views.get(ty.def.camera_std % views.len().max(1))?.pos;
    // (in a car lower down, under its roof: a character with a cap came out through it)
    let down = if eye[2] < 1.4 { 0.9 } else { 0.73 };
    let hip = [eye[0], eye[1] + 0.11, eye[2] - down];
    log::info!("driver: no [drivpos] here: a seat under the driver's view at ({:.2}, {:.2}, {:.2})", hip[0], hip[1], hip[2]);
    Some(omsi_vehicle::cabin::PassPos {
        pos: hip,
        // (a car's floor is close under the seat)
        height: (hip[2] - 0.12).clamp(0.3, 0.43),
        rot: 0.0,
        illumination: [0, 1, 2, 3],
        file_index: 0,
        switch_var: None,
        taken_var: None,
    })
}

pub use omsi_sim::vehicle::{cabin_of, part_cab_seat};

/// `a` turned towards `b` by `max` radians at most (both unit vectors).
fn turn_towards(a: Vec3, b: Vec3, max: f32) -> Vec3 {
    let angle = a.angle_between(b);
    if angle <= max || !angle.is_finite() {
        return b;
    }
    let axis = a.cross(b).normalize_or_zero();
    if axis == Vec3::ZERO {
        return a;
    }
    glam::Quat::from_axis_angle(axis, max) * a
}

impl DriverFigure {
    /// Allow photo shutter samples to move the driver with the bus.
    pub fn instances(&self) -> impl Iterator<Item = usize> + '_ {
        self.meshes.iter().map(|m| m.1)
    }

    /// The figure at the wheel (the player's own when getting up).
    pub fn human_type(&self) -> Arc<HumanType> {
        self.ty.clone()
    }
}

fn wrap(a: f32) -> f32 {
    (a + 540.0).rem_euclid(360.0) - 180.0
}

/// The figures whose looks are kept apart (`omsi_render::MaterialExtra::figure`; two that share
/// a number share a face): every one at a wheel has the next even number, those on foot (the
/// player's, the other players') the odd ones, see [`on_foot`].
static NEXT_AT_A_WHEEL: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The number of the `n`-th figure on foot for [`figure_material`].
pub fn on_foot(n: usize) -> u32 {
    n as u32 * 2 + 1
}

/// The material of a player figure's surface (a type with `HumanType::figure`): what it is by
/// its texture's name (the visor's screen, hair, shell, lamps …), with its glTF factors.
pub fn figure_material(
    renderer: &Renderer,
    scene: &mut Scene,
    ty: &HumanType,
    m: &omsi_o3d::Material,
    tex: Option<omsi_render::TextureId>,
    alpha: AlphaMode,
    who: u32,
) -> omsi_render::MaterialId {
    let kind = omsi_render::FigureKind::from_number(omsi_sim::human::figure::surface_kind(&m.texture));
    let factors = m.metallic_roughness.filter(|_| ty.figure.is_some());
    let extra = omsi_render::MaterialExtra {
        // (a body: its cut-out hair and clothes are not leaves)
        solid: true,
        figure: kind.map(|k| (k, who)),
        pbr: omsi_render::PbrFactors { metallic: factors.map(|f| f[0]), roughness: factors.map(|f| f[1]), ..Default::default() },
        ..Default::default()
    };
    renderer.add_material_extra(scene, tex, alpha, [1.0; 4], false, None, None, None, None, [0.0; 3], extra)
}

/// How the driver's seat moves over the ground: the figure on it answers to it.
#[derive(Default)]
struct Ride {
    last: Option<DVec3>,
    vel: Vec3,
    acc: Vec3,
}

impl Ride {
    /// The speed (m/s) and the push of the seat (m/s²: x to the driver's right, y forwards),
    /// `fwd` where the seat faces in the bus's frame.
    fn advance(&mut self, at: DVec3, body: Mat4, fwd: Vec3, dt: f32) -> (f32, glam::Vec2) {
        let was = self.last.replace(at);
        if dt > 1e-4 {
            let step = was.map_or(Vec3::ZERO, |w| (at - w).as_vec3());
            if step.length() > 3.0 + 60.0 * dt {
                // (the bus was put somewhere else)
                *self = Ride { last: Some(at), ..Default::default() };
            } else {
                // (twice smoothed: the steps between frames are uneven)
                let vel = self.vel + (step / dt - self.vel) * (1.0 - (-dt / 0.10).exp());
                let acc = (vel - self.vel) / dt;
                self.acc += (acc - self.acc) * (1.0 - (-dt / 0.12).exp());
                self.vel = vel;
            }
        }
        let f = body.transform_vector3(fwd).normalize_or(Vec3::Y);
        let r = f.cross(body.transform_vector3(Vec3::Z)).normalize_or(Vec3::X);
        (self.vel.length(), glam::Vec2::new(self.acc.dot(r), self.acc.dot(f)))
    }
}

/// The driver figure: one of the map's `drivers.txt` (the human files OMSI draws at the
/// wheel of its buses - Spandau and Grundorf name `humans\\axyz\\man01.hum`; OMSI
/// reads the list with the map, the original), chosen by `pick`; without the list OMSI's own
/// driver figure `Humans/*/DBC_man04_driver.hum`. Each file is read once.
/// The figure `DriverFigure::new` gives a driver with this `pick` (the player's: [`player_type`]).
pub fn driver_type(world: &crate::World, pick: u64) -> Option<Arc<HumanType>> {
    let listed: Vec<std::path::PathBuf> = omsi_map::ailists::load_list(&world.map_dir.join("drivers.txt"))
        .iter()
        .map(|l| omsi_cfg::resolve_path(&world.root, l))
        .collect();
    let path = if listed.is_empty() {
        let mut found: Vec<std::path::PathBuf> = Vec::new();
        for r in omsi_cfg::content_dirs("Humans") {
            for (group, is_dir) in omsi_cfg::vfs::list_dir(&r).unwrap_or_default() {
                if !is_dir {
                    continue;
                }
                let d = r.join(&group);
                for (n, _) in omsi_cfg::vfs::list_dir(&d).unwrap_or_default() {
                    let lower = n.to_string_lossy().to_ascii_lowercase();
                    // (nor a figure that is the player's to choose)
                    if lower.ends_with(".hum") && lower.contains("driver") && !own::is_own(&d.join(&n)) {
                        found.push(d.join(&n));
                    }
                }
            }
        }
        found.sort_by_key(|p| {
            let n = p
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_ascii_lowercase();
            (!n.starts_with("dbc_man04"), n)
        });
        found.into_iter().next()?
    } else {
        listed[(pick % listed.len() as u64) as usize].clone()
    };
    cached_type(&path)
}

/// The player's figure: their own, else the map's (`driver_type` pick 0).
pub fn player_type(world: &crate::World) -> Option<Arc<HumanType>> {
    own_figure(&world.root).or_else(|| driver_type(world, 0))
}

/// How brightly a character's visor and lamps shine and how strong their halo is
/// (`MaterialExtra::shine`): just the picture's white - over it the tone curve bleaches the
/// yellow of the eyes to cream.
const SHINE: [f32; 2] = [1.0, 1.0];

/// The material of what shines by itself on a figure ([`glows`]): its own light in the texture's
/// colour, by day as by night. (Not an unlit one: that is a screen's, held under white by day and
/// dimmed to a seventh by night.)
pub fn shining_material(
    renderer: &Renderer,
    scene: &mut Scene,
    tex: omsi_render::TextureId,
    alpha: AlphaMode,
) -> omsi_render::MaterialId {
    let extra = omsi_render::MaterialExtra {
        solid: true,
        shine: SHINE,
        ..Default::default()
    };
    renderer.add_material_extra(
        scene,
        Some(tex),
        alpha,
        [1.0; 4],
        false,
        None,
        None,
        None,
        None,
        [1.0; 3],
        extra,
    )
}

/// Whether material `k` of mesh `mesh` shines by itself (a character's visor and lamps): see
/// [`shining_material`].
pub fn glows(ty: &HumanType, mesh: usize, k: usize) -> bool {
    ty.character
        .as_ref()
        .is_some_and(|c| c.emissive(mesh).get(k).copied().unwrap_or(false))
}

/// A driver figure's type, read once per file.
pub fn cached_type(path: &std::path::Path) -> Option<Arc<HumanType>> {
    type Read = Arc<std::sync::OnceLock<Option<Arc<HumanType>>>>;
    static TYPES: std::sync::Mutex<
        Option<std::collections::HashMap<std::path::PathBuf, Read>>,
    > = std::sync::Mutex::new(None);
    // (the list is free while a file is read: `own::read_ahead` reads big ones on its thread, and
    // only who asks for that very one waits for it)
    let read = {
        let mut types = TYPES.lock().unwrap_or_else(|e| e.into_inner());
        types.get_or_insert_with(Default::default).entry(path.to_path_buf()).or_default().clone()
    };
    read.get_or_init(|| {
        HumanType::load(path)
            .map_err(|e| log::warn!("driver {}: {e:#}", path.display()))
            .ok()
            .map(Arc::new)
    })
    .clone()
}

/// A character's texture as it was `read` the first time: hers take a seventh of a second to
/// decode, which is seen when she only changes the bus. (There are a handful of them; an ordinary
/// driver's, small ones, are read again as ever.)
fn kept_image(
    path: &std::path::Path,
    read: impl FnOnce() -> Option<Arc<omsi_texture::TextureData>>,
) -> Option<Arc<omsi_texture::TextureData>> {
    type Kept = std::collections::HashMap<std::path::PathBuf, Arc<omsi_texture::TextureData>>;
    static KEPT: std::sync::Mutex<Option<Kept>> = std::sync::Mutex::new(None);
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let kept = kept.get_or_insert_with(Default::default);
    if let Some(img) = kept.get(path) {
        return Some(img.clone());
    }
    let img = read()?;
    kept.insert(path.to_path_buf(), img.clone());
    Some(img)
}

/// Which way (1 or -1) a character's wheel turns with its variable, from how it is `seen` turned
/// and how far the variable has it, now and a moment ago: the way both change; before it has moved,
/// where they say the same. (Some wheels are drawn a quarter turn round with the road wheels
/// straight: by the angle alone those turned the other way now and then.)
fn way_round(was: Option<(f32, f32)>, (seen, by_var): (f32, f32), so_far: f32) -> f32 {
    if let Some((seen_then, then)) = was {
        let (a, b) = (wrap(seen - seen_then), by_var - then);
        if (0.2..90.0).contains(&b.abs()) && (a.abs() - b.abs()).abs() < 0.3 * b.abs() {
            return if a * b > 0.0 { 1.0 } else { -1.0 };
        }
    }
    let same = |sign: f32| wrap(by_var * sign - seen).abs() < 2.0;
    match so_far {
        0.0 if same(-1.0) && !same(1.0) => -1.0,
        0.0 => 1.0,
        way => way,
    }
}

/// Where on the rim (degrees, seen from the seat) a hand turned out of its range takes hold
/// again: `up` out of its upper end.
fn regrip_to((lo, hi): (f32, f32), up: bool) -> f32 {
    // (in a cab with little room for her elbows the whole range may be less than that: a hold
    // past its other end was let go of again at once, and so for ever, on a wheel held still)
    let back = REGRIP_BACK.min((hi - lo) * 0.5);
    if up { lo + back } else { hi - back }
}

/// A figure's meshes with their instances, and the materials and textures they are drawn with,
/// for whoever needs one next.
fn give_back(
    gpu: &mut crate::GpuCache,
    renderer: &Renderer,
    scene: &mut Scene,
    meshes: Vec<(MeshId, usize)>,
    looks: (Vec<omsi_render::MaterialId>, Vec<omsi_render::TextureId>),
) {
    for (mesh, inst) in meshes {
        renderer.remove_instance(scene, inst);
        let slots = renderer.instance_slots(scene, inst);
        gpu.free_instances.entry(slots).or_default().push(inst);
        renderer.free_mesh(scene, mesh);
        gpu.free_meshes.push(mesh);
    }
    for m in looks.0 {
        gpu.free_material(renderer, scene, m);
    }
    for t in looks.1 {
        renderer.free_texture(scene, t);
        gpu.free_textures.push(t);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_figure_let_go_leaves_nothing_on_the_card() {
        let mut d = wgpu::InstanceDescriptor::new_without_display_handle();
        d.backends = wgpu::Backends::NOOP;
        d.backend_options.noop = wgpu::NoopBackendOptions { enable: true };
        let options = omsi_render::RenderOptions {
            msaa: 1,
            ssao: false,
            shadow_size: 1024,
            ..Default::default()
        };
        let renderer = pollster::block_on(Renderer::new_with(
            &wgpu::Instance::new(d),
            None,
            Some(wgpu::TextureFormat::Rgba8UnormSrgb),
            options,
        ))
        .unwrap();
        let mut scene = renderer.new_scene();
        let before = renderer.texture_bytes(&scene);
        let mut gpu = crate::GpuCache::default();
        let data = omsi_geometry::MeshData {
            positions: vec![Vec3::ZERO, Vec3::X, Vec3::Y],
            normals: vec![Vec3::Z; 3],
            uvs: vec![glam::Vec2::ZERO; 3],
            indices: vec![0, 1, 2],
            ..Default::default()
        };
        let tex = renderer.add_texture(
            &mut scene,
            &omsi_texture::Image {
                width: 64,
                height: 64,
                rgba: vec![255; 64 * 64 * 4],
                has_alpha: false,
            },
            false,
        );
        let mats = vec![
            shining_material(&renderer, &mut scene, tex, AlphaMode::Opaque),
            renderer.add_material(&mut scene, Some(tex), AlphaMode::Test, [1.0; 4], false),
        ];
        let mesh = renderer.add_mesh(&mut scene, &data);
        let inst =
            renderer.add_instance(&mut scene, mesh, DVec3::ZERO, Mat4::IDENTITY, mats.clone());
        // (posed for a picture that is not drawn any more)
        renderer.update_mesh(&mut scene, mesh, &data.positions, &data.normals, &data.uvs);
        assert!(renderer.texture_bytes(&scene) > before + 16_000);
        give_back(
            &mut gpu,
            &renderer,
            &mut scene,
            vec![(mesh, inst)],
            (mats, vec![tex]),
        );
        assert_eq!(renderer.texture_bytes(&scene), before);
        assert_eq!(
            (
                gpu.free_meshes.pop(),
                gpu.free_textures.pop(),
                gpu.free_instances.values_mut().find_map(|l| l.pop())
            ),
            (Some(mesh), Some(tex), Some(inst))
        );
    }

    #[test]
    fn a_wheel_drawn_a_quarter_turn_round_turns_one_way_only() {
        for (sign, off) in [
            (1.0f32, 0.0f32),
            (-1.0, 0.0),
            (1.0, 90.0),
            (-1.0, 90.0),
            (1.0, -133.0),
            (-1.0, 180.0),
        ] {
            let (mut was, mut way) = (None, 0.0);
            let mut x = 0.0f32;
            for k in 0..900 {
                x += if (200..600).contains(&k) { -4.0 } else { 4.0 };
                // (held still now and then)
                for _ in 0..1 + k % 2 {
                    let now = (wrap(x * sign + off), x);
                    way = way_round(was.replace(now), now, way);
                    // (known from the second look on, at any angle)
                    assert!(k == 0 || way == sign, "{sign} {off} at {x}: {way}");
                }
            }
        }
        // parked with the wheels turned: known at once where it is drawn as it says
        assert_eq!(way_round(None, (-40.0, 400.0), 0.0), -1.0);
    }

    #[test]
    fn a_characters_picture_is_read_once() {
        let path = std::path::Path::new("a figure of this test/body.png");
        let picture = Arc::new(omsi_texture::TextureData {
            width: 1,
            height: 1,
            format: omsi_texture::PixelFormat::Rgba8,
            levels: vec![vec![255; 4]],
            has_alpha: false,
            gpu_mips: false,
        });
        let mut read = 0;
        for _ in 0..3 {
            let got = kept_image(path, || {
                read += 1;
                Some(picture.clone())
            });
            assert!(got.is_some_and(|g| Arc::ptr_eq(&g, &picture)));
        }
        assert_eq!(read, 1);
        // (one that cannot be read is tried again)
        let missing = std::path::Path::new("a figure of this test/none.png");
        assert!(
            kept_image(missing, || None).is_none()
                && kept_image(missing, || Some(picture.clone())).is_some()
        );
    }

    #[test]
    fn a_hand_takes_hold_again_well_inside_its_range_however_narrow_the_cab() {
        for (lo, hi) in [
            RANGE[0],
            RANGE[1],
            (55.0, 87.5),
            (-87.5, -55.0),
            (50.0, 95.0),
        ] {
            for up in [false, true] {
                let to = regrip_to((lo, hi), up);
                assert!(to > lo + 10.0 && to < hi - 10.0, "{to} of {lo} to {hi}");
            }
        }
        // (an ordinary driver's: 40 degrees from the far end)
        assert_eq!(
            [regrip_to(RANGE[1], true), regrip_to(RANGE[1], false)],
            [60.0, 110.0]
        );
    }
}
