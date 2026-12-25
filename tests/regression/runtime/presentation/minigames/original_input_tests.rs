use super::*;
use virtual_life_core::{
    fire::{FireGame, FireInput},
    rng::ReplayRng,
};

fn frame(name: &str, state: Value) -> SceneFrame {
    let content = SceneContent {
        manifest: &Value::Null,
        maps: &Value::Null,
        rules: &Value::Null,
    };
    let mut frame = SceneFrame::default();
    compose(
        &mut frame,
        &content,
        &json!({"pending":{"kind":"minigame","game":name,"state":state}}),
        &PresentationState::default(),
    );
    frame
}

#[test]
fn minigame_help_controls_match_original_scan_codes_and_edges() {
    let evidence: Value = serde_json::from_str(include_str!(
        "../../../../fixtures/original-minigame-input.json"
    ))
    .unwrap();
    for (name, state) in [
        ("fire", serde_json::to_value(FireGame::new(1000)).unwrap()),
        (
            "hammer",
            serde_json::to_value(virtual_life_core::hammer::HammerGame::new()).unwrap(),
        ),
        (
            "fist",
            serde_json::to_value(virtual_life_core::fist::FistGame::new(1000)).unwrap(),
        ),
        (
            "gas",
            serde_json::to_value(virtual_life_core::gas::GasGame::new(1000)).unwrap(),
        ),
        (
            "firebee",
            serde_json::to_value(virtual_life_core::firebee::FirebeeGame::new(1000)).unwrap(),
        ),
        (
            "tracking",
            serde_json::to_value(virtual_life_core::minigames::TrackingGame::new(
                &mut ReplayRng::new(42),
            ))
            .unwrap(),
        ),
    ] {
        let frame = frame(name, state);
        let control = frame
            .controls
            .iter()
            .find(|control| control.id == "minigame-start")
            .unwrap();
        let help = &evidence["help"][name];
        let mut expected: Vec<String> = help["keyEvents"]
            .as_array()
            .unwrap()
            .iter()
            .map(|event| {
                let key = match event["scanCode"].as_u64().unwrap() {
                    1 => "Escape",
                    28 => "Enter",
                    57 => "Space",
                    code => panic!("Unexpected original scan code {code}"),
                };
                format!("{key}{}", if event["edge"] == "up" { ":up" } else { "" })
            })
            .collect();
        if help["rightMouse"] == true {
            expected.push("MouseRight".into());
        }
        if help["leftMouseHeld"] == true {
            expected.push("MouseLeft".into());
        }
        let mut actual = control.keys.clone();
        actual.sort();
        expected.sort();
        assert_eq!(
            actual, expected,
            "{name} must retain its own original help bindings"
        );
        assert_eq!(control.bounds, Rect::new(0, 0, 640, 480));
        assert_eq!(
            control.on_press.is_some(),
            help["rightMouse"] == true,
            "fire/hammer poll held mouse buttons; the other help dialogs wait for left release"
        );
    }
}

#[test]
fn fire_reward_uses_the_public_skip_control_while_its_phase_is_playing() {
    let mut game = FireGame::new(1000);
    let mut rng = ReplayRng::new(42);
    game.start().unwrap();
    for _ in 0..2000 {
        if game.reward_started {
            break;
        }
        if game.win_stage == 0 {
            game.input(if game.hand {
                FireInput::Right
            } else {
                FireInput::Left
            })
            .unwrap();
        }
        game.tick(17, &mut rng).unwrap();
    }
    assert!(game.reward_started);
    for _ in 0..3 {
        if game.reward.as_ref().unwrap().value_phase == 2 {
            break;
        }
        game.tick(1601, &mut rng).unwrap();
    }
    assert_eq!(game.reward.as_ref().unwrap().value_phase, 2);
    assert!(game.reward.as_ref().unwrap().remaining_delta > 0);
    let scene = frame("fire", serde_json::to_value(&game).unwrap());
    let control = scene
        .controls
        .iter()
        .find(|control| control.id == "minigame-finish-reward")
        .expect("fire keeps phase=playing while its original bonus counter is visible");
    let Action::Game(command) = &control.action else {
        panic!("Reward must dispatch to the core")
    };
    assert_eq!(command["action"], "finishRewardAnimation");
    assert_eq!(control.keys, ["MouseRight"]);
    assert_eq!(control.bounds, Rect::new(0, 0, 0, 0));
    assert!(control.native_held);
    game.finish_reward_animation().unwrap();
    game.tick(17, &mut rng).unwrap();
    assert_eq!(game.reward.as_ref().unwrap().value_phase, 3);
    assert_eq!(game.reward.as_ref().unwrap().value, 1100);
    game.tick(1501, &mut rng).unwrap();
    assert_eq!(game.final_charm().unwrap(), 1100);
}

#[test]
fn gas_f1_and_throw_follow_original_key_release() {
    let mut game = virtual_life_core::gas::GasGame::new(1000);
    game.start().unwrap();
    let scene = frame("gas", serde_json::to_value(game).unwrap());
    assert_eq!(
        scene
            .controls
            .iter()
            .find(|control| control.id == "gas-help")
            .unwrap()
            .keys,
        ["F1:up"]
    );
    assert_eq!(
        scene
            .controls
            .iter()
            .find(|control| control.id == "gas-throw")
            .unwrap()
            .keys,
        ["Space:up", "Enter:up"]
    );
}

#[test]
fn lightning_covers_the_upper_board_and_owns_its_dark_frames() {
    for (active, frame_number, expected) in [
        (true, 0, Some(([51, 254], [1.35; 3]))),
        (true, 1, None),
        (true, 2, Some(([51, 254], [1.35; 3]))),
        (true, 3, None),
        (false, 0, Some(([63, 254], [2.5, 1.2, 0.5]))),
    ] {
        let scene = frame(
            "fire",
            json!({"phase":"playing", "winStage":1, "fireFlash":true,
            "lightningActive":active, "lightningFrame":frame_number}),
        );
        assert_eq!(scene.color_scale, expected);
    }
}

#[test]
fn tracking_memorize_allows_pressing_enter_or_clicking_the_canvas() {
    let mut rng = ReplayRng::new(42);
    let mut game = virtual_life_core::minigames::TrackingGame::new(&mut rng);
    game.start(&mut rng).unwrap();
    for _ in 0..320 {
        game.tick(17, &mut rng).unwrap();
    }
    let scene = frame("tracking", serde_json::to_value(game).unwrap());
    let control = scene
        .controls
        .iter()
        .find(|control| control.id == "tracking-next")
        .unwrap();
    assert_eq!(control.bounds, Rect::new(0, 0, 640, 480));
    assert_eq!(control.keys, ["Enter"]);
    assert!(control.on_press.is_some());
    assert!(control.native_held);
    assert!(
        scene
            .texts
            .iter()
            .any(|text| text.id == "tracking-memorize-instruction")
    );
    assert!(
        scene
            .sprites
            .iter()
            .all(|sprite| sprite.id != "tracking-prompt")
    );
}

#[test]
fn native_minigame_music_starts_and_ends_at_the_original_call_sites() {
    let mut gas = virtual_life_core::gas::GasGame::new(1000);
    let ready = frame("gas", serde_json::to_value(&gas).unwrap());
    assert!(
        ready
            .sounds
            .iter()
            .any(|sound| sound.resource_id.ends_with("gbsa03.wav"))
    );
    assert!(
        !ready
            .sounds
            .iter()
            .any(|sound| sound.resource_id.ends_with("gbsb07.wav"))
    );
    gas.start().unwrap();
    gas.show_help().unwrap();
    let help = frame("gas", serde_json::to_value(gas).unwrap());
    assert!(
        help.sounds
            .iter()
            .any(|sound| sound.resource_id.ends_with("gbsb07.wav"))
    );
    assert!(
        !help
            .sounds
            .iter()
            .any(|sound| sound.resource_id.ends_with("gbsa03.wav"))
    );
    let reward = frame("firebee", json!({"phase":"reward"}));
    for resource in ["gbsg01.wav", "gbsg09.wav"] {
        assert!(
            reward
                .sounds
                .iter()
                .any(|sound| sound.resource_id.ends_with(resource))
        );
    }
}

#[test]
fn tracking_draws_original_help_feedback_and_summary_without_a_next_round_button() {
    use virtual_life_core::minigames::{TrackingGame, TrackingPhase};
    let mut rng = ReplayRng::new(42);
    let mut game = TrackingGame::new(&mut rng);
    let ready = frame("tracking", serde_json::to_value(&game).unwrap());
    assert!(
        ready
            .sprites
            .iter()
            .any(|sprite| sprite.resource_id == "install/gbs/bg02_1.bmp"
                && sprite.x == 131
                && sprite.y == 51)
    );
    assert!(
        !ready
            .sprites
            .iter()
            .any(|sprite| sprite.id.starts_with("tracking-object-"))
    );
    game.start(&mut rng).unwrap();
    for _ in 0..320 {
        game.tick(17, &mut rng).unwrap();
    }
    game.start_shuffle(&mut rng).unwrap();
    for _ in 0..500 {
        if game.phase == TrackingPhase::Choose {
            break;
        }
        game.tick(17, &mut rng).unwrap();
    }
    game.choose(game.target).unwrap();
    let choice = frame("tracking", serde_json::to_value(&game).unwrap());
    assert!(
        !choice
            .sprites
            .iter()
            .any(|sprite| sprite.id == "tracking-feedback")
    );
    game.tick(17, &mut rng).unwrap();
    let feedback = frame("tracking", serde_json::to_value(&game).unwrap());
    assert!(
        feedback
            .sprites
            .iter()
            .any(|sprite| sprite.resource_id == "install/gbs/gbs05.flc")
    );
    assert!(!feedback.controls.iter().any(|control| matches!(&control.action, Action::Game(command) if command["action"] == "nextRound")));
    assert!(
        feedback
            .controls
            .iter()
            .any(|control| control.keys == ["F1"])
    );
    game.round = 3;
    game.next_round(&mut rng).unwrap();
    let summary = frame("tracking", serde_json::to_value(&game).unwrap());
    assert!(
        summary
            .sprites
            .iter()
            .any(|sprite| sprite.resource_id == "install/gbs/wina.flc"
                && sprite.x == 192
                && sprite.y == 137)
    );
    assert_eq!(summary.controls.len(), 1);
    assert_eq!(summary.controls[0].keys, ["Enter"]);
    assert_eq!(summary.controls[0].bounds, Rect::new(0, 0, 0, 0));
}

#[test]
fn tracking_feedback_clocks_match_the_untouched_original_flc_headers() {
    let manifest: Value = serde_json::from_slice(
        &virtual_life_integration::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/manifest.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let game = virtual_life_core::minigames::TrackingGame::new(&mut ReplayRng::new(42));
    for (name, animation) in [
        "gbs05", "gbn01", "gbn07", "gbn04", "change_n", "gbn05", "gbn06", "wina",
    ]
    .into_iter()
    .zip(&game.animations)
    {
        let resource = format!("install/gbs/{name}.flc");
        let sha = &manifest["resources"][resource]["sha256"];
        let object = manifest["objects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|object| &object["sha256"] == sha)
            .unwrap();
        assert_eq!(
            object["media"]["frames"].as_u64(),
            Some(u64::from(animation.frames))
        );
        assert_eq!(
            object["media"]["speedRaw"].as_u64(),
            Some(u64::from(animation.interval))
        );
    }
    let content = SceneContent {
        manifest: &manifest,
        maps: &Value::Null,
        rules: &Value::Null,
    };
    let snapshot = json!({"pending":{"kind":"minigame","game":"tracking","state":{"phase":"shuffle","objects":[{"sprite":3},{"sprite":4}]}}});
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    let scene = super::super::compose(&content, &snapshot, &ui);
    for (index, name) in ["gbu03", "gbu10"].into_iter().enumerate() {
        let sprite = scene
            .sprites
            .iter()
            .find(|sprite| sprite.id == format!("tracking-object-{index}"))
            .unwrap();
        assert_eq!(sprite.resource_id, format!("install/gbs/{name}.flc"));
        assert_eq!(content.media(&sprite.resource_id)["frameDelayMs"], 14);
        assert_eq!(
            sprite.playback.as_ref().unwrap().interval_ms,
            14,
            "preserve the original 14ms FLC header without a 16ms clamp"
        );
    }
    super::super::clocks::update_animations(&content, &snapshot, &mut ui, 0);
    super::super::clocks::update_animations(&content, &snapshot, &mut ui, 14);
    assert_eq!(ui.runtime.animations["tracking-object-0"].frame, 0);
    assert_eq!(ui.runtime.animations["tracking-object-1"].frame, 0);
    super::super::clocks::update_animations(&content, &snapshot, &mut ui, 1);
    assert_eq!(ui.runtime.animations["tracking-object-0"].frame, 1);
    assert_eq!(ui.runtime.animations["tracking-object-1"].frame, 1);
    super::super::clocks::update_animations(&content, &snapshot, &mut ui, 16);
    assert_eq!(ui.runtime.animations["tracking-object-0"].frame, 2);
    assert_eq!(ui.runtime.animations["tracking-object-1"].frame, 2);
}

#[test]
fn tracking_summary_draws_the_last_wina_frame_at_the_original_two_second_exit() {
    use virtual_life_core::minigames::{TrackingGame, TrackingPhase};
    let mut rng = ReplayRng::new(42);
    let mut game = TrackingGame::with_intelligence(&mut rng, 1000);
    game.phase = TrackingPhase::Summary;
    game.correct = 3;
    game.tick(1999, &mut rng).unwrap();
    game.tick(1, &mut rng).unwrap();
    assert_eq!(game.phase, TrackingPhase::Summary);
    assert!(game.summary_finished);
    let boundary = frame("tracking", serde_json::to_value(&game).unwrap());
    let win = boundary
        .sprites
        .iter()
        .find(|sprite| sprite.resource_id == "install/gbs/wina.flc")
        .expect("00429513 still draws WINA before the final flip");
    assert_eq!(win.frame, game.animations[7].frame);
    assert!(
        !boundary
            .sprites
            .iter()
            .any(|sprite| sprite.id == "bonus-description")
    );
    game.tick(1, &mut rng).unwrap();
    assert_eq!(game.phase, TrackingPhase::Reward);
    let next = frame("tracking", serde_json::to_value(&game).unwrap());
    assert!(
        !next
            .sprites
            .iter()
            .any(|sprite| sprite.resource_id == "install/gbs/wina.flc")
    );
    assert!(
        next.controls
            .iter()
            .any(|control| control.id == "minigame-finish-reward")
    );
    for correct in [0, 3] {
        game = TrackingGame::with_intelligence(&mut rng, 1000);
        game.phase = TrackingPhase::Summary;
        game.correct = correct;
        game.finish_summary().unwrap();
        game.tick(1, &mut rng).unwrap();
        let enter_frame = frame("tracking", serde_json::to_value(&game).unwrap());
        assert_eq!(game.phase, TrackingPhase::Summary);
        assert!(game.summary_finished);
        assert!(enter_frame.sprites.iter().any(|sprite| sprite.id
            == if correct == 0 {
                "tracking-loss"
            } else {
                "tracking-win"
            }));
        assert!(
            !enter_frame
                .controls
                .iter()
                .any(|control| control.id == "minigame-finish-reward")
        );
        game.tick(1, &mut rng).unwrap();
        assert_eq!(
            game.phase,
            if correct == 0 {
                TrackingPhase::Finished
            } else {
                TrackingPhase::Reward
            }
        );
    }
    game.phase = TrackingPhase::SummaryShake;
    game.correct = 0;
    game.summary_y = 200;
    for shake in [0, 8, 15] {
        game.shake_frame = shake;
        let result = frame("tracking", serde_json::to_value(&game).unwrap());
        assert_eq!(result.offset, (0, 0));
        assert!(
            result
                .sprites
                .iter()
                .any(|sprite| sprite.id == "tracking-loss")
        );
        assert!(result.controls.is_empty());
    }
}

#[test]
fn tracking_help_and_original_sleep_preserve_clocks_and_resume_one_frame() {
    let manifest = json!({"resources":{"install/gbs/gbu01.flc":{"sha256":"idle"}},"objects":[{"sha256":"idle","media":{"frames":6,"speedRaw":100}}]});
    let content = SceneContent {
        manifest: &manifest,
        maps: &Value::Null,
        rules: &Value::Null,
    };
    let mut snapshot = json!({"pending":{"kind":"minigame","game":"tracking","state":{"phase":"memorize","round":1,"objects":[{"x":140,"y":220,"sprite":0}]}}});
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    super::super::clocks::update_animations(&content, &snapshot, &mut ui, 10);
    super::super::clocks::update_animations(&content, &snapshot, &mut ui, 101);
    assert_eq!(ui.runtime.animations["tracking-object-0"].frame, 1);
    snapshot["pending"]["state"]["phase"] = json!("help");
    super::super::clocks::update_animations(&content, &snapshot, &mut ui, 5000);
    assert_eq!(ui.runtime.animations["tracking-object-0"].frame, 1);
    snapshot["pending"]["state"]["phase"] = json!("memorize");
    super::super::clocks::update_animations(&content, &snapshot, &mut ui, 1);
    assert_eq!(
        ui.runtime.animations["tracking-object-0"].frame, 2,
        "original updater advances at most once after a long help dialog"
    );
    snapshot["pending"]["state"]["phase"] = json!("shuffleWait");
    super::super::clocks::update_animations(&content, &snapshot, &mut ui, 1000);
    assert_eq!(ui.runtime.animations["tracking-object-0"].frame, 2);
    snapshot["pending"]["state"]["phase"] = json!("choose");
    for (pointer, source_x) in [((140, 220), 0), ((141, 221), 29), ((210, 300), 0)] {
        ui.pointer = pointer;
        let scene = super::super::compose(&content, &snapshot, &ui);
        let cursor = scene
            .sprites
            .iter()
            .find(|sprite| sprite.id == "tracking-cursor")
            .unwrap();
        assert_eq!(cursor.source, Some(Rect::new(source_x, 0, 28, 35)));
        assert_eq!(cursor.transparent, Transparency::Index(1));
    }
}

#[test]
fn hammer_repeated_shared_sound_calls_keep_one_unfinished_player() {
    let manifest = json!({"_audioDurations":{"install/hammer/sound/gbsd03.wav":1000,"install/hammer/sound/gbsd02.wav":1000}});
    let content = SceneContent {
        manifest: &manifest,
        maps: &Value::Null,
        rules: &Value::Null,
    };
    let mut hammer = virtual_life_core::hammer::HammerGame::new();
    hammer.start().unwrap();
    hammer.targets[0].phase = 2;
    hammer.targets[0].kind = 1;
    hammer.targets[1].phase = 2;
    let snapshot = |game: &virtual_life_core::hammer::HammerGame| json!({"pending":{"kind":"minigame","game":"hammer","state":game}});
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    ui.runtime.previous_snapshot = snapshot(&hammer);
    hammer.strike_index(0).unwrap();
    hammer.tick(1, &mut ReplayRng::new(42)).unwrap();
    assert!(
        hammer.sound_events.is_empty(),
        "normal app scheduling ticks after applying the strike"
    );
    super::super::clocks::update_presentation(&content, &snapshot(&hammer), &mut ui, 0);
    assert_eq!(
        ui.runtime.one_shots.len(),
        1,
        "the two target misses share one native sound object"
    );
    ui.runtime.one_shots[0].position_ms = Some(120);
    ui.runtime.one_shots[0].paused = true;
    hammer.strike_index(0).unwrap();
    super::super::clocks::update_presentation(&content, &snapshot(&hammer), &mut ui, 0);
    assert_eq!(ui.runtime.one_shots.len(), 1);
    assert_eq!(ui.runtime.one_shots[0].position_ms, Some(120));
    assert!(!ui.runtime.one_shots[0].paused);
    hammer.strike_index(0).unwrap();
    super::super::clocks::update_presentation(&content, &snapshot(&hammer), &mut ui, 0);
    assert_eq!(
        ui.runtime.one_shots.len(),
        2,
        "the armour score and other target's miss use different sound objects"
    );
}
