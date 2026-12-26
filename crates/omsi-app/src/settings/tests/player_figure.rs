use super::Settings;

/// The choice of the player's own figure: kept by the game's menus (whose writer is the
/// launcher's) and by a launcher that does not know it.
#[test]
fn player_figure_setting_round_trip() {
    assert_eq!(Settings::default().player_figure, "auto");
    for w in [
        "j",
        "jcat",
        "v",
        "map",
        "Humans/J_net/drone_driver.hum",
        "auto",
    ] {
        let s = Settings::from_text(&format!("player_figure={w}\n"));
        assert_eq!(
            (
                s.player_figure.as_str(),
                Settings::from_text(&s.to_text()).player_figure.as_str()
            ),
            (w, w)
        );
        let mut page = omsi_launcher_lib::settings_from_text(Some("player_figure=map\n"));
        page["player_figure"] = serde_json::json!(w);
        let saved = omsi_launcher_lib::settings_to_text(&page, None);
        assert_eq!(Settings::from_text(&saved).player_figure, w);
        assert_eq!(
            omsi_launcher_lib::settings_from_text(Some(&saved))["player_figure"],
            w
        );
    }
    assert_eq!(
        Settings::from_text("player_figure=N\n").player_figure,
        "auto"
    );
    // (a launcher that knows only the words puts its own line first and keeps the other)
    let kept = "player_figure=auto\nplayer_figure_file=Humans/J_net/drone_driver.hum\n";
    assert_eq!(
        Settings::from_text(kept).player_figure,
        "Humans/J_net/drone_driver.hum"
    );
    // (every choice of the menu is one the game knows)
    for (w, _) in omsi_launcher_lib::game_setting_options("player_figure") {
        assert_eq!(omsi_scene::driver::own::word(w), w);
    }
}
