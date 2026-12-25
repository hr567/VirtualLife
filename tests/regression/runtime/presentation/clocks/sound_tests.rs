use super::*;
use std::path::PathBuf;
fn original_sound(resource: &str) -> (Value, u64) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let manifest: Value = serde_json::from_slice(
        &virtual_life_integration::read(root.join("assets/manifest.json")).unwrap(),
    )
    .unwrap();
    let hash = &manifest["resources"][resource]["sha256"];
    let object = manifest["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["sha256"] == *hash)
        .unwrap();
    let bytes =
        virtual_life_integration::read(root.join(object["path"].as_str().unwrap())).unwrap();
    let wave = crate::audio::WaveInfo::parse(&bytes).unwrap();
    let duration = wave.duration();
    let milliseconds =
        duration.as_millis() as u64 + u64::from(!duration.subsec_nanos().is_multiple_of(1_000_000));
    assert!(
        milliseconds > 32,
        "The real punch WAV must span multiple displayed frames"
    );
    (
        json!({"_audioDurations":{(resource):milliseconds}}),
        milliseconds,
    )
}
fn original_punch() -> (Value, u64) {
    original_sound("install/fistgame/gbsf02.wav")
}
fn state(frame: i32) -> Value {
    json!({"pending":{"kind":"minigame","game":"fist","state":{"phase":"playing","strikeFrame":frame,"playerState":0}}})
}
fn playing() -> PresentationState {
    let mut ui = PresentationState::default();
    ui.screen = Screen::Game;
    ui.runtime.frame_number = 1;
    ui.runtime.previous_snapshot = state(-1);
    ui
}
fn sound_step(c: &SceneContent<'_>, ui: &mut PresentationState, snapshot: &Value, dt: u32) {
    ui.runtime.frame_number += 1;
    update_sounds(c, snapshot, ui, dt);
    ui.runtime.previous_snapshot = snapshot.clone();
}
#[test]
fn native_battle_buffers_keep_real_pcm_tail_and_stop_resume_cursor() {
    let resource = "install/sound/wav/card01.wav";
    let (manifest, duration) = original_sound(resource);
    let rules = json!({"battle":{"rendering":{"sounds":{"card":resource}}}});
    let c = SceneContent {
        manifest: &manifest,
        maps: &Value::Null,
        rules: &rules,
    };
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    let mut snapshot = json!({"pending":{"kind":"battle","game":"ordinary","state":{"clockMs":16,"phase":"playing","sounds":["card"]}}});
    sound_step(&c, &mut ui, &snapshot, 16);
    let first = ui.runtime.one_shots[0].clone();
    assert_eq!(first.id, "battle-cue-card");
    assert_eq!(first.position_ms, Some(0));
    snapshot["pending"]["state"]["clockMs"] = json!(32);
    snapshot["pending"]["state"]["sounds"] = json!([]);
    sound_step(&c, &mut ui, &snapshot, 16);
    assert_eq!(
        ui.runtime.one_shots[0].position_ms,
        Some(16),
        "cleared per-tick events must not cut the PCM tail"
    );
    snapshot["pending"]["state"]["clockMs"] = json!(48);
    snapshot["pending"]["state"]["sounds"] = json!(["card"]);
    sound_step(&c, &mut ui, &snapshot, 16);
    assert_eq!(ui.runtime.one_shots[0].restart_serial, first.restart_serial);
    assert_eq!(
        ui.runtime.one_shots[0].position_ms,
        Some(32),
        "native Play does not rewind a live buffer"
    );
    snapshot["pending"]["state"]["clockMs"] = json!(49);
    snapshot["pending"]["state"]["sounds"] = json!([]);
    snapshot["pending"]["state"]["soundStops"] = json!(["card"]);
    sound_step(&c, &mut ui, &snapshot, 1);
    assert!(ui.runtime.one_shots[0].paused);
    let paused = ui.runtime.one_shots[0].position_ms;
    snapshot["pending"]["state"]["clockMs"] = json!(6049);
    snapshot["pending"]["state"]["soundStops"] = json!([]);
    sound_step(&c, &mut ui, &snapshot, 6000);
    assert_eq!(
        ui.runtime.one_shots[0].position_ms, paused,
        "Stop preserves the play cursor"
    );
    snapshot["pending"]["state"]["clockMs"] = json!(6050);
    snapshot["pending"]["state"]["sounds"] = json!(["card"]);
    sound_step(&c, &mut ui, &snapshot, 1);
    assert!(!ui.runtime.one_shots[0].paused);
    assert_eq!(ui.runtime.one_shots[0].position_ms, paused);
    assert_eq!(ui.runtime.one_shots[0].restart_serial, first.restart_serial);
    // An unchanged snapshot must not replay an already-consumed call.
    sound_step(&c, &mut ui, &snapshot, duration as u32);
    assert!(ui.runtime.one_shots.is_empty());
    snapshot["pending"]["state"]["clockMs"] = json!(7000);
    sound_step(&c, &mut ui, &snapshot, 1);
    assert_eq!(ui.runtime.one_shots[0].position_ms, Some(0));
    assert_ne!(ui.runtime.one_shots[0].restart_serial, first.restart_serial);
    sound_step(&c, &mut ui, &json!({"pending":null}), 1);
    assert!(
        ui.runtime.one_shots.is_empty(),
        "destroying the native module releases its buffers"
    );
}
#[test]
fn native_final_and_running_calls_outlive_their_single_event_frame() {
    for (kind, game, resource, expected_id) in [
        (
            "battle",
            "final",
            "install/sound/v1/boing.wav",
            "final-cue-install/sound/v1/boing.wav",
        ),
        (
            "competition",
            "",
            "install/sound/hv/hvs09.wav",
            "competition-running-launch",
        ),
    ] {
        let (manifest, duration) = original_sound(resource);
        let rules: Value = serde_json::from_str(include_str!(
            "../../../../../framework/data/catalog/rules.json"
        ))
        .unwrap();
        let c = SceneContent {
            manifest: &manifest,
            maps: &Value::Null,
            rules: &rules,
        };
        let mut ui = PresentationState {
            screen: Screen::Game,
            ..Default::default()
        };
        let mut snapshot = json!({"pending":{"kind":kind,"game":game,"state":{"clockMs":16,"phase":"running","sounds":[resource],"running":{"sounds":["launch"]}}}});
        sound_step(&c, &mut ui, &snapshot, 16);
        assert_eq!(ui.runtime.one_shots[0].id, expected_id);
        snapshot["pending"]["state"]["clockMs"] = json!(32);
        snapshot["pending"]["state"]["sounds"] = json!([]);
        snapshot["pending"]["state"]["running"]["sounds"] = json!([]);
        sound_step(&c, &mut ui, &snapshot, 16);
        assert_eq!(ui.runtime.one_shots[0].position_ms, Some(16));
        assert_eq!(
            super::super::compose(&c, &snapshot, &ui)
                .sounds
                .iter()
                .filter(|s| s.id == expected_id)
                .count(),
            1
        );
        sound_step(&c, &mut ui, &snapshot, (duration - 17) as u32);
        assert_eq!(ui.runtime.one_shots[0].position_ms, Some(duration - 1));
        sound_step(&c, &mut ui, &snapshot, 1);
        assert!(ui.runtime.one_shots.is_empty());
    }
}
#[test]
fn native_tracking_feedback_tail_survives_the_next_round_and_loop_buffers_keep_their_identity() {
    let resource = "install/sound/gb/gbsc02.wav";
    let (manifest, duration) = original_sound(resource);
    let c = SceneContent {
        manifest: &manifest,
        maps: &Value::Null,
        rules: &Value::Null,
    };
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    let mut snapshot = json!({"pending":{"kind":"minigame","game":"tracking","state":{"clockMs":16,"phase":"roundResult","round":1,"selected":0,"target":0,"feedbackVisible":true,"feedbackExit":false}}});
    sound_step(&c, &mut ui, &snapshot, 16);
    let first = ui.runtime.one_shots[0].clone();
    assert_eq!(first.id, "tracking-feedback-correct");
    snapshot["pending"]["state"]["clockMs"] = json!(32);
    snapshot["pending"]["state"]["feedbackExit"] = json!(true);
    sound_step(&c, &mut ui, &snapshot, 16);
    snapshot["pending"]["state"]["clockMs"] = json!(48);
    snapshot["pending"]["state"]["phase"] = json!("reveal");
    snapshot["pending"]["state"]["round"] = json!(2);
    sound_step(&c, &mut ui, &snapshot, 16);
    assert_eq!(ui.runtime.one_shots[0].position_ms, Some(32));
    assert_eq!(ui.runtime.one_shots[0].restart_serial, first.restart_serial);
    for (phase, ambient, shuffle) in [
        ("reveal", false, true),
        ("shuffleWait", true, true),
        ("shuffle", true, false),
        ("choose", false, true),
        ("summary", true, true),
    ] {
        snapshot["pending"]["state"]["phase"] = json!(phase);
        let frame = super::super::compose(&c, &snapshot, &ui);
        for (id, paused) in [("tracking-ambient", ambient), ("tracking-shuffle", shuffle)] {
            let sound = frame.sounds.iter().find(|sound| sound.id == id).unwrap();
            assert_eq!(sound.paused, paused, "{phase} {id}");
            assert_eq!(
                sound.restart_serial, 0,
                "round changes must not recreate native buffers"
            );
            assert!(sound.looped);
            assert!(
                !sound.preserve_cursor,
                "loop policy is independent of native one-shots"
            );
        }
        assert!(
            frame
                .sounds
                .iter()
                .any(|sound| sound.id == first.id && sound.preserve_cursor)
        );
    }
    sound_step(&c, &mut ui, &snapshot, (duration - 33) as u32);
    assert_eq!(ui.runtime.one_shots[0].position_ms, Some(duration - 1));
    sound_step(&c, &mut ui, &snapshot, 1);
    assert!(ui.runtime.one_shots.is_empty());
}
#[test]
fn saved_one_shot_and_payroll_keep_their_initial_positions_without_changing_map_policy() {
    // Old containers do not have the playback-policy field. Composition,
    // rather than a new-trigger-only migration, must apply the policy.
    let saved: SceneSound = serde_json::from_value(json!({
        "id":"saved-native-buffer","resource_id":"install/sound/gb/gbsc02.wav",
        "looped":false,"paused":true,"position_ms":321,"restart_serial":7
    }))
    .unwrap();
    assert!(!saved.preserve_cursor);
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    ui.runtime.one_shots.push(saved);
    ui.runtime.sequence = Some(NativeSequence {
        snapshot: Value::Null,
        cues: std::collections::VecDeque::from([NativeCue {
            kind: "mastered".into(),
            elapsed_ms: 456,
            serial: 8,
            ..Default::default()
        }]),
    });
    let rules = json!({"stages":[{"id":0,"musicPath":"cd/data/music/park.wav"}]});
    let c = SceneContent {
        manifest: &Value::Null,
        maps: &Value::Null,
        rules: &rules,
    };
    let frame = super::super::compose(&c, &Value::Null, &ui);
    let saved = frame
        .sounds
        .iter()
        .find(|sound| sound.id == "saved-native-buffer")
        .unwrap();
    assert!(saved.preserve_cursor);
    assert!(saved.paused);
    assert_eq!((saved.position_ms, saved.restart_serial), (Some(321), 7));
    let payroll = frame
        .sounds
        .iter()
        .find(|sound| sound.id == "payroll-levelup")
        .unwrap();
    assert!(payroll.preserve_cursor);
    assert_eq!(
        (payroll.position_ms, payroll.restart_serial),
        (Some(456), 8)
    );
    let mut map = SceneFrame::default();
    super::super::map::music(&mut map, &c, &json!({"life":{"stage":0}}));
    assert_eq!(map.sounds.len(), 1);
    assert_eq!(map.sounds[0].id, "map-music");
    assert!(map.sounds[0].looped);
    assert!(!map.sounds[0].preserve_cursor);
}
#[test]
fn shell_cues_follow_original_menu_load_and_options_call_sites() {
    let profile: Value = serde_json::from_str(include_str!(
        "../../../../../framework/data/catalog/native-profile.json"
    ))
    .unwrap();
    let manifest = json!({"_nativeProfile":profile});
    let c = SceneContent {
        manifest: &manifest,
        maps: &Value::Null,
        rules: &Value::Null,
    };
    for (screen, id, main_load, expected) in [
        (Screen::Menu, "menu-0", false, Some("btndown")),
        (Screen::Menu, "menu-3", false, Some("btndown")),
        (Screen::Profile, "profile-name", false, Some("btndown")),
        (Screen::Profile, "profile-confirm", false, Some("btndown")),
        (
            Screen::MainOptions,
            "main-options-back",
            false,
            Some("btndown"),
        ),
        (Screen::MainOptions, "length-130", false, None),
        (Screen::MainOptions, "volume-20", false, None),
        (Screen::Saves, "save-slot-0", true, Some("btnmove")),
        (Screen::Saves, "save-previous", true, Some("btnmove")),
        (Screen::Saves, "save-next", true, Some("btnmove")),
        (Screen::Saves, "load-selected", true, Some("btndown")),
        (Screen::Saves, "save-back", true, Some("btndown")),
        (Screen::Saves, "save-import", true, None),
        (Screen::Saves, "save-slot-0", false, None),
        (Screen::Saves, "load-selected", false, None),
        (Screen::Saves, "save-back", false, None),
        (Screen::Options, "options-back", false, None),
        (Screen::Help, "help-exit", false, None),
        (Screen::ExitConfirm, "confirm-yes", false, None),
        (Screen::Saves, "confirm-no", true, None),
    ] {
        let mut ui = PresentationState::default();
        // The click may navigate away before the audio clock consumes it.
        ui.screen = Screen::Game;
        ui.profile["_uiClickScreen"] = json!(screen);
        ui.profile["_uiClickMainLoad"] = json!(main_load);
        ui.profile["_uiClickControl"] = json!(id);
        ui.profile["_uiClickSerial"] = json!(1);
        let sounds = ui_sounds(&c, &mut ui, 0);
        assert_eq!(
            sounds.len(),
            usize::from(expected.is_some()),
            "{screen:?} {id}"
        );
        if let Some(name) = expected {
            assert_eq!(
                sounds[0].resource_id,
                format!("install/wav/{name}.wav"),
                "{screen:?} {id}"
            );
        }
        assert!(
            ui_sounds(&c, &mut ui, 0).is_empty(),
            "each input serial is consumed once"
        );
    }
    for (screen, id, audible) in [
        (Screen::Menu, "menu-0", true),
        (Screen::Profile, "profile-name", true),
        (Screen::Profile, "profile-confirm", false),
        (Screen::MainOptions, "main-options-back", false),
        (Screen::Saves, "save-slot-0", false),
        (Screen::Saves, "save-back", false),
        (Screen::Options, "options-back", false),
        (Screen::Help, "help-exit", false),
    ] {
        let mut ui = PresentationState {
            screen,
            hover: Some(id.into()),
            ..Default::default()
        };
        let sounds = ui_sounds(&c, &mut ui, 0);
        assert_eq!(sounds.len(), usize::from(audible), "{screen:?} hover {id}");
        if audible {
            assert_eq!(sounds[0].resource_id, "install/wav/btnmove.wav");
        }
    }
    let mut ui = PresentationState {
        screen: Screen::Profile,
        pressed: Some("profile-confirm".into()),
        ..Default::default()
    };
    assert!(
        ui_sounds(&c, &mut ui, 0).is_empty(),
        "a press without a committed action is silent"
    );
}
#[test]
fn original_profile_cues_keep_real_wav_lifetimes_and_confirm_survives_entering_game() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut manifest: Value = serde_json::from_slice(
        &virtual_life_integration::read(root.join("assets/manifest.json")).unwrap(),
    )
    .unwrap();
    let profile: Value = serde_json::from_slice(
        &virtual_life_integration::read(root.join("assets/catalog/native-profile.json")).unwrap(),
    )
    .unwrap();
    let mut durations = serde_json::Map::new();
    for key in ["hoverSound", "clickSound"] {
        let resource = s(&profile, &format!("/{key}"));
        let sha = &manifest["resources"][resource]["sha256"];
        let object = a(&manifest, "/objects")
            .iter()
            .find(|v| v["sha256"] == *sha)
            .unwrap();
        let bytes = virtual_life_integration::read(root.join(s(object, "/path"))).unwrap();
        let d = crate::audio::WaveInfo::parse(&bytes).unwrap().duration();
        let duration =
            d.as_millis() as u64 + u64::from(!d.subsec_nanos().is_multiple_of(1_000_000));
        assert!(duration > 16);
        durations.insert(resource.into(), json!(duration));
    }
    manifest["_nativeProfile"] = profile;
    manifest["_audioDurations"] = Value::Object(durations);
    let c = SceneContent {
        manifest: &manifest,
        maps: &Value::Null,
        rules: &Value::Null,
    };
    let mut ui = PresentationState {
        screen: Screen::Profile,
        hover: Some("profile-name".into()),
        ..Default::default()
    };
    ui.runtime.frame_number = 1;
    update_sounds(&c, &Value::Null, &mut ui, 16);
    let hover = ui.runtime.one_shots[0].clone();
    assert_eq!(hover.id, "ui-profile-hover");
    assert_eq!(hover.position_ms, Some(0));
    update_sounds(&c, &Value::Null, &mut ui, 16);
    assert_eq!(ui.runtime.one_shots[0].position_ms, Some(16));
    assert_eq!(ui.runtime.one_shots[0].restart_serial, hover.restart_serial);
    ui.hover = Some("profile-confirm".into());
    update_sounds(&c, &Value::Null, &mut ui, 1);
    assert_eq!(
        ui.runtime.one_shots[0].restart_serial, hover.restart_serial,
        "Original confirm has no nine-button hover cue"
    );
    // A down/up inside one physical Bevy frame leaves pressed=None. The
    // source input serial must still create exactly one confirmation cue.
    ui.profile["_uiClickControl"] = json!("profile-confirm");
    ui.profile["_uiClickSerial"] = json!(1);
    ui.runtime.frame_number = 2;
    ui.screen = Screen::Game;
    update_sounds(&c, &state(0), &mut ui, 1);
    let click = ui
        .runtime
        .one_shots
        .iter()
        .find(|v| v.id == "ui-profile-click")
        .unwrap()
        .clone();
    assert_eq!(click.position_ms, Some(0));
    let mut restored: PresentationState =
        serde_json::from_value(serde_json::to_value(&ui).unwrap()).unwrap();
    update_sounds(&c, &state(0), &mut restored, 16);
    assert_eq!(
        restored
            .runtime
            .one_shots
            .iter()
            .find(|v| v.id == click.id)
            .unwrap()
            .position_ms,
        Some(16)
    );
    restored.screen = Screen::Saves;
    update_sounds(&c, &state(0), &mut restored, 1);
    assert_eq!(
        restored
            .runtime
            .one_shots
            .iter()
            .find(|v| v.id == click.id)
            .unwrap()
            .position_ms,
        Some(17),
        "Native UI WAV tails continue while the save panel is visible"
    );
    restored.screen = Screen::Menu;
    let duration = manifest["_audioDurations"][&click.resource_id]
        .as_u64()
        .unwrap();
    update_sounds(&c, &state(0), &mut restored, (duration - 18) as u32);
    assert!(restored.runtime.one_shots.iter().any(|v| v.id == click.id));
    update_sounds(&c, &state(0), &mut restored, 1);
    assert!(
        !restored.runtime.one_shots.iter().any(|v| v.id == click.id),
        "The original WAV must expire exactly at its verified duration"
    );
}
#[test]
fn unchanged_revision_sound_edges_keep_the_verified_wav_lifetime() {
    let (manifest, duration) = original_punch();
    let empty = Value::Null;
    let c = SceneContent {
        manifest: &manifest,
        maps: &empty,
        rules: &empty,
    };
    let mut next = state(0);
    next["revision"] = json!(7);
    next["lastSeq"] = json!(12);
    let mut ui = playing();
    ui.runtime.previous_snapshot["revision"] = json!(7);
    ui.runtime.previous_snapshot["lastSeq"] = json!(12);
    update_presentation(&c, &next, &mut ui, 16);
    assert_eq!(ui.runtime.one_shots.len(), 1);
    assert_eq!(ui.runtime.one_shots[0].position_ms, Some(0));
    assert_eq!(ui.runtime.previous_snapshot, next);
    let serial = ui.runtime.one_shots[0].restart_serial;
    update_presentation(&c, &next, &mut ui, 16);
    assert_eq!(ui.runtime.one_shots[0].position_ms, Some(16));
    assert_eq!(ui.runtime.one_shots[0].restart_serial, serial);
    update_presentation(&c, &next, &mut ui, (duration - 17) as u32);
    assert_eq!(ui.runtime.one_shots[0].position_ms, Some(duration - 1));
    update_presentation(&c, &next, &mut ui, 1);
    assert!(ui.runtime.one_shots.is_empty());
}
#[test]
fn save_options_freeze_cues_and_restored_cues_resume_without_retriggering() {
    let (manifest, _) = original_punch();
    let empty = Value::Null;
    let c = SceneContent {
        manifest: &manifest,
        maps: &empty,
        rules: &empty,
    };
    let next = state(0);
    let mut ui = playing();
    update_sounds(&c, &next, &mut ui, 16);
    ui.runtime.previous_snapshot = next.clone();
    for screen in [Screen::Saves, Screen::Options] {
        ui.screen = screen;
        update_sounds(&c, &next, &mut ui, 60000);
        assert_eq!(ui.runtime.one_shots[0].position_ms, Some(0));
    }
    let mut restored: PresentationState =
        serde_json::from_value(serde_json::to_value(&ui).unwrap()).unwrap();
    restored.screen = Screen::Game;
    update_sounds(&c, &next, &mut restored, 17);
    assert_eq!(restored.runtime.one_shots[0].position_ms, Some(17));
    assert_eq!(restored.runtime.one_shots[0].restart_serial, 1);
    restored.runtime.previous_snapshot = state(-1);
    restored.runtime.frame_number = 2;
    update_sounds(&c, &next, &mut restored, 17);
    assert_eq!(restored.runtime.one_shots.len(), 1);
    assert_eq!(restored.runtime.one_shots[0].position_ms, Some(34));
    assert_eq!(restored.runtime.one_shots[0].restart_serial, 1);
    restored.runtime.previous_snapshot = next.clone();
    let other = json!({"pending":{"kind":"minigame","game":"hammer","state":{"phase":"help"}}});
    update_sounds(&c, &other, &mut restored, 1);
    assert!(restored.runtime.one_shots.is_empty());
    for screen in [Screen::Menu, Screen::Profile] {
        restored.runtime.previous_snapshot = state(-1);
        restored.screen = Screen::Game;
        update_sounds(&c, &next, &mut restored, 1);
        assert!(!restored.runtime.one_shots.is_empty());
        restored.screen = screen;
        update_sounds(&c, &next, &mut restored, 1);
        assert!(restored.runtime.one_shots.is_empty());
    }
}
