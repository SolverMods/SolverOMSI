//! The body over the full skeleton: what [`Pose`] says of the pelvis, the trunk, the head, the
//! planted feet and the held wheel, carried out by all the joints there are.
//!
//! The trunk's bend is shared by the lower spine and the chest, the head's turn by neck and
//! head, the shoulder girdle goes with a raised arm. The legs are solved again from wherever a
//! gesture has moved the pelvis to the tips where they were planted, so nothing slides. The arms
//! are her own: the cuffs of her forearms are far wider than anybody's wrists, so they hang
//! further out, keep off the hips by themselves, and stand in ways that suit them.

use super::clips::Sample;
use super::gait::{Carriage, turned};
use super::hands::Hold;
use super::life::{Moves, Osc};
use super::rest::{Lap, Rest};
use super::*;

/// The parts of the body that are in the way of tail, hair, cape and arms ([`capsules`]).
pub(super) const HIPS: usize = 0;
pub(super) const WAIST: usize = 1;
pub(super) const CHEST: usize = 2;
pub(super) const THIGHS: [usize; 2] = [3, 4];
pub(super) const SHINS: [usize; 2] = [5, 6];
pub(super) const SKULL: usize = 7;
/// After the two forearms: what is tied at a hip, if anything is.
pub(super) const BOW: usize = 10;

/// The body as lines with a thickness, by the indices above.
pub(super) fn capsules(ch: &Character, joints: &[Xf]) -> Vec<chain::Capsule> {
    let (b, t) = (&ch.body, &ch.tuning);
    let on = |k: usize, v: Vec3| joints[k].point(v);
    let line = |a: Vec3, b: Vec3, ra: f32, rb: f32| chain::Capsule { a, b, ra, rb };
    let wide = (t.hips[0] - t.hips[1]).max(0.001);
    let up = |v: f32| Vec3::Z * v;
    let mut out = vec![
        line(
            on(b.hips, Vec3::new(-wide, 0.0, 0.005)),
            on(b.hips, Vec3::new(wide, 0.0, 0.005)),
            t.hips[1],
            t.hips[1],
        ),
        line(
            on(b.spine, up(0.03)),
            on(b.chest, up(0.03)),
            t.waist_radius,
            t.waist_radius * 1.1,
        ),
        line(
            on(b.chest, up(0.07)),
            on(b.chest, up(0.18)),
            t.chest_radius,
            t.chest_radius * 0.9,
        ),
    ];
    for side in 0..2 {
        out.push(line(
            joints[b.thigh[side]].p,
            joints[b.shin[side]].p,
            t.thigh_radius * 1.1,
            t.thigh_radius * 0.88,
        ));
    }
    for side in 0..2 {
        out.push(line(
            joints[b.shin[side]].p,
            joints[b.tip[side]].p,
            t.shin_radius[0],
            t.shin_radius[1],
        ));
    }
    let skull = Vec3::Z * t.head_radius * 0.95;
    out.push(line(
        on(b.head, skull),
        on(b.head, skull + up(0.01)),
        t.head_radius,
        t.head_radius,
    ));
    for side in 0..2 {
        out.push(line(
            joints[b.fore[side]].p,
            joints[b.hand[side]].p,
            t.forearm_radius[0],
            t.forearm_radius[1],
        ));
    }
    // (a bow of the lace sits on the hip where its loose ends begin)
    for &k in b
        .bow
        .iter()
        .flatten()
        .filter(|&&k| ch.joints[k].parent == Some(b.hips))
    {
        let at = on(
            b.hips,
            ch.joints[k].rest - ch.joints[b.hips].rest
                + Vec3::new(ch.joints[k].rest.x.signum() * 0.012, 0.0, 0.0),
        );
        out.push(line(at, at - up(0.04), 0.045, 0.035));
    }
    out
}

/// The ways she stands while waiting.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Stance {
    Hang,
    /// A hand on the hip: which.
    HandOnHip(usize),
    BothOnHips,
    /// The hands together in front.
    Clasped,
    /// The arms folded before the chest, this one lying outside.
    Folded(usize),
}

/// Where an arm goes: the wrist, which way the elbow points, and how the hand lies (`None`: as
/// it hangs from the forearm).
#[derive(Clone, Copy)]
struct Goal {
    wrist: Vec3,
    pole: Vec3,
    hand: Option<Quat>,
}

impl Goal {
    fn towards(&self, o: &Goal, f: f32, relaxed: Quat) -> Goal {
        let hand = match (self.hand, o.hand) {
            (None, None) => None,
            (a, b) => Some(
                a.unwrap_or(relaxed)
                    .slerp(b.unwrap_or(relaxed), f)
                    .normalize(),
            ),
        };
        Goal {
            wrist: self.wrist.lerp(o.wrist, f),
            pole: self
                .pole
                .normalize_or(Vec3::NEG_Z)
                .lerp(o.pole.normalize_or(Vec3::NEG_Z), f),
            hand,
        }
    }
}

/// How steeply a hand on the thigh slopes down from the wide cuff (up for one ahead).
const SLOPE: f32 = -0.5;

/// The share of its length a leg stretched out behind her does without.
const GIVE: f32 = 0.018;

/// How much of it, by how far ahead of the hip the ankle is (m).
fn give(ahead: f32) -> f32 {
    GIVE * smoothstep(0.08, 0.28, -ahead)
}

/// The furthest a hand is held off its place on the lap by the tail there (m).
const HELD: f32 = 0.2;

/// What the arms and the way of standing keep from frame to frame.
#[derive(Debug, Clone)]
pub(super) struct Limbs {
    from: Stance,
    to: Stance,
    mix: f32,
    stance_t: f32,
    /// How far the arms are in that stance (0 … 1): they leave it in their own time when she
    /// sets off, not in hers.
    posing: f32,
    /// Which arm is held at the waist on her way (-1 the left … 1 the right), and until when.
    held: f32,
    held_to: f32,
    held_t: f32,
    /// How much further out each arm is held to clear the hips (degrees).
    clear: [f32; 2],
    /// How much higher the head is held now (degrees).
    chin: f32,
    /// How much lower the pelvis rides for a leg to reach its tip.
    sink: f32,
    /// How far each knee is turned outwards round the other boot (radians).
    round: [Osc; 2],
    /// How far she sat in the last frame, whether she is getting up, and how high over the floor
    /// each tip hung on the seat (m).
    sat: f32,
    rises: bool,
    hung: [f32; 2],
    /// Where the ankles were in the last frame, and how far each still is from where it belongs
    /// (and was at first) since she has thought better of sitting down, or of getting up.
    trod: [Vec3; 2],
    gap: [(Vec3, f32); 2],
    /// How far each leg reaches of its length when it is behind her (see `give`).
    long: [f32; 2],
    /// Which way round each joint goes over into a gesture's pose, and in which frame it did.
    ways: Vec<(u32, Quat)>,
    frame: u32,
    /// On a seat: where the tips stand as far as the caller says so, where they were drawn (both
    /// under the ankles), how far from there they are moved now, and whether the caller holds
    /// them where they are (a pedal).
    base: Option<[Vec3; 2]>,
    drawn: Option<[Vec3; 2]>,
    put: [Vec3; 2],
    fixed: bool,
    /// Where they stand, from the hips and as they look.
    stands: [Vec3; 2],
    /// The tail as it lies on her lap, seen from the hips, and how far each hand is held off its
    /// place there because of it.
    coil: Vec<chain::Capsule>,
    over: [Vec3; 2],
    /// How much less steeply it slopes there than on the thigh, and how much further its fingers
    /// are open (degrees).
    eased: [Vec2; 2],
    pub hand_off: [f32; 2],
    local: Vec<Quat>,
    seeds: [u32; 6],
}

fn quat(m: &Affine3A) -> Quat {
    Quat::from_mat3a(&m.matrix3).normalize()
}

/// The turn about the vertical in `q`.
pub(super) fn heading(q: Quat) -> Quat {
    let f = q * Vec3::Y;
    Quat::from_rotation_z((-f.x).atan2(f.y))
}

/// Every joint from the rotations against its parent, the hips given.
fn forward(ch: &Character, local: &[Quat], hips: Xf, joints: &mut [Xf]) {
    for (k, j) in ch.joints.iter().enumerate() {
        joints[k] = if k == ch.body.hips {
            hips
        } else {
            match j.parent {
                Some(p) => Xf {
                    r: (joints[p].r * local[k]).normalize(),
                    p: joints[p].point(j.rest - ch.joints[p].rest),
                },
                None => Xf {
                    r: local[k],
                    p: j.rest,
                },
            }
        };
    }
}

impl Limbs {
    pub fn new(ch: &Character, rng: &mut Rng) -> Limbs {
        Limbs {
            from: Stance::Hang,
            to: Stance::Hang,
            mix: 1.0,
            stance_t: rng.between(ch.tuning.stance_every),
            posing: 1.0,
            held: 1.0,
            held_to: if rng.unit() < 0.5 { -1.0 } else { 1.0 },
            held_t: rng.between(ch.tuning.arm_change_every),
            clear: [0.0; 2],
            chin: 0.0,
            sink: 0.0,
            round: [Osc::default(); 2],
            sat: 0.0,
            rises: false,
            hung: [0.0; 2],
            trod: [Vec3::ZERO; 2],
            gap: [(Vec3::ZERO, 0.0); 2],
            long: [1.0; 2],
            ways: vec![(0, Quat::IDENTITY); ch.joints.len()],
            frame: 1,
            base: None,
            drawn: None,
            put: [Vec3::ZERO; 2],
            fixed: false,
            stands: [Vec3::ZERO; 2],
            coil: Vec::new(),
            over: [Vec3::ZERO; 2],
            eased: [Vec2::ZERO; 2],
            hand_off: [0.0; 2],
            local: vec![Quat::IDENTITY; ch.joints.len()],
            seeds: std::array::from_fn(|_| (rng.unit() * 16_777_215.0) as u32),
        }
    }

    /// Fold the arms or let them hang now (for tests).
    #[cfg(test)]
    pub fn fold(&mut self, on: bool, outside: usize) {
        (self.from, self.to) = (
            self.to,
            if on {
                Stance::Folded(outside)
            } else {
                Stance::Hang
            },
        );
        (self.mix, self.stance_t) = (0.0, 1e3);
    }

    /// Which arm is held at the waist on her way: -1 the left … 1 the right.
    pub fn held(&self) -> f32 {
        self.held
    }

    /// Whether both arms just hang or swing.
    #[cfg(test)]
    pub fn hangs(&self) -> bool {
        self.to == Stance::Hang && self.mix >= 1.0
    }

    /// Now and then another way of standing.
    fn change_stance(
        &mut self,
        ch: &Character,
        car: &Carriage,
        standing: bool,
        busy: bool,
        leg: i8,
        rng: &mut Rng,
        dt: f32,
    ) {
        let folds = [self.from, self.to]
            .iter()
            .any(|s| matches!(s, Stance::Folded(_)));
        self.mix = approach(
            self.mix,
            1.0,
            dt / (ch.tuning.stance_time * if folds { 2.0 } else { 1.0 }),
        );
        if car.walk > 0.3 && car.key.arm_held > 0.0 {
            self.held_t -= dt;
            if self.held_t <= 0.0 {
                self.held_t = rng.between(ch.tuning.arm_change_every);
                self.held_to = -self.held_to;
            }
        }
        self.held = approach(self.held, self.held_to, dt / 0.45);
        let folded = folds && self.mix > 0.3;
        self.posing = approach(
            self.posing,
            if car.walk < 0.1 { 1.0 } else { 0.0 },
            dt / if folded { 0.42 } else { 0.28 },
        );
        if self.posing <= 0.0 && self.to != Stance::Hang {
            // (and does not go back to it the moment she stops)
            (self.from, self.to, self.mix) = (Stance::Hang, Stance::Hang, 1.0);
            self.stance_t = self.stance_t.max(2.0);
        }
        if !standing || busy {
            return;
        }
        self.stance_t -= dt;
        if self.stance_t > 0.0 || self.mix < 1.0 {
            return;
        }
        self.stance_t = rng.between(ch.tuning.stance_every);
        let next = match rng.pick(car.stances.iter().copied()) {
            // (mostly on the hip that is out)
            Some(1) => Stance::HandOnHip(if leg != 0 && rng.unit() < 0.8 {
                (leg > 0) as usize
            } else {
                (rng.unit() < 0.5) as usize
            }),
            Some(2) => Stance::BothOnHips,
            Some(3) => Stance::Clasped,
            Some(4) => Stance::Folded((rng.unit() < 0.5) as usize),
            _ => Stance::Hang,
        };
        if next != self.to {
            self.from = self.to;
            self.to = next;
            self.mix = 0.0;
        }
    }

    /// All joints of the body from `posed`, how she carries it on her way (`car`) and what keeps
    /// it moving (`mv`); tail, hair and cape are left at rest on it.
    #[allow(clippy::too_many_arguments)]
    pub fn solve(
        &mut self,
        ch: &Character,
        pose: &Pose,
        posed: &mut Posed,
        car: &Carriage,
        mv: &Moves,
        input: &CharacterInput,
        clip: &Sample,
        rest_now: &Rest,
        fingers: &mut hands::Fingers,
        joints: &mut [Xf],
        rng: &mut Rng,
        time: f64,
        dt: f32,
    ) {
        let d = |deg: f32| deg.to_radians();
        let (b, t, rig) = (&ch.body, &ch.tuning, &ch.rig);
        let rest = |k: usize| ch.joints[k].rest;
        let sit = pose.sit;
        let sit_w = smoothstep(0.35, 1.0, sit);
        self.change_stance(
            ch,
            car,
            sit <= 0.0 && pose.walk < 0.1,
            clip.weight > 0.0,
            mv.leg,
            rng,
            dt,
        );
        self.local.iter_mut().for_each(|q| *q = Quat::IDENTITY);

        // --- pelvis: the pose's, carried by the stride, moved by a gesture, no higher than the
        // planted legs reach
        let posed_hips = quat(&posed.bones[HIP]);
        // (crouching the hips go back as well, and the trunk comes forward over the feet)
        let low = input.crouch * (1.0 - sit_w);
        let mut hips = Xf {
            r: (turned(car.hips + mv.hips + Vec3::Z * low * 45.0) * posed_hips).normalize(),
            p: posed.bones[HIP].transform_point3(rest(b.hips))
                + car.shift
                + mv.shift
                + clip.hips() * (1.0 - sit_w)
                - Vec3::new(0.0, 0.32, 1.0) * low,
        };
        self.frame = self.frame.wrapping_add(1);
        let (rose, half) = (self.rises, self.sat > 0.0 && self.sat < 1.0);
        self.rises = sit < self.sat || self.rises && sit == self.sat && sit < 1.0;
        let anew = half && self.rises != rose;
        self.sat = sit;
        self.tips(ch, input, rest_now, &hips, sit);
        let mut ankles = self.ankles(ch, pose, posed, car, mv, input, &hips, sit_w);
        for (k, at) in ankles.iter_mut().enumerate() {
            let (gap, whole) = &mut self.gap[k];
            if anew {
                *gap = self.trod[k] - *at;
                *whole = gap.length();
            }
            if *whole > 0.0 {
                *gap *= 1.0 - ease_k(dt, 0.13);
                let left = gap.length() / *whole;
                // (over the floor, not along it)
                let up = 0.05 * smoothstep(0.02, 0.12, *whole) * (PI * left).sin().powi(2);
                *at += *gap + Vec3::Z * up;
                if left < 0.004 {
                    *whole = 0.0;
                }
            }
        }
        self.trod = ankles;
        if sit >= 1.0 {
            let r = heading(hips.r).inverse();
            self.stands = [0, 1].map(|k| r * (ankles[k] - self.put[k] - hips.p));
            self.hung = [0, 1].map(|k| {
                (ankles[k].z - self.put[k].z - pose.body_floor - rig.sole - rig.ankle_h).max(0.0)
            });
        }
        let reach = (rig.thigh + rig.shin) * 0.9985;
        if sit < 0.5 {
            let mut need = 0.0f32;
            for side in 0..2 {
                let foot = &pose.feet[side];
                // (a tip on its way is reached for where it will land, more and more: the pelvis
                // is down by the time it does)
                let (at, soon) = if foot.planted {
                    (ankles[side], 1.0)
                } else {
                    let left = (1.0 - foot.t) * if foot.walk { car.air } else { foot.dur };
                    let to = pose.to_local(foot.to.truncate().extend(foot.land_z));
                    (
                        to + Vec3::Z * rig.ankle_h - Vec3::Y * pose.speed.min(8.0) * left,
                        smoothstep(0.3, 1.0, foot.t),
                    )
                };
                let v = at - hips.point(rest(b.thigh[side]) - rest(b.hips));
                // (setting off, the one behind her is not pulled quite straight: a knee that is
                // jumps forward when it is let go)
                let left = pose.gait && foot.planted;
                let reach = if left {
                    reach * (1.0 - give(v.y))
                } else {
                    reach
                };
                let flat = v.truncate().length().min(reach);
                need = need.max((-v.z - (reach * reach - flat * flat).sqrt()) * soon);
            }
            // (down at once, up again gently: the leg that was too short has just left the floor)
            // (but not all of it in a frame: after a hitch in a bend, a tip far aside of her, her
            // hips fell by 10 cm and the other leg folded up)
            self.sink = need.clamp(0.0, 0.1).min(self.sink + dt * 2.5).max(approach(
                self.sink,
                0.0,
                dt * 0.5,
            ));
            hips.p.z -= self.sink;
            for (side, at) in ankles.iter().enumerate() {
                // (one that has just left the floor is as long as it was there)
                let v = *at - hips.point(rest(b.thigh[side]) - rest(b.hips));
                let long = &mut self.long[side];
                *long = if pose.feet[side].planted {
                    (v.length() / reach).clamp(1.0 - GIVE, 1.0)
                } else {
                    *long + (1.0 - GIVE - *long) * ease_k(dt, 0.08)
                };
            }
        }

        // --- trunk and head
        // (the feet turn after her when she turns on the spot, and the hips between them: the
        // chest is half way round already)
        let lag = (posed_hips * Vec3::Y).with_z(0.0);
        let lag = lag.x.atan2(lag.y).to_degrees().clamp(-62.0, 62.0);
        let main = (turned(car.chest + mv.chest - Vec3::X * lag * 0.45 + Vec3::Z * low * 60.0)
            * quat(&posed.bones[MAIN]))
        .normalize();
        let bend = (hips.r.inverse() * main).normalize();
        self.local[b.spine] = Quat::IDENTITY.slerp(bend, t.spine_share).normalize();
        self.local[b.chest] = (self.local[b.spine].inverse() * bend).normalize();
        // (under a big pair of goggles the ordinary glance at the pavement hides the face)
        let chin = if input.pose.look.is_none() {
            car.key.head_up * pose.walk
        } else {
            0.0
        };
        self.chin += (chin - self.chin) * ease_k(dt, 0.35);
        // (it is held still over the moving trunk, as far as she does that; in a turn it is ahead)
        let ridden = Quat::IDENTITY.slerp(
            turned(Vec3::new(
                car.chest.x,
                car.chest.y,
                car.chest.z - car.key.lean * pose.walk,
            )),
            1.0 - car.key.head_level,
        );
        let head = turned(Vec3::X * mv.neck.x)
            * ridden
            * quat(&posed.bones[HEAD])
            * Quat::from_rotation_x(d(self.chin))
            * turned(mv.neck.with_x(0.0));
        let look = limit_quat((main.inverse() * head).normalize(), d(64.0));
        self.local[b.neck] = Quat::IDENTITY.slerp(look, t.neck_share).normalize();
        self.local[b.head] = (self.local[b.neck].inverse() * look).normalize();
        self.gesture(clip, |k| [b.spine, b.chest, b.neck, b.head].contains(&k));
        forward(ch, &self.local, hips, joints);

        // --- legs
        let ahead = (hips.r * Vec3::Y).with_z(0.0).normalize_or(Vec3::Y);
        for side in 0..2 {
            let hip = joints[b.thigh[side]].p;
            let out = Quat::from_rotation_z(
                -SIDE[side]
                    * d(input.knee_spread.unwrap_or(t.knee_spread)
                        + mv.knees[side]
                        + rest_now.knees),
            ) * ahead;
            let open = Quat::from_rotation_z(-SIDE[side] * d(car.key.knee_out * pose.walk));
            // (which way the pose bends the knee, or ahead where it hardly does: its leg is not as
            // long as the way to where the ankle is to be, so only what is across that way counts)
            let line = (posed.ankle[side] - posed.hip[side]).normalize_or(Vec3::NEG_Z);
            let bent = posed.knee[side] - posed.hip[side];
            let stand = (bent - line * line.dot(bent) + ahead * 0.04).normalize_or(ahead);
            let mut pole = (open * (stand + ahead * 0.02)).lerp(out + Vec3::Z * 0.9, sit_w);
            if sit_w > 0.0 && self.put[side] != Vec3::ZERO {
                // (a tip that goes somewhere on a seat leaves the knee where it is, as far as it can:
                // the thigh lies on the seat, and the tail on the thigh)
                let from = ankles[side] - self.put[side];
                // (of a leg that is nearly straight only what is across it: its knee is nearly in
                // line, and a tip a few cm aside had it on the other side of that, behind her)
                let line = (from - hip).normalize_or(Vec3::NEG_Z);
                let knee = two_bone(hip, rig.thigh, rig.shin, from, pole).0 - hip;
                let along = line * line.dot(knee);
                let straight = smoothstep(0.7, 0.4, (knee - along).length() / rig.thigh);
                pole = (knee - along * straight).normalize_or(pole);
            }
            let (mut knee, mut ankle, _) = two_bone(hip, rig.thigh, rig.shin, ankles[side], pole);
            let mut round = 0.0;
            if pose.walk > 0.0 && !pose.feet[side].planted && sit_w <= 0.0 {
                // (her boots are wide at the top: one goes round the other, the knee outwards)
                let t_air = pose.feet[side].t;
                let on = pose.walk * (t_air.min(1.0 - t_air) * 7.0).clamp(0.0, 1.0);
                let other = joints[b.thigh[1 - side]].p;
                let (k2, a2, _) = two_bone(
                    other,
                    rig.thigh,
                    rig.shin,
                    ankles[1 - side],
                    stand + ahead * 0.02,
                );
                let leg = chain::Capsule {
                    a: k2,
                    b: a2,
                    ra: t.shin_radius[0],
                    rb: t.shin_radius[1],
                };
                let along = (ankles[side] - hip).normalize_or(Vec3::NEG_Z);
                for _ in 0..3 {
                    // (the boot's top, and half way down)
                    let deep = [0.06f32, 0.3, 0.55]
                        .map(|f| {
                            leg.depth(
                                knee.lerp(ankle, f),
                                t.shin_radius[0] + (t.shin_radius[1] - t.shin_radius[0]) * f,
                            )
                        })
                        .into_iter()
                        .fold(0.0, f32::max);
                    let arm = (knee - hip - along * along.dot(knee - hip))
                        .length()
                        .max(0.05);
                    if deep < 0.002 {
                        break;
                    }
                    round += on * (deep / arm).min(0.3);
                    (knee, ankle, _) = two_bone(
                        hip,
                        rig.thigh,
                        rig.shin,
                        ankles[side],
                        Quat::from_rotation_z(-SIDE[side] * round) * pole,
                    );
                }
            }
            // (the boot comes past in no time; the knee takes a little more, and does not start or
            // stop from one frame to the next)
            self.round[side].go(round, 140.0, 1.0, dt);
            let round = self.round[side].x;
            if round > 1e-4 {
                pole = Quat::from_rotation_z(-SIDE[side] * round) * pole;
            }
            let (knee, ankle, hinge) = two_bone(hip, rig.thigh, rig.shin, ankles[side], pole);
            let thigh = Quat::from_mat3a(&bone_rot(
                rest(b.shin[side]) - rest(b.thigh[side]),
                Vec3::X,
                knee - hip,
                hinge,
            ))
            .normalize();
            let shin = Quat::from_mat3a(&bone_rot(
                rest(b.tip[side]) - rest(b.shin[side]),
                Vec3::X,
                ankle - knee,
                hinge,
            ))
            .normalize();
            // the tip lies on the floor as the pose has the foot, as far as it goes against the shin
            let flat = quat(&posed.bones[FOOT[side]]);
            let tip = (shin * limit_quat(shin.inverse() * flat, d(38.0))).normalize();
            self.local[b.thigh[side]] = (hips.r.inverse() * thigh).normalize();
            self.local[b.shin[side]] = (thigh.inverse() * shin).normalize();
            self.local[b.tip[side]] = (shin.inverse() * tip).normalize();
        }
        forward(ch, &self.local, hips, joints);
        let body = capsules(ch, joints);

        // --- arms
        self.hand_off = [0.0; 2];
        for side in 0..2 {
            let s = SIDE[side];
            let chest = joints[b.chest];
            let shoulder0 = joints[b.upper[side]].p;
            let free = self.free_arm(ch, pose, car, mv, side, &chest, shoulder0, &body, time, dt);
            let lap = (sit_w > 0.0)
                .then(|| self.on_the_lap(ch, side, &hips, joints, &rest_now.lap[side], dt));
            let relaxed = |g: &Goal| self.relaxed_hand(ch, side, shoulder0, g, car);
            let mut goal = free;
            let standing = smoothstep(0.0, 1.0, self.posing) * (1.0 - sit_w);
            if standing > 0.0 {
                let way = |w: Stance| self.stance_goal(ch, w, side, joints).unwrap_or(free);
                let hand = relaxed(&free);
                let m = self.arrived(side);
                let mut g = way(self.from).towards(&way(self.to), m, hand);
                if [self.from, self.to]
                    .iter()
                    .any(|s| matches!(s, Stance::Folded(_)))
                {
                    // (round the front of her, not through)
                    g.wrist += chest.r * Vec3::Y * 0.17 * (PI * m).sin();
                }
                goal = free.towards(&g, standing, hand);
            }
            let held =
                car.key.arm_held * pose.walk * (1.0 - sit_w) * smoothstep(0.1, 1.0, self.held * s);
            if held > 0.0 {
                goal = goal.towards(
                    &self.at_the_waist(ch, car, side, joints),
                    held,
                    relaxed(&free),
                );
                // (out round the hip on its way from one to the other)
                goal.wrist += heading(chest.r) * Vec3::X * s * 0.05 * (PI * held).sin();
            }
            if let Some(lap) = lap {
                goal = goal.towards(&lap, sit_w, relaxed(&goal));
            }
            if side == 1 && pose.reach > 0.0 {
                let r = smoothstep(0.0, 1.0, pose.reach);
                let desk = Goal {
                    wrist: pose.reach_at,
                    pole: Vec3::new(0.7, -0.3, -1.0),
                    hand: Some(hand_to(
                        side,
                        (pose.reach_at - shoulder0).with_z(0.0),
                        Vec3::NEG_Z,
                    )),
                };
                goal = goal.towards(&desk, r, relaxed(&goal));
            }
            let grip = smoothstep(0.0, 1.0, pose.grip);
            if grip > 0.0 {
                // (the hand's own frame is put on after the forearm is known, below)
                let wheel = Goal {
                    wrist: pose.grip_at[side],
                    pole: Vec3::new(s * 0.7, -0.2, -1.0),
                    hand: goal.hand,
                };
                goal = goal.towards(&wheel, grip, relaxed(&goal));
            }

            // the shoulder girdle goes up with a raised arm and forward with a far reach
            let span = rig.upper_arm + rig.forearm;
            let dir = chest.r.inverse() * (goal.wrist - shoulder0) / span;
            let raise = t.clavicle[0] * smoothstep(-0.3, 1.0, dir.z) + mv.shoulders[side].x;
            let forth = t.clavicle[1] * smoothstep(0.5, 1.05, dir.y)
                + car.shoulder(side) * pose.walk
                + mv.shoulders[side].y;
            self.local[b.clavicle[side]] =
                Quat::from_rotation_z(s * d(forth)) * Quat::from_rotation_y(-s * d(raise));
            self.gesture(clip, |k| k == b.clavicle[side]);
            let clavicle = Xf {
                r: (chest.r * self.local[b.clavicle[side]]).normalize(),
                p: joints[b.clavicle[side]].p,
            };
            let shoulder = clavicle.point(rest(b.upper[side]) - rest(b.clavicle[side]));

            let v = goal.wrist - shoulder;
            let wrist_to = shoulder + v.normalize_or(Vec3::NEG_Z) * v.length().min(span * 0.985);
            let pole = Quat::from_axis_angle(
                v.normalize_or(Vec3::Y),
                -s * d(input.elbow_swivel[side] + mv.elbows[side]),
            ) * goal.pole;
            let (elbow, wrist, _) = two_bone(shoulder, rig.upper_arm, rig.forearm, wrist_to, pole);
            let (upper, fore) = arm_rotations(ch, side, shoulder, elbow, wrist, pole);
            let mut hand = goal
                .hand
                .unwrap_or_else(|| (fore * self.hang_of_hand(ch, side, car)).normalize());
            if let (true, Some(frames)) = (grip > 0.0, pose.grip_frame) {
                let (dir, palm) = frames[side];
                if dir.length_squared() > 1e-6 && palm.length_squared() > 1e-6 {
                    // (as far as a wrist bends)
                    let on_rim =
                        fore * limit_quat(fore.inverse() * hand_to(side, dir, palm), d(80.0));
                    hand = hand.slerp(on_rim, grip).normalize();
                }
            }
            // a turned hand takes most of its turn from the forearm, not from the wrist
            let rel = (fore.inverse() * hand).normalize();
            let axis = (rest(b.hand[side]) - rest(b.fore[side])).normalize_or(Vec3::X * s);
            let fore = (fore * Quat::IDENTITY.slerp(twist_about(rel, axis), 0.7)).normalize();
            self.local[b.upper[side]] = (clavicle.r.inverse() * upper).normalize();
            self.local[b.fore[side]] = (upper.inverse() * fore).normalize();
            self.local[b.hand[side]] = (fore.inverse() * hand).normalize();

            let arm = [b.upper[side], b.fore[side], b.hand[side]];
            let taken = if sit > 0.5 && clip.joints().any(|(k, set, _)| set && arm.contains(&k)) {
                clip.weight
            } else {
                0.0
            };
            self.hand_off[side] = taken;
            let hold = Hold {
                grip: pose.grip * (1.0 - taken),
                open: input.grip_open[side]
                    .max(taken.min(0.5) * 2.0)
                    .max(rest_now.open[side]),
                bar: input.grip_bar,
                fist: car.key.fist * pose.walk,
                curl: (rest_now.lap[side].curl - self.eased[side].y) * sit_w,
                thumb: rest_now.thumb[side],
            };
            fingers.set(ch, side, hold, self.seeds[5], time, &mut self.local);
            self.gesture(clip, |k| {
                arm.contains(&k)
                    || b.fingers[side].iter().any(|f| f.contains(&k))
                    || b.thumb[side].is_some_and(|f| f.contains(&k))
            });
        }
        for (k, q) in input.turned.iter().filter(|(_, q)| q.is_finite()) {
            if let Some(l) = self.local.get_mut(*k) {
                *l = (*q * *l).normalize();
            }
        }
        forward(ch, &self.local, hips, joints);
        self.report(ch, posed, joints, &ankles);
        self.drawn = (sit > 0.0).then(|| posed.ankle.map(|a| a - Vec3::Z * rig.ankle_h));
    }

    /// Lay the gesture's rotations over the joints `which` names.
    fn gesture(&mut self, clip: &Sample, which: impl Fn(usize) -> bool) {
        if clip.weight <= 0.0 {
            return;
        }
        for (k, set, q) in clip.joints().filter(|j| which(j.0)) {
            let now = self.local[k];
            self.local[k] = if set {
                // (the way round it began with: an arm that comes down from over her head while she
                // runs passes the point where the other way is shorter, and was on the other side
                // of her in a frame)
                let mut way = (now.inverse() * q).normalize();
                let (frame, last) = self.ways[k];
                let on = frame.wrapping_add(1) == self.frame;
                if way.dot(if on { last } else { Quat::IDENTITY }) < 0.0 {
                    way = -way;
                }
                self.ways[k] = (self.frame, way);
                let v = Vec3::new(way.x, way.y, way.z);
                let angle = 2.0 * v.length().atan2(way.w);
                v.try_normalize()
                    .map_or(now, |v| now * Quat::from_axis_angle(v, angle * clip.weight))
            } else {
                now * Quat::IDENTITY.slerp(q, clip.weight)
            }
            .normalize();
        }
    }

    /// Mind the tail where the last frame had it, for hands that lie on the lap with it.
    pub fn mind(&mut self, ch: &Character, joints: &[Xf], lap: bool) {
        self.coil.clear();
        if !lap {
            // (as she gets up it uncoils and the hands leave it: see `clear_the_coil`)
            return;
        }
        let (t, h) = (&ch.tuning.tail, joints[ch.body.hips]);
        let back = h.r.inverse();
        // (the first pieces go down behind her)
        for &k in ch.body.tail.iter().skip(3) {
            let r = if Some(k) == ch.body.canister {
                t.canister_radius
            } else {
                t.radius
            };
            self.coil.push(chain::Capsule {
                a: back * (joints[k].p - h.p),
                b: back * (joints[k].point(ch.end(k) - ch.joints[k].rest) - h.p),
                ra: r,
                rb: r,
            });
        }
    }

    /// A hand on its thigh, as high as the cuff needs, or on the tail that lies there.
    fn on_the_lap(
        &mut self,
        ch: &Character,
        side: usize,
        hips: &Xf,
        joints: &[Xf],
        lies: &Lap,
        dt: f32,
    ) -> Goal {
        let (b, t, s) = (&ch.body, &ch.tuning, SIDE[side]);
        let (hip, knee) = (joints[b.thigh[side]].p, joints[b.shin[side]].p);
        let up = t.thigh_radius + t.forearm_radius[1] * 0.85 + 0.005;
        let turn = Quat::from_rotation_z(-s * lies.yaw.to_radians());
        // (along the hand and out of its palm, seen from the hips, for a slope of it)
        let way = |slope: f32| {
            let dir = (turn * Vec3::new(-s * 0.12, 0.86, slope)).normalize();
            let palm = turn * Vec3::new(0.0, slope * 0.9, -0.9);
            let palm = Quat::from_axis_angle(dir, s * lies.over.to_radians()) * palm;
            (dir, (palm - dir * dir.dot(palm)).normalize_or(Vec3::NEG_Z))
        };
        let wrist = hip
            + (knee - hip) * (0.62 + lies.along)
            + Vec3::new(s * (0.045 + lies.aside), 0.0, up + lies.up);
        self.clear_the_coil(
            ch,
            side,
            hips.r.inverse() * (wrist - hips.p),
            &way,
            lies.curl,
            dt,
        );
        let (dir, palm) = way(SLOPE + self.eased[side].x);
        Goal {
            wrist: wrist + hips.r * self.over[side],
            pole: hips.r * Vec3::new(s * 0.8, -1.0, -0.2),
            hand: Some(hand_to(side, hips.r * dir, hips.r * palm)),
        }
    }

    /// The tail lies on her lap as well: how far a hand whose wrist would be `at` (seen from the
    /// hips) is held off it, cuff and all, how the hand then slopes down onto it, and how far its
    /// fingers open round it.
    fn clear_the_coil(
        &mut self,
        ch: &Character,
        side: usize,
        at: Vec3,
        way: &dyn Fn(f32) -> (Vec3, Vec3),
        curl: f32,
        dt: f32,
    ) {
        let k = if dt > 0.0 { ease_k(dt, 0.1) } else { 1.0 };
        if self.coil.is_empty() {
            self.over[side] -= self.over[side] * k;
            self.eased[side] -= self.eased[side] * k;
            return;
        }
        let deepest = |p: Vec3, r: f32| {
            self.coil
                .iter()
                .map(|c| (c.depth(p, r), c))
                .max_by(|a, b| a.0.total_cmp(&b.0))
        };
        let inside = |p: Vec3, r: f32| deepest(p, r).is_some_and(|d| d.0 > 0.0);
        // (up onto it, rather than aside or under)
        let push = |off: Vec3, parts: &[(Vec3, f32, f32)]| {
            let mut most = (0.001, Vec3::ZERO);
            for &(p, r, lever) in parts {
                let p = at + off + p;
                if let Some((deep, c)) = deepest(p, r).filter(|d| d.0 > most.0) {
                    let out = c.out(p);
                    let up = (out.with_z(0.0) * 0.45 + Vec3::Z).normalize();
                    most = (deep, up * deep * lever / up.dot(out).max(0.6));
                }
            }
            off + most.1
        };
        let (r, s) = (ch.tuning.forearm_radius, SIDE[side]);
        let cuff = |f: f32| (r[0] + (r[1] - r[0]) * f) * 0.86;
        // (to the elbow as it is on the bare thigh: where it goes as the wrist rises is not
        // chased, or the two drive each other up)
        let fore = Vec3::new(s * 0.14, -0.24, 0.0) * ch.rig.scale;
        let cuffs = [
            (fore * 0.5, cuff(0.5), 1.3),
            (fore * 0.25, cuff(0.75), 1.15),
            (Vec3::ZERO, cuff(1.0), 1.0),
        ];
        let mut off = Vec3::ZERO;
        for _ in 0..5 {
            off = push(off, &cuffs).clamp_length_max(HELD);
        }
        // down onto it as far as the knuckles come, and the fingers as closed as there is room (both
        // from above: there may be room again behind it, but no way there)
        let across = |w: (Vec3, Vec3), f: f32| w.0 * 0.095 + w.0.cross(w.1) * f;
        let steepest = -0.45 * smoothstep(0.0, 0.06, off.z);
        let slope = (0..10)
            .map(|k| 0.55 + (steepest - 0.55) * k as f32 / 9.0)
            .take_while(|x| {
                let w = way(SLOPE + x);
                ![-0.024, 0.024]
                    .iter()
                    .any(|f| inside(at + off + across(w, *f), 0.018))
            })
            .last()
            .unwrap_or(0.55);
        let w = way(SLOPE + slope);
        let fingers = |open: f32| {
            // (the outer two as `hands` has them, the last one the most curled)
            let on = |deg: f32| w.0 * deg.to_radians().cos() + w.1 * deg.to_radians().sin();
            let of = |f: f32, more: f32| {
                let c = ch.tuning.finger_curl.map(|c| c * more + curl - open);
                let middle = across(w, f) + on(c[0]) * 0.052;
                let tip = middle + on(c[0] + c[1] + 0.3 * (curl - open)) * 0.046;
                [(middle, 0.013, 1.0), (tip, 0.01, 1.0)]
            };
            let ([a, b], [c, d]) = (of(0.024 * s, 1.0), of(-0.024 * s, 1.64));
            [a, b, c, d]
        };
        let open = (0..9)
            .map(|k| 40.0 - k as f32 * 5.0)
            .take_while(|open| !fingers(*open).iter().any(|p| inside(at + off + p.0, p.1)))
            .last()
            .unwrap_or(40.0);
        for _ in 0..3 {
            off = push(off, &fingers(open));
        }
        self.over[side] += (off.clamp_length_max(HELD) - self.over[side]) * k;
        self.eased[side] += (Vec2::new(slope, open) - self.eased[side]) * k;
    }

    /// Whether the lower legs may move on this seat: nobody has told where the tips are to be, or
    /// only says again where they were drawn.
    pub fn legs_are_free(&self, pose: &Pose) -> bool {
        pose.sit >= 1.0 && pose.grip <= 0.0 && !self.fixed
    }

    /// Where the tips stand on the seat, from the hips and as they look.
    pub fn tips_stand(&self) -> &[Vec3; 2] {
        &self.stands
    }

    /// The ankles without what they are moved by just now: she gets up over the place where they
    /// stand.
    pub fn under_her(&self, ankles: [Vec3; 2]) -> [Vec3; 2] {
        [0, 1].map(|k| ankles[k] - self.put[k])
    }

    /// On a seat: where the tips stand and how far from there they are now.
    fn tips(&mut self, ch: &Character, input: &CharacterInput, rest: &Rest, hips: &Xf, sit: f32) {
        if sit <= 0.0 {
            (self.base, self.drawn, self.fixed) = (None, None, false);
            self.put = [Vec3::ZERO; 2];
            (self.over, self.eased) = ([Vec3::ZERO; 2], [Vec2::ZERO; 2]);
            return;
        }
        if self.rises {
            // (back to where they stand while she gets up)
            return;
        }
        let near =
            |a: &[Vec3; 2], b: &[Vec3; 2]| a.iter().zip(b).all(|(a, b)| a.distance(*b) < 2e-3);
        match (input.feet, self.base) {
            (Some(given), Some(base)) => {
                // (the game has her keep her feet where they are by telling where it saw them:
                // that is no order to hold still)
                if !self.drawn.is_some_and(|d| near(&d, &given)) {
                    self.fixed = near(&base, &given) || self.fixed;
                    self.base = Some(given);
                }
            }
            (given, _) => self.base = given,
        }
        let r = heading(hips.r);
        let on = if self.fixed || sit < 1.0 { 0.0 } else { 1.0 };
        self.put = rest.tips.map(|v| r * v * on * ch.rig.scale);
    }

    /// Where the ankles (the joints over the tips) go: where the pose has planted them, or on a
    /// seat under and in front of the knees.
    #[allow(clippy::too_many_arguments)]
    fn ankles(
        &self,
        ch: &Character,
        pose: &Pose,
        posed: &Posed,
        car: &Carriage,
        mv: &Moves,
        input: &CharacterInput,
        hips: &Xf,
        sit_w: f32,
    ) -> [Vec3; 2] {
        let (b, t, rig) = (&ch.body, &ch.tuning, &ch.rig);
        [0, 1].map(|side| {
            let mut stand = posed.ankle[side];
            let foot = &pose.feet[side];
            if foot.strode && !foot.planted {
                // in the air the leg may bend more and go round more than its way needs (also to the
                // end of the last step, when she has stopped already)
                let hip = hips.point(ch.joints[b.thigh[side]].rest - ch.joints[b.hips].rest);
                // (the hips are lower while they reach for a tip far from her: measured from where
                // they would be without that, a leg flew up by 12 cm when it left the floor)
                let hip = hip - Vec3::Z * self.sink;
                // (left further behind than the leg is long, it is pulled along)
                let off = stand - hip;
                let behind = give(off.y) / GIVE;
                let reach =
                    (rig.thigh + rig.shin) * 0.9985 * (1.0 - behind + self.long[side] * behind);
                let too_far = (off.length() / reach).max(1.0);
                stand += (hip + off / too_far - stand) * pose.walk;
                let (aside, top) = car.swing(rig, side, foot.t, (stand - hip).truncate().length());
                stand.x += aside * pose.walk;
                // (going over into that without a corner)
                let (up, soft) = ((hip.z + top - stand.z).clamp(-0.02, 0.5), 0.02);
                stand.z += if up < soft {
                    (up + soft).powi(2) / (4.0 * soft)
                } else {
                    up
                } * pose.walk;
                // (and never up to the hip, however low she carries that: kneeling down out of a
                // run the knee went round to the other side)
                let over = stand.z - (hip.z - 0.5 * rig.shin);
                stand.z -= over.max(0.0);
            }
            if sit_w <= 0.0 {
                return stand;
            }
            let hip = hips.point(ch.joints[b.thigh[side]].rest - ch.joints[b.hips].rest);
            let ahead = (hips.r * Vec3::Y).with_z(0.0).normalize_or(Vec3::Y);
            let out = Quat::from_rotation_z(
                -SIDE[side]
                    * (input.knee_spread.unwrap_or(t.knee_spread) + mv.knees[side] * 0.3)
                        .to_radians(),
            ) * ahead;
            // (as it will be once she sits: a tip that is down already does not go on with the hips)
            let hip = hip + pose.seated_pelvis(rig) - posed.bones[HIP].transform_point3(rig.pelvis);
            // (a high seat's shins hang, a low one's stand on the floor in front of it; her long
            // shins stand further out the lower it is)
            let floor = input
                .feet
                .map(|f| f[side].z)
                .unwrap_or(pose.body_floor + rig.sole)
                + rig.ankle_h;
            let z = floor.max(hip.z - rig.shin * 0.99);
            let under = (hip.z + rig.thigh * 0.18 - z).clamp(0.0, rig.shin * 0.995);
            let slope = (rig.shin * rig.shin - under * under).max(0.0).sqrt();
            let seat = match self.base {
                Some(f) if !self.fixed => {
                    // (they stay where they came to stand, but not in the middle of a stride: one
                    // was a foot's length behind her, under the seat, for as long as she sat)
                    let at = f[side] - hip;
                    let far = at.dot(ahead);
                    let beside = Vec3::new(ahead.y, -ahead.x, 0.0);
                    let off = at.dot(beside);
                    let room = SIDE[side] * rig.scale;
                    let to = ahead
                        * (far.clamp(rig.thigh * 0.75, rig.thigh + rig.shin * 0.75) - far)
                        + beside
                            * (off.clamp(
                                (room * 0.02).min(room * 0.34),
                                (room * 0.02).max(room * 0.34),
                            ) - off);
                    f[side] + to.with_z(rig.ankle_h)
                }
                Some(f) => f[side] + Vec3::Z * rig.ankle_h,
                None => (hip + out * (rig.thigh * 0.96 + slope * 0.9 + t.seat_feet)).with_z(z),
            };
            // (a tip that is to stand somewhere else is put there, one after the other, not pushed
            // along the floor)
            if self.rises {
                // (getting up they stay where they are, one that hung comes down to the floor
                // and one that was moved goes back to where it stands)
                let (back, off) = (smoothstep(0.45, 1.0, pose.sit), self.put[side]);
                let up = 0.03 * smoothstep(0.01, 0.06, off.truncate().length());
                return stand
                    + off * back
                    + Vec3::Z
                        * (self.hung[side] * smoothstep(0.0, 1.0, sit_w)
                            + up * (PI * back).sin().powi(2));
            }
            let far = (seat - stand).truncate().length();
            let first = (pose.phase >= 0.5) as usize;
            let from = if side == first { 0.0 } else { 0.42 };
            let on = ((sit_w - from) / 0.58).clamp(0.0, 1.0);
            let up = 0.05 * smoothstep(0.02, 0.12, far) * (PI * on).sin().powi(2);
            stand.lerp(seat, smoothstep(0.0, 1.0, on)) + Vec3::Z * up + self.put[side]
        })
    }

    /// The hanging arm: swinging against the legs, the elbow a little late, further out when the
    /// cuff would touch the hips.
    #[allow(clippy::too_many_arguments)]
    fn free_arm(
        &mut self,
        ch: &Character,
        pose: &Pose,
        car: &Carriage,
        mv: &Moves,
        side: usize,
        chest: &Xf,
        shoulder: Vec3,
        body: &[chain::Capsule],
        time: f64,
        dt: f32,
    ) -> Goal {
        let d = |deg: f32| deg.to_radians();
        let (t, rig) = (&ch.tuning, &ch.rig);
        let s = SIDE[side];
        let mix = |stand: f32, go: f32| stand + (go - stand) * pose.walk;
        let still = 1.0 - pose.walk;
        let (way, bend) = car.arm(side);
        let on = mv.arms[side].x;
        let idle = |k: usize, deg: f32| {
            deg * noise(
                self.seeds[3] ^ (side as u32 + 1) ^ ((k as u32) << 8),
                time * 0.19,
            ) * still
        };
        // (no two swings quite alike)
        let loose = 1.0 + 0.09 * noise(self.seeds[4] ^ side as u32, time * 0.47);
        let swing = mix(1.0, way * loose) + idle(0, 2.0) + on;
        let flex = (mix(t.arm[1], bend) + idle(1, 3.0) + 0.45 * on.max(0.0)).max(2.0);
        let inward = mix(4.0, car.key.arm_in);
        // (hanging goes by the vertical, driving forward by the trunk)
        // (on her way they swing past her, not after the turning shoulders: the one behind would
        // come round into the tail)
        let level = heading(chest.r).slerp(Quat::IDENTITY, 0.8 * pose.walk);
        let frame = level.slerp(chest.r, mix(0.35, car.key.arm_with_trunk));
        let arm = |out: f32| -> (Vec3, Vec3) {
            let turn = Quat::from_rotation_x(d(swing));
            let a = turn * Vec3::new(s * d(out).sin(), 0.0, -d(out).cos());
            let front = turn * Vec3::new(-s * d(inward).sin(), d(inward).cos(), 0.0);
            let front = (front - a * a.dot(front)).normalize_or(Vec3::Y);
            let c = a * d(flex).cos() + front * d(flex).sin();
            let elbow = shoulder + frame * a * rig.upper_arm;
            (elbow, elbow + frame * c * rig.forearm)
        };
        let out = mix(t.arm[0], car.key.arm_out) + idle(2, 1.5) + mv.arms[side].y;
        let out = out.max(t.arm_least);
        // how much further out the cuff and the hand must be
        let mut more = 0.0f32;
        for _ in 0..4 {
            let (el, wr) = arm(out + more);
            let tip = wr + (wr - el).normalize_or(Vec3::NEG_Z) * 0.13;
            let mut deep = 0.0f32;
            for (p, r) in [
                (el, t.forearm_radius[0]),
                (
                    el.lerp(wr, 0.5),
                    (t.forearm_radius[0] + t.forearm_radius[1]) * 0.5,
                ),
                (wr, t.forearm_radius[1]),
                (tip, 0.045),
            ] {
                for c in [HIPS, WAIST, CHEST, THIGHS[side]]
                    .iter()
                    .map(|&k| &body[k])
                    .chain(&body[BOW..])
                {
                    deep = deep.max(c.depth(p, r + 0.008));
                }
            }
            if deep <= 0.0 {
                break;
            }
            more = (more + (deep / (rig.upper_arm + rig.forearm)).to_degrees() * 1.3).min(35.0);
        }
        // (quickly out of the way, slowly back: not a twitch at every step)
        let to = more;
        let k = if to > self.clear[side] {
            ease_k(dt, 0.05)
        } else {
            ease_k(dt, 0.7)
        };
        self.clear[side] += (to - self.clear[side]) * k;
        let (elbow, wrist) = arm(out + self.clear[side]);
        Goal {
            wrist,
            pole: elbow - (shoulder + wrist) * 0.5,
            hand: None,
        }
    }

    /// The wrist of a hanging hand against the forearm: bent a little to the palm and turned a
    /// little inwards, trailing behind the swing.
    fn hang_of_hand(&self, ch: &Character, side: usize, car: &Carriage) -> Quat {
        let s = SIDE[side];
        let axis = (ch.joints[ch.body.hand[side]].rest - ch.joints[ch.body.fore[side]].rest)
            .normalize_or(Vec3::X * s);
        let bend = 9.0 + (car.wrist(side) - 9.0) * car.walk;
        Quat::from_axis_angle(
            axis,
            (s * 14.0 * (1.0 - car.key.fist * car.walk)).to_radians(),
        ) * Quat::from_rotation_y(s * bend.to_radians())
    }

    fn relaxed_hand(
        &self,
        ch: &Character,
        side: usize,
        shoulder: Vec3,
        g: &Goal,
        car: &Carriage,
    ) -> Quat {
        let rig = &ch.rig;
        let (el, wr, _) = two_bone(shoulder, rig.upper_arm, rig.forearm, g.wrist, g.pole);
        (arm_rotations(ch, side, shoulder, el, wr, g.pole).1 * self.hang_of_hand(ch, side, car))
            .normalize()
    }

    /// Where the arm goes in a way of standing; `None` where it just hangs.
    fn stance_goal(&self, ch: &Character, w: Stance, side: usize, joints: &[Xf]) -> Option<Goal> {
        let s = SIDE[side];
        let b = &ch.body;
        let mid = (joints[b.thigh[0]].p + joints[b.thigh[1]].p) * 0.5;
        let r = joints[b.hips].r;
        let k = ch.rig.leg() / 0.94;
        let goal = |at: Vec3, pole: Vec3, dir: Vec3, palm: Vec3| {
            Some(Goal {
                wrist: mid + r * at * k,
                pole: r * pole,
                hand: Some(hand_to(side, r * dir, r * palm)),
            })
        };
        match w {
            Stance::HandOnHip(on) if on != side => None,
            Stance::Hang => None,
            Stance::Folded(outside) => {
                // (as in `idle_arms_crossed`, seen from the chest: the outer forearm low and far in
                // front, the inner one high and near, the hands under the other arm)
                let c = &joints[b.chest];
                let of = |at: [f32; 3], pole: [f32; 3], dir: [f32; 3], palm: [f32; 3]| {
                    let v = |a: [f32; 3]| c.r * Vec3::new(a[0] * s, a[1], a[2]);
                    Some(Goal {
                        wrist: c.p + v(at) * k,
                        pole: v(pole),
                        hand: Some(hand_to(side, v(dir), v(palm))),
                    })
                };
                if outside == side {
                    of(
                        [-0.024, 0.282, -0.009],
                        [1.07, 0.08, -1.44],
                        [-0.87, 0.18, 0.06],
                        [-0.15, -0.92, 0.3],
                    )
                } else {
                    of(
                        [-0.004, 0.226, 0.189],
                        [1.06, 0.46, -0.48],
                        [-1.15, -0.37, 0.06],
                        [0.1, -1.0, 0.44],
                    )
                }
            }
            Stance::HandOnHip(_) | Stance::BothOnHips => goal(
                Vec3::new(s * 0.272, -0.02, 0.15),
                Vec3::new(s, -0.5, 0.0),
                Vec3::new(-s * 0.7, 0.42, -0.58),
                Vec3::new(-s * 0.62, -0.05, -0.75),
            ),
            Stance::Clasped => goal(
                Vec3::new(s * 0.142, 0.232 + 0.012 * s, 0.03 + 0.014 * s),
                Vec3::new(s, -0.45, -0.4),
                Vec3::new(-s * 0.84, 0.05, -0.52),
                Vec3::new(-s * 0.2, -0.97, -0.1),
            ),
        }
    }

    /// How far an arm has come from one way of standing to the next: of two folded arms the one
    /// that lies inside is there first and leaves last.
    fn arrived(&self, side: usize) -> f32 {
        let (into, out) = (self.to, self.from);
        let early = match (into, out) {
            (Stance::Folded(outside), _) => outside != side,
            (_, Stance::Folded(outside)) => outside == side,
            _ => return smoothstep(0.0, 1.0, self.mix),
        };
        if early {
            smoothstep(0.0, 0.7, self.mix)
        } else {
            smoothstep(0.3, 1.0, self.mix)
        }
    }

    /// The arm that does not swing on her way: bent, the hand before the waist, giving a little
    /// with every step.
    fn at_the_waist(&self, ch: &Character, car: &Carriage, side: usize, joints: &[Xf]) -> Goal {
        let s = SIDE[side];
        let (hips, r) = (joints[ch.body.hips].p, heading(joints[ch.body.chest].r));
        let k = ch.rig.leg() / 0.94;
        let give = car.arm(side).0 * 0.0007;
        Goal {
            wrist: hips + r * Vec3::new(s * 0.235, 0.15 + give, 0.175 - give * 0.4) * k,
            pole: r * Vec3::new(s, -0.55, -0.3),
            hand: Some(hand_to(
                side,
                r * Vec3::new(-s * 0.36, 0.84, -0.36),
                r * Vec3::new(-s * 0.7, -0.15, -0.66),
            )),
        }
    }

    /// The pose's own record of the joints brought up to what was made of it.
    fn report(&self, ch: &Character, posed: &mut Posed, joints: &[Xf], ankles: &[Vec3; 2]) {
        let b = &ch.body;
        let bone = |k: usize| {
            Affine3A::from_rotation_translation(
                joints[k].r,
                joints[k].p - joints[k].r * ch.joints[k].rest,
            )
        };
        posed.bones[HIP] = bone(b.hips);
        posed.bones[MAIN] = bone(b.chest);
        posed.bones[HEAD] = bone(b.head);
        posed.neck = joints[b.neck].p;
        for side in 0..2 {
            posed.bones[THIGH[side]] = bone(b.thigh[side]);
            posed.bones[SHIN[side]] = bone(b.shin[side]);
            posed.bones[FOOT[side]] = bone(b.tip[side]);
            posed.bones[TOE[side]] = bone(b.tip[side]);
            posed.bones[UPPER[side]] = bone(b.upper[side]);
            posed.bones[FORE[side]] = bone(b.fore[side]);
            posed.bones[HAND[side]] = bone(b.hand[side]);
            posed.hip[side] = joints[b.thigh[side]].p;
            posed.knee[side] = joints[b.shin[side]].p;
            posed.ankle[side] = joints[b.tip[side]].p;
            posed.elbow[side] = joints[b.fore[side]].p;
            posed.wrist[side] = joints[b.hand[side]].p;
            posed.leg_miss[side] = (posed.ankle[side] - ankles[side]).length();
            posed.sole[side] = joints[b.tip[side]]
                .point(ch.end(b.tip[side]) - ch.joints[b.tip[side]].rest)
                .z;
        }
    }
}

/// The hand turned so that its knuckles lie towards `dir` from the wrist and its palm faces
/// `palm`.
pub(super) fn hand_to(side: usize, dir: Vec3, palm: Vec3) -> Quat {
    Quat::from_mat3a(&bone_rot(
        Vec3::X * SIDE[side],
        Vec3::NEG_Z,
        dir.normalize_or(Vec3::Y),
        palm.normalize_or(Vec3::NEG_Z),
    ))
    .normalize()
}

/// Upper arm and forearm turned from their rest directions onto the solved arm: the elbow is a
/// hinge that opens forward at rest.
fn arm_rotations(
    ch: &Character,
    side: usize,
    shoulder: Vec3,
    elbow: Vec3,
    wrist: Vec3,
    pole: Vec3,
) -> (Quat, Quat) {
    let rest = |k: usize| ch.joints[k].rest;
    let b = &ch.body;
    let a = (elbow - shoulder).normalize_or(Vec3::NEG_Z);
    let c = (wrist - elbow).normalize_or(Vec3::NEG_Z);
    let mut front = c - a * a.dot(c);
    if front.length_squared() < 1e-6 {
        front = -(pole - a * a.dot(pole));
    }
    let front = front.normalize_or(Vec3::Y);
    let bend = a.dot(c).clamp(-1.0, 1.0).acos();
    let fore = front * bend.cos() - a * bend.sin();
    let a0 = rest(b.fore[side]) - rest(b.upper[side]);
    let c0 = rest(b.hand[side]) - rest(b.fore[side]);
    (
        Quat::from_mat3a(&bone_rot(a0, Vec3::Y, a, front)).normalize(),
        Quat::from_mat3a(&bone_rot(c0, Vec3::Y, c, fore)).normalize(),
    )
}

/// The part of `q` that turns about `axis`.
fn twist_about(q: Quat, axis: Vec3) -> Quat {
    let v = axis * Vec3::new(q.x, q.y, q.z).dot(axis);
    let t = Quat::from_xyzw(v.x, v.y, v.z, q.w);
    if t.length_squared() < 1e-8 {
        return Quat::IDENTITY;
    }
    let t = t.normalize();
    if t.w < 0.0 { -t } else { t }
}
