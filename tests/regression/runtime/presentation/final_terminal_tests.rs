//! Real final-battle ticks must finish the domain before releasing its last
//! native surfaces. Original sequences 2/3 provide every combat field and RNG;
//! 0044528A..004453C7 provides the submit/wait/destruction ordering. The original
//! vector recorder stubs the red helper, so these tests do not claim its RGB.
//!
//! The save owner is the existing controlled final entry, not a natural full
//! life. The hover samples below are explicit presentation stress: current web
//! hit-testing ignores disabled terminal cards. No combat result, actor frame,
//! expected draw record or RNG result is assigned to reach the terminal tick.
use super::*;
use crate::{
    PlatformEvents, PlatformRequests,
    pixels::{ImageBank, PixelCanvas},
    runtime::{CurrentScene, GameHost, GamePlugin},
};
use bevy::prelude::*;
use std::{path::PathBuf, sync::OnceLock};
use virtual_life_core::{
    FrameStep, GameEffectKind, GameSession,
    final_battle::{FinalBattleGame, FinalBattleInput, FinalBattlePhase, FinalBattleRules},
    rng::ReplayRng,
};

const LOSS: &str = "cd/data/endfight/bosswin.flc";
const WIN: &str = "cd/data/endfight/xmb09.flc";
const LOSS_SOUND: &str = "final-cue-install/sound/f0/f0sb02.wav";
const WIN_SOUND: &str = "final-cue-install/sound/f0/f0sd04.wav";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}
fn read(path: &str) -> Value {
    serde_json::from_slice(&virtual_life_integration::read(root().join(path)).unwrap()).unwrap()
}
fn native() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| {
        let value = read("tests/fixtures/original-final-battle.json");
        assert_eq!(
            value["sourceSha256"],
            "e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0"
        );
        value
    })
}
fn catalogs() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut manifest = read("assets/manifest.json");
        manifest["_objects"] = Value::Object(
            manifest["objects"]
                .as_array()
                .unwrap()
                .iter()
                .map(|object| {
                    (
                        object["sha256"].as_str().unwrap().to_owned(),
                        object.clone(),
                    )
                })
                .collect(),
        );
        manifest["_nativeProfile"] = read("assets/catalog/native-profile.json");
        json!({"manifest":manifest,"maps":read("assets/catalog/maps.json"),
            "rules":read("assets/catalog/rules.json"),"events":read("assets/catalog/events.json"),
            "questionnaires":read("assets/catalog/questionnaires.json")})
    })
}
fn content() -> SceneContent<'static> {
    let data = catalogs();
    SceneContent {
        manifest: &data["manifest"],
        maps: &data["maps"],
        rules: &data["rules"],
    }
}
fn session() -> GameSession {
    let mut content = catalogs()["maps"].clone();
    for key in ["rules", "events", "questionnaires"] {
        content[key] = catalogs()[key].clone();
    }
    GameSession::from_content(content).unwrap()
}
fn source(resource: &str) -> Vec<u8> {
    let manifest = &catalogs()["manifest"];
    let hash = manifest["resources"][resource]["sha256"]
        .as_str()
        .unwrap_or_else(|| panic!("missing original resource {resource}"));
    virtual_life_integration::read(
        root().join(manifest["_objects"][hash]["path"].as_str().unwrap()),
    )
    .unwrap()
}
fn image_bank() -> crate::assets::AssetStore {
    let mut bank = crate::assets::AssetStore::default();
    bank.glyphs = Some(read("assets/catalog/glyphs.json"));
    bank.has_glyphs = true;
    let pixels = source(crate::font::UI_FONT_RESOURCE);
    bank.insert(crate::font::UI_FONT_RESOURCE.into(), pixels);
    bank
}
fn saved(app: &App) -> String {
    app.world()
        .resource::<GameHost>()
        .session
        .as_ref()
        .unwrap()
        .save()
}
fn state(app: &App) -> Value {
    serde_json::from_str::<Value>(&saved(app)).unwrap()["state"].clone()
}
fn scene(app: &App) -> SceneFrame {
    app.world().resource::<CurrentScene>().0.clone()
}
fn check(app: &App) {
    let host = app.world().resource::<GameHost>();
    assert!(host.error.is_none(), "{:?}", host.error);
    assert!(
        host.ui.profile["_nativeError"].is_null(),
        "{:?}",
        host.ui.profile["_nativeError"]
    );
    assert!(
        app.world()
            .resource::<crate::assets::AssetStore>()
            .failures
            .is_empty()
    );
}
fn ready(app: &mut App) {
    // Use exactly the assets requested by production prepare_scene. Loading
    // passes use test-clock zero and cannot spend palette waits or domain time.
    for _ in 0..8 {
        check(app);
        if !app.world().resource::<GameHost>().loading {
            return;
        }
        let requests = app
            .world_mut()
            .resource_mut::<PlatformRequests>()
            .0
            .drain(..)
            .collect::<Vec<_>>();
        for request in requests
            .iter()
            .filter(|request| request.operation == "asset")
        {
            let id = request.payload["resourceId"].as_str().unwrap();
            app.world_mut()
                .resource_mut::<crate::assets::AssetStore>()
                .insert(id.into(), source(id));
        }
        app.update();
    }
    panic!("final/ending assets did not become ready");
}
fn tick(app: &mut App, elapsed_ms: u32) {
    app.world_mut().resource_mut::<GameHost>().manual_frame = Some(elapsed_ms);
    app.update();
    ready(app);
    check(app);
}
fn compare_native(
    game: &FinalBattleGame,
    rng: &ReplayRng,
    record: &Value,
    sequence: usize,
    index: usize,
) {
    let actual = serde_json::to_value(game).unwrap();
    for (field, expected) in record["after"].as_object().unwrap() {
        let actual = match field.as_str() {
            "rngState" => json!(rng.state),
            "rngDraws" => json!(rng.draws),
            _ => actual[field].clone(),
        };
        assert_eq!(
            actual, *expected,
            "original sequence {sequence}, frame {index}, {field}"
        );
    }
}
fn replay(
    game: &mut FinalBattleGame,
    rules: &FinalBattleRules,
    rng: &mut ReplayRng,
    record: &Value,
    sequence: usize,
    index: usize,
) {
    if let Some(action) = record["action"].as_str() {
        game.action(
            action,
            record["index"].as_u64().map(|value| value as usize),
            rules,
        )
        .unwrap();
    }
    game.tick(record["elapsedMs"].as_u64().unwrap() as u32, rules, rng)
        .unwrap();
    compare_native(game, rng, record, sequence, index);
}
fn controlled_owner(game: &FinalBattleGame, rng: &ReplayRng) -> GameSession {
    // Source SHA256 cf5a7bc30e49fb1a1cba53e77eff96470ddd8c06bf262fc74ebbe577588d9da3.
    // engine/evidence_tests.rs constructed this legacy final entry and reached
    // Playing through real continue/tick commands; it is not a full-life route.
    let original = read("tests/fixtures/browser-final-combat.json")["state"].clone();
    assert_eq!(original["hostActivity"]["kind"], "finalBattle");
    assert_eq!(original["pending"]["state"]["clockMs"], 7819);
    assert!(original["vm"].is_null());
    let mut controlled = original.clone();
    controlled["hostActivity"]["game"] = json!(game);
    controlled["pending"]["state"] = json!(game);
    controlled["rng"] = json!(rng);
    let mut untouched = controlled.clone();
    for path in ["hostActivity", "pending", "rng"] {
        untouched[path] = original[path].clone();
    }
    assert_eq!(
        untouched, original,
        "the controlled graft changes only game, duplicate pending and RNG"
    );
    let mut session = session();
    let encoded = session.save_test_state(controlled.clone()).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&encoded).unwrap()["state"],
        controlled
    );
    assert!(session.restore_legacy_save(&encoded).ok);
    assert_eq!(
        controlled["blockers"],
        json!([
            "fortune_records_32_33_37_uninitialized_original_memory",
            "final_bonus_cards_37_and_above_overwrite_original_heap_pointers",
            "original_event_nonadvancing_opcode_zero",
        ])
    );
    controlled["blockers"] = json!([]);
    assert_eq!(
        serde_json::from_str::<Value>(&session.save()).unwrap()["state"],
        controlled,
        "only the three documented repaired legacy labels are normalized"
    );
    session
}
fn app(game: GameSession, hover_stress: bool) -> App {
    let mut host = GameHost::default();
    host.snapshot = json!(game.snapshot());
    host.session = Some(game);
    host.catalogs = catalogs().clone();
    host.test_clock = true;
    host.loading = false;
    host.notice.clear();
    host.ui.screen = Screen::Game;
    host.ui.pointer = (40, 410);
    if hover_stress {
        host.ui.hover = Some("final-card-0".into());
    }
    // A deterministic available device, without physical completion feedback.
    // This checks retained player ownership; browser tests cover actual PCM.
    host.ui.runtime.device_audio = true;
    update_presentation(&content(), &host.snapshot, &mut host.ui, 0);
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<PlatformEvents>()
        .init_resource::<PlatformRequests>()
        .add_plugins(GamePlugin::<PixelCanvas>::default())
        .insert_resource(host)
        .insert_resource(image_bank());
    // GamePlugin runs receive/apply/advance/prepare_scene/compose_pixels in
    // production order. CurrentScene and PixelCanvas below are those actual
    // submissions, never a later recomposition of the old domain snapshot.
    let before = saved(&app);
    app.update();
    ready(&mut app);
    assert_eq!(saved(&app), before);
    app
}
struct Boundary {
    app: App,
    terminal: FinalBattleGame,
    rng: ReplayRng,
    expected_domain: String,
}
fn boundary(sequence: usize, hover_stress: bool) -> Boundary {
    let row = &native()["sequences"][sequence];
    let records = row["frames"].as_array().unwrap();
    assert_eq!(records.len(), if sequence == 2 { 273 } else { 1260 });
    let rules: FinalBattleRules =
        serde_json::from_value(catalogs()["rules"]["finalBattle"].clone()).unwrap();
    let mut game = FinalBattleGame::new(
        FinalBattleInput {
            sex: 0,
            career: -1,
            life_level: 1,
            equipped_count: 0,
            valuation: [0; 14],
        },
        &rules,
    )
    .unwrap();
    // Exact existing original harness baseline. All later fields are obtained
    // by executing its actual action/tick prefix, never by loading an after row.
    game.phase = FinalBattlePhase::Playing;
    game.hp = 30000;
    game.displayed_hp = 30000;
    game.power = 20;
    let mut initial = json!(game);
    for (key, value) in row["initial"].as_object().unwrap() {
        initial[key] = value.clone();
    }
    game = serde_json::from_value(initial).unwrap();
    let mut rng = ReplayRng::new(row["seed"].as_u64().unwrap());
    // Eight real display iterations establish an actual previous front and
    // advance the controlled hover's strict 100ms clock before the last tick.
    let tail = records.len() - 9;
    for (index, record) in records.iter().take(tail).enumerate() {
        replay(&mut game, &rules, &mut rng, record, sequence, index);
    }
    let mut app = app(controlled_owner(&game, &rng), hover_stress);
    for (index, record) in records.iter().enumerate().skip(tail).take(8) {
        assert!(
            record["action"].is_null(),
            "the native terminal-track tail has no input"
        );
        replay(&mut game, &rules, &mut rng, record, sequence, index);
        tick(&mut app, record["elapsedMs"].as_u64().unwrap() as u32);
        let state = state(&app);
        assert_eq!(state["hostActivity"]["game"], json!(game));
        assert_eq!(state["pending"]["state"], json!(game));
        assert_eq!(state["rng"], json!(rng));
    }
    assert!(!game.finished);
    let before_rng = rng.clone();
    replay(
        &mut game,
        &rules,
        &mut rng,
        records.last().unwrap(),
        sequence,
        records.len() - 1,
    );
    assert!(game.finished);
    assert_eq!((rng.state, rng.draws), (before_rng.state, before_rng.draws));
    assert_eq!(
        (game.hp, game.enemy_hp),
        if sequence == 2 {
            (0, 29970)
        } else {
            (53670, 0)
        }
    );
    let mut reference = session();
    assert!(reference.restore(&saved(&app)).ok);
    let response = reference.frame(FrameStep { elapsed_ms: 17 });
    assert!(response.ok, "{:?}", response.error);
    assert_eq!(
        response
            .events
            .iter()
            .filter(|event| event.kind == GameEffectKind::LifeCompleted)
            .count(),
        1
    );
    let expected_domain = reference.save();
    let settled: Value = serde_json::from_str(&expected_domain).unwrap();
    assert_eq!(settled["state"]["pending"]["kind"], "ending");
    assert_eq!(settled["state"]["hostActivity"]["kind"], "ending");
    assert_eq!(settled["state"]["rng"], json!(rng));
    Boundary {
        app,
        terminal: game,
        rng,
        expected_domain,
    }
}
fn actor(frame: &SceneFrame, resource: &str, expected: u32) {
    let actors: Vec<_> = frame
        .sprites
        .iter()
        .filter(|sprite| sprite.resource_id == resource)
        .collect();
    assert_eq!(
        actors.len(),
        1,
        "the original final-battle surface must contain {resource} frame {expected}"
    );
    assert_eq!(
        (actors[0].frame, actors[0].x, actors[0].y),
        (expected, 0, 0)
    );
}
fn sprite<'a>(frame: &'a SceneFrame, id: &str) -> &'a SceneSprite {
    let matches: Vec<_> = frame
        .sprites
        .iter()
        .filter(|sprite| sprite.id == id)
        .collect();
    assert_eq!(matches.len(), 1, "one retained {id}");
    matches[0]
}
fn sound<'a>(frame: &'a SceneFrame, id: &str) -> &'a SceneSound {
    let matches: Vec<_> = frame.sounds.iter().filter(|sound| sound.id == id).collect();
    assert_eq!(matches.len(), 1, "one retained player {id}");
    matches[0]
}
fn frozen_sprites(frame: &SceneFrame) -> Vec<SceneSprite> {
    frame
        .sprites
        .iter()
        .cloned()
        .map(|mut sprite| {
            sprite.playback = None;
            sprite
        })
        .collect()
}
fn assert_front(app: &mut App, submitted: &SceneFrame) {
    let actual = scene(app);
    actor(&actual, LOSS, 23);
    assert_eq!(
        frozen_sprites(&actual),
        frozen_sprites(submitted),
        "red waits recolor the actually submitted front, not the newest hover/domain state"
    );
    assert_eq!(actual.texts, submitted.texts);
    assert_eq!(actual.fills, submitted.fills);
    // This is a captured-plane preservation oracle, deliberately excluding
    // palette RGB correctness. That has a separately sourced instruction/GDI
    // test. Recolor the actual earlier submission with today's palette only.
    let mut recolored = submitted.clone();
    recolored.palette = actual.palette.clone();
    recolored.palette_rgba = actual.palette_rgba.clone();
    recolored.palette_sections = actual.palette_sections.clone();
    recolored.palette_overrides = actual.palette_overrides.clone();
    recolored.palette_ops = actual.palette_ops.clone();
    recolored.color_scale = actual.color_scale;
    let mut expected = PixelCanvas::default();
    expected.compose(&recolored, &mut app.world_mut().resource_mut::<ImageBank>());
    assert_eq!(
        app.world().resource::<PixelCanvas>().rgba,
        expected.rgba,
        "production compose_pixels preserves the entire captured front under the new palette"
    );
}
fn barrier(app: &App, expected_domain: &str, rng: &ReplayRng) {
    assert_eq!(
        saved(app),
        expected_domain,
        "presentation cannot re-settle or tick the already live ending"
    );
    assert_eq!(state(app)["rng"], json!(rng));
    let frame = scene(app);
    assert!(
        frame.controls.is_empty(),
        "ending/gameplay input cannot overtake the last native submission"
    );
    assert!(
        frame.tick.is_none(),
        "endingTick stays behind the final native cleanup"
    );
    assert!(
        app.world()
            .resource::<GameHost>()
            .ui
            .runtime
            .sequence
            .as_ref()
            .is_some_and(|sequence| sequence
                .cues
                .front()
                .is_some_and(|cue| cue.kind == "final-battle-ending"))
    );
}
fn prepare_live_audio(app: &mut App, id: &str) -> SceneSound {
    let mut host = app.world_mut().resource_mut::<GameHost>();
    let sound = host
        .ui
        .runtime
        .one_shots
        .iter_mut()
        .find(|sound| sound.id == id)
        .unwrap();
    // Controlled device-feedback witness: an existing fixed player is paused
    // at a nonzero cursor. The next genuine terminal Play must resume it once.
    sound.position_ms = Some(137);
    sound.paused = true;
    sound.clone()
}
fn retained_audio(app: &App, before: &SceneSound) {
    let frame = scene(app);
    let live = sound(&frame, &before.id);
    assert_eq!(
        (&live.resource_id, live.restart_serial, live.position_ms),
        (&before.resource_id, before.restart_serial, Some(137))
    );
    assert!(live.preserve_cursor && !live.paused && !live.looped);
    assert!(sound(&frame, "final-music").looped);
}
fn cleanup(app: &mut App, expected_domain: &str) {
    // 00457050 computes 83 palette writes without a GetTickCount/Sleep loop.
    // One cleanup pass performs darken/clear/restore/destruction; it must not
    // turn the unused argument6 into 83 timed frames or a 600ms animation.
    tick(app, 1);
    assert_eq!(
        saved(app),
        expected_domain,
        "the cleanup update itself still belongs to the barrier"
    );
    let frame = scene(app);
    assert!(
        !frame
            .sprites
            .iter()
            .any(|sprite| sprite.id.starts_with("final-"))
    );
    assert!(
        !frame
            .sounds
            .iter()
            .any(|sound| sound.id.starts_with("final-"))
    );
    assert!(
        !app.world()
            .resource::<GameHost>()
            .ui
            .runtime
            .one_shots
            .iter()
            .any(|sound| sound.id.starts_with("final-"))
    );
    assert!(!sequence_active(&app.world().resource::<GameHost>().ui));
    assert_eq!(frame.tick.as_ref().unwrap()["type"], "endingTick");
    assert!(
        frame
            .controls
            .iter()
            .any(|control| control.id.starts_with("ending-"))
    );
    tick(app, 1);
    assert_ne!(
        saved(app),
        expected_domain,
        "the next ordinary update may finally advance Ending"
    );
}

#[test]
fn final_loss_keeps_the_submitted_front_for_all_83_waits_before_its_last_flip() {
    let Boundary {
        mut app,
        terminal,
        rng,
        expected_domain,
    } = boundary(2, true);
    let front = scene(&app);
    actor(&front, LOSS, 23);
    assert_eq!(sprite(&front, "final-card-hover-0").frame, 1);
    assert_eq!(
        (
            sprite(&front, "shell-cursor").x,
            sprite(&front, "shell-cursor").y
        ),
        (40, 410)
    );
    let audio = prepare_live_audio(&mut app, LOSS_SOUND);
    {
        let mut host = app.world_mut().resource_mut::<GameHost>();
        // Explicit presentation stress after the actual old front was drawn.
        // Neither the native sequence nor any domain field is altered.
        host.ui.pointer = (105, 410);
        host.ui.hover = Some("final-card-1".into());
    }
    tick(&mut app, 17);
    assert_eq!(
        saved(&app),
        expected_domain,
        "business completion is immediate, including exact RNG and ending bytes"
    );
    // First expected BEFORE failure: current code has already replaced this
    // real bosswin23 front with the ending scene and discarded bosswin24.
    assert_front(&mut app, &front);
    barrier(&app, &expected_domain, &rng);
    retained_audio(&app, &audio);
    let clocks = app.world().resource::<GameHost>().ui.profile["_finalCardClocks"].clone();
    assert_eq!(
        clocks["clock"],
        json!(terminal.clock_ms),
        "advance final card clocks once before starting the red waits"
    );
    assert_eq!(clocks["hover"][1]["frame"], 0);
    assert_eq!(clocks["hover"][1]["first"], false);
    {
        let mut host = app.world_mut().resource_mut::<GameHost>();
        host.ui.pointer = (620, 470);
        host.ui.hover = None;
    }
    // Step1 is immediate, then each of 83 steps owns a >=10ms wait. The
    // terminal combat's preceding17ms must not pay the first wait in advance.
    let mut elapsed = 0;
    for dt in [1, 8, 1]
        .into_iter()
        .chain(std::iter::repeat_n(10, 81))
        .chain([9])
    {
        tick(&mut app, dt);
        elapsed += dt;
        assert_front(&mut app, &front);
        barrier(&app, &expected_domain, &rng);
        retained_audio(&app, &audio);
        assert_eq!(
            app.world().resource::<GameHost>().ui.profile["_finalCardClocks"],
            clocks,
            "palette writes must not re-run the already drawn cards"
        );
    }
    assert_eq!(elapsed, 829);
    tick(&mut app, 1);
    let last = scene(&app);
    actor(&last, LOSS, 24);
    assert_eq!(sprite(&last, "final-card-hover-1").frame, 0);
    assert!(
        !last
            .sprites
            .iter()
            .any(|sprite| sprite.id == "final-card-hover-0")
    );
    assert_eq!(
        (
            sprite(&last, "shell-cursor").x,
            sprite(&last, "shell-cursor").y
        ),
        (105, 410),
        "terminal cursor was latched before the wait, not sampled from live UI at Flip"
    );
    barrier(&app, &expected_domain, &rng);
    retained_audio(&app, &audio);
    cleanup(&mut app, &expected_domain);
}

#[test]
fn final_victory_submits_frame_62_then_destroys_its_players_without_a_timed_darken() {
    let Boundary {
        mut app,
        terminal,
        rng,
        expected_domain,
    } = boundary(3, false);
    let before = scene(&app);
    actor(&before, WIN, 61);
    assert_eq!(sprite(&before, "final-background").frame, 0);
    let audio = prepare_live_audio(&mut app, WIN_SOUND);
    tick(&mut app, 17);
    assert_eq!(saved(&app), expected_domain);
    let final_scene = scene(&app);
    // First expected BEFORE failure: the domain ended correctly but its
    // genuine final xmb09 draw was discarded before the application's submit.
    actor(&final_scene, WIN, 62);
    assert_eq!(sprite(&final_scene, "final-background").frame, 1);
    assert_eq!(terminal.clock_ms, 21420);
    barrier(&app, &expected_domain, &rng);
    retained_audio(&app, &audio);
    let pixels = app.world().resource::<PixelCanvas>().rgba.clone();
    for _ in 0..3 {
        tick(&mut app, 0);
        assert_eq!(app.world().resource::<PixelCanvas>().rgba, pixels);
        assert_eq!(frozen_sprites(&scene(&app)), frozen_sprites(&final_scene));
        barrier(&app, &expected_domain, &rng);
        retained_audio(&app, &audio);
    }
    cleanup(&mut app, &expected_domain);
}

#[test]
fn final_terminal_play_is_consumed_once_while_the_red_wait_owns_the_same_player() {
    let Boundary {
        mut app,
        rng,
        expected_domain,
        ..
    } = boundary(2, false);
    let audio = prepare_live_audio(&mut app, LOSS_SOUND);
    tick(&mut app, 17);
    // First expected BEFORE failure: module-switch cleanup has already
    // removed this live final buffer instead of resuming its terminal Play.
    retained_audio(&app, &audio);
    barrier(&app, &expected_domain, &rng);
    {
        let mut host = app.world_mut().resource_mut::<GameHost>();
        // Probe event consumption independently of the helper's own serial:
        // a later device pause must survive a palette update. Replaying the
        // terminal Play would incorrectly clear this marker on the same ID.
        host.ui
            .runtime
            .one_shots
            .iter_mut()
            .find(|sound| sound.id == LOSS_SOUND)
            .unwrap()
            .paused = true;
    }
    for dt in [1, 8, 1, 10] {
        tick(&mut app, dt);
        let frame = scene(&app);
        let live = sound(&frame, LOSS_SOUND);
        assert!(
            live.paused,
            "a palette update must not consume terminal Play again"
        );
        assert_eq!(
            (live.restart_serial, live.position_ms),
            (audio.restart_serial, Some(137))
        );
        barrier(&app, &expected_domain, &rng);
    }
}

#[path = "support/final_terminal_restore_tests.rs"]
mod restore_tests;
