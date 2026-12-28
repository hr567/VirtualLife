use virtual_life_2d::pixels::{ImageBank, PixelCanvas};
// Runs the production ordered systems with browser I/O replaced by in-memory queues.
use bevy::prelude::*;
use serde_json::{Value, json};
use virtual_life_app::{
    PlatformEvent, PlatformEvents, PlatformRequests,
    assets::AssetStore,
    runtime::{
        Actions, CurrentScene, GameHost, advance_game, apply_actions, receive_platform,
        submit_frame,
    },
    scene::{Action, Screen, UiAction},
};

#[path = "headless/battle_audio_schedule_tests.rs"]
mod battle_audio_schedule_tests;
#[path = "headless/battle_finished_schedule_tests.rs"]
mod battle_finished_schedule_tests;
#[path = "headless/battle_phase_schedule_tests.rs"]
mod battle_phase_schedule_tests;
#[path = "headless/competition_award_schedule_tests.rs"]
mod competition_award_schedule_tests;
#[path = "headless/new_game_light_schedule_tests.rs"]
mod new_game_light_schedule_tests;

#[cfg(feature = "test-api")]
#[test]
fn inspection_transports_exact_presentation_json_without_changing_u64_sentinels_or_live_state() {
    use virtual_life_app::scene::{MapDecoration, PresentationState};
    let mut app = app();
    {
        let mut host = app.world_mut().resource_mut::<GameHost>();
        host.ui.runtime.map.decorations.push(MapDecoration {
            id: "map-decoration-Floater_0".into(),
            interval: u64::MAX,
            delay: u64::MAX,
            ..Default::default()
        });
    }
    let domain = saved_state(&app);
    let presentation = serde_json::to_string(&app.world().resource::<GameHost>().ui).unwrap();
    app.world_mut().resource_mut::<PlatformRequests>().0.clear();
    event(&mut app, "testInspect", json!({"id":77}));
    frame(&mut app, 0);
    let requests = &app.world().resource::<PlatformRequests>().0;
    let payload = &requests
        .iter()
        .find(|request| request.operation == "testInspection")
        .unwrap()
        .payload;
    assert_eq!(payload["id"], 77);
    assert_eq!(payload["domain"].as_str().unwrap(), domain);
    assert!(
        payload.get("presentation").is_none(),
        "the JS object transport must never see u64::MAX"
    );
    let raw = payload["presentationJson"].as_str().unwrap();
    assert_eq!(raw, presentation);
    assert!(raw.contains("18446744073709551615"));
    let restored: PresentationState = serde_json::from_str(raw).unwrap();
    let decoration = restored.runtime.map.decorations.last().unwrap();
    assert_eq!(decoration.interval, u64::MAX);
    assert_eq!(decoration.delay, u64::MAX);
    assert_eq!(saved_state(&app), domain);
    assert_eq!(
        serde_json::to_string(&app.world().resource::<GameHost>().ui).unwrap(),
        presentation
    );
}

fn catalog() -> Value {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |name: &str| {
        serde_json::from_str::<Value>(
            &virtual_life_integration::read_to_string(
                root.join(format!("assets/catalog/{name}.json")),
            )
            .unwrap(),
        )
        .unwrap()
    };
    json!({"maps":read("maps"),"events":read("events"),"rules":read("rules"),"questionnaires":read("questionnaires"),"seed":1,"settings":{"volume":50}})
}
fn app() -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.init_resource::<GameHost>()
        .init_resource::<Actions>()
        .init_resource::<CurrentScene>()
        .init_resource::<AssetStore>()
        .init_resource::<ImageBank>()
        .init_resource::<PixelCanvas>()
        .init_resource::<PlatformRequests>()
        .init_resource::<PlatformEvents>();
    #[cfg(feature = "test-api")]
    app.init_resource::<virtual_life_app::runtime::TestAudioState>();
    app.add_systems(
        Update,
        (
            receive_platform,
            apply_actions,
            advance_game,
            submit_frame::<PixelCanvas>,
        )
            .chain(),
    );
    app.world_mut()
        .resource_mut::<PlatformEvents>()
        .0
        .push_back(PlatformEvent {
            operation: "init".into(),
            value: catalog(),
            ..Default::default()
        });
    {
        let mut host = app.world_mut().resource_mut::<GameHost>();
        host.test_clock = true;
        host.loading = false;
        host.ui.profile["name"] = json!("调度回归");
    }
    app.world_mut()
        .resource_mut::<Actions>()
        .0
        .push_back(Action::Ui(UiAction::StartGame));
    app.update();
    assert_eq!(app.world().resource::<GameHost>().snapshot["lastSeq"], 1);
    // Most schedule tests start at an idle map. Complete the light and guide
    // through the same action and submission paths as the startup tests.
    let initial = saved_state(&app);
    for _ in 0..48 {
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
        if cue.kind != "light-enter" {
            break;
        }
        frame(&mut app, 16);
    }
    new_game_light_schedule_tests::finish_intro_guide(&mut app);
    assert!(!virtual_life_app::presentation::sequence_active(
        &app.world().resource::<GameHost>().ui
    ));
    assert_eq!(
        saved_state(&app),
        initial,
        "startup presentation cannot advance the domain"
    );
    app
}
fn frame(app: &mut App, elapsed_ms: u32) {
    app.world_mut().resource_mut::<GameHost>().manual_frame = Some(elapsed_ms);
    app.update();
}
fn input(app: &mut App, value: Value) {
    app.world_mut()
        .resource_mut::<Actions>()
        .0
        .push_back(Action::Game(value));
}
fn saved_state(app: &App) -> String {
    app.world()
        .resource::<GameHost>()
        .session
        .as_ref()
        .unwrap()
        .save()
}

#[test]
fn native_save_confirms_empty_slots_and_load_rebuilds_presentation_from_the_map() {
    use virtual_life_app::scene::{AnimationClock, MotionPose, MotionSequence};
    let mut app = app();
    let before = app.world().resource::<GameHost>().snapshot.clone();
    app.world_mut().resource_mut::<GameHost>().ui.camera = (66, 38);
    let request = save_request(&mut app);
    assert_eq!(request.payload["slot"], "native-0");
    assert!(request.payload["expected"].is_null());
    let payload = request.payload["payload"].as_str().unwrap().to_owned();
    assert_eq!(payload.len(), 15960);
    reply(&mut app, request.id, "save", Value::Null);
    let load = restore_request(&mut app, "load");
    {
        let mut host = app.world_mut().resource_mut::<GameHost>();
        host.ui.time_ms = 12000;
        host.ui.camera = (-77, 123);
        host.ui.volume = 73;
        host.ui.profile["_lengthPreset"] = json!(290);
        host.ui.profile["_showFps"] = json!(true);
        host.ui.profile["_fps"] = json!(17);
        host.ui.profile["_fpsFrames"] = json!(4);
        host.ui.profile["_fpsTime"] = json!(200);
        host.ui.runtime.map_music_generation = 7;
        host.ui.profile["_nativePanel"] = json!({"scope":"shop","selection":2,"elapsed":1375});
        host.ui.profile["_imeActive"] = json!(true);
        host.ui.profile["_testKey"] = json!({"key":"Space"});
        host.ui.pressed = Some("fire".into());
        host.ui.runtime.animations.insert(
            "shop-boss".into(),
            AnimationClock {
                frame: 7,
                elapsed_ms: 19,
                ..Default::default()
            },
        );
        host.ui.runtime.motion = Some(MotionSequence {
            frames: vec![MotionPose::default(), MotionPose::default()],
            cursor: 1,
            ..Default::default()
        });
    }
    reply(&mut app, load, "load", json!({"payload":payload}));
    let host = app.world().resource::<GameHost>();
    assert_eq!(host.ui.screen, Screen::Game);
    assert_eq!(host.ui.time_ms, 0);
    assert_eq!(host.ui.camera, (66, 38));
    assert_eq!(host.ui.volume, 73);
    assert_eq!(host.ui.profile["_lengthPreset"], 290);
    assert_eq!(host.ui.profile["_showFps"], true);
    assert_eq!(host.ui.profile["_fps"], 17);
    assert_eq!(host.ui.profile["_fpsFrames"], 4);
    assert_eq!(host.ui.profile["_fpsTime"], 200);
    assert!(host.ui.runtime.animations.is_empty());
    assert!(host.ui.runtime.motion.is_none());
    assert_eq!(host.ui.runtime.map_music_generation, 8);
    let entry = host
        .ui
        .runtime
        .sequence
        .as_ref()
        .unwrap()
        .cues
        .front()
        .unwrap();
    assert_eq!(entry.kind, "light-enter");
    assert_eq!(entry.frame, 0);
    assert_eq!(entry.map_music_stopped, Some(true));
    assert_eq!(entry.data["snapshot"]["mapId"], before["mapId"]);
    assert_eq!(entry.data["snapshot"]["tileId"], before["tileId"]);
    assert!(host.ui.pressed.is_none());
    for field in ["_testKey", "_imeActive", "_nativePanel"] {
        assert!(host.ui.profile[field].is_null());
    }
    for field in ["mapId", "tileId", "turn", "stats"] {
        assert_eq!(host.snapshot[field], before[field]);
    }
    assert_eq!(host.snapshot["player"]["name"], before["player"]["name"]);
    assert_eq!(native_record(&app)["payload"], payload);
    let restored = saved_state(&app);
    for _ in 0..40 {
        if app
            .world()
            .resource::<GameHost>()
            .ui
            .runtime
            .sequence
            .is_none()
        {
            break;
        }
        frame(&mut app, 100);
    }
    assert!(
        app.world()
            .resource::<GameHost>()
            .ui
            .runtime
            .sequence
            .is_none()
    );
    assert_eq!(
        saved_state(&app),
        restored,
        "load entry must never settle another turn"
    );
}

#[test]
fn legacy_load_uses_current_preferences_instead_of_saved_process_settings() {
    for show_fps in [false, true] {
        let mut app = app();
        let mut saved: Value = serde_json::from_str(&saved_state(&app)).unwrap();
        let mut presentation = app.world().resource::<GameHost>().ui.clone();
        presentation.volume = 12;
        presentation.profile["_showFps"] = json!(!show_fps);
        presentation.profile["_lengthPreset"] = json!(130);
        presentation.profile["_fps"] = json!(9);
        presentation.profile["_fpsFrames"] = json!(3);
        presentation.profile["_fpsTime"] = json!(63);
        presentation.profile["_legacyMarker"] = json!("kept");
        saved["presentation"] = serde_json::to_value(presentation).unwrap();
        {
            let mut host = app.world_mut().resource_mut::<GameHost>();
            host.ui.volume = 73;
            host.ui.profile["_showFps"] = json!(show_fps);
            host.ui.profile["_lengthPreset"] = json!(290);
            host.ui.profile["_fps"] = json!(17);
            host.ui.profile["_fpsFrames"] = json!(4);
            host.ui.profile["_fpsTime"] = json!(200);
        }
        event(
            &mut app,
            "loadLegacy",
            json!({
                "payload":saved.to_string(),"slot":"slot-1","sourceToken":"source"
            }),
        );
        frame(&mut app, 0);
        let host = app.world().resource::<GameHost>();
        assert_eq!(host.ui.screen, Screen::Game);
        assert_eq!(host.ui.volume, 73);
        assert_eq!(host.ui.profile["_showFps"], show_fps);
        assert_eq!(host.ui.profile["_lengthPreset"], 290);
        assert_eq!(host.ui.profile["_fps"], 9);
        assert_eq!(host.ui.profile["_fpsFrames"], 3);
        assert_eq!(host.ui.profile["_fpsTime"], 63);
        assert_eq!(host.ui.profile["_legacyMarker"], "kept");
    }
}

#[test]
fn an_invalid_legacy_presentation_cannot_partially_restore_the_domain() {
    let mut app = app();
    let before = saved_state(&app);
    let mut bad: Value = serde_json::from_str(&before).unwrap();
    bad["presentation"] = json!({"profile":"broken"});
    event(
        &mut app,
        "loadLegacy",
        json!({"payload":bad.to_string(),"slot":"slot-1","sourceToken":"source"}),
    );
    frame(&mut app, 0);
    assert_eq!(saved_state(&app), before);
    assert!(
        app.world()
            .resource::<GameHost>()
            .notice
            .contains("场景状态")
    );
}

#[test]
fn real_clock_quantizes_global_endpoints_without_losing_submillisecond_remainders() {
    use bevy::ecs::system::RunSystemOnce;
    let mut app = app();
    app.world_mut().resource_mut::<GameHost>().test_clock = false;
    let before = app.world().resource::<GameHost>().ui.time_ms;
    let mut total = 0;
    for _ in 0..60 {
        app.world_mut()
            .resource_mut::<Time<bevy::time::Real>>()
            .advance_by(std::time::Duration::from_nanos(16_666_667));
        app.world_mut().run_system_once(advance_game).unwrap();
        total += u64::from(app.world().resource::<GameHost>().frame_ms);
    }
    assert_eq!(total, 1000);
    assert_eq!(app.world().resource::<GameHost>().ui.time_ms - before, 1000);
}

#[test]
fn real_submillisecond_frames_update_once_but_explicit_zero_test_time_stays_frozen() {
    use bevy::ecs::system::RunSystemOnce;
    let mut app = app();
    // Startup has an arbitrary sub-millisecond remainder. Establish a known
    // endpoint while the existing manual clock is frozen, then test both sides
    // of the next millisecond boundary without depending on wall-clock timing.
    app.world_mut()
        .insert_resource(Time::<bevy::time::Real>::default());
    app.world_mut().resource_mut::<GameHost>().manual_frame = Some(0);
    app.world_mut().run_system_once(advance_game).unwrap();
    app.world_mut().resource_mut::<GameHost>().test_clock = false;
    let before = app.world().resource::<GameHost>().ui.runtime.frame_number;
    app.world_mut()
        .resource_mut::<Time<bevy::time::Real>>()
        .advance_by(std::time::Duration::from_nanos(100_000));
    app.world_mut().run_system_once(advance_game).unwrap();
    assert_eq!(app.world().resource::<GameHost>().frame_ms, 0);
    assert_eq!(
        app.world().resource::<GameHost>().ui.runtime.frame_number,
        before + 1
    );
    app.world_mut()
        .resource_mut::<Time<bevy::time::Real>>()
        .advance_by(std::time::Duration::from_nanos(900_000));
    app.world_mut().run_system_once(advance_game).unwrap();
    assert_eq!(app.world().resource::<GameHost>().frame_ms, 1);
    assert_eq!(
        app.world().resource::<GameHost>().ui.runtime.frame_number,
        before + 2
    );
    app.world_mut().resource_mut::<GameHost>().test_clock = true;
    frame(&mut app, 0);
    assert_eq!(
        app.world().resource::<GameHost>().ui.runtime.frame_number,
        before + 2
    );
}

#[test]
fn foreground_long_frames_keep_real_milliseconds_but_visibility_resume_discards_background_time() {
    use bevy::ecs::system::RunSystemOnce;
    let mut app = app();
    let before = saved_state(&app);
    event(&mut app, "visibility", json!({"hidden":true}));
    frame(&mut app, 16);
    event(&mut app, "visibility", json!({"hidden":false}));
    frame(&mut app, 30000);
    assert_eq!(saved_state(&app), before);
    assert_eq!(app.world().resource::<GameHost>().frame_ms, 0);
    app.world_mut().resource_mut::<GameHost>().test_clock = false;
    app.world_mut()
        .resource_mut::<Time<bevy::time::Real>>()
        .advance_by(std::time::Duration::from_secs(5));
    app.world_mut().run_system_once(advance_game).unwrap();
    assert_eq!(app.world().resource::<GameHost>().frame_ms, 5000);
}

fn ui(app: &mut App, action: UiAction) {
    app.world_mut()
        .resource_mut::<Actions>()
        .0
        .push_back(Action::Ui(action));
    frame(app, 0);
}
fn request(app: &App, operation: &str) -> virtual_life_app::PlatformRequest {
    app.world()
        .resource::<PlatformRequests>()
        .0
        .iter()
        .rev()
        .find(|r| r.operation == operation)
        .unwrap_or_else(|| panic!("No {operation} request"))
        .clone()
}
fn reply(app: &mut App, id: u32, operation: &str, value: Value) {
    app.world_mut()
        .resource_mut::<PlatformEvents>()
        .0
        .push_back(PlatformEvent {
            id,
            operation: operation.into(),
            value,
            ..Default::default()
        });
    frame(app, 0);
}
fn event(app: &mut App, operation: &str, value: Value) {
    let id = if matches!(operation, "load" | "import" | "loadLegacy") {
        restore_request(app, operation)
    } else {
        0
    };
    app.world_mut()
        .resource_mut::<PlatformEvents>()
        .0
        .push_back(PlatformEvent {
            id,
            operation: operation.into(),
            value,
            ..Default::default()
        });
}
fn save_catalog() -> Value {
    json!({"slots":(0..8).map(|i|json!({"slot":format!("native-{i}"),"occupied":false,"valid":false,"token":null})).collect::<Vec<_>>(),
        "legacy":(1..=8).map(|i|json!({"slot":format!("slot-{i}"),"valid":false})).collect::<Vec<_>>(),"legacyAutosave":{"slot":"slot-0","valid":false}})
}
fn open_saves_with(app: &mut App, catalog: Value) {
    ui(app, UiAction::OpenSaves);
    let id = request(app, "listSaves").id;
    reply(app, id, "listSaves", catalog);
    assert!(
        app.world().resource::<GameHost>().ui.saves.list
            == virtual_life_app::scene::SaveListState::Ready
    );
}
fn open_saves_ready(app: &mut App) {
    open_saves_with(app, save_catalog());
}
fn restore_request(app: &mut App, operation: &str) -> u32 {
    let mut catalog = save_catalog();
    catalog["slots"][0] =
        json!({"slot":"native-0","occupied":true,"valid":true,"token":"native-original"});
    catalog["legacy"][0]["valid"] = json!(true);
    // Legacy conversion tests choose an empty destination unless explicitly
    // testing the occupied-slot path.
    if operation == "loadLegacy" {
        catalog["slots"][0]["occupied"] = json!(false);
        catalog["slots"][0]["valid"] = json!(false);
        catalog["slots"][0]["token"] = Value::Null;
    }
    open_saves_with(app, catalog);
    ui(
        app,
        match operation {
            "import" => UiAction::Import(0),
            "loadLegacy" => UiAction::RestoreLegacy,
            _ => UiAction::Load,
        },
    );
    if operation == "load" {
        assert!(app.world().resource::<GameHost>().ui.saves.confirm);
        ui(app, UiAction::ConfirmSave);
        // Submit the terminal slot list before making the read request.
        frame(app, 0);
    }
    request(app, operation).id
}
fn save_request(app: &mut App) -> virtual_life_app::PlatformRequest {
    open_saves_ready(app);
    app.world_mut().resource_mut::<PlatformRequests>().0.clear();
    ui(app, UiAction::Save);
    assert!(app.world().resource::<GameHost>().ui.saves.confirm);
    assert!(
        !app.world()
            .resource::<PlatformRequests>()
            .0
            .iter()
            .any(|r| r.operation == "save")
    );
    ui(app, UiAction::ConfirmSave);
    request(app, "save")
}
fn native_record(app: &App) -> Value {
    use std::fmt::Write;
    let host = app.world().resource::<GameHost>();
    let bytes = host
        .session
        .as_ref()
        .unwrap()
        .export_native_save_with_camera([host.ui.camera.0, host.ui.camera.1])
        .unwrap();
    let mut hex = String::new();
    for byte in bytes {
        write!(&mut hex, "{byte:02x}").unwrap();
    }
    json!({"payload":hex})
}
fn prepare(app: &mut App) {
    use bevy::ecs::system::RunSystemOnce;
    app.world_mut()
        .run_system_once(virtual_life_app::runtime::prepare_scene)
        .unwrap();
}

fn housing_scene(app: &App) -> virtual_life_app::scene::SceneFrame {
    use virtual_life_app::{presentation, scene::SceneContent};
    let host = app.world().resource::<GameHost>();
    let content = SceneContent {
        manifest: &host.catalogs["manifest"],
        maps: &host.catalogs["maps"],
        rules: &host.catalogs["rules"],
    };
    presentation::compose(&content, &host.snapshot, &host.ui)
}

fn housing_control(app: &mut App, id: &str) {
    let action = housing_scene(app)
        .controls
        .into_iter()
        .find(|control| control.id == id && control.enabled)
        .unwrap_or_else(|| panic!("Missing housing control {id}"))
        .action;
    app.world_mut()
        .resource_mut::<Actions>()
        .0
        .push_back(action);
    frame(app, 0);
}

fn purchased_housing() -> App {
    let mut app = app();
    let fixture: Value =
        serde_json::from_str(include_str!("../../fixtures/browser-housing-public.json")).unwrap();
    event(
        &mut app,
        "loadLegacy",
        json!({
            "payload":fixture["payload"],"slot":"slot-1","sourceToken":"public-housing"
        }),
    );
    frame(&mut app, 0);
    {
        let mut host = app.world_mut().resource_mut::<GameHost>();
        assert_eq!(host.ui.screen, Screen::Game, "{}", host.notice);
        assert_eq!(host.snapshot["nativeView"]["kind"], "housing");
        assert_eq!(host.snapshot["nativeView"]["housing"]["investmentStage"], 0);
        host.catalogs["manifest"] =
            serde_json::from_str(include_str!("../../../framework/data/manifest.json")).unwrap();
        host.catalogs["manifest"]["_nativeHousing"] = serde_json::from_str(include_str!(
            "../../../framework/data/catalog/native-housing.json"
        ))
        .unwrap();
        host.loading = false;
    }
    frame(&mut app, 1);
    housing_control(&mut app, "native-housing-intro");
    housing_control(&mut app, "native-housing-next");
    let before = app.world().resource::<GameHost>().snapshot["stats"].clone();
    assert!(before["money"].as_i64().unwrap() > 40_000);
    housing_control(&mut app, "native-housing-yes");
    frame(&mut app, 1);
    let host = app.world().resource::<GameHost>();
    assert_eq!(host.snapshot["nativeView"]["housing"]["style"], 1);
    assert_eq!(host.snapshot["nativeView"]["housing"]["investmentStage"], 1);
    assert_eq!(
        host.snapshot["stats"]["money"],
        before["money"].as_i64().unwrap() - 40_000
    );
    for key in ["charm", "morality", "intelligence", "stamina"] {
        assert!(
            before[key].as_i64().unwrap() <= 9849,
            "fixture must show every full 150-point reward: {key}"
        );
        assert_eq!(
            host.snapshot["stats"][key],
            before[key].as_i64().unwrap() + 150,
            "the purchase applies the complete {key} reward before animation"
        );
        assert_eq!(
            host.ui.profile["_nativePanel"]["shownStats"][key],
            before[key]
        );
    }
    assert_eq!(host.ui.profile["_nativePanel"]["phase"], "gain");
    assert_eq!(host.ui.profile["_nativePanel"]["gainIndex"], 0);
    app
}

#[test]
fn housing_purchase_keeps_full_rewards_while_release_controls_finish_one_attribute_and_exit_once() {
    use virtual_life_app::scene::Rect;
    let mut app = purchased_housing();
    let awarded = saved_state(&app);
    let stats = app.world().resource::<GameHost>().snapshot["stats"].clone();
    let old = app.world().resource::<GameHost>().ui.profile["_nativePanel"]["oldStats"].clone();
    let attributes = ["charm", "morality", "intelligence", "stamina"];
    for (index, &key) in attributes.iter().enumerate() {
        let scene = housing_scene(&app);
        let control = scene
            .controls
            .iter()
            .find(|control| control.id == "native-housing-settlement-skip")
            .unwrap();
        assert_eq!(
            control.keys,
            ["Escape:up"],
            "keydown must not resolve this control"
        );
        assert_eq!(
            control.bounds,
            Rect::new(0, 0, 0, 0),
            "the keyboard shortcut has no pointer hot area"
        );
        assert!(
            matches!(&control.action, Action::Ui(UiAction::SetField { field, .. }) if field == "_nativePanel")
        );
        assert!(
            !scene.requests.iter().any(|request| matches!(
                request,
                virtual_life_app::scene::SceneRequest::AfterDelay { .. }
            )),
            "the unfinished settlement cannot queue a core choice"
        );
        housing_control(&mut app, "native-housing-settlement-skip");
        let state = &app.world().resource::<GameHost>().ui.profile["_nativePanel"];
        assert_eq!(state["gainIndex"], index + 1);
        assert_eq!(state["shownStats"][key], stats[key]);
        for (other_index, &other) in attributes.iter().enumerate() {
            assert_eq!(
                &state["shownStats"][other],
                if other_index <= index {
                    &stats[other]
                } else {
                    &old[other]
                }
            );
        }
        assert_eq!(
            saved_state(&app),
            awarded,
            "skipping {key} must not consume a command, RNG, money or another reward"
        );
    }
    frame(&mut app, 1);
    assert_eq!(
        app.world().resource::<GameHost>().ui.profile["_nativePanel"]["phase"],
        "completed"
    );
    let sequence = app.world().resource::<GameHost>().snapshot["lastSeq"]
        .as_u64()
        .unwrap();
    // Fulfil the production prepare_scene asset gate in memory. This headless
    // schedule does not decode or render pixels; browser tests cover that path.
    prepare(&mut app);
    let resources: Vec<String> = app
        .world()
        .resource::<PlatformRequests>()
        .0
        .iter()
        .filter(|request| request.operation == "asset")
        .map(|request| request.payload["resourceId"].as_str().unwrap().to_owned())
        .collect();
    for resource in resources {
        app.world_mut()
            .resource_mut::<AssetStore>()
            .insert(resource, vec![]);
    }
    prepare(&mut app);
    assert_eq!(app.world().resource::<Actions>().0.len(), 1);
    frame(&mut app, 1);
    assert_ne!(
        app.world().resource::<GameHost>().snapshot["nativeView"]["kind"],
        "housing"
    );
    assert_eq!(
        app.world().resource::<GameHost>().snapshot["lastSeq"],
        sequence + 1
    );
    let completed = saved_state(&app);
    for _ in 0..3 {
        prepare(&mut app);
        frame(&mut app, 1);
    }
    assert_eq!(
        saved_state(&app),
        completed,
        "the completed activity must not enqueue its choice again"
    );
}

#[test]
fn housing_legacy_partial_digits_resume_without_reapplying_the_awarded_domain() {
    let mut app = purchased_housing();
    let awarded = saved_state(&app);
    // Reach an actual intermediate frame: the hundreds digit has landed, but
    // the remaining 50 points are still only a presentation balance.
    for _ in 0..1000 {
        let panel = &app.world().resource::<GameHost>().ui.profile["_nativePanel"];
        if panel["gainPhase"] == "digits" && panel["gainDigit"] == 1 {
            break;
        }
        frame(&mut app, 17);
    }
    let partial = app.world().resource::<GameHost>().ui.clone();
    let panel = &partial.profile["_nativePanel"];
    assert_eq!(panel["gainIndex"], 0);
    assert_eq!(panel["gainPhase"], "digits");
    assert_eq!(panel["gainDigit"], 1);
    assert_eq!(
        panel["shownStats"]["charm"],
        panel["oldStats"]["charm"].as_i64().unwrap() + 100
    );
    assert_eq!(saved_state(&app), awarded);
    let mut envelope: Value = serde_json::from_str(&awarded).unwrap();
    envelope["presentation"] = json!(partial);
    // The old presentation fields remain the restore format: no new settled
    // flags or reward counters are required to resume the in-flight digit.
    event(
        &mut app,
        "loadLegacy",
        json!({
            "payload":envelope.to_string(),"slot":"slot-1","sourceToken":"old-housing-partial-digits"
        }),
    );
    frame(&mut app, 0);
    assert_eq!(
        app.world().resource::<GameHost>().ui.profile["_nativePanel"],
        *panel
    );
    assert_eq!(saved_state(&app), awarded);
    app.world_mut().resource_mut::<GameHost>().loading = false;
    housing_control(&mut app, "native-housing-settlement-skip");
    let host = app.world().resource::<GameHost>();
    assert_eq!(host.ui.profile["_nativePanel"]["gainIndex"], 1);
    assert_eq!(
        host.ui.profile["_nativePanel"]["shownStats"]["charm"],
        host.snapshot["stats"]["charm"]
    );
    for key in ["morality", "intelligence", "stamina"] {
        assert_eq!(
            host.ui.profile["_nativePanel"]["shownStats"][key],
            panel["oldStats"][key]
        );
    }
    assert_eq!(
        saved_state(&app),
        awarded,
        "restoring and finishing the partial digit must not apply 100 or 150 again"
    );
}

#[test]
fn late_restore_results_cannot_override_navigation_or_a_newer_slot_request() {
    let mut app = app();
    let before = saved_state(&app);
    let record = native_record(&app);
    let old = restore_request(&mut app, "import");
    ui(&mut app, UiAction::MainMenu);
    reply(
        &mut app,
        old,
        "import",
        json!({"format":"virtual-life-bevy-save","payload":before}),
    );
    assert_eq!(app.world().resource::<GameHost>().ui.screen, Screen::Menu);
    assert_eq!(saved_state(&app), before);
    let old = restore_request(&mut app, "load");
    ui(&mut app, UiAction::Back);
    let current = restore_request(&mut app, "load");
    app.world_mut()
        .resource_mut::<PlatformEvents>()
        .0
        .push_back(PlatformEvent {
            id: old,
            operation: "load".into(),
            error: Some("old storage failure".into()),
            ..Default::default()
        });
    frame(&mut app, 0);
    assert!(
        !app.world()
            .resource::<GameHost>()
            .notice
            .contains("old storage failure")
    );
    reply(&mut app, current, "load", record.clone());
    assert_eq!(app.world().resource::<GameHost>().ui.screen, Screen::Game);
    assert_eq!(native_record(&app), record);
}

#[test]
fn a_failed_obsolete_download_releases_its_id_for_a_later_scene_visit() {
    let mut app = app();
    let generation = app.world().resource::<GameHost>().generation;
    let resource = "install/bmp/pm0201.bmp";
    app.world_mut()
        .resource_mut::<AssetStore>()
        .requested
        .insert(resource.into());
    app.world_mut()
        .resource_mut::<Actions>()
        .0
        .push_back(Action::Ui(UiAction::MainMenu));
    frame(&mut app, 0);
    app.world_mut()
        .resource_mut::<PlatformEvents>()
        .0
        .push_back(PlatformEvent {
            operation: "asset".into(),
            value: json!({"resourceId":resource,"generation":generation}),
            error: Some("obsolete network failure".into()),
            ..Default::default()
        });
    frame(&mut app, 0);
    let bank = app.world().resource::<AssetStore>();
    assert!(!bank.requested.contains(resource));
    assert!(!bank.failures.contains_key(resource));
    assert!(app.world().resource::<GameHost>().error.is_none());
}

#[test]
fn the_original_month_switch_keeps_day_31_and_legacy_restore_retains_the_profile() {
    let mut app = app();
    for action in [
        UiAction::NewProfile,
        UiAction::SetField {
            field: "birthDay".into(),
            value: json!(31),
        },
        UiAction::SetField {
            field: "birthMonth".into(),
            value: json!(2),
        },
        UiAction::StartGame,
    ] {
        ui(&mut app, action);
    }
    assert_eq!(
        app.world().resource::<GameHost>().snapshot["player"]["birthDay"],
        31
    );
    assert_eq!(
        app.world().resource::<GameHost>().snapshot["player"]["birthMonth"],
        2
    );
    let save = saved_state(&app);
    event(
        &mut app,
        "loadLegacy",
        json!({"payload":save,"slot":"slot-1","sourceToken":"source"}),
    );
    frame(&mut app, 0);
    assert_eq!(saved_state(&app), save);
}

#[test]
fn leaving_a_walk_does_not_save_and_a_new_creator_starts_with_clean_original_defaults() {
    use virtual_life_app::scene::{MotionPose, MotionSequence, SceneSound};
    let mut app = app();
    {
        let mut host = app.world_mut().resource_mut::<GameHost>();
        host.ui.volume = 75;
        host.ui.profile["_lengthPreset"] = json!(290);
        host.ui.profile["_showFps"] = json!(true);
        host.ui.profile["sex"] = json!("female");
        host.ui.profile["birthMonth"] = json!(12);
        host.ui.runtime.motion = Some(MotionSequence {
            frames: vec![MotionPose::default()],
            ..Default::default()
        });
    }
    app.world_mut().resource_mut::<PlatformRequests>().0.clear();
    app.world_mut()
        .resource_mut::<Actions>()
        .0
        .push_back(Action::Ui(UiAction::MainMenu));
    frame(&mut app, 0);
    assert!(
        !app.world()
            .resource::<PlatformRequests>()
            .0
            .iter()
            .any(|request| request.operation == "save")
    );
    assert!(
        app.world()
            .resource::<GameHost>()
            .ui
            .runtime
            .motion
            .is_none()
    );
    {
        let mut host = app.world_mut().resource_mut::<GameHost>();
        host.catalogs["manifest"]["_nativeProfile"] = serde_json::from_str(include_str!(
            "../../../framework/data/catalog/native-profile.json"
        ))
        .unwrap();
        host.ui.profile["_uiClickSerial"] = json!(8);
        host.ui.profile["_uiSoundClickSerial"] = json!(7);
        host.ui.profile["_uiClickControl"] = json!("menu-0");
        host.ui.profile["_uiClickScreen"] = json!(Screen::Menu);
        host.ui.runtime.frame_number = 40;
        host.ui.runtime.one_shots = vec![SceneSound {
            id: "ui-profile-hover".into(),
            resource_id: "install/wav/btnmove.wav".into(),
            restart_serial: 39,
            position_ms: Some(1),
            ..Default::default()
        }];
        host.catalogs["manifest"]["_audioDurations"] =
            json!({"install/wav/btnmove.wav":1000,"install/wav/btndown.wav":1000});
    }
    app.world_mut()
        .resource_mut::<Actions>()
        .0
        .push_back(Action::Ui(UiAction::NewProfile));
    frame(&mut app, 16);
    let host = app.world().resource::<GameHost>();
    assert_eq!(host.ui.screen, Screen::Profile);
    assert_eq!(host.ui.profile["name"], "丁马克");
    assert_eq!(host.ui.profile["sex"], "male");
    assert_eq!(host.ui.profile["birthMonth"], 1);
    assert_eq!(host.ui.profile["birthDay"], 1);
    assert_eq!(host.ui.profile["bloodType"], "A");
    assert_eq!(host.ui.volume, 75);
    assert_eq!(host.ui.profile["_lengthPreset"], 290);
    assert_eq!(host.ui.profile["_showFps"], true);
    let sounds = &host.ui.runtime.one_shots;
    assert_eq!(
        sounds
            .iter()
            .find(|sound| sound.id == "ui-profile-hover")
            .unwrap()
            .position_ms,
        Some(17)
    );
    let click = sounds
        .iter()
        .find(|sound| sound.id == "ui-profile-click")
        .unwrap();
    assert_eq!(click.resource_id, "install/wav/btndown.wav");
    assert_eq!(click.position_ms, Some(0));
    assert_eq!(click.restart_serial, 41);
}

#[test]
fn obsolete_save_completions_are_ignored_and_confirmed_save_reports_success() {
    let mut app = app();
    app.world_mut().resource_mut::<GameHost>().notice = "进度已保存。".into();
    ui(&mut app, UiAction::NewProfile);
    event(&mut app, "save", Value::Null);
    frame(&mut app, 0);
    assert!(app.world().resource::<GameHost>().notice.is_empty());
    let mut app = crate::app();
    let save = save_request(&mut app);
    reply(&mut app, save.id, "save", Value::Null);
    assert_eq!(app.world().resource::<GameHost>().notice, "进度已保存。");
}

#[test]
fn name_dialog_validates_gbk_and_initialization_defaults_a_blank_creator_name() {
    let mut app = app();
    let previous = saved_state(&app);
    ui(&mut app, UiAction::NewProfile);
    ui(&mut app, UiAction::EditName);
    event(
        &mut app,
        "ime",
        json!({"text":"超过四字姓名","action":"confirm"}),
    );
    frame(&mut app, 0);
    let host = app.world().resource::<GameHost>();
    assert_eq!(host.ui.profile["_nameDialog"], true);
    assert!(!host.ui.profile["_nameError"].is_null());
    assert_eq!(host.ui.profile["name"], "丁马克");
    assert_eq!(saved_state(&app), previous);
    ui(&mut app, UiAction::CancelName);
    assert_eq!(
        app.world().resource::<GameHost>().ui.profile["name"],
        "丁马克"
    );
    ui(&mut app, UiAction::EditName);
    assert_eq!(
        app.world().resource::<GameHost>().ui.profile["_nameDraft"],
        ""
    );
    event(&mut app, "ime", json!({"text":"","action":"confirm"}));
    frame(&mut app, 0);
    assert_eq!(app.world().resource::<GameHost>().ui.profile["name"], "");
    assert_eq!(
        app.world().resource::<GameHost>().ui.profile["_nameDialog"],
        false
    );
    ui(&mut app, UiAction::StartGame);
    assert_eq!(app.world().resource::<GameHost>().ui.screen, Screen::Game);
    assert_eq!(
        app.world().resource::<GameHost>().snapshot["player"]["name"],
        "丁马克"
    );
}

#[test]
fn a_movie_clip_switch_closes_its_decoder_and_discards_late_frames_without_duplicate_requests() {
    use bevy::ecs::system::RunSystemOnce;
    use virtual_life_app::runtime::prepare_scene;
    let mut app = app();
    app.world_mut().resource_mut::<PlatformRequests>().0.clear();
    app.world_mut().resource_mut::<GameHost>().snapshot["pending"] = json!({
        "kind":"ending", "state":{"phase":"movie","victory":false,
            "movie":{"phase":"subtitles","displayedVideoTimeMs":0}}
    });
    app.world_mut().run_system_once(prepare_scene).unwrap();
    let old_generation = app.world().resource::<GameHost>().generation;
    app.world_mut().resource_mut::<PlatformRequests>().0.clear();
    app.world_mut().resource_mut::<GameHost>().snapshot["pending"]["state"]["movie"]["phase"] =
        json!("outro");
    app.world_mut().run_system_once(prepare_scene).unwrap();
    assert_ne!(
        app.world().resource::<GameHost>().generation,
        old_generation
    );
    let requests = &app.world().resource::<PlatformRequests>().0;
    assert_eq!(
        requests
            .iter()
            .filter(|r| r.operation == "videoClose")
            .count(),
        1
    );
    assert_eq!(
        requests
            .iter()
            .filter(|r| r.operation == "videoFrame")
            .count(),
        1
    );
    assert_eq!(
        requests
            .iter()
            .find(|r| r.operation == "videoFrame")
            .unwrap()
            .payload["resourceId"],
        "derived/proepi/aopen03.webm"
    );
    app.world_mut().resource_mut::<PlatformEvents>().0.push_back(PlatformEvent {
        operation: "videoFrame".into(),
        value: json!({"resourceId":"derived/proepi/aopen02.webm","frame":0,"generation":old_generation,"width":1,"height":1}),
        bytes: vec![255;4], ..Default::default()
    });
    frame(&mut app, 0);
    assert!(app.world().resource::<AssetStore>().video.is_none());
    app.world_mut().run_system_once(prepare_scene).unwrap();
    assert_eq!(
        app.world()
            .resource::<PlatformRequests>()
            .0
            .iter()
            .filter(|r| r.operation == "videoFrame")
            .count(),
        1
    );
    app.world_mut()
        .resource_mut::<Actions>()
        .0
        .push_back(Action::Ui(UiAction::MainMenu));
    frame(&mut app, 0);
    app.world_mut().run_system_once(prepare_scene).unwrap();
    assert_eq!(
        app.world()
            .resource::<PlatformRequests>()
            .0
            .iter()
            .filter(|r| r.operation == "videoClose")
            .count(),
        2
    );
}

#[test]
fn received_catalog_actions_then_original_tick_share_one_ordered_bevy_update() {
    let mut app = app();
    input(&mut app, json!({"type":"openStatus"}));
    app.world_mut().resource_mut::<CurrentScene>().0.tick = Some(json!({"type":"statusTick"}));
    frame(&mut app, 250);
    let host = app.world().resource::<GameHost>();
    assert_eq!(host.snapshot["lastSeq"], 3);
    assert_eq!(host.snapshot["pending"]["kind"], "status");
    assert_eq!(host.snapshot["pending"]["state"]["clockMs"], 250);
    let saves = app
        .world()
        .resource::<PlatformRequests>()
        .0
        .iter()
        .filter(|request| request.operation == "save")
        .collect::<Vec<_>>();
    assert!(
        saves.is_empty(),
        "Ordinary actions and ticks must not autosave"
    );
}
#[test]
fn options_visibility_and_loading_freeze_domain_state_without_catching_up() {
    let mut app = app();
    input(&mut app, json!({"type":"openStatus"}));
    app.world_mut().resource_mut::<CurrentScene>().0.tick = Some(json!({"type":"statusTick"}));
    frame(&mut app, 250);
    let before = saved_state(&app);
    app.world_mut()
        .resource_mut::<Actions>()
        .0
        .push_back(Action::Ui(UiAction::Options));
    frame(&mut app, 5000);
    assert_eq!(saved_state(&app), before);
    assert_eq!(
        app.world().resource::<GameHost>().ui.screen,
        Screen::Options
    );
    app.world_mut()
        .resource_mut::<Actions>()
        .0
        .push_back(Action::Ui(UiAction::Back));
    frame(&mut app, 16);
    assert_eq!(
        app.world().resource::<GameHost>().snapshot["pending"]["state"]["clockMs"],
        266
    );
    let before = saved_state(&app);
    event(&mut app, "visibility", json!({"hidden":true}));
    frame(&mut app, 50_000);
    assert_eq!(saved_state(&app), before);
    input(&mut app, json!({"type":"statusAction","action":"close"}));
    frame(&mut app, 50_000);
    assert_eq!(saved_state(&app), before);
    event(&mut app, "visibility", json!({"hidden":false}));
    frame(&mut app, 16);
    assert_eq!(
        app.world().resource::<GameHost>().snapshot["pending"]["state"]["clockMs"],
        266
    );
    frame(&mut app, 16);
    assert_eq!(
        app.world().resource::<GameHost>().snapshot["pending"]["state"]["clockMs"],
        282
    );
    let before = saved_state(&app);
    app.world_mut().resource_mut::<GameHost>().loading = true;
    frame(&mut app, 50_000);
    assert_eq!(saved_state(&app), before);
}

#[test]
fn a_save_overlay_preserves_the_options_return_path_to_the_game() {
    let mut app = app();
    for action in [
        UiAction::Options,
        UiAction::Save,
        UiAction::Back,
        UiAction::Back,
    ] {
        app.world_mut()
            .resource_mut::<Actions>()
            .0
            .push_back(Action::Ui(action));
        frame(&mut app, 0);
    }
    assert_eq!(app.world().resource::<GameHost>().ui.screen, Screen::Game);
}
#[test]
fn a_legacy_load_event_cannot_replace_current_bevy_domain_state() {
    let mut app = app();
    let before = saved_state(&app);
    event(
        &mut app,
        "load",
        json!({"payload":include_str!("../../fixtures/browser-battle.json")}),
    );
    frame(&mut app, 0);
    assert_eq!(saved_state(&app), before);
    let host = app.world().resource::<GameHost>();
    assert!(host.error.is_none());
    assert!(!host.notice.is_empty());
}

#[test]
fn native_save_eligibility_rejects_pending_events_motion_sequences_and_unavailable_frames() {
    use virtual_life_app::scene::{MotionPose, MotionSequence, NativeCue, NativeSequence};
    for reason in ["motion", "sequence", "event", "hidden", "loading", "error"] {
        let mut app = app();
        if reason == "event" {
            input(&mut app, json!({"type":"openStatus"}));
            frame(&mut app, 0);
        }
        {
            let mut host = app.world_mut().resource_mut::<GameHost>();
            match reason {
                "motion" => {
                    host.ui.runtime.motion = Some(MotionSequence {
                        frames: vec![MotionPose::default()],
                        ..Default::default()
                    })
                }
                "sequence" => {
                    host.ui.runtime.sequence = Some(NativeSequence {
                        snapshot: host.snapshot.clone(),
                        cues: std::collections::VecDeque::from([NativeCue {
                            kind: "missionLetter".into(),
                            ..Default::default()
                        }]),
                    })
                }
                "hidden" => host.hidden = true,
                "loading" => host.loading = true,
                "error" => host.error = Some("asset unavailable".into()),
                _ => {}
            }
        }
        let before = saved_state(&app);
        open_saves_ready(&mut app);
        app.world_mut().resource_mut::<PlatformRequests>().0.clear();
        ui(&mut app, UiAction::Save);
        let host = app.world().resource::<GameHost>();
        assert!(!host.ui.saves.can_save, "{reason}");
        assert!(!host.ui.saves.confirm, "{reason}");
        assert_eq!(saved_state(&app), before, "{reason}");
        assert!(
            !app.world()
                .resource::<PlatformRequests>()
                .0
                .iter()
                .any(|r| r.operation == "save"),
            "{reason}"
        );
    }
}

#[test]
fn eight_native_slots_require_confirmation_and_cancel_never_writes() {
    let mut app = app();
    open_saves_ready(&mut app);
    assert_eq!(
        app.world()
            .resource::<GameHost>()
            .ui
            .saves
            .slots
            .as_array()
            .unwrap()
            .len(),
        8
    );
    app.world_mut().resource_mut::<PlatformRequests>().0.clear();
    ui(&mut app, UiAction::SelectSave(8));
    ui(&mut app, UiAction::Import(8));
    assert_eq!(app.world().resource::<GameHost>().ui.saves.selected, 0);
    assert!(app.world().resource::<PlatformRequests>().0.is_empty());
    ui(&mut app, UiAction::SelectSave(7));
    ui(&mut app, UiAction::Save);
    assert!(app.world().resource::<GameHost>().ui.saves.confirm);
    ui(&mut app, UiAction::CancelSave);
    ui(&mut app, UiAction::ConfirmSave);
    assert!(app.world().resource::<PlatformRequests>().0.is_empty());
    ui(&mut app, UiAction::Save);
    ui(&mut app, UiAction::ConfirmSave);
    assert_eq!(request(&app, "save").payload["slot"], "native-7");
}

#[test]
fn legacy_metadata_must_validate_before_any_domain_is_restored() {
    let mut target = app();
    let before = saved_state(&target);
    let mut source = app();
    ui(&mut source, UiAction::NewProfile);
    ui(
        &mut source,
        UiAction::SetField {
            field: "name".into(),
            value: json!("旧档来源"),
        },
    );
    ui(&mut source, UiAction::StartGame);
    let old = saved_state(&source);
    assert_ne!(old, before);
    for missing in ["sourceToken", "slot"] {
        let mut record =
            json!({"payload":old,"slot":"slot-1","sourceToken":"original exact token"});
        record.as_object_mut().unwrap().remove(missing);
        event(&mut target, "loadLegacy", record);
        frame(&mut target, 0);
        assert_eq!(saved_state(&target), before, "{missing}");
        assert!(!target.world().resource::<GameHost>().notice.is_empty());
        assert_eq!(
            target.world().resource::<GameHost>().snapshot["player"]["name"],
            "调度回归"
        );
    }
}

#[test]
fn legacy_presentation_resumes_then_converts_at_the_first_stable_map_without_writing_the_source() {
    use virtual_life_app::scene::{MotionPose, MotionSequence, PresentationState};
    let mut app = app();
    let domain = saved_state(&app);
    let snapshot = app.world().resource::<GameHost>().snapshot.clone();
    let mut presentation = app.world().resource::<GameHost>().ui.clone();
    presentation.time_ms = 12000;
    presentation.camera = (66, 38);
    presentation.pressed = Some("fire".into());
    presentation.runtime.battle_button_release_frame =
        Some(presentation.runtime.frame_number.saturating_add(1));
    presentation.profile["_imeActive"] = json!(true);
    presentation.profile["_testKey"] = json!({"key":"Space"});
    presentation.runtime.motion = Some(MotionSequence {
        snapshot,
        frames: vec![MotionPose::default(), MotionPose::default()],
        cursor: 1,
        started: true,
        ..Default::default()
    });
    let mut envelope: Value = serde_json::from_str(&domain).unwrap();
    envelope["presentation"] = json!(presentation);
    assert!(
        envelope["presentation"]["runtime"]
            .get("battle_button_release_frame")
            .is_none(),
        "an active physical release is transient input, not saved presentation state"
    );
    // A previously written field must not revive the release, even if its
    // future deadline would otherwise outlive every ordinary resumed frame.
    envelope["presentation"]["runtime"]["battle_button_release_frame"] = json!(u64::MAX);
    let decoded: PresentationState =
        serde_json::from_value(envelope["presentation"].clone()).unwrap();
    assert!(decoded.runtime.battle_button_release_frame.is_none());
    let payload = envelope.to_string();
    let source = json!({"format":"virtual-life-bevy-save","slot":"slot-1","payload":payload,"checksum":"unchanged-source-wrapper"});
    // Tokens are opaque: the browser uses exact JSON serialization, not Rust
    // object ordering. Preserve this string byte-for-byte in the migration.
    let source_token = format!("{{\"z\":1,\"record\":{},\"a\":2}}", source);
    let archive_slot = format!("legacy-file-{}", "a".repeat(64));
    let record = json!({"payload":payload,"slot":archive_slot,"sourceToken":source_token,"originSlot":"slot-1","originToken":"original-slot-version"});
    let untouched = record.clone();
    event(&mut app, "loadLegacy", record.clone());
    frame(&mut app, 0);
    {
        let host = app.world().resource::<GameHost>();
        assert_eq!(host.ui.time_ms, 12000);
        assert_eq!(host.ui.camera, (66, 38));
        assert!(host.ui.pressed.is_none());
        assert!(host.ui.runtime.battle_button_release_frame.is_none());
        assert!(host.ui.profile["_imeActive"].is_null());
        assert!(host.ui.profile["_testKey"].is_null());
        assert_eq!(host.ui.runtime.motion.as_ref().unwrap().cursor, 1);
    }
    app.world_mut().resource_mut::<PlatformRequests>().0.clear();
    prepare(&mut app);
    assert!(
        !app.world()
            .resource::<PlatformRequests>()
            .0
            .iter()
            .any(|r| r.operation == "migrate")
    );
    // In-memory asset transport has completed; advance the original remaining
    // motion frame, rather than injecting a new domain state.
    app.world_mut().resource_mut::<GameHost>().loading = false;
    frame(&mut app, 16);
    assert!(
        app.world()
            .resource::<GameHost>()
            .ui
            .runtime
            .motion
            .is_none()
    );
    prepare(&mut app);
    let migration = request(&app, "migrate");
    assert_eq!(migration.payload["slot"], "native-0");
    assert!(migration.payload["expected"].is_null());
    assert_eq!(migration.payload["migration"]["sourceSlot"], archive_slot);
    assert_eq!(migration.payload["migration"]["originSlot"], "slot-1");
    assert_eq!(
        migration.payload["migration"]["originToken"],
        "original-slot-version"
    );
    assert_eq!(migration.payload["migration"]["sourceToken"], source_token);
    assert_eq!(migration.payload["payload"].as_str().unwrap().len(), 15960);
    assert_eq!(record, untouched);
    assert!(
        !app.world()
            .resource::<PlatformRequests>()
            .0
            .iter()
            .any(|r| ["save", "delete", "archiveLegacy"].contains(&r.operation.as_str()))
    );
    reply(&mut app, migration.id, "migrate", Value::Null);
    assert_eq!(
        app.world().resource::<GameHost>().notice,
        "旧网页进度已转换，原件仍保留。"
    );
}

#[test]
fn legacy_hammer_players_merge_before_first_draw_and_same_frame_strikes_keep_the_shared_cursor() {
    use virtual_life_app::{
        presentation,
        scene::{SceneContent, SceneSound},
    };
    use virtual_life_core::{hammer::HammerGame, rng::ReplayRng};
    let mut app = app();
    // Captured through the public life route before soundEmissions existed.
    // Keep its authenticated domain bytes intact and use the real load entry.
    let old = include_str!("../../fixtures/browser-hammer-public.json");
    assert!(!old.contains("soundEmissions"));
    event(
        &mut app,
        "loadLegacy",
        json!({"payload":old,"slot":"slot-1","sourceToken":"old-hammer"}),
    );
    frame(&mut app, 0);
    {
        let mut host = app.world_mut().resource_mut::<GameHost>();
        assert_eq!(host.ui.screen, Screen::Game, "{}", host.notice);
        assert_eq!(host.snapshot["pending"]["game"], "hammer");
        assert!(host.error.is_none());
        host.loading = false;
        host.catalogs["manifest"] = json!({"_audioDurations":{
            "install/hammer/sound/gbsd01.wav":1000,
            "install/hammer/sound/gbsd02.wav":1000,
            "install/hammer/sound/gbsd03.wav":1000,
            "install/hammer/sound/gbsd06.wav":1000
        }});
    }
    frame(&mut app, 1);
    {
        let host = app.world().resource::<GameHost>();
        assert_eq!(
            host.snapshot["pending"]["state"]["soundEmissions"],
            json!([0, 0, 0, 0, 0, 0, 0])
        );
        assert!(
            host.ui.runtime.one_shots.is_empty(),
            "new default counters must not replay old calls"
        );
    }
    let mut armour = None;
    for _ in 0..500 {
        frame(&mut app, 71);
        let host = app.world().resource::<GameHost>();
        armour = host.snapshot["pending"]["state"]["targets"]
            .as_array()
            .unwrap()
            .iter()
            .position(|target| target["phase"] == 2 && target["kind"] == 1 && target["hits"] == 0);
        if armour.is_some() {
            break;
        }
        assert_eq!(host.snapshot["pending"]["state"]["phase"], "playing");
    }
    let index = armour.expect("the public fixture must reach an exposed armoured target");
    let before: Value = serde_json::from_str(&saved_state(&app)).unwrap();
    let mut expected: HammerGame =
        serde_json::from_value(before["state"]["hostActivity"]["game"].clone()).unwrap();
    let mut expected_rng: ReplayRng =
        serde_json::from_value(before["state"]["rng"].clone()).unwrap();
    expected.strike_index(index).unwrap();
    expected.tick(1, &mut expected_rng).unwrap();
    app.world_mut()
        .resource_mut::<GameHost>()
        .ui
        .runtime
        .frame_number = 41;
    input(
        &mut app,
        json!({"type":"minigameAction","action":"strikeIndex","index":index}),
    );
    frame(&mut app, 1);
    let original_serial = app.world().resource::<GameHost>().ui.runtime.frame_number;
    {
        let host = app.world().resource::<GameHost>();
        assert_eq!(host.snapshot["pending"]["state"], json!(expected));
        assert_eq!(
            host.snapshot["pending"]["state"]["targets"][index]["hits"],
            1
        );
        assert!(
            !expected
                .sound_events
                .iter()
                .any(|&(target, kind)| target == index && kind == 3),
            "advance_game has already cleared the strike's per-tick event"
        );
        let actual: Value = serde_json::from_str(&saved_state(&app)).unwrap();
        assert_eq!(
            actual["state"]["rng"],
            json!(expected_rng),
            "the schedule must only consume the normal tick's RNG"
        );
        let cues = host
            .ui
            .runtime
            .one_shots
            .iter()
            .filter(|sound| sound.id == "hammer-sound-3")
            .collect::<Vec<_>>();
        assert_eq!(
            cues.len(),
            1,
            "apply_actions then advance_game must still emit the strike"
        );
        assert_eq!(cues[0].restart_serial, original_serial);
    }
    frame(&mut app, 16);
    let mut envelope: Value = serde_json::from_str(&saved_state(&app)).unwrap();
    let mut legacy = app.world().resource::<GameHost>().ui.clone();
    // Reproduce earlier target-local IDs inside an actual public-route domain
    // save, including younger duplicate voices. The domain checksum is unchanged.
    let cue = legacy
        .runtime
        .one_shots
        .iter_mut()
        .find(|sound| sound.id == "hammer-sound-3")
        .unwrap();
    assert_eq!(cue.position_ms, Some(16));
    cue.id = "hammer-hit-0".into();
    let mut younger = cue.clone();
    younger.id = "hammer-target-1".into();
    younger.position_ms = Some(8);
    younger.restart_serial = original_serial + 1;
    let mut mixed = cue.clone();
    mixed.id = "hammer-sound-3".into();
    mixed.position_ms = Some(4);
    mixed.restart_serial = original_serial + 2;
    legacy.runtime.one_shots.extend([younger, mixed]);
    legacy.runtime.one_shots.push(SceneSound {
        id: "unrelated-saved-cue".into(),
        resource_id: "install/sound/wav/card01.wav".into(),
        position_ms: Some(5),
        restart_serial: 99,
        ..Default::default()
    });
    envelope["presentation"] = json!(legacy);
    event(
        &mut app,
        "loadLegacy",
        json!({"payload":envelope.to_string(),"slot":"slot-1","sourceToken":"legacy-hammer-players"}),
    );
    frame(&mut app, 0);
    {
        let host = app.world().resource::<GameHost>();
        assert_eq!(host.ui.screen, Screen::Game, "{}", host.notice);
        let content = SceneContent {
            manifest: &host.catalogs["manifest"],
            maps: &host.catalogs["maps"],
            rules: &host.catalogs["rules"],
        };
        let first = presentation::compose(&content, &host.snapshot, &host.ui);
        let cues = first
            .sounds
            .iter()
            .filter(|sound| sound.resource_id == "install/hammer/sound/gbsd03.wav")
            .collect::<Vec<_>>();
        assert_eq!(
            cues.len(),
            1,
            "the first restored scene must already have one shared buffer, before any clock update"
        );
        assert_eq!(cues[0].id, "hammer-sound-3");
        assert_eq!(
            (cues[0].position_ms, cues[0].restart_serial),
            (Some(16), original_serial)
        );
        let other = host
            .ui
            .runtime
            .one_shots
            .iter()
            .find(|sound| sound.id == "unrelated-saved-cue")
            .unwrap();
        assert_eq!((other.position_ms, other.restart_serial), (Some(5), 99));
    }
    app.world_mut().resource_mut::<GameHost>().loading = false;
    frame(&mut app, 16);
    {
        let host = app.world().resource::<GameHost>();
        let cue = host
            .ui
            .runtime
            .one_shots
            .iter()
            .find(|sound| sound.id == "hammer-sound-3")
            .unwrap();
        assert_eq!(
            (cue.position_ms, cue.restart_serial),
            (Some(32), original_serial),
            "restoring cumulative counts must not replay a consumed call"
        );
    }
    input(
        &mut app,
        json!({"type":"minigameAction","action":"strikeIndex","index":index}),
    );
    frame(&mut app, 1);
    {
        let host = app.world().resource::<GameHost>();
        assert_eq!(
            host.snapshot["pending"]["state"]["targets"][index]["hits"],
            2
        );
        let cues = host
            .ui
            .runtime
            .one_shots
            .iter()
            .filter(|sound| sound.resource_id == "install/hammer/sound/gbsd03.wav")
            .collect::<Vec<_>>();
        assert_eq!(cues.len(), 1);
        assert_eq!(
            (cues[0].position_ms, cues[0].restart_serial),
            (Some(33), original_serial),
            "a new Play call resumes the migrated buffer without rewinding"
        );
    }
    ui(&mut app, UiAction::MainMenu);
    frame(&mut app, 1);
    assert!(
        !app.world()
            .resource::<GameHost>()
            .ui
            .runtime
            .one_shots
            .iter()
            .any(|sound| sound.id.starts_with("hammer-")),
        "leaving the native module must release the migrated buffers"
    );
}

#[test]
fn tracking_summary_enter_keeps_the_last_draw_through_the_real_action_and_tick_schedule() {
    use virtual_life_app::{presentation, scene::SceneContent};
    for correct in [true, false] {
        let mut app = app();
        // An authenticated public-route capture at the first choice. Complete
        // all three feedback loops through public input and visible frame ticks.
        event(
            &mut app,
            "loadLegacy",
            json!({
                "payload":include_str!("../../fixtures/browser-tracking-public.json"),
                "slot":"slot-1","sourceToken":"old-tracking-choice"
            }),
        );
        frame(&mut app, 0);
        {
            let mut host = app.world_mut().resource_mut::<GameHost>();
            assert_eq!(host.ui.screen, Screen::Game, "{}", host.notice);
            assert_eq!(host.snapshot["pending"]["game"], "tracking");
            host.loading = false;
        }
        for _ in 0..4000 {
            let state = app.world().resource::<GameHost>().snapshot["pending"]["state"].clone();
            match state["phase"].as_str().unwrap() {
                "summary" => break,
                "choose" => {
                    let target = state["target"].as_u64().unwrap();
                    input(
                        &mut app,
                        json!({"type":"minigameAction","action":"choose","index":if correct {target} else {(target+1)%5}}),
                    );
                }
                "memorize" => input(
                    &mut app,
                    json!({"type":"minigameAction","action":"startShuffle"}),
                ),
                "reveal" | "shuffleWait" | "shuffle" | "settle" | "roundResult" => {}
                phase => panic!("unexpected public tracking phase {phase}"),
            }
            frame(&mut app, 71);
        }
        let before: Value = serde_json::from_str(&saved_state(&app)).unwrap();
        {
            let state = &app.world().resource::<GameHost>().snapshot["pending"]["state"];
            assert_eq!(state["phase"], "summary");
            assert_eq!(state["round"], 3);
            assert_eq!(state["correct"], if correct { 3 } else { 0 });
        }
        // This is the production ordering: apply_actions handles Enter, then
        // advance_game ticks the domain and composes that same visible frame.
        input(
            &mut app,
            json!({"type":"minigameAction","action":"finishSummary"}),
        );
        frame(&mut app, 1);
        {
            let host = app.world().resource::<GameHost>();
            let state = &host.snapshot["pending"]["state"];
            assert_eq!(
                state["phase"], "summary",
                "Enter must not skip the final displayed frame"
            );
            assert_eq!(state["summaryExitRequested"], true);
            assert_eq!(state["summaryFinished"], true);
            let content = SceneContent {
                manifest: &host.catalogs["manifest"],
                maps: &host.catalogs["maps"],
                rules: &host.catalogs["rules"],
            };
            let scene = presentation::compose(&content, &host.snapshot, &host.ui);
            if correct {
                assert!(
                    scene
                        .sprites
                        .iter()
                        .any(|sprite| sprite.resource_id == "install/gbs/wina.flc"
                            && sprite.x == 192
                            && sprite.y == 137)
                );
            } else {
                assert!(
                    scene
                        .sprites
                        .iter()
                        .any(|sprite| sprite.resource_id == "install/gbs/gas04.bmp"
                            && sprite.y == 10)
                );
            }
            assert!(state["reward"].is_null());
            let after: Value = serde_json::from_str(&saved_state(&app)).unwrap();
            assert_eq!(
                after["state"]["rng"], before["state"]["rng"],
                "the last summary draw must not begin bonus RNG early"
            );
        }
        frame(&mut app, 1);
        let host = app.world().resource::<GameHost>();
        assert!(host.error.is_none());
        if correct {
            assert_eq!(host.snapshot["pending"]["state"]["phase"], "reward");
            assert!(host.snapshot["pending"]["state"]["reward"].is_object());
        } else {
            assert_ne!(
                host.snapshot["pending"]["game"], "tracking",
                "the zero-correct result exits after its last loss frame"
            );
        }
    }
}

#[test]
fn occupied_native_slots_stop_automatic_legacy_conversion_until_a_manual_slot_is_selected() {
    let mut app = app();
    let legacy = saved_state(&app);
    let mut catalog = save_catalog();
    catalog["legacy"][0]["valid"] = json!(true);
    catalog["slots"][0] =
        json!({"slot":"native-0","valid":true,"occupied":true,"token":"existing-native"});
    open_saves_with(&mut app, catalog.clone());
    ui(&mut app, UiAction::RestoreLegacy);
    let load = request(&app, "loadLegacy");
    reply(
        &mut app,
        load.id,
        "loadLegacy",
        json!({"payload":legacy,"slot":"slot-1","sourceToken":"source-version"}),
    );
    assert!(
        app.world()
            .resource::<GameHost>()
            .notice
            .contains("目标槽已有记录")
    );
    prepare(&mut app);
    assert!(
        !app.world()
            .resource::<PlatformRequests>()
            .0
            .iter()
            .any(|r| r.operation == "migrate")
    );
    app.world_mut().resource_mut::<GameHost>().loading = false;
    open_saves_with(&mut app, catalog);
    ui(&mut app, UiAction::SelectSave(2));
    ui(&mut app, UiAction::Save);
    assert!(app.world().resource::<GameHost>().ui.saves.confirm);
    ui(&mut app, UiAction::ConfirmSave);
    let save = request(&app, "save");
    assert_eq!(save.payload["slot"], "native-2");
    assert!(save.payload["expected"].is_null());
    assert_eq!(save.payload["migration"]["sourceToken"], "source-version");
}

#[test]
fn invalid_native_import_cannot_commit_or_replace_live_progress() {
    let mut app = app();
    let before = saved_state(&app);
    let id = restore_request(&mut app, "import");
    app.world_mut().resource_mut::<PlatformRequests>().0.clear();
    reply(
        &mut app,
        id,
        "import",
        json!({"format":"virtual-life-native-save","payload":"00".repeat(7980)}),
    );
    assert_eq!(saved_state(&app), before);
    assert!(
        !app.world()
            .resource::<PlatformRequests>()
            .0
            .iter()
            .any(|r| r.operation == "commitImport")
    );
    assert!(!app.world().resource::<GameHost>().notice.is_empty());
}

#[test]
fn style_belongs_to_the_page_and_never_to_a_save_or_device_setting() {
    use virtual_life_app::scene::GraphicsStyle;
    let mut app = app();
    for (style, name) in [
        (GraphicsStyle::Original, Value::Null),
        (GraphicsStyle::Hd, json!("2dhd")),
        (GraphicsStyle::Diorama, json!("3d")),
    ] {
        let mut init = catalog();
        init["graphicsStyle"] = name;
        init["settings"]["graphicsStyle"] = json!("2dhd");
        event(&mut app, "init", init);
        frame(&mut app, 0);
        assert_eq!(app.world().resource::<PixelCanvas>().style, style);
        let ui = serde_json::to_value(&app.world().resource::<GameHost>().ui).unwrap();
        assert!(ui.get("graphics_style").is_none() && ui.get("graphicsStyle").is_none());
    }
}
