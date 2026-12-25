//! Controlled GasGame boundary cases with original WAV durations and static
//! Visual Studio calls. These are not original-device recordings.
use super::*;
use virtual_life_core::{
    gas::{GasGame, GasPhase},
    rng::ReplayRng,
};

struct Fixture {
    manifest: Value,
}
impl Fixture {
    fn new() -> Self {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut manifest: Value = serde_json::from_slice(
            &virtual_life_integration::read(root.join("assets/manifest.json")).unwrap(),
        )
        .unwrap();
        let mut durations = serde_json::Map::new();
        for number in [2, 4, 5, 6, 9, 10, 11, 13] {
            let resource = resource(number);
            let hash = &manifest["resources"][&resource]["sha256"];
            let object = manifest["objects"]
                .as_array()
                .unwrap()
                .iter()
                .find(|o| o["sha256"] == *hash)
                .unwrap();
            let bytes = virtual_life_integration::read(root.join(object["path"].as_str().unwrap()))
                .unwrap();
            let duration = crate::audio::WaveInfo::parse(&bytes).unwrap().duration();
            durations.insert(
                resource,
                json!(
                    duration.as_millis() as u64
                        + u64::from(!duration.subsec_nanos().is_multiple_of(1_000_000))
                ),
            );
        }
        manifest["_audioDurations"] = Value::Object(durations);
        Self { manifest }
    }
    fn content(&self) -> SceneContent<'_> {
        SceneContent {
            manifest: &self.manifest,
            maps: &Value::Null,
            rules: &Value::Null,
        }
    }
}
fn resource(number: u8) -> String {
    format!("install/sound/gb/gbsb{number:02}.wav")
}
fn snapshot(game: &GasGame) -> Value {
    json!({"pending":{"kind":"minigame","game":"gas","state":game}})
}
fn setup(game: &GasGame) -> PresentationState {
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    ui.runtime.previous_snapshot = snapshot(game);
    ui
}
fn step(
    c: &SceneContent<'_>,
    game: &mut GasGame,
    rng: &mut ReplayRng,
    ui: &mut PresentationState,
    dt: u32,
) -> SceneFrame {
    game.tick(dt, rng).unwrap();
    let next = snapshot(game);
    ui.runtime.frame_number += 1;
    update_sounds(c, &next, ui, dt);
    ui.runtime.previous_snapshot = next.clone();
    super::super::compose(c, &next, ui)
}
fn queued(ui: &PresentationState, number: u8) -> Option<&SceneSound> {
    ui.runtime
        .one_shots
        .iter()
        .find(|s| s.resource_id == resource(number))
}

#[test]
fn target_buffer_survives_help_and_miss_without_looping_or_restarting() {
    let f = Fixture::new();
    let c = f.content();
    let mut game = GasGame::new(350);
    game.start().unwrap();
    let mut rng = ReplayRng::new(42);
    let mut ui = setup(&game);
    let frame = step(&c, &mut game, &mut rng, &mut ui, 1);
    assert!(
        frame
            .sounds
            .iter()
            .any(|s| s.resource_id == resource(11) && !s.looped)
    );
    let serial = queued(&ui, 11).unwrap().restart_serial;
    game.show_help().unwrap();
    step(&c, &mut game, &mut rng, &mut ui, 20);
    assert_eq!(queued(&ui, 11).unwrap().restart_serial, serial);
    assert_eq!(queued(&ui, 11).unwrap().position_ms, Some(20));
    game.start().unwrap();
    game.throw().unwrap();
    step(&c, &mut game, &mut rng, &mut ui, 1);
    assert_eq!(game.phase, GasPhase::Miss);
    assert_eq!(queued(&ui, 11).unwrap().restart_serial, serial);
    assert!(!queued(&ui, 11).unwrap().paused);
}

#[test]
fn hit_and_miss_test_the_previous_frame_then_stop_after_the_final_submission() {
    let f = Fixture::new();
    let c = f.content();
    for (phase, index, threshold, number) in [(GasPhase::Hit, 4, 9, 2), (GasPhase::Miss, 5, 4, 10)]
    {
        let mut game = GasGame::new(350);
        game.phase = phase;
        game.animations[index].initial_frame = false;
        game.animations[index].frame = threshold;
        let mut rng = ReplayRng::new(42);
        let mut ui = setup(&game);
        ui.runtime.device_audio = true;
        let frame = step(&c, &mut game, &mut rng, &mut ui, 72);
        assert_eq!(game.animations[index].frame, threshold + 1);
        assert!(
            !frame
                .sounds
                .iter()
                .any(|s| s.resource_id == resource(number)),
            "no call before advancing the threshold frame"
        );
        step(&c, &mut game, &mut rng, &mut ui, 0);
        let serial = queued(&ui, number).unwrap().restart_serial;
        assert!(!queued(&ui, number).unwrap().paused);
        while game.animations[index].frame < game.animations[index].frame_count - 1 {
            step(&c, &mut game, &mut rng, &mut ui, 72);
            assert_eq!(queued(&ui, number).unwrap().restart_serial, serial);
        }
        assert!(
            !queued(&ui, number).unwrap().paused,
            "last draw still owns the buffer"
        );
        step(&c, &mut game, &mut rng, &mut ui, 0);
        assert_eq!(game.phase, GasPhase::Playing);
        assert!(queued(&ui, number).unwrap().paused);
        assert_eq!(queued(&ui, number).unwrap().restart_serial, serial);
    }
}

#[test]
fn player_play_then_stop_is_ordered_and_quiet_redraw_does_not_resume_it() {
    let f = Fixture::new();
    let c = f.content();
    let mut game = GasGame::new(350);
    game.start().unwrap();
    game.player_state = 2;
    let mut rng = ReplayRng::new(42);
    let mut ui = setup(&game);
    game.throw().unwrap();
    step(&c, &mut game, &mut rng, &mut ui, 1);
    assert_eq!(game.phase, GasPhase::Miss);
    let cue = queued(&ui, 9).unwrap();
    assert!(cue.paused);
    assert!(!cue.looped);
    let serial = cue.restart_serial;
    let next = snapshot(&game);
    update_sounds(&c, &next, &mut ui, 20);
    assert!(queued(&ui, 9).unwrap().paused);
    assert_eq!(queued(&ui, 9).unwrap().restart_serial, serial);
    assert_eq!(queued(&ui, 9).unwrap().position_ms, Some(0));
}

#[test]
fn target_sound_uses_pre_movement_state_and_resumes_the_other_fixed_buffer() {
    let f = Fixture::new();
    let c = f.content();
    let mut game = GasGame::new(350);
    game.start().unwrap();
    let mut rng = ReplayRng::new(42);
    let mut ui = setup(&game);
    ui.runtime.device_audio = true;
    step(&c, &mut game, &mut rng, &mut ui, 0);
    let serial = queued(&ui, 11).unwrap().restart_serial;
    game.target_state = 3;
    game.targets[3].x = 22;
    game.target_speed = 10;
    step(&c, &mut game, &mut rng, &mut ui, 0);
    assert_eq!(
        game.target_state, 0,
        "movement wraps after the audio branch"
    );
    assert!(!queued(&ui, 4).unwrap().paused);
    assert!(queued(&ui, 11).unwrap().paused);
    ui = serde_json::from_value(json!(&ui)).unwrap();
    step(&c, &mut game, &mut rng, &mut ui, 0);
    assert!(queued(&ui, 4).unwrap().paused);
    assert!(!queued(&ui, 11).unwrap().paused);
    assert_eq!(queued(&ui, 11).unwrap().restart_serial, serial);
}

#[test]
fn win_loss_and_reward_keep_native_buffer_lifetimes() {
    let f = Fixture::new();
    let c = f.content();
    let mut game = GasGame::new(350);
    game.start().unwrap();
    game.successes = 1;
    game.attempts = 3;
    game.ending_pending = true;
    let mut rng = ReplayRng::new(42);
    let mut ui = setup(&game);
    ui.runtime.device_audio = true;
    step(&c, &mut game, &mut rng, &mut ui, 1);
    assert!(!queued(&ui, 6).unwrap().paused);
    step(&c, &mut game, &mut rng, &mut ui, 4000);
    assert_eq!(game.phase, GasPhase::WonWait);
    let frame = step(&c, &mut game, &mut rng, &mut ui, 1000);
    assert_eq!(game.phase, GasPhase::Reward);
    assert!(queued(&ui, 6).unwrap().paused);
    assert!(frame.sounds.iter().any(|s| s.id == "gas-music" && s.looped));
    update_sounds(&c, &json!({"pending":null}), &mut ui, 1);
    assert!(ui.runtime.one_shots.is_empty());

    let mut game = GasGame::new(350);
    game.phase = GasPhase::Lost;
    game.animations[7].initial_frame = false;
    game.animations[7].frame = 13;
    let mut ui = setup(&game);
    ui.runtime.device_audio = true;
    step(&c, &mut game, &mut rng, &mut ui, 72);
    assert!(queued(&ui, 5).is_none());
    step(&c, &mut game, &mut rng, &mut ui, 0);
    let serial = queued(&ui, 5).unwrap().restart_serial;
    step(&c, &mut game, &mut rng, &mut ui, 0);
    assert_eq!(queued(&ui, 5).unwrap().restart_serial, serial);
    while game.phase == GasPhase::Lost {
        step(&c, &mut game, &mut rng, &mut ui, 72);
    }
    assert_eq!(game.phase, GasPhase::LostFall);
    assert!(queued(&ui, 5).unwrap().paused);
}

#[test]
fn legacy_result_buffer_and_ended_target_sample_keep_their_native_ownership() {
    let f = Fixture::new();
    let c = f.content();
    let mut game = GasGame::new(350);
    game.phase = GasPhase::WonWait;
    let mut rng = ReplayRng::new(42);
    let mut ui = setup(&game);
    ui.runtime.device_audio = true;
    ui.runtime.one_shots.push(SceneSound {
        id: "gas-won".into(),
        resource_id: resource(6),
        restart_serial: 77,
        position_ms: Some(341),
        ..Default::default()
    });
    ui = serde_json::from_value(json!(&ui)).unwrap();
    // Device ownership is intentionally not serialized; the live host sets it.
    ui.runtime.device_audio = true;
    step(&c, &mut game, &mut rng, &mut ui, 1000);
    let cue = queued(&ui, 6).unwrap();
    assert_eq!(cue.id, "gas-cue-6");
    assert!(cue.paused);
    assert_eq!(cue.restart_serial, 77);
    assert_eq!(cue.position_ms, Some(341));

    let mut game = GasGame::new(350);
    game.start().unwrap();
    let mut ui = setup(&game);
    step(&c, &mut game, &mut rng, &mut ui, 1);
    let serial = queued(&ui, 11).unwrap().restart_serial;
    let duration = f.manifest["_audioDurations"][resource(11)]
        .as_u64()
        .unwrap() as u32;
    step(&c, &mut game, &mut rng, &mut ui, duration - 1);
    assert_eq!(queued(&ui, 11).unwrap().restart_serial, serial);
    step(&c, &mut game, &mut rng, &mut ui, 1);
    assert_ne!(queued(&ui, 11).unwrap().restart_serial, serial);
    assert_eq!(queued(&ui, 11).unwrap().position_ms, Some(0));
}

#[test]
fn static_gas_sound_mapping_and_calls_are_fixed_nonlooping_buffers() {
    let evidence: Value =
        serde_json::from_str(include_str!("../../../../fixtures/original-gas-audio.json")).unwrap();
    for (object, name) in [
        ("004B6854", "gbsb11"),
        ("004B6888", "gbsb04"),
        ("004B68AC", "gbsb02"),
        ("004B6880", "gbsb10"),
        ("004B68C8", "gbsb09"),
    ] {
        assert!(
            a(&evidence, "/sounds")
                .iter()
                .any(|s| s["object"] == object && s["name"] == format!("sound\\gb\\{name}.wav"))
        );
    }
    for (address, instruction) in [
        ("004269A8", "call 0045A370"),
        ("00426A52", "call 0045A3E0"),
        ("00426E4E", "call 0045A370"),
        ("00426E72", "call 0045A370"),
        ("00426E7D", "call 0045A3E0"),
        ("00426F70", "call 0045A3E0"),
        ("00426F81", "call 0045A370"),
    ] {
        assert!(
            a(&evidence, "/main")
                .iter()
                .any(|row| row["address"] == address && row["instruction"] == instruction),
            "{address}"
        );
    }
    assert!(
        a(&evidence, "/play")
            .iter()
            .all(|row| !s(row, "/instruction").contains("+34h"))
    );
}
