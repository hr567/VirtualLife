//! Isolated payday presentation regressions, not a natural gameplay-route proof.
//! Native caller 00423780 owns three buffers: levelup L, life_low D and money M.
//! 00423A4B stops L after demotion, so D survives into salary until group Release.
//! 00423AFB explicitly plays the same L again for mastery, without an explicit
//! SetCurrentPosition. Stopped unfinished playback resumes; completed playback
//! starts a new episode at zero under the documented/compatible device contract.
//! This does not claim a measured Win9x DirectSound cursor. Feedback assignments
//! below simulate a device; they do not exercise AudioSink or epoch filtering.
//! New saved state is accessed through serde JSON so this suite compiles against
//! the pre-fix product without referring to types that do not exist there.
use super::*;
use std::path::PathBuf;

const MONEY: &str = "payroll-sound";
const LEVELUP: &str = "payroll-levelup";
const DEMOTION: &str = "payroll-demotion-sound";

struct Content {
    manifest: Value,
    maps: Value,
    rules: Value,
}
impl Content {
    fn load() -> Self {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read = |path: &str| {
            serde_json::from_slice(&virtual_life_integration::read(root.join(path)).unwrap())
                .unwrap()
        };
        Self {
            manifest: read("assets/manifest.json"),
            maps: read("assets/catalog/maps.json"),
            rules: read("assets/catalog/rules.json"),
        }
    }
    fn scene(&self) -> SceneContent<'_> {
        SceneContent {
            manifest: &self.manifest,
            maps: &self.maps,
            rules: &self.rules,
        }
    }
    fn sounds(&self, snapshot: &Value, ui: &PresentationState) -> Vec<SceneSound> {
        compose(&self.scene(), snapshot, ui)
            .sounds
            .into_iter()
            .filter(|sound| {
                [MONEY, LEVELUP, DEMOTION, "mastered-sound"].contains(&sound.id.as_str())
            })
            .collect()
    }
}
fn front(ui: &PresentationState) -> Option<&NativeCue> {
    ui.runtime.sequence.as_ref()?.cues.front()
}
fn phase(ui: &PresentationState) -> Option<u64> {
    let cue = front(ui)?;
    match cue.kind.as_str() {
        "payroll" => cue.data["mode"].as_u64(),
        "mastered" => Some(3),
        _ => None,
    }
}
fn sound<'a>(sounds: &'a [SceneSound], id: &str) -> &'a SceneSound {
    let mut matching = sounds.iter().filter(|sound| sound.id == id);
    let found = matching.next().unwrap_or_else(|| panic!("missing {id}"));
    assert!(matching.next().is_none(), "duplicate logical buffer {id}");
    found
}
fn encoded(ui: &PresentationState) -> Value {
    serde_json::to_value(ui).unwrap()
}
fn group(ui: &PresentationState) -> Value {
    let state = encoded(ui)["runtime"]["payroll_audio"].clone();
    assert!(state.is_object(), "an active payday needs its buffer group");
    state
}
fn replace_encoded(ui: &mut PresentationState, value: Value) {
    let device = ui.runtime.device_audio;
    let disabled = ui.runtime.audio_disabled;
    *ui = serde_json::from_value(value).unwrap();
    ui.runtime.device_audio = device;
    ui.runtime.audio_disabled = disabled;
}
fn feedback(ui: &mut PresentationState, buffer: &str, position: u64, finished: bool) {
    let mut value = encoded(ui);
    let audio = &mut value["runtime"]["payroll_audio"][buffer];
    assert!(audio.is_object(), "{buffer} must have actually started");
    audio["position_ms"] = json!(position);
    audio["finished"] = json!(finished);
    replace_encoded(ui, value);
}
fn snapshot() -> Value {
    json!({"lastSeq":42,"revision":42,"phase":"playing","mapId":"social","tileId":98,
        "mapFacing":2,"player":{"name":"工资音频边界","sex":"female"},
        "stats":{"money":9000,"hp":100,"maxHp":100,"experience":140},
        "life":{"stage":6,"profession":4,"professionLevel":1,"lifeLevel":1,"year":2022},
        "spirits":{"active":-1,"positions":[]},"pending":null,"scene":null})
}
fn event(
    before: &Value,
    after: &Value,
    previous: i32,
    level: i32,
    mastered: bool,
    landed: bool,
) -> Value {
    json!({"type":"payday","career":4,"landed":landed,"beforeContext":before,"afterContext":after,
        "outcome":{"previousLevel":previous,"level":level,"mastered":mastered,
            "salary":900,"spouseSalary":0,"total":900}})
}
fn payday(
    c: &Content,
    previous: i32,
    level: i32,
    mastered: bool,
    device: bool,
) -> (Value, PresentationState) {
    let mut before = snapshot();
    before["life"]["professionLevel"] = json!(previous);
    let mut after = before.clone();
    after["lastSeq"] = json!(43);
    after["revision"] = json!(43);
    after["stats"]["money"] = json!(9900);
    after["life"]["professionLevel"] = json!(level);
    let effect = event(&before, &after, previous, level, mastered, false);
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    ui.runtime.device_audio = device;
    accept_response(&c.scene(), &before, &after, &[effect], &mut ui);
    if !front(&ui).unwrap().started {
        update_presentation(&c.scene(), &after, &mut ui, 0);
    }
    assert!(valid_sequence(&ui));
    (after, ui)
}
fn step(c: &Content, snapshot: &Value, ui: &mut PresentationState) {
    let cue = front(ui).expect("step requires an active cue");
    let delay = cue.data["steps"][cue.frame as usize]["delayMs"]
        .as_u64()
        .unwrap();
    let dt = delay.saturating_sub(cue.data["stepMs"].as_u64().unwrap_or(0));
    update_presentation(&c.scene(), snapshot, ui, u32::try_from(dt).unwrap());
}
fn to_phase(c: &Content, snapshot: &Value, ui: &mut PresentationState, wanted: u64) {
    for _ in 0..4096 {
        if phase(ui) == Some(wanted) {
            return;
        }
        assert!(front(ui).is_some(), "phase {wanted} was not reached");
        step(c, snapshot, ui);
    }
    panic!("phase {wanted} exceeded the bounded visual sequence");
}
fn finish_cue(c: &Content, snapshot: &Value, ui: &mut PresentationState) {
    let serial = front(ui).unwrap().serial;
    for _ in 0..4096 {
        if front(ui).is_none_or(|cue| cue.serial != serial) {
            return;
        }
        step(c, snapshot, ui);
    }
    panic!("visual cue did not finish independently of PCM");
}
fn finish(c: &Content, snapshot: &Value, ui: &mut PresentationState) {
    for _ in 0..4096 {
        if front(ui).is_none() {
            return;
        }
        step(c, snapshot, ui);
    }
    panic!("payday did not release within its bounded visual steps");
}
fn restored(ui: &PresentationState, device: bool) -> PresentationState {
    let value = encoded(ui);
    assert!(value["runtime"].get("device_audio").is_none());
    assert!(value["runtime"].get("audio_disabled").is_none());
    let mut result: PresentationState = serde_json::from_value(value).unwrap();
    assert!(!result.runtime.device_audio && !result.runtime.audio_disabled);
    assert!(valid_sequence(&result));
    result.runtime.device_audio = device;
    result
}
fn initial(c: &Content, wanted: u64, device: bool) -> (Value, PresentationState) {
    let (snapshot, mut ui) = match wanted {
        0 => payday(c, 1, 1, false, device),
        1 => payday(c, 1, 2, false, device),
        2 => payday(c, 2, 1, false, device),
        3 => payday(c, 4, 5, true, device),
        _ => panic!("invalid test phase"),
    };
    to_phase(c, &snapshot, &mut ui, wanted);
    (snapshot, ui)
}
fn active_identity(phase: u64) -> (&'static str, &'static str, &'static str) {
    match phase {
        0 => (MONEY, "install/wav/money.wav", "money"),
        1 | 3 => (LEVELUP, "install/wav/levelup.wav", "levelup"),
        2 => (DEMOTION, "install/wav/life_low.wav", "demotion"),
        _ => panic!("invalid phase"),
    }
}

#[test]
fn payroll_audio_initial_play_precedes_each_visual_and_belongs_to_one_payday_group() {
    let c = Content::load();
    for wanted in 0..=3 {
        let (snapshot, ui) = initial(&c, wanted, true);
        let (id, resource, _) = active_identity(wanted);
        let sounds = c.sounds(&snapshot, &ui);
        let voice = sound(&sounds, id);
        assert_eq!(voice.resource_id, resource);
        assert_eq!(voice.position_ms, Some(0));
        assert!(voice.preserve_cursor && !voice.looped && !voice.paused);
        assert!(!sounds.iter().any(|voice| voice.id == "mastered-sound"));
        let state = group(&ui);
        assert_eq!(state["phase"], wanted);
        assert_eq!(state["cue_serial"], front(&ui).unwrap().serial);
        assert_eq!(
            state["owner_serial"],
            front(&ui).unwrap().data["payrollOwner"]
        );
    }
}

#[test]
fn payroll_audio_missing_or_suspended_device_never_spends_visual_elapsed_time() {
    let c = Content::load();
    for wanted in 0..=3 {
        let (snapshot, mut ui) = initial(&c, wanted, true);
        let (id, _, buffer) = active_identity(wanted);
        for position in [0, 73] {
            if position != 0 {
                feedback(&mut ui, buffer, position, false);
            }
            for dt in [0, 50, 5000] {
                let previous = front(&ui).unwrap().frame;
                update_presentation(&c.scene(), &snapshot, &mut ui, dt);
                assert!(
                    front(&ui).unwrap().frame <= previous + 1,
                    "no visual catch-up"
                );
                let sounds = c.sounds(&snapshot, &ui);
                assert_eq!(sound(&sounds, id).position_ms, Some(position));
                assert!(sound(&sounds, id).preserve_cursor);
                assert_eq!(group(&ui)[buffer]["position_ms"], position);
                assert_eq!(group(&ui)[buffer]["finished"], false);
            }
        }
    }
}

#[test]
fn payroll_audio_demotion_overlaps_salary_with_two_cursors_until_group_release() {
    let c = Content::load();
    let (snapshot, mut ui) = payday(&c, 2, 1, false, true);
    feedback(&mut ui, "demotion", 73, false);
    let serial = sound(&c.sounds(&snapshot, &ui), DEMOTION).restart_serial;
    to_phase(&c, &snapshot, &mut ui, 0);
    let sounds = c.sounds(&snapshot, &ui);
    assert_eq!(sounds.len(), 2, "native D has no caller Stop before salary");
    assert_eq!(sound(&sounds, DEMOTION).restart_serial, serial);
    assert_eq!(sound(&sounds, DEMOTION).position_ms, Some(73));
    assert!(!sound(&sounds, DEMOTION).paused);
    assert_eq!(sound(&sounds, MONEY).position_ms, Some(0));
    feedback(&mut ui, "money", 179, false);
    update_presentation(&c.scene(), &snapshot, &mut ui, 5000);
    let sounds = c.sounds(&snapshot, &ui);
    assert_eq!(sound(&sounds, DEMOTION).position_ms, Some(73));
    assert_eq!(sound(&sounds, MONEY).position_ms, Some(179));
    finish(&c, &snapshot, &mut ui);
    assert!(c.sounds(&snapshot, &ui).is_empty());
    assert!(encoded(&ui)["runtime"]["payroll_audio"].is_null());
}

#[test]
fn payroll_audio_promotion_stop_retains_unfinished_levelup_then_mastery_resumes_it() {
    let c = Content::load();
    let (snapshot, mut ui) = payday(&c, 4, 5, true, true);
    feedback(&mut ui, "levelup", 73, false);
    let serial = sound(&c.sounds(&snapshot, &ui), LEVELUP).restart_serial;
    let owner = group(&ui)["owner_serial"].clone();
    to_phase(&c, &snapshot, &mut ui, 0);
    let sounds = c.sounds(&snapshot, &ui);
    assert!(
        sound(&sounds, LEVELUP).paused,
        "Stop retains this native buffer"
    );
    assert_eq!(sound(&sounds, LEVELUP).position_ms, Some(73));
    assert_eq!(sound(&sounds, LEVELUP).restart_serial, serial);
    assert_eq!(sound(&sounds, MONEY).position_ms, Some(0));
    update_presentation(&c.scene(), &snapshot, &mut ui, 1000);
    assert_eq!(group(&ui)["levelup"]["position_ms"], 73);
    to_phase(&c, &snapshot, &mut ui, 3);
    let sounds = c.sounds(&snapshot, &ui);
    assert_eq!(sounds.len(), 1);
    assert!(!sound(&sounds, LEVELUP).paused);
    assert_eq!(sound(&sounds, LEVELUP).position_ms, Some(73));
    assert_eq!(sound(&sounds, LEVELUP).restart_serial, serial);
    assert_eq!(group(&ui)["owner_serial"], owner);
}

#[test]
fn payroll_audio_only_explicit_mastery_play_restarts_a_naturally_completed_levelup() {
    let c = Content::load();
    let (snapshot, mut ui) = payday(&c, 4, 5, true, true);
    let serial = sound(&c.sounds(&snapshot, &ui), LEVELUP).restart_serial;
    // Coarse feedback may report empty with a cursor below the exact duration.
    feedback(&mut ui, "levelup", 1000, true);
    assert!(
        !c.sounds(&snapshot, &ui)
            .iter()
            .any(|voice| voice.id == LEVELUP)
    );
    to_phase(&c, &snapshot, &mut ui, 0);
    assert!(
        !c.sounds(&snapshot, &ui)
            .iter()
            .any(|voice| voice.id == LEVELUP && !voice.paused)
    );
    to_phase(&c, &snapshot, &mut ui, 3);
    let sounds = c.sounds(&snapshot, &ui);
    let voice = sound(&sounds, LEVELUP);
    assert_eq!(voice.position_ms, Some(0));
    assert_ne!(
        voice.restart_serial, serial,
        "explicit Play is a new completed-buffer episode"
    );
    assert_eq!(group(&ui)["levelup"]["finished"], false);
    feedback(&mut ui, "levelup", 999, true);
    let mut ui = restored(&ui, true);
    for dt in [0, 5000] {
        update_presentation(&c.scene(), &snapshot, &mut ui, dt);
        assert!(
            c.sounds(&snapshot, &ui).is_empty(),
            "later mastery frames do not call Play again"
        );
    }
}

#[test]
fn payroll_audio_natural_completion_is_independent_for_overlapping_buffers() {
    let c = Content::load();
    for completed in ["demotion", "money"] {
        let (snapshot, mut ui) = payday(&c, 2, 1, false, true);
        to_phase(&c, &snapshot, &mut ui, 0);
        feedback(&mut ui, "demotion", 73, completed == "demotion");
        feedback(&mut ui, "money", 179, completed == "money");
        let mut ui = restored(&ui, true);
        let survivor = if completed == "demotion" {
            MONEY
        } else {
            DEMOTION
        };
        for dt in [None, Some(0), Some(5000)] {
            if let Some(dt) = dt {
                update_presentation(&c.scene(), &snapshot, &mut ui, dt);
            }
            let sounds = c.sounds(&snapshot, &ui);
            assert_eq!(sounds.len(), 1);
            assert_eq!(sounds[0].id, survivor);
            assert_eq!(group(&ui)[completed]["finished"], true);
        }
    }
}

#[test]
fn payroll_audio_saved_group_is_exact_on_first_draw_and_does_not_mutate_during_compose() {
    let c = Content::load();
    for (previous, level, mastered, target) in [
        (1, 2, false, 1),
        (4, 5, true, 0),
        (2, 1, false, 0),
        (4, 5, true, 3),
    ] {
        let (snapshot, mut ui) = payday(&c, previous, level, mastered, true);
        to_phase(&c, &snapshot, &mut ui, target);
        for (buffer, position) in [("levelup", 73), ("demotion", 101), ("money", 179)] {
            if group(&ui)[buffer].is_object() {
                feedback(&mut ui, buffer, position, false);
            }
        }
        let expected = serde_json::to_value(c.sounds(&snapshot, &ui)).unwrap();
        let mut ui = restored(&ui, true);
        let saved = encoded(&ui);
        for _ in 0..2 {
            assert_eq!(
                serde_json::to_value(c.sounds(&snapshot, &ui)).unwrap(),
                expected
            );
            assert_eq!(encoded(&ui), saved, "compose cannot invent device feedback");
        }
        update_presentation(&c.scene(), &snapshot, &mut ui, 13);
        assert_eq!(
            serde_json::to_value(c.sounds(&snapshot, &ui)).unwrap(),
            expected
        );
    }
}

#[test]
fn payroll_audio_legacy_current_cue_offset_is_used_once_before_the_incoming_delta() {
    let c = Content::load();
    for wanted in 0..=3 {
        let (snapshot, mut ui) = initial(&c, wanted, true);
        update_presentation(&c.scene(), &snapshot, &mut ui, 137);
        let offset = front(&ui).unwrap().elapsed_ms;
        assert_eq!(offset, 137);
        let mut value = encoded(&ui);
        value["runtime"]
            .as_object_mut()
            .unwrap()
            .remove("payroll_audio");
        for cue in value["runtime"]["sequence"]["cues"].as_array_mut().unwrap() {
            cue["data"].as_object_mut().unwrap().remove("payrollOwner");
        }
        replace_encoded(&mut ui, value);
        assert!(valid_sequence(&ui), "historical queues remain readable");
        let (id, _, buffer) = active_identity(wanted);
        assert_eq!(
            sound(&c.sounds(&snapshot, &ui), id).position_ms,
            Some(offset)
        );
        update_presentation(&c.scene(), &snapshot, &mut ui, 317);
        assert_eq!(front(&ui).unwrap().elapsed_ms, offset + 317);
        assert_eq!(group(&ui)[buffer]["position_ms"], offset);
        assert_eq!(
            sound(&c.sounds(&snapshot, &ui), id).position_ms,
            Some(offset)
        );
        if wanted == 0 {
            assert!(
                !c.sounds(&snapshot, &ui)
                    .iter()
                    .any(|voice| [LEVELUP, DEMOTION].contains(&voice.id.as_str())),
                "legacy salary does not invent lost pre-salary device history"
            );
        }
    }
}

#[test]
fn payroll_audio_model_and_disabled_paths_ignore_device_cursor_and_completion() {
    let c = Content::load();
    for disabled in [false, true] {
        for wanted in 0..=3 {
            let (snapshot, mut ui) = initial(&c, wanted, true);
            let (_, _, buffer) = active_identity(wanted);
            let mut value = encoded(&ui);
            let audio = &mut value["runtime"]["payroll_audio"][buffer];
            assert!(audio.is_object());
            audio["position_ms"] = json!(999);
            audio["finished"] = json!(true);
            audio["model_position_ms"] = json!(41);
            replace_encoded(&mut ui, value);
            ui.runtime.device_audio = false;
            ui.runtime.audio_disabled = disabled;
            let (id, _, _) = active_identity(wanted);
            assert_eq!(sound(&c.sounds(&snapshot, &ui), id).position_ms, Some(41));
            update_presentation(&c.scene(), &snapshot, &mut ui, 23);
            assert_eq!(sound(&c.sounds(&snapshot, &ui), id).position_ms, Some(64));
            assert_eq!(group(&ui)[buffer]["model_position_ms"], 64);
            assert_eq!(
                group(&ui)[buffer]["position_ms"],
                999,
                "model advance is not device feedback"
            );
        }
    }
}

#[test]
fn payroll_audio_model_stop_does_not_advance_levelup_during_salary() {
    let c = Content::load();
    let (snapshot, mut ui) = payday(&c, 4, 5, true, true);
    feedback(&mut ui, "levelup", 73, false);
    to_phase(&c, &snapshot, &mut ui, 0);
    let mut value = encoded(&ui);
    value["runtime"]["payroll_audio"]["levelup"]["model_position_ms"] = json!(41);
    value["runtime"]["payroll_audio"]["money"]["model_position_ms"] = json!(47);
    replace_encoded(&mut ui, value);
    ui.runtime.device_audio = false;
    update_presentation(&c.scene(), &snapshot, &mut ui, 23);
    assert_eq!(group(&ui)["levelup"]["model_position_ms"], 41);
    assert_eq!(group(&ui)["money"]["model_position_ms"], 70);
    let sounds = c.sounds(&snapshot, &ui);
    assert!(sound(&sounds, LEVELUP).paused);
    assert_eq!(sound(&sounds, LEVELUP).position_ms, Some(41));
    assert_eq!(sound(&sounds, MONEY).position_ms, Some(70));
}

#[test]
fn payroll_audio_visual_sequence_releases_in_all_device_modes_without_pcm_waits() {
    let c = Content::load();
    for (previous, level, mastered, expected) in [
        (1, 1, false, vec![0]),
        (1, 2, false, vec![1, 0]),
        (2, 1, false, vec![2, 0]),
        (4, 5, true, vec![1, 0, 3]),
    ] {
        let mut reference = None;
        for mode in ["pending", "finished", "model", "disabled"] {
            let (snapshot, mut ui) = payday(
                &c,
                previous,
                level,
                mastered,
                mode == "pending" || mode == "finished",
            );
            ui.runtime.audio_disabled = mode == "disabled";
            let mut trace = Vec::new();
            let mut visited = Vec::new();
            for _ in 0..4096 {
                let Some(cue) = front(&ui) else { break };
                let current = phase(&ui).unwrap();
                trace.push((current, cue.frame));
                if visited.last() != Some(&current) {
                    visited.push(current);
                }
                if mode == "finished" {
                    for buffer in ["levelup", "demotion", "money"] {
                        if group(&ui)[buffer].is_object() {
                            feedback(&mut ui, buffer, 73, true);
                        }
                    }
                }
                let frame = compose(&c.scene(), &snapshot, &ui);
                assert!(
                    frame.controls.is_empty(),
                    "payday has no invented audio wait control"
                );
                assert!(
                    !frame
                        .sounds
                        .iter()
                        .find(|voice| voice.id == "map-music")
                        .unwrap()
                        .paused
                );
                step(&c, &snapshot, &mut ui);
            }
            assert!(
                front(&ui).is_none(),
                "{mode}: bounded original visuals must release"
            );
            assert_eq!(visited, expected);
            assert!(c.sounds(&snapshot, &ui).is_empty());
            assert!(encoded(&ui)["runtime"]["payroll_audio"].is_null());
            if let Some(reference) = &reference {
                assert_eq!(&trace, reference, "audio cannot change visual iterations");
            } else {
                reference = Some(trace);
            }
        }
    }
}

#[test]
fn payroll_audio_multiple_paydays_and_later_responses_have_independent_owners() {
    let c = Content::load();
    let before = snapshot();
    let mut middle = before.clone();
    middle["stats"]["money"] = json!(9900);
    let mut after = middle.clone();
    after["stats"]["money"] = json!(10800);
    after["lastSeq"] = json!(43);
    after["revision"] = json!(43);
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    ui.runtime.device_audio = true;
    accept_response(
        &c.scene(),
        &before,
        &after,
        &[
            event(&before, &middle, 1, 1, false, false),
            event(&middle, &after, 1, 1, false, false),
        ],
        &mut ui,
    );
    update_presentation(&c.scene(), &after, &mut ui, 0);
    feedback(&mut ui, "money", 179, true);
    let first_owner = group(&ui)["owner_serial"].clone();
    finish_cue(&c, &after, &mut ui);
    let second_owner = group(&ui)["owner_serial"].clone();
    assert_ne!(first_owner, second_owner);
    assert_eq!(sound(&c.sounds(&after, &ui), MONEY).position_ms, Some(0));
    assert_eq!(group(&ui)["money"]["finished"], false);
    finish(&c, &after, &mut ui);
    let mut next = after.clone();
    next["lastSeq"] = json!(44);
    next["revision"] = json!(44);
    next["stats"]["money"] = json!(11700);
    accept_response(
        &c.scene(),
        &after,
        &next,
        &[event(&after, &next, 1, 1, false, false)],
        &mut ui,
    );
    update_presentation(&c.scene(), &next, &mut ui, 0);
    assert_ne!(group(&ui)["owner_serial"], first_owner);
    assert_ne!(group(&ui)["owner_serial"], second_owner);
    assert_eq!(sound(&c.sounds(&next, &ui), MONEY).position_ms, Some(0));
}

#[test]
fn payroll_audio_saved_owner_validation_rejects_wrong_phase_identity_and_out_of_range_cursors() {
    let c = Content::load();
    let (_, ui) = payday(&c, 4, 5, true, true);
    let state = group(&ui);
    for (field, invalid) in [
        (
            "owner_serial",
            json!(state["owner_serial"].as_u64().unwrap() + 1),
        ),
        (
            "cue_serial",
            json!(state["cue_serial"].as_u64().unwrap() + 1),
        ),
        ("phase", json!(4)),
    ] {
        let mut value = encoded(&ui);
        value["runtime"]["payroll_audio"][field] = invalid;
        let restored: PresentationState = serde_json::from_value(value).unwrap();
        assert!(
            !valid_sequence(&restored),
            "saved {field} cannot claim another owner/phase"
        );
    }
    for field in ["position_ms", "model_position_ms"] {
        let mut value = encoded(&ui);
        value["runtime"]["payroll_audio"]["levelup"][field] = json!(604_800_001u64);
        let restored: PresentationState = serde_json::from_value(value).unwrap();
        assert!(!valid_sequence(&restored), "out-of-range {field}");
    }
    let mut value = encoded(&ui);
    value["runtime"]["device_audio"] = json!(true);
    value["runtime"]["audio_disabled"] = json!(true);
    let restored: PresentationState = serde_json::from_value(value).unwrap();
    assert!(!restored.runtime.device_audio && !restored.runtime.audio_disabled);
}

#[test]
fn payroll_audio_saved_cue_owners_are_validated_before_a_buffer_group_exists() {
    let c = Content::load();
    let (_, ui) = payday(&c, 1, 1, false, true);
    for owner in [
        json!(front(&ui).unwrap().serial + 1),
        json!("invalid-owner"),
    ] {
        let mut value = encoded(&ui);
        value["runtime"]
            .as_object_mut()
            .unwrap()
            .remove("payroll_audio");
        value["runtime"]["sequence"]["cues"][0]["data"]["payrollOwner"] = owner;
        let restored: PresentationState = serde_json::from_value(value).unwrap();
        assert!(
            !valid_sequence(&restored),
            "restore must reject an owner that cannot initialize a valid group"
        );
    }
    let (_, mut ui) = payday(&c, 1, 1, false, true);
    let mut invalid_successor = front(&ui).unwrap().clone();
    invalid_successor.serial += 1;
    invalid_successor.data["mode"] = json!(1);
    invalid_successor.started = false;
    ui.runtime
        .sequence
        .as_mut()
        .unwrap()
        .cues
        .push_back(invalid_successor);
    assert!(
        !valid_sequence(&ui),
        "salary cannot re-enter promotion using the same existing group"
    );
    let mut value = encoded(&ui);
    value["runtime"]
        .as_object_mut()
        .unwrap()
        .remove("payroll_audio");
    value["runtime"]["sequence"]["cues"][0]["data"]
        .as_object_mut()
        .unwrap()
        .remove("payrollOwner");
    let restored: PresentationState = serde_json::from_value(value).unwrap();
    assert!(
        !valid_sequence(&restored),
        "a future explicit group cannot alias the owner a legacy cue acquires on resume"
    );
}

#[test]
fn payroll_audio_promotion_last_submit_is_map_then_caller_wait_before_stop() {
    let c = Content::load();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let original: Value = serde_json::from_slice(
        &virtual_life_integration::read(root.join("tests/fixtures/original-payroll-audio.json"))
            .unwrap(),
    )
    .unwrap();
    let case = original["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["case"]["name"] == "promotion-career0-rank1-to2")
        .unwrap();
    let original_last = &case["visualTerminalFrames"][0];
    assert_eq!(original_last["at"], 2815);
    assert_eq!(
        original_last["layers"],
        json!([{"kind":"map","resource":"controlled-map"}])
    );
    let caller_stop = case["calls"]
        .as_array()
        .unwrap()
        .iter()
        .find(|call| {
            call["kind"] == "wrapperEntry"
                && call["method"] == "Stop"
                && call["parentWrapper"].is_null()
                && call["resource"] == "install/wav/levelup.wav"
        })
        .unwrap();
    assert_eq!(caller_stop["at"], 3815);
    let (snapshot, mut ui) = payday(&c, 1, 2, false, true);
    for _ in 0..4096 {
        let cue = front(&ui).unwrap();
        if cue.frame as usize + 1 == cue.data["steps"].as_array().unwrap().len() {
            break;
        }
        step(&c, &snapshot, &mut ui);
    }
    let cue = front(&ui).unwrap();
    assert_eq!(phase(&ui), Some(1));
    assert_eq!(
        cue.data["steps"][cue.frame as usize],
        json!({"kind":"map","delayMs":1000})
    );
    let frame = compose(&c.scene(), &snapshot, &ui);
    assert!(
        !frame
            .sprites
            .iter()
            .any(|sprite| sprite.id.starts_with("payroll-"))
    );
    assert!(!sound(&c.sounds(&snapshot, &ui), LEVELUP).paused);
    update_presentation(&c.scene(), &snapshot, &mut ui, 999);
    assert_eq!(phase(&ui), Some(1));
    assert!(!sound(&c.sounds(&snapshot, &ui), LEVELUP).paused);
    update_presentation(&c.scene(), &snapshot, &mut ui, 1);
    assert_eq!(phase(&ui), Some(0));
    assert!(sound(&c.sounds(&snapshot, &ui), LEVELUP).paused);
}
