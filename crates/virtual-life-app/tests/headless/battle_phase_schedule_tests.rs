//! Original Intro input is accepted after the actors and before the final talk
//! submission. Exercise the real apply_actions -> advance_game ordering.
use super::*;
use virtual_life_app::{
    presentation,
    scene::{Rect, SceneContent, SceneFrame, TextFont},
};

fn composed(app: &App) -> SceneFrame {
    let host = app.world().resource::<GameHost>();
    let content = SceneContent {
        manifest: &host.catalogs["manifest"],
        maps: &host.catalogs["maps"],
        rules: &host.catalogs["rules"],
    };
    presentation::compose(&content, &host.snapshot, &host.ui)
}

#[test]
fn manual_intro_acceptance_submits_its_last_talk_before_the_first_playing_frame() {
    let native: Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/original-battle-phase-draws.json"
    )))
    .unwrap();
    assert_eq!(
        native["sourceSha256"],
        "e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0"
    );
    // Both real original input paths submit player -> enemy -> input -> talk
    // -> display. Their strings/RNG belong to those native cases, not to the
    // independent natural checkpoint used by this schedule regression.
    for name in ["normal-enter", "normal-mouse"] {
        let case = native["introCases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|case| case["name"] == name)
            .unwrap();
        let last = case["frames"].as_array().unwrap().last().unwrap();
        assert_eq!(last["exitAccepted"], true);
        let draws = last["draws"].as_array().unwrap();
        let index = |category: &str, field: &str, value: &str| {
            draws
                .iter()
                .position(|draw| {
                    draw["category"] == category && (field.is_empty() || draw[field] == value)
                })
                .unwrap()
        };
        let player = index("animation", "name", "player0");
        let enemy = index("animation", "name", "enemy0");
        let input = draws
            .iter()
            .position(|draw| draw["category"] == "inputQuery" && draw["returned"] == 1)
            .unwrap();
        let talk = index("talk", "", "");
        let submit = index("submit", "", "");
        assert!(player < enemy && enemy < input && input < talk && talk < submit);
        assert_eq!(draws[talk]["crop"], json!([0, 0, 400, 100]));
        assert_eq!(
            (draws[talk]["x"].as_i64(), draws[talk]["y"].as_i64()),
            (Some(120), Some(360))
        );
    }

    let route: Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/browser-battle-damage-text-route.json"
    )))
    .unwrap();
    assert_eq!(
        route["checkpoint"]["sha256"],
        "801cb771e1b8661decee2584995ec70e82cde5756e6026241f56d06a9be95159"
    );
    assert_eq!(route["checkpoint"]["commandPrefixLength"], 13233);
    let raw = route["checkpoint"]["payload"].as_str().unwrap();
    let original: Value = serde_json::from_str(raw).unwrap();
    let mut app = app();
    event(
        &mut app,
        "loadLegacy",
        json!({
            "payload":raw, "slot":"slot-1", "sourceToken":"natural-intro-final-submit"
        }),
    );
    frame(&mut app, 0);
    {
        let mut host = app.world_mut().resource_mut::<GameHost>();
        assert_eq!(host.ui.screen, Screen::Game, "{}", host.notice);
        assert!(host.error.is_none(), "{:?}", host.error);
        // Headless tests replace browser asset I/O; this releases that loading
        // boundary without touching the session, phase, text, cards or RNG.
        host.loading = false;
    }
    let loaded: Value = serde_json::from_str(&saved_state(&app)).unwrap();
    assert_eq!(
        loaded["state"], original["state"],
        "load the complete raw natural state unchanged"
    );
    for _ in 0..27 {
        frame(&mut app, 1);
    }
    let before: Value = serde_json::from_str(&saved_state(&app)).unwrap();
    let old = &before["state"]["pending"]["state"];
    assert_eq!(old["phase"], "intro");
    assert_eq!(old["clockMs"], 27);
    assert_eq!(old["showOpening"], false);
    assert_eq!(old["help"], false);
    let talk = old["text"].as_str().unwrap();
    assert_eq!(talk, "让你侥幸得手一次，可别太得意了，接招吧！");
    let intro_scene = composed(&app);
    assert_eq!(
        intro_scene
            .texts
            .iter()
            .find(|text| text.id == "battle-talk")
            .unwrap()
            .text,
        talk
    );
    let start = intro_scene
        .controls
        .iter()
        .find(|control| control.id == "battle-start" && control.enabled)
        .expect("the naturally reached visible Intro exposes its actual public start action")
        .action
        .clone();
    app.world_mut().resource_mut::<Actions>().0.push_back(start);
    // This is the production schedule: the action is accepted, and the same
    // visible frame then advances 1 ms. It must still submit the final Intro.
    frame(&mut app, 1);
    let accepted: Value = serde_json::from_str(&saved_state(&app)).unwrap();
    let current = &accepted["state"]["pending"]["state"];
    assert_eq!(current["phase"], "playing");
    assert_eq!(current["clockMs"], 28);
    assert_eq!(accepted["state"]["rng"], before["state"]["rng"]);
    for field in [
        "cards",
        "cardCount",
        "cardX",
        "selected",
        "dealing",
        "playerTenths",
        "enemyTenths",
        "playerSeconds",
        "enemySeconds",
        "remaining",
        "hp",
        "enemyHp",
    ] {
        assert_eq!(
            current[field], old[field],
            "the accepted Intro frame must not do Playing work: {field}"
        );
    }
    let final_intro = composed(&app);
    let mut failures = Vec::new();
    match final_intro
        .texts
        .iter()
        .find(|text| text.id == "battle-talk")
    {
        Some(text) => {
            if text.text != talk {
                failures.push("the complete Intro string was replaced");
            }
            if text.bounds != Rect::new(120, 360, 400, 100) {
                failures.push("talk does not use the original 400x100 viewport");
            }
            if text.font
                != (TextFont::Gdi {
                    size: 16,
                    bold: true,
                })
                || text.line_height != 16
                || text.color != [255, 255, 255, 255]
            {
                failures.push("talk font request/color/line height changed");
            }
        }
        None => failures.push("the final Intro talk disappeared before its submit"),
    }
    for (name, x, y) in [("player0", 428, 149), ("enemy0", 84, 46)] {
        let track = &old["tracks"][name];
        let actor = final_intro
            .sprites
            .iter()
            .find(|sprite| sprite.resource_id == track["resource"].as_str().unwrap());
        match actor {
            Some(sprite)
                if sprite.x == x
                    && sprite.y == y
                    && u64::from(sprite.frame) == track["frame"].as_u64().unwrap() => {}
            _ => {
                failures.push("the final Intro actor submission is missing or advanced as Playing")
            }
        }
    }
    let expected_layout = [
        ("install/pm0e/pm0e01d.bmp", 0, 0),
        ("install/pm0e/pm0e01d1.bmp", 0, 0),
        ("install/pm0e/pm0e11.bmp", 0, 356),
    ];
    for (resource, x, y) in expected_layout {
        if !final_intro
            .sprites
            .iter()
            .any(|sprite| sprite.resource_id == resource && sprite.x == x && sprite.y == y)
        {
            failures
                .push("the final Intro background/foreground/bottom-panel layout is incomplete");
        }
    }
    if final_intro.sprites.iter().any(|sprite| {
        sprite.id.starts_with("battle-panel-")
            || sprite.id.starts_with("battle-time-")
            || sprite.id.starts_with("battle-card-")
            || sprite.id.starts_with("battle-hp-")
            || sprite.id == "battle-help-marker"
    }) {
        failures.push("Playing HUD/cards appeared before the last Intro submit");
    }
    if final_intro
        .controls
        .iter()
        .any(|control| control.id == "battle-start" && control.enabled)
    {
        failures.push("an obsolete start action remains available after acceptance");
    }
    assert!(app.world().resource::<GameHost>().error.is_none());
    assert!(
        failures.is_empty(),
        "same-frame manual Intro boundary: {failures:?}"
    );

    frame(&mut app, 1);
    let following: Value = serde_json::from_str(&saved_state(&app)).unwrap();
    assert_eq!(following["state"]["pending"]["state"]["phase"], "playing");
    assert_eq!(following["state"]["pending"]["state"]["clockMs"], 29);
    assert_eq!(following["state"]["rng"], before["state"]["rng"]);
    let playing = composed(&app);
    assert!(
        !playing.texts.iter().any(|text| text.id == "battle-talk"),
        "only the following frame clears the old Intro text"
    );
    assert!(
        playing
            .sprites
            .iter()
            .any(|sprite| sprite.id == "battle-panel-0")
    );
    assert!(
        playing
            .sprites
            .iter()
            .any(|sprite| sprite.id == "battle-card-0")
    );
    assert!(
        !playing
            .controls
            .iter()
            .any(|control| control.id == "battle-start" && control.enabled)
    );
}
