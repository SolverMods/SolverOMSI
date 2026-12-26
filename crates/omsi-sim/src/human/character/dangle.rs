//! What hangs on her and swings by itself: the locks of her hair, the cape's columns, the
//! laces, the zip's pull. Each is a chain (see `chain`) that goes back to the way it hangs at
//! rest; the cape's columns also hold on to their neighbours, as one cloth does.

use super::chain::{Around, Capsule, Chain, Links, Mover};
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Hair,
    Cape,
    Lace,
}

/// One chain of the model.
#[derive(Debug, Clone)]
pub(super) struct Hanging {
    pub kind: Kind,
    links: Links,
    /// How far each piece's end is at rest from that of the next column of the cape.
    beside: Option<(usize, Vec<f32>)>,
}

/// The first of the tail's pieces among the capsules here, and how many there are: only what
/// passes under the cape.
const TAIL: usize = 10;
const TAIL_PIECES: usize = 7;

/// The body and the beginning of the tail.
fn obstacles(ch: &Character, joints: &[Xf]) -> Vec<Capsule> {
    with_tail(
        solve::capsules(ch, joints),
        &ch.body.tail,
        ch.tuning.tail.radius,
        |k| joints[k].p,
    )
}

fn with_tail(
    mut c: Vec<Capsule>,
    tail: &[usize],
    r: f32,
    at: impl Fn(usize) -> Vec3,
) -> Vec<Capsule> {
    c.extend(tail.windows(2).take(TAIL_PIECES).map(|w| Capsule {
        a: at(w[0]),
        b: at(w[1]),
        ra: r,
        rb: r,
    }));
    c
}

/// The chains among the joints, by name.
pub(super) fn find_chains(joints: &[CharJoint], t: &Tuning) -> Vec<Hanging> {
    let family = |n: &str| {
        ["Hair", "Bang", "Cape", "Lace", "Zip"]
            .into_iter()
            .find(|f| n.starts_with(f))
    };
    let mut out: Vec<Hanging> = Vec::new();
    for (k, j) in joints.iter().enumerate() {
        let Some(f) = family(&j.name) else { continue };
        if j.parent.is_none_or(|p| family(&joints[p].name) == Some(f)) {
            continue;
        }
        let mut list = vec![k];
        while let Some(next) = joints.iter().position(|c| c.parent == list.last().copied()) {
            list.push(next);
        }
        let (kind, spring, radius) = match f {
            "Hair" => (Kind::Hair, t.hair, 0.018),
            "Bang" => (Kind::Hair, t.bangs, 0.012),
            "Cape" => (Kind::Cape, t.cape, 0.02),
            _ => (Kind::Lace, t.lace, 0.006),
        };
        if let Some(links) = Links::new(joints, list, spring, |_| radius) {
            out.push(Hanging {
                kind,
                links,
                beside: None,
            });
        }
    }
    // the cape's columns from side to side
    let mut columns: Vec<usize> = (0..out.len())
        .filter(|&i| out[i].kind == Kind::Cape)
        .collect();
    let first = |i: usize| joints[out[i].links.joints[0]].rest.x;
    columns.sort_by(|a, b| first(*a).total_cmp(&first(*b)));
    let ends =
        |i: usize| -> Vec<Vec3> { out[i].links.joints.iter().map(|&k| joints[k].end).collect() };
    let beside: Vec<(usize, usize, Vec<f32>)> = columns
        .windows(2)
        .map(|w| {
            (
                w[0],
                w[1],
                ends(w[0])
                    .iter()
                    .zip(ends(w[1]))
                    .map(|(a, b)| (*a - b).length())
                    .collect(),
            )
        })
        .collect();
    for (a, b, d) in beside {
        out[a].beside = Some((b, d));
    }
    out
}

/// A panel of a skirt hangs on a thigh and stands off it; behind, on a seat, that is down through
/// the cushion. There it lies along the thigh instead, drawn up by the character's `tuck`: the way
/// it points then, seen from the thigh.
fn tucked(ch: &Character, l: &Links) -> Option<Vec3> {
    let b = &ch.body;
    let side = (0..2).find(|&s| b.thigh[s] == l.anchor)?;
    let rest = |k: usize| ch.joints[k].rest;
    let along = (rest(b.shin[side]) - rest(l.anchor)).normalize_or(Vec3::NEG_Z);
    let off = rest(*l.joints.first()?) - rest(l.anchor);
    let off = (off - along * off.dot(along)).normalize_or_zero();
    let behind = smoothstep(0.3, 0.8, -off.y);
    let [back, sides] = ch.tuning.tuck;
    let up = (back * behind).max(sides * smoothstep(-0.6, -0.2, -off.y));
    (behind > 0.0 || up > 0.0).then(|| {
        Quat::from_rotation_x(up.to_radians()) * l.dirs[0].lerp(along, behind).normalize_or(along)
    })
}

pub(super) struct Dangle {
    chains: Vec<Chain>,
    links: Vec<Links>,
    /// Where a skirt's panel points on a seat (see [`tucked`]).
    tucked: Vec<Option<Vec3>>,
    time: f32,
}

impl Dangle {
    pub fn new(ch: &Character) -> Dangle {
        use solve::*;
        let rest = tail::at_rest(ch);
        let body = obstacles(ch, &rest);
        let links: Vec<Links> = ch
            .chains
            .iter()
            .map(|h| {
                let mut l = h.links.clone();
                let hits = match h.kind {
                    Kind::Hair => vec![SKULL, CHEST],
                    Kind::Cape => [HIPS, WAIST, CHEST, THIGHS[0], THIGHS[1], SHINS[0], SHINS[1]]
                        .into_iter()
                        .chain(TAIL..body.len())
                        .collect(),
                    Kind::Lace => vec![HIPS, THIGHS[1]],
                };
                l.collide(hits, &body, &ch.joints);
                l
            })
            .collect();
        Dangle {
            chains: vec![Chain::default(); ch.chains.len()],
            tucked: links.iter().map(|l| tucked(ch, l)).collect(),
            links,
            time: 0.0,
        }
    }

    pub fn advance(
        &mut self,
        ch: &Character,
        input: &CharacterInput,
        mover: &Mover,
        was: &[Xf],
        joints: &mut [Xf],
        fold: f32,
    ) {
        if input.detail == Detail::Far || self.links.is_empty() {
            self.chains.iter_mut().for_each(|c| *c = Chain::default());
            return;
        }
        let now = obstacles(ch, joints);
        let mut old: Vec<Capsule> = obstacles(ch, was)
            .iter()
            .map(|c| c.carried(&mover.carry))
            .collect();
        let hangs = |i: usize| ch.chains[i].kind != Kind::Cape || fold < 1.0;
        let mut before: Vec<Xf> = self
            .links
            .iter()
            .map(|l| mover.carry.then(&was[l.anchor]))
            .collect();
        for (i, c) in self.chains.iter_mut().enumerate() {
            if !hangs(i) {
                // (folded away it goes with her as it hung last)
                c.hold();
            } else if c.held() {
                let dirs = c.shape();
                c.start(&self.links[i], joints[self.links[i].anchor], &dirs);
            } else if !c.started() || mover.first() {
                c.start(
                    &self.links[i],
                    joints[self.links[i].anchor],
                    &self.links[i].dirs,
                );
            } else {
                c.carry(&mover.carry);
                if let Some(leap) = mover.leap(&before[i], &joints[self.links[i].anchor]) {
                    before[i] = leap.then(&before[i]);
                    if chain::far(&leap) {
                        c.start(&self.links[i], before[i], &self.links[i].dirs);
                        old.clone_from(&now);
                    } else {
                        c.carry(&leap);
                    }
                }
            }
        }
        let mut around = now.clone();
        let on_seat: Vec<Option<Vec<Vec3>>> = self
            .links
            .iter()
            .zip(&self.tucked)
            .map(|(l, to)| {
                let mut dirs = to.filter(|_| fold > 0.0).map(|_| l.dirs.clone())?;
                dirs[0] = dirs[0].lerp((*to)?, fold).normalize_or(dirs[0]);
                Some(dirs)
            })
            .collect();
        // (at a distance nobody sees a lock of hair go through a collar)
        let solid = input.detail == Detail::Near;
        for &f in &mover.steps {
            self.time = (self.time + chain::STEP) % 4096.0;
            for ((a, o), n) in around.iter_mut().zip(&old).zip(&now) {
                *a = o.towards(n, f);
            }
            for i in 0..self.chains.len() {
                if !self.chains[i].started() || self.chains[i].held() {
                    continue;
                }
                let l = &self.links[i];
                let anchor = before[i].towards(&joints[l.anchor], f);
                // the air is never quite still, and a cape catches it
                let gust = if ch.chains[i].kind == Kind::Cape {
                    let blow = 0.5 + 0.9 * input.pose.velocity.length().min(5.0) as f32;
                    Vec3::new(
                        noise(77, self.time as f64 * 1.7),
                        noise(78, self.time as f64 * 1.3),
                        0.4 * noise(79, self.time as f64 * 2.1),
                    ) * blow
                } else {
                    Vec3::ZERO
                };
                // (a skirt she sits on is under the thigh, not beside it)
                let under = fold > 0.0 && ch.tuning.tuck[0] > 0.0 && on_seat[i].is_some();
                let capsules: &[Capsule] = if under {
                    &[]
                } else if solid || ch.chains[i].kind == Kind::Cape {
                    &around
                } else {
                    &[]
                };
                let a = Around {
                    anchor,
                    capsules,
                    floor: [-9.0; 2],
                    pull: gust - input.accel,
                    push: &[],
                };
                self.chains[i].step(l, &a, on_seat[i].as_ref().unwrap_or(&l.dirs));
            }
            self.hold_together(ch);
        }
        for (c, l) in self.chains.iter().zip(&self.links) {
            if c.started() {
                c.place(l, joints, mover.on());
            }
        }
    }

    /// The columns of the cape no further apart, nor closer, than its cloth lets them.
    fn hold_together(&mut self, ch: &Character) {
        for (i, h) in ch.chains.iter().enumerate() {
            let Some((other, gaps)) = &h.beside else {
                continue;
            };
            for (k, gap) in gaps.iter().enumerate() {
                let (Some(a), Some(b)) = (
                    self.chains[i].x.get(k + 1).copied(),
                    self.chains[*other].x.get(k + 1).copied(),
                ) else {
                    continue;
                };
                let d = b - a;
                let len = d.length();
                let to = len.clamp(gap * 0.6, gap * 1.15);
                if len > 1e-4 && (to - len).abs() > 1e-5 {
                    let by = d * ((len - to) / len * 0.35);
                    self.chains[i].nudge(k, by);
                    self.chains[*other].nudge(k, -by);
                }
            }
        }
        for (i, h) in ch.chains.iter().enumerate() {
            if h.kind == Kind::Cape {
                self.chains[i].tighten(&self.links[i]);
            }
        }
    }
}
