//! Her face is a display behind a visor, and it is alive: nothing on it is played back, all of it
//! comes from what happens to her and from chance, and chance is her own (her seed), so that the
//! same seed lives the same life at any frame rate.
//!
//! - Moods ([`Mood`]) come and go by degrees. Under it all lies a ground mood that suits what she
//!   is doing (calm at rest, focused at the wheel, bored after a long time of nothing, sore after a
//!   crash); every few seconds something passes over it, or at once when something happens. Each
//!   has its way of coming, a hold that drifts and its way of going, stronger on one side than on
//!   the other, and brows, lids and mouth never arrive together. How they look and when they come
//!   is a [`Book`] that `character.json` may rewrite.
//! - The eyes ([`Gaze`]) jump from one point of interest to the next and rest there, with the small
//!   jumps eyes make; a far one takes the head along, a moment later. The lids ([`Lids`]) blink
//!   unevenly, and with most of the far glances.
//! - Lips speak over the mood ([`Talk`]).
//! - Eyes only a display can have (^ ^, rings, crosses) take the place of the ordinary ones behind
//!   a blink ([`Swap`]), so that there is never a half of each.
//!
//! Last of all [`fit`] keeps the shapes from working against each other: they are sums of offsets,
//! and two that close the same lid would turn it inside out.
//!
//! It all goes in steps of [`TICK`] and is shown between the last two of them.

use super::clips::Sample;
use super::*;
use serde_json::Value;

const TICK: f32 = 1.0 / 120.0;

/// The shapes of the model, by [`NAMES`]. Left and right are hers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum S {
    BlinkL,
    BlinkR,
    SquintL,
    SquintR,
    WideL,
    WideR,
    UpL,
    UpR,
    DownL,
    DownR,
    InL,
    InR,
    OutL,
    OutR,
    BrowDownL,
    BrowDownR,
    BrowInner,
    BrowOuterL,
    BrowOuterR,
    SmileL,
    SmileR,
    FrownL,
    FrownR,
    PressL,
    PressR,
    Pucker,
    Funnel,
    Jaw,
    Aa,
    Ee,
    Ih,
    Oh,
    Uu,
    Pp,
    Ff,
    Ss,
    /// The toothy grin, in the place of the mouth.
    Teeth,
    /// ^ eyes.
    HappyL,
    HappyR,
    Cross,
    Rings,
}

pub(super) use S::*;

pub(super) const SHAPES: usize = Rings as usize + 1;

pub(super) const ALL: [S; SHAPES] = [
    BlinkL, BlinkR, SquintL, SquintR, WideL, WideR, UpL, UpR, DownL, DownR, InL, InR, OutL, OutR, BrowDownL, BrowDownR, BrowInner, BrowOuterL, BrowOuterR, SmileL, SmileR, FrownL, FrownR, PressL, PressR, Pucker, Funnel, Jaw, Aa, Ee, Ih, Oh, Uu, Pp, Ff,
    Ss, Teeth, HappyL, HappyR, Cross, Rings,
];

pub(super) const NAMES: [&str; SHAPES] = [
    "eyeBlinkLeft",
    "eyeBlinkRight",
    "eyeSquintLeft",
    "eyeSquintRight",
    "eyeWideLeft",
    "eyeWideRight",
    "eyeLookUpLeft",
    "eyeLookUpRight",
    "eyeLookDownLeft",
    "eyeLookDownRight",
    "eyeLookInLeft",
    "eyeLookInRight",
    "eyeLookOutLeft",
    "eyeLookOutRight",
    "browDownLeft",
    "browDownRight",
    "browInnerUp",
    "browOuterUpLeft",
    "browOuterUpRight",
    "mouthSmileLeft",
    "mouthSmileRight",
    "mouthFrownLeft",
    "mouthFrownRight",
    "mouthPressLeft",
    "mouthPressRight",
    "mouthPucker",
    "mouthFunnel",
    "jawOpen",
    "viseme_aa",
    "viseme_E",
    "viseme_I",
    "viseme_O",
    "viseme_U",
    "viseme_PP",
    "viseme_FF",
    "viseme_SS",
    "fx_grin",
    "fx_happyLeft",
    "fx_happyRight",
    "fx_x",
    "fx_hollow",
];

/// How much of each shape, by [`S`].
pub(super) type Weights = [f32; SHAPES];

impl S {
    pub fn named(name: &str) -> Option<S> {
        NAMES.iter().position(|n| n.eq_ignore_ascii_case(name.trim())).map(|k| ALL[k])
    }

    /// The same on the other side.
    pub fn mirrored(self) -> S {
        let k = self as usize;
        match self {
            BrowInner | Pucker | Funnel | Jaw | Aa | Ee | Ih | Oh | Uu | Pp | Ff | Ss | Teeth | Cross | Rings => self,
            _ if NAMES[k].ends_with("Left") => ALL[k + 1],
            _ => ALL[k - 1],
        }
    }

    fn part(self) -> Part {
        match self {
            BrowDownL | BrowDownR | BrowInner | BrowOuterL | BrowOuterR => Part::Brows,
            _ if (self as usize) < BrowDownL as usize || (self as usize) > Teeth as usize => Part::Eyes,
            _ => Part::Mouth,
        }
    }

    /// One picture in the place of another: there is no half of it.
    fn whole(self) -> bool {
        self as usize >= Teeth as usize
    }

    /// The most it may change in a second before [`fit`].
    fn rate(self) -> f32 {
        match self {
            BlinkL | BlinkR => 22.0,
            UpL | UpR | DownL | DownR | InL | InR | OutL | OutR => 26.0,
            WideL | WideR | SquintL | SquintR => 15.0,
            BrowDownL | BrowDownR | BrowInner | BrowOuterL | BrowOuterR => 14.0,
            Jaw | Aa | Ee | Ih | Oh | Uu | Pp | Ff | Ss => 15.0,
            _ => 11.0,
        }
    }
}

/// What comes and goes together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Brows,
    Eyes,
    Mouth,
}

/// The shapes of the model, all meshes' in a row: which of ours each is.
#[derive(Debug, Clone, Default)]
pub(super) struct Shapes(Vec<Option<S>>);

impl Shapes {
    pub fn find<'a>(names: impl Iterator<Item = &'a str>) -> Shapes {
        Shapes(names.map(S::named).collect())
    }
}

// ------------------------------------------------------------------------------------ moods

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum Mood {
    /// Her own face: a calm smirk with a fang.
    Smirk,
    Amused,
    Smile,
    Happy,
    Grin,
    Curious,
    Doubt,
    Think,
    Focused,
    Effort,
    Bored,
    Sleepy,
    Annoyed,
    Worried,
    Surprised,
    Shocked,
    Dizzy,
    Wink,
    EyeRoll,
    /// The tongue in a cheek.
    Cheek,
    Sigh,
    Yawn,
}

use Mood::*;

pub(super) const MOODS: usize = Yawn as usize + 1;

pub(super) type LookRow = (Mood, &'static str, &'static [(S, f32)], [f32; 2], [f32; 2], [f32; 2]);

/// Mood, its name in the file, its shapes when it is stronger on her left, seconds to come and to
/// go, seconds it stays (0: as `mood_length` says), the head's tilt to her left and nod up (degrees).
pub(super) const LOOKS: [LookRow; MOODS] = [
    (Smirk, "smirk", &[(SmileL, 0.35), (BrowOuterR, 0.16), (SquintL, 0.16), (SquintR, 0.05)], [0.6, 0.6], [0.0, 0.0], [1.5, 0.0]),
    (Amused, "amused", &[(SmileL, 1.0), (SmileR, 0.3), (SquintL, 0.64), (SquintR, 0.42), (BrowOuterR, 0.6), (Ih, 0.28)], [0.32, 0.5], [0.0, 0.0], [4.5, 1.5]),
    (Smile, "smile", &[(SmileL, 0.9), (SmileR, 0.85), (SquintL, 0.36), (SquintR, 0.42), (BrowOuterL, 0.3), (BrowInner, 0.2), (Jaw, 0.26)], [0.28, 0.55], [0.0, 0.0], [3.5, 2.5]),
    (Happy, "happy", &[(HappyL, 1.0), (HappyR, 1.0), (SmileL, 0.85), (SmileR, 0.65), (Jaw, 0.46)], [0.2, 0.3], [1.1, 2.4], [6.5, 3.0]),
    (Grin, "grin", &[(Teeth, 1.0), (SquintL, 0.62), (SquintR, 0.3), (BrowDownL, 0.5), (BrowOuterR, 0.7)], [0.18, 0.3], [1.0, 2.6], [5.0, 2.0]),
    (Curious, "curious", &[(WideL, 0.9), (WideR, 0.4), (BrowOuterL, 1.0), (BrowOuterR, 0.35), (BrowInner, 0.25), (Funnel, 0.36), (Jaw, 0.08)], [0.2, 0.4], [0.0, 0.0], [9.5, 0.0]),
    (Doubt, "doubt", &[(BrowDownL, 0.8), (SquintL, 0.8), (WideR, 0.35), (BrowOuterR, 1.0), (PressL, 0.45), (FrownR, 0.75)], [0.26, 0.45], [0.0, 0.0], [7.0, 0.0]),
    (Think, "think", &[(BrowInner, 0.45), (BrowDownR, 0.45), (SquintR, 0.45), (SmileL, 0.2), (Pucker, 0.6)], [0.38, 0.45], [1.2, 2.8], [5.5, 3.5]),
    (Focused, "focused", &[(BrowDownL, 0.36), (BrowDownR, 0.26), (SquintL, 0.3), (SquintR, 0.24), (PressL, 0.22), (SmileL, 0.12)], [0.9, 0.8], [0.0, 0.0], [0.0, 0.0]),
    (Effort, "effort", &[(BrowDownL, 0.66), (BrowDownR, 0.5), (SquintL, 0.46), (SquintR, 0.38), (SmileL, 0.6), (SmileR, 0.5), (Ee, 0.7)], [0.5, 0.9], [0.0, 0.0], [0.0, 1.0]),
    (Bored, "bored", &[(BlinkL, 0.5), (BlinkR, 0.42), (BrowOuterR, 0.2), (FrownL, 0.75), (FrownR, 0.3), (PressL, 0.2)], [1.8, 0.35], [0.0, 0.0], [8.0, -2.0]),
    (Sleepy, "sleepy", &[(BlinkL, 0.64), (BlinkR, 0.58), (BrowInner, 0.3), (BrowOuterL, 0.2), (FrownL, 0.4), (Jaw, 0.06)], [2.4, 0.3], [0.0, 0.0], [6.0, -3.0]),
    (Annoyed, "annoyed", &[(BrowDownL, 1.0), (BrowDownR, 0.8), (SquintL, 0.5), (SquintR, 0.4), (FrownL, 0.95), (FrownR, 0.6), (PressR, 0.2)], [0.22, 0.7], [0.0, 0.0], [2.5, -1.5]),
    (Worried, "worried", &[(BrowInner, 1.0), (WideL, 0.5), (WideR, 0.5), (FrownL, 0.75), (FrownR, 0.5), (Jaw, 0.14)], [0.16, 0.7], [1.0, 1.8], [1.0, 0.0]),
    (Surprised, "surprised", &[(WideL, 1.0), (WideR, 1.0), (BrowOuterL, 1.0), (BrowOuterR, 0.85), (BrowInner, 0.25), (Jaw, 0.72), (Funnel, 0.36)], [0.11, 0.45], [0.5, 1.0], [0.0, 5.0]),
    (Shocked, "shocked", &[(Rings, 1.0), (Jaw, 0.5), (Funnel, 0.4), (FrownL, 0.3)], [0.09, 0.3], [0.0, 0.0], [0.0, 6.0]),
    (Dizzy, "dizzy", &[(Cross, 1.0), (Jaw, 0.4), (FrownR, 0.4), (SmileL, 0.2)], [0.09, 0.3], [0.0, 0.0], [10.0, 0.0]),
    (Wink, "wink", &[(BlinkL, 1.0), (SmileL, 1.0), (SmileR, 0.35), (Jaw, 0.24), (BrowDownL, 0.2), (BrowOuterR, 0.85)], [0.13, 0.26], [0.45, 0.7], [8.5, 1.0]),
    (EyeRoll, "eye_roll", &[(BlinkL, 0.26), (BlinkR, 0.2), (BrowOuterL, 0.55), (BrowOuterR, 0.35), (FrownL, 0.7), (FrownR, 0.4), (PressR, 0.3)], [0.2, 0.35], [1.15, 1.5], [5.0, 4.5]),
    (Cheek, "cheek", &[(PressR, 0.8), (SmileL, 0.9), (Pucker, 0.24), (SquintL, 0.3), (SquintR, 0.66), (BrowOuterL, 0.9)], [0.25, 0.35], [1.2, 2.2], [7.0, 2.0]),
    (Sigh, "sigh", &[(BlinkL, 0.74), (BlinkR, 0.68), (BrowInner, 0.55), (BrowOuterL, 0.2), (Funnel, 0.75), (Pucker, 0.1), (FrownL, 0.25)], [0.3, 0.5], [1.7, 2.3], [2.5, -2.0]),
    (Yawn, "yawn", &[(Jaw, 1.0), (Funnel, 0.15), (BrowInner, 0.6), (SquintL, 0.6), (SquintR, 0.65), (BlinkL, 0.86), (BlinkR, 0.9)], [0.3, 0.35], [3.4, 4.2], [2.5, 9.0]),
];

/// What she is about, as far as what crosses her mind depends on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum Moment {
    Stand,
    Walk,
    Run,
    Drive,
    /// At the wheel of a bus that stands.
    Wait,
    Talk,
    Board,
    Bored,
    /// Somebody looks her in the face from close by.
    Watched,
}

const MOMENTS: usize = Moment::Watched as usize + 1;

/// How often which mood passes over her face at such a moment.
pub(super) const WHEN: [(&str, &[(Mood, f32)]); MOMENTS] = [
    ("stand", &[(Amused, 2.4), (Smile, 0.7), (Happy, 0.5), (Grin, 0.9), (Curious, 1.6), (Doubt, 1.1), (Think, 1.5), (Annoyed, 0.4), (Cheek, 0.7), (Sigh, 0.3)]),
    ("walk", &[(Amused, 2.2), (Smile, 0.9), (Happy, 0.7), (Grin, 0.8), (Curious, 1.4), (Doubt, 0.7), (Think, 0.9), (Cheek, 0.5)]),
    ("run", &[(Grin, 3.2), (Amused, 1.4), (Happy, 1.0), (Annoyed, 0.5), (Curious, 0.5)]),
    ("drive", &[(Amused, 2.0), (Smile, 0.6), (Grin, 0.5), (Curious, 1.0), (Doubt, 1.0), (Think, 1.0), (Annoyed, 0.8), (Cheek, 0.7), (Sigh, 0.3)]),
    ("wait", &[(Amused, 1.8), (Smile, 0.6), (Grin, 0.5), (Curious, 1.2), (Doubt, 1.0), (Think, 1.6), (Annoyed, 0.6), (Cheek, 0.9), (Sigh, 0.8), (EyeRoll, 0.4)]),
    ("talk", &[(Amused, 1.4), (Smile, 1.4), (Curious, 1.6), (Doubt, 1.2), (Annoyed, 0.5), (EyeRoll, 0.4)]),
    ("board", &[(Smile, 3.0), (Happy, 1.3), (Amused, 1.4), (Curious, 1.0), (EyeRoll, 1.0), (Wink, 0.5), (Doubt, 0.5)]),
    ("bored", &[(Yawn, 1.7), (Sigh, 2.0), (EyeRoll, 1.4), (Think, 0.8), (Cheek, 1.0), (Annoyed, 0.6), (Curious, 0.4)]),
    ("watched", &[(Amused, 2.6), (Wink, 1.5), (Cheek, 1.5), (Curious, 0.9), (Grin, 0.9), (Doubt, 0.6)]),
];

#[derive(Debug, Clone)]
struct Look {
    shapes: Vec<(S, f32)>,
    rise: f32,
    fall: f32,
    stay: [f32; 2],
    head: Vec2,
}

/// How her moods look and when they come: [`LOOKS`] and [`WHEN`], with what `character.json` has
/// under `/face/moods` and `/face/when` in their place.
#[derive(Debug, Clone)]
pub(super) struct Book {
    looks: Vec<Look>,
    when: [[f32; MOODS]; MOMENTS],
}

fn mood_named(name: &str) -> Option<Mood> {
    LOOKS.iter().find(|l| l.1 == name).map(|l| l.0)
}

pub(super) fn read(j: &Json) -> Book {
    for (list, known) in [("moods", LOOKS.map(|l| l.1).as_slice()), ("when", WHEN.map(|w| w.0).as_slice())] {
        for name in j.0.pointer(&format!("/face/{list}")).and_then(Value::as_object).into_iter().flat_map(|m| m.keys()) {
            if !name.starts_with('_') && !known.contains(&name.as_str()) {
                log::warn!("character.json: /face/{list}: there is no \"{name}\"");
            }
        }
    }
    let looks = LOOKS
        .iter()
        .map(|&(_, name, shapes, speed, stay, head)| {
            let at = |k: &str| format!("/face/moods/{name}/{k}");
            let speed = j.nums(&at("speed"), speed).map(|v| v.clamp(0.02, 10.0));
            let given = j.0.pointer(&at("shapes")).and_then(Value::as_object);
            let mut shapes: Vec<(S, f32)> = match given {
                Some(m) => m
                    .iter()
                    .filter_map(|(n, v)| {
                        let s = S::named(n);
                        if s.is_none() {
                            log::warn!("character.json: /face/moods/{name}: there is no shape \"{n}\"");
                        }
                        Some((s?, v.as_f64().filter(|v| v.is_finite())?.clamp(0.0, 1.0) as f32))
                    })
                    .collect(),
                None => shapes.to_vec(),
            };
            shapes.sort_by_key(|s| s.0 as usize);
            Look { shapes, rise: speed[0], fall: speed[1], stay: j.nums(&at("stay"), stay).map(|v| v.clamp(0.0, 60.0)), head: Vec2::from(j.nums(&at("head"), head).map(|v| v.clamp(-25.0, 25.0))) }
        })
        .collect();
    let when = WHEN.map(|(name, list)| {
        let mut out = [0.0; MOODS];
        match j.0.pointer(&format!("/face/when/{name}")).and_then(Value::as_object) {
            Some(m) => {
                for (n, v) in m {
                    match mood_named(n) {
                        Some(k) => out[k as usize] = v.as_f64().filter(|v| v.is_finite()).unwrap_or(0.0).max(0.0) as f32,
                        None => log::warn!("character.json: /face/when/{name}: there is no mood \"{n}\""),
                    }
                }
            }
            None => list.iter().for_each(|&(k, w)| out[k as usize] = w),
        }
        out
    });
    Book { looks, when }
}

/// A mood on her face, from its coming to its going.
#[derive(Debug, Clone)]
struct Act {
    mood: Mood,
    /// What lies under the others, for as long as it suits.
    ground: bool,
    t: f32,
    /// When it begins to go.
    end: f32,
    rise: f32,
    fall: f32,
    /// How much brows, eyes and mouth are late, coming and going.
    late: [[f32; 3]; 2],
    much: f32,
    /// Stronger on her right.
    mirrored: bool,
    seed: u32,
}

impl Act {
    /// How far it has come (0 … 1).
    fn on(&self, p: Part) -> f32 {
        let [come, go] = [0, 1].map(|k| self.late[k][p as usize]);
        smoothstep(0.0, self.rise, self.t - come) * (1.0 - smoothstep(0.0, self.fall, self.t - self.end - go))
    }

    fn over(&self) -> bool {
        self.t > self.end + self.fall + self.late[1].iter().fold(0.0, |a: f32, b| a.max(*b))
    }

    fn leave(&mut self) {
        self.end = self.end.min(self.t);
    }

    /// What happens within it: a yawn opens up and shuts, a sigh is a breath in and one out.
    fn course(&self, p: Part) -> f32 {
        let u = self.t / self.end.max(0.1);
        let bump = |a: f32, b: f32, c: f32, d: f32| smoothstep(a, b, u) * (1.0 - smoothstep(c, d, u));
        match (self.mood, p) {
            (Yawn, Part::Brows) => bump(0.02, 0.35, 0.72, 0.98),
            (Yawn, Part::Eyes) => 0.25 * bump(0.0, 0.12, 0.8, 1.0) + 0.75 * bump(0.18, 0.45, 0.76, 0.94),
            (Yawn, Part::Mouth) => bump(0.1, 0.44, 0.66, 0.88) * (0.94 + 0.06 * (self.t * 9.0).sin()),
            (Sigh, Part::Brows) => bump(0.0, 0.28, 0.4, 0.75),
            (Sigh, Part::Eyes) => smoothstep(0.22, 0.6, u),
            (Sigh, Part::Mouth) => bump(0.3, 0.46, 0.6, 0.95),
            // (it shakes her a little)
            (Happy, Part::Mouth) => 0.85 + 0.15 * (self.t * 8.4).sin(),
            // (woozy; and a jaw that trembles)
            (Dizzy, Part::Mouth) => 0.78 + 0.22 * (self.t * 3.3).sin(),
            (Shocked, Part::Mouth) => 0.92 + 0.08 * (self.t * 17.0).sin(),
            // (it goes over the inside of the cheek)
            (Cheek, Part::Mouth) => 0.78 + 0.22 * (self.t * 5.2 + (self.seed % 7) as f32).sin(),
            _ => 1.0,
        }
    }
}

// ------------------------------------------------------------------------------------ lids

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Blink {
    Plain,
    /// Half shut only.
    Lazy,
    /// Tired, and shut for a while.
    Slow,
    /// Once more right after it.
    Twice,
}

/// Blinks: shut fast, open slower, and the two eyes not quite alike.
#[derive(Debug, Clone)]
struct Lids {
    /// Seconds into one; none under way when over `length`.
    t: f32,
    /// To shut, stay shut and open (s).
    course: [f32; 3],
    much: [f32; 2],
    late: [f32; 2],
    again: Option<f32>,
    next: f32,
    /// Since the last began.
    since: f32,
    /// How far each eye is shut by it.
    out: [f32; 2],
}

impl Lids {
    fn start(&mut self, kind: Blink, rng: &mut Rng) {
        let r = rng.unit();
        self.course = match kind {
            Blink::Lazy => [0.11 + 0.05 * r, 0.05, 0.26 + 0.12 * r],
            Blink::Slow => [0.15 + 0.06 * r, 0.12 + 0.22 * r, 0.32 + 0.1 * r],
            _ => [0.06 + 0.02 * r, 0.02 + 0.03 * r, 0.14 + 0.08 * r],
        };
        let much = if kind == Blink::Lazy { rng.between([0.5, 0.72]) } else { 1.0 };
        let side = (rng.unit() < 0.5) as usize;
        self.much = [much; 2];
        self.much[side] *= rng.between([0.94, 1.0]);
        self.late = [0.0; 2];
        self.late[side] = rng.between([0.004, 0.018]);
        self.again = (kind == Blink::Twice).then(|| rng.between([0.05, 0.14]));
        // (one that comes in the middle of another goes on from there)
        let there = 0.5 * (self.out[0] + self.out[1]) / much;
        self.t = self.course[0] * (0.5 - ((1.0 - 2.0 * there.clamp(0.0, 1.0)).asin() / 3.0).sin());
        self.since = 0.0;
    }

    fn busy(&self) -> bool {
        self.t < self.course.iter().sum::<f32>() + 0.02
    }

    /// `pace`: how much longer than usual she goes without.
    fn advance(&mut self, tired: f32, pace: f32, rng: &mut Rng, dt: f32) {
        self.t += dt;
        self.since += dt;
        self.out = [0, 1].map(|e| approach(self.out[e], self.course_of(e), 27.0 * dt));
        if !self.busy() {
            if let Some(wait) = self.again {
                if self.t > self.course.iter().sum::<f32>() + 0.02 + wait {
                    self.start(Blink::Plain, rng);
                    self.much = self.much.map(|m| m * 0.88);
                }
                return;
            }
        }
        self.next -= dt;
        if self.next <= 0.0 && !self.busy() {
            let kinds = [(Blink::Plain, 0.7 - 0.4 * tired), (Blink::Twice, 0.16), (Blink::Lazy, 0.12 + 0.3 * tired), (Blink::Slow, 0.03 + 0.4 * tired)];
            let k = rng.pick(kinds.iter().map(|k| k.1)).unwrap_or(0);
            self.start(kinds[k].0, rng);
            self.rest(pace, rng);
        }
    }

    fn rest(&mut self, pace: f32, rng: &mut Rng) {
        // (mostly three seconds or four, now and then two or six)
        self.next = (2.0 + 4.0 * (0.62 * rng.unit() + 0.38 * rng.unit())) * pace;
    }

    fn shut(&self, eye: usize) -> f32 {
        self.out[eye]
    }

    fn course_of(&self, eye: usize) -> f32 {
        let t = self.t - self.late[eye];
        let [a, b, c] = self.course;
        smoothstep(0.0, a, t) * (1.0 - smoothstep(0.0, c, t - a - b)) * self.much[eye]
    }
}

// ------------------------------------------------------------------------------------ gaze

/// Something to look at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Spot {
    /// Where she goes, or `pose.look`.
    Ahead,
    Ground,
    Aside,
    Up,
    /// The mirrors: left, right, inside.
    Mirror(usize),
    Dash,
    /// Who gets in or talks with her.
    Person,
    /// Whoever looks at her: the camera.
    Viewer,
    /// Nowhere: where a mood has the eyes.
    Thought,
}

/// Where the eyes are and where they go next. Angles are degrees to the right and up, seen from
/// the way she faces.
#[derive(Debug, Clone)]
struct Gaze {
    spot: Spot,
    /// Where in or about the spot.
    off: Vec2,
    /// Where the last jump began, and how far it is (s).
    from: Vec2,
    t: f32,
    length: f32,
    hold: f32,
    at: Vec2,
    micro: Vec2,
    micro_to: Vec2,
    micro_t: f32,
    /// The head: where it is asked to go, when it sets out, and the way it does.
    head_to: Vec2,
    head_next: Option<(f32, Vec2)>,
    head: Vec2,
    head_v: Vec2,
    /// The eyes go over the top: seconds into it, how long it takes, and from which side.
    roll: Option<(f32, f32, f32)>,
}

/// How long the eyes rest on a thing, from-to (s).
fn dwell(spot: Spot) -> [f32; 2] {
    match spot {
        Spot::Ahead => [0.6, 3.0],
        Spot::Mirror(2) => [0.3, 0.6],
        Spot::Mirror(_) => [0.35, 0.85],
        Spot::Dash => [0.3, 0.7],
        Spot::Ground => [0.4, 1.6],
        Spot::Aside => [0.5, 2.2],
        Spot::Up => [0.4, 1.4],
        Spot::Person => [0.7, 2.6],
        Spot::Viewer => [0.8, 2.6],
        Spot::Thought => [0.5, 2.0],
    }
}

/// Where a point lies from the eyes.
fn angles(p: Vec3, eyes: Vec3) -> Vec2 {
    let d = p - eyes;
    Vec2::new(d.x.atan2(d.y), d.z.atan2(d.truncate().length())) * (180.0 / PI)
}

impl Gaze {
    /// Where a spot is.
    fn place(&self, spot: Spot, input: &CharacterInput, about: &About, turn: f32) -> Vec2 {
        let of = |p: Option<Vec3>, else_: Vec2| p.map(|p| angles(p, about.eyes)).unwrap_or(else_);
        let at = match spot {
            Spot::Ahead => of(input.pose.look, Vec2::new(0.0, if about.walking { -3.0 } else { 0.0 })) + Vec2::X * (turn * 1.7).clamp(-42.0, 42.0),
            Spot::Ground => Vec2::new(0.0, -24.0),
            Spot::Aside => Vec2::ZERO,
            Spot::Up => Vec2::new(0.0, 17.0),
            Spot::Mirror(0) => of(input.mirrors[0], Vec2::new(-48.0, 0.0)),
            Spot::Mirror(1) => of(input.mirrors[1], Vec2::new(50.0, 2.0)),
            Spot::Mirror(_) => of(input.mirrors[2], Vec2::new(24.0, 13.0)),
            Spot::Dash => Vec2::new(0.0, -28.0),
            Spot::Person => of(input.person, if input.bus == Bus::None { Vec2::ZERO } else { Vec2::new(52.0, -3.0) }),
            Spot::Viewer => of(input.viewer, Vec2::ZERO),
            Spot::Thought => Vec2::ZERO,
        };
        (at + self.off).clamp(Vec2::new(-92.0, -44.0), Vec2::new(92.0, 36.0))
    }

    /// To another spot, for so long.
    fn go(&mut self, spot: Spot, off: Vec2, hold: f32, input: &CharacterInput, about: &About, turn: f32, rng: &mut Rng) {
        (self.spot, self.off, self.hold) = (spot, off, hold);
        self.from = self.at;
        self.t = 0.0;
        let to = self.place(spot, input, about, turn);
        self.length = 0.045 + 0.0016 * (to - self.from).length().min(60.0);
        // the head joins in when it is far, or to stay
        let far = to - about.head;
        let share = match spot {
            Spot::Mirror(2) | Spot::Dash => 0.36,
            Spot::Mirror(_) | Spot::Aside => 0.6,
            Spot::Ground | Spot::Up => 0.45,
            // (out of the corner of her eye, mostly)
            Spot::Viewer | Spot::Person | Spot::Thought => 0.7,
            Spot::Ahead => 0.9,
        };
        self.head_next = if far.x.abs() > 13.0 || far.y.abs() > 11.0 {
            Some((rng.between([0.04, 0.12]), to * share))
        } else if hold > 1.1 {
            Some((rng.between([0.45, 0.9]), to * share))
        } else {
            None
        };
    }

    fn advance(&mut self, input: &CharacterInput, about: &About, turn: f32, calm: f32, rng: &mut Rng, dt: f32) {
        self.t += dt;
        self.hold -= dt;
        // --- the jump, and resting there (on something that moves they go along)
        let to = self.place(self.spot, input, about, turn);
        if self.t > self.length && (to - self.at).length() > 6.0 {
            // (it is somewhere else all of a sudden)
            (self.from, self.t) = (self.at, 0.0);
            self.length = 0.045 + 0.0016 * (to - self.at).length().min(60.0);
        }
        self.at = self.from.lerp(to, smoothstep(0.0, self.length, self.t));
        if let Some((t, length, side)) = &mut self.roll {
            *t += dt;
            let u = smoothstep(0.0, 1.0, *t / *length);
            let arc = about.head + Vec2::new(*side * 30.0 * (u * PI).cos(), 27.0 * (u * PI).sin() - 3.0);
            // (into it and out of it like into a jump)
            let on = smoothstep(0.0, 0.14, *t) * (1.0 - smoothstep(*length - 0.05, *length + 0.12, *t));
            self.at = self.at.lerp(arc, on);
            if *t > *length + 0.12 {
                self.roll = None;
            }
        }
        // --- and the small ones that eyes make when they rest
        self.micro_t -= dt;
        if self.micro_t <= 0.0 {
            self.micro_t = rng.between([0.18, 0.62]) * (0.8 + 0.4 * calm);
            let a = rng.unit() * TAU;
            self.micro_to = Vec2::new(a.cos(), 0.6 * a.sin()) * rng.between([1.0, 2.8]);
        }
        self.micro += (self.micro_to - self.micro) * ease_k(dt, 0.014);
        // --- the head after them
        if let Some((wait, to)) = &mut self.head_next {
            *wait -= dt;
            if *wait <= 0.0 {
                self.head_to = *to;
                self.head_next = None;
            }
        } else if self.spot == Spot::Ahead && self.t > 0.4 {
            // (into a bend)
            self.head_to.x += (to.x * 0.8 - self.head_to.x) * ease_k(dt, 0.35);
        } else if matches!(self.spot, Spot::Person | Spot::Viewer) && (to.x - about.head.x).abs() > 24.0 && self.t > 0.5 {
            self.head_next = Some((0.1, to * 0.75));
        }
        let most = if input.bus == Bus::None { 78.0 } else { 46.0 };
        // (not far down: the goggles would hide the face)
        let goal = self.head_to.clamp(Vec2::new(-most, -12.0), Vec2::new(most, 16.0));
        let w = 13.0 - 7.0 * calm;
        self.head_v += ((goal - self.head) * w * w - self.head_v * 2.0 * w) * dt;
        self.head += self.head_v * dt;
    }

    /// How far the eyes are out of the middle of the head, right and up (-1 … 1).
    fn out(&self, about: &About, micro: f32) -> Vec2 {
        let a = self.at - about.head;
        Vec2::new((a.x / 15.0).tanh(), (a.y / 13.0).tanh()) + self.micro * 0.05 * micro
    }
}

// ------------------------------------------------------------------------------------ speech

const VOWELS: [S; 5] = [Aa, Ee, Oh, Ih, Uu];
const CONSONANTS: [S; 4] = [Pp, Ff, Ss, Ee];
const LIPS: [S; 8] = [Aa, Ee, Ih, Oh, Uu, Pp, Ff, Ss];

/// The lips of somebody who says something: shut lips and open ones in turn, at the pace of
/// syllables, as wide as it is loud.
#[derive(Debug, Clone, Default)]
struct Talk {
    /// How much she is talking at all.
    on: f32,
    now: Option<S>,
    vowel: bool,
    left: f32,
    /// Of each of [`LIPS`].
    level: [f32; 8],
    jaw: f32,
    loud: f32,
    /// A stressed word goes with the brows.
    stress: f32,
}

impl Talk {
    fn advance(&mut self, talking: Option<f32>, rng: &mut Rng, dt: f32) {
        let loud = talking.filter(|v| v.is_finite()).unwrap_or(0.0).clamp(0.0, 1.0);
        self.on += (talking.is_some() as u8 as f32 - self.on) * ease_k(dt, 0.1);
        self.stress = approach(self.stress, 0.0, dt * 2.6);
        if self.on < 0.01 && talking.is_none() {
            *self = Talk::default();
            return;
        }
        self.left -= dt;
        if self.left <= 0.0 {
            self.vowel = !self.vowel;
            let r = rng.unit();
            (self.now, self.left) = if talking.is_none() || loud < 0.04 {
                (None, 0.08)
            } else if self.vowel {
                if loud > 0.45 && r < 0.3 {
                    self.stress = 1.0;
                }
                (Some(VOWELS[(r * 4.999) as usize]), rng.between([0.09, 0.2]))
            } else {
                (Some(CONSONANTS[(r * 3.999) as usize]), rng.between([0.05, 0.09]))
            };
        }
        self.loud += (loud - self.loud) * ease_k(dt, 0.05);
        let much = self.on * (0.45 + 0.55 * (self.loud * 1.8).min(1.0));
        for (level, s) in self.level.iter_mut().zip(LIPS) {
            let to = if self.now == Some(s) { much } else { 0.0 };
            *level += (to - *level) * ease_k(dt, 0.036);
        }
        let jaw = if self.now.is_some() && self.vowel { (self.loud * 0.75).min(0.5) } else { 0.04 };
        self.jaw += (jaw * self.on - self.jaw) * ease_k(dt, 0.045);
    }
}

// ------------------------------------------------------------------------------------ the display

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Eyes {
    Plain,
    Happy,
    Rings,
    Cross,
}

/// Other eyes in the place of the ordinary: the lids shut, the line they make becomes the other
/// picture, and the same way back.
#[derive(Debug, Clone, Copy)]
struct Swap {
    kind: Eyes,
    /// How far the other ones have grown.
    grown: f32,
    /// How far the lids are shut for it.
    gate: f32,
}

impl Swap {
    fn advance(&mut self, want: Eyes, shut: f32, snap: f32, dt: f32) {
        if want != self.kind {
            if self.grown > 0.0 {
                self.gate = 1.0;
                self.grown = approach(self.grown, 0.0, dt / snap);
            } else {
                self.gate = approach(self.gate, 1.0, dt / 0.055);
                if self.gate.max(shut) >= 0.97 {
                    self.gate = 1.0;
                    self.kind = want;
                }
            }
        } else if self.kind == Eyes::Plain {
            self.gate = approach(self.gate, 0.0, dt / 0.13);
        } else if self.grown < 1.0 {
            self.grown = approach(self.grown, 1.0, dt / snap);
        } else {
            self.gate = 0.0;
        }
    }
}

/// What goes by besides [`CharacterInput`].
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct About {
    /// A gesture under way whose clip leaves the face to us.
    pub gesture: Option<usize>,
    /// Where the head points (degrees, right and up of the way she faces).
    pub head: Vec2,
    /// Between the eyes, in the person's frame.
    pub eyes: Vec3,
    pub effort: f32,
    pub walking: bool,
    pub running: bool,
    /// Seconds nothing has happened.
    pub idle: f32,
}

/// The face of a gesture: its shapes with how much of each, and how far it has taken over.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Played<'a> {
    pub shapes: &'a [(S, f32)],
    pub weight: f32,
}

/// Something she will do in a moment: how long until then, and how much.
type Later = (f32, Mood, f32);

/// The life in her face, whatever the model.
pub(super) struct Living {
    rng: Rng,
    seed: u32,
    time: f64,
    due: f64,
    /// What the shapes are to be before [`fit`], and the last two steps of what is shown.
    raw: Weights,
    was: Weights,
    now: Weights,

    acts: Vec<Act>,
    /// The ground that would suit, and for how long it has.
    ground: (Mood, f32),
    /// Seconds until something passes over her face, and what has already.
    next: f32,
    later: Option<Later>,
    last: [Option<Mood>; 2],

    fright: f32,
    /// Whether this fright's eyes are crosses, once that is settled.
    crosses: Option<bool>,
    /// Seconds she is still sore about it.
    sore: f32,
    brake: f32,
    /// Seconds she will not be startled again.
    steady: f32,
    began: [bool; 3],
    gesture: Option<usize>,
    /// Seconds somebody has been looking at her, and at how many she does something about it.
    watched: f32,
    react: f32,
    turn: f32,
    pant: f32,
    /// Seconds of boredom until she thinks of something, and below nothing how long ago she has.
    bored: f32,

    lids: Lids,
    gaze: Gaze,
    talk: Talk,
    swap: [Swap; 2],
    teeth: f32,
}

impl Living {
    pub fn new(t: &Tuning, seed: u32) -> Living {
        let mut rng = Rng::new(seed ^ 0x0D20_FACE);
        let ground = Act { mood: Smirk, ground: true, t: 9.0, end: f32::MAX, rise: 0.5, fall: 0.5, late: [[0.0; 3]; 2], much: 1.0, mirrored: false, seed: seed ^ 0x51 };
        Living {
            seed: seed.wrapping_mul(0x9E37_79B9) ^ 0xFACE,
            // (at nought every noise is at its zero)
            time: 40.0 + 900.0 * rng.unit() as f64,
            due: 0.0,
            raw: [0.0; SHAPES],
            was: [0.0; SHAPES],
            now: [0.0; SHAPES],
            acts: vec![ground],
            ground: (Smirk, 0.0),
            next: t.mood_every[0] * (0.4 + rng.unit()),
            later: None,
            last: [None; 2],
            fright: 0.0,
            crosses: None,
            sore: 0.0,
            brake: 0.0,
            steady: 0.0,
            began: [false; 3],
            gesture: None,
            watched: 0.0,
            react: rng.between([1.0, 2.5]),
            turn: 0.0,
            pant: 0.0,
            bored: rng.between([45.0, 90.0]),
            lids: Lids { t: 9.0, course: [0.07, 0.03, 0.16], much: [1.0; 2], late: [0.0; 2], again: None, next: rng.between([0.6, 3.0]), since: 9.0, out: [0.0; 2] },
            gaze: Gaze {
                spot: Spot::Ahead,
                off: Vec2::ZERO,
                from: Vec2::ZERO,
                t: 1.0,
                length: 0.05,
                hold: rng.between([0.3, 1.2]),
                at: Vec2::ZERO,
                micro: Vec2::ZERO,
                micro_to: Vec2::ZERO,
                micro_t: 0.3,
                head_to: Vec2::ZERO,
                head_next: None,
                head: Vec2::ZERO,
                head_v: Vec2::ZERO,
                roll: None,
            },
            talk: Talk::default(),
            swap: [Swap { kind: Eyes::Plain, grown: 0.0, gate: 0.0 }; 2],
            teeth: 0.0,
            rng,
        }
    }

    /// Move on by `dt` seconds, in steps of [`TICK`].
    pub fn advance(&mut self, t: &Tuning, input: &CharacterInput, about: &About, clip: &Played, dt: f32) {
        self.due += dt as f64;
        while self.due >= TICK as f64 {
            self.due -= TICK as f64;
            self.was = self.now;
            self.tick(t, input, about, clip);
        }
    }

    /// The shapes as they are shown.
    pub fn shown(&self) -> Weights {
        let f = (self.due / TICK as f64) as f32;
        std::array::from_fn(|s| self.was[s] + (self.now[s] - self.was[s]) * f)
    }

    /// The moods on her face, the ground among them, and how far each has come.
    #[cfg(test)]
    pub fn moods(&self) -> impl Iterator<Item = (Mood, f32)> + '_ {
        self.acts.iter().map(|a| (a.mood, a.on(Part::Eyes)))
    }

    fn act(&mut self, t: &Tuning, mood: Mood, much: f32, ground: bool) {
        let rng = &mut self.rng;
        let look = &t.faces.looks[mood as usize];
        let stay = if look.stay[1] > 0.0 { look.stay } else { t.mood_length };
        // (never all of the face at once: the eyes know first, the mouth goes last)
        let pace = (look.rise / 0.2).clamp(0.35, 2.4);
        let come = [rng.between([0.0, 0.07]), rng.between([0.0, 0.05]), rng.between([0.05, 0.14])].map(|v| v * pace);
        let go = [rng.between([0.0, 0.2]), rng.between([0.0, 0.14]), rng.between([0.05, 0.3])];
        let act = Act {
            mood,
            ground,
            t: 0.0,
            end: if ground { f32::MAX } else { rng.between([stay[0], stay[1].max(stay[0])]) + look.rise },
            rise: look.rise,
            fall: look.fall,
            late: [come, go],
            much,
            // (her smirk goes up on her left, and most of the others with it)
            mirrored: rng.unit() < 0.3,
            seed: (rng.unit() * 16_777_215.0) as u32,
        };
        for a in self.acts.iter_mut().filter(|a| a.ground == ground) {
            a.leave();
        }
        self.acts.push(act);
    }

    /// Something passes over her face, with the eyes where they go with it.
    fn pass(&mut self, t: &Tuning, mood: Mood, much: f32, input: &CharacterInput, about: &About) {
        let much = much * self.rng.between([0.8, 1.08]);
        self.act(t, mood, much, false);
        let length = self.acts.last().map(|a| a.end).unwrap_or(1.0);
        self.last = [Some(mood), self.last[0]];
        self.later = None;
        self.next = self.rng.between(t.mood_every) + length;
        let driving = input.bus == Bus::Moving;
        let aside = if self.rng.unit() < 0.5 { -1.0 } else { 1.0 };
        let near = Vec2::new(self.rng.unit() - 0.5, self.rng.unit() - 0.5) * 3.0;
        let short = if driving { length.min(0.8) } else { length * 0.9 };
        let watched = self.watched > 0.3;
        let turn = self.turn;
        let mut go = |spot, off, hold| self.gaze.go(spot, off, hold, input, about, turn, &mut self.rng);
        match mood {
            EyeRoll => {
                go(Spot::Ahead, near, length + 0.2);
                self.gaze.head_next = None;
                self.gaze.roll = Some((0.0, length * 0.72, aside));
            }
            Think => go(Spot::Thought, about.head * 0.4 + Vec2::new(aside * 24.0, 17.0) + near, short),
            Wink | Cheek | Amused | Grin if watched => go(Spot::Viewer, near * 0.5, length),
            Annoyed | Doubt if !driving && self.sore <= 0.0 && !watched => go(Spot::Thought, Vec2::new(aside * 27.0, -7.0) + near, length * 0.6),
            Surprised | Worried => go(Spot::Ahead, near * 0.5, length),
            Yawn | Sigh if !driving => go(Spot::Thought, about.head * 0.6 + Vec2::new(aside * 6.0, if mood == Yawn { 8.0 } else { -16.0 }), length),
            _ => {}
        }
    }

    /// What suits the moment, as the book has it, and not again what there just was.
    fn choose(&mut self, t: &Tuning, moment: Moment, tired: f32) -> Mood {
        let list = &t.faces.when[moment as usize];
        let last = self.last;
        let weight = |k: usize| {
            let m = LOOKS[k].0;
            let more = if m == Yawn && !matches!(moment, Moment::Run | Moment::Talk | Moment::Watched) { 1.4 * tired } else { 0.0 };
            if last[0] == Some(m) { 0.0 } else if last[1] == Some(m) { 0.35 * (list[k] + more) } else { list[k] + more }
        };
        self.rng.pick((0..MOODS).map(weight)).map(|k| LOOKS[k].0).unwrap_or(Amused)
    }

    /// What she feels: the ground, and what passes over it.
    fn feel(&mut self, t: &Tuning, input: &CharacterInput, about: &About, busy: bool, tired: f32) {
        let dt = TICK;
        let talking = input.face.talking.is_some();
        let boarding = input.boarding || input.face.paying;
        // --- a fright: at once, and let go of slowly
        let was = self.fright;
        self.fright = input.shock.max(self.fright - dt * 0.45);
        let afraid = self.fright > AFRAID;
        if afraid && self.crosses.is_none() || input.shock >= t.cross_at && self.crosses == Some(false) && was < input.shock {
            self.crosses = Some(input.shock >= t.cross_at && self.rng.unit() < 0.75);
            self.later = None;
            self.acts.iter_mut().filter(|a| !a.ground).for_each(Act::leave);
            self.gaze.go(Spot::Ahead, Vec2::ZERO, 1.5, input, about, self.turn, &mut self.rng);
        }
        self.sore = if afraid { 14.0 + 12.0 * self.fright } else { (self.sore - dt).max(0.0) };
        if !afraid && self.crosses.take().is_some() {
            // coming round she blinks it away, and then it dawns on her
            self.lids.start(Blink::Twice, &mut self.rng);
            self.steady = 4.0;
            self.pass(t, Worried, 1.0, input, about);
            self.later = Some((self.rng.between([1.6, 2.4]), Annoyed, 1.1));
        }

        // --- the ground
        // (nobody is bored for ever: now and then she thinks of something)
        let mut bored = about.idle / t.bored_after;
        if bored > 1.0 {
            self.bored -= dt;
            if self.bored < -28.0 {
                self.bored = self.rng.between([45.0, 90.0]);
            }
            bored = if self.bored < 0.0 { 0.5 } else { bored };
        }
        let to = if afraid {
            if self.crosses == Some(true) { Dizzy } else { Shocked }
        } else if self.sore > 0.0 {
            Annoyed
        } else if about.running {
            Effort
        } else if bored > 1.0 {
            if tired > 0.5 { Sleepy } else { Bored }
        } else if boarding {
            Amused
        } else if input.bus == Bus::Moving {
            Focused
        } else {
            Smirk
        };
        self.ground = if self.ground.0 == to { (to, self.ground.1 + dt) } else { (to, 0.0) };
        let lies = self.acts.iter().rev().find(|a| a.ground).map(|a| a.mood);
        if lies != Some(to) && (afraid || self.ground.1 > 0.35) {
            self.act(t, to, 1.0, true);
            if matches!(to, Bored | Sleepy) {
                self.later = Some((1.2, Sigh, 1.0));
            }
        }
        let much = match to {
            // (it grows on her, and that too wears off)
            Bored | Sleepy => 0.55 + 0.45 * smoothstep(1.0, 2.2, bored),
            Annoyed => 0.25 + 0.5 * smoothstep(0.0, 14.0, self.sore),
            Amused => 0.6,
            _ => 1.0,
        };
        if let Some(a) = self.acts.iter_mut().rev().find(|a| a.ground && a.mood == to) {
            a.much += (much - a.much) * ease_k(dt, 1.2);
        }

        // --- what happens to her
        self.steady = (self.steady - dt).max(0.0);
        let brake = if input.bus == Bus::None { 0.0 } else { (-input.accel.y).max(0.0) };
        self.brake += (brake - self.brake) * ease_k(dt, 0.09);
        let begins = [about.running, boarding, bored > 1.0];
        let began = std::mem::replace(&mut self.began, begins);
        if busy || afraid {
            // (a gesture has a face of its own)
            self.acts.iter_mut().filter(|a| !a.ground).for_each(Act::leave);
            self.later = self.later.filter(|l| l.1 == Annoyed);
            self.gesture = about.gesture;
            return;
        }
        let startled = self.steady <= 0.0 && (self.brake > t.brake_at || (0.12..AFRAID).contains(&input.shock));
        let [sets_off, boards, _] = std::array::from_fn(|k| begins[k] && !began[k]);
        let stops = began[0] && !begins[0] && about.effort > 0.3;
        let wakes = began[2] && !begins[2] && self.steady <= 0.0;
        let gestures = about.gesture != self.gesture && about.gesture.is_some();
        // (the dice are only thrown when there is something to decide: the same at any frame rate)
        let any = startled || boards || sets_off || stops || wakes || gestures;
        let r = if any { self.rng.unit() } else { 1.0 };
        let soon = if any { self.rng.between([0.15, 0.5]) } else { 0.0 };
        if startled {
            self.steady = 5.0;
            self.pass(t, Surprised, (0.6 + 0.15 * (self.brake - t.brake_at).max(0.0)).min(1.0), input, about);
            // (and what she thinks of it)
            let then = if r < 0.5 { Annoyed } else if r < 0.75 { Sigh } else { Grin };
            self.later = Some((0.9 + soon, then, 0.95));
        } else if boards {
            // (some are welcome)
            self.acts.iter_mut().filter(|a| !a.ground).for_each(Act::leave);
            let who = if bored > 0.7 || r < 0.24 { EyeRoll } else if r < 0.72 { Smile } else if r < 0.9 { Happy } else { Wink };
            self.gaze.go(Spot::Person, Vec2::ZERO, 1.6, input, about, self.turn, &mut self.rng);
            self.later = Some((soon, who, 1.0));
        } else if sets_off {
            if r < 0.6 {
                self.later = Some((soon * 3.0, Grin, 1.0));
            }
        } else if stops {
            self.later = Some((soon, Sigh, 1.0));
        } else if wakes {
            // (at last something happens)
            self.pass(t, Curious, 0.9, input, about);
        } else if gestures && r < t.grin_chance {
            self.later = Some((soon, if r < 0.35 * t.grin_chance { Happy } else { Grin }, 1.0));
        }
        self.gesture = about.gesture;

        // --- somebody looks at her from close by
        let near = input.viewer.is_some_and(|v| {
            let a = angles(v, about.eyes);
            (v - about.eyes).length() < 3.4 && (a.x - about.head.x).abs() < 50.0 && a.y.abs() < 40.0
        });
        self.watched = if near { self.watched + dt } else { 0.0 };
        if !near {
            self.react = self.react.min(2.5).max(0.8);
        }

        // --- and what passes over her face of itself
        let free = !self.acts.iter().any(|a| !a.ground && a.end > a.t);
        if let Some((wait, mood, much)) = self.later {
            let wait = wait - dt;
            self.later = Some((wait, mood, much));
            if wait <= 0.0 && free {
                self.pass(t, mood, much, input, about);
            }
            return;
        }
        self.next -= dt;
        let moment = if about.running {
            Moment::Run
        } else if talking {
            Moment::Talk
        } else if boarding {
            Moment::Board
        } else if bored > 1.0 {
            Moment::Bored
        } else {
            match input.bus {
                Bus::Moving => Moment::Drive,
                Bus::Standing => Moment::Wait,
                Bus::None if about.walking => Moment::Walk,
                Bus::None => Moment::Stand,
            }
        };
        if free && self.watched > self.react && !about.running && !talking {
            self.react = self.watched + self.rng.between(if input.bus == Bus::Moving { [12.0, 30.0] } else { [5.0, 13.0] });
            let mood = self.choose(t, Moment::Watched, 0.0);
            self.pass(t, mood, 1.0, input, about);
        } else if free && self.next <= 0.0 {
            // (after a crash she is in no mood for jokes)
            let mood = if self.sore > 4.0 { [Annoyed, Doubt, Sigh, EyeRoll][(self.rng.unit() * 3.999) as usize] } else { self.choose(t, moment, tired) };
            self.pass(t, mood, 1.0, input, about);
        }
    }

    /// Where the eyes go next.
    fn glance(&mut self, input: &CharacterInput, about: &About, calm: f32) {
        let seen = input.viewer.map(|v| (angles(v, about.eyes), (v - about.eyes).length())).filter(|(a, d)| a.x.abs() < 75.0 && a.y.abs() < 40.0 && (0.3..14.0).contains(d));
        let viewer = if seen.is_none() { 0.0 } else if self.watched > 0.0 { 3.4 } else { 0.9 };
        let given = input.pose.look.is_some();
        let boarding = input.boarding || input.face.paying;
        let person = if input.face.talking.is_some() || boarding { 5.0 } else if input.person.is_some() { 1.5 } else { 0.0 };
        let turn = self.turn;
        let list: [(Spot, f32); 10] = match input.bus {
            _ if about.running => [(Spot::Ahead, 6.0), (Spot::Ground, 1.2), (Spot::Aside, 0.8), (Spot::Up, 0.0), (Spot::Mirror(0), 0.0), (Spot::Mirror(1), 0.0), (Spot::Mirror(2), 0.0), (Spot::Dash, 0.0), (Spot::Person, 0.0), (Spot::Viewer, viewer * 0.4)],
            Bus::Moving => [
                // (from anywhere else back to the road)
                (Spot::Ahead, if self.gaze.spot == Spot::Ahead { 3.4 } else { 90.0 }),
                (Spot::Ground, 0.0),
                (Spot::Aside, 0.35),
                (Spot::Up, 0.12),
                (Spot::Mirror(0), 1.0 + (-turn * 0.12).clamp(0.0, 2.0)),
                (Spot::Mirror(1), 1.1 + (turn * 0.12).clamp(0.0, 2.0)),
                (Spot::Mirror(2), 0.6),
                (Spot::Dash, 0.9),
                (Spot::Person, 0.0),
                (Spot::Viewer, viewer * 0.12),
            ],
            Bus::Standing => [(Spot::Ahead, 2.4), (Spot::Ground, 0.0), (Spot::Aside, 1.5), (Spot::Up, 0.4), (Spot::Mirror(0), 0.8), (Spot::Mirror(1), 1.3), (Spot::Mirror(2), 0.8), (Spot::Dash, 1.2), (Spot::Person, person), (Spot::Viewer, viewer)],
            Bus::None => [
                (Spot::Ahead, if given { 9.0 } else if about.walking { 4.5 } else { 2.8 }),
                (Spot::Ground, if about.walking { 1.6 } else { 1.2 }),
                (Spot::Aside, if about.walking { 1.6 } else { 2.8 }),
                (Spot::Up, 0.7),
                (Spot::Mirror(0), 0.0),
                (Spot::Mirror(1), 0.0),
                (Spot::Mirror(2), 0.0),
                (Spot::Dash, 0.0),
                (Spot::Person, person),
                (Spot::Viewer, viewer),
            ],
        };
        let at = self.gaze.spot;
        let rng = &mut self.rng;
        // (the same again only where there is much to see)
        let again = |s: Spot| if s != at || matches!(s, Spot::Ahead | Spot::Aside) { 1.0 } else { 0.25 };
        let spot = rng.pick(list.iter().map(|&(s, w)| w * again(s))).map(|k| list[k].0).unwrap_or(Spot::Ahead);
        let any = Vec2::new(rng.unit() * 2.0 - 1.0, rng.unit() * 2.0 - 1.0);
        let off = match spot {
            Spot::Ahead if input.bus == Bus::Moving => any * Vec2::new(6.0, 2.5),
            Spot::Ahead if given => any * Vec2::new(4.0, 3.0),
            Spot::Ahead => any * Vec2::new(12.0, 5.0),
            Spot::Ground => any * Vec2::new(24.0, 6.0),
            // (not too often to the same side)
            Spot::Aside => Vec2::new(any.x.signum() * rng.between(if about.walking { [16.0, 32.0] } else { [22.0, 58.0] }) * if self.gaze.at.x * any.x > 20.0 { -1.0 } else { 1.0 }, any.y * 8.0),
            Spot::Up => any * Vec2::new(26.0, 4.0),
            Spot::Dash => any * Vec2::new(11.0, 4.0),
            Spot::Viewer | Spot::Person => any * Vec2::new(1.6, 1.8),
            _ => any * 2.5,
        };
        let [lo, hi] = dwell(spot);
        let u = rng.unit();
        let hold = ((lo + (hi - lo) * u * (0.4 + 0.6 * u)) * (1.0 + 0.5 * calm)).clamp(0.3, 3.0);
        let before = self.gaze.at;
        self.gaze.go(spot, off, hold, input, about, turn, &mut self.rng);
        // most of the far ones go with a blink
        let far = (self.gaze.place(spot, input, about, turn) - before).length();
        if far > 20.0 && self.lids.since > 1.1 && self.rng.unit() < 0.68 {
            self.lids.start(if calm > 0.5 && self.rng.unit() < 0.4 { Blink::Slow } else { Blink::Plain }, &mut self.rng);
            self.lids.rest(1.15, &mut self.rng);
        }
        // and looking back at who looks at her is worth a smirk
        if spot == Spot::Viewer && self.later.is_none() && self.next > 1.0 && self.sore <= 0.0 && self.rng.unit() < 0.45 && self.last[0] != Some(Amused) {
            self.later = Some((self.rng.between([0.2, 0.5]), Amused, 0.8));
        }
    }

    fn tick(&mut self, t: &Tuning, input: &CharacterInput, about: &About, clip: &Played) {
        let dt = TICK;
        self.time += dt as f64;
        let hour = if input.face.hour.is_finite() { input.face.hour.rem_euclid(24.0) } else { 12.0 };
        let tired = smoothstep(21.5, 23.5, hour).max(1.0 - smoothstep(4.5, 6.5, hour));
        let talking = input.face.talking.is_some();
        self.turn += (input.bus_turn - self.turn) * ease_k(dt, 0.25);
        for a in &mut self.acts {
            a.t += dt;
        }
        self.acts.retain(|a| !a.over());
        self.feel(t, input, about, clip.weight > 0.02, tired);

        // --- the moods on the shapes; under what passes the ground gives way
        let mut w = [0.0; SHAPES];
        let over = [Part::Brows, Part::Eyes, Part::Mouth].map(|p| self.acts.iter().filter(|a| !a.ground).map(|a| a.on(p)).fold(0.0, f32::max));
        let speaks = 1.0 - 0.5 * self.talk.on;
        for a in &self.acts {
            for &(s, v) in &t.faces.looks[a.mood as usize].shapes {
                let s = if a.mirrored { s.mirrored() } else { s };
                let p = s.part();
                let on = a.on(p) * if a.ground { 1.0 - 0.85 * over[p as usize] } else { 1.0 };
                w[s as usize] += if s.whole() {
                    v * on
                } else {
                    // (what she holds is never held quite still)
                    let drift = 1.0 + 0.2 * noise(a.seed ^ (s as u32) << 8, self.time * 0.55);
                    v * on * a.much * a.course(p) * drift * t.expressive * if p == Part::Mouth { speaks } else { 1.0 }
                };
            }
        }
        let calm = self.acts.iter().filter(|a| matches!(a.mood, Bored | Sleepy)).map(|a| a.on(Part::Eyes) * a.much).fold(0.0, f32::max);

        // --- out of breath, blinded, and speaking
        self.pant = (self.pant + dt * TAU * (0.9 + 1.0 * about.effort)) % (TAU * 64.0);
        let mut add = |s: S, v: f32| w[s as usize] += v;
        add(Jaw, about.effort * (0.1 + 0.09 * self.pant.sin()));
        add(BrowInner, 0.14 * about.effort);
        let glare = if input.face.glare.is_finite() { input.face.glare.clamp(0.0, 1.0) } else { 0.0 };
        for s in [SquintL, SquintR] {
            add(s, 0.5 * glare);
        }
        for s in [BrowDownL, BrowDownR] {
            add(s, 0.28 * glare);
        }
        self.talk.advance(input.face.talking, &mut self.rng, dt);
        for (s, v) in LIPS.into_iter().zip(self.talk.level) {
            add(s, v);
        }
        add(Jaw, self.talk.jaw);
        for s in [BrowOuterL, BrowOuterR] {
            add(s, 0.42 * smoothstep(0.0, 0.8, self.talk.stress) * self.talk.on);
        }

        // --- the small movements of a face at rest
        let (seed, time) = (self.seed, self.time);
        let n = |k: u32, rate: f64| 0.72 * noise(seed ^ k.wrapping_mul(0x1F35), time * rate) + 0.28 * noise(seed ^ k.wrapping_mul(0x77B1), time * rate * 2.7);
        let both = n(1, 0.41);
        for (k, (up, down, much, rate)) in [(BrowOuterL, BrowDownL, 0.3, 0.57), (BrowOuterR, BrowDownR, 0.3, 0.63), (WideL, SquintL, 0.21, 0.49), (WideR, SquintR, 0.21, 0.53), (SmileL, PressL, 0.31, 0.47), (SmileR, PressR, 0.26, 0.37), (Funnel, Pucker, 0.1, 0.31)].into_iter().enumerate() {
            let v = t.micro * much * (0.75 * n(2 + k as u32, rate) + 0.35 * both);
            add(if v > 0.0 { up } else { down }, v.abs());
        }

        // --- the eyes, with the lids and brows that go with them
        let pace = (1.0 + 0.2 * calm) * if input.bus == Bus::Moving { 1.15 } else { 1.0 } * if talking { 0.75 } else { 1.0 };
        self.lids.advance(calm.max(0.7 * tired), pace, &mut self.rng, dt);
        self.gaze.advance(input, about, self.turn, calm, &mut self.rng, dt);
        if self.gaze.hold <= 0.0 && self.fright <= AFRAID {
            self.glance(input, about, calm);
        }
        let eyes = self.gaze.out(about, t.micro);
        for s in [BrowOuterL, BrowOuterR] {
            add(s, 0.2 * eyes.y.max(0.0));
        }
        let droop = 0.12 * tired * (1.0 - about.effort) + 0.1 * (-eyes.y).max(0.0);
        let mut shut = [0.0; 2];
        for (e, s) in [BlinkL, BlinkR].into_iter().enumerate() {
            shut[e] = self.lids.shut(e);
            // (heavy lids sink and are caught again)
            let sinks = 0.09 * calm.max(tired) * n(24 + e as u32, 0.43);
            let lid = (w[s as usize] + droop + sinks).clamp(0.0, 1.0);
            w[s as usize] = lid + (1.0 - lid) * shut[e];
        }
        for (s, v) in [(OutR, eyes.x), (InL, eyes.x), (OutL, -eyes.x), (InR, -eyes.x), (UpL, eyes.y), (UpR, eyes.y), (DownL, -eyes.y), (DownR, -eyes.y)] {
            w[s as usize] = v.max(0.0);
        }

        // --- a gesture's own face
        self.played(clip, &mut w);

        // --- nothing jumps
        for s in ALL {
            let k = s as usize;
            let to = w[k].clamp(0.0, 1.0);
            self.raw[k] = if s.whole() { to } else { approach(self.raw[k], to, s.rate() * dt) };
        }

        // --- other eyes, and the grin
        let on = |s: S| self.raw[s as usize] > 0.5;
        for (e, happy) in [HappyL, HappyR].into_iter().enumerate() {
            let want = if on(Cross) { Eyes::Cross } else if on(Rings) { Eyes::Rings } else if on(happy) { Eyes::Happy } else { Eyes::Plain };
            // (crosses and rings are both eyes')
            self.swap[e].advance(want, self.raw[BlinkL as usize + e], t.snap, dt);
        }
        let grins = on(Teeth) && !talking;
        self.teeth = approach(self.teeth, grins as u8 as f32, dt / (1.4 * t.snap));
        // (rings and crosses tremble)
        let size = [(20, 2.6, 0.08), (21, 1.5, 0.05), (22, 0.9, 0.05)].map(|(k, rate, much)| 1.0 - much + much * n(k, rate) * t.micro.min(1.0));
        self.now = fit(&self.raw, &self.swap, shut, self.teeth, size);
    }

    /// The face of a gesture over hers: what it names it has, what would go against that gives
    /// way, and the rest lives on.
    fn played(&self, clip: &Played, w: &mut Weights) {
        let on = clip.weight.clamp(0.0, 1.0);
        if clip.shapes.is_empty() || on <= 0.0 {
            return;
        }
        let looks = |s: S| (UpL as usize..=OutR as usize).contains(&(s as usize));
        let any = |f: &dyn Fn(S) -> bool| clip.shapes.iter().any(|(s, _)| f(*s));
        let (eyes, mouth, gaze) = (any(&|s| s.part() == Part::Eyes && !looks(s)), any(&|s| s.part() == Part::Mouth), any(&looks));
        for s in ALL {
            let less = match s {
                Aa | Ee | Ih | Oh | Uu | Pp | Ff | Ss | Jaw if self.talk.on > 0.0 => 0.0,
                _ if s.whole() => 1.0,
                _ if looks(s) => gaze as u8 as f32,
                BlinkL | BlinkR => 0.0,
                _ if s.part() == Part::Mouth => 0.5 * mouth as u8 as f32,
                _ => 0.35 * eyes as u8 as f32,
            };
            if !clip.shapes.iter().any(|(n, _)| *n == s) {
                w[s as usize] *= 1.0 - less * on;
            }
        }
        for &(s, v) in clip.shapes {
            w[s as usize] = w[s as usize].min(1.0) * (1.0 - on) + v;
        }
        if gaze {
            let m = self.gaze.micro * 0.03 * on;
            for (s, v) in [(OutR, m.x), (InL, m.x), (OutL, -m.x), (InR, -m.x), (UpL, m.y), (UpR, m.y), (DownL, -m.y), (DownR, -m.y)] {
                w[s as usize] += v.max(0.0);
            }
        }
    }

    /// Where the head is to go, before the body's own way of turning it.
    pub fn head_goal(&self) -> Vec2 {
        self.gaze.head
    }

    /// How far a blink has shut each eye.
    #[cfg(test)]
    pub fn blink(&self) -> [f32; 2] {
        [0, 1].map(|e| self.lids.shut(e))
    }

    /// The head's tilt (the right side down) and nod up that go with the moods (degrees).
    pub fn head(&self, t: &Tuning) -> Vec2 {
        let of = |a: &Act| {
            let h = t.faces.looks[a.mood as usize].head * a.much * a.on(Part::Brows) * if matches!(a.mood, Yawn | Sigh) { a.course(Part::Brows) } else { 1.0 };
            Vec2::new(if a.mirrored { h.x } else { -h.x }, h.y)
        };
        self.acts.iter().map(of).sum()
    }

    /// How much of a start it gave her (0 … 1).
    pub fn fright(&self) -> f32 {
        let start = self.acts.iter().filter(|a| a.mood == Surprised && !a.ground).map(|a| 0.4 * a.much * a.on(Part::Eyes)).fold(0.0, f32::max);
        if self.fright > AFRAID { self.fright } else { start }
    }
}

/// The fright from which on she is out of her mind with it.
const AFRAID: f32 = 0.35;

/// How far a shape opens the mouth, and how far it draws the corners in, against the shut one (as
/// `character/blender/parts_head.py` makes them; metres, and share of the width).
pub(super) const OPENS: [(S, f32); 10] = [(Jaw, 0.034), (Aa, 0.025), (Ee, 0.0125), (Ih, 0.0085), (Oh, 0.021), (Uu, 0.01), (Ff, 0.0045), (Ss, 0.0055), (Pucker, 0.005), (Funnel, 0.013)];
pub(super) const DRAWS: [(S, f32); 8] = [(Pucker, 0.66), (Funnel, 0.54), (Oh, 0.44), (Uu, 0.58), (Pp, 0.2), (Ff, 0.14), (Jaw, 0.08), (Aa, 0.06)];
/// The most of both together: a mouth no wider open than the jaw goes, and never turned inside out.
pub(super) const OPEN: f32 = 0.0345;
pub(super) const DRAWN: f32 = 0.7;
/// How much less of it a mouth wide open bears: it would be a slit on end.
pub(super) const SLIT: f32 = 0.44;
/// Pairs that pull the same place both ways.
pub(super) const AGAINST: [(S, S); 6] = [(SmileL, FrownL), (SmileR, FrownR), (WideL, SquintL), (WideR, SquintR), (UpL, DownL), (UpR, DownR)];

/// The shapes as the mesh can wear them together. `blink`: the blink alone, without lids that
/// hang; `size`: how large each other eye and the grin are, once they are there.
fn fit(raw: &Weights, swap: &[Swap; 2], blink: [f32; 2], teeth: f32, size: [f32; 3]) -> Weights {
    let mut w = *raw;
    for (a, b) in AGAINST {
        let both = w[a as usize].min(w[b as usize]);
        w[a as usize] -= both;
        w[b as usize] -= both;
    }
    let at = |w: &Weights, s: S| w[s as usize];
    w[BrowInner as usize] *= 1.0 - 0.8 * at(&w, BrowDownL).max(at(&w, BrowDownR));

    // --- the mouth
    let grin = smoothstep(0.0, 1.0, teeth);
    let open: f32 = OPENS.iter().map(|&(s, v)| at(&w, s) * v).sum();
    if open > OPEN {
        OPENS.iter().for_each(|&(s, _)| w[s as usize] *= OPEN / open);
    }
    let drawn: f32 = DRAWS.iter().map(|&(s, v)| at(&w, s) * v).sum();
    let most = DRAWN - SLIT * (open / OPEN).min(1.0);
    if drawn > most {
        DRAWS.iter().for_each(|&(s, _)| w[s as usize] *= most / drawn);
    }
    for s in [PressL, PressR] {
        w[s as usize] *= 1.0 - (open / OPEN).min(1.0);
    }
    for k in SmileL as usize..=Ss as usize {
        w[k] *= 1.0 - grin;
    }
    w[Teeth as usize] = grin * size[2];

    // --- the eyes, one at a time
    let inner = w[BrowInner as usize];
    let mut other = [0.0f32; 2];
    for e in 0..2 {
        let i = |s: S| s as usize + e;
        let x = &swap[e];
        // (rings and crosses blink like eyes do; ^ is shut already)
        let grown = smoothstep(0.0, 1.0, x.grown).min(if x.kind == Eyes::Happy { 1.0 } else { 1.0 - blink[e] });
        other[e] = grown;
        let down = w[i(BrowDownL)];
        // a slanted lid does not shut quite level
        let b = w[i(BlinkL)].max(x.gate) * (1.0 - 0.15 * down.max(inner) * (1.0 - x.gate));
        w[i(WideL)] *= 1.0 - b;
        w[i(UpL)] *= 1.0 - 0.6 * b;
        // what is left between the lids, at the nose, for all that lowers the upper one
        let room = 0.079 - 0.071 * b - 0.006 * w[i(UpL)] - 0.0015;
        w[i(DownL)] *= (room / 0.03).min(1.0);
        let room = room - 0.012 * w[i(DownL)];
        w[i(BrowDownL)] = down.min((room / 0.0293).max(0.0));
        let room = room - 0.0293 * w[i(BrowDownL)];
        // (and at the outer end, that the worried brow lowers)
        let outer = 0.068 - 0.06 * b - 0.012 * w[i(DownL)] - 0.006 * w[i(UpL)] - 0.0015;
        w[BrowInner as usize] = w[BrowInner as usize].min(outer / 0.022).max(0.0);
        let room = room.min(outer - 0.022 * w[BrowInner as usize]);
        w[i(SquintL)] = w[i(SquintL)].min((room / 0.034).max(0.0));
        w[i(BlinkL)] = b;
        for s in [BlinkL, SquintL, WideL, UpL, DownL, InL, OutL, BrowDownL, BrowOuterL] {
            w[i(s)] *= 1.0 - grown;
        }
        w[i(HappyL)] = if x.kind == Eyes::Happy { grown * size[e] } else { 0.0 };
    }
    let shut = w[BlinkL as usize].max(w[BlinkR as usize]);
    let of = |k: Eyes| if swap.iter().all(|x| x.kind == k) { other[0].min(other[1]) * size[0] } else { 0.0 };
    w[Cross as usize] = of(Eyes::Cross);
    w[Rings as usize] = of(Eyes::Rings);
    // (one shape for both brows)
    w[BrowInner as usize] *= (1.0 - other[0].max(other[1])) * (1.0 - 0.6 * shut);
    w.map(|v| v.clamp(0.0, 1.0))
}

/// [`Living`] on the shapes of a model.
pub(super) struct Display {
    living: Living,
    clip: Vec<(S, f32)>,
    weights: Vec<f32>,
    head: Vec2,
}

impl Display {
    pub fn new(ch: &Character, seed: u32) -> Display {
        Display { living: Living::new(&ch.tuning, seed), clip: Vec::new(), weights: vec![0.0; ch.shapes.0.len()], head: Vec2::ZERO }
    }

    /// Per shape of the model, 0 … 1.
    pub fn weights(&self) -> &[f32] {
        &self.weights
    }

    /// See [`Living::head`].
    pub fn head(&self) -> Vec2 {
        self.head
    }

    pub fn fright(&self) -> f32 {
        self.living.fright()
    }

    /// What passes over her face, or what lies under it.
    pub fn feels(&self) -> String {
        let acts = &self.living.acts;
        let passes = acts.iter().rev().find(|a| !a.ground && a.on(Part::Eyes) > 0.3);
        passes.or(acts.iter().rev().find(|a| a.ground)).map(|a| LOOKS[a.mood as usize].1.to_string()).unwrap_or_default()
    }

    /// The head goes after the eyes: what the pose is to look at in the place of what `input`
    /// says, which the eyes already know.
    pub fn lead<'a>(&self, input: &CharacterInput<'a>, rig: &Rig, pose: &mut Pose) -> CharacterInput<'a> {
        let to = self.living.head_goal();
        (pose.glance, pose.glance_t) = (to, 1.0);
        let mut out = *input;
        out.pose.look = input.pose.look.map(|_| {
            let (yaw, pitch) = (to.x.to_radians(), to.y.to_radians());
            rig.neck + Vec3::Z * 0.08 + Vec3::new(yaw.sin() * pitch.cos(), yaw.cos() * pitch.cos(), pitch.sin()) * 20.0
        });
        out
    }

    pub fn advance(&mut self, ch: &Character, input: &CharacterInput, clip: &Sample, about: &About, dt: f32) {
        self.clip.clear();
        self.clip.extend(clip.face().filter_map(|(n, v)| Some((S::named(n)?, v))));
        let played = Played { shapes: &self.clip, weight: if clip.has_face() { clip.weight } else { 0.0 } };
        self.living.advance(&ch.tuning, input, about, &played, dt);
        self.head = self.living.head(&ch.tuning);
        let shown = self.living.shown();
        for (w, s) in self.weights.iter_mut().zip(&ch.shapes.0) {
            *w = s.map(|s| shown[s as usize]).unwrap_or(0.0);
        }
    }
}
