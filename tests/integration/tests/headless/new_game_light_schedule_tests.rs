//! Profile -> StartGame through the production ordered action/tick systems.
//! The manual clock advances ordinary headless frames; no cue, movie state,
//! domain snapshot, RNG, or device feedback is injected. This does not execute
//! browser media decoding or measure physical audio playback.
use super::*;
use std::collections::BTreeSet;
use virtual_life_app::{
    presentation,
    scene::{SceneContent, SceneFrame},
};

fn profile(with_prologue: bool) -> App {
    let mut app = app();
    ui(&mut app, UiAction::MainMenu);
    {
        let mut host = app.world_mut().resource_mut::<GameHost>();
        host.catalogs["manifest"] = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../framework/data/manifest.json"
        )))
        .unwrap();
        host.catalogs["manifest"]["_nativeProfile"] = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../framework/data/catalog/native-profile.json"
        )))
        .unwrap();
        if !with_prologue {
            assert!(
                host.catalogs["manifest"]["resources"]
                    .as_object_mut()
                    .unwrap()
                    .remove("derived/proepi/aopen01.webm")
                    .is_some()
            );
        }
    }
    let existing_domain = saved_state(&app);
    ui(&mut app, UiAction::NewProfile);
    let host = app.world().resource::<GameHost>();
    assert_eq!(host.ui.screen, Screen::Profile);
    assert!(host.ui.runtime.sequence.is_none());
    assert!(host.error.is_none());
    assert_eq!(
        saved_state(&app),
        existing_domain,
        "opening the creator preserves the existing domain"
    );
    app
}

fn start(app: &mut App) -> String {
    let seq = app.world().resource::<GameHost>().snapshot["lastSeq"]
        .as_u64()
        .unwrap();
    assert_eq!(
        app.world().resource::<GameHost>().ui.screen,
        Screen::Profile
    );
    ui(app, UiAction::StartGame);
    let host = app.world().resource::<GameHost>();
    assert_eq!(host.ui.screen, Screen::Game, "{}", host.notice);
    assert!(host.error.is_none());
    assert!(host.ui.profile["_nativeError"].is_null());
    assert_eq!(host.snapshot["phase"], "playing");
    assert_eq!(host.snapshot["lastSeq"], seq + 1);
    assert_eq!(host.snapshot["turn"], 0);
    assert_eq!(host.snapshot["player"]["name"], host.ui.profile["name"]);
    saved_state(app)
}

fn composed(app: &App) -> SceneFrame {
    let host = app.world().resource::<GameHost>();
    presentation::compose(
        &SceneContent {
            manifest: &host.catalogs["manifest"],
            maps: &host.catalogs["maps"],
            rules: &host.catalogs["rules"],
        },
        &host.snapshot,
        &host.ui,
    )
}

pub(super) fn finish_intro_guide(app: &mut App) {
    let submit = |app: &mut App, scene| {
        app.world_mut().resource_mut::<CurrentScene>().0 = scene;
        frame(app, 0);
        app.world_mut().resource_mut::<CurrentScene>().0 = SceneFrame::default();
    };
    let map = composed(app);
    assert!(map.controls.is_empty());
    assert_eq!(map.submission, Some(0x00414ab6));
    submit(app, map);

    for resource in ["install/help/pm0a01.flc", "install/help/pm0a02.flc"] {
        let page = composed(app);
        assert!(
            page.sprites
                .iter()
                .any(|sprite| sprite.resource_id == resource)
        );
        assert_eq!(page.submission, None);
        let guide = page
            .controls
            .iter()
            .find(|c| c.id == "new-game-guide-continue")
            .unwrap();
        let Action::Ui(action) = guide.action.clone() else {
            panic!("guide must use a UI action");
        };
        ui(app, action);
        let confirmed = composed(app);
        assert_eq!(confirmed.submission, Some(0x00410ac1));
        submit(app, confirmed);
    }
}

fn finish_one_light(app: &mut App, domain_after_new_game: &str) {
    let serial = {
        let host = app.world().resource::<GameHost>();
        let sequence = host
            .ui
            .runtime
            .sequence
            .as_ref()
            .expect("NewGame must retain its entry light");
        assert_eq!(
            sequence
                .cues
                .iter()
                .map(|cue| cue.kind.as_str())
                .collect::<Vec<_>>(),
            [
                "light-enter",
                "new-game-map",
                "new-game-guide",
                "new-game-guide"
            ]
        );
        let cue = sequence.cues.front().unwrap();
        assert_eq!(cue.kind, "light-enter");
        assert_eq!(
            cue.frame, 0,
            "the first map picture precedes the light columns"
        );
        cue.serial
    };
    let mut displayed_frames = Vec::new();
    for _ in 0..64 {
        let host = app.world().resource::<GameHost>();
        let Some(sequence) = &host.ui.runtime.sequence else {
            break;
        };
        let cue = sequence.cues.front().unwrap();
        if cue.kind != "light-enter" {
            break;
        }
        assert_eq!(
            cue.serial, serial,
            "the same ingress owns every light frame"
        );
        if displayed_frames.last() != Some(&cue.frame) {
            displayed_frames.push(cue.frame);
        }
        let scene = composed(app);
        assert!(
            scene.controls.is_empty(),
            "light does not accept a movie skip action"
        );
        assert_eq!(
            scene
                .sounds
                .iter()
                .filter(|sound| sound.id == "map-light")
                .count(),
            usize::from(cue.frame > 0)
        );
        frame(app, 100);
    }
    assert_eq!(displayed_frames, (0..=33).collect::<Vec<_>>());
    finish_intro_guide(app);
    assert!(
        app.world()
            .resource::<GameHost>()
            .ui
            .runtime
            .sequence
            .is_none()
    );
    assert_eq!(
        saved_state(app),
        domain_after_new_game,
        "prologue and light must not send a domain command or consume gameplay RNG"
    );
    for _ in 0..3 {
        frame(app, 100);
    }
    assert!(
        app.world()
            .resource::<GameHost>()
            .ui
            .runtime
            .sequence
            .is_none(),
        "light cannot restart on the idle map"
    );
    assert!(
        !composed(app)
            .sounds
            .iter()
            .any(|sound| sound.id == "map-light")
    );
    assert_eq!(saved_state(app), domain_after_new_game);
}

#[test]
fn profile_start_game_naturally_finishes_the_complete_prologue_then_one_entry_light() {
    let mut app = profile(true);
    let domain = start(&mut app);
    let native_events: Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../framework/data/catalog/native-events.json"
    )))
    .unwrap();
    let subtitle_count = native_events["prologue"]["subtitles"]
        .as_array()
        .unwrap()
        .len();
    let mut observed_subtitles = BTreeSet::new();
    let mut observed_initial_video = false;
    let mut movie_frames = 0;
    for _ in 0..2000 {
        let host = app.world().resource::<GameHost>();
        let Some(cue) = host
            .ui
            .runtime
            .sequence
            .as_ref()
            .and_then(|sequence| sequence.cues.front())
        else {
            break;
        };
        if cue.kind != "prologue" {
            break;
        }
        movie_frames += 1;
        assert!(
            !composed(&app)
                .sounds
                .iter()
                .any(|sound| sound.id == "map-light")
        );
        if cue.data["movie"].is_null() {
            observed_initial_video = true;
        } else {
            assert!(
                cue.elapsed_ms
                    >= native_events["prologue"]["movieMetadata"]["durationMs"]
                        .as_u64()
                        .unwrap()
            );
            observed_subtitles
                .insert(cue.data["movie"]["subtitleIndex"].as_u64().unwrap() as usize);
        }
        frame(&mut app, 100);
    }
    assert!(observed_initial_video && movie_frames > 1);
    assert_eq!(
        observed_subtitles,
        (0..=subtitle_count).collect::<BTreeSet<_>>(),
        "ordinary ticks must visit every caption and its terminal boundary without a skip"
    );
    assert_eq!(saved_state(&app), domain);
    finish_one_light(&mut app, &domain);
}

#[test]
fn profile_start_game_keeps_one_light_after_legal_movie_skip_or_without_movie_resource() {
    for with_prologue in [true, false] {
        let mut app = profile(with_prologue);
        let domain = start(&mut app);
        if with_prologue {
            let scene = composed(&app);
            assert!(scene.video.is_some());
            let skip = scene
                .controls
                .iter()
                .find(|control| control.id == "native-presentation-continue" && control.enabled)
                .unwrap();
            assert_eq!(skip.keys, ["Escape:up"]);
            let Action::Ui(action) = skip.action.clone() else {
                panic!("movie skip must be a UI action");
            };
            assert_eq!(action, UiAction::AdvancePresentation);
            ui(&mut app, action);
        } else {
            assert!(composed(&app).video.is_none());
        }
        assert_eq!(
            saved_state(&app),
            domain,
            "skipping presentation does not resend NewGame"
        );
        finish_one_light(&mut app, &domain);
    }
}

#[test]
fn rejected_new_game_stays_in_profile_without_light_or_domain_replacement() {
    let mut app = profile(true);
    // This is the public action boundary's invalid-profile case. Normal name
    // confirmation rejects this value earlier; an empty name is not a failure
    // because the production NewGame command supplies the native default.
    let invalid_name = "123456789";
    let expected_error = virtual_life_core::Profile::validate_new_name(invalid_name).unwrap_err();
    ui(
        &mut app,
        UiAction::SetField {
            field: "name".into(),
            value: json!(invalid_name),
        },
    );
    let before: Value = serde_json::from_str(&saved_state(&app)).unwrap();
    let previous_snapshot = app.world().resource::<GameHost>().snapshot.clone();
    let generation = app.world().resource::<GameHost>().generation;
    assert!(
        !previous_snapshot["player"].is_null(),
        "an existing life makes accidental replacement observable"
    );
    ui(&mut app, UiAction::StartGame);
    let host = app.world().resource::<GameHost>();
    assert_eq!(host.ui.screen, Screen::Profile);
    assert_eq!(
        host.generation, generation,
        "a rejected command must not run the screen transition"
    );
    assert!(host.ui.runtime.sequence.is_none());
    assert!(host.ui.runtime.motion.is_none());
    assert!(
        host.error.is_none(),
        "this is a core rejection, not malformed command JSON"
    );
    assert_eq!(host.ui.profile["_nativeError"], expected_error);
    assert_eq!(host.notice, expected_error);
    let mut after: Value = serde_json::from_str(&saved_state(&app)).unwrap();
    assert_eq!(
        after["state"]["lastSeq"].as_u64().unwrap(),
        before["state"]["lastSeq"].as_u64().unwrap() + 1,
        "ordered commands are consumed even when the production profile validation rejects them"
    );
    after["state"]["lastSeq"] = before["state"]["lastSeq"].clone();
    assert_eq!(
        after["state"], before["state"],
        "all gameplay state and RNG remain unchanged"
    );
    let mut after_snapshot = host.snapshot.clone();
    after_snapshot["lastSeq"] = previous_snapshot["lastSeq"].clone();
    assert_eq!(after_snapshot, previous_snapshot);
}
