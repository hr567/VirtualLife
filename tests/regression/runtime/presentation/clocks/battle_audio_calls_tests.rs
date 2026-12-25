//! Original input/Play/Stop records drive the expected live WAV buffers.
//! This module belongs inside `clocks`, so it exercises `update_sounds` and
//! actual composition rather than asserting only the native_audio return value.
use super::*;
use std::{collections::BTreeMap, path::PathBuf, sync::OnceLock};
use virtual_life_core::{
    battle::{BattleGame, BattlePhase, BattleRules},
    rng::ReplayRng,
};

struct Fixtures {
    manifest: Value,
    maps: Value,
    rules: Value,
    native: Value,
    durations: BTreeMap<String, u64>,
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixtures() -> &'static Fixtures {
    static DATA: OnceLock<Fixtures> = OnceLock::new();
    DATA.get_or_init(|| {
        let read = |path: &str| {
            serde_json::from_slice::<Value>(
                &virtual_life_integration::read(root().join(path)).unwrap(),
            )
            .unwrap()
        };
        let mut manifest = read("assets/manifest.json");
        let native = read("tests/fixtures/original-battle-audio-calls.json");
        assert_eq!(
            native["sourceSha256"],
            "e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0"
        );
        assert_eq!(native["verification"]["matchedCompleteBaselineFrames"], 16);
        assert_eq!(native["verification"]["recordedCompleteFrames"], 20);
        assert_eq!(native["verification"]["audioCalls"], 24);
        assert_eq!(native["verification"]["inputQueries"], 92);
        let mut durations = BTreeMap::new();
        for (name, entry) in native["soundResources"].as_object().unwrap() {
            let resource = s(entry, "/resource");
            let sha = &manifest["resources"][resource]["sha256"];
            assert_eq!(*sha, entry["sourceSha256"], "original WAV identity: {name}");
            let object = a(&manifest, "/objects")
                .iter()
                .find(|entry| entry["sha256"] == *sha)
                .unwrap();
            let bytes = virtual_life_integration::read(root().join(s(object, "/path"))).unwrap();
            let wave = crate::audio::WaveInfo::parse(&bytes).unwrap();
            let pcm = &entry["pcm"];
            let rate = pcm["sampleRate"].as_u64().unwrap();
            let count = pcm["sampleCount"].as_u64().unwrap();
            let alignment =
                pcm["channels"].as_u64().unwrap() * pcm["sampleWidth"].as_u64().unwrap();
            assert_eq!(u64::from(wave.alignment), alignment);
            assert_eq!(u64::from(wave.byte_rate), rate * alignment);
            assert_eq!(wave.length as u64, count * alignment);
            // Independent integer ceiling from the original PCM frame count.
            let duration = (count * 1000).div_ceil(rate);
            assert!(duration > 100);
            durations.insert(resource.to_owned(), duration);
        }
        manifest["_audioDurations"] = json!(durations);
        Fixtures {
            manifest,
            maps: read("assets/catalog/maps.json"),
            rules: read("assets/catalog/rules.json"),
            native,
            durations,
        }
    })
}

fn content() -> SceneContent<'static> {
    let f = fixtures();
    SceneContent {
        manifest: &f.manifest,
        maps: &f.maps,
        rules: &f.rules,
    }
}

fn new_game() -> (BattleGame, ReplayRng) {
    let f = fixtures();
    let case = &f.native["case"];
    let rules: BattleRules = serde_json::from_value(f.rules["battle"].clone()).unwrap();
    let mut rng = ReplayRng::new(case["seed"].as_u64().unwrap());
    let mut game = BattleGame::new(
        serde_json::from_value(case["input"].clone()).unwrap(),
        serde_json::from_value(case["persistent"].clone()).unwrap(),
        &rules,
        &mut rng,
    )
    .unwrap();
    let initial_rng = rng.clone();
    for _ in 0..26 {
        game.tick(0, &mut rng);
    }
    assert_eq!(game.phase, BattlePhase::Intro);
    assert!(!game.help);
    assert_eq!(rng, initial_rng);
    game.start().unwrap();
    assert_eq!(game.phase, BattlePhase::Playing);
    assert_eq!(game.clock_ms, 0);
    (game, rng)
}

fn snapshot(game: &BattleGame, command_sequence: u64) -> Value {
    // These host sequence fields deliberately distinguish commands from ticks.
    // The sound identity must come from actual calls, not this command counter.
    json!({"lastSeq":command_sequence,"revision":command_sequence,
        "player":{"name":"原版同毫秒音频"},
        "pending":{"kind":"battle","game":"ordinary","state":game}})
}

fn replay_frame(game: &mut BattleGame, rng: &mut ReplayRng, frame: &Value, sequence: &mut u64) {
    if let Some(index) = frame["select"].as_u64() {
        game.select_card(index as usize).unwrap();
        *sequence += 1;
    }
    if b(frame, "/attack") {
        let ready = game.can_attack();
        let before = json!(game);
        let result = game.attack();
        *sequence += 1;
        if ready {
            result.unwrap();
            assert!(
                a(frame, "/inputQueries")
                    .iter()
                    .any(|query| query["returnSite"] == "0045A18B" && query["returned"] == 1)
            );
        } else {
            // The old driver also requests a release on frame 0, while the
            // native guard has no active button. Public input rejects it too.
            assert!(result.is_err());
            assert_eq!(json!(game), before);
            assert!(
                !a(frame, "/inputQueries")
                    .iter()
                    .any(|query| query["returnSite"] == "0045A18B" && query["returned"] == 1)
            );
        }
    }
    game.tick(n(frame, "/elapsedMs") as u32, rng);
    *sequence += 1;
    assert_eq!(u64::from(game.clock_ms), frame["time"].as_u64().unwrap());
    assert_original_state(game, rng, &frame["after"], n(frame, "/index"));
}

fn assert_original_state(game: &BattleGame, rng: &ReplayRng, expected: &Value, index: i32) {
    let actual = json!(game);
    for (field, value) in expected.as_object().unwrap() {
        if ["cards", "tracks", "layers", "rngState", "rngDraws"].contains(&field.as_str()) {
            continue;
        }
        let wanted = if actual[field].is_boolean() && value.is_number() {
            json!(value.as_i64().unwrap() != 0)
        } else {
            value.clone()
        };
        assert_eq!(actual[field], wanted, "native frame {index}: {field}");
    }
    assert_eq!(
        json!(game.cards[..game.card_count]),
        expected["cards"],
        "native frame {index}: cards"
    );
    assert_eq!(
        u64::from(rng.state),
        expected["rngState"].as_u64().unwrap(),
        "native frame {index}: RNG state"
    );
    assert_eq!(
        rng.draws,
        expected["rngDraws"].as_u64().unwrap(),
        "native frame {index}: RNG draws"
    );
    for (name, wanted) in expected["tracks"].as_object().unwrap() {
        let track = &game.tracks[name];
        assert_eq!(
            json!([
                track.frame,
                track.last_tick,
                i32::from(track.initial_frame),
                track.x,
                track.y
            ]),
            *wanted,
            "native frame {index}: track {name}"
        );
    }
    let wanted = a(expected, "/layers")
        .iter()
        .map(|layer| {
            json!([
                game.tracks[s(&layer[0], "")].resource,
                layer[1],
                layer[2],
                layer[3]
            ])
        })
        .collect::<Vec<_>>();
    let actual = game
        .layers
        .iter()
        .map(|layer| json!([layer.resource, layer.frame, layer.x, layer.y]))
        .collect::<Vec<_>>();
    assert_eq!(
        actual, wanted,
        "native frame {index}: ordered animation calls"
    );
}

#[derive(Clone)]
struct ExpectedBuffer {
    resource: String,
    position: u64,
    serial: u64,
    paused: bool,
}

fn expected_step(buffers: &mut BTreeMap<String, ExpectedBuffer>, frame: &Value, serial: u64) {
    let dt = frame["elapsedMs"].as_u64().unwrap();
    buffers.retain(|_, buffer| {
        if buffer.paused {
            return true;
        }
        buffer.position += dt;
        buffer.position < fixtures().durations[&buffer.resource]
    });
    for call in a(frame, "/audioCalls") {
        let id = format!("battle-cue-{}", s(call, "/name"));
        let resource = s(call, "/resource").to_owned();
        match s(call, "/operation") {
            "play" => {
                assert_eq!(call["looped"], 0);
                if let Some(buffer) = buffers.get_mut(&id) {
                    assert_eq!(buffer.resource, resource);
                    buffer.paused = false;
                } else {
                    buffers.insert(
                        id,
                        ExpectedBuffer {
                            resource,
                            position: 0,
                            serial,
                            paused: false,
                        },
                    );
                }
            }
            "stop" => {
                if let Some(buffer) = buffers.get_mut(&id) {
                    buffer.paused = true;
                }
            }
            other => panic!("Unexpected original audio operation {other}"),
        }
    }
}

fn expected_value(buffers: &BTreeMap<String, ExpectedBuffer>) -> Value {
    Value::Object(buffers.iter().map(|(id, buffer)| (id.clone(), json!({
        "resource":buffer.resource,"position":buffer.position,"serial":buffer.serial,"paused":buffer.paused
    }))).collect())
}

fn actual_value(ui: &PresentationState) -> Value {
    let mut buffers = serde_json::Map::new();
    for sound in &ui.runtime.one_shots {
        assert!(!sound.looped);
        assert!(
            buffers
                .insert(
                    sound.id.clone(),
                    json!({"resource":sound.resource_id,
            "position":sound.position_ms,"serial":sound.restart_serial,"paused":sound.paused})
                )
                .is_none(),
            "A native buffer must have one retained instance"
        );
    }
    Value::Object(buffers)
}

fn sound_step(c: &SceneContent<'_>, ui: &mut PresentationState, snapshot: &Value, dt: u32) {
    ui.runtime.frame_number += 1;
    update_sounds(c, snapshot, ui, dt);
    ui.runtime.previous_snapshot = snapshot.clone();
}

fn assert_composition_preserves_calls(
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &PresentationState,
) {
    let state = json!(ui);
    let scene = json!(super::super::compose(c, snapshot, ui));
    for _ in 0..3 {
        assert_eq!(json!(super::super::compose(c, snapshot, ui)), scene);
        assert_eq!(
            json!(ui),
            state,
            "composition cannot consume or replay an audio call"
        );
    }
    let restored: PresentationState = serde_json::from_value(state).unwrap();
    assert_eq!(json!(super::super::compose(c, snapshot, &restored)), scene);
    for sound in &ui.runtime.one_shots {
        let matches = a(&scene, "/sounds")
            .iter()
            .filter(|entry| entry["id"] == sound.id)
            .collect::<Vec<_>>();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0]["preserve_cursor"], true);
        assert_eq!(matches[0]["position_ms"], json!(sound.position_ms));
    }
}

#[test]
fn original_same_clock_inputs_keep_new_play_calls_and_stop_live_pcm() {
    let c = content();
    let (mut game, mut rng) = new_game();
    let mut sequence = 0;
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    ui.runtime.previous_snapshot = snapshot(&game, sequence);
    let mut expected = BTreeMap::new();
    let mut differences = Vec::new();
    for frame in a(&fixtures().native, "/case/frames") {
        replay_frame(&mut game, &mut rng, frame, &mut sequence);
        let snapshot = snapshot(&game, sequence);
        sound_step(&c, &mut ui, &snapshot, n(frame, "/elapsedMs") as u32);
        expected_step(&mut expected, frame, ui.runtime.frame_number);
        let actual = actual_value(&ui);
        let wanted = expected_value(&expected);
        if actual != wanted {
            differences.push(format!(
                "frame {} clock {}: actual {actual}, original calls require {wanted}",
                n(frame, "/index"),
                game.clock_ms
            ));
        }
        assert_composition_preserves_calls(&c, &snapshot, &ui);
    }
    assert_eq!(game.clock_ms, 1600);
    assert_eq!(
        expected["battle-cue-card"].serial, 17,
        "repeated Play retains the first PCM cursor"
    );
    assert_eq!(expected["battle-cue-cooldownReady"].position, 700);
    assert!(expected["battle-cue-cooldownReady"].paused);
    assert_eq!(expected["battle-cue-showCards"].serial, 19);
    assert_eq!(expected["battle-cue-combo2"].serial, 20);
    assert!(
        differences.is_empty(),
        "native same-clock audio differences:\n{}",
        differences.join("\n")
    );

    // The stopped original buffer survives while all three later sounds finish.
    let snapshot = snapshot(&game, sequence);
    let tail = *fixtures().durations.values().max().unwrap() as u32;
    sound_step(&c, &mut ui, &snapshot, tail);
    assert_eq!(ui.runtime.one_shots.len(), 1);
    let stopped = &ui.runtime.one_shots[0];
    assert_eq!(stopped.id, "battle-cue-cooldownReady");
    assert!(stopped.paused);
    assert_eq!(stopped.position_ms, Some(700));
    let before = actual_value(&ui);
    let mut restored: PresentationState = serde_json::from_value(json!(&ui)).unwrap();
    sound_step(&c, &mut restored, &snapshot, 0);
    assert_eq!(
        actual_value(&restored),
        before,
        "restored consumed calls must not revive expired sounds"
    );
    sound_step(&c, &mut restored, &json!({"pending":null}), 1);
    assert!(
        restored.runtime.one_shots.is_empty(),
        "module destruction releases stopped buffers too"
    );
}

#[test]
fn same_clock_hover_and_restored_composition_do_not_replay_old_calls() {
    let c = content();
    let (mut game, mut rng) = new_game();
    let mut sequence = 0;
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    ui.runtime.previous_snapshot = snapshot(&game, sequence);
    for frame in a(&fixtures().native, "/case/frames").iter().take(16) {
        replay_frame(&mut game, &mut rng, frame, &mut sequence);
        sound_step(
            &c,
            &mut ui,
            &snapshot(&game, sequence),
            n(frame, "/elapsedMs") as u32,
        );
    }
    assert_eq!(game.clock_ms, 1600);
    assert_eq!(game.sounds, ["cooldownReady"]);
    assert_eq!(ui.runtime.one_shots.len(), 1);
    let current = snapshot(&game, sequence);
    let resource = s(&fixtures().native, "/soundResources/cooldownReady/resource");
    sound_step(&c, &mut ui, &current, fixtures().durations[resource] as u32);
    assert!(
        ui.runtime.one_shots.is_empty(),
        "a consumed call cannot replay after its WAV finishes"
    );
    assert_composition_preserves_calls(&c, &current, &ui);

    let rng_before = rng.clone();
    let sounds_before = game.sounds.clone();
    game.hover_card(Some(0)).unwrap();
    sequence += 1;
    assert_eq!(
        game.sounds, sounds_before,
        "hover keeps the last tick's event array"
    );
    assert_eq!(game.clock_ms, 1600);
    assert_eq!(rng, rng_before);
    let hovered = snapshot(&game, sequence);
    assert_ne!(hovered["lastSeq"], current["lastSeq"]);
    assert_ne!(
        hovered["pending"]["state"]["hoveredCard"],
        current["pending"]["state"]["hoveredCard"]
    );
    sound_step(&c, &mut ui, &hovered, 0);
    assert!(
        ui.runtime.one_shots.is_empty(),
        "command sequence changes do not create native Play calls"
    );
    assert_composition_preserves_calls(&c, &hovered, &ui);
    let mut restored: PresentationState = serde_json::from_value(json!(&ui)).unwrap();
    for _ in 0..3 {
        sound_step(&c, &mut restored, &hovered, 0);
        assert!(
            restored.runtime.one_shots.is_empty(),
            "same-clock restored polling cannot replay stale sound events"
        );
    }
}
