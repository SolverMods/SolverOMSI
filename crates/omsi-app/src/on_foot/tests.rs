//! Tests of walking: steps, slopes, kneeling and the cab's sound.

use super::*;

pub(crate) fn walker() -> OnFoot {
    OnFoot {
        pos: DVec3::ZERO,
        heading: 0.0,
        vel: DVec2::ZERO,
        lift: 0.0,
        vz: 0.0,
        seat: None,
        inside: None,
        cam: FootCam::First,
        character: false,
        orbit: orbit::Orbit::new(orbit::USUAL),
        wheel_rest: 0.0,
        yaw: 0.0,
        pitch: 0.0,
        eye: None,
        eye_yaw: 0.0,
        lag: DVec3::ZERO,
        settle: 0.0,
        view_before: "driver".into(),
        kind: 0,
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

/// Each kind of figure has its own cameras from outside: asked for the other's it takes its own,
/// and one changed for the other on the way is seen from outside still.
#[test]
fn a_figure_changed_on_foot_keeps_a_camera_of_its_own() {
    let mut f = walker();
    f.see_from(FootCam::Third);
    assert_eq!(f.cam, FootCam::Third);
    f.orbit.lock = true;
    f.change_figure(3, true);
    assert!((f.kind, f.character, f.cam) == (3, true, FootCam::Behind) && !f.orbit.lock);
    assert_eq!((f.pace(false), f.pace(true)), (CHARACTER_WALK, CHARACTER_RUN));
    f.see_from(FootCam::Front);
    assert_eq!(f.cam, FootCam::Front);
    f.see_from(FootCam::Third);
    assert_eq!(f.cam, FootCam::Behind);
    f.change_figure(1, false);
    assert_eq!((f.kind, f.character, f.cam), (1, false, FootCam::Third));
    assert_eq!((f.pace(false), f.pace(true)), (WALK, RUN));
    // out of the eyes, or with the free camera, the view stays
    for cam in [FootCam::First, FootCam::Free] {
        f.see_from(cam);
        f.change_figure(3, true);
        assert_eq!(f.cam, cam);
        f.change_figure(1, false);
        assert_eq!(f.cam, cam);
    }
    // and the next walk starts from outside or out of the eyes as the last one was seen
    for (cam, character, starts) in [
        (FootCam::Third, true, FootCam::Behind),
        (FootCam::Third, false, FootCam::Third),
        (FootCam::First, true, FootCam::First),
        (FootCam::First, false, FootCam::First),
    ] {
        let mut last = walker();
        last.see_from(FootCam::Free);
        last.see_from(cam);
        let mut next = walker();
        next.character = character;
        next.start_view();
        assert_eq!(next.cam, starts);
    }
}

/// Getting back into the bus after a walk restores the cab's angle and zoom, while taking
/// the wheel of a *different* placed bus starts that bus with its own camera state (#3922).
/// The test goes through the callers the fix changes, so a reset added back into either of
/// them makes it fail.
#[test]
fn reboarding_restores_the_look_but_a_new_bus_starts_fresh() {
    use clap::Parser;

    let mut app = crate::assemble_app(crate::Args::parse_from(["openomsi"]), Default::default());
    let new_bus = || {
        crate::spawn::test_player(
            crate::schedule::tests::script_test_vehicle("", "", ""),
            vec![],
        )
    };
    app.player = Some(new_bus());
    app.session.placed.push(new_bus());
    app.view = "driver".into();
    app.cam.look = (25.0, -8.0);
    app.cam.look_smooth = (25.0, -8.0);
    app.cam.look_view = "driver#0".into();
    app.cam.view_zoom.insert("driver".into(), 0.7);
    app.cam.cam_zooms.insert("driver#0".into(), 0.7);

    // Walking puts the cab's angle aside; the walker looks straight ahead meanwhile.
    app.session.on_foot = Some(walker());
    app.view = "foot".into();
    crate::app_impl::sync_view_look(&mut app.cam, &app.view, app.player.as_ref());
    assert_eq!(app.cam.look, (0.0, 0.0));

    {
        let mut player = crate::app::PlayerPart {
            player: &mut app.player,
            placed: &mut app.session.placed,
            seat_bus: &mut app.session.seat_bus,
            safe_pose: &mut app.session.safe_pose,
            safe_age: &mut app.session.safe_age,
            pumping: &mut app.session.pumping,
        };
        let mut people = crate::app::PeoplePart {
            humans: &mut app.session.humans,
            humans_populate_t: &mut app.session.humans_populate_t,
            on_foot: &mut app.session.on_foot,
        };
        let mut view = crate::app::ViewPart {
            camera: &mut app.camera,
            cam: &mut app.cam,
            view: &mut app.view,
        };
        let mut ui = crate::app::UiPart {
            ui: &mut app.ui,
            photo: &mut app.photo,
            photo_settings: &mut app.photo_settings,
            devtools: &mut app.devtools,
            service_msg: &mut app.service_msg,
        };
        super::sit_at_the_wheel(&mut people, &mut view, &mut ui, &player);
    }
    assert_eq!(app.view, "driver");
    assert_eq!(app.cam.look, (25.0, -8.0), "the cab angle comes back");
    assert_eq!(app.cam.view_zoom.get("driver"), Some(&0.7), "and its zoom");

    // Taking the other bus is a vehicle change: it must not inherit the first bus's look.
    app.cam.look = (25.0, -8.0);
    app.cam.look_view = "driver#0".into();
    app.cam.view_zoom.insert("driver".into(), 0.7);
    {
        let mut player = crate::app::PlayerPart {
            player: &mut app.player,
            placed: &mut app.session.placed,
            seat_bus: &mut app.session.seat_bus,
            safe_pose: &mut app.session.safe_pose,
            safe_age: &mut app.session.safe_age,
            pumping: &mut app.session.pumping,
        };
        let mut people = crate::app::PeoplePart {
            humans: &mut app.session.humans,
            humans_populate_t: &mut app.session.humans_populate_t,
            on_foot: &mut app.session.on_foot,
        };
        let mut view = crate::app::ViewPart {
            camera: &mut app.camera,
            cam: &mut app.cam,
            view: &mut app.view,
        };
        let mut ui = crate::app::UiPart {
            ui: &mut app.ui,
            photo: &mut app.photo,
            photo_settings: &mut app.photo_settings,
            devtools: &mut app.devtools,
            service_msg: &mut app.service_msg,
        };
        super::take_placed(
            0,
            &mut player,
            &mut people,
            &mut view,
            &mut ui,
            &app.sound,
            &app.settings,
        );
    }
    assert_eq!(
        app.cam.look,
        (0.0, 0.0),
        "the new bus starts straight ahead"
    );
    assert_eq!(app.cam.look_smooth, (0.0, 0.0));
    assert!(!app.cam.view_looks.keys().any(|k| k.starts_with("driver#")));
    assert_eq!(app.cam.view_zoom.get("driver"), None);
}

/// The bus's sound fades in as the eyes come in through its wall, inside its box (and
/// a coupled part's), and not at all from outside.
#[test]
fn the_cab_is_heard_by_how_far_in_the_eyes_are() {
    let mut def = omsi_vehicle::Vehicle::default();
    def.bounding_box = Some([2.5, 12.0, 3.0, 0.0, -0.5, 1.5]);
    let ty = Arc::new(omsi_sim::VehicleType {
        def,
        model: Default::default(),
        model_dir: Default::default(),
        program: Arc::new(omsi_script::compile(&Default::default())),
        meshes: Vec::new(),
        lod_meshes: Vec::new(),
        paint_schemes: Vec::new(),
        texchanges: Vec::new(),
        wheel_meshes: Vec::new(),
        suspension_axles: Vec::new(),
        missing_packs: Vec::new(),
        mesh_bounds: Vec::new(),
        mesh_boxes: Vec::new(),
    });
    let mut v = omsi_sim::VehicleInstance::new(ty, omsi_sim::VehicleHost::new(Default::default()));
    v.position = DVec3::new(1200.0, -300.0, 40.0);
    v.heading = 30.0;
    let bb = v.ty.def.bounding_box.expect("a bounding box");
    let xf = v.world_transform();
    let at = |x: f32, y: f32| xf.transform_point3(glam::Vec3::new(x, y, bb[5])).as_dvec3();
    let wall = bb[3] + bb[0] * 0.5;
    assert_eq!(
        super::inside_amount(&v, at(wall + 1.0, bb[4])),
        0.0,
        "outside"
    );
    assert_eq!(super::inside_amount(&v, at(bb[3], bb[4])), 1.0, "the aisle");
    let half = super::inside_amount(&v, at(wall - super::CAB_SOUND_DEPTH * 0.5, bb[4]));
    assert!((half - 0.5).abs() < 0.02, "{half}");
}

/// Walking north up made-up ground: a 12 cm kerb is a step; a 55 degree embankment is
/// climbed one step high however finely it is walked; a 20 degree path all the way.
#[test]
fn embankments_stop_a_step_above_the_footing() {
    let kerb = |_: f64, y: f64| Some(if y >= 0.0 { 0.12 } else { 0.0 });
    assert!(
        ground_gradient(kerb, DVec2::new(3.0, 0.02), 0.12) <= MAX_WALK_GRADIENT,
        "a kerb is no embankment"
    );
    let slope = |deg: f64| move |_: f64, y: f64| Some(y.max(0.0) * deg.to_radians().tan());
    let walk_north = |ground: &dyn Fn(f64, f64) -> Option<f64>| {
        let (mut y, mut z) = (-0.8, 0.0);
        let mut footing = 0.0;
        for _ in 0..1000 {
            let next = DVec2::new(3.0, y + 0.005);
            let g = ground(next.x, next.y).unwrap();
            let gradient = ground_gradient(ground, next, g);
            if g - z > STEP || too_steep_to_climb(g, gradient, footing) {
                return z;
            }
            if gradient <= MAX_WALK_GRADIENT {
                footing = g;
            }
            (y, z) = (next.y, g);
        }
        z
    };
    let embankment = walk_north(&slope(55.0));
    // (its foot, within the half span the gradient is taken over, still gives footing)
    let foot_allowance = GRADIENT_HALF_SPAN * 55f64.to_radians().tan();
    assert!(
        embankment > STEP && embankment < STEP + foot_allowance,
        "climbed to {embankment:.2} m"
    );
    assert!(walk_north(&slope(20.0)) > 1.5, "the path");
}

/// C kneels: the eyes go down to about a metre over a moment (a picture from below,
/// #1148), the walk becomes a shuffle, and C again stands up; not on a seat.
#[test]
fn kneeling_lowers_the_eyes_and_slows_the_walk() {
    let mut f = walker();
    assert_eq!(f.eye_drop(), DVec3::ZERO);
    assert_eq!(f.pace(false), WALK);
    assert!(f.toggle_kneel() && f.kneel);
    f.ease_crouch(0.05);
    assert!(f.crouch > 0.2 && f.crouch < 0.9, "{}", f.crouch);
    for _ in 0..60 {
        f.ease_crouch(1.0 / 60.0);
    }
    assert_eq!(f.crouch, 1.0);
    assert_eq!(f.eye_drop().z, -KNEEL_DROP);
    assert_eq!((f.pace(false), f.pace(true)), (KNEEL_WALK, KNEEL_WALK));
    assert!(f.toggle_kneel() && !f.kneel);
    for _ in 0..60 {
        f.ease_crouch(1.0 / 60.0);
    }
    assert_eq!(f.eye_drop(), DVec3::ZERO);
    assert_eq!(f.pace(true), RUN);
    // (seated: nothing to kneel on)
    f.seat = Some((BusId::Player, 3));
    assert!(!f.toggle_kneel() && !f.kneel);
}

#[test]
fn an_ai_bus_is_ridden_from_its_inside_but_not_with_the_free_camera() {
    let mut f = walker();
    assert_eq!(f.ridden_ai(), None);
    f.inside = Some((BusId::Ai(7), glam::Vec3::ZERO));
    assert_eq!(f.ridden_ai(), Some(7));
    f.inside = None;
    f.seat = Some((BusId::Ai(7), 2));
    assert_eq!(f.ridden_ai(), Some(7), "seated");
    f.cam = FootCam::Third;
    assert_eq!(f.ridden_ai(), Some(7), "seen from outside the walker, inside the bus");
    f.cam = FootCam::Free;
    assert_eq!(f.ridden_ai(), None, "the free camera flies outside");
    f.cam = FootCam::First;
    f.settle = 0.5;
    assert_eq!(f.ridden_ai(), None, "still settling");
    f.settle = 0.0;
    f.seat = None;
    f.transit = Some(Transit::walk(
        DVec3::ZERO,
        DVec3::X,
        Some((BusId::Ai(7), glam::Vec3::ZERO)),
    ));
    assert_eq!(f.ridden_ai(), Some(7), "walking up the aisle");
    f.transit = Some(Transit::walk(DVec3::ZERO, DVec3::X, None));
    assert_eq!(f.ridden_ai(), None, "stepping out");
    f.transit = None;
    f.seat = Some((BusId::Player, 2));
    assert_eq!(f.ridden_ai(), None, "the own bus");
}

#[test]
fn the_walker_gets_up_to_pace_and_stops_over_steps_not_at_once() {
    let mut v = DVec2::ZERO;
    let want = DVec2::new(0.0, 1.4);
    // not at pace after a tenth of a second, at pace within half a second
    v = approach_velocity(v, want, 0.1, true);
    assert!(v.y > 0.2 && v.y < 0.5, "{v:?}");
    for _ in 0..40 {
        v = approach_velocity(v, want, 0.01, true);
    }
    assert!((v - want).length() < 1e-9);
    // stopping from a run takes more than a frame and less than a second
    let mut v = DVec2::new(0.0, 3.8);
    v = approach_velocity(v, DVec2::ZERO, 0.016, true);
    assert!(v.y > 3.5);
    for _ in 0..60 {
        v = approach_velocity(v, DVec2::ZERO, 1.0 / 60.0, true);
    }
    assert_eq!(v, DVec2::ZERO);
}

#[test]
fn a_turn_is_a_curve_with_no_speed_lost_to_a_snap() {
    // from walking north to walking east: the speed dips but never jumps
    let mut v = DVec2::new(0.0, 1.4);
    let want = DVec2::new(1.4, 0.0);
    let mut last = v;
    for _ in 0..200 {
        v = approach_velocity(v, want, 1.0 / 120.0, true);
        assert!((v - last).length() <= 6.5 / 120.0 + 1e-9);
        last = v;
    }
    assert!((v - want).length() < 1e-9);
}

#[test]
fn g_on_foot_sits_down_unless_it_is_the_get_up_chord() {
    use omsi_content::input::{KEY_CTRL, KEY_SHIFT};
    let bind = |modifier| {
        vec![omsi_content::KeyBinding {
            action: "get_up".into(),
            scan_code: 34,
            modifier,
        }]
    };
    let default = bind(KEY_CTRL | KEY_SHIFT);
    assert!(
        super::get_up_chord(&default, true, true),
        "Ctrl+Shift+G steps out"
    );
    assert!(
        !super::get_up_chord(&default, false, true),
        "Shift+G while running sits down"
    );
    assert!(!super::get_up_chord(&default, true, false));
    assert!(!super::get_up_chord(&default, false, false));
    assert!(
        super::get_up_chord(&bind(KEY_CTRL), true, false),
        "moved to Ctrl+G"
    );
    assert!(
        !super::get_up_chord(&[], true, true),
        "unbound: the walker keeps G"
    );
}

#[test]
fn foot_key_keeps_screenshot_chord_and_rebound_pause() {
    let mut app = crate::assemble_app(
        <crate::cli::Args as clap::Parser>::parse_from(["openomsi"]),
        Default::default(),
    );
    app.session.on_foot = Some(walker());
    let f6_scan = omsi_input::keys::dik_code(KeyCode::F6).unwrap();
    app.input
        .game_keys
        .retain(|b| !b.action.eq_ignore_ascii_case("sim_pause"));
    app.input.game_keys.push(omsi_content::KeyBinding {
        action: "sim_pause".into(),
        scan_code: f6_scan,
        modifier: 0,
    });
    assert!(!app.foot_key(KeyCode::KeyP, true, false, true, true));
    assert!(app.foot_key(KeyCode::KeyP, true, false, false, false));
    assert!(!app.foot_key(KeyCode::F6, true, false, false, false));
}

#[test]
fn touch_sit_is_only_offered_standing_inside_a_bus() {
    let mut f = walker();
    assert!(!f.can_touch_sit());
    f.inside = Some((BusId::Player, glam::Vec3::ZERO));
    assert!(f.can_touch_sit());
    f.seat = Some((BusId::Player, 0));
    assert!(!f.can_touch_sit());
    f.seat = None;
    f.cam = FootCam::Free;
    assert!(!f.can_touch_sit());
    f.cam = FootCam::Third;
    assert!(f.can_touch_sit());
    f.cam = FootCam::First;
    f.transit = Some(Transit::walk(DVec3::ZERO, DVec3::X, None));
    assert!(!f.can_touch_sit());
}

/// The LAN walker position must follow the bus, not the old boarding point.
#[test]
fn walker_pose_follows_moving_bus() {
    use omsi_sim::people::cabin::{BusNow, Cabin, Seat};
    use omsi_sim::people::pax::Takes;
    use omsi_sim::people::{PeopleSim, remote_bus_id};

    let mut app = crate::assemble_app(
        <crate::cli::Args as clap::Parser>::parse_from(["openomsi"]),
        Default::default(),
    );

    let owner = 7;
    let bus = BusId::Ai(remote_bus_id(owner));
    let local = glam::Vec3::new(0.5, 2.0, 1.0);

    let cabin = Arc::new(Cabin {
        data: Default::default(),
        graph: omsi_sim::crowd::PathGraph::new(vec![local], &[]),
        links: Vec::new(),
        link_pack: Vec::new(),
        step_packs: Vec::new(),
        entries: Vec::new(),
        exits: Vec::new(),
        desk: None,
        seats: vec![Seat {
            pos: local + glam::Vec3::Z * 0.45,
            floor: local,
            rot: 0.0,
            seated: true,
            height: 0.45,
            omsi_seat: 0,
            switch_var: None,
            taken_var: None,
            group: 0,
        }],
        parts: Vec::new(),
        groups: 1,
        point_group: vec![0],
        link_room: Vec::new(),
        routes: Vec::new(),
        stampers: Vec::new(),
        sale: None,
        money_point: None,
        money_var: None,
        change_point: None,
    });

    let mut people = PeopleSim::new(std::path::Path::new("/nonexistent"), 0);

    Arc::make_mut(&mut people.last_buses).push(BusNow {
        id: bus,
        cabin,
        pos: DVec3::ZERO,
        rot: glam::Mat4::IDENTITY,
        heading: 0.0,
        speed: 10.0,
        entry_open: Vec::new(),
        exit_open: Vec::new(),
        walk_open: None,
        interior: 0.0,
        air: Default::default(),
        half: DVec2::new(1.25, 6.0),
        centre: DVec2::ZERO,
        accel: DVec2::ZERO,
        trailers: Vec::new(),
        terminus: None,
        takes: Takes::Nobody,
        next_stop: None,
        places_off: Vec::new(),
        served: None,
        route: None,
    });

    app.session.humans = Some(crate::humans::Humans { sim: people });

    let mut f = walker();
    f.pos = local.as_dvec3();
    f.seat = Some((bus, 0));
    f.cam = FootCam::Free;
    app.session.on_foot = Some(f);

    let before = app.walker_pose().unwrap();
    assert_eq!(before.x, 0.5);

    // Move the remote bus without updating OnFoot::pos.
    let humans = app.session.humans.as_mut().unwrap();
    Arc::make_mut(&mut humans.sim.last_buses)[0].pos = DVec3::new(2000.0, 300.0, 10.0);

    let pose = app.walker_pose().unwrap();
    assert_eq!(pose.x, 2000.5);
    assert_eq!(pose.y, 302.0);
    assert_eq!(pose.z, 11.0);
    assert!(pose.seated);

    let aboard = pose.aboard.unwrap();
    assert_eq!(aboard.owner, owner);
    assert_eq!(aboard.seat, Some(0));

    // Standing inside the same moving bus must also work.
    let f = app.session.on_foot.as_mut().unwrap();
    f.seat = None;
    f.inside = Some((bus, local));

    let pose = app.walker_pose().unwrap();
    assert_eq!(pose.x, 2000.5);
    assert_eq!(pose.y, 302.0);
    assert_eq!(pose.z, 11.0);
    assert!(!pose.seated);

    let aboard = pose.aboard.unwrap();
    assert_eq!(aboard.owner, owner);
    assert_eq!(aboard.seat, None);

    // Without the bus snapshot, keep the original walker position.
    let humans = app.session.humans.as_mut().unwrap();
    Arc::make_mut(&mut humans.sim.last_buses).clear();

    let pose = app.walker_pose().unwrap();
    assert_eq!(pose.x, 0.5);
    assert_eq!(pose.y, 2.0);
    assert_eq!(pose.z, 1.0);

    // Walking outside must retain the original vertical offset.
    let f = app.session.on_foot.as_mut().unwrap();
    f.inside = None;
    f.lift = 0.25;

    let pose = app.walker_pose().unwrap();
    assert_eq!(pose.x, 0.5);
    assert_eq!(pose.y, 2.0);
    assert_eq!(pose.z, 1.25);
    assert!(pose.aboard.is_none());
}

// --- the view from outside, through the game's own keys, wheel and frame (no window)

const DT: f32 = 1.0 / 60.0;

/// The game with nobody at the wheel and the player on foot at the origin, facing north.
fn on_foot_app() -> crate::App {
    LAST_VIEW.set((None, orbit::USUAL));
    let mut app = crate::assemble_app(
        <crate::cli::Args as clap::Parser>::parse_from(["openomsi"]),
        Default::default(),
    );
    app.camera = Some(camera_at(DVec3::new(0.0, 0.0, 1.6)));
    app.start_on_foot(DVec3::ZERO, 0.0);
    frames(&mut app, 60);
    app
}

fn camera_at(position: DVec3) -> omsi_render::Camera {
    omsi_render::Camera {
        position,
        yaw: 0.0,
        pitch: 0.0,
        roll: 0.0,
        fov_deg: 60.0,
        near: 0.1,
        far: 1000.0,
    }
}

fn frames(app: &mut crate::App, n: usize) {
    for _ in 0..n {
        tick(&mut OnFootCx::of(&mut app.parts()), DT);
    }
}

fn key(app: &mut crate::App, code: KeyCode, down: bool) {
    if down {
        app.input.keys.insert(code);
    } else {
        app.input.keys.remove(&code);
    }
    let has = |k| app.input.keys.contains(&k);
    let (ctrl, shift) = (has(KeyCode::ControlLeft), has(KeyCode::ShiftLeft));
    app.foot_key(code, down, false, ctrl, shift);
}

fn foot(app: &crate::App) -> &OnFoot {
    app.session.on_foot.as_ref().unwrap()
}

/// From the camera to the walker, over the ground.
fn into_view(app: &crate::App) -> DVec2 {
    (foot(app).pos - app.camera.as_ref().unwrap().position).truncate().normalize()
}

fn facing(app: &crate::App) -> DVec2 {
    let h = foot(app).heading.to_radians();
    DVec2::new(h.sin(), h.cos())
}

fn walk(app: &mut crate::App, code: KeyCode) -> DVec2 {
    let from = foot(app).pos;
    key(app, code, true);
    frames(app, 40);
    let way = (foot(app).pos - from).truncate();
    key(app, code, false);
    frames(app, 40);
    way
}

#[test]
fn the_camera_goes_round_a_walker_who_stays_as_they_stand() {
    let mut app = on_foot_app();
    assert_eq!(foot(&app).cam, FootCam::Third, "a walk starts seen from outside");
    let (pos, heading) = (foot(&app).pos, foot(&app).heading);
    assert!(into_view(&app).dot(facing(&app)) > 0.99, "from behind at first");
    let mut seen = Vec::new();
    for _ in 0..36 {
        app.look_by(10.0, 0.0);
        frames(&mut app, 1);
        seen.push(into_view(&app).dot(facing(&app)));
        assert_eq!((foot(&app).pos, foot(&app).heading), (pos, heading));
    }
    assert!(seen.iter().any(|d| *d < -0.99), "from the front: {seen:?}");
    assert!(seen.iter().any(|d| d.abs() < 0.1), "from the side");
    // from above and from below, to the stops
    app.look_by(0.0, 500.0);
    frames(&mut app, 1);
    assert_eq!(app.camera.as_ref().unwrap().pitch, orbit::PITCH.0);
    assert!(app.camera.as_ref().unwrap().position.z > 4.0);
    app.look_by(0.0, -500.0);
    frames(&mut app, 1);
    assert_eq!(app.camera.as_ref().unwrap().pitch, orbit::PITCH.1);
    // the arrows too
    key(&mut app, KeyCode::ArrowRight, true);
    let yaw = foot(&app).yaw;
    frames(&mut app, 30);
    assert!(wrap((foot(&app).yaw - yaw) as f64) > 45.0);
    assert_eq!(foot(&app).heading, heading);
}

#[test]
fn the_keys_walk_where_the_view_looks_and_turn_the_body_there() {
    let mut app = on_foot_app();
    // (the body north, the view south-east)
    app.look_by(130.0, 10.0);
    frames(&mut app, 1);
    let view = into_view(&app);
    let right = DVec2::new(view.y, -view.x);
    for (code, way) in [
        (KeyCode::KeyW, view),
        (KeyCode::KeyS, -view),
        (KeyCode::KeyD, right),
        (KeyCode::KeyA, -right),
    ] {
        let gone = walk(&mut app, code);
        assert!(gone.length() > 0.6, "{code:?}: {gone:?}");
        assert!(gone.normalize().dot(way) > 0.95, "{code:?}: {gone:?} for {way:?}");
        assert!(facing(&app).dot(way) > 0.999, "{code:?}: the body faces {:?}", facing(&app));
        assert_eq!(foot(&app).vel, DVec2::ZERO, "stopped again");
        assert!(into_view(&app).dot(view) > 0.999, "{code:?} turned the camera");
    }
    // S came towards the camera: the walker's face was to it
    walk(&mut app, KeyCode::KeyS);
    assert!(facing(&app).dot(into_view(&app)) < -0.999);
}

#[test]
fn the_speed_is_along_the_heading_and_the_paces_are_the_set_ones() {
    let mut app = on_foot_app();
    let hold = |app: &mut crate::App, n| {
        for _ in 0..n {
            frames(app, 1);
            let f = foot(app);
            let along = f.vel.dot(facing(app));
            assert!((along - f.vel.length()).abs() < 1e-9, "{:?} at {}", f.vel, f.heading);
        }
    };
    key(&mut app, KeyCode::KeyW, true);
    hold(&mut app, 40);
    assert!((foot(&app).vel.length() - WALK).abs() < 1e-9);
    key(&mut app, KeyCode::ShiftLeft, true);
    hold(&mut app, 60);
    assert!((foot(&app).vel.length() - RUN).abs() < 1e-9);
    key(&mut app, KeyCode::KeyW, false);
    key(&mut app, KeyCode::KeyS, true);
    hold(&mut app, 60);
    assert!((foot(&app).vel.length() - RUN).abs() < 1e-9);
}

#[test]
fn the_wheel_goes_into_the_eyes_and_out_again() {
    let mut app = on_foot_app();
    let mut turns = 0;
    while foot(&app).cam == FootCam::Third {
        app.wheel(1.0);
        frames(&mut app, 3);
        turns += 1;
        assert!(turns < 30);
    }
    assert_eq!(foot(&app).cam, FootCam::First);
    // (the rest of the same turn of the wheel does not zoom the eyes' view)
    app.wheel(1.0);
    assert_eq!(app.cam.view_zoom.get("foot"), None);
    frames(&mut app, 60);
    let eye = app.camera.as_ref().unwrap().position;
    assert!((eye - foot(&app).pos).truncate().length() < 0.2, "in the eyes: {eye}");
    // in the eyes the body goes with the view, as it did
    app.look_by(90.0, 0.0);
    frames(&mut app, 120);
    assert!(facing(&app).dot(DVec2::X) > 0.999);
    app.wheel(-1.0);
    assert_eq!(foot(&app).cam, FootCam::Third);
    for _ in 0..40 {
        app.wheel(-1.0);
    }
    frames(&mut app, 120);
    let out = (app.camera.as_ref().unwrap().position - foot(&app).head(None)).length();
    assert!((out - orbit::FURTHEST).abs() < 0.01, "{out}");
}

#[test]
fn the_view_and_its_distance_are_kept_for_the_next_walk() {
    let mut app = on_foot_app();
    app.wheel(-2.0);
    let far = foot(&app).orbit.want;
    assert!(far > orbit::USUAL);
    app.start_on_foot(DVec3::ZERO, 0.0);
    assert_eq!((foot(&app).cam, foot(&app).orbit.want), (FootCam::Third, far));
    app.foot_key(KeyCode::F1, true, false, false, false);
    app.foot_key(KeyCode::F4, true, false, false, false);
    app.start_on_foot(DVec3::ZERO, 0.0);
    assert_eq!(foot(&app).cam, FootCam::First, "the free camera is no view to walk with");
    app.foot_key(KeyCode::F2, true, false, false, false);
    assert_eq!((foot(&app).cam, foot(&app).orbit.want), (FootCam::Third, far));
    app.foot_key(KeyCode::F2, true, false, false, false);
    assert_eq!(foot(&app).cam, FootCam::First);
}

#[test]
fn left_ctrl_alone_locks_the_mouse_and_the_body_to_the_view() {
    let mut app = on_foot_app();
    // (Ctrl+Shift+... is a shortcut)
    key(&mut app, KeyCode::ControlLeft, true);
    key(&mut app, KeyCode::ShiftLeft, true);
    key(&mut app, KeyCode::ShiftLeft, false);
    key(&mut app, KeyCode::ControlLeft, false);
    assert!(!foot(&app).orbit.lock);
    // (running all the while is none)
    key(&mut app, KeyCode::KeyW, true);
    frames(&mut app, 5);
    key(&mut app, KeyCode::ControlLeft, true);
    frames(&mut app, 5);
    key(&mut app, KeyCode::ControlLeft, false);
    key(&mut app, KeyCode::KeyW, false);
    assert!(foot(&app).orbit.lock);
    app.input.window_focused = true;
    assert!(app.foot_mouse_locked());
    app.look_by(120.0, 0.0);
    frames(&mut app, 30);
    assert!((wrap(foot(&app).heading - foot(&app).yaw as f64)).abs() < 1e-3);
    // sideways, with the face where the view looks
    let gone = walk(&mut app, KeyCode::KeyD);
    assert!(gone.normalize().dot(facing(&app)).abs() < 0.05);
    // the cursor is let go for whatever wants it
    app.paused = true;
    assert!(!app.foot_mouse_locked());
    app.paused = false;
    app.foot_key(KeyCode::F4, true, false, false, false);
    assert!(!app.foot_mouse_locked());
}

fn bus_with_a_body(position: DVec3) -> crate::player::Player {
    let mut v = crate::schedule::tests::script_test_vehicle("", "", "");
    Arc::make_mut(&mut v.ty).def.bounding_box = Some([2.5, 12.0, 3.0, 0.0, 0.0, 1.5]);
    v.position = position;
    v.heading = 0.0;
    crate::spawn::test_player(v, vec![])
}

/// Close in front of one's own bus, seen from its side: the camera is before its wall, not
/// inside it, and goes back out once the walker has turned the view away.
#[test]
fn the_own_bus_is_in_the_cameras_way() {
    let mut app = on_foot_app();
    // (its wall is 1.05 m south of the walker; the bus lies along the x axis)
    app.player = Some(bus_with_a_body(DVec3::new(0.0, -2.3, 0.0)));
    app.player.as_mut().unwrap().vehicle.heading = 90.0;
    frames(&mut app, 1);
    let cam = app.camera.as_ref().unwrap().position;
    assert!(cam.y > -1.05 && cam.y < -0.6, "{cam}");
    app.look_by(180.0, 0.0);
    frames(&mut app, 120);
    let cam = app.camera.as_ref().unwrap().position;
    assert!((cam.truncate().length() - orbit::USUAL).abs() < 0.05, "{cam}");
}

/// Up from the wheel, out, walking and looking round: the whole way by the game's own calls.
#[test]
fn up_from_the_wheel_the_walk_starts_from_the_cabs_view() {
    LAST_VIEW.set((None, orbit::USUAL));
    let mut app = crate::assemble_app(
        <crate::cli::Args as clap::Parser>::parse_from(["openomsi"]),
        Default::default(),
    );
    app.settings.get_up = true;
    app.player = Some(bus_with_a_body(DVec3::new(100.0, 200.0, 5.0)));
    app.view = "driver".into();
    let cab = DVec3::new(99.4, 204.5, 7.1);
    app.camera = Some(camera_at(cab));
    app.get_up();
    assert_eq!((app.view.as_str(), foot(&app).cam), ("foot", FootCam::Third));
    let mut last = cab;
    for _ in 0..240 {
        frames(&mut app, 1);
        let now = app.camera.as_ref().unwrap().position;
        assert!(now.is_finite() && (now - last).length() < 0.6, "{last} -> {now}");
        last = now;
    }
    let heading = foot(&app).heading;
    app.look_by(75.0, 5.0);
    frames(&mut app, 5);
    assert_eq!(foot(&app).heading, heading);
    let gone = walk(&mut app, KeyCode::KeyW);
    assert!(gone.length() > 0.6 && facing(&app).dot(gone.normalize()) > 0.99);
    assert_eq!(foot(&app).seat, None);
}

/// The jump goes up and comes down without a step, and the animation is told of it.
#[test]
fn a_jump_is_one_smooth_curve() {
    let mut app = on_foot_app();
    key(&mut app, KeyCode::Space, true);
    key(&mut app, KeyCode::Space, false);
    let (mut last, mut top) = (0.0, 0.0f64);
    for _ in 0..70 {
        frames(&mut app, 1);
        let f = foot(&app);
        assert!((f.lift - last).abs() <= JUMP * DT as f64 + 1e-9);
        (last, top) = (f.lift, top.max(f.lift));
    }
    assert!(top > 0.7 && top < 0.9 && last == 0.0, "{top} {last}");
}
