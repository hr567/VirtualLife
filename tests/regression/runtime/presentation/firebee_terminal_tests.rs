//! The last Firebee gameplay submission precedes bonus/VM continuation.
//! Public cases restore the original life-probe save byte for byte. The two
//! original-vector cases explicitly control their initial game/RNG state;
//! they are not newly captured public routes or original GUI observations.
use super::*;
use crate::runtime::{GameHost, advance_game};
use bevy::prelude::*;
use std::{path::PathBuf, sync::OnceLock};
use virtual_life_core::{
    FrameStep, GameSession,
    firebee::{FirebeeGame, FirebeePhase, FirebeeTrack},
    rng::ReplayRng,
};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}
fn read(path: &str) -> Value {
    serde_json::from_slice(&virtual_life_integration::read(root().join(path)).unwrap()).unwrap()
}
fn catalogs() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| json!({"manifest":read("assets/manifest.json"),
        "maps":read("assets/catalog/maps.json"), "rules":read("assets/catalog/rules.json"),
        "events":read("assets/catalog/events.json"), "questionnaires":read("assets/catalog/questionnaires.json")}))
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
    let data = catalogs();
    let mut rules = data["maps"].clone();
    for key in ["rules", "events", "questionnaires"] {
        rules[key] = data[key].clone();
    }
    GameSession::from_content(rules).unwrap()
}
fn public_session() -> GameSession {
    // SHA256 f78cc513eb1ebd4db841a61ad5cc9a14b9d60d5ee485913438e1b55945ca6c3f.
    let payload = virtual_life_integration::read_to_string(
        root().join("tests/fixtures/public-captures/minigame-firebee-playing.state.json"),
    )
    .unwrap();
    let envelope: Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(
        envelope["checksum"],
        "0bea8f08b6d76143ae8ebe24d18f97252675a8e715a1bb075fdecbea5a5e28d0"
    );
    let mut game = session();
    let restored = game.restore(&payload);
    assert!(
        restored.ok,
        "unaltered public checkpoint: {:?}",
        restored.error
    );
    assert_eq!(
        game.save(),
        payload,
        "do not rewrite the public state, RNG, VM or checksum"
    );
    let opening = json!(game.snapshot());
    assert_eq!(opening["pending"]["game"], "firebee");
    assert_eq!(opening["pending"]["state"]["phase"], "playing");
    assert_eq!(opening["pending"]["state"]["clockMs"], 142);
    assert_eq!(opening["pending"]["state"]["score"], 0);
    for key in ["enemyShots", "playerShots"] {
        assert_eq!(opening["pending"]["state"][key], json!([]));
    }
    game
}
fn app(game: GameSession) -> App {
    let mut host = GameHost::default();
    host.snapshot = json!(game.snapshot());
    host.session = Some(game);
    host.catalogs = catalogs().clone();
    host.loading = false;
    host.test_clock = true;
    host.ui.screen = Screen::Game;
    host.ui.pointer = (-1, -1);
    // An available device with no completion feedback keeps native tails live.
    // This asserts ownership/identity, not physical PCM playback.
    host.ui.runtime.device_audio = true;
    update_presentation(&content(), &host.snapshot, &mut host.ui, 0);
    let mut app = App::new();
    app.insert_resource(host)
        .insert_resource(Time::<bevy::time::Real>::default())
        .add_systems(Update, advance_game);
    app
}
fn check(app: &App) {
    let host = app.world().resource::<GameHost>();
    assert!(host.error.is_none(), "{:?}", host.error);
    assert!(
        host.ui.profile["_nativeError"].is_null(),
        "{:?}",
        host.ui.profile["_nativeError"]
    );
}
fn tick(app: &mut App, elapsed_ms: u32) {
    app.world_mut().resource_mut::<GameHost>().manual_frame = Some(elapsed_ms);
    app.update();
    check(app);
}
fn input(app: &mut App, left: bool, right: bool, fire: bool) {
    app.world_mut().resource_mut::<GameHost>().send(json!({
        "type":"minigameAction", "action":"input", "left":left, "right":right, "fire":fire
    }));
    check(app);
}
fn domain(app: &App) -> String {
    app.world()
        .resource::<GameHost>()
        .session
        .as_ref()
        .unwrap()
        .save()
}
fn state(app: &App) -> Value {
    serde_json::from_str::<Value>(&domain(app)).unwrap()["state"].clone()
}
fn snapshot(app: &App) -> Value {
    app.world().resource::<GameHost>().snapshot.clone()
}
fn draw(app: &App) -> SceneFrame {
    let host = app.world().resource::<GameHost>();
    compose(&content(), &host.snapshot, &host.ui)
}
fn score(frame: &SceneFrame) -> &str {
    &frame
        .texts
        .iter()
        .find(|text| text.id == "firebee-score")
        .expect("the submitted gameplay frame has its original score text")
        .text
}
fn sprite<'a>(frame: &'a SceneFrame, id: &str) -> &'a SceneSprite {
    let found: Vec<_> = frame
        .sprites
        .iter()
        .filter(|sprite| sprite.id == id)
        .collect();
    assert_eq!(found.len(), 1, "expected exactly one submitted {id}");
    found[0]
}
fn gameplay(frame: &SceneFrame, game: &FirebeeGame, drawn_score: i16, terminal: bool) {
    assert_eq!(
        sprite(frame, "firebee-board").resource_id,
        "install/firebee/back.bmp"
    );
    assert_eq!(
        score(frame),
        drawn_score.to_string(),
        "00446002/0044601D draws score before this loop's collision rewards"
    );
    let player = sprite(frame, "firebee-player");
    assert_eq!((player.x, player.y), (game.player_x, 350));
    assert_eq!(
        frame
            .sprites
            .iter()
            .filter(|sprite| sprite.id.starts_with("firebee-enemy-"))
            .count(),
        game.drawn_enemies.len()
    );
    for (index, enemy) in game.drawn_enemies.iter().enumerate() {
        let actual = sprite(frame, &format!("firebee-enemy-{index}"));
        let name = if enemy.row == 15 {
            "xma01".to_owned()
        } else {
            format!("mos{:02}a", enemy.row + 1)
        };
        assert_eq!(actual.resource_id, format!("install/firebee/{name}.flc"));
        assert_eq!(
            (actual.x, actual.y, actual.frame),
            (enemy.x, enemy.y, enemy.frame)
        );
    }
    for (id, resource, shots) in [
        (
            "drawnEnemyShots",
            "install/firebee/shut02.bmp",
            &game.drawn_enemy_shots,
        ),
        (
            "drawnPlayerShots",
            "install/firebee/shut01.bmp",
            &game.drawn_player_shots,
        ),
    ] {
        assert_eq!(
            frame
                .sprites
                .iter()
                .filter(|sprite| sprite.id.starts_with(&format!("{id}-")))
                .count(),
            shots.len()
        );
        for (index, point) in shots.iter().enumerate() {
            let actual = sprite(frame, &format!("{id}-{index}"));
            assert_eq!(actual.resource_id, resource);
            assert_eq!(
                (actual.x, actual.y),
                (i32::from(point[0]), i32::from(point[1]))
            );
        }
    }
    assert_eq!(
        frame
            .sprites
            .iter()
            .filter(|sprite| sprite.id.starts_with("firebee-explosion-"))
            .count(),
        game.drawn_explosions.len()
    );
    for (index, explosion) in game.drawn_explosions.iter().enumerate() {
        let actual = sprite(frame, &format!("firebee-explosion-{index}"));
        assert_eq!(actual.resource_id, "install/firebee/bomb.flc");
        assert_eq!(
            (actual.x, actual.y, actual.frame),
            (explosion.x, explosion.y, explosion.frame)
        );
    }
    if game.failed {
        let death = sprite(frame, "firebee-death");
        assert_eq!(death.resource_id, "install/firebee/jb.flc");
        assert_eq!(
            (death.x, death.y, death.frame),
            (game.death.x, game.death.y, game.death.frame)
        );
    } else {
        assert!(
            !frame
                .sprites
                .iter()
                .any(|sprite| sprite.id == "firebee-death")
        );
    }
    assert!(
        !frame
            .sprites
            .iter()
            .any(|sprite| sprite.id.starts_with("bonus-"))
    );
    if terminal {
        assert!(
            frame.controls.is_empty(),
            "the last native submit accepts no new gameplay/reward input"
        );
        assert!(
            frame.tick.is_none(),
            "the last native submit cannot advance the settled domain"
        );
    }
}
fn native_effects(frame: &SceneFrame) -> Vec<SceneSound> {
    frame
        .sounds
        .iter()
        .filter(|sound| sound.id.starts_with("firebee-cue-"))
        .cloned()
        .collect()
}
fn retained_audio(before: &[SceneSound], frame: &SceneFrame) {
    for old in before {
        let matching: Vec<_> = frame
            .sounds
            .iter()
            .filter(|sound| sound.id == old.id)
            .collect();
        assert_eq!(
            matching.len(),
            1,
            "native fixed buffer {} survives the final draw",
            old.id
        );
        let actual = matching[0];
        assert_eq!(
            (
                &actual.resource_id,
                actual.restart_serial,
                actual.position_ms
            ),
            (&old.resource_id, old.restart_serial, old.position_ms)
        );
        assert!(actual.preserve_cursor && !actual.paused && !actual.looped);
    }
    for (id, resource) in [
        ("firebee-music", "install/sound/gb/gbsg01.wav"),
        ("firebee-engine", "install/sound/gb/gbsg09.wav"),
    ] {
        let matching: Vec<_> = frame.sounds.iter().filter(|sound| sound.id == id).collect();
        assert_eq!(matching.len(), 1);
        assert_eq!(matching[0].resource_id, resource);
        assert!(matching[0].looped);
    }
}
fn released_before_zoom(app: &App) {
    let host = app.world().resource::<GameHost>();
    let queue = host
        .ui
        .runtime
        .sequence
        .as_ref()
        .expect("real event VM queued its outgoing transition");
    assert_eq!(queue.cues.front().unwrap().kind, "zoom-leave");
    assert!(
        !host
            .ui
            .runtime
            .one_shots
            .iter()
            .any(|sound| sound.id.starts_with("firebee-"))
    );
    let frame = draw(app);
    assert!(
        !frame
            .sounds
            .iter()
            .any(|sound| sound.id.starts_with("firebee-")),
        "the first real zoom-leave submission must release effects and both loops"
    );
    assert!(
        !frame
            .sprites
            .iter()
            .any(|sprite| sprite.id == "firebee-death")
    );
}
fn reach_death_boundary(app: &mut App, expected_score: i16) {
    for _ in 0..4096 {
        let current = snapshot(app);
        let game: FirebeeGame =
            serde_json::from_value(current["pending"]["state"].clone()).unwrap();
        assert_eq!(
            game.phase,
            FirebeePhase::Playing,
            "reach the endpoint only through real gameplay ticks"
        );
        if game.failed
            && game.death.frame == 18
            && game
                .clock_ms
                .wrapping_add(16)
                .wrapping_sub(game.death.last_tick)
                > 71
        {
            assert_eq!(game.score, expected_score);
            assert_eq!(sprite(&draw(app), "firebee-death").frame, 18);
            return;
        }
        tick(app, 16);
    }
    panic!("the unmodified public route did not reach its final death step");
}
fn reference_tick(app: &App, elapsed_ms: u32) -> (String, Vec<Value>, FirebeeGame, ReplayRng) {
    let saved = domain(app);
    let before: Value = serde_json::from_str(&saved).unwrap();
    let mut game: FirebeeGame =
        serde_json::from_value(before["state"]["hostActivity"]["game"].clone()).unwrap();
    let mut rng: ReplayRng = serde_json::from_value(before["state"]["rng"].clone()).unwrap();
    game.tick(elapsed_ms, &mut rng);
    let mut reference = session();
    assert!(reference.restore(&saved).ok);
    let response = reference.frame(FrameStep { elapsed_ms });
    assert!(response.ok, "{:?}", response.error);
    (
        reference.save(),
        response.events.iter().map(|event| json!(event)).collect(),
        game,
        rng,
    )
}
fn assert_terminal_read_only(app: &App) {
    let saved = domain(app);
    let ui = serde_json::to_string(&app.world().resource::<GameHost>().ui).unwrap();
    let first = serde_json::to_value(draw(app)).unwrap();
    assert_eq!(serde_json::to_value(draw(app)).unwrap(), first);
    assert_eq!(domain(app), saved);
    assert_eq!(
        serde_json::to_string(&app.world().resource::<GameHost>().ui).unwrap(),
        ui
    );
}
fn original_submission_order() {
    let evidence = read("tests/fixtures/original-minigame-input.json");
    assert_eq!(
        evidence["source"]["sha256"],
        "e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0"
    );
    let groups = &evidence["firebeeSubmission"];
    let expected: &[(&str, &[(&str, &str)])] = &[
        (
            "scoreBeforeHits",
            &[("00446002", "0fbf05646c4e00"), ("0044601D", "e8ee4a0100")],
        ),
        (
            "bossHitScore",
            &[("00446968", "7509"), ("0044696A", "668105646c4e00a000")],
        ),
        (
            "bossHitFinished",
            &[("00446A18", "e853390100"), ("00446A1D", "c744245401000000")],
        ),
        (
            "terminalDrawAndSubmit",
            &[
                ("00446C06", "e845190100"),
                ("00446C17", "3bd1"),
                ("00446C1B", "895c2454"),
                ("00446C4A", "e8d1ff0000"),
                ("00446C4F", "8b442454"),
                ("00446C55", "0f8444f3ffff"),
            ],
        ),
        (
            "rewardAndExit",
            &[("00446C7C", "e86ff0ffff"), ("00446CDB", "e8e0eeffff")],
        ),
    ];
    for (name, expected_rows) in expected {
        let rows = groups[*name].as_array().unwrap();
        let mut positions = Vec::new();
        for (address, bytes) in *expected_rows {
            let index = rows
                .iter()
                .position(|row| row["address"] == *address)
                .unwrap();
            assert_eq!(rows[index]["bytes"], *bytes, "source instruction {address}");
            positions.push(index);
        }
        assert!(
            positions.windows(2).all(|pair| pair[0] < pair[1]),
            "native order in {name}"
        );
    }
}

#[test]
fn public_zero_score_death_submits_frame_19_before_the_real_vm_zoom_and_audio_release() {
    original_submission_order();
    let mut app = app(public_session());
    // No fire input, score/enemy/death/RNG edits, or terminal checkpoint injection.
    reach_death_boundary(&mut app, 0);
    let before = state(&app);
    let tails = native_effects(&draw(&app));
    assert!(
        tails
            .iter()
            .any(|sound| sound.resource_id == "install/sound/gb/gbsg07.wav")
    );
    let (expected, events, last, _) = reference_tick(&app, 16);
    assert_eq!(
        (
            last.phase,
            last.failed,
            last.finished,
            last.death.frame,
            last.score
        ),
        (FirebeePhase::Finished, true, true, 19, 0)
    );
    assert_eq!(
        events
            .iter()
            .filter(|event| event["type"] == "minigameCompleted")
            .count(),
        1
    );
    assert!(events.iter().any(|event| event["type"] == "eventSceneLeft"));
    let completed = events
        .iter()
        .find(|event| event["type"] == "minigameCompleted")
        .unwrap();
    assert_eq!(
        (completed["score"].clone(), completed["moneyDelta"].clone()),
        (json!(0), json!(0))
    );
    tick(&mut app, 16);
    assert_eq!(
        domain(&app),
        expected,
        "VM completion, settlement and RNG keep the original same-tick timing"
    );
    let after = state(&app);
    assert!(after["hostActivity"].is_null());
    assert_eq!(after["stats"]["money"], before["stats"]["money"]);
    let terminal = draw(&app);
    gameplay(&terminal, &last, 0, true);
    retained_audio(&tails, &terminal);
    assert_terminal_read_only(&app);
    let settled = domain(&app);
    tick(&mut app, 1);
    assert_eq!(
        domain(&app),
        settled,
        "consuming the final submission cannot run the VM twice"
    );
    released_before_zoom(&app);
}

#[test]
fn public_positive_score_death_submits_frame_19_then_real_bonus_and_single_settlement() {
    original_submission_order();
    let mut app = app(public_session());
    let initial_money = snapshot(&app)["stats"]["money"].as_i64().unwrap();
    // One genuine shot hits the first row before its first descent. Then leave
    // input alone; the public route naturally dies with ten points.
    input(&mut app, false, false, true);
    reach_death_boundary(&mut app, 10);
    let before = state(&app);
    let tails = native_effects(&draw(&app));
    assert!(
        tails
            .iter()
            .any(|sound| sound.resource_id == "install/sound/gb/gbsg07.wav")
    );
    let (expected, events, last, expected_rng) = reference_tick(&app, 16);
    assert_eq!(
        (
            last.phase,
            last.failed,
            last.finished,
            last.death.frame,
            last.score
        ),
        (FirebeePhase::Reward, true, true, 19, 10)
    );
    assert!(
        !events
            .iter()
            .any(|event| event["type"] == "minigameCompleted")
    );
    tick(&mut app, 16);
    assert_eq!(domain(&app), expected);
    assert_eq!(state(&app)["rng"], json!(expected_rng));
    assert_eq!(snapshot(&app)["pending"]["state"]["phase"], "reward");
    assert_eq!(
        state(&app)["stats"]["money"],
        before["stats"]["money"],
        "no settlement before the real bonus returns"
    );
    let terminal = draw(&app);
    gameplay(&terminal, &last, 10, true);
    retained_audio(&tails, &terminal);
    assert_terminal_read_only(&app);
    let boundary = domain(&app);
    let final_tails = native_effects(&terminal);
    tick(&mut app, 1);
    assert_eq!(
        domain(&app),
        boundary,
        "reveal bonus without advancing its clock or RNG"
    );
    let bonus = draw(&app);
    assert!(
        !bonus
            .sprites
            .iter()
            .any(|sprite| sprite.id == "firebee-death" || sprite.id == "firebee-board")
    );
    assert!(
        bonus
            .controls
            .iter()
            .any(|control| control.id == "minigame-finish-reward")
    );
    retained_audio(&final_tails, &bonus);
    for _ in 0..4096 {
        assert_eq!(snapshot(&app)["pending"]["state"]["phase"], "reward");
        app.world_mut().resource_mut::<GameHost>().send(json!({
            "type":"minigameAction", "action":"finishRewardAnimation"
        }));
        check(&app);
        tick(&mut app, 16);
        if snapshot(&app)["pending"]["game"] != "firebee" {
            assert_eq!(snapshot(&app)["stats"]["money"], initial_money + 110);
            let last_reward = draw(&app);
            assert_eq!(
                app.world()
                    .resource::<GameHost>()
                    .ui
                    .runtime
                    .sequence
                    .as_ref()
                    .unwrap()
                    .cues
                    .front()
                    .unwrap()
                    .kind,
                "minigame-reward-frame"
            );
            assert!(
                last_reward
                    .sprites
                    .iter()
                    .any(|sprite| sprite.id == "firebee-background")
            );
            assert!(
                !last_reward
                    .sprites
                    .iter()
                    .any(|sprite| sprite.id.starts_with("bonus-"))
            );
            retained_audio(&final_tails, &last_reward);
            let completed = domain(&app);
            tick(&mut app, 1);
            assert_eq!(
                domain(&app),
                completed,
                "the outgoing presentation cannot settle again"
            );
            released_before_zoom(&app);
            return;
        }
        retained_audio(&final_tails, &draw(&app));
    }
    panic!("the actual public bonus did not return to the VM");
}

fn original() -> &'static Value {
    static ORIGINAL: OnceLock<Value> = OnceLock::new();
    ORIGINAL.get_or_init(|| read("tests/fixtures/original-firebee.json"))
}
fn controlled_session(case_index: usize) -> GameSession {
    let mut game = public_session();
    let mut saved = serde_json::from_str::<Value>(&game.save()).unwrap()["state"].clone();
    let case = &original()["cases"][case_index];
    // Explicit component/integration fixture: retain the VM/money context but
    // replace the initial gameplay/RNG by exactly this old original vector.
    let mut initial = serde_json::to_value(FirebeeGame::new(
        saved["stats"]["money"].as_i64().unwrap() as i32,
    ))
    .unwrap();
    for (key, value) in case["initial"].as_object().unwrap() {
        assert!(
            initial.get(key).is_some(),
            "unknown original fixture initial field {key}"
        );
        initial[key] = value.clone();
    }
    let mut controlled: FirebeeGame = serde_json::from_value(initial).unwrap();
    assert!(controlled.start());
    saved["hostActivity"]["game"] = json!(controlled);
    saved["pending"]["state"] = json!(controlled);
    saved["rng"] = json!(ReplayRng::new(case["seed"].as_u64().unwrap()));
    let encoded = game.save_test_state(saved.clone()).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&encoded).unwrap()["state"],
        saved
    );
    assert_eq!(game.save(), encoded);
    game
}
fn assert_original_frame(
    game: &FirebeeGame,
    rng: &ReplayRng,
    case_index: usize,
    frame_index: usize,
) {
    fn track(value: &FirebeeTrack) -> Value {
        json!([
            value.x,
            value.y,
            value.frame,
            value.last_tick,
            u8::from(value.first)
        ])
    }
    let mut actual = json!(game);
    actual["failed"] = json!(u8::from(game.failed));
    actual["finished"] = json!(u8::from(game.finished));
    actual["enemies"] = json!(game.enemies.iter().map(track).collect::<Vec<_>>());
    actual["explosions"] = json!(game.explosions.iter().map(track).collect::<Vec<_>>());
    actual["death"] = track(&game.death);
    actual["drawnEnemies"] = json!(
        game.drawn_enemies
            .iter()
            .map(|enemy| json!([enemy.row, enemy.x, enemy.y, enemy.frame]))
            .collect::<Vec<_>>()
    );
    actual["drawnExplosions"] = json!(game.drawn_explosions.iter().map(track).collect::<Vec<_>>());
    actual["rngState"] = json!(rng.state);
    actual["rngDraws"] = json!(rng.draws);
    let expected = &original()["cases"][case_index]["frames"][frame_index]["after"];
    assert_eq!(original()["fields"].as_array().unwrap().len(), 23);
    for (index, field) in original()["fields"].as_array().unwrap().iter().enumerate() {
        let key = field.as_str().unwrap();
        assert_eq!(
            actual[key], expected[index],
            "original case {case_index} frame {frame_index}: {key}"
        );
    }
}

#[test]
fn controlled_original_case_zero_draws_pre_hit_score_on_the_ordinary_scoring_submission() {
    original_submission_order();
    let mut app = app(controlled_session(0));
    let mut saw_hit = false;
    for index in 0..9 {
        let before = snapshot(&app);
        let old_score = before["pending"]["state"]["score"].as_i64().unwrap() as i16;
        let frame = &original()["cases"][0]["frames"][index];
        let flag = |name: &str| {
            frame[name]
                .as_bool()
                .unwrap_or(frame[name].as_i64() == Some(1))
        };
        input(&mut app, flag("left"), flag("right"), flag("fire"));
        tick(
            &mut app,
            frame["time"].as_u64().unwrap() as u32
                - before["pending"]["state"]["clockMs"].as_u64().unwrap() as u32,
        );
        let after = state(&app);
        let game: FirebeeGame =
            serde_json::from_value(after["hostActivity"]["game"].clone()).unwrap();
        let rng: ReplayRng = serde_json::from_value(after["rng"].clone()).unwrap();
        assert_original_frame(&game, &rng, 0, index);
        assert_eq!(game.phase, FirebeePhase::Playing);
        gameplay(&draw(&app), &game, old_score, false);
        if index == 7 {
            assert_eq!(
                (old_score, game.score, game.sounds.clone()),
                (0, 10, vec![6])
            );
            saw_hit = true;
        }
        if index == 8 {
            assert_eq!(score(&draw(&app)), "10");
        }
    }
    assert!(saw_hit);
}

#[test]
fn controlled_original_boss_hit_submits_gameplay_and_old_score_before_real_reward() {
    original_submission_order();
    let mut app = app(controlled_session(203));
    let starting_money = snapshot(&app)["stats"]["money"].clone();
    let (expected, events, last, rng) = reference_tick(&app, 16);
    assert_original_frame(&last, &rng, 203, 0);
    assert_eq!(
        (
            last.failed,
            last.finished,
            last.score,
            last.phase,
            last.sounds.clone()
        ),
        (false, true, 160, FirebeePhase::Reward, vec![5])
    );
    assert!(
        !events
            .iter()
            .any(|event| event["type"] == "minigameCompleted")
    );
    tick(&mut app, 16);
    assert_eq!(domain(&app), expected);
    assert_eq!(snapshot(&app)["pending"]["state"]["phase"], "reward");
    assert_eq!(snapshot(&app)["stats"]["money"], starting_money);
    let terminal = draw(&app);
    gameplay(&terminal, &last, 0, true);
    let victory: Vec<_> = terminal
        .sounds
        .iter()
        .filter(|sound| sound.resource_id == "install/sound/gb/gbsg05.wav")
        .cloned()
        .collect();
    assert_eq!(
        victory.len(),
        1,
        "the final gameplay call must be consumed before bonus begins"
    );
    assert!(victory[0].preserve_cursor && !victory[0].looped);
    retained_audio(&victory, &terminal);
    assert_terminal_read_only(&app);
    let boundary = domain(&app);
    tick(&mut app, 1);
    assert_eq!(domain(&app), boundary);
    let bonus = draw(&app);
    assert!(
        !bonus
            .sprites
            .iter()
            .any(|sprite| sprite.id == "firebee-board")
    );
    assert!(
        bonus
            .controls
            .iter()
            .any(|control| control.id == "minigame-finish-reward")
    );
    retained_audio(&victory, &bonus);
    assert_eq!(
        bonus
            .sounds
            .iter()
            .filter(|sound| sound.resource_id == "install/sound/gb/gbsg05.wav")
            .count(),
        1
    );
}

#[test]
fn controlled_original_nonlethal_boss_hit_submits_before_zero_score_vm_exit_and_sound_release() {
    original_submission_order();
    // Case 204 preserves the original first-boss-hit exit quirk: HP 100->99
    // still finishes with zero score, without taking the death-animation path.
    let mut app = app(controlled_session(204));
    assert_eq!(snapshot(&app)["pending"]["state"]["health"][105], 100);
    let starting_money = snapshot(&app)["stats"]["money"].clone();
    let (expected, events, last, rng) = reference_tick(&app, 16);
    assert_original_frame(&last, &rng, 204, 0);
    assert_eq!(
        (
            last.failed,
            last.finished,
            last.score,
            last.phase,
            last.health[105],
            last.sounds.clone()
        ),
        (false, true, 0, FirebeePhase::Finished, 99, vec![5])
    );
    assert_eq!(
        events
            .iter()
            .filter(|event| event["type"] == "minigameCompleted")
            .count(),
        1
    );
    assert!(events.iter().any(|event| event["type"] == "eventSceneLeft"));
    tick(&mut app, 16);
    assert_eq!(domain(&app), expected);
    assert!(state(&app)["hostActivity"].is_null());
    assert_eq!(snapshot(&app)["stats"]["money"], starting_money);
    let terminal = draw(&app);
    gameplay(&terminal, &last, 0, true);
    let victory: Vec<_> = terminal
        .sounds
        .iter()
        .filter(|sound| sound.resource_id == "install/sound/gb/gbsg05.wav")
        .cloned()
        .collect();
    assert_eq!(
        victory.len(),
        1,
        "the original last Play must survive the same-tick module completion"
    );
    retained_audio(&victory, &terminal);
    assert_terminal_read_only(&app);
    let completed = domain(&app);
    tick(&mut app, 1);
    assert_eq!(domain(&app), completed);
    released_before_zoom(&app);
}
