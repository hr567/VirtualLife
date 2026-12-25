//! Actual original bonus calls, replayed through the shared presentation queue.
//! These tests are frozen before the audit28 product correction.
use super::*;
use std::path::PathBuf;
use virtual_life_core::{bonus::BonusAnimation, rng::ReplayRng};

const RESOURCE: &str = "install/public/bonus/bonus.wav";

fn evidence() -> Value {
    serde_json::from_str(include_str!(
        "../../../../fixtures/original-bonus-audio.json"
    ))
    .unwrap()
}

fn content_data() -> (Value, Value, u64) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut manifest: Value = serde_json::from_slice(
        &virtual_life_integration::read(root.join("assets/manifest.json")).unwrap(),
    )
    .unwrap();
    let hash = manifest["resources"][RESOURCE]["sha256"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        hash,
        "43dcbdcb99d80b5a75acdd9edbf3227831899de5a50b83249ba2ffb56ba5105e"
    );
    let object = manifest["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["sha256"] == hash)
        .unwrap();
    let bytes =
        virtual_life_integration::read(root.join(object["path"].as_str().unwrap())).unwrap();
    let info = crate::audio::WaveInfo::parse(&bytes).unwrap();
    let duration = info.duration();
    let duration_ms =
        duration.as_millis() as u64 + u64::from(!duration.subsec_nanos().is_multiple_of(1_000_000));
    assert_eq!(duration_ms, 252);
    manifest["_audioDurations"] = json!({(RESOURCE): duration_ms});
    let rules = serde_json::from_slice(
        &virtual_life_integration::read(root.join("assets/catalog/rules.json")).unwrap(),
    )
    .unwrap();
    (manifest, rules, duration_ms)
}

fn host(bonus: &BonusAnimation, now: u32, ordinary: bool) -> Value {
    if ordinary {
        json!({"pending":{"kind":"battle","game":"ordinary","state":{
            "clockMs":now,"phase":"reward","bonusKind":0,"bonus":bonus,"sounds":[],"soundStops":[]
        }}})
    } else {
        // The original shared 00453B00 is also used by the minigame reward.
        json!({"pending":{"kind":"minigame","game":"tracking","state":{
            "clockMs":now,"phase":"reward","reward":bonus
        }}})
    }
}

fn run_cases(cases: &[Value], ordinary: bool) -> (usize, usize, Vec<String>) {
    let (manifest, rules, duration_ms) = content_data();
    let content = SceneContent {
        manifest: &manifest,
        maps: &Value::Null,
        rules: &rules,
    };
    let id = if ordinary {
        "battle-bonus-count"
    } else {
        "bonus-counter"
    };
    let mut failures = Vec::new();
    let mut frames = 0;
    let mut pulses = 0;
    for (case_index, case) in cases.iter().enumerate() {
        let mut bonus = BonusAnimation::new(n(case, "/before"), n(case, "/delta"));
        let mut rng = ReplayRng::new(42);
        let mut ui = PresentationState {
            screen: Screen::Game,
            ..Default::default()
        };
        ui.runtime.previous_snapshot = host(&bonus, 0, ordinary);
        let mut previous_clock = 0u32;
        let mut expected_buffer: Option<(u64, u64)> = None;
        for frame in case["frames"].as_array().unwrap() {
            let index = frame["index"].as_u64().unwrap();
            let now = frame["time"].as_u64().unwrap() as u32;
            let skip = case["skipAt"]
                .as_u64()
                .is_some_and(|at| u64::from(now) >= at);
            let active = bonus.tick(now, &mut rng, skip);
            assert_eq!(active, frame["active"].as_bool().unwrap());
            let fields = [
                bonus.value,
                bonus.remaining_delta,
                bonus.value_last_tick as i32,
                i32::from(bonus.value_phase),
                bonus.increment,
                bonus.increment_last_tick as i32,
                i32::from(bonus.increment_phase),
                bonus.step_interval as i32,
                i32::from(bonus.digit_count),
            ];
            assert_eq!(
                json!(fields),
                frame["fields"],
                "case {case_index} frame {index}"
            );
            assert_eq!(u64::from(rng.state), frame["rngState"].as_u64().unwrap());
            assert_eq!(rng.draws, frame["rngDraws"].as_u64().unwrap());
            if active && bonus.visible {
                let units: Vec<_> = bonus
                    .value_units
                    .into_iter()
                    .chain(bonus.increment_units)
                    .collect();
                assert_eq!(json!(units), frame["units"]);
            }
            let calls = frame["calls"].as_array().unwrap();
            let pulse = !calls.is_empty();
            if pulse {
                let com: Vec<_> = calls.iter().filter(|call| call["kind"] == "com").collect();
                assert_eq!(
                    com.iter()
                        .map(|call| s(call, "/method"))
                        .collect::<Vec<_>>(),
                    ["SetCurrentPosition", "Stop", "Play"]
                );
                assert_eq!(
                    com.iter()
                        .map(|call| call["args"].clone())
                        .collect::<Vec<_>>(),
                    [json!([0]), json!([]), json!([0, 0, 0])]
                );
            }
            let dt = now.wrapping_sub(previous_clock);
            if let Some((serial, position)) = expected_buffer {
                let advanced = position + u64::from(dt);
                expected_buffer = (advanced < duration_ms).then_some((serial, advanced));
            }
            ui.runtime.frame_number += 1;
            if pulse {
                pulses += 1;
                expected_buffer = Some((ui.runtime.frame_number, 0));
            }
            let snapshot = host(&bonus, now, ordinary);
            update_sounds(&content, &snapshot, &mut ui, dt);
            let actual = ui
                .runtime
                .one_shots
                .iter()
                .find(|sound| sound.id == id)
                .map(|sound| (sound.restart_serial, sound.position_ms.unwrap()));
            if actual != expected_buffer {
                failures.push(format!("{} case {case_index} frame {index} time {now}: expected {expected_buffer:?}, observed {actual:?}, native pulse={pulse}",
                    if ordinary { "ordinary" } else { "minigame" }));
            }
            // Sound events from this submission must survive quiet frames until
            // the real WAV ends, while an actual next pulse rewinds the buffer.
            for sound in ui.runtime.one_shots.iter().filter(|sound| sound.id == id) {
                assert_eq!(sound.resource_id, RESOURCE);
                assert!(!sound.paused);
            }
            ui.runtime.previous_snapshot = snapshot.clone();
            let once = serde_json::to_value(&ui.runtime.one_shots).unwrap();
            update_sounds(&content, &snapshot, &mut ui, 0);
            assert_eq!(
                serde_json::to_value(&ui.runtime.one_shots).unwrap(),
                once,
                "re-observing the same snapshot must not replay a submitted pulse"
            );
            ui = serde_json::from_value(serde_json::to_value(&ui).unwrap()).unwrap();
            update_sounds(&content, &snapshot, &mut ui, 0);
            assert_eq!(
                serde_json::to_value(&ui.runtime.one_shots).unwrap(),
                once,
                "serializing presentation must not replay a submitted pulse"
            );
            previous_clock = now;
            frames += 1;
        }
    }
    (frames, pulses, failures)
}

#[test]
fn ordinary_reward_sound_matches_all_original_rewind_stop_play_submissions() {
    let fixture = evidence();
    let (frames, pulses, failures) = run_cases(fixture["cases"].as_array().unwrap(), true);
    assert_eq!((frames, pulses), (1529, 174));
    assert!(
        failures.is_empty(),
        "{} ordinary reward PCM boundaries disagree; first: {:?}",
        failures.len(),
        &failures[..failures.len().min(8)]
    );
}

#[test]
fn minigame_reward_skip_does_not_invent_a_counting_sound() {
    let fixture = evidence();
    let (frames, pulses, failures) = run_cases(fixture["cases"].as_array().unwrap(), false);
    assert_eq!((frames, pulses), (1529, 174));
    assert!(
        failures.is_empty(),
        "{} minigame reward PCM boundaries disagree; first: {:?}",
        failures.len(),
        &failures[..failures.len().min(8)]
    );
}

#[test]
fn bonus_sound_respects_strict_ten_millisecond_boundary_and_skip() {
    let fixture = evidence();
    let cases = fixture["controlledCases"].as_array().unwrap();
    let mut failures = Vec::new();
    for ordinary in [false, true] {
        let (frames, _, found) = run_cases(cases, ordinary);
        assert_eq!(frames, 34);
        failures.extend(found);
    }
    assert!(
        failures.is_empty(),
        "{} controlled reward PCM boundaries disagree; first: {:?}",
        failures.len(),
        &failures[..failures.len().min(8)]
    );
}
