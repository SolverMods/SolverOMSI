//! The mouse on foot, through the game's own handlers of the window's events: what the system
//! tells it goes in, how the cursor is held and where the view looks comes out. No window
//! opens: the cursor's one is a test's (`TestWindow`), and the event loop is there only
//! because the handlers want one.

use super::*;
use crate::app_impl::TestWindow;
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::ModifiersState;
use winit::window::{CursorGrabMode, WindowId};

const DT: f32 = 1.0 / 60.0;

/// The game with the player on foot, its window with the focus and the cursor in it.
struct Game<'a> {
    app: crate::App,
    window: Arc<TestWindow>,
    events: &'a ActiveEventLoop,
}

impl<'a> Game<'a> {
    /// `can`: whether the system locks the cursor, keeps it in the window, moves it.
    fn new(events: &'a ActiveEventLoop, can: (bool, bool, bool)) -> Game<'a> {
        LAST_VIEW.set((None, orbit::USUAL));
        let mut app = crate::assemble_app(
            <crate::cli::Args as clap::Parser>::parse_from(["openomsi"]),
            Default::default(),
        );
        app.camera = Some(omsi_render::Camera {
            position: DVec3::new(0.0, 0.0, 1.6),
            yaw: 0.0,
            pitch: 0.0,
            roll: 0.0,
            fov_deg: 60.0,
            near: 0.1,
            far: 1000.0,
        });
        app.start_on_foot(DVec3::ZERO, 0.0);
        app.menus.navigator = Some(omsi_navigator::Navigator::new(true, 0.85, "bottom-left"));
        let window = TestWindow::new(can);
        app.input.mouse_grab.test_window = Some(window.clone());
        let mut game = Game { app, window, events };
        game.event(WindowEvent::Focused(true));
        game.frame();
        game
    }

    fn event(&mut self, event: WindowEvent) {
        self.app.window_event(self.events, WindowId::dummy(), event);
    }

    fn button(&mut self, button: MouseButton, down: bool) {
        self.event(WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            state: if down { ElementState::Pressed } else { ElementState::Released },
            button,
        });
    }

    fn wheel(&mut self, notches: f32) {
        self.event(WindowEvent::MouseWheel {
            device_id: DeviceId::dummy(),
            delta: MouseScrollDelta::LineDelta(0.0, notches),
            phase: winit::event::TouchPhase::Moved,
        });
    }

    /// The mouse moves by (dx, dy) counts.
    fn mouse(&mut self, dx: f64, dy: f64) {
        self.app.device_event(
            self.events,
            DeviceId::dummy(),
            DeviceEvent::MouseMotion { delta: (dx, dy) },
        );
    }

    fn key(&mut self, code: KeyCode, down: bool) {
        // (Windows tells the new state of the modifiers before the key-up itself, and that is
        // what lets a modifier go: `ModifiersChanged`)
        if !down && crate::input_script::is_modifier(code) {
            let mut held = ModifiersState::empty();
            for (k, m) in [
                (KeyCode::ControlLeft, ModifiersState::CONTROL),
                (KeyCode::ShiftLeft, ModifiersState::SHIFT),
                (KeyCode::AltLeft, ModifiersState::ALT),
            ] {
                held.set(m, k != code && self.app.input.keys.contains(&k));
            }
            self.event(WindowEvent::ModifiersChanged(held.into()));
        } else {
            self.app.on_key(self.events, code, down, false);
        }
    }

    fn tap(&mut self, code: KeyCode) {
        self.key(code, true);
        self.frame();
        self.key(code, false);
        self.frame();
    }

    /// What the game's frame does with the cursor and the walker.
    fn frame(&mut self) {
        self.app.sync_look_hold();
        self.app.sync_mouse_grab();
        tick(&mut OnFootCx::of(&mut self.app.parts()), DT);
    }

    fn view(&self) -> (f64, f64) {
        let f = self.app.session.on_foot.as_ref().unwrap();
        (f.yaw as f64, f.pitch as f64)
    }

    /// How far the view turns by a move of the mouse of (100, 40) counts.
    fn turned(&mut self) -> (f64, f64) {
        let was = self.view();
        self.mouse(100.0, 40.0);
        let now = self.view();
        (wrap(now.0 - was.0), now.1 - was.1)
    }

    fn locked(&self) -> bool {
        self.app.session.on_foot.as_ref().is_some_and(|f| f.orbit.lock)
    }

    /// The cursor is the system's again: free, to be seen, and the mouse turns nothing.
    #[track_caller]
    fn is_free(&mut self) {
        let c = self.window.now();
        assert_eq!((c.grab, c.shown), (CursorGrabMode::None, true));
        if self.app.session.on_foot.is_some() {
            assert_eq!(self.turned(), (0.0, 0.0));
        }
    }

    /// The cursor is held out of sight and the mouse turns the view.
    #[track_caller]
    fn is_held(&mut self) {
        let c = self.window.now();
        assert_eq!((c.grab, c.shown), (CursorGrabMode::Locked, false));
        self.turns();
    }

    /// The mouse turns the view by just its own movement.
    #[track_caller]
    fn turns(&mut self) {
        let (across, up) = self.turned();
        assert!((across - 50.0).abs() < 1e-3 && (up + 15.4).abs() < 1e-3, "{across} {up}");
        self.mouse(-100.0, -40.0);
    }
}

const ALL: (bool, bool, bool) = (true, true, true);

fn the_right_button_turns_the_view_while_it_is_down(el: &ActiveEventLoop) {
    for button in [MouseButton::Right, MouseButton::Middle] {
        let mut g = Game::new(el, ALL);
        g.is_free();
        g.button(button, true);
        let c = g.window.now();
        assert_eq!(c.grab, CursorGrabMode::Locked);
        assert_eq!(c.at, (200.0, 100.0), "held where it stands");
        g.turns();
        g.frame();
        g.turns();
        g.button(button, false);
        g.is_free();
        g.frame();
        g.is_free();
    }
}

/// The button comes up while something else has the mouse: it is up all the same.
fn the_right_button_let_go_over_the_map_is_let_go(el: &ActiveEventLoop) {
    for button in [MouseButton::Right, MouseButton::Middle] {
        let mut g = Game::new(el, ALL);
        g.button(button, true);
        g.frame();
        g.key(KeyCode::ShiftLeft, true);
        g.tap(KeyCode::KeyM);
        g.key(KeyCode::ShiftLeft, false);
        assert!(g.app.menus.navigator.as_ref().unwrap().map_open());
        g.button(button, false);
        g.frame();
        g.is_free();
        g.tap(KeyCode::Escape);
        assert!(!g.app.menus.navigator.as_ref().unwrap().map_open());
        g.is_free();
        // (pressed over the map it is the map's)
        g.app.menus.navigator.as_mut().unwrap().toggle_map();
        g.button(button, true);
        g.frame();
        g.is_free();
    }
}

/// Alt+Tab, a click on another window, the window minimised: no key-up and no button-up comes.
fn a_window_that_loses_the_focus_lets_the_cursor_go(el: &ActiveEventLoop) {
    let mut g = Game::new(el, ALL);
    g.button(MouseButton::Right, true);
    g.button(MouseButton::Middle, true);
    g.key(KeyCode::AltLeft, true);
    g.event(WindowEvent::Focused(false));
    g.is_free();
    g.frame();
    g.is_free();
    g.event(WindowEvent::Focused(true));
    g.frame();
    g.is_free();
    assert!(!g.app.input.mmb_held && !g.app.input.buttons_held.1);
    // locked to the camera it is held again once the window is back
    g.tap(KeyCode::ControlLeft);
    g.is_held();
    g.event(WindowEvent::Focused(false));
    g.is_free();
    g.event(WindowEvent::Focused(true));
    g.frame();
    g.is_held();
    // and Ctrl held as the focus goes (Ctrl+Esc) does not lock or free it
    g.key(KeyCode::ControlLeft, true);
    g.event(WindowEvent::Focused(false));
    g.event(WindowEvent::Focused(true));
    g.key(KeyCode::ControlLeft, false);
    g.frame();
    g.is_held();
}

fn left_ctrl_locks_the_cursor_and_frees_it(el: &ActiveEventLoop) {
    let mut g = Game::new(el, ALL);
    let before = g.view();
    g.tap(KeyCode::ControlLeft);
    assert!(g.locked());
    assert_eq!(g.window.now().at, (800.0, 450.0), "in the middle, where a click then goes");
    // (the move to the middle comes back as a cursor event: it is no movement of the hand)
    g.event(WindowEvent::CursorMoved {
        device_id: DeviceId::dummy(),
        position: winit::dpi::PhysicalPosition::new(800.0, 450.0),
    });
    g.frame();
    assert_eq!(g.view(), before, "the camera jumped as the cursor was locked");
    g.is_held();
    // the right button in between changes nothing
    g.button(MouseButton::Right, true);
    g.frame();
    g.is_held();
    g.button(MouseButton::Right, false);
    g.frame();
    g.is_held();
    g.tap(KeyCode::ControlLeft);
    assert!(!g.locked());
    g.is_free();
}

fn left_ctrl_with_anything_else_is_no_lock(el: &ActiveEventLoop) {
    let mut g = Game::new(el, ALL);
    for other in [KeyCode::KeyM, KeyCode::KeyC, KeyCode::F5, KeyCode::ShiftLeft, KeyCode::AltLeft] {
        // (the other key let go first, and last)
        for first in [true, false] {
            g.key(KeyCode::ControlLeft, true);
            g.key(other, true);
            g.frame();
            if first {
                g.key(other, false);
            }
            g.key(KeyCode::ControlLeft, false);
            if !first {
                g.key(other, false);
            }
            g.frame();
            assert!(!g.locked(), "Ctrl+{other:?}");
        }
    }
    g.app.menus.game_menu = None;
    // (walking and running all the while is nothing else)
    g.key(KeyCode::KeyW, true);
    g.frame();
    g.tap(KeyCode::ControlLeft);
    assert!(g.locked());
    g.tap(KeyCode::ControlLeft);
    g.key(KeyCode::KeyW, false);
    // a click, the wheel
    for button in [MouseButton::Left, MouseButton::Right, MouseButton::Middle] {
        g.key(KeyCode::ControlLeft, true);
        g.button(button, true);
        g.button(button, false);
        g.key(KeyCode::ControlLeft, false);
        assert!(!g.locked(), "Ctrl+{button:?}");
    }
    g.key(KeyCode::ControlLeft, true);
    g.wheel(1.0);
    g.key(KeyCode::ControlLeft, false);
    g.frame();
    assert!(!g.locked());
    g.is_free();
}

/// The menu, the pause, the map, the free camera: each has
/// the cursor while it is there, and the camera has it back after.
fn the_locked_cursor_goes_to_whatever_wants_it(el: &ActiveEventLoop) {
    let mut g = Game::new(el, ALL);
    g.tap(KeyCode::ControlLeft);
    g.is_held();
    let on_top: [(&str, fn(&mut crate::App, bool)); 3] = [
        ("the menu", |app, on| app.menus.game_menu = on.then_some(0)),
        ("the pause", |app, on| app.paused = on),
        ("the map", |app, _| app.menus.navigator.as_mut().unwrap().toggle_map()),
    ];
    for (what, set) in on_top {
        set(&mut g.app, true);
        g.frame();
        let c = g.window.now();
        assert_eq!((c.grab, c.shown), (CursorGrabMode::None, true), "{what}");
        assert_eq!(g.turned(), (0.0, 0.0), "{what}");
        // (Ctrl there changes nothing behind its back)
        g.key(KeyCode::ControlLeft, true);
        g.key(KeyCode::ControlLeft, false);
        assert!(g.locked(), "{what}");
        set(&mut g.app, false);
        g.frame();
        g.is_held();
    }
    // the eyes keep it, the free camera does not
    g.tap(KeyCode::F1);
    g.is_held();
    g.tap(KeyCode::F2);
    g.is_held();
    g.tap(KeyCode::F4);
    let c = g.window.now();
    assert_eq!((c.grab, c.shown), (CursorGrabMode::None, true));
    g.tap(KeyCode::F2);
    g.is_held();
    // all the way in with the wheel, and out
    for _ in 0..12 {
        g.wheel(1.0);
        g.frame();
    }
    assert_eq!(g.app.session.on_foot.as_ref().unwrap().cam, FootCam::First);
    g.is_held();
    g.wheel(-1.0);
    g.frame();
    assert_eq!(g.app.session.on_foot.as_ref().unwrap().cam, FootCam::Third);
    g.is_held();
}

fn at_the_wheel_the_cursor_is_free(el: &ActiveEventLoop) {
    let mut g = Game::new(el, ALL);
    let v = crate::schedule::tests::script_test_vehicle("", "", "");
    g.app.player = Some(crate::spawn::test_player(v, vec![]));
    g.tap(KeyCode::ControlLeft);
    g.is_held();
    g.app.session.on_foot.as_mut().unwrap().arrive = Some(Then::Wheel);
    g.frame();
    assert!(g.app.session.on_foot.is_none() && g.app.view == "driver");
    g.frame();
    g.is_free();
    // the next walk starts with a free mouse
    g.app.start_on_foot(DVec3::ZERO, 0.0);
    g.frame();
    assert!(!g.locked());
    g.is_free();
    // got in with the right button down: it comes up in the cab
    g.button(MouseButton::Right, true);
    g.app.session.on_foot.as_mut().unwrap().arrive = Some(Then::Wheel);
    g.frame();
    g.frame();
    g.button(MouseButton::Right, false);
    g.frame();
    g.is_free();
    assert!(!g.app.input.mouse_look);
}

fn a_cursor_that_cannot_be_locked_is_kept_in_the_middle(el: &ActiveEventLoop) {
    for can_confine in [true, false] {
        let mut g = Game::new(el, (false, can_confine, true));
        g.tap(KeyCode::ControlLeft);
        let kept = if can_confine { CursorGrabMode::Confined } else { CursorGrabMode::None };
        for _ in 0..3 {
            // (the hand takes it along)
            g.window.cursor.lock().unwrap().at = (1500.0, 20.0);
            g.turns();
            g.frame();
            let c = g.window.now();
            assert_eq!((c.grab, c.shown, c.at), (kept, false, (800.0, 450.0)));
        }
        g.tap(KeyCode::ControlLeft);
        g.is_free();
        // (and it is not pulled back any more)
        g.window.cursor.lock().unwrap().at = (1500.0, 20.0);
        g.frame();
        assert_eq!(g.window.now().at, (1500.0, 20.0));
    }
    // nothing to be done with the cursor: it stays in sight, and the view turns
    let mut g = Game::new(el, (false, false, false));
    g.tap(KeyCode::ControlLeft);
    g.turns();
    assert!(g.window.now().shown);
}

/// A way of the hand turns the view as far in one event as in many, at any frame rate, and as
/// far as the game's own setting says.
fn the_view_turns_by_the_mouses_way_alone(el: &ActiveEventLoop) {
    for (sens, per_frame) in [(1.0, 1), (1.0, 8), (1.0, 100), (0.4, 8), (2.0, 8)] {
        let mut g = Game::new(el, ALL);
        g.app.settings.look_sens = sens;
        let start = g.view();
        g.button(MouseButton::Right, true);
        for k in 1..=200 {
            g.mouse(1.0, -0.5);
            if k % per_frame == 0 {
                g.frame();
            }
        }
        let (yaw, up) = (wrap(g.view().0 - start.0), g.view().1 - start.1);
        let s = sens as f64;
        assert!((yaw - wrap(100.0 * s)).abs() < 1e-2, "{sens} {per_frame}: {yaw}");
        assert!((up - 38.5 * s).abs() < 1e-2, "{sens} {per_frame}: {up}");
    }
}

/// (One test: a process has one event loop.)
#[test]
fn the_mouse_on_foot() {
    use winit::platform::windows::EventLoopBuilderExtWindows;
    struct Run;
    impl ApplicationHandler for Run {
        fn resumed(&mut self, el: &ActiveEventLoop) {
            for test in [
                the_right_button_turns_the_view_while_it_is_down,
                the_right_button_let_go_over_the_map_is_let_go,
                a_window_that_loses_the_focus_lets_the_cursor_go,
                left_ctrl_locks_the_cursor_and_frees_it,
                left_ctrl_with_anything_else_is_no_lock,
                the_locked_cursor_goes_to_whatever_wants_it,
                at_the_wheel_the_cursor_is_free,
                a_cursor_that_cannot_be_locked_is_kept_in_the_middle,
                the_view_turns_by_the_mouses_way_alone,
            ] {
                test(el);
            }
            el.exit();
        }

        fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
    }
    winit::event_loop::EventLoop::builder()
        .with_any_thread(true)
        .with_dpi_aware(false)
        .build()
        .unwrap()
        .run_app(&mut Run)
        .unwrap();
}
