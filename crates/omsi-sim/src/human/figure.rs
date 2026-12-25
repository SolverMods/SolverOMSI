//! A player figure that is a robot with a screen for a face (its visor's texture is named
//! `…_visor`): what the screen shows, what the mouth and the head do with it, and the mood
//! its tail follows. The eyes are no part of the mesh: the shader draws them on the glass
//! (`omsi-render` `enhanced/08_figure.wgsl`) from the numbers made here, [`Figure::look`].
//!
//! Every look is a set of numbers - how far a lid is down, how hollow an eye, how open the
//! jaw. On its way to the next look a face does not go all at once: the eyes first (most often
//! behind a blink), then the brows, the mouth, last the head ([`SETS_OFF`]); each comes to rest
//! where it goes and never shoots past. Over that lie the blinks, the quick jumps of the gaze
//! and small shifts of the head, with real stillness between them: at rest she is composed and
//! faintly bored, and a plain face is the one she wears most.
//!
//! Her mouth is small and sits to one side of the white plate, never under its middle
//! ([`Aside`]); speaking, it opens little, shuts between words and follows the loudness
//! ([`Speech`]). (Measured on the show's own frames.)
//!
//! What it shows it chooses by what goes on: how the bus is driven (hard braking, a sharp
//! turn, a long stop), what its body does on foot (a gesture, a run, a jump:
//! [`super::drone::BodyCue`]), who looks at it, the hour of the day.
//!
//! On foot it knows the camera that looks at it ([`Seen`]): the eyes jump to it, the head
//! comes after them and the trunk after the head; they part again, meet from the corner of the
//! eye, and being looked at for long - or walked round like a statue - it has its own mind
//! about. The five lamps on its headband are eyes as well, and shut and open as such.

use super::drone::{Act, BodyCue, Gesture};
use super::face::{CHANNELS, Channel};
use super::*;

/// How many vectors the shader takes (`omsi_render::FIGURE_VECS`).
pub const LOOK_VECS: usize = 16;

/// The numbers of one eye, in the shader's order: offset x, y, scale x, y | top lid, slant,
/// bottom lid, arch | hollow, bar, lashes, tilt.
const EYE: usize = 12;
/// Both eyes, the mouth (jaw, smile in its outer and its inner corner, frown, press, pucker, teeth), what else
/// the screen shows (big X, sweat, warning, crosses), the glow and the head (nod, turn, tilt
/// in degrees).
const N: usize = EYE * 2 + 7 + 4 + 1 + 3;
const M_JAW: usize = EYE * 2;
const M_SMILE: usize = M_JAW + 1;
const M_SMILE_IN: usize = M_JAW + 2;
const M_FROWN: usize = M_JAW + 3;
const M_PRESS: usize = M_JAW + 4;
const M_PUCKER: usize = M_JAW + 5;
const M_TEETH: usize = M_JAW + 6;
const FX_X: usize = M_JAW + 7;
const FX_SWEAT: usize = FX_X + 1;
const FX_WARN: usize = FX_X + 2;
const FX_CROSS: usize = FX_X + 3;
const GLOW: usize = FX_X + 4;
const HEAD_NOD: usize = GLOW + 1;
const HEAD_TURN: usize = GLOW + 2;
const HEAD_TILT: usize = GLOW + 3;

/// The parts of a face, which do not set off together.
const EYES: usize = 0;
const BROWS: usize = 1;
const LIPS: usize = 2;
const POISE: usize = 3;

/// For each part: how long after a change of look it sets off (s), how softly it starts (s),
/// how quick it is on its way (1/s: it is there after about five of these). In the show the
/// lids change within a tenth of a second behind a blink and the mouth starts to move about
/// two tenths after them.
const SETS_OFF: [(f32, f32, f32); 4] = [(0.0, 0.015, 20.0), (0.05, 0.03, 17.0), (0.15, 0.045, 12.0), (0.20, 0.09, 5.5)];

/// Which part one of the numbers belongs to.
fn part(k: usize) -> usize {
    match k {
        // (the top lid's slant and its bar are what she has for brows)
        k if k < EYE * 2 && matches!(k % EYE, 5 | 9) => BROWS,
        M_JAW..=M_TEETH => LIPS,
        HEAD_NOD..=HEAD_TILT => POISE,
        _ => EYES,
    }
}

/// A blink: the lids come down, stay shut, go up again (s). Down is quicker than up. (Meet J,
/// 30 frames a second: open, half shut and wider, a slit, a third, nearly open, open.)
const BLINK: (f32, f32, f32) = (0.070, 0.030, 0.135);

/// What a surface of the figure is, by its texture's name (`omsi_render::FigureKind`'s
/// numbers; 0: nothing special).
pub fn surface_kind(texture: &str) -> u8 {
    let stem = texture
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(texture)
        .rsplit_once('.')
        .map_or(texture, |s| s.0)
        .to_ascii_lowercase();
    match stem.rsplit('_').next().unwrap_or("") {
        "visor" => 1,
        "hair" => 2,
        "coat" | "band" => 3,
        "glow" => 4,
        "body" | "hazard" => 5,
        "black" => 6,
        "mouth" => 7,
        "teeth" => 8,
        _ => 0,
    }
}

/// The parts of a figure the light it gives off is reckoned from, measured when it is
/// loaded (rest pose, model frame).
#[derive(Debug, Clone, Copy)]
pub struct FigureRig {
    /// Between the eyes, on the visor's glass.
    pub eyes: Vec3,
    /// The middle of the headband's lamps, and of the head.
    pub lamps: Vec3,
    pub head: Vec3,
    /// The syringe at the tail's end and the bone it hangs on.
    pub tip: Vec3,
    pub tip_slot: usize,
    /// Whether anything shines there (a tail of another kind, a cat's, gives no light).
    pub tip_lit: bool,
}

impl FigureRig {
    /// None for a figure without a visor.
    pub(super) fn measure(meshes: &[HumanMesh], tail: Option<&super::tail::TailRig>) -> Option<FigureRig> {
        let m = meshes.first()?;
        let kind = |mat: u32| m.materials.get(mat as usize).map_or(0, |x| surface_kind(&x.texture));
        let tip_slot = tail.map_or(HIP, |t| TAIL0 + t.joints.len() - 1);
        let mut boxes = [(Vec3::MAX, Vec3::MIN); 3];
        let mut eye = (f32::MAX, Vec3::ZERO);
        for (first, count, mat) in &m.data.ranges {
            let k = kind(*mat);
            if k != 1 && k != 4 {
                continue;
            }
            for i in &m.data.indices[*first as usize..(*first + *count) as usize] {
                let i = *i as usize;
                let p = m.data.positions[i];
                let slot = m.skin[i].slot[0] as usize;
                let b = match (k, slot) {
                    (1, _) => 0,
                    (4, HEAD) => 1,
                    (4, s) if s == tip_slot => 2,
                    _ => continue,
                };
                boxes[b].0 = boxes[b].0.min(p);
                boxes[b].1 = boxes[b].1.max(p);
                if k == 1 {
                    // (the face's middle: see `fig_face_point` in the shader)
                    let uv = m.data.uvs[i];
                    let d = (uv[0] - 0.5).powi(2) + (uv[1] - (1.0 - (1.117 - 0.98) / 0.30)).powi(2);
                    if d < eye.0 {
                        eye = (d, p);
                    }
                }
            }
        }
        if eye.0 > 0.05 {
            return None;
        }
        let mid = |b: (Vec3, Vec3), or: Vec3| if b.0.x <= b.1.x { (b.0 + b.1) * 0.5 } else { or };
        let head = mid(boxes[0], eye.1);
        Some(FigureRig {
            eyes: Vec3::new(0.0, eye.1.y + 0.006, eye.1.z),
            lamps: mid(boxes[1], head + Vec3::Z * 0.15),
            head,
            tip: mid(boxes[2], tail.map_or(head, |t| t.joints[t.joints.len() - 1])),
            tip_slot,
            tip_lit: boxes[2].0.x <= boxes[2].1.x,
        })
    }
}

/// What the figure's body does with its mood; the tail reads it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TailMood {
    /// Pleased: it wags.
    pub wag: f32,
    /// Angry or on the hunt: it stands up over the back like a scorpion's, and twitches.
    pub sting: f32,
    /// Tired: it hangs, its end on the floor.
    pub droop: f32,
    /// Curious, suspicious: raised, the tip bent into a hook.
    pub hook: f32,
    /// Kept waiting: the tip taps the floor.
    pub tap: f32,
    /// Startled this moment: a jerk through the whole of it.
    pub jolt: f32,
}

/// The looks of the face.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Neutral,
    Bored,
    Smug,
    Happy,
    Angry,
    Suspicious,
    Surprised,
    Worried,
    Wink,
    Dash,
    Focus,
    Sleepy,
    Hunt,
    Dizzy,
    Yawn,
    /// Pleased with itself, the eyes shut.
    Pleased,
}

impl Look {
    pub const ALL: [Look; 16] = [
        Look::Neutral,
        Look::Bored,
        Look::Smug,
        Look::Happy,
        Look::Angry,
        Look::Suspicious,
        Look::Surprised,
        Look::Worried,
        Look::Wink,
        Look::Dash,
        Look::Focus,
        Look::Sleepy,
        Look::Hunt,
        Look::Dizzy,
        Look::Yawn,
        Look::Pleased,
    ];

    pub fn by_name(name: &str) -> Option<Look> {
        Look::ALL
            .into_iter()
            .find(|l| format!("{l:?}").eq_ignore_ascii_case(name.trim()))
    }

    /// How quickly it comes over the face (1: as [`SETS_OFF`] has it).
    fn pace(self) -> f32 {
        match self {
            Look::Surprised => 1.7,
            Look::Worried => 1.3,
            Look::Wink => 1.25,
            Look::Angry | Look::Dizzy | Look::Happy => 1.05,
            Look::Bored | Look::Sleepy | Look::Yawn => 0.65,
            _ => 0.85,
        }
    }

    /// The look's numbers. `side`: which eye leads where the two differ (1 the right one).
    fn numbers(self, side: usize) -> [f32; N] {
        let mut v = [0.0f32; N];
        for e in 0..2 {
            v[e * EYE + 2] = 1.0;
            v[e * EYE + 3] = 1.0;
        }
        v[GLOW] = 1.0;
        {
            // (both eyes, or the leading `a` and the other `b`)
            let eye = |v: &mut [f32; N], e: usize, set: &[(usize, f32)]| {
                for (k, x) in set {
                    v[e * EYE + k] = *x;
                }
            };
            let both = |v: &mut [f32; N], set: &[(usize, f32)]| {
                eye(v, 0, set);
                eye(v, 1, set);
            };
            const SX: usize = 2;
            const SY: usize = 3;
            const LID: usize = 4;
            const SLANT: usize = 5;
            const LOW: usize = 6;
            const ARCH: usize = 7;
            const HOLLOW: usize = 8;
            const BAR: usize = 9;
            // (the strokes beside an eye: none at rest, one (a third) startled or uneasy, all three
            // with the hollow eyes of a shock or a rage)
            const LASH: usize = 10;
            const TILT: usize = 11;
            let (a, b) = (side & 1, 1 - (side & 1));
            let s = if a == 1 { 1.0 } else { -1.0 };
            match self {
                Look::Neutral => {
                    // (never quite open for anybody: the lids cut flat across, one a little lower)
                    eye(&mut v, a, &[(SX, 0.90), (LID, 0.40), (SLANT, 0.16), (BAR, 1.0)]);
                    eye(&mut v, b, &[(SX, 0.90), (LID, 0.46), (SLANT, 0.10), (BAR, 1.0)]);
                    v[M_FROWN] = 0.22;
                    v[HEAD_NOD] = 0.8;
                }
                Look::Bored => {
                    eye(&mut v, a, &[(SX, 0.95), (LID, 0.36), (SLANT, 0.05), (LOW, 0.16), (BAR, 1.0)]);
                    eye(&mut v, b, &[(SX, 0.95), (LID, 0.42), (SLANT, 0.05), (LOW, 0.17), (BAR, 1.0)]);
                    v[M_FROWN] = 0.42;
                    v[HEAD_TILT] = 1.8 * s;
                    v[HEAD_NOD] = 0.6;
                }
                Look::Smug => {
                    // (she smiles with her eyes as well: the lower lids come up and cut them flat;
                    // one brow up, the other eye narrower)
                    eye(&mut v, a, &[(LID, 0.14), (SLANT, 0.08), (LOW, 0.19), (BAR, 0.85)]);
                    eye(&mut v, b, &[(LID, 0.31), (SLANT, 0.16), (LOW, 0.17), (BAR, 1.0)]);
                    v[M_SMILE] = 0.75;
                    v[M_SMILE_IN] = 0.12;
                    v[HEAD_NOD] = 3.0;
                    v[HEAD_TILT] = -2.2 * s;
                }
                Look::Happy => {
                    // (round on top, flat below)
                    both(&mut v, &[(SX, 1.04), (LOW, 0.27)]);
                    v[M_SMILE] = 0.85;
                    v[M_SMILE_IN] = 0.45;
                    v[M_JAW] = 0.42;
                    v[HEAD_TILT] = 2.5 * s;
                    v[HEAD_NOD] = 1.5;
                }
                Look::Angry => {
                    both(&mut v, &[(SY, 0.95), (LID, 0.32), (SLANT, 0.95), (HOLLOW, 1.0), (BAR, 1.0), (LASH, 1.0)]);
                    v[M_FROWN] = 0.75;
                    v[M_PRESS] = 0.15;
                    v[HEAD_NOD] = -3.0;
                    v[GLOW] = 1.10;
                }
                Look::Suspicious => {
                    eye(&mut v, a, &[(LID, 0.26), (SLANT, 0.36), (LOW, 0.16), (BAR, 0.95)]);
                    eye(&mut v, b, &[(LID, 0.47), (SLANT, 0.18), (LOW, 0.13), (BAR, 1.0)]);
                    v[M_PRESS] = 0.45;
                    v[M_FROWN] = 0.25;
                    v[HEAD_TILT] = 2.8 * s;
                    v[HEAD_TURN] = 2.0 * s;
                }
                Look::Surprised => {
                    both(&mut v, &[(SX, 1.06), (SY, 1.06), (HOLLOW, 1.0), (LASH, 1.0)]);
                    v[M_JAW] = 0.36;
                    v[M_PUCKER] = 0.75;
                    v[HEAD_NOD] = 2.5;
                    v[GLOW] = 1.05;
                }
                Look::Worried => {
                    both(&mut v, &[(SX, 0.97), (LID, 0.03), (SLANT, -0.12), (BAR, 0.7), (LASH, 0.33)]);
                    // (the teeth together)
                    v[M_FROWN] = 0.5;
                    v[M_TEETH] = 0.35;
                    v[FX_SWEAT] = 1.0;
                    v[HEAD_NOD] = -1.5;
                    v[HEAD_TILT] = -1.5 * s;
                }
                Look::Wink => {
                    eye(&mut v, b, &[(SX, 1.15), (SY, 0.91), (ARCH, 1.0)]);
                    eye(&mut v, a, &[(LID, 0.06), (LOW, 0.20), (BAR, 0.4)]);
                    v[M_SMILE] = 0.85;
                    v[M_SMILE_IN] = 0.35;
                    v[M_JAW] = 0.34;
                    v[HEAD_TILT] = -3.0 * s;
                }
                Look::Dash => {
                    both(&mut v, &[(SX, 1.20), (SY, 0.10)]);
                    v[M_PRESS] = 0.5;
                    v[M_FROWN] = 0.2;
                    v[HEAD_NOD] = -0.8;
                }
                Look::Focus => {
                    both(&mut v, &[(LID, 0.25), (SLANT, 0.30), (LOW, 0.04), (BAR, 0.9)]);
                    v[M_PRESS] = 0.15;
                    v[M_FROWN] = 0.18;
                    v[HEAD_NOD] = -1.2;
                }
                Look::Sleepy => {
                    both(&mut v, &[(LID, 0.60), (SLANT, -0.10), (BAR, 0.95)]);
                    v[M_FROWN] = 0.15;
                    v[HEAD_NOD] = -4.0;
                    v[HEAD_TILT] = 2.5 * s;
                    v[GLOW] = 0.78;
                }
                Look::Hunt => {
                    v[FX_X] = 1.0;
                    v[M_SMILE] = 0.9;
                    v[M_SMILE_IN] = 0.6;
                    v[M_TEETH] = 0.75;
                    v[M_JAW] = 0.30;
                    v[HEAD_NOD] = -4.5;
                    v[HEAD_TILT] = 4.5 * s;
                    v[GLOW] = 1.28;
                }
                Look::Dizzy => {
                    v[FX_CROSS] = 1.0;
                    v[M_JAW] = 0.16;
                    v[M_FROWN] = 0.45;
                    v[HEAD_TILT] = 4.5 * s;
                    v[HEAD_NOD] = 1.5;
                }
                Look::Yawn => {
                    both(&mut v, &[(SX, 1.08), (SY, 0.13), (TILT, -0.12)]);
                    v[M_JAW] = 0.92;
                    v[M_PUCKER] = 0.35;
                    v[HEAD_NOD] = 5.0;
                    v[GLOW] = 0.85;
                }
                Look::Pleased => {
                    eye(&mut v, a, &[(SX, 1.12), (SY, 0.12), (TILT, 0.06)]);
                    eye(&mut v, b, &[(SX, 1.12), (SY, 0.10), (TILT, 0.04)]);
                    v[M_SMILE] = 0.7;
                    v[M_SMILE_IN] = 0.2;
                    v[HEAD_NOD] = 4.5;
                    v[HEAD_TILT] = -2.0 * s;
                }
            }
        }
        v
    }

    fn tail(self) -> TailMood {
        let m = TailMood::default();
        match self {
            Look::Happy => TailMood { wag: 1.0, ..m },
            Look::Wink => TailMood { wag: 0.6, hook: 0.3, ..m },
            Look::Smug | Look::Pleased => TailMood { hook: 0.35, wag: 0.1, ..m },
            Look::Angry => TailMood { sting: 0.85, ..m },
            Look::Hunt => TailMood { sting: 1.0, ..m },
            Look::Suspicious => TailMood { hook: 0.8, ..m },
            Look::Surprised => TailMood { sting: 0.25, hook: 0.3, ..m },
            Look::Worried => TailMood { droop: 0.5, ..m },
            Look::Bored | Look::Dash => TailMood { droop: 0.25, ..m },
            Look::Sleepy | Look::Yawn | Look::Dizzy => TailMood { droop: 0.9, ..m },
            Look::Neutral | Look::Focus => m,
        }
    }
}

/// What the figure reacts to this frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct FigureInput {
    pub dt: f32,
    pub hour: f32,
    /// At the wheel: the bus's speed (m/s) and its acceleration as felt on the seat (m/s²:
    /// x to the right, y forwards).
    pub driving: Option<(f32, Vec2)>,
    /// Sitting, but not at the wheel.
    pub sitting: bool,
    /// The speed over the floor on foot (m/s).
    pub walk: f32,
    /// How fast it turns on foot or steers (-1 … 1, right positive): the eyes lead.
    pub turning: f32,
    /// The loudness of what it says now (0 … 1), if it talks.
    pub talking: Option<f32>,
    // --- what [`Alive::pose`] finds out by itself:
    /// What its body does, and how far that turned since the last frame (radians, clockwise).
    pub cue: BodyCue,
    pub turned: f32,
    /// Where the body's own animation has the head against the trunk (degrees right, up).
    pub neck: Vec2,
    /// How far up from the level the body's animation holds the head (degrees; down negative).
    pub level: f32,
    /// The camera that looks at it.
    pub seen: Option<Seen>,
}

/// The camera, for a figure that is looked at from outside.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seen {
    /// Where it is from the head as the body has it (degrees right, up).
    pub at: Vec2,
    /// How far round the figure it is from its front (degrees, right positive), how far off (m).
    pub round: f32,
    pub far: f32,
}

/// How far round from its front and how far off a camera has the figure's attention; and how
/// far it keeps it once it has it (at a single edge the eyes would go to and fro).
const SEES: (f32, f32) = (75.0, 6.0);
const KEEPS: (f32, f32) = (86.0, 6.8);
/// How far the eyes go in the face (degrees), and the neck (to a side; down, up).
const EYE_DEG: f32 = 26.0;
const NECK: f32 = 58.0;
const NOD: (f32, f32) = (-34.0, 30.0);

/// What the eyes do about the camera.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Eye {
    #[default]
    Away,
    /// Into the camera, the head after them.
    On,
    /// Out of the corner of the eye, the head turned elsewhere.
    Corner,
}

/// What it makes of being looked at.
#[derive(Debug, Clone, Default)]
struct Watch {
    /// The camera is before it and near.
    near: bool,
    eye: Eye,
    until: f32,
    /// How long it has been watched, how long nobody has been there since.
    watched: f32,
    alone: f32,
    /// Where round it the camera was, and how far it has gone about it lately (degrees).
    last: Option<f32>,
    circled: f32,
    /// How far its patience has gone: with being watched, with being circled.
    stage: usize,
    fed_up: u8,
    next_word: f32,
    /// The camera in its face, and since when it minds no more.
    close: bool,
    next_close: f32,
    next_back: f32,
}

/// One of the headband's five lamps, which are eyes as well: it shuts slowly now and then.
#[derive(Debug, Clone, Copy, Default)]
struct Lamp {
    level: f32,
    /// How far into a blink it is (s; below 0: open), and when the next one comes.
    t: f32,
    next: f32,
}

/// Where the mouth sits on the white plate: never under its middle, but out to one side, the
/// one that is turned more towards whoever looks.
#[derive(Debug, Clone)]
struct Aside {
    /// Which side (-1 its left, 1 its right), how far out, and the way there.
    side: f32,
    far: f32,
    x: f32,
    v: f32,
    /// How long the other side has been the better one, and when it may change again.
    since: f32,
    next: f32,
}

/// The side the mouth keeps to with nobody about (her right: `s05`, `s10` of the frames).
const OWN_SIDE: f32 = 1.0;

/// The mouth's shapes in speech: how far open, how round (a small "o"), how much of the teeth
/// shows, how often it comes. In the show the opening goes to and fro between a wide slit and a
/// small "o", two or three times a second, no two of a size, and is nowhere near as large as
/// in a yawn. (The jaw at 1 is an opening of 15% of the plate's width: calm speech goes to 5 or 8.)
const SOUNDS: [(f32, f32, f32, f32); 4] = [(0.32, 0.0, 0.20, 0.36), (0.52, 0.06, 0.05, 0.22), (0.40, 0.80, 0.0, 0.26), (0.17, 0.10, 0.28, 0.16)];

/// The mouth as it speaks, whether with a recording's loudness or muttering to itself.
#[derive(Debug, Clone, Default)]
struct Speech {
    /// How much it speaks (0 … 1), and the way there.
    on: f32,
    on_v: f32,
    /// The range the recording's loudness has moved in lately, and its middle.
    low: f32,
    high: f32,
    mean: f32,
    /// The sound now on its lips, how large it makes it, and how long until the next one if the
    /// voice does not drop before.
    sound: usize,
    size: f32,
    since: f32,
    hold: f32,
    /// The voice has dropped: the lips close, already on their way to the next sound.
    drop: bool,
    quiet: f32,
    jaw: f32,
    jaw_v: f32,
    round: f32,
    round_v: f32,
    teeth: f32,
    teeth_v: f32,
    /// The head's nod with a word that is stressed.
    beat_until: f32,
    next_beat: f32,
    beat: f32,
    beat_v: f32,
    // --- what it mutters: syllables in words, the lips together between them, words in
    // phrases, a breath after each
    t: f32,
    len: f32,
    from: f32,
    peak: f32,
    end: f32,
    syllables: u8,
    words: u8,
}

impl Speech {
    /// How far the voice is up between its own lulls and its peaks (0 … 1): a recording's
    /// loudness goes hardly ever from nothing to everything.
    fn level(&mut self, loud: f32, dt: f32) -> f32 {
        self.high = (self.high + (loud - self.high) * ease_k(dt, if loud > self.high { 0.02 } else { 1.6 })).max(0.35);
        self.low = (self.low + (loud - self.low) * ease_k(dt, if loud < self.low { 0.03 } else { 0.55 })).min(0.68 * self.high);
        ((loud - self.low) / (self.high - self.low)).clamp(0.0, 1.0) * smoothstep(0.08, 0.26, loud)
    }

    /// In the middle of a word of its own.
    fn midword(&self) -> bool {
        self.syllables > 0 || (self.peak > 0.0 && self.t < self.len)
    }
}

/// How much a change of look has to say: what it thinks up by itself, what goes with the
/// hands, with the camera, with the whole body.
const OWN: u8 = 0;
const HANDS: u8 = 1;
const WATCHED: u8 = 2;
const BODY: u8 = 3;

/// One figure's face as drawn.
#[derive(Debug, Clone)]
pub struct Figure {
    rng: u64,
    time: f32,
    look: Look,
    side: usize,
    until: f32,
    rank: u8,
    /// The look that comes after this one, for how long, and how long it mutters then.
    then: Option<(Look, f32, f32)>,
    /// The look's numbers; those of the parts that have set off for it, softened; the face as it
    /// is and how fast it changes; when each part sets off, and how quick this change is.
    to: [f32; N],
    aim: [f32; N],
    soft: [f32; N],
    x: [f32; N],
    v: [f32; N],
    off: [f32; 4],
    pace: f32,
    changed: f32,
    /// What it looks at of its own accord, and all in all (degrees right and up of the head as
    /// the body has it); a small jump about that every now and then.
    scan: Vec2,
    want: Vec2,
    dart: Vec2,
    next_dart: f32,
    next_saccade: f32,
    lead: f32,
    /// The head's own turn on its way after the eyes, and until when it waits.
    head: Vec2,
    head_v: Vec2,
    head_to: Vec2,
    head_soft: Vec2,
    head_wait: f32,
    /// A small shift of the head now and then (nod, turn, tilt in degrees), and rest after it.
    shift: Vec3,
    shift_v: Vec3,
    shift_to: Vec3,
    shift_soft: Vec3,
    next_shift: f32,
    /// The trunk's, after the head's.
    trunk: f32,
    /// The gaze (-1 … 1 across the face), where it jumps to, and the way it goes there.
    gaze: Vec2,
    gaze_to: Vec2,
    gaze_v: Vec2,
    watch: Watch,
    blink_t: f32,
    blink_slow: f32,
    blinked: f32,
    next_blink: f32,
    twice: bool,
    next_turn_blink: f32,
    /// Muttering to itself: until when, how loud, and the mouth's own movement.
    mutter_until: f32,
    mutter: f32,
    speech: Speech,
    aside: Aside,
    glitch: f32,
    boot: f32,
    stopped: f32,
    drove: f32,
    shaken: f32,
    jolt: f32,
    mood: TailMood,
    /// The syringe's slow pulse (a phase: it quickens and slows without a jump).
    pulse: f32,
    mouth: [f32; CHANNELS],
    lamps: [Lamp; 5],
    // --- what the body did last
    act: Act,
    gesture: Gesture,
    impact: f32,
    /// How long it has stood about, and when its composure next gives way for a moment.
    stood: f32,
    next_crack: f32,
    /// The eyes screwed up and the screen's flash as it comes down hard.
    squint: f32,
    flash: f32,
}

/// Move `x` with its speed `v` to `to` as a heavy thing comes to rest: quick at first, then
/// slower, never past it. `w` (1/s): how quickly; exact for any `dt`.
fn settle(x: &mut f32, v: &mut f32, to: f32, w: f32, dt: f32) {
    let e = *x - to;
    let c = *v + w * e;
    let k = (-w * dt).exp();
    *x = to + (e + c * dt) * k;
    *v = (*v - w * c * dt) * k;
}

fn ease(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// An angle in degrees brought to -180 … 180.
fn wrap(deg: f32) -> f32 {
    (deg + 180.0).rem_euclid(360.0) - 180.0
}

/// Degrees right and up of the way ahead (+y).
fn angles(d: Vec3) -> Vec2 {
    Vec2::new(d.x.atan2(d.y).to_degrees(), d.z.atan2(d.truncate().length()).to_degrees())
}

/// `J_FACE=<look>`: one look held (for pictures of it), `tour`: all of them one after the
/// other, a second and a half each; `talk`: it mutters for six seconds of every nine.
fn held() -> &'static str {
    static HELD: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    HELD.get_or_init(|| std::env::var("J_FACE").unwrap_or_default())
}

/// The hour of the day, as the game's clock last said (`set_hour`).
static HOUR: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(12 << 16);

pub fn set_hour(h: f32) {
    HOUR.store((h.clamp(0.0, 24.0) * 65536.0) as u32, std::sync::atomic::Ordering::Relaxed);
}

pub fn hour() -> f32 {
    HOUR.load(std::sync::atomic::Ordering::Relaxed) as f32 / 65536.0
}

impl Figure {
    pub fn new(seed: u64) -> Figure {
        let mut to = Look::Neutral.numbers(1);
        to[HEAD_NOD] = -4.0;
        let mut f = Figure {
            rng: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1,
            time: 0.0,
            look: Look::Neutral,
            side: 1,
            until: 2.6,
            rank: OWN,
            then: None,
            to,
            aim: to,
            soft: to,
            x: to,
            v: [0.0; N],
            off: [f32::MAX; 4],
            pace: 1.0,
            changed: 0.0,
            scan: Vec2::ZERO,
            want: Vec2::ZERO,
            dart: Vec2::ZERO,
            next_dart: 0.0,
            next_saccade: 1.8,
            lead: 0.0,
            head: Vec2::ZERO,
            head_v: Vec2::ZERO,
            head_to: Vec2::ZERO,
            head_soft: Vec2::ZERO,
            head_wait: 0.0,
            shift: Vec3::ZERO,
            shift_v: Vec3::ZERO,
            shift_to: Vec3::ZERO,
            shift_soft: Vec3::ZERO,
            next_shift: 3.5,
            trunk: 0.0,
            gaze: Vec2::ZERO,
            gaze_to: Vec2::ZERO,
            gaze_v: Vec2::ZERO,
            watch: Watch::default(),
            blink_t: -1.0,
            blink_slow: 1.0,
            blinked: -1.0,
            next_blink: 2.2,
            twice: false,
            next_turn_blink: 0.0,
            mutter_until: -1.0,
            mutter: 0.35,
            speech: Speech { high: 0.6, mean: 0.5, drop: true, ..Default::default() },
            aside: Aside { side: OWN_SIDE, far: 0.55, x: 0.55 * OWN_SIDE, v: 0.0, since: 0.0, next: 0.0 },
            glitch: 0.0,
            boot: 0.0,
            stopped: 0.0,
            drove: 0.0,
            shaken: 0.0,
            jolt: 0.0,
            mood: TailMood::default(),
            pulse: 0.0,
            mouth: [0.0; CHANNELS],
            lamps: [Lamp { level: 0.0, t: -1.0, next: 0.0 }; 5],
            act: Act::Stand,
            gesture: Gesture::None,
            impact: 0.0,
            stood: 0.0,
            next_crack: 90.0,
            squint: 0.0,
            flash: 0.0,
        };
        for k in 0..5 {
            f.lamps[k].next = 3.0 + 20.0 * f.rand();
        }
        f.next_crack += 90.0 * f.rand();
        f.aside.far = 0.62 + 0.18 * f.rand();
        f.aside.x = f.aside.far * f.aside.side;
        if let Some(l) = Look::by_name(held()) {
            // (a picture: the look stands from the first frame)
            f.boot = 1.0;
            f.take(l, 1e9);
            (f.aim, f.soft, f.x, f.blink_t) = (f.to, f.to, f.to, -1.0);
        }
        f
    }

    fn rand(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        ((x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32) / (1u64 << 24) as f32
    }

    pub fn current(&self) -> Look {
        self.look
    }

    /// Take a look on for `secs`.
    fn take(&mut self, look: Look, secs: f32) {
        if look != self.look {
            self.side = usize::from(self.rand() < 0.6);
        }
        self.look = look;
        self.to = look.numbers(self.side);
        self.until = self.time + secs;
        self.rank = OWN;
        self.then = None;
        self.mood = look.tail();
        self.changed = self.time;
        // no two changes alike, and no two parts at once
        self.pace = look.pace() * (0.88 + 0.24 * self.rand());
        let late = (0.80 + 0.45 * self.rand()) / self.pace.max(0.7);
        self.off = SETS_OFF.map(|p| self.time + p.0 * late);
        // the eyes' own change hides behind a blink, unless it is a start
        let far = (0..EYE * 2).filter(|k| matches!(k % EYE, 3..=8)).map(|k| (self.to[k] - self.x[k]).abs()).fold(0.0, f32::max);
        if far > 0.14 && look.pace() < 1.2 && self.rand() < 0.75 && self.may_blink(1.8) {
            let shut = self.time + 0.9 * BLINK.0 * self.blink_slow;
            (self.off[EYES], self.off[BROWS]) = (shut, shut);
            self.off[LIPS] += 0.08;
            self.off[POISE] += 0.08;
        }
        if look == Look::Hunt {
            self.glitch = 0.8;
        }
        if look == Look::Suspicious && self.rand() < 0.4 && self.lamps.iter().all(|l| l.t < 0.0) {
            // (the lamps shut and open one after the other, as if to look closer)
            for (k, l) in self.lamps.iter_mut().enumerate() {
                l.next = self.time + 0.12 * k as f32;
            }
        }
    }

    /// Take a look on that has a reason, unless one with a better reason stands.
    fn answer(&mut self, rank: u8, look: Look, secs: f32) -> bool {
        if rank < self.rank && self.time < self.until {
            return false;
        }
        self.take(look, secs);
        self.rank = rank;
        if rank == HANDS {
            self.contain();
        }
        true
    }

    /// Cross, but keeping it to herself: the eyes slant and stay whole. (Hollow they go when she
    /// has been provoked, or shaken.)
    fn contain(&mut self) {
        if self.look == Look::Angry {
            for e in 0..2 {
                (self.to[e * EYE + 8], self.to[e * EYE + 10]) = (0.0, 0.0);
            }
        }
    }

    fn say(&mut self, secs: f32, loud: f32) {
        self.mutter_until = self.time + secs;
        self.mutter = loud;
    }

    /// Blink now, unless it has only just done so.
    fn shut_eyes(&mut self) -> bool {
        if self.blink_t >= 0.0 || self.time - self.blinked < 0.6 {
            return false;
        }
        let drowsy = matches!(self.look, Look::Sleepy | Look::Yawn | Look::Bored);
        self.blink_t = 0.0;
        self.blinked = self.time;
        self.blink_slow = (0.85 + 0.27 * self.rand()) * if drowsy { 1.3 } else { 1.0 };
        true
    }

    /// Blink for a reason that can do without one (a turn of the head, the end of a sentence), if
    /// the last one is some time ago: a face with many reasons would flutter.
    fn may_blink(&mut self, since: f32) -> bool {
        self.time - self.blinked > since && self.shut_eyes()
    }

    /// Some time after which something happens that happens every `mean` seconds, no matter when
    /// it did last: at times twice in a row, at times not for long.
    fn some(&mut self, least: f32, mean: f32, most: f32) -> f32 {
        let r = self.rand();
        (least - mean * (1.0 - r).max(1e-4).ln()).min(most)
    }

    /// The next look by itself: what suits what it does.
    fn choose(&mut self, i: &FigureInput) {
        use Look::*;
        let late = i.hour >= 22.5 || i.hour < 4.5;
        // (a look of its own is followed by a plain one, as faces rest)
        let rest = !matches!(self.look, Neutral | Focus | Bored);
        let on_foot = i.driving.is_none() && !i.sitting;
        // (a plain face most of the time, a little bored now and then: what shows more has a reason)
        let table: &[(Look, f32)] = match i.driving {
            Some((v, _)) if v > 4.0 => &[(Focus, 40.0), (Neutral, 34.0), (Bored, 11.0), (Smug, 9.0), (Suspicious, 4.0), (Angry, 1.0), (Dash, 1.0)],
            Some(_) if self.stopped > 25.0 => &[(Neutral, 32.0), (Bored, 40.0), (Dash, 8.0), (Suspicious, 7.0), (Smug, 6.0), (Angry, 4.0), (Yawn, 3.0)],
            Some(_) => &[(Neutral, 48.0), (Bored, 26.0), (Smug, 13.0), (Suspicious, 8.0), (Dash, 4.0), (Happy, 1.0)],
            None if i.cue.act == Act::Run => &[(Focus, 66.0), (Neutral, 18.0), (Smug, 8.0), (Hunt, 5.0), (Angry, 3.0)],
            // (she walks as if the pavement were hers)
            None if i.walk > 0.4 => &[(Neutral, 46.0), (Focus, 20.0), (Smug, 19.0), (Bored, 10.0), (Suspicious, 5.0)],
            // (kept waiting: this is not what her time is for)
            None if self.stood > 45.0 => &[(Neutral, 38.0), (Bored, 38.0), (Suspicious, 8.0), (Smug, 6.0), (Dash, 5.0), (Angry, 2.5), (Yawn, 2.5)],
            None => &[(Neutral, 54.0), (Bored, 22.0), (Smug, 14.0), (Suspicious, 7.0), (Dash, 2.0), (Wink, 0.5), (Happy, 0.5)],
        };
        // now and then the composure slips: a moment of what is under it, and at once the
        // professional face again, chin up, as if nothing had been
        if on_foot && self.stood > 6.0 && self.time > self.next_crack {
            self.next_crack = self.time + 150.0 + 200.0 * self.rand();
            self.take(Worried, 0.9);
            self.rank = BODY;
            self.glitch = 0.7;
            self.jolt = 0.5;
            self.scan = Vec2::new(if self.rand() < 0.5 { -38.0 } else { 38.0 }, -6.0);
            self.next_saccade = self.time + 0.55;
            self.then = Some((Neutral, 4.0, 0.0));
            return;
        }
        let mut r = self.rand() * table.iter().map(|t| t.1).sum::<f32>();
        let mut look = Neutral;
        for (l, w) in table {
            look = *l;
            r -= *w;
            if r <= 0.0 {
                break;
            }
        }
        if rest && self.rand() < 0.88 {
            look = match i.driving {
                Some((v, _)) if v > 4.0 => Focus,
                _ if self.rand() < 0.2 => Bored,
                _ => Neutral,
            };
        }
        if late && self.rand() < 0.30 {
            look = if self.rand() < 0.2 { Yawn } else { Sleepy };
        }
        let k = self.rand();
        let secs = match look {
            Neutral | Focus => 5.0 + 9.0 * k,
            Bored | Sleepy => 5.0 + 6.0 * k,
            Smug | Suspicious | Pleased => 2.8 + 2.6 * k,
            Happy | Angry | Worried | Dash => 2.0 + 1.8 * k,
            Hunt => 3.0 + 1.6 * k,
            Yawn => 2.8,
            Surprised | Dizzy => 1.1 + 0.8 * k,
            Wink => 0.9 + 0.4 * k,
        };
        self.take(look, secs);
        self.contain();
        if matches!(look, Bored | Angry | Suspicious) && self.rand() < 0.14 {
            let secs = 0.7 + 0.9 * self.rand();
            self.say(secs, if look == Angry { 0.6 } else { 0.3 });
        }
    }

    /// What happened just now that a face answers at once.
    fn react(&mut self, i: &FigureInput) {
        let Some((v, a)) = i.driving else { return };
        self.stopped = if v < 0.3 { self.stopped + i.dt } else { 0.0 };
        self.drove += i.dt;
        self.shaken = (self.shaken - i.dt).max(0.0);
        // (not in the first moments: the bus is put on the road and settles)
        if self.shaken > 0.0 || self.drove < 3.0 {
            return;
        }
        let g = a.length();
        if g > 14.0 {
            self.take(Look::Dizzy, 1.8);
            self.glitch = 1.0;
            self.jolt = 1.0;
            self.shaken = 3.0;
        } else if a.y < -3.6 {
            self.take(Look::Surprised, 0.9);
            self.to[FX_WARN] = 1.0;
            self.jolt = 1.0;
            self.shaken = 4.0;
        } else if a.x.abs() > 3.2 {
            self.take(Look::Worried, 1.6);
            self.jolt = 0.6;
            self.shaken = 5.0;
        } else if a.y > 1.7 && v > 6.0 && self.rand() < i.dt * 0.6 {
            self.take(Look::Smug, 2.6);
            self.shaken = 6.0;
        }
    }

    /// The face that goes with what the body does, on foot.
    fn feel(&mut self, i: &FigureInput) {
        use Look::*;
        let c = &i.cue;
        if i.driving.is_some() || i.sitting {
            (self.act, self.gesture, self.impact, self.stood) = (Act::Sit, Gesture::None, 0.0, 0.0);
            return;
        }
        self.stood = if matches!(c.act, Act::Stand | Act::Turn) { self.stood + i.dt } else { 0.0 };
        if c.impact > self.impact + 0.12 {
            // down on both points: the eyes screwed up, the screen flashes
            self.squint = c.impact.min(1.0);
            self.flash = 0.9 * c.impact;
            if c.impact > 0.96 {
                // (from higher up than she can jump)
                self.glitch = self.glitch.max(0.55);
                self.jolt = self.jolt.max(0.8);
                self.answer(BODY, Angry, 1.1);
            } else {
                self.answer(BODY, Focus, 1.6);
            }
            if self.rand() < 0.3 {
                // (of course it did)
                let secs = 2.2 + self.rand();
                self.then = Some((Smug, secs, 0.0));
            }
        }
        self.impact = c.impact;
        if c.act != self.act {
            let was = self.act;
            self.act = c.act;
            match c.act {
                Act::Air => {
                    // (she meant to: a drone that flies is not frightened of a hop)
                    if self.look != Focus {
                        self.answer(BODY, Focus, 2.5);
                    }
                }
                Act::Run if self.look != Focus => {
                    self.answer(HANDS, Focus, 4.0);
                }
                Act::Walk if matches!(was, Act::Stand | Act::Turn) => {
                    // (most often it just goes)
                    let r = self.rand();
                    if r < 0.45 {
                        self.answer(HANDS, if r < 0.2 { Smug } else { Focus }, 3.5);
                    }
                }
                Act::Kneel => {
                    let look = if self.rand() < 0.6 { Suspicious } else { Focus };
                    self.answer(HANDS, look, 3.0);
                }
                _ => {}
            }
        }
        // --- the hands
        let g = if c.gesture_w > 0.12 { c.gesture } else { Gesture::None };
        if g != self.gesture {
            self.gesture = g;
            let r = self.rand();
            let pick = |a: Look, b: Look, c: Look, x: f32, y: f32| if r < x { a } else if r < y { b } else { c };
            let hold = 2.6 + 2.2 * self.rand();
            let (look, secs) = match g {
                Gesture::None => {
                    if matches!(self.rank, HANDS | BODY) {
                        self.until = self.until.min(self.time + 0.5);
                    }
                    return;
                }
                Gesture::HandsOnHips => (pick(Smug, Neutral, Suspicious, 0.35, 0.90), hold),
                Gesture::HandOnHip => (pick(Smug, Neutral, Suspicious, 0.50, 0.93), hold),
                Gesture::Crossed => (pick(Bored, Suspicious, Angry, 0.68, 0.94), hold),
                Gesture::Lean => (pick(Suspicious, Angry, Smug, 0.50, 0.75), 2.6),
                Gesture::Present => (pick(Smug, Smug, Neutral, 0.4, 0.85), 2.4),
                Gesture::Wave => (pick(Bored, Dash, Smug, 0.6, 0.8), 1.4),
                // (the head goes back first, the eyes shut with the hand coming down)
                Gesture::HairFlick => (Pleased, 1.9),
            };
            // (what it does on purpose, it means: whoever looks on waits)
            let meant = matches!(g, Gesture::Lean | Gesture::Present | Gesture::Wave | Gesture::HairFlick);
            if self.answer(if meant { BODY } else { HANDS }, look, secs) {
                self.contain();
                match g {
                    // (what are you, five?)
                    Gesture::Lean => self.say(1.9, if look == Angry { 1.0 } else { 0.7 }),
                    Gesture::Present => self.say(1.5, 0.6),
                    Gesture::Wave => {
                        // the eyes are elsewhere already
                        let away = if self.rand() < 0.5 { -24.0 } else { 24.0 };
                        self.scan = Vec2::new(away, 8.0);
                        self.next_saccade = self.time + 1.1;
                        self.say(0.6, 0.4);
                    }
                    Gesture::HairFlick => self.then = Some((Smug, 1.8, 0.0)),
                    Gesture::Crossed | Gesture::HandsOnHips if self.rand() < 0.2 => self.say(1.1, 0.4),
                    _ => {}
                }
            }
        }
    }

    /// Who looks at it, for how long, and what it thinks of that.
    fn mind_the_camera(&mut self, i: &FigureInput, dt: f32) {
        use Look::*;
        let time = self.time;
        let Some(s) = i.seen.filter(|_| i.driving.is_none() && !i.sitting) else {
            let w = &mut self.watch;
            (w.near, w.eye, w.last) = (false, Eye::Away, None);
            w.alone += dt;
            if w.alone > 10.0 {
                (w.watched, w.stage, w.circled, w.fed_up) = (0.0, 0, 0.0, 0);
            }
            return;
        };
        // --- how far the camera goes about it (the figure's own turning taken out)
        let around = self.watch.last.map_or(0.0, |l| wrap(s.round - l) + i.turned.to_degrees());
        self.watch.last = Some(s.round);
        self.watch.circled *= (-dt / 5.0).exp();
        if around.abs() < 50.0 && s.far < 9.0 {
            self.watch.circled += around.abs();
        }
        // --- before it or not
        let edge = if self.watch.near { KEEPS } else { SEES };
        let near = s.round.abs() < edge.0 && s.far < edge.1 && s.far > 0.2;
        let moving = i.walk > 0.4;
        if near != self.watch.near {
            self.watch.near = near;
            self.watch.eye = Eye::Away;
            // (it takes a moment to notice)
            self.watch.until = time + if near { 0.15 + 0.35 * self.rand() } else { 0.0 };
            self.watch.next_back = time + 4.0 + 6.0 * self.rand();
        }
        if near {
            self.watch.watched += dt;
            self.watch.alone = 0.0;
        } else {
            self.watch.alone += dt;
            if self.watch.alone > 10.0 {
                (self.watch.watched, self.watch.stage) = (0.0, 0);
            }
        }
        // --- the eyes: on it, away, back at it from their corners
        let r = self.rand();
        if near && self.gesture == Gesture::Lean {
            // (bent over whoever it is: he is told something)
            self.watch.eye = Eye::On;
            self.watch.until = time + 0.6;
        } else if near && time >= self.watch.until {
            let long = self.watch.watched > 26.0;
            let next = match self.watch.eye {
                Eye::Away => Eye::On,
                Eye::On if r < 0.22 => Eye::Corner,
                Eye::On => Eye::Away,
                Eye::Corner if r < 0.45 => Eye::On,
                Eye::Corner => Eye::Away,
            };
            let r = self.rand();
            let secs = match next {
                Eye::On if moving => 0.8 + 0.9 * r,
                Eye::On if matches!(self.gesture, Gesture::Wave | Gesture::HairFlick) => 0.4 + 0.4 * r,
                Eye::On if long => 1.6 + 2.2 * r,
                Eye::On if self.watch.watched < 3.0 => 3.4 + 2.4 * r,
                Eye::On => 3.6 + 4.4 * r,
                Eye::Corner => 1.1 + 1.2 * r,
                Eye::Away if moving => 2.8 + 3.8 * r,
                Eye::Away if long => 3.0 + 4.5 * r,
                Eye::Away => 2.6 + 3.4 * r,
            };
            self.watch.eye = next;
            self.watch.until = time + secs;
            // (away: to something else, not to where it looks anyway)
            self.next_saccade = self.next_saccade.min(time);
        } else if !near {
            // behind its back: over the shoulder now and then, if it stands
            let behind = s.far < KEEPS.1 && (KEEPS.0..150.0).contains(&s.round.abs()) && !moving && self.stood > 1.0;
            if self.watch.eye != Eye::Away && (time >= self.watch.until || !behind) {
                self.watch.eye = Eye::Away;
                self.next_saccade = time;
            } else if behind && time >= self.watch.next_back {
                self.watch.eye = Eye::Corner;
                self.watch.until = time + 1.0 + 0.8 * r;
                self.watch.next_back = time + 14.0 + 20.0 * self.rand();
            }
        }
        // --- circled like a statue: it follows, then it has had enough
        let c = self.watch.circled;
        if c < 60.0 {
            self.watch.fed_up = 0;
        } else if c > 300.0 && self.watch.fed_up == 0 && near {
            if self.answer(WATCHED, Suspicious, 2.4) {
                self.watch.fed_up = 1;
            }
        } else if c > 620.0 && self.watch.fed_up == 1 && near {
            if self.answer(WATCHED, Dizzy, 1.2) {
                self.watch.fed_up = 2;
                self.then = Some((Angry, 2.2, 1.6));
            }
        }
        // --- right in its face
        let close = s.far < if self.watch.close { 1.0 } else { 0.72 };
        if close && !self.watch.close && near && time > self.watch.next_close {
            self.watch.next_close = time + 40.0;
            if self.answer(WATCHED, Surprised, 0.7) {
                self.jolt = self.jolt.max(0.4);
                self.then = Some((Suspicious, 2.8, 0.0));
            }
        }
        self.watch.close = close;
        // --- looked at: flattered, then not so sure, then tired of it
        if !near || moving || self.watch.eye == Eye::Away || time < self.watch.next_word {
            return;
        }
        const PATIENCE: [f32; 7] = [1.0, 14.0, 28.0, 45.0, 70.0, 90.0, 110.0];
        let stage = self.watch.stage;
        if self.watch.watched < PATIENCE[stage.min(6)] {
            return;
        }
        let r = self.rand();
        let (look, secs, words) = match stage {
            0 if r < 0.55 => (Smug, 3.0, 0.0),
            0 => (Neutral, 4.0, 0.0),
            1 if r < 0.15 => (Wink, 1.1, 0.0),
            1 if r < 0.25 => (Happy, 2.0, 0.0),
            1 => (Smug, 3.2, 0.0),
            2 => (Suspicious, 3.2, 0.0),
            3 => (Bored, 6.0, 0.9),
            4 => (Angry, 2.2, 1.5),
            _ if r < 0.45 => (Bored, 5.0, 0.0),
            _ if r < 0.62 => (Suspicious, 3.0, 0.0),
            _ if r < 0.84 => (Smug, 3.0, 0.0),
            _ if r < 0.92 => (Dash, 2.2, 0.0),
            _ if r < 0.96 => (Yawn, 2.8, 0.0),
            _ => (Wink, 1.1, 0.0),
        };
        if self.answer(WATCHED, look, secs) {
            self.watch.stage += 1;
            self.watch.next_word = time + secs + 9.0 + if stage > 4 { 12.0 + 18.0 * self.rand() } else { 0.0 };
            if words > 0.0 {
                self.say(words, if look == Angry { 0.9 } else { 0.4 });
            }
            if stage == 4 {
                // (and composed again)
                self.then = Some((Neutral, 4.0, 0.0));
            }
        }
    }

    /// Advance the face by `i.dt` seconds.
    pub fn advance(&mut self, i: &FigureInput) {
        let dt = i.dt.clamp(0.0, 0.1);
        self.time += dt;
        let hold = held();
        if hold == "tour" {
            let k = (self.time / 1.5) as usize % Look::ALL.len();
            if self.look != Look::ALL[k] || self.time < 0.1 {
                self.take(Look::ALL[k], 2.0);
            }
            self.boot = 1.0;
        } else if Look::by_name(hold).is_none() {
            if hold == "talk" && self.time > 2.0 && self.time % 9.0 < 6.0 {
                self.say(0.2, 0.7);
            }
            self.boot = (self.boot + dt / 1.15).min(1.0);
            let was = (self.look, self.until);
            self.react(i);
            self.feel(i);
            self.mind_the_camera(i, dt);
            if self.time >= self.until && was == (self.look, self.until) {
                if let Some((look, secs, words)) = self.then.take() {
                    self.take(look, secs);
                    if words > 0.0 {
                        self.say(words, 0.8);
                    }
                } else if was.0 == Look::Surprised && self.shaken > 0.0 {
                    // (after the fright, who was it)
                    self.take(Look::Angry, 2.4);
                    self.say(1.6, 0.35);
                } else {
                    self.choose(i);
                }
            }
        }
        // --- each part on its way, once it has set off
        for (p, off) in self.off.iter_mut().enumerate() {
            if self.time >= *off {
                *off = f32::MAX;
                for k in (0..N).filter(|k| part(*k) == p) {
                    self.aim[k] = self.to[k];
                }
            }
        }
        let shut = self.shut();
        for k in 0..N {
            let p = part(k);
            let (_, soft, quick) = SETS_OFF[p];
            if k < EYE * 2 && k % EYE != 7 && shut > 0.9 {
                // (behind shut lids nobody sees them change; an arch is never shut)
                (self.soft[k], self.x[k], self.v[k]) = (self.aim[k], self.aim[k], 0.0);
                continue;
            }
            self.soft[k] += (self.aim[k] - self.soft[k]) * ease_k(dt, soft);
            settle(&mut self.x[k], &mut self.v[k], self.soft[k], quick * self.pace, dt);
        }
        self.look_about(i, dt);
        self.blink(dt);
        self.shift_about(dt);
        self.place_mouth(i, dt);
        self.speak(i, dt);
        self.light_lamps(i, dt);
        let excited = self.mood.sting.max(0.4 * self.mood.wag);
        self.pulse = (self.pulse + (1.6 + 3.0 * excited) * dt) % TAU;
        self.glitch = (self.glitch - dt * 2.4).max(0.0);
        self.jolt = (self.jolt - dt * 2.0).max(0.0);
        self.squint *= (-dt / 0.20).exp();
        self.flash *= (-dt / 0.13).exp();
    }

    /// What it looks at of its own accord.
    fn look_around(&mut self, i: &FigureInput) {
        let r = [self.rand() - 0.5, self.rand() - 0.5, self.rand(), self.rand()];
        // (rather over to the other side than on where it looked just now)
        let side = if self.scan.x.abs() > 10.0 && r[3] < 0.7 { -self.scan.x.signum() } else if r[0] < 0.0 { -1.0 } else { 1.0 };
        self.scan = match i.driving {
            // on the road it keeps its eyes on the road, with glances at the mirrors
            Some(_) if r[2] < 0.16 => Vec2::new(25.0 * side, 9.0),
            Some((v, _)) if v > 4.0 => Vec2::new(19.0 * r[0], 12.0 * r[1] - 2.5),
            Some(_) => Vec2::new(39.0 * r[0], 25.0 * r[1]),
            None if i.cue.act == Act::Run => Vec2::new(12.0 * r[0], 6.0 * r[1] - 2.0),
            None if i.walk > 0.4 && r[2] < 0.72 => Vec2::new(18.0 * r[0], 10.0 * r[1] - 1.0),
            None if i.walk > 0.4 => Vec2::new(side * (16.0 + 24.0 * r[3]), 14.0 * r[1]),
            // (mostly the eyes alone, a little way; now and then to something farther off)
            None if r[2] < 0.56 => Vec2::new(14.0 * r[0], 8.0 * r[1]) + self.scan * 0.3,
            None if r[2] < 0.82 => Vec2::new(side * (9.0 + 9.0 * r[3]), 9.0 * r[1] - 1.0),
            None => Vec2::new(side * (20.0 + 20.0 * r[3]), 16.0 * r[1] - 2.0),
        };
        if self.look == Look::Bored && self.rand() < 0.08 {
            // (an eye roll begins)
            self.scan = Vec2::new(7.0, 20.0);
        }
        if let Some(s) = i.seen.filter(|_| self.watch.near) {
            // (looking away means away)
            let d = self.scan - s.at;
            if d.length() < 18.0 {
                let d = Vec2::new(if d.x.abs() > 1.0 { d.x } else { side }, 0.4 * d.y);
                self.scan = s.at + d.normalize_or(Vec2::X) * 20.0;
            }
        }
        let stay = if i.driving.is_some() { self.some(0.5, 1.0, 5.0) } else { self.some(1.0, 1.9, 8.0) };
        self.next_saccade = self.time + stay;
    }

    /// Where eyes and head go: the eyes jump, the head comes after them, the trunk after that.
    fn look_about(&mut self, i: &FigureInput, dt: f32) {
        if self.time >= self.next_saccade {
            self.look_around(i);
        }
        let on_foot = i.driving.is_none() && !i.sitting;
        // the gaze goes ahead into a turn
        self.lead += (i.turning.clamp(-1.0, 1.0) * if on_foot { 40.0 } else { 21.0 } - self.lead) * ease_k(dt, 0.05);
        let eye = if i.seen.is_some() { self.watch.eye } else { Eye::Away };
        let at = i.seen.map_or(Vec2::ZERO, |s| s.at);
        let mind = match i.cue.act {
            // up after itself, then down to where it will stand
            Act::Air => Some(Vec2::new(0.0, if i.cue.rise > 0.0 { 13.0 } else { -26.0 })),
            Act::Land => Some(Vec2::new(0.0, -9.0)),
            _ if self.gesture == Gesture::Lean => Some(Vec2::new(0.0, -8.0)),
            _ => None,
        };
        // (a seated body lets its head hang forward: what it looks at lies where it lies, the road
        // straight ahead and not the dashboard)
        let up = Vec2::Y * if on_foot { 0.0 } else { -i.level.clamp(-30.0, 30.0) };
        let want = match (eye, mind) {
            (Eye::On | Eye::Corner, _) if !matches!(i.cue.act, Act::Air | Act::Land) => at,
            (_, Some(m)) => m,
            _ => self.scan + Vec2::X * self.lead + up,
        };
        // --- the head after the eyes
        let to = match eye {
            _ if !on_foot => {
                let own = want - up;
                (own - own.clamp_length_max(12.0)) * 0.45 + own * 0.08 + up
            }
            Eye::On => want - want.clamp_length_max(3.0),
            // (turned less far than the eyes, which go into their corners)
            Eye::Corner => Vec2::new(want.x - 23.0 * if want.x.abs() > 4.0 { want.x.signum() } else { SIDE[self.side] }, 0.5 * want.y - 3.0),
            Eye::Away if mind.is_some() => want * 0.75,
            // (a short way the eyes go alone)
            Eye::Away => (want - want.clamp_length_max(13.0)) * 0.72 + Vec2::X * 0.32 * self.lead,
        };
        let shift = (want - self.want).length();
        self.want = want;
        if shift > 9.0 && self.time >= self.head_wait {
            self.head_wait = self.time + 0.12 + 0.14 * self.rand();
            if shift > 24.0 && self.rand() < 0.6 {
                self.may_blink(2.2);
            }
        }
        if self.time >= self.head_wait {
            // (as far as the neck goes; never back against what the body has it do: bent over
            // somebody, it has its head up already)
            let n = i.neck;
            self.head_to = Vec2::new(
                to.x.clamp((-NECK - n.x).min(0.0), (NECK - n.x).max(0.0)),
                to.y.clamp((NOD.0 - n.y).min(-8.0), (NOD.1 - n.y).max(16.0)),
            );
        }
        // --- a small jump about what it looks at (from eye to eye, as it were)
        if self.time >= self.next_dart {
            let (a, b, c) = (self.rand() - 0.5, self.rand() - 0.5, self.rand());
            self.dart = Vec2::new(2.4 * a, 1.6 * b);
            self.next_dart = self.time + 1.1 + 2.8 * c;
        }
        // (the eyes are there within a tenth of a second; the head is heavier and starts softly)
        let look = Vec2::new(self.x[HEAD_TURN], self.x[HEAD_NOD]);
        let still = Look::by_name(held()).is_some() || self.look == Look::Hunt;
        let steps = (dt / 0.006).ceil().max(1.0);
        let h = dt / steps;
        for _ in 0..steps as usize {
            self.head_soft += (self.head_to - self.head_soft) * ease_k(h, 0.07);
            settle(&mut self.head.x, &mut self.head_v.x, self.head_soft.x, 7.0, h);
            settle(&mut self.head.y, &mut self.head_v.y, self.head_soft.y, 7.0, h);
            // the eyes make up for what the head still lacks, whatever it does
            let left = (want + self.dart - self.head - look) / EYE_DEG;
            self.gaze_to = if still { Vec2::ZERO } else { left.clamp(Vec2::new(-1.0, -0.85), Vec2::new(1.0, 1.0)) };
            settle(&mut self.gaze.x, &mut self.gaze_v.x, self.gaze_to.x, 52.0, h);
            settle(&mut self.gaze.y, &mut self.gaze_v.y, self.gaze_to.y, 52.0, h);
        }
        if self.head_v.length() > 80.0 && self.time > self.next_turn_blink {
            self.next_turn_blink = self.time + 2.5;
            self.may_blink(3.0);
        }
        // --- the trunk, for what the neck alone would strain at
        let over = self.head.x + i.neck.x;
        let to = if on_foot && i.walk < 0.4 { (over - over.clamp(-24.0, 24.0)) * 0.6 } else { 0.0 };
        self.trunk += (to - self.trunk) * ease_k(dt, 0.30);
    }

    fn blink(&mut self, dt: f32) {
        if self.blink_t < 0.0 && self.time >= self.next_blink && self.shut_eyes() {
            self.twice = self.rand() < 0.06;
        }
        if self.blink_t == 0.0 {
            // (whatever it blinked for, the next one is reckoned from this one)
            self.next_blink = self.time + self.some(3.0, 5.5, 18.0);
        }
        if self.blink_t >= 0.0 {
            self.blink_t += dt / self.blink_slow;
            if self.blink_t > BLINK.0 + BLINK.1 + BLINK.2 {
                self.blink_t = if self.twice { 1e-6 } else { -1.0 };
                self.twice = false;
            }
        }
    }

    /// How far a blink shuts the eyes now.
    fn shut(&self) -> f32 {
        let t = self.blink_t;
        if t < 0.0 { 0.0 } else { ease(t / BLINK.0) * (1.0 - ease((t - BLINK.0 - BLINK.1) / BLINK.2)) }
    }

    /// The head shifts a little now and then, as anybody's does who stands about, and is still
    /// in between.
    fn shift_about(&mut self, dt: f32) {
        if self.time >= self.next_shift {
            let r = [self.rand() - 0.5, self.rand() - 0.5, self.rand() - 0.5];
            // (speaking, one move to a phrase, about half as far as the show has it)
            let (far, stay) = if self.speech.on > 0.5 { (Vec3::new(5.0, 8.0, 5.0), 1.7 + 1.6 * self.rand()) } else { (Vec3::new(1.8, 2.6, 2.2), self.some(2.4, 2.6, 12.0)) };
            self.shift_to = far * Vec3::from(r);
            self.next_shift = self.time + stay;
        }
        self.shift_soft += (self.shift_to - self.shift_soft) * ease_k(dt, 0.06);
        for a in 0..3 {
            settle(&mut self.shift[a], &mut self.shift_v[a], self.shift_soft[a], if self.speech.on > 0.5 { 7.5 } else { 2.3 }, dt);
        }
    }

    /// Which side of the plate the mouth is on: the one turned more towards the camera, once it
    /// has been that for a while, and then only seldom, never in the middle of what it says, and
    /// behind a blink or a turn of the head, so that nobody sees it wander.
    fn place_mouth(&mut self, i: &FigureInput, dt: f32) {
        let turn = self.head.x + self.x[HEAD_TURN];
        let better = match i.seen.filter(|s| s.far < 12.0 && s.round.abs() < 130.0) {
            // (seen from straight ahead, either will do)
            Some(s) => {
                let a = wrap(s.at.x - turn);
                if a.abs() > 14.0 { a.signum() } else { self.aside.side }
            }
            None if i.driving.is_none() && self.watch.alone > 6.0 => OWN_SIDE,
            None => self.aside.side,
        };
        let hidden = self.head_v.length() > 25.0 || self.blink_t > 0.0 || self.time - self.changed < 0.35;
        self.aside.since = if better != self.aside.side { self.aside.since + dt } else { 0.0 };
        let due = self.aside.since > if hidden { 1.3 } else { 4.0 } && self.time > self.aside.next;
        if due && self.speech.on < 0.05 && (hidden || self.may_blink(1.8)) {
            (self.aside.side, self.aside.since, self.aside.next) = (better, 0.0, self.time + 12.0);
        }
        let m = &mut self.aside;
        settle(&mut m.x, &mut m.v, m.side * m.far, 8.0, dt);
    }

    /// The headband's lamps: five more eyes. Each shuts slowly by itself now and then; how
    /// bright they are goes with the mood, and those towards the camera look at it.
    fn light_lamps(&mut self, i: &FigureInput, dt: f32) {
        let base = match self.look {
            Look::Hunt => 1.45,
            Look::Angry => 1.22,
            Look::Surprised => 1.18,
            Look::Suspicious | Look::Happy => 1.06,
            Look::Bored => 0.86,
            Look::Dash => 0.60,
            Look::Yawn => 0.48,
            Look::Sleepy => 0.34,
            Look::Worried => 0.80,
            Look::Dizzy => 0.75 + 0.25 * (self.time * 6.0).sin(),
            _ => 1.0,
        };
        let drowsy = matches!(self.look, Look::Sleepy | Look::Yawn | Look::Bored);
        let at = i.seen.filter(|_| self.watch.near && self.watch.eye != Eye::Away).map(|s| (s.round / 38.0).clamp(-2.0, 2.0));
        for k in 0..5 {
            if self.lamps[k].t < 0.0 && self.time >= self.lamps[k].next {
                self.lamps[k].t = 0.0;
                let r = self.rand();
                self.lamps[k].next = self.time + if drowsy { 6.0 + 14.0 * r } else { 12.0 + 26.0 * r };
            }
            let l = &mut self.lamps[k];
            // (shut in a sixth of a second, open again in half a one; drowsy, slower)
            let slow = if drowsy { 2.2 } else { 1.0 };
            if l.t >= 0.0 {
                l.t += dt / slow;
                if l.t > 0.78 {
                    l.t = -1.0;
                }
            }
            let lid = if l.t < 0.0 {
                0.0
            } else if l.t < 0.16 {
                ease(l.t / 0.16)
            } else {
                1.0 - ease((l.t - 0.24) / 0.54)
            };
            let looks = at.map_or(0.0, |a| 0.24 * (-(k as f32 - 2.0 - a).powi(2) / 0.9).exp());
            let to = (base + looks) * (1.0 - 0.93 * lid);
            // (a change of mood dims or brightens them slowly)
            l.level += (to - l.level) * ease_k(dt, if l.t >= 0.0 { 0.045 } else { 0.16 });
        }
    }

    /// The loudness of what it mutters to itself, of which there is no recording.
    fn mumble(&mut self, dt: f32) -> f32 {
        let r = [self.rand(), self.rand(), self.rand()];
        let s = &mut self.speech;
        s.t += dt;
        if s.t >= s.len {
            s.t = (s.t - s.len).min(0.03);
            s.from = s.end;
            if s.syllables == 0 && s.peak > 0.0 {
                // the word is said: the lips together, and after a few words a breath
                (s.peak, s.end) = (0.0, 0.0);
                s.len = if s.words == 0 { 0.35 + 0.45 * r[0] } else { 0.10 + 0.06 * r[0] };
            } else {
                if s.syllables == 0 {
                    s.syllables = 2 + (2.7 * r[1]) as u8;
                    s.words = if s.words == 0 { 1 + (2.6 * r[2]) as u8 } else { s.words - 1 };
                }
                s.syllables -= 1;
                let last = s.syllables == 0;
                (s.len, s.peak, s.end) = (0.21 + 0.13 * r[0], 0.60 + 0.40 * r[1], if last { 0.0 } else { 0.22 + 0.24 * r[2] });
                if last {
                    s.len *= if s.words == 0 { 1.4 } else { 1.15 };
                }
            }
        }
        let u = s.t / s.len;
        s.from + (s.peak - s.from) * ease(u / 0.35) + (s.end - s.peak) * ease((u - 0.35) / 0.65)
    }

    /// The next shape on its lips: never the same twice running.
    fn sound(&mut self) {
        let mut r = self.rand();
        let was = self.speech.sound;
        r *= 1.0 - SOUNDS[was].3;
        let mut next = was;
        for (k, s) in SOUNDS.iter().enumerate().filter(|(k, _)| *k != was) {
            next = k;
            r -= s.3;
            if r <= 0.0 {
                break;
            }
        }
        let (a, b) = (self.rand(), self.rand());
        let s = &mut self.speech;
        (s.sound, s.size, s.hold, s.since) = (next, 0.60 + 0.55 * a, 0.25 + 0.20 * b, 0.0);
    }

    fn speak(&mut self, i: &FigureInput, dt: f32) {
        // (a word begun is said to its end)
        let mumbling = i.talking.is_none() && (self.time < self.mutter_until || self.speech.midword());
        let on = i.talking.is_some() || mumbling;
        let (level, loud) = match i.talking {
            Some(l) => {
                let l = l.clamp(0.0, 1.0);
                (self.speech.level(l, dt), l)
            }
            None if mumbling => {
                let l = self.mumble(dt);
                (l, l * (0.5 + 0.5 * self.mutter.min(1.0)))
            }
            None => (0.0, 0.0),
        };
        if !mumbling {
            let s = &mut self.speech;
            (s.t, s.len, s.from, s.peak, s.end, s.syllables, s.words) = (0.0, 0.0, 0.0, 0.0, 0.0, 0, 0);
        }
        // --- from sound to sound: the lips go to the next one while the voice drops
        self.speech.since += dt;
        if !self.speech.drop && level < 0.34 {
            self.speech.drop = true;
            self.sound();
        } else if self.speech.drop && level > 0.48 {
            if self.speech.quiet > 0.25 {
                // (a new phrase: the head is held a little differently)
                self.next_shift = self.time;
            }
            self.speech.drop = false;
            self.speech.since = 0.0;
        } else if !self.speech.drop && self.speech.since > self.speech.hold {
            self.sound();
        }
        let was = self.speech.quiet;
        self.speech.quiet = if level < 0.12 { was + dt } else { 0.0 };
        if on && was < 0.2 && self.speech.quiet >= 0.2 && self.rand() < 0.3 {
            // (one blinks where a sentence ends)
            self.may_blink(3.0);
        }
        // --- the head goes with a word that is stressed, not with every syllable
        let r = self.rand();
        let s = &mut self.speech;
        if level > 0.4 {
            s.mean += (loud - s.mean) * ease_k(dt, 1.2);
        }
        if on && !s.drop && loud > s.mean + 0.12 && self.time > s.next_beat {
            s.beat_until = self.time + 0.13;
            s.next_beat = self.time + 1.3 + 1.9 * r;
        }
        settle(&mut s.beat, &mut s.beat_v, if self.time < s.beat_until { 1.0 } else { 0.0 }, 12.0, dt);
        // --- the shapes run into one another: the jaw follows the voice, the lips are slower
        let (open, mut round, teeth, _) = SOUNDS[s.sound];
        if s.quiet > 0.3 {
            // (lips that wait for no word lie loose)
            round = 0.0;
        }
        let open = open * s.size * (0.60 + 0.45 * loud) * smoothstep(0.14, 0.72, level);
        settle(&mut s.on, &mut s.on_v, if on { 1.0 } else { 0.0 }, 14.0, dt);
        settle(&mut s.jaw, &mut s.jaw_v, open, 30.0, dt);
        settle(&mut s.round, &mut s.round_v, round, 17.0, dt);
        settle(&mut s.teeth, &mut s.teeth_v, teeth, 17.0, dt);
        let k = s.on.clamp(0.0, 1.0);
        let parted = smoothstep(0.0, 0.12, s.jaw);
        let (jaw, round, teeth) = (s.jaw, s.round * k * parted, s.teeth * k * parted);
        // (the corner that goes up is the outer one, on whichever side the mouth is)
        let x = &self.x;
        let right = smoothstep(-0.3, 0.3, self.aside.x);
        let corner = |out: f32| x[M_SMILE] * out + x[M_SMILE_IN] * (1.0 - out);
        let mut m = [0.0f32; CHANNELS];
        let mut set = |c: Channel, v: f32| m[c as usize] = v.clamp(0.0, 1.0);
        set(Channel::JawOpen, x[M_JAW] * (1.0 - 0.8 * k) + jaw);
        set(Channel::SmileL, corner(1.0 - right) * (1.0 - 0.3 * k));
        set(Channel::SmileR, corner(right) * (1.0 - 0.3 * k));
        set(Channel::FrownL, x[M_FROWN] * (1.0 - 0.3 * k));
        set(Channel::FrownR, x[M_FROWN] * (1.0 - 0.3 * k));
        set(Channel::PressL, x[M_PRESS] * (1.0 - k));
        set(Channel::Pucker, x[M_PUCKER] * (1.0 - k) + round);
        set(Channel::Funnel, x[M_TEETH] * (1.0 - 0.6 * k) + teeth);
        // (these two shift the whole mouth over the plate)
        set(Channel::NoseSneerL, -self.aside.x);
        set(Channel::NoseSneerR, self.aside.x);
        // (an opening made for the plate's middle does not turn with a mouth moved round it: these
        // shapes put that right, each worth the two it stands for together)
        for (fix, of, side) in [
            (Channel::CheekSquintL, Channel::JawOpen, Channel::NoseSneerL),
            (Channel::CheekSquintR, Channel::JawOpen, Channel::NoseSneerR),
            (Channel::SquintL, Channel::Funnel, Channel::NoseSneerL),
            (Channel::SquintR, Channel::Funnel, Channel::NoseSneerR),
            (Channel::WideL, Channel::Pucker, Channel::NoseSneerL),
            (Channel::WideR, Channel::Pucker, Channel::NoseSneerR),
            // (and its way over the round plate is an arc)
            (Channel::BrowDownL, Channel::NoseSneerL, Channel::NoseSneerL),
            (Channel::BrowDownR, Channel::NoseSneerR, Channel::NoseSneerR),
        ] {
            m[fix as usize] = m[of as usize] * m[side as usize];
        }
        self.mouth = m;
    }

    /// The mouth's blend shapes (channels of [`super::face::FaceRig`]).
    pub fn mouth(&self) -> &[f32; CHANNELS] {
        &self.mouth
    }

    pub fn tail_mood(&self) -> TailMood {
        // (bored for a moment it only hangs lower; kept standing about, it lies down and taps)
        let bored = matches!(self.look, Look::Bored | Look::Dash | Look::Angry) as u8 as f32 * smoothstep(20.0, 26.0, self.stood);
        TailMood { jolt: self.jolt, tap: if self.look == Look::Angry { 0.0 } else { bored }, ..self.mood }
    }

    /// The head's own movement, laid over what the body's animation does with it (in the
    /// head's own frame, about the neck).
    pub fn head(&self) -> Quat {
        let d = |deg: f32| deg.to_radians();
        let nod = self.head.y + self.x[HEAD_NOD] + self.shift.x - 2.0 * self.speech.beat;
        let turn = self.head.x + self.x[HEAD_TURN] + self.shift.y;
        let tilt = self.x[HEAD_TILT] + self.shift.z + 0.05 * self.head.x;
        Quat::from_rotation_z(-d(turn)) * Quat::from_rotation_x(d(nod)) * Quat::from_rotation_y(d(tilt))
    }

    /// Turn the head's bone by [`Figure::head`].
    pub fn turn_head(&self, rig: &Rig, bones: &mut [Affine3A; SLOTS]) {
        let pivot = bones[HEAD].transform_point3(rig.head_pivot);
        let q = Quat::from_mat3a(&bones[HEAD].matrix3).normalize();
        if !pivot.is_finite() || !q.is_finite() {
            return;
        }
        bones[HEAD] = about(pivot, q * self.head() * q.inverse()) * bones[HEAD];
    }

    /// How far the trunk should come round after the eyes and the head (degrees, right
    /// positive): the last of the three, and only for what the neck would strain at.
    pub fn trunk_turn(&self) -> f32 {
        self.trunk
    }

    /// Whether it looks into the camera just now.
    pub fn eye_contact(&self) -> bool {
        self.watch.eye == Eye::On
    }

    /// The figure's state for the shader (`FigureLook`, 08_figure.wgsl says what is where):
    /// `bones` as posed, `turn` the model's rotation in the world.
    pub fn look(&self, rig: &FigureRig, bones: &[Affine3A; SLOTS], turn: Quat) -> [[f32; 4]; LOOK_VECS] {
        let mut out = [[0.0f32; 4]; LOOK_VECS];
        let t = self.time;
        // the screen comes on with a flicker
        let power = if self.boot >= 1.0 {
            1.0
        } else {
            ease(self.boot * 6.0) * if (self.boot * 23.0).sin() > -0.4 || self.boot > 0.5 { 1.0 } else { 0.45 }
        };
        let glow = self.x[GLOW].clamp(0.3, 1.6) * (1.0 + self.flash);
        out[0] = [t % 1000.0, power, self.glitch.clamp(0.0, 1.0).powi(2), 2.6 * glow];
        // (the lamps' own brightness, 0 … 24 each, the left one first, packed into what is over 1
        // of the boot scan once that is done: the shader so far takes anything from 1 on as done)
        let lamps = self.lamps.map(|l| (l.level * 14.0).round().clamp(0.0, 24.0));
        let packed = lamps.iter().rev().fold(0.0, |a, l| a * 25.0 + l);
        out[1] = [1.0, 0.86, 0.045, if self.boot < 1.0 { self.boot } else { 1.0 + packed }];
        // (screwed up they are a slit, not shut)
        let shut = self.shut().max(0.80 * (self.squint * 1.6).min(1.0));
        let speed = (self.gaze_v.length() * 0.012).min(0.08);
        for e in 0..2 {
            let x = &self.x[e * EYE..(e + 1) * EYE];
            // (a happy arch and a closed eye blink no more)
            let k = shut * (1.0 - x[7].clamp(0.0, 1.0)) * smoothstep(0.12, 0.5, x[3]);
            // the eyes squash as they shut and, hardly to be seen, as they jump
            let sx = x[2] * (1.0 + 0.24 * k + speed);
            let sy = x[3] * (1.0 - 0.93 * k) * (1.0 - 0.5 * speed);
            let base = 2 + e * 3;
            out[base] = [
                x[0] + self.gaze.x * 0.017,
                x[1] + self.gaze.y * 0.011 - 0.006 * k,
                sx.clamp(0.05, 1.7),
                sy.clamp(0.05, 1.7),
            ];
            let open = 1.0 - k;
            out[base + 1] = [x[4].clamp(0.0, 0.95) * open, x[5] * open, x[6].clamp(0.0, 0.9) * open, x[7].clamp(0.0, 1.0)];
            out[base + 2] = [x[8].clamp(0.0, 1.0) * open, x[9].clamp(0.0, 1.0) * open, x[10].clamp(0.0, 1.0) * open, x[11]];
        }
        let c = |k: usize| self.x[k].clamp(0.0, 1.0);
        out[8] = [c(FX_X), c(FX_SWEAT), c(FX_WARN), c(FX_CROSS)];
        let q = turn.normalize();
        out[9] = [q.x, q.y, q.z, q.w];
        // how much of the screen is lit decides how much light it throws
        let area = |e: usize| {
            let (a, b) = (out[2 + e * 3], out[3 + e * 3]);
            let hollow = out[4 + e * 3][0];
            (a[2] * a[3] * (1.0 - b[0]) * (1.0 - b[2]) * (1.0 - 0.55 * b[3]) * (1.0 - 0.45 * hollow)).clamp(0.0, 2.0)
        };
        let lit = (area(0) + area(1)) * 0.5;
        let light = (lit * (1.0 - out[8][0]) + 1.5 * out[8][0] + 0.6 * out[8][3]) * power * glow;
        let head = bones[HEAD];
        let hq = Quat::from_mat3a(&head.matrix3).normalize();
        let v = |p: Vec3, w: f32| [p.x, p.y, p.z, w];
        out[10] = v(head.transform_point3(rig.eyes), 2.6 * light);
        out[11] = v(hq * Vec3::Y, lit.min(1.0));
        // the headband's lamps together (each by itself: see `out[1]`), the syringe with the mood
        let lamps = self.lamps.iter().map(|l| l.level).sum::<f32>() / 5.0;
        out[12] = v(head.transform_point3(rig.lamps), 1.9 * lamps * power.max(0.5) * (1.0 + 0.6 * self.flash));
        let excited = self.mood.sting.max(0.4 * self.mood.wag);
        let beat = 1.0 + (0.06 + 0.14 * excited) * self.pulse.sin();
        // (a tail that does not shine: far off, or the shader took a lamp near its end for the
        // syringe and put it out)
        out[13] = if rig.tip_lit {
            v(bones[rig.tip_slot].transform_point3(rig.tip), 2.2 * beat * (1.0 + 0.35 * excited))
        } else {
            [0.0, 0.0, -100.0, 0.0]
        };
        let jaw = self.mouth[Channel::JawOpen as usize].max(self.mouth[Channel::Funnel as usize]);
        out[14] = v(hq * Vec3::Z, jaw);
        out[15] = v(head.transform_point3(rig.head), 0.0);
        out
    }
}

/// What a figure alive needs to know this frame: what its face reacts to, and how it is
/// moved (see [`super::tail::TailInput`]).
#[derive(Debug, Clone, Copy, Default)]
pub struct AliveInput {
    pub face: FigureInput,
    pub sit: bool,
    pub moved: Vec3,
    pub turned: f32,
    pub speed: f32,
    pub floor: bool,
    pub sway: Vec2,
    /// What its body is doing (see [`super::drone`]).
    pub cue: BodyCue,
    /// Where the camera is (model frame), while the figure is seen from outside on foot.
    pub camera: Option<Vec3>,
    /// Its hands hold a bar (a steering wheel's rim): the bar's radius and how far each hand is
    /// open on its way to another hold (0 … 1), instead of the shapes `cue` names.
    pub hold: Option<(f32, [f32; 2])>,
}

/// `J_CUE=<act or gesture>`: its body is taken to do that, whatever it does (`jump`: up and
/// down again every three seconds), for the face and the tail alone; `J_CAMERA=x,y,z`: a
/// camera there (model frame), for its eyes. For pictures of them.
fn forced() -> &'static (String, Option<Vec3>) {
    static FORCED: std::sync::OnceLock<(String, Option<Vec3>)> = std::sync::OnceLock::new();
    FORCED.get_or_init(|| {
        let at: Vec<f32> = std::env::var("J_CAMERA").unwrap_or_default().split(',').filter_map(|v| v.trim().parse().ok()).collect();
        let camera = if let [x, y, z] = at[..] { Some(Vec3::new(x, y, z)) } else { None };
        (std::env::var("J_CUE").unwrap_or_default().trim().to_ascii_lowercase(), camera)
    })
}

/// A cue by name, `t` seconds into it.
fn cue_by_name(name: &str, t: f32) -> Option<BodyCue> {
    let c = BodyCue { act_t: t, ..Default::default() };
    let gait = |act: Act, speed: f32, hz: f32| {
        let phase = (t * hz).fract();
        BodyCue { act, speed, phase, footfall: (-(phase * 2.0).fract() / (2.0 * hz) / 0.045).exp(), ..c }
    };
    Some(match name {
        "stand" => c,
        "turn" => BodyCue { act: Act::Turn, ..c },
        "walk" => gait(Act::Walk, 1.35, 1.0),
        "run" => gait(Act::Run, 4.0, 1.5),
        "kneel" => BodyCue { act: Act::Kneel, ..c },
        "sit" => BodyCue { act: Act::Sit, ..c },
        "jump" | "air" | "land" => match t % 3.0 {
            x if x < 1.2 => c,
            x if x < 1.9 => BodyCue { act: Act::Air, act_t: x - 1.2, rise: 3.43 - 9.81 * (x - 1.2), ..c },
            x => {
                let impact = 0.85 * (-(x - 1.9) / 0.16).exp();
                BodyCue { act: if impact > 0.12 { Act::Land } else { Act::Stand }, act_t: x - 1.9, impact, footfall: (-(x - 1.9) / 0.045).exp(), ..c }
            }
        },
        n => {
            let gesture = Gesture::by_name(n)?;
            // (held for four seconds of every five)
            let w = (t.rem_euclid(5.0) / 0.34).min((5.0 - t.rem_euclid(5.0) - 0.6) / 0.34).clamp(0.0, 1.0);
            BodyCue { gesture: if w > 0.0 { gesture } else { Gesture::None }, gesture_w: w, ..c }
        }
    })
}

/// All of a player figure that lives of its own accord: the face, the tail, the hair, the
/// fingers.
#[derive(Debug, Clone)]
pub struct Alive {
    seed: u32,
    time: f32,
    /// The gait, for a body whose animation does not tell it.
    phase: f32,
    figure: Option<Figure>,
    tail: Option<super::tail::Tail>,
    hair: super::hair::Hair,
    hands: super::hands::Hands,
}

impl Alive {
    pub fn new(seed: u32) -> Alive {
        Alive { seed, time: 0.0, phase: 0.0, figure: None, tail: None, hair: Default::default(), hands: Default::default() }
    }

    /// Whether a human type has anything for this to move.
    pub fn suits(ty: &HumanType) -> bool {
        ty.tail.is_some() || ty.hair.is_some() || ty.figure.is_some() || ty.hands.is_some()
    }

    /// What the body does, as far as it can be told: a body that is moved without saying so
    /// walks or runs.
    fn cue(&mut self, ty: &HumanType, input: &AliveInput) -> BodyCue {
        let dt = input.face.dt.clamp(0.0, 0.1);
        self.time += dt;
        let mut c = input.cue;
        if let Some(f) = cue_by_name(&forced().0, self.time) {
            return f;
        }
        if input.sit {
            return BodyCue { act: Act::Sit, ..c };
        }
        if c.act == Act::Stand && input.speed > 0.35 {
            let was = self.phase;
            self.phase = (was + 0.5 * ty.rig.cadence(input.speed) * dt).fract();
            c.act = if run_factor(input.speed) > 0.5 { Act::Run } else { Act::Walk };
            (c.phase, c.speed) = (self.phase, input.speed);
            c.footfall = (-(self.phase * 2.0).fract() / ty.rig.cadence(input.speed) / 0.045).exp();
        }
        c
    }

    /// Advance it all by `input.face.dt` and lay it over the figure's posed `bones`.
    pub fn pose(&mut self, ty: &HumanType, bones: &mut [Affine3A; SLOTS], input: &AliveInput) {
        use super::tail::{Tail, TailInput, follow_body};
        let dt = input.face.dt;
        let cue = self.cue(ty, input);
        let rig = &ty.rig;
        let camera = input.camera.or(forced().1).filter(|c| c.is_finite() && !input.sit);
        let mut mood = TailMood::default();
        let mut menace = 0.0;
        if let Some(fig) = ty.figure.as_ref() {
            let seed = self.seed as u64;
            let f = self.figure.get_or_insert_with(|| Figure::new(seed));
            let mut face = FigureInput { cue, turned: input.turned, ..input.face };
            // what it might look at, as the head sees it that the body's animation has made
            let head = bones[HEAD];
            let q = Quat::from_mat3a(&head.matrix3).normalize();
            let from = head.transform_point3(Vec3::new(rig.head_pivot.x, rig.head_pivot.y, fig.eyes.z));
            if q.is_finite() && from.is_finite() {
                let back = q.inverse();
                face.level = angles(q * Vec3::Y).y;
                face.neck = angles(Quat::from_mat3a(&bones[MAIN].matrix3).normalize().inverse() * (q * Vec3::Y));
                face.seen = camera.map(|c| Seen { at: angles(back * (c - from)), round: angles(c).x, far: (c - from).length() });
            }
            f.advance(&face);
            f.turn_head(rig, bones);
            mood = f.tail_mood();
            // (roused, the sting is on whoever looks)
            menace = if f.watch.near { mood.sting * 0.85 } else { 0.0 };
        }
        follow_body(bones);
        let (sit, moved, turned, speed, sway) = (input.sit, input.moved, input.turned, input.speed, input.sway);
        if let Some(rig) = ty.hands.as_ref() {
            match input.hold {
                Some((tube, open)) => self.hands.hold(rig, bones, tube, open, dt),
                None => self.hands.pose(rig, bones, cue.hands, dt),
            }
        }
        if let Some(t) = ty.tail.as_ref() {
            // the syringe over the shoulder, on whoever it is angry with or bends over
            let over = Vec3::new(0.0, 0.1, t.neck.z + 0.35);
            let menace = if cue.gesture == Gesture::Lean { cue.gesture_w } else { menace };
            let at = camera.filter(|c| c.y > 0.3).unwrap_or(Vec3::new(0.0, 2.2, 0.9));
            let aim = (menace > 0.0).then(|| (at - over, menace));
            let seed = self.seed;
            let tail = self.tail.get_or_insert_with(|| if sit { Tail::seated(seed) } else { Tail::new(seed) });
            tail.pose(t, bones, &TailInput { dt, sit, moved, turned, speed, floor: input.floor, mood, sway, cue, aim });
        }
        if let Some(rig) = ty.hair.as_ref() {
            // (on foot it is taken to be out of doors, where there is a little wind)
            self.hair.feel(&cue, !sit);
            self.hair.pose(rig, bones, &super::hair::HairInput { dt, moved, turned, speed, sway });
        }
    }

    /// How far the trunk should come round after the eyes and the head (degrees, right
    /// positive; 0: nowhere), for the body's animation to add to its own next frame.
    pub fn trunk_turn(&self) -> f32 {
        self.figure.as_ref().map_or(0.0, Figure::trunk_turn)
    }

    /// The mouth's blend shapes as they are now (None: a type without a screen for a face).
    pub fn mouth(&self) -> Option<&[f32; CHANNELS]> {
        self.figure.as_ref().map(Figure::mouth)
    }

    /// The figure's state for the shader, drawn with the model turned by `turn`.
    pub fn look(&self, ty: &HumanType, bones: &[Affine3A; SLOTS], turn: Quat) -> Option<[[f32; 4]; LOOK_VECS]> {
        Some(self.figure.as_ref()?.look(ty.figure.as_ref()?, bones, turn))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rig() -> FigureRig {
        FigureRig {
            eyes: Vec3::new(0.0, 0.15, 1.41),
            lamps: Vec3::new(0.0, 0.0, 1.6),
            head: Vec3::new(0.0, 0.0, 1.4),
            tip: Vec3::new(0.0, -1.4, 0.9),
            tip_slot: TAIL0 + 20,
            tip_lit: true,
        }
    }

    #[test]
    fn surfaces_are_known_by_their_textures() {
        assert_eq!(surface_kind("..\\texture\\J_visor.png"), 1);
        assert_eq!(surface_kind("J_hair.png"), 2);
        assert_eq!(surface_kind("man01.bmp"), 0);
        assert_eq!(surface_kind("body"), 5);
        assert_eq!(surface_kind("J_teeth.png"), 8);
    }

    #[test]
    fn every_look_settles_and_stays_finite() {
        for l in Look::ALL {
            let mut f = Figure::new(3);
            f.take(l, 1e9);
            for _ in 0..240 {
                f.advance(&FigureInput { dt: 1.0 / 60.0, hour: 12.0, ..Default::default() });
            }
            for k in 0..N {
                assert!((f.x[k] - f.to[k]).abs() < 0.05, "{l:?} {k}: {} not {}", f.x[k], f.to[k]);
            }
            let out = f.look(&rig(), &[Affine3A::IDENTITY; SLOTS], Quat::IDENTITY);
            assert!(out.iter().flatten().all(|v| v.is_finite()));
            assert!(f.mouth().iter().all(|v| (0.0..=1.0).contains(v)));
        }
        assert_eq!(Look::by_name("angry"), Some(Look::Angry));
    }

    /// One look after another, each from the one before: whatever the pair, nothing shoots past
    /// where it goes, and eyes, mouth and head set off in that order.
    #[test]
    fn a_change_of_look_never_overshoots_and_goes_from_the_eyes_to_the_head() {
        let dt = 1.0 / 120.0;
        let mut f = Figure::new(9);
        for a in Look::ALL {
            for b in Look::ALL {
                for l in [a, b] {
                    f.take(l, 1e9);
                    let from = f.x;
                    let mut set_off = [None::<f32>; 4];
                    let mut past = [0.0f32; N];
                    for n in 0..(2.6 / dt) as usize {
                        f.advance(&FigureInput { dt, hour: 12.0, ..Default::default() });
                        f.next_saccade = 1e9;
                        for k in 0..N {
                            let way = f.to[k] - from[k];
                            if way.abs() < if part(k) == POISE { 0.5 } else { 0.08 } {
                                continue;
                            }
                            let gone = (f.x[k] - from[k]) / way;
                            past[k] = past[k].max(gone - 1.0);
                            if gone > 0.1 && set_off[part(k)].is_none() {
                                set_off[part(k)] = Some(n as f32 * dt);
                            }
                        }
                    }
                    let worst = past.iter().copied().fold(0.0, f32::max);
                    assert!(worst < 0.03, "{a:?} -> {b:?}: {:.0}% too far", worst * 100.0);
                    let order: Vec<f32> = [EYES, LIPS, POISE].into_iter().filter_map(|p| set_off[p]).collect();
                    assert!(order.windows(2).all(|w| w[1] > w[0] + 0.02), "{a:?} -> {b:?}: {set_off:?}");
                }
            }
        }
    }

    #[test]
    fn a_face_at_rest_is_plain_and_still_yet_blinks_and_looks_about() {
        let (mut plain, mut still, mut all, mut blinks, mut looks) = (0, 0, 0, 0, Vec::new());
        for seed in 1..7 {
            let mut f = awake(seed, 1.0 / 60.0);
            let (mut gaze, mut was, mut shut) = (0.0f32, f.head(), false);
            for _ in 0..60 * 120 {
                f.advance(&FigureInput { dt: 1.0 / 60.0, hour: 12.0, ..Default::default() });
                gaze = gaze.max(f.gaze.x.abs());
                blinks += (f.shut() > 0.95 && !shut) as usize;
                shut = f.shut() > 0.95;
                plain += matches!(f.current(), Look::Neutral | Look::Bored) as usize;
                still += (f.head().angle_between(was).to_degrees() * 60.0 < 0.5) as usize;
                was = f.head();
                all += 1;
                if !looks.contains(&f.current()) {
                    looks.push(f.current());
                }
            }
            assert!(gaze > 0.3, "seed {seed}: the eyes went no farther than {gaze}");
        }
        let part = |n: usize| n as f32 / all as f32;
        let a_minute = blinks as f32 / (all as f32 / 3600.0);
        assert!(part(plain) > 0.75, "a plain face {:.2} of the time", part(plain));
        assert!((0.35..0.9).contains(&part(still)), "the head still {:.2} of the time", part(still));
        assert!((6.0..20.0).contains(&a_minute), "{a_minute} blinks a minute");
        assert!(looks.len() >= 4, "{looks:?}");
    }

    /// Speech as a recording has it: words of a few syllables, short stops, a pause.
    fn recorded(t: f32) -> f32 {
        let word = t % 0.92;
        if t % 4.6 > 3.7 || word > 0.80 {
            return 0.06;
        }
        let syllable = word % 0.27 / 0.27;
        0.32 + 0.60 * (std::f32::consts::PI * syllable).sin().powi(2)
    }

    #[test]
    fn it_speaks_with_a_small_mouth_that_follows_the_voice_and_shuts() {
        let dt = 1.0 / 60.0;
        for seed in 1..7 {
            let mut f = awake(seed, dt);
            let was = f.mouth()[Channel::JawOpen as usize];
            let (mut opened, mut open, mut most, mut shut, mut quick, mut was, mut paused) = (0, false, 0.0f32, 0, 0.0f32, was, 0.0f32);
            let secs = 23.0;
            for k in 0..(secs / dt) as usize {
                let t = k as f32 * dt;
                f.advance(&FigureInput { dt, hour: 12.0, talking: Some(recorded(t)), ..Default::default() });
                let jaw = f.mouth()[Channel::JawOpen as usize];
                opened += (!open && jaw > 0.12) as usize;
                open = if open { jaw > 0.07 } else { jaw > 0.12 };
                most = most.max(jaw);
                shut += (jaw < 0.05) as usize;
                quick = quick.max((jaw - was).abs() / dt);
                was = jaw;
                if t % 4.6 > 4.1 && f.x[M_JAW] < 0.02 {
                    // (unless she smiles with it open)
                    paused = paused.max(jaw);
                }
            }
            let (a_second, shut) = (opened as f32 / secs, shut as f32 * dt / secs);
            assert!((1.0..3.6).contains(&a_second), "seed {seed}: it opens {a_second:.1} times a second");
            assert!((0.25..0.66).contains(&most), "seed {seed}: as far as {most:.2}");
            assert!(shut > 0.15 && paused < 0.05, "seed {seed}: shut {shut:.2} of the time, {paused:.2} in a pause");
            assert!(quick < 8.0, "seed {seed}: {quick:.1} a second");
        }
    }

    #[test]
    fn what_it_mutters_ends_with_a_word_and_the_mouth_shut() {
        for seed in 1..20 {
            let mut f = awake(seed, 1.0 / 60.0);
            f.take(Look::Neutral, 1e9);
            f.say(1.5, 0.5);
            let (mut most, mut last) = (0.0f32, 0.0);
            for k in 0..180 {
                f.advance(&FigureInput { dt: 1.0 / 60.0, hour: 12.0, ..Default::default() });
                let jaw = f.mouth()[Channel::JawOpen as usize];
                most = most.max(jaw);
                if jaw > 0.03 {
                    last = k as f32 / 60.0;
                }
            }
            assert!((0.10..0.62).contains(&most) && last < 3.0, "seed {seed}: {most:.2}, until {last:.1} s");
        }
    }

    #[test]
    fn the_mouth_sits_to_the_side_that_is_seen_and_does_not_wander() {
        let dt = 1.0 / 60.0;
        for seed in 1..9 {
            let mut f = awake(seed, dt);
            let at = |f: &Figure| f.mouth()[Channel::NoseSneerR as usize] - f.mouth()[Channel::NoseSneerL as usize];
            assert!((0.6..0.82).contains(&at(&f)), "{}", at(&f));
            // the camera goes slowly to and fro in front of it, over to either side
            let (mut changes, mut side, mut middle) = (0, 1.0, 0);
            for k in 0..60 * 120 {
                let t = k as f32 * dt;
                f.advance(&watched(dt, 65.0 * (TAU * t / 40.0).sin(), 2.0));
                let x = at(&f);
                middle += (x.abs() < 0.35) as usize;
                if x * side < -0.2 {
                    side = -side;
                    changes += 1;
                }
            }
            assert!(changes <= 7, "seed {seed}: {changes} changes in two minutes");
            assert!(middle < 60 * 6, "seed {seed}: {middle} frames under the middle");
            // and from its left it is on its left in the end
            for _ in 0..60 * 25 {
                f.advance(&watched(dt, -65.0, 2.0));
            }
            assert!(at(&f) < -0.35, "seed {seed}: {}", at(&f));
        }
    }

    #[test]
    fn a_hard_stop_frightens_it() {
        let mut f = Figure::new(5);
        let drive = |a: Vec2| FigureInput { dt: 1.0 / 60.0, hour: 12.0, driving: Some((10.0, a)), ..Default::default() };
        for _ in 0..240 {
            f.advance(&drive(Vec2::ZERO));
        }
        f.advance(&drive(Vec2::new(0.0, -6.0)));
        assert_eq!(f.current(), Look::Surprised);
        assert!(f.tail_mood().jolt > 0.5);
        for _ in 0..70 {
            f.advance(&drive(Vec2::ZERO));
        }
        assert_eq!(f.current(), Look::Angry);
    }

    /// A face that has been on for a while, by itself.
    fn awake(seed: u64, dt: f32) -> Figure {
        let mut f = Figure::new(seed);
        for _ in 0..(3.0 / dt) as usize {
            f.advance(&FigureInput { dt, hour: 12.0, ..Default::default() });
        }
        f
    }

    fn watched(dt: f32, round: f32, far: f32) -> FigureInput {
        FigureInput { dt, hour: 12.0, seen: Some(Seen { at: Vec2::new(round, 4.0), round, far }), ..Default::default() }
    }

    #[test]
    fn it_meets_the_cameras_eye_first_with_its_eyes_then_with_its_head() {
        let dt = 1.0 / 120.0;
        for seed in 1..25 {
            let mut f = awake(seed, dt);
            let (mut eyes, mut head) = (None, None);
            for k in 0..(1.6 / dt) as usize {
                f.advance(&watched(dt, 46.0, 2.0));
                let t = k as f32 * dt;
                let looks = f.head.x + f.x[HEAD_TURN] + f.gaze.x * EYE_DEG;
                if eyes.is_none() && f.eye_contact() && looks > 20.0 {
                    eyes = Some(t);
                }
                if head.is_none() && f.eye_contact() && f.head.x > 30.0 {
                    head = Some(t);
                }
            }
            let (e, h) = (eyes.expect("the eyes"), head.expect("the head"));
            assert!((0.10..0.95).contains(&e) && h > e + 0.08, "seed {seed}: eyes at {e:.2} s, head at {h:.2} s");
            // (there they are on it: a small jump aside is all)
            let looks = f.head.x + f.x[HEAD_TURN] + f.gaze.x * EYE_DEG;
            assert!(!f.eye_contact() || (looks - 46.0).abs() < 9.0, "seed {seed}: {looks}");
        }
    }

    #[test]
    fn it_does_not_stare_nor_forget_the_camera() {
        let dt = 1.0 / 60.0;
        for seed in 1..9 {
            let mut f = awake(seed, dt);
            let (mut on, mut looks) = (0, Vec::new());
            for _ in 0..60 * 60 {
                f.advance(&watched(dt, 10.0, 2.5));
                on += f.eye_contact() as usize;
                if !looks.contains(&f.current()) {
                    looks.push(f.current());
                }
            }
            let part = on as f32 / 3600.0;
            assert!((0.25..0.80).contains(&part), "seed {seed}: on it {part:.2} of the time");
            // (three in a minute are enough: she used to pull a face every four seconds)
            assert!(looks.contains(&Look::Neutral) && looks.len() >= 3, "seed {seed}: {looks:?}");
        }
    }

    #[test]
    fn it_does_not_dither_at_the_edge_of_what_it_sees() {
        let dt = 1.0 / 60.0;
        let mut f = awake(4, dt);
        let (mut turns, mut near, mut quick) = (0, false, 0.0f32);
        for k in 0..60 * 20 {
            let wobble = (k as f32 * dt * TAU * 1.5).sin() * 4.0;
            f.advance(&watched(dt, SEES.0 + wobble, 2.0));
            turns += (f.watch.near != near) as usize;
            near = f.watch.near;
            quick = quick.max(f.head_v.length());
        }
        assert!(turns <= 1, "{turns} changes of mind");
        assert!(quick < 420.0, "{quick} degrees a second");
        // the neck goes only so far, whatever the trunk has turned it by already
        for k in 0..240 {
            f.advance(&FigureInput { neck: Vec2::new(20.0, 0.0), ..watched(dt, 74.0, 2.0) });
            // (the trunk is there at once in this test: the head has a moment to give way)
            assert!(k < 60 || f.head.x + 20.0 < NECK + 8.0, "{}", f.head.x);
        }
    }

    #[test]
    fn bent_over_somebody_it_looks_him_in_the_face() {
        let dt = 1.0 / 60.0;
        let mut f = awake(12, dt);
        for k in 0..60 {
            let cue = BodyCue { gesture: Gesture::Lean, gesture_w: (k as f32 / 12.0).min(1.0), ..Default::default() };
            // (the body holds the head up against a trunk bent low)
            let seen = Some(Seen { at: Vec2::new(-20.0, 16.0), round: -16.0, far: 1.1 });
            f.advance(&FigureInput { dt, hour: 12.0, cue, seen, neck: Vec2::new(0.0, 49.0), ..Default::default() });
        }
        assert!(f.eye_contact() && f.head.y > 8.0 && f.head.x < -12.0, "{}", f.head);
    }

    #[test]
    fn at_the_wheel_it_looks_at_the_road_not_the_dashboard() {
        for seed in 0..6 {
            let mut f = Figure::new(seed);
            let mut gaze = Vec::new();
            for k in 0..30 * 300 {
                f.advance(&FigureInput { dt: 1.0 / 30.0, hour: 12.0, driving: Some((9.0, Vec2::ZERO)), level: -9.0, ..Default::default() });
                if k > 60 {
                    assert!((3.0..21.0).contains(&f.head.y), "the head hangs: {:.1}", f.head.y - 9.0);
                    gaze.push(f.want.y - 9.0);
                }
            }
            // (most of the time, that is: the mirrors hang higher)
            gaze.sort_by(f32::total_cmp);
            let mid = gaze[gaze.len() / 2];
            assert!(mid.abs() < 4.0, "it looks {mid:.1} degrees off the road");
        }
    }

    #[test]
    fn it_turns_its_head_the_same_at_any_frame_rate() {
        let turned = |fps: f32| {
            let mut sum = 0.0;
            for seed in 1..41 {
                let mut f = awake(seed, 1.0 / fps);
                for _ in 0..(1.4 * fps) as usize {
                    f.advance(&watched(1.0 / fps, 40.0, 2.0));
                }
                sum += f.head.x / 40.0;
            }
            sum
        };
        let (slow, fast) = (turned(30.0), turned(144.0));
        assert!((slow - fast).abs() < 3.0 && slow > 30.0, "{slow} {fast}");
    }

    #[test]
    fn the_lamps_blink_one_by_one_and_reach_the_shader() {
        let mut f = awake(6, 1.0 / 60.0);
        let (mut low, mut high, mut dark) = ([9.0f32; 5], [0.0f32; 5], 0);
        for _ in 0..60 * 60 {
            f.advance(&FigureInput { dt: 1.0 / 60.0, hour: 12.0, ..Default::default() });
            for (k, l) in f.lamps.iter().enumerate() {
                (low[k], high[k]) = (low[k].min(l.level), high[k].max(l.level));
            }
            dark = dark.max(f.lamps.iter().filter(|l| l.level < 0.3).count());
        }
        assert!(low.iter().all(|l| *l < 0.25) && high.iter().all(|h| *h > 0.8), "{low:?} {high:?}");
        assert!(dark < 5, "all of them shut at once");
        // as the shader takes them apart
        let out = f.look(&rig(), &[Affine3A::IDENTITY; SLOTS], Quat::IDENTITY);
        assert!(out[1][3] >= 1.0 && out[1][3] < 16_777_216.0);
        let packed = (out[1][3] - 1.0 + 0.5) as u32;
        for (k, l) in f.lamps.iter().enumerate() {
            let got = (packed / 25u32.pow(k as u32) % 25) as f32 / 14.0;
            assert!((got - l.level).abs() < 0.05 || l.level > 24.0 / 14.0, "{k}: {got} not {}", l.level);
        }
    }

    #[test]
    fn every_gesture_shows_in_the_face() {
        for g in [Gesture::HandsOnHips, Gesture::HandOnHip, Gesture::Crossed, Gesture::Lean, Gesture::Present, Gesture::Wave, Gesture::HairFlick] {
            let mut f = awake(8, 1.0 / 60.0);
            let mut seen = Vec::new();
            for k in 0..90 {
                let cue = BodyCue { gesture: g, gesture_w: (k as f32 / 20.0).min(1.0), act_t: 5.0, ..Default::default() };
                f.advance(&FigureInput { cue, ..watched(1.0 / 60.0, 5.0, 2.0) });
                if !seen.contains(&f.current()) {
                    seen.push(f.current());
                }
            }
            if g == Gesture::HairFlick {
                assert_eq!(f.current(), Look::Pleased);
                // (how high the eyes stand open)
                assert!(f.x[3] < 0.3 && f.x[EYE + 3] < 0.3, "the eyes shut: {} {}", f.x[3], f.x[EYE + 3]);
            }
            assert!(!seen.is_empty() && f.x.iter().all(|v| v.is_finite()), "{g:?}");
        }
    }
}
