//! What an artist may set of a character, read from `character.json`. Every value has a sane
//! default here, so a file may name only what it changes, and a value that is missing, of the
//! wrong kind or not finite is the default: a slip in the file never stops the game.

use super::gait::GaitPreset;
use serde_json::Value;

/// A number a file may set: one far beyond all of them (`1e300`, a slip of the exponent) is
/// infinite here and none, like one so large that nothing can be worked out from it.
fn finite(v: &Value) -> Option<f32> {
    v.as_f64().map(|v| v as f32).filter(|v| v.abs() < 1e9)
}

/// A JSON file read by paths like `/tail/sway`, with a default for everything.
pub(super) struct Json(pub Value);

impl Json {
    pub fn num(&self, path: &str, default: f32) -> f32 {
        self.0.pointer(path).and_then(finite).unwrap_or(default)
    }

    pub fn nums<const N: usize>(&self, path: &str, default: [f32; N]) -> [f32; N] {
        let Some(list) = self.0.pointer(path).and_then(Value::as_array) else {
            return default;
        };
        let mut out = default;
        for (o, v) in out.iter_mut().zip(list) {
            if let Some(v) = finite(v) {
                *o = v;
            }
        }
        out
    }

    pub fn text(&self, path: &str, default: &str) -> String {
        self.0
            .pointer(path)
            .and_then(Value::as_str)
            .unwrap_or(default)
            .to_string()
    }

    pub fn texts(&self, path: &str, default: &[&str]) -> Vec<String> {
        match self.0.pointer(path).and_then(Value::as_array) {
            Some(list) => list
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect(),
            None => default.iter().map(|s| s.to_string()).collect(),
        }
    }
}

/// Segments of the tail whose direction is animated: twelve of the tube and the canister.
pub const TAIL_SEGMENTS: usize = 13;

/// How a spring chain behaves (tail, hair, cape, laces).
#[derive(Debug, Clone, Copy)]
pub struct Spring {
    /// How quickly it goes back to its target shape at the root and at the tip (radians/s: the
    /// frequency of the spring), and how much of the swinging is damped (1: none left).
    pub stiff: [f32; 2],
    pub damping: f32,
    /// Damping against the body as a whole, besides that against the piece before: with none a
    /// swing grows from piece to piece as in a whip, with much the chain is wooden.
    pub hold: f32,
    /// How much it feels of the body's own jolts, level and up and down (1: all; the bob of a
    /// step is just the beat a tail would swing itself up at).
    pub inertia: [f32; 2],
    /// Drag of the still air (1/s): what makes it stream behind somebody who runs.
    pub drag: f32,
    /// Share of the real gravity (a robot's tail holds itself up; cloth does not).
    pub gravity: f32,
    /// How much a piece goes by the piece before it (1) rather than by the body (0).
    pub follow: f32,
    /// The most a joint bends against the one before it (degrees).
    pub bend: f32,
}

#[derive(Debug, Clone)]
pub struct TailTuning {
    pub spring: Spring,
    /// Shapes of the tail as the elevation (degrees, 0 straight back, 90 up) of each segment:
    /// standing at ease, standing alert, walking, running.
    pub ease: [f32; TAIL_SEGMENTS],
    pub alert: [f32; TAIL_SEGMENTS],
    pub walk: [f32; TAIL_SEGMENTS],
    pub run: [f32; TAIL_SEGMENTS],
    /// Standing sway: how far to each side at the tip (degrees), how often (1/s) and how much
    /// of a wave lies on the tail at a time (radians).
    pub sway: f32,
    pub sway_rate: f32,
    pub sway_wave: f32,
    /// The slow wander of the whole tail, sideways and up (degrees at the tip).
    pub wander: [f32; 2],
    /// Trails behind in a turn: seconds of the turn it is late by, and the most (degrees).
    pub turn_lag: f32,
    pub turn_max: f32,
    /// How far the end keeps to the side away from an arm that is held at the waist (degrees).
    pub elbow_room: f32,
    /// How much of the swinging that goes on after a stop, a turn or a jolt of the bus is damped
    /// (1: it comes to where it belongs and stays, little: it swings to and fro like a spring).
    pub settle: f32,
    /// Flicks and slow curls of the tip: seconds between them, and how far (degrees); how long
    /// a flick takes (s).
    pub flick_every: [f32; 2],
    pub flick: f32,
    pub flick_time: f32,
    pub curl_every: [f32; 2],
    pub curl: f32,
    /// Tube and canister radius for the collisions (m).
    pub radius: f32,
    pub canister_radius: f32,
}

#[derive(Debug, Clone)]
pub struct Tuning {
    /// The ways she walks and runs (see [`GaitPreset`]), the usual one, and the most steps she
    /// takes in a second at any of them.
    pub gaits: Vec<GaitPreset>,
    pub gait_preset: String,
    pub max_cadence: f32,
    /// The lean of the trunk at a steering wheel (degrees).
    pub wheel_lean: f32,
    /// The person's style as the poses know it: arm hang, head tilt, stance width, lean (-1 … 1).
    pub style: [f32; 4],
    /// Share of the trunk's bend taken by the lower spine, of the head's turn by the neck.
    pub spine_share: f32,
    pub neck_share: f32,
    /// How far (degrees) the shoulder girdle rises with a raised arm and comes forward with a
    /// reaching one.
    pub clavicle: [f32; 2],
    /// Hanging arms of somebody who stands: out from the body and the elbow's bend (degrees).
    pub arm: [f32; 2],
    /// The least an arm that hangs or swings is out from the body (degrees): nearer, the cuff
    /// touches the hem of what she wears.
    pub arm_least: f32,
    /// Seconds between two times the swinging and the held arm change (see `GaitKey::arm_held`).
    pub arm_change_every: [f32; 2],
    /// Collision radii of the forearm at the elbow and at the cuff (m).
    pub forearm_radius: [f32; 2],
    /// Half sizes of the hips with what she wears (sideways, forwards; m), the thighs', shins'
    /// and trunk's radii.
    pub hips: [f32; 2],
    pub thigh_radius: f32,
    /// Below the knee and at the tip.
    pub shin_radius: [f32; 2],
    pub waist_radius: f32,
    pub chest_radius: f32,
    pub head_radius: f32,
    /// How often she stands which way: arms hanging, a hand on the hip, both, hands clasped, arms
    /// folded; the seconds between two changes, and how long she takes for one.
    pub stances: [f32; 5],
    pub stance_every: [f32; 2],
    pub stance_time: f32,
    /// Seconds she rests on one leg, or on both, before she changes; how far her hips go over
    /// the leg that carries (m) and how far the other side drops (degrees); how often the free
    /// foot is put down somewhere else (0 … 1).
    pub weight_every: [f32; 2],
    pub weight_shift: f32,
    pub weight_roll: f32,
    pub replant: f32,
    /// Seconds between two shifts on a seat, and how large they are (1 as made).
    pub seat_shift_every: [f32; 2],
    pub seat_shift: f32,
    /// How much weight she has in setting off, stopping and bends, and how much everything
    /// drifts (1 as made).
    pub weight: f32,
    pub drift: f32,
    /// Relaxed fingers: the curl of the first and the second joint (degrees), and the drift.
    pub finger_curl: [f32; 2],
    pub finger_drift: f32,
    /// Seconds between two times she drums on the wheel while the bus stands.
    pub drum_every: [f32; 2],
    /// Seated: how long until a hand on the lap (or one that waits on the wheel) does something
    /// else, and the lower legs of a passenger.
    pub lap_every: [f32; 2],
    pub legs_every: [f32; 2],
    /// Half thickness of a finger and of the palm (m), for what the hand closes round.
    pub finger_half: f32,
    pub palm_half: f32,
    /// Seated: how far each thigh opens outwards (degrees), the tips in front of the knees (m).
    pub knee_spread: f32,
    /// The furthest apart her knees may be where a cab is looked for room (degrees): a skirt does
    /// not sit with a leg on each side of the seat.
    pub knees_most: f32,
    pub seat_feet: f32,
    pub tail: TailTuning,
    pub hair: Spring,
    pub bangs: Spring,
    pub cape: Spring,
    pub lace: Spring,
    /// Seated: how far the needle slides into the canister (m) and the joints that fold away
    /// into their root (the cape's: it would lie between her back and the seat).
    pub retract_seated: f32,
    /// How far the panels of a skirt are drawn up on a seat (degrees, behind and at the sides):
    /// the cloth between them and the hips would hang through the cushion.
    pub tuck: [f32; 2],
    /// How the coil lives: how much, the furthest from where it lies (m), and the seconds between
    /// two times its end lies down differently.
    pub coil_life: f32,
    pub coil_room: f32,
    pub coil_every: [f32; 2],
    pub hide_seated: Vec<String>,
    pub default_coil: String,
    /// Gestures: how long she stands before the first, and the seconds between two, standing,
    /// seated and on her way.
    pub settle: f32,
    pub gesture_every: [f32; 2],
    pub seat_every: [f32; 2],
    pub walk_every: [f32; 2],
    /// Seconds between two moods of the face, how long one lasts, and the chance of a grin
    /// with a gesture whose clip leaves the face alone.
    pub mood_every: [f32; 2],
    pub mood_length: [f32; 2],
    pub grin_chance: f32,
    /// More or less of the ordinary expressions (1 as everybody).
    pub expressive: f32,
    /// The fright from which on her eyes are crosses instead of hollow (over 1: never).
    pub cross_at: f32,
    /// The bus braking so hard (m/s²) startles her; seconds of nothing at all until she begins
    /// to be bored.
    pub brake_at: f32,
    pub bored_after: f32,
    /// The small movements of the face between its expressions (1 as made).
    pub micro: f32,
    /// How fast the display changes from one expression to the next (s).
    pub snap: f32,
    /// How her moods look and when they come.
    pub(super) faces: super::face::Book,
}

fn spring(j: &Json, at: &str, d: Spring) -> Spring {
    let p = |k: &str| format!("{at}/{k}");
    Spring {
        stiff: j.nums(&p("stiff"), d.stiff).map(|v| v.clamp(0.0, 60.0)),
        damping: j.num(&p("damping"), d.damping).clamp(0.05, 3.0),
        hold: j.num(&p("hold"), d.hold).clamp(0.0, 3.0),
        inertia: j.nums(&p("inertia"), d.inertia).map(|v| v.clamp(0.0, 1.5)),
        drag: j.num(&p("drag"), d.drag).clamp(0.0, 20.0),
        gravity: j.num(&p("gravity"), d.gravity).clamp(-1.0, 2.0),
        follow: j.num(&p("follow"), d.follow).clamp(0.0, 1.0),
        bend: j.num(&p("bend"), d.bend).clamp(5.0, 120.0),
    }
}

/// A pair of seconds "from, to", in order and never zero.
fn every(j: &Json, at: &str, d: [f32; 2]) -> [f32; 2] {
    let v = j.nums(at, d);
    let lo = v[0].max(0.2);
    [lo, v[1].max(lo)]
}

impl Tuning {
    pub(super) fn read(j: &Json) -> Tuning {
        Tuning {
            gaits: super::gait::read(j),
            gait_preset: j.text("/gait_preset", "default"),
            max_cadence: j.num("/max_cadence", 3.5).clamp(1.5, 6.0),
            wheel_lean: j.num("/seat/wheel_lean", 5.0).clamp(-10.0, 25.0),
            style: j
                .nums("/style", [0.2, -0.3, 0.35, 0.1])
                .map(|v| v.clamp(-1.0, 1.0)),
            spine_share: j.num("/trunk/spine_share", 0.45).clamp(0.0, 1.0),
            neck_share: j.num("/trunk/neck_share", 0.38).clamp(0.0, 1.0),
            clavicle: j.nums("/trunk/clavicle", [20.0, 10.0]),
            arm: j.nums("/arms/hang", [19.0, 17.0]),
            arm_least: j.num("/arms/least", 16.0).clamp(0.0, 45.0),
            arm_change_every: every(j, "/arms/change_every", [5.0, 13.0]),
            forearm_radius: j
                .nums("/body/forearm", [0.046, 0.105])
                .map(|v| v.clamp(0.0, 0.2)),
            hips: j
                .nums("/body/hips", [0.178, 0.13])
                .map(|v| v.clamp(0.02, 0.4)),
            thigh_radius: j.num("/body/thigh", 0.098).clamp(0.01, 0.2),
            shin_radius: j
                .nums("/body/shin", [0.108, 0.048])
                .map(|v| v.clamp(0.005, 0.25)),
            waist_radius: j.num("/body/waist", 0.085).clamp(0.01, 0.3),
            chest_radius: j.num("/body/chest", 0.115).clamp(0.01, 0.3),
            head_radius: j.num("/body/head", 0.165).clamp(0.01, 0.4),
            stances: j
                .nums("/stances/weights", [0.36, 0.24, 0.17, 0.08, 0.15])
                .map(|v| v.max(0.0)),
            stance_time: j.num("/stances/time", 0.42).clamp(0.1, 4.0),
            stance_every: every(j, "/stances/every", [8.0, 21.0]),
            weight_every: every(j, "/stances/weight_every", [6.0, 15.0]),
            weight_shift: j.num("/stances/weight_shift", 0.052).clamp(0.0, 0.12),
            weight_roll: j.num("/stances/weight_roll", 3.2).clamp(-10.0, 15.0),
            replant: j.num("/stances/replant", 0.7).clamp(0.0, 1.0),
            seat_shift_every: every(j, "/seat/shift_every", [5.0, 12.0]),
            seat_shift: j.num("/seat/shift", 1.0).clamp(0.0, 3.0),
            weight: j.num("/life/weight", 1.0).clamp(0.0, 3.0),
            drift: j.num("/life/drift", 1.0).clamp(0.0, 4.0),
            finger_curl: j.nums("/hands/curl", [16.0, 22.0]),
            finger_drift: j.num("/hands/drift", 5.0).clamp(0.0, 30.0),
            drum_every: every(j, "/hands/drum_every", [6.0, 20.0]),
            lap_every: every(j, "/hands/lap_every", [1.4, 5.6]),
            legs_every: every(j, "/seat/legs_every", [2.0, 8.0]),
            finger_half: j.num("/hands/finger_half", 0.0155).clamp(0.002, 0.05),
            palm_half: j.num("/hands/palm_half", 0.018).clamp(0.002, 0.08),
            knee_spread: j.num("/seat/knee_spread", 7.0).clamp(-10.0, 40.0),
            knees_most: j.num("/seat/knees_most", 90.0).clamp(2.0, 90.0),
            seat_feet: j.num("/seat/feet_forward", 0.05).clamp(-0.3, 0.5),
            tail: TailTuning {
                spring: spring(
                    j,
                    "/tail",
                    Spring {
                        stiff: [21.0, 17.5],
                        damping: 0.85,
                        hold: 0.45,
                        inertia: [0.6, 0.2],
                        drag: 0.3,
                        gravity: 0.12,
                        follow: 0.5,
                        bend: 40.0,
                    },
                ),
                ease: j.nums(
                    "/tail/ease",
                    [
                        -58.0, -68.0, -62.0, -42.0, -14.0, 16.0, 44.0, 66.0, 80.0, 88.0, 90.0,
                        88.0, 85.0,
                    ],
                ),
                alert: j.nums(
                    "/tail/alert",
                    [
                        -52.0, -56.0, -42.0, -18.0, 12.0, 42.0, 68.0, 86.0, 96.0, 98.0, 96.0, 92.0,
                        88.0,
                    ],
                ),
                walk: j.nums(
                    "/tail/walk",
                    [
                        -54.0, -60.0, -48.0, -22.0, 8.0, 38.0, 64.0, 80.0, 88.0, 92.0, 92.0, 90.0,
                        88.0,
                    ],
                ),
                run: j.nums(
                    "/tail/run",
                    [
                        -22.0, -12.0, -2.0, 8.0, 15.0, 20.0, 22.0, 22.0, 20.0, 17.0, 14.0, 12.0,
                        10.0,
                    ],
                ),
                sway: j.num("/tail/sway", 34.0).clamp(0.0, 80.0),
                sway_rate: j.num("/tail/sway_rate", 0.21).clamp(0.01, 3.0),
                sway_wave: j.num("/tail/sway_wave", 2.6).clamp(-12.0, 12.0),
                wander: j.nums("/tail/wander", [16.0, 14.0]),
                turn_lag: j.num("/tail/turn_lag", 0.3).clamp(0.0, 1.0),
                elbow_room: j.num("/tail/elbow_room", 14.0),
                turn_max: j.num("/tail/turn_max", 60.0).clamp(0.0, 90.0),
                flick_every: every(j, "/tail/flick_every", [5.0, 14.0]),
                settle: j.num("/tail/settle", 0.85).clamp(0.05, 2.0),
                flick: j.num("/tail/flick", 26.0).clamp(0.0, 90.0),
                flick_time: j.num("/tail/flick_time", 0.8).clamp(0.2, 3.0),
                curl_every: every(j, "/tail/curl_every", [9.0, 26.0]),
                curl: j.num("/tail/curl", 85.0).clamp(0.0, 200.0),
                radius: j.num("/tail/radius", 0.024).clamp(0.002, 0.1),
                canister_radius: j.num("/tail/canister_radius", 0.062).clamp(0.002, 0.2),
            },
            hair: spring(
                j,
                "/hair",
                Spring {
                    stiff: [21.0, 13.0],
                    damping: 0.4,
                    hold: 0.25,
                    inertia: [0.8, 0.5],
                    drag: 0.8,
                    gravity: 0.25,
                    follow: 0.6,
                    bend: 40.0,
                },
            ),
            bangs: spring(
                j,
                "/bangs",
                Spring {
                    stiff: [30.0, 26.0],
                    damping: 0.4,
                    hold: 0.2,
                    inertia: [0.8, 0.5],
                    drag: 0.8,
                    gravity: 0.2,
                    follow: 0.5,
                    bend: 30.0,
                },
            ),
            cape: spring(
                j,
                "/cape",
                Spring {
                    stiff: [8.0, 3.5],
                    damping: 0.5,
                    hold: 0.4,
                    inertia: [0.8, 0.4],
                    drag: 1.3,
                    gravity: 1.0,
                    follow: 0.5,
                    bend: 55.0,
                },
            ),
            lace: spring(
                j,
                "/lace",
                Spring {
                    stiff: [9.0, 6.0],
                    damping: 0.3,
                    hold: 0.2,
                    inertia: [0.8, 0.6],
                    drag: 0.8,
                    gravity: 1.0,
                    follow: 0.5,
                    bend: 70.0,
                },
            ),
            tuck: j.nums("/lace/tuck", [0.0; 2]).map(|v| v.clamp(0.0, 90.0)),
            retract_seated: j.num("/seat/retract_needle", 0.185).clamp(0.0, 0.6),
            coil_life: j.num("/seat/coil_life", 1.0).clamp(0.0, 2.0),
            coil_room: j.num("/seat/coil_room", 0.02).clamp(0.0, 0.1),
            coil_every: every(j, "/seat/coil_every", [1.6, 8.0]),
            hide_seated: j.texts("/seat/hide", &["CapeL1", "CapeC1", "CapeR1"]),
            default_coil: j.text("/seat/coil", ""),
            settle: j.num("/gestures/settle", 2.5).max(0.0),
            gesture_every: every(j, "/gestures/every", [5.0, 14.0]),
            seat_every: every(j, "/gestures/seat_every", [8.0, 25.0]),
            walk_every: every(j, "/gestures/walk_every", [6.0, 18.0]),
            mood_every: every(j, "/face/mood_every", [1.4, 4.8]),
            mood_length: every(j, "/face/mood_length", [1.4, 3.4]),
            grin_chance: j.num("/face/grin_chance", 0.4).clamp(0.0, 1.0),
            expressive: j.num("/face/expressive", 1.0).clamp(0.0, 3.0),
            cross_at: j.num("/face/cross_at", 0.92).max(0.05),
            brake_at: j.num("/face/brake_at", 3.2).max(0.5),
            bored_after: j.num("/face/bored_after", 45.0).max(1.0),
            micro: j.num("/face/micro", 1.0).clamp(0.0, 4.0),
            snap: j.num("/face/snap", 0.05).clamp(0.005, 1.0),
            faces: super::face::read(j),
        }
    }
}
