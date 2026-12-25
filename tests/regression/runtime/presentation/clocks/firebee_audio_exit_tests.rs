//! A real public save and VM continuation must release Firebee buffers before
//! the event's blocking exit transition. No forged completion or exit event.
use super::*;
use std::path::PathBuf;
use virtual_life_core::{GameCommand, GameSession};

fn firebee_effect(sound: &SceneSound) -> bool {
    (3..=7).any(|number| sound.resource_id == format!("install/sound/gb/gbsg{number:02}.wav"))
}

fn command(
    session: &mut GameSession,
    c: &SceneContent<'_>,
    ui: &mut PresentationState,
    command: GameCommand,
    elapsed_ms: u32,
) -> (Value, Vec<Value>, SceneFrame) {
    let previous = json!(session.snapshot());
    let response = session.send(command);
    assert!(response.ok, "public Firebee command: {:?}", response.error);
    let next = json!(response.snapshot);
    let events = response
        .events
        .iter()
        .map(|event| json!(event))
        .collect::<Vec<_>>();
    super::super::accept_response(c, &previous, &next, &events, ui);
    super::super::update_presentation(c, &next, ui, elapsed_ms);
    let frame = super::super::compose(c, &next, ui);
    (next, events, frame)
}

#[test]
fn public_firebee_exit_releases_pending_device_audio_before_the_real_zoom_leave_frame() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |path: &str| {
        serde_json::from_slice::<Value>(&virtual_life_integration::read(root.join(path)).unwrap())
            .unwrap()
    };
    let mut catalog = read("assets/catalog/maps.json");
    for name in ["rules", "events", "questionnaires"] {
        catalog[name] = read(&format!("assets/catalog/{name}.json"));
    }
    let manifest = read("assets/manifest.json");
    let c = SceneContent {
        manifest: &manifest,
        maps: &catalog,
        rules: &catalog["rules"],
    };
    // Exact production-format checkpoint exported by the existing public life
    // probe. Source SHA256 f78cc513eb1ebd4db841a61ad5cc9a14b9d60d5ee485913438e1b55945ca6c3f.
    let payload = virtual_life_integration::read_to_string(
        root.join("tests/fixtures/public-captures/minigame-firebee-playing.state.json"),
    )
    .unwrap();
    let envelope: Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(
        envelope["checksum"],
        "0bea8f08b6d76143ae8ebe24d18f97252675a8e715a1bb075fdecbea5a5e28d0"
    );
    let mut session = GameSession::from_content(catalog.clone()).unwrap();
    let restored = session.restore(&payload);
    assert!(
        restored.ok,
        "unmodified public checkpoint: {:?}",
        restored.error
    );
    assert_eq!(
        session.save(),
        payload,
        "do not rewrite state, RNG, VM or checksum"
    );
    let opening = json!(session.snapshot());
    assert_eq!(opening["pending"]["game"], "firebee");
    assert_eq!(opening["pending"]["state"]["phase"], "playing");
    assert_eq!(opening["pending"]["state"]["clockMs"], 142);
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    // Model an available device which has not delivered PCM completion. This
    // does not fabricate device feedback or claim physical playback evidence.
    ui.runtime.device_audio = true;
    super::super::update_presentation(&c, &opening, &mut ui, 0);
    let input = serde_json::from_value(json!({
        "type":"minigameAction","seq":0,"action":"input",
        "left":false,"right":false,"fire":true
    }))
    .unwrap();
    command(&mut session, &c, &mut ui, input, 0);

    let mut observed_real_effect = false;
    let mut observed_reward = false;
    for tick in 0..4096 {
        let previous = json!(session.snapshot());
        assert_eq!(
            previous["pending"]["game"], "firebee",
            "left without its real exit event"
        );
        if previous["pending"]["state"]["phase"] == "reward" {
            observed_reward = true;
            let skip = serde_json::from_value(json!({
                "type":"minigameAction","seq":0,"action":"finishRewardAnimation"
            }))
            .unwrap();
            command(&mut session, &c, &mut ui, skip, 0);
        }
        let retained_before = ui.runtime.one_shots.iter().any(firebee_effect);
        let (next, events, mut frame) = command(
            &mut session,
            &c,
            &mut ui,
            GameCommand::MinigameTick {
                seq: 0,
                elapsed_ms: 16,
                fire_buttons: None,
            },
            16,
        );
        if events.iter().any(|event| event["type"] == "eventSceneLeft") {
            assert!(
                events
                    .iter()
                    .any(|event| event["type"] == "minigameCompleted")
            );
            assert!(
                observed_real_effect && retained_before,
                "a real earlier Firebee call must still await device completion at exit"
            );
            assert_ne!(next["pending"]["game"], "firebee");
            assert!(
                super::super::sequence_active(&ui),
                "the actual exit transition is still active"
            );
            let settled = session.save();
            if observed_reward {
                assert_eq!(
                    ui.runtime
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
                    frame.sounds.iter().any(firebee_effect),
                    "release follows the final reward-background submission"
                );
                assert!(
                    !frame
                        .sprites
                        .iter()
                        .any(|sprite| sprite.id.starts_with("bonus-"))
                );
                super::super::update_presentation(&c, &next, &mut ui, 1);
                frame = super::super::compose(&c, &next, &ui);
                assert_eq!(session.save(), settled);
            }
            let sequence = ui.runtime.sequence.as_ref().unwrap();
            assert_eq!(sequence.cues.front().unwrap().kind, "zoom-leave");
            let leaked: Vec<_> = frame
                .sounds
                .iter()
                .filter(|sound| firebee_effect(sound))
                .collect();
            assert!(
                leaked.is_empty(),
                "real Firebee exit at tick {tick}, reward={observed_reward}: first zoom-leave frame retains released native buffers: {leaked:?}"
            );
            assert!(
                !ui.runtime.one_shots.iter().any(firebee_effect),
                "hiding a released module's sound without dropping its queue is insufficient"
            );
            return;
        }
        if frame.sounds.iter().any(firebee_effect) {
            observed_real_effect = true;
        }
    }
    panic!("the unmodified public Firebee/VM route did not complete in 4096 real ticks");
}
