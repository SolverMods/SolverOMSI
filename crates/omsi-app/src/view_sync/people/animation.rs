//! Opt-in restoration of the earlier procedural human poses.
//! Keep the original OMSI animation as the default for compatibility and A/B testing.

use super::*;
use glam::{Affine3A, Vec3};
use omsi_sim::human::{Pose, PoseInput, SLOTS};
use omsi_sim::people::{BusId, PoseFacts};

pub(super) mod floor;

fn is_procedural_mode(value: &str) -> bool {
    matches!(value.to_ascii_lowercase().as_str(), "procedural" | "enhanced" | "1")
}

pub(super) fn enabled() -> bool {
    // Read once per game session (PeopleView::new), not once per process: on Android
    // another game is started in the launcher's existing process.
    let mode = omsi_cfg::flags::OMSI_PAX_ANIMATION.live_var()
        .unwrap_or_else(|_| crate::settings::Settings::load().passenger_animation);
    is_procedural_mode(&mode)
}

/// Whether a place that moved by `step` (m) within `dt` was put there rather than walked
/// there. What an avatar's own speed (`pace`, m/s) accounts for is its walk: running, the
/// player's figure goes more than a leap's 0.1 m from one picture to the next below some 40
/// pictures a second, and drawn as a glide it fell behind its own place and the camera.
fn leapt(step: f32, pace: Option<f32>, dt: f32) -> bool {
    let walked = pace.map_or(0.0, |v| 1.5 * v * dt);
    (0.1 + walked..3.0).contains(&step)
}

/// The previous foot-planted / IK pose system, driven by the current people's state (as
/// the frame has it: `PersonFrame::facts`). This changes only how bodies are skinned,
/// never boarding, movement or ticket logic. `st`: the person as drawn (the pose's own
/// state, the ankles for `OMSI_TRACE_PAX`).
pub(super) fn bones(p: &PersonFrame, ty: &omsi_sim::human::HumanType, st: &mut PersonView, dt: f32, world: &World, buses: &HashMap<BusId, &omsi_sim::people::cabin::BusNow>) -> [Affine3A; SLOTS] {
    let (origin, heading, frame) = match p.place {
        Place::Ground => (p.position, p.heading, 0),
        Place::Bus(bus, at) => {
            let frame = match bus {
                BusId::Player => 1,
                BusId::Ai(id) => id.wrapping_add(2),
            };
            (at.as_dvec3(), p.lheading, frame)
        }
    };
    let PoseFacts { activity, mut seat, reach, mut floor_lift, hold, mut seated_level } = p.facts;
    let bus = match p.place {
        Place::Bus(id, _) => buses.get(&id).copied(),
        Place::Ground => None,
    };
    // The player's own figure on a passenger's seat: an avatar has no passenger's state to
    // tell the seat's height, so the seat it was put on is found again - the one whose
    // [passpos] is the figure's [seatheight] over its place.
    if let (true, None, Some(b), Place::Bus(_, at)) = (activity == omsi_sim::human::Activity::Sit, seat, bus, p.place) {
        let hip = at + Vec3::Z * ty.def.seat_height;
        let near = b.cabin.seats.iter().filter(|s| s.seated)
            .map(|s| (s.pos.distance_squared(hip), s))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((d, s)) = near.filter(|(d, _)| *d < 0.25) {
            let _ = d;
            let (at_seat, lift) = omsi_sim::people::pose_facts::seated_pose(ty.def.seat_height, s.height, ty.rig.seat_front(), ty.rig.seat_lift);
            seat = Some(at_seat);
            floor_lift = lift;
            seated_level = Some((ty.def.seat_height - s.height) as f64);
        }
    }
    // The place jumps within the bus where Omsi.exe puts a passenger straight onto the seat
    // from the aisle's nearest point (0.7 - 1.9 m): drawn as a glide at a walking pace, the
    // feet stepping along under the body, while the pose sits down - the person popped onto
    // the seat before.
    let origin = {
        // (in f64: the ground's places are world coordinates, far too large for an f32)
        // (on the ground as well: where the bus comes and the waiting take their way to the
        // door, their places jump a little; and from the ground into the bus, compared in
        // the world where they were drawn last - the bus stands then)
        // (a jump is the place's own, frame to frame: walking moves it by a few centimetres;
        // across the floor only - its height the floor and the seat's anchor decide, which
        // the pose follows by itself)
        match st.last_place {
            Some((f, last)) if f == frame => {
                let jump = ((last - origin).as_vec3()) * glam::Vec3::new(1.0, 1.0, 0.0);
                if leapt(jump.length(), p.puppet.then_some(p.vel.length() as f32), dt) {
                    st.glide += jump;
                }
            }
            Some(_) => {
                let drawn = match bus {
                    Some(b) => b.to_local(st.last_world) - origin.as_vec3(),
                    None => (st.last_world - origin).as_vec3(),
                } * glam::Vec3::new(1.0, 1.0, 0.0);
                st.glide = if drawn.length() < 3.0 { drawn } else { glam::Vec3::ZERO };
            }
            None => st.glide = glam::Vec3::ZERO,
        }
        st.last_place = Some((frame, origin));
        let len = st.glide.length();
        if len > 0.0 {
            st.glide *= ((len - 1.2 * dt) / len).max(0.0);
        }
        st.glide_world = match bus {
            Some(b) => b.world(origin.as_vec3() + st.glide) - b.world(origin.as_vec3()),
            None => st.glide.as_dvec3(),
        };
        st.last_world = p.position + st.glide_world;
        origin + st.glide.as_dvec3()
    };
    // A seated renderer anchor is [passpos] - human [seatheight], not the floor.
    let level = match seated_level {
        Some(lift) => origin.z + lift,
        None => origin.z,
    };
    let sample = |at| floor::sample(world, bus, at, level);
    // (seated: the pelvis where the original seated pose has it - on a bus seat and on a
    // stop's bench alike - in the pose's frame, which stands `floor_lift` higher)
    let seat_pelvis = seat.map(|_| {
        let b = omsi_sim::human::slots_from_omsi(&p.anim.bones(&p.ty.omsi));
        let r = &p.ty.rig;
        let mid = (b[0].transform_point3(r.hip[0]) + b[1].transform_point3(r.hip[1])) * 0.5;
        mid + (r.pelvis - (r.hip[0] + r.hip[1]) * 0.5) - Vec3::Z * floor_lift
    });
    let input = PoseInput {
        activity,
        // The simulation's renderer still places a seated person at hip - model height.
        // The IK foot floor is hip - physical seat height, which can be higher.
        origin: origin + glam::DVec3::Z * floor_lift as f64,
        heading,
        frame,
        velocity: p.vel,
        seat,
        seat_pelvis,
        reach,
        hold,
        floor: Some(&sample),
        ..PoseInput::default()
    };
    let seed = p.id;
    st.clip_t += dt;
    let clip_t = st.clip_t;
    let pose = st.procedural.get_or_insert_with(|| Pose::new(seed));
    if ty.tail.is_some() {
        // the player's own figure: the ways of standing that suit it (`J_IDLE=<way>`: one
        // alone, for pictures), changed more often than a passenger changes theirs
        use omsi_sim::human::Idle;
        static MASK: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
        let mask = *MASK.get_or_init(|| match std::env::var("J_IDLE").ok().and_then(|n| Idle::by_name(&n)) {
            Some(i) => i.bit(),
            None => Idle::Hang.bit() | Idle::HandOnHip.bit(),
        });
        pose.allow_idles(mask, 0.4);
        // seated, the tail lies in the lap: the hands on it, apart (they are large and
        // the hips narrow - on the thighs' middle they crossed)
        if let Some(t) = ty.tail.as_ref() {
            pose.lap_shift = Vec3::new(0.075, -0.12, t.thigh_r + 2.0 * t.radius + 0.04 - 0.11 * ty.rig.scale);
        }
    }
    pose.advance(&ty.rig, &input, dt);
    let mut posed = pose.bones(&ty.rig);
    super::avatars::clip_pose(p.id, ty, pose, clip_t, &mut posed);
    // Shift the local pose back to the renderer's original anchor; no game logic moves.
    if floor_lift != 0.0 {
        let lift = Affine3A::from_translation(Vec3::Z * floor_lift);
        for bone in &mut posed.bones {
            *bone = lift * *bone;
        }
        posed.ankle = posed.ankle.map(|a| lift.transform_point3(a));
    }
    if ty.tail.is_some() && ty.figure.is_some() {
        on_spikes(p, ty, st, &input, dt, &mut posed);
    }
    // OMSI_TRACE_PAX records the deformed ankles rather than the untouched spawn markers.
    st.ankles = posed.ankle;
    posed.bones
}

/// The player's own drone walks its own way (`omsi_sim::human::drone`); `posed` - a person's
/// pose, which it takes for sitting - becomes what it does now.
fn on_spikes(p: &PersonFrame, ty: &omsi_sim::human::HumanType, st: &mut PersonView, input: &PoseInput, dt: f32, posed: &mut omsi_sim::human::Posed) {
    use omsi_sim::human::drone::{self, Act, BodyCue, Drone, PlayerFoot};
    use omsi_sim::human::hands::HandShape;
    let sat = st.procedural.as_ref().map_or(0.0, Pose::sit_amount);
    let down = input.activity == omsi_sim::human::Activity::Sit || sat > 0.30;
    let was = st.seated_mix;
    st.seated_mix = (was + if down { dt } else { -dt } / 0.32).clamp(0.0, 1.0);
    if st.drone.is_none() {
        // (just come: as it is, not on its way there)
        st.seated_mix = if down { 1.0 } else { 0.0 };
    }
    let mut drone = st.drone.take().unwrap_or_else(|| Drone::new(p.id));
    st.cue = BodyCue { act: Act::Sit, hands: [HandShape::Rest; 2], ..Default::default() };
    if st.seated_mix < 1.0 {
        if was >= 1.0 {
            drone.reset();
        }
        // (its velocity is the world's; aboard, the pose is in the bus's frame)
        let turn = (p.heading - input.heading).to_radians();
        let (s, c) = turn.sin_cos();
        let velocity = match p.place {
            Place::Ground => p.vel,
            Place::Bus(..) => glam::DVec2::new(p.vel.x * c - p.vel.y * s, p.vel.x * s + p.vel.y * c),
        };
        // (the eyes first, then the head, the trunk last)
        drone.look_round(st.alive.as_ref().map_or(0.0, |a| a.trunk_turn()));
        drone.advance(&ty.rig, &PoseInput { velocity, ..*input }, &PlayerFoot::of(p.id), dt);
        let own = drone.bones(&ty.rig);
        if own.ok {
            if st.seated_mix <= 0.0 {
                *posed = own;
            } else {
                posed.bones = drone::mix_bones(&ty.rig, &own.bones, &posed.bones, st.seated_mix);
            }
        }
        if st.seated_mix < 0.5 {
            st.cue = drone.cue();
        }
    }
    st.drone = Some(drone);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enhanced_pose_requires_explicit_opt_in() {
        assert!(!is_procedural_mode(""));
        assert!(!is_procedural_mode("original"));
        assert!(!is_procedural_mode("0"));
        assert!(is_procedural_mode("procedural"));
        assert!(is_procedural_mode("enhanced"));
        assert!(is_procedural_mode("ENHANCED"));
        assert!(is_procedural_mode("1"));
    }

    #[test]
    fn a_run_is_no_leap_at_any_frame_rate() {
        for fps in [5.0, 12.0, 24.0, 30.0, 41.0, 60.0, 144.0] {
            let dt = 1.0f32 / fps;
            for v in [1.45f32, 4.2] {
                assert!(!leapt(v * dt, Some(v), dt), "{v} m/s at {fps}");
            }
            // put onto a seat from the aisle: a leap still, the avatar's as well
            assert!(leapt(1.2, None, dt) && leapt(1.2, Some(0.0), dt));
        }
        assert!(!leapt(0.05, None, 0.016) && !leapt(9.0, Some(0.0), 0.016));
    }
}
