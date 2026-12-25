//! Firebee's fixed native sound buffers, observed through the outer app frame.
//! Initial states are controlled original-fixture cases, not public game routes.
//! The x86 probe establishes fixed-buffer Stop/Play without seek and release at
//! module exit; these tests do not claim physical PCM or historical GUI parity.
use super::*;
use std::{collections::BTreeMap, path::PathBuf, sync::OnceLock};
use virtual_life_core::{
    firebee::{FirebeeGame, FirebeePhase, FirebeeTrack},
    rng::ReplayRng,
};

const SHOT: &str = "install/sound/gb/gbsg04.wav";
const VICTORY: &str = "install/sound/gb/gbsg05.wav";
const HIT: &str = "install/sound/gb/gbsg06.wav";

fn evidence() -> &'static Value {
    static EVIDENCE: OnceLock<Value> = OnceLock::new();
    EVIDENCE.get_or_init(|| {
        serde_json::from_str(include_str!("../../../../fixtures/original-firebee.json")).unwrap()
    })
}

struct Fixture {
    manifest: Value,
    rules: Value,
}

impl Fixture {
    fn original() -> Self {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut manifest: Value = serde_json::from_slice(
            &virtual_life_integration::read(root.join("assets/manifest.json")).unwrap(),
        )
        .unwrap();
        let mut durations = serde_json::Map::new();
        for (resource, expected_hash, expected_ms) in [
            (
                SHOT,
                "afac02ada5b22cbfcc32a68318898aad3db3bd4f9e6d4d3a088043c6d6ab8446",
                1655,
            ),
            (
                VICTORY,
                "64e31fb8eb81f9ec43845ceddd60bff16a202247e886591ccc554ed48d80bf0f",
                1537,
            ),
            (
                HIT,
                "1ac2f56dcb62ef57fe15b4f16cbc6c00f3f2d2a1c9e6824eff99ce59703788eb",
                1910,
            ),
        ] {
            assert_eq!(manifest["resources"][resource]["sha256"], expected_hash);
            let object = manifest["objects"]
                .as_array()
                .unwrap()
                .iter()
                .find(|object| object["sha256"] == expected_hash)
                .unwrap();
            let bytes = virtual_life_integration::read(root.join(object["path"].as_str().unwrap()))
                .unwrap();
            let duration = crate::audio::WaveInfo::parse(&bytes).unwrap().duration();
            let ms = duration.as_millis() as u64
                + u64::from(!duration.subsec_nanos().is_multiple_of(1_000_000));
            assert_eq!(ms, expected_ms);
            durations.insert(resource.into(), json!(ms));
        }
        manifest["_audioDurations"] = Value::Object(durations);
        Self {
            manifest,
            rules: serde_json::from_str(include_str!(
                "../../../../../framework/data/catalog/rules.json"
            ))
            .unwrap(),
        }
    }

    fn content(&self) -> SceneContent<'_> {
        SceneContent {
            manifest: &self.manifest,
            maps: &Value::Null,
            rules: &self.rules,
        }
    }

    fn duration(&self, resource: &str) -> u32 {
        self.manifest["_audioDurations"][resource].as_u64().unwrap() as u32
    }
}

struct Run {
    game: FirebeeGame,
    rng: ReplayRng,
    ui: PresentationState,
    snapshot: Value,
    revision: u64,
}

impl Run {
    fn original(case_index: usize, device: bool) -> Self {
        let case = &evidence()["cases"][case_index];
        let mut state = serde_json::to_value(FirebeeGame::new(1000)).unwrap();
        // Copy only the old recorder's explicitly controlled initial fields.
        for (key, value) in case["initial"].as_object().unwrap() {
            assert!(
                state.get(key).is_some(),
                "unknown native initial field {key}"
            );
            state[key] = value.clone();
        }
        let mut game: FirebeeGame = serde_json::from_value(state).unwrap();
        assert!(game.start());
        let mut run = Self {
            game,
            rng: ReplayRng::new(case["seed"].as_u64().unwrap()),
            ui: PresentationState {
                screen: Screen::Game,
                ..Default::default()
            },
            snapshot: Value::Null,
            revision: 0,
        };
        run.ui.runtime.device_audio = device;
        run.refresh_snapshot();
        run.ui.runtime.previous_snapshot = run.snapshot.clone();
        run
    }

    fn refresh_snapshot(&mut self) {
        // resume_firebee removes the activity only after its real bonus reaches
        // Finished. The counter identifies actual submissions, not composition.
        let pending = if self.game.phase == FirebeePhase::Finished {
            Value::Null
        } else {
            json!({"kind":"minigame","game":"firebee","state":self.game})
        };
        self.snapshot = json!({"revision":self.revision,"lastSeq":self.revision,"pending":pending});
    }

    fn present(&mut self, c: &SceneContent<'_>, elapsed: u32) -> SceneFrame {
        super::super::update_presentation(c, &self.snapshot, &mut self.ui, elapsed);
        super::super::compose(c, &self.snapshot, &self.ui)
    }

    fn tick(
        &mut self,
        c: &SceneContent<'_>,
        elapsed: u32,
        left: bool,
        right: bool,
        fire: bool,
    ) -> SceneFrame {
        self.game.input(left, right, fire);
        self.game.tick(elapsed, &mut self.rng);
        self.revision += 1;
        self.refresh_snapshot();
        self.present(c, elapsed)
    }

    fn original_frame(
        &mut self,
        c: &SceneContent<'_>,
        case_index: usize,
        frame_index: usize,
    ) -> SceneFrame {
        let frame = &evidence()["cases"][case_index]["frames"][frame_index];
        let flag = |name: &str| {
            frame[name]
                .as_bool()
                .unwrap_or(frame[name].as_i64() == Some(1))
        };
        let elapsed = frame["time"].as_u64().unwrap() as u32 - self.game.clock_ms;
        let result = self.tick(c, elapsed, flag("left"), flag("right"), flag("fire"));
        self.assert_original_frame(case_index, frame_index);
        result
    }

    fn assert_original_frame(&self, case_index: usize, frame_index: usize) {
        fn track(t: &FirebeeTrack) -> Value {
            json!([t.x, t.y, t.frame, t.last_tick, u8::from(t.first)])
        }
        let mut actual = serde_json::to_value(&self.game).unwrap();
        actual["failed"] = json!(u8::from(self.game.failed));
        actual["finished"] = json!(u8::from(self.game.finished));
        actual["enemies"] = json!(self.game.enemies.iter().map(track).collect::<Vec<_>>());
        actual["explosions"] = json!(self.game.explosions.iter().map(track).collect::<Vec<_>>());
        actual["death"] = track(&self.game.death);
        actual["drawnEnemies"] = json!(
            self.game
                .drawn_enemies
                .iter()
                .map(|v| json!([v.row, v.x, v.y, v.frame]))
                .collect::<Vec<_>>()
        );
        actual["drawnExplosions"] = json!(
            self.game
                .drawn_explosions
                .iter()
                .map(track)
                .collect::<Vec<_>>()
        );
        actual["rngState"] = json!(self.rng.state);
        actual["rngDraws"] = json!(self.rng.draws);
        let expected = &evidence()["cases"][case_index]["frames"][frame_index]["after"];
        assert_eq!(evidence()["fields"].as_array().unwrap().len(), 23);
        for (index, field) in evidence()["fields"].as_array().unwrap().iter().enumerate() {
            let key = field.as_str().unwrap();
            assert_eq!(
                actual[key], expected[index],
                "case {case_index} frame {frame_index}: {key}"
            );
        }
    }
}

type Identity = (String, u64);

fn effects<'a>(frame: &'a SceneFrame, resource: &str) -> Vec<&'a SceneSound> {
    frame
        .sounds
        .iter()
        .filter(|sound| sound.resource_id == resource)
        .collect()
}

fn check_effect(
    failures: &mut Vec<String>,
    frame: &SceneFrame,
    resource: &str,
    identity: &mut Option<Identity>,
    position: u64,
    label: &str,
) {
    let found = effects(frame, resource);
    if found.len() != 1 {
        failures.push(format!(
            "{label}: {resource} expected one fixed buffer, found {}",
            found.len()
        ));
        return;
    }
    let sound = found[0];
    let expected = identity.get_or_insert_with(|| (sound.id.clone(), sound.restart_serial));
    if (&sound.id, sound.restart_serial) != (&expected.0, expected.1)
        || sound.position_ms != Some(position)
        || !sound.preserve_cursor
        || sound.looped
        || sound.paused
    {
        failures.push(format!("{label}: {resource} expected identity={expected:?}, cursor={position}, active preserved one-shot; observed {sound:?}"));
    }
}

fn finish(failures: Vec<String>) {
    assert!(
        failures.is_empty(),
        "{} Firebee audio disagreements; first: {:?}",
        failures.len(),
        &failures[..failures.len().min(12)]
    );
}

#[test]
fn original_four_frames_keep_one_cursor_across_empty_and_repeated_play_submissions() {
    let fixture = Fixture::original();
    let c = fixture.content();
    let mut run = Run::original(0, false);
    let mut identity = None;
    let mut failures = Vec::new();
    for (index, (time, sounds)) in [(16, vec![4]), (32, vec![]), (48, vec![4]), (64, vec![])]
        .into_iter()
        .enumerate()
    {
        let frame = run.original_frame(&c, 0, index);
        assert_eq!((run.game.clock_ms, run.game.sounds.clone()), (time, sounds));
        check_effect(
            &mut failures,
            &frame,
            SHOT,
            &mut identity,
            u64::from(time - 16),
            &format!("case 0 frame {index}"),
        );
    }
    finish(failures);
}

#[test]
fn original_event_index_changes_and_duplicate_calls_keep_distinct_fixed_buffers() {
    let fixture = Fixture::original();
    let c = fixture.content();
    let mut run = Run::original(0, false);
    let mut identities = BTreeMap::from([(SHOT, None), (HIT, None)]);
    let mut failures = Vec::new();
    for index in 0..30 {
        let frame = run.original_frame(&c, 0, index);
        let now = u64::from(run.game.clock_ms);
        for (resource, began) in [(SHOT, 16), (HIT, 128)] {
            if now >= began {
                check_effect(
                    &mut failures,
                    &frame,
                    resource,
                    identities.get_mut(resource).unwrap(),
                    now - began,
                    &format!("case 0 frame {index}"),
                );
            } else {
                assert!(effects(&frame, resource).is_empty());
            }
        }
        if index == 16 {
            assert_eq!(run.game.sounds, [4, 6]);
        }
        if index == 27 {
            assert_eq!(run.game.sounds, [6, 6]);
        }
    }
    if let (Some(shot), Some(hit)) = (&identities[SHOT], &identities[HIT])
        && shot.0 == hit.0
    {
        failures.push("gbsg04 and gbsg06 must not share an event-index identity".into());
    }
    finish(failures);
}

#[test]
fn original_victory_sound_survives_real_bonus_until_the_module_exits() {
    let fixture = Fixture::original();
    let c = fixture.content();
    let mut run = Run::original(203, true);
    let mut identity = None;
    let mut failures = Vec::new();
    let frame = run.original_frame(&c, 203, 0);
    assert_eq!(
        (run.game.score, run.game.phase, run.game.sounds.clone()),
        (160, FirebeePhase::Reward, vec![5])
    );
    check_effect(
        &mut failures,
        &frame,
        VICTORY,
        &mut identity,
        0,
        "boss hit enters reward",
    );
    let mut reward_frames = 0;
    for _ in 0..400 {
        run.game.finish_reward_animation();
        let frame = run.tick(&c, 16, false, false, false);
        if run.game.phase == FirebeePhase::Finished {
            assert!(run.game.reward.as_ref().unwrap().finished);
            assert_eq!(run.game.final_money(), Some(2760));
            assert!(run.snapshot["pending"].is_null());
            for resource in [
                VICTORY,
                "install/sound/gb/gbsg01.wav",
                "install/sound/gb/gbsg09.wav",
            ] {
                assert!(
                    effects(&frame, resource).is_empty(),
                    "module exit releases {resource}"
                );
            }
            assert!(
                !run.ui
                    .runtime
                    .one_shots
                    .iter()
                    .any(|sound| sound.resource_id == VICTORY)
            );
            break;
        }
        assert_eq!(run.game.phase, FirebeePhase::Reward);
        assert!(run.game.sounds.is_empty());
        reward_frames += 1;
        check_effect(
            &mut failures,
            &frame,
            VICTORY,
            &mut identity,
            0,
            "device has not reported PCM completion during reward",
        );
        for resource in ["install/sound/gb/gbsg01.wav", "install/sound/gb/gbsg09.wav"] {
            let loops = effects(&frame, resource);
            assert_eq!(loops.len(), 1);
            assert!(loops[0].looped);
        }
    }
    assert_eq!(
        run.game.phase,
        FirebeePhase::Finished,
        "the actual bonus must finish"
    );
    assert!(reward_frames > 100);
    assert!(run.game.clock_ms > fixture.duration(VICTORY));
    finish(failures);
}

#[test]
fn headless_tail_ends_at_the_original_wav_duration_without_a_new_native_call() {
    let fixture = Fixture::original();
    let c = fixture.content();
    let mut run = Run::original(0, false);
    let mut identity = None;
    let mut failures = Vec::new();
    let first = run.original_frame(&c, 0, 0);
    check_effect(&mut failures, &first, SHOT, &mut identity, 0, "first call");
    let quiet = run.original_frame(&c, 0, 1);
    check_effect(
        &mut failures,
        &quiet,
        SHOT,
        &mut identity,
        16,
        "first quiet frame",
    );
    let duration = fixture.duration(SHOT);
    let last = run.tick(&c, duration - 17, false, false, false);
    assert!(run.game.sounds.is_empty());
    check_effect(
        &mut failures,
        &last,
        SHOT,
        &mut identity,
        u64::from(duration - 1),
        "last model millisecond",
    );
    let ended = run.tick(&c, 1, false, false, false);
    assert!(run.game.sounds.is_empty());
    assert!(effects(&ended, SHOT).is_empty());
    assert!(
        !run.ui
            .runtime
            .one_shots
            .iter()
            .any(|sound| sound.resource_id == SHOT)
    );
    finish(failures);
}

#[test]
fn device_tail_waits_for_feedback_while_the_actual_game_clock_advances() {
    let fixture = Fixture::original();
    let c = fixture.content();
    let mut run = Run::original(0, true);
    let mut identity = None;
    let mut failures = Vec::new();
    let first = run.original_frame(&c, 0, 0);
    check_effect(
        &mut failures,
        &first,
        SHOT,
        &mut identity,
        0,
        "first device call",
    );
    let quiet = run.original_frame(&c, 0, 1);
    check_effect(
        &mut failures,
        &quiet,
        SHOT,
        &mut identity,
        0,
        "quiet device frame",
    );
    let elapsed = fixture.duration(SHOT) + 250;
    let later = run.tick(&c, elapsed, false, false, false);
    assert_eq!(run.game.clock_ms, 32 + elapsed);
    assert_eq!(run.game.phase, FirebeePhase::Playing);
    assert!(run.game.sounds.is_empty());
    check_effect(
        &mut failures,
        &later,
        SHOT,
        &mut identity,
        0,
        "no sink feedback after WAV duration",
    );
    finish(failures);
}

#[test]
fn legacy_sound_schema_preserves_saved_cursor_without_duplicate_next_play() {
    let fixture = Fixture::original();
    let c = fixture.content();
    let mut run = Run::original(0, false);
    let first = run.original_frame(&c, 0, 0);
    let original = (*effects(&first, SHOT)[0]).clone();
    run.original_frame(&c, 0, 1);
    // This is a synthetic compatibility sample using the legacy SceneSound
    // field schema, not a historical Firebee save: the old Firebee composer
    // did not populate one_shots. It omits preserve_cursor/device ownership.
    let mut saved = serde_json::to_value(&run.ui).unwrap();
    saved["runtime"]["one_shots"] = json!([{
        "id":original.id,"resource_id":SHOT,"looped":false,"paused":false,
        "position_ms":321,"restart_serial":original.restart_serial
    }]);
    run.ui = serde_json::from_value(saved).unwrap();
    assert!(!run.ui.runtime.device_audio);
    assert!(!run.ui.runtime.one_shots[0].preserve_cursor);
    let mut identity = Some((original.id, original.restart_serial));
    let mut failures = Vec::new();
    let loaded = run.present(&c, 0);
    check_effect(
        &mut failures,
        &loaded,
        SHOT,
        &mut identity,
        321,
        "restored old queue",
    );
    let repeated = run.original_frame(&c, 0, 2);
    check_effect(
        &mut failures,
        &repeated,
        SHOT,
        &mut identity,
        337,
        "real next Play after restore",
    );
    let before = serde_json::to_value(&run.ui).unwrap();
    for _ in 0..2 {
        let frame = super::super::compose(&c, &run.snapshot, &run.ui);
        check_effect(
            &mut failures,
            &frame,
            SHOT,
            &mut identity,
            337,
            "repeat compose",
        );
    }
    assert_eq!(
        serde_json::to_value(&run.ui).unwrap(),
        before,
        "compose is read-only"
    );
    let observed_again = run.present(&c, 0);
    check_effect(
        &mut failures,
        &observed_again,
        SHOT,
        &mut identity,
        337,
        "same submission observed again",
    );
    finish(failures);
}

#[test]
fn fresh_zero_millisecond_fire_restarts_only_after_the_previous_buffer_ended() {
    let fixture = Fixture::original();
    let c = fixture.content();
    let mut run = Run::original(0, false);
    let first = run.tick(&c, 16, true, false, true);
    run.assert_original_frame(0, 0);
    let original = (*effects(&first, SHOT)[0]).clone();
    let quiet = run.tick(&c, 0, true, false, false);
    run.assert_original_frame(0, 1);
    // The four same-time x86 control submissions also match these 23 old
    // fixture fields exactly: no timer boundary is crossed before 71 ms.
    assert!(run.game.sounds.is_empty());
    let mut identity = Some((original.id.clone(), original.restart_serial));
    let mut failures = Vec::new();
    check_effect(
        &mut failures,
        &quiet,
        SHOT,
        &mut identity,
        0,
        "same-time quiet call",
    );
    let ended = run.present(&c, fixture.duration(SHOT));
    assert!(effects(&ended, SHOT).is_empty());
    let still_ended = run.present(&c, 0);
    assert!(
        effects(&still_ended, SHOT).is_empty(),
        "unchanged submission cannot replay an exhausted cue"
    );
    let fresh = run.tick(&c, 0, true, false, true);
    run.assert_original_frame(0, 2);
    assert_eq!(run.game.clock_ms, 16);
    assert_eq!(run.game.sounds, [4]);
    let sounds = effects(&fresh, SHOT);
    if sounds.len() == 1 {
        if sounds[0].id != original.id || sounds[0].restart_serial == original.restart_serial {
            failures.push("fresh zero-ms Play needs the same fixed identity and a new playback serial after exhaustion".into());
        }
        identity = Some((sounds[0].id.clone(), sounds[0].restart_serial));
    }
    check_effect(
        &mut failures,
        &fresh,
        SHOT,
        &mut identity,
        0,
        "fresh same-time Play",
    );
    let quiet_again = run.tick(&c, 0, true, false, false);
    run.assert_original_frame(0, 3);
    check_effect(
        &mut failures,
        &quiet_again,
        SHOT,
        &mut identity,
        0,
        "second same-time quiet call",
    );
    finish(failures);
}
