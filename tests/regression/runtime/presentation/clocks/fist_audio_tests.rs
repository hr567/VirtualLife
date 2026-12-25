//! Static Visual Studio call sites plus real FistGame steps. Controlled boundary
//! states are not natural full-life routes or historical audio-device captures.
use super::*;
use virtual_life_core::{
    fist::{FistGame, FistPhase},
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
        for number in 2..=6 {
            let resource = format!("install/fistgame/gbsf{number:02}.wav");
            let hash = &manifest["resources"][&resource]["sha256"];
            let object = manifest["objects"]
                .as_array()
                .unwrap()
                .iter()
                .find(|object| object["sha256"] == *hash)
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
fn snapshot(game: &FistGame) -> Value {
    json!({"pending":{"kind":"minigame","game":"fist","state":game}})
}
fn playing(game: &FistGame) -> PresentationState {
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    ui.runtime.previous_snapshot = snapshot(game);
    ui
}
fn step(c: &SceneContent<'_>, game: &mut FistGame, ui: &mut PresentationState, elapsed: u32) {
    let mut rng = ReplayRng::new(1);
    game.tick(elapsed, &mut rng).unwrap();
    assert_eq!(rng.draws, 0);
    let next = snapshot(game);
    ui.runtime.frame_number += 1;
    update_sounds(c, &next, ui, elapsed);
    ui.runtime.previous_snapshot = next;
}
fn sound<'a>(ui: &'a PresentationState, id: &str) -> &'a SceneSound {
    ui.runtime
        .one_shots
        .iter()
        .find(|sound| sound.id == id)
        .unwrap_or_else(|| panic!("missing {id}: {:?}", ui.runtime.one_shots))
}
fn striker(frame: i16) -> FistGame {
    let mut game = FistGame::new(1000);
    game.start().unwrap();
    game.player_state = 3;
    game.strike_frame = frame;
    game
}

#[test]
fn last_gameplay_calls_survive_the_result_pause_boundary() {
    let fixture = Fixture::new();
    let c = fixture.content();
    for (frame, target_x, ids) in [
        (-1, 21, vec!["fist-punch"]),
        (5, 21, vec!["fist-impact"]),
        (6, 230, vec!["fist-hit", "fist-score"]),
        (6, 21, vec!["fist-miss"]),
    ] {
        let mut game = striker(frame);
        game.target_x = target_x;
        game.remaining_seconds = 1;
        let mut ui = playing(&game);
        step(&c, &mut game, &mut ui, 1000);
        assert_eq!(game.phase, FistPhase::ResultPause);
        for id in ids {
            assert_eq!(
                sound(&ui, id).position_ms,
                Some(0),
                "last strike frame {frame}"
            );
        }
        let first = ui.runtime.one_shots.clone();
        step(&c, &mut game, &mut ui, 1);
        for original in first {
            assert_eq!(
                sound(&ui, &original.id).restart_serial,
                original.restart_serial
            );
            assert_eq!(sound(&ui, &original.id).position_ms, Some(1));
        }
    }
}

#[test]
fn punch_stop_and_next_play_preserve_the_original_pcm_cursor() {
    let fixture = Fixture::new();
    let c = fixture.content();
    let mut game = striker(-1);
    let mut ui = playing(&game);
    step(&c, &mut game, &mut ui, 151);
    let serial = sound(&ui, "fist-punch").restart_serial;
    for _ in 0..6 {
        step(&c, &mut game, &mut ui, 151);
    }
    assert_eq!(game.strike_frame, 6);
    assert!(
        sound(&ui, "fist-punch").paused,
        "0040D7B2 stops the punch before playing the impact"
    );
    assert_eq!(sound(&ui, "fist-punch").position_ms, Some(906));
    // Restore the actual paused presentation state, then use real game input.
    ui = serde_json::from_value(serde_json::to_value(ui).unwrap()).unwrap();
    step(&c, &mut game, &mut ui, 151);
    assert_eq!(game.strike_frame, -1);
    game.input(false, false, true);
    step(&c, &mut game, &mut ui, 151);
    assert_eq!(game.strike_frame, 0);
    assert!(!sound(&ui, "fist-punch").paused);
    assert_eq!(sound(&ui, "fist-punch").restart_serial, serial);
    assert_eq!(sound(&ui, "fist-punch").position_ms, Some(906));
    step(&c, &mut game, &mut ui, 1);
    assert_eq!(sound(&ui, "fist-punch").position_ms, Some(907));
    update_sounds(&c, &json!({"pending":null}), &mut ui, 1);
    assert!(
        ui.runtime.one_shots.is_empty(),
        "native module destruction releases all its buffers"
    );
}

#[test]
fn blocked_strike_stops_impact_and_later_play_resumes_it() {
    let fixture = Fixture::new();
    let c = fixture.content();
    let mut game = striker(5);
    game.target_state = 6;
    game.target_frame = 0;
    game.target_interval = 100;
    let mut ui = playing(&game);
    step(&c, &mut game, &mut ui, 151);
    let serial = sound(&ui, "fist-impact").restart_serial;
    step(&c, &mut game, &mut ui, 151);
    assert_eq!(game.strike_frame, 7);
    step(&c, &mut game, &mut ui, 151);
    assert_eq!(game.strike_frame, -1);
    assert!(
        sound(&ui, "fist-impact").paused,
        "0040D7DC stops the eighth-frame path"
    );
    assert_eq!(sound(&ui, "fist-impact").position_ms, Some(302));
    step(&c, &mut game, &mut ui, 151);
    assert_ne!(game.target_state, 6);
    game.input(false, false, true);
    for _ in 0..7 {
        step(&c, &mut game, &mut ui, 151);
    }
    assert_eq!(game.strike_frame, 6);
    assert!(!sound(&ui, "fist-impact").paused);
    assert_eq!(sound(&ui, "fist-impact").restart_serial, serial);
    assert_eq!(sound(&ui, "fist-impact").position_ms, Some(302));
}

#[test]
fn static_fist_audio_calls_precede_the_final_gameplay_submission() {
    let evidence: Value = serde_json::from_str(include_str!(
        "../../../../fixtures/original-fist-audio.json"
    ))
    .unwrap();
    assert_eq!(
        evidence["source"]["sha256"],
        "e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0"
    );
    for (group, address, instruction) in [
        ("punch", "0040D7B2", "call 0045A3E0"),
        ("punch", "0040D7BF", "call 0045A370"),
        ("punch", "0040D7DC", "call 0045A3E0"),
        ("collision", "0040D85A", "call 0045A370"),
        ("collision", "0040D8AA", "call 0045A370"),
        ("collision", "0040D8DF", "call 0045A370"),
        ("finalGameplay", "0040DD3E", "call 00456C20"),
        ("finalGameplay", "0040DD43", "cmp word ptr [esp+10h],0"),
        ("play", "0045A397", "call 0045A3E0"),
        ("play", "0045A3CD", "call dword ptr [edx+30h]"),
        ("stop", "0045A403", "call dword ptr [ecx+48h]"),
        ("seek", "0045A431", "call dword ptr [ecx+34h]"),
    ] {
        let row = evidence[group]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["address"] == address)
            .unwrap();
        assert_eq!(row["instruction"], instruction);
    }
    assert!(
        evidence["play"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| !s(row, "/instruction").contains("+34h"))
    );
    for number in 2..=6 {
        assert_eq!(
            evidence["sounds"][number - 1]["name"],
            format!("fistgame\\gbsf{number:02}.wav")
        );
    }
}
