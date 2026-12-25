//! Queued visible HELP input must coexist with the retained synchronous public
//! command aliases. Use the exact natural opening save and public commands only.
use super::*;
use std::{path::PathBuf, sync::OnceLock};
use virtual_life_core::{GameCommand, GameSession};

struct Fixtures {
    content: Value,
    manifest: Value,
    route: Value,
}

fn fixtures() -> &'static Fixtures {
    static DATA: OnceLock<Fixtures> = OnceLock::new();
    DATA.get_or_init(|| {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read = |path: &str| {
            serde_json::from_slice::<Value>(
                &virtual_life_integration::read(root.join(path)).unwrap(),
            )
            .unwrap()
        };
        let mut content = read("assets/catalog/maps.json");
        for name in ["rules", "events", "questionnaires"] {
            content[name] = read(&format!("assets/catalog/{name}.json"));
        }
        let route = read("tests/fixtures/browser-battle-damage-text-route.json");
        assert_eq!(route["checkpoint"]["commandPrefixLength"], 13233);
        assert_eq!(
            route["checkpoint"]["sha256"],
            "801cb771e1b8661decee2584995ec70e82cde5756e6026241f56d06a9be95159"
        );
        Fixtures {
            content,
            manifest: read("assets/manifest.json"),
            route,
        }
    })
}

fn content() -> SceneContent<'static> {
    let data = fixtures();
    SceneContent {
        manifest: &data.manifest,
        maps: &data.content,
        rules: &data.content["rules"],
    }
}

struct PublicBattle {
    session: GameSession,
    ui: PresentationState,
}

impl PublicBattle {
    fn playing() -> Self {
        let mut session = GameSession::from_content(fixtures().content.clone()).unwrap();
        let payload = fixtures().route["checkpoint"]["payload"].as_str().unwrap();
        let restored = session.restore(payload);
        assert!(restored.ok, "Exact natural opening: {:?}", restored.error);
        assert_eq!(
            session.save(),
            payload,
            "Never rewrite the imported state, RNG or checksum"
        );
        let mut result = Self {
            session,
            ui: PresentationState {
                screen: Screen::Game,
                ..Default::default()
            },
        };
        for _ in 0..26 {
            result.tick();
        }
        assert_eq!(result.game()["phase"], "intro");
        result.tick(); // Release the retained VS submission through a real tick.
        result.action("continue");
        result.tick(); // Release the retained Intro and enter the actual Playing loop.
        assert_eq!(result.game()["phase"], "playing");
        assert_eq!(result.game()["help"], false);
        result.round_trip("natural Playing entry");
        result
    }

    fn snapshot(&self) -> Value {
        json!(self.session.snapshot())
    }
    fn state(&self) -> Value {
        serde_json::from_str::<Value>(&self.session.save()).unwrap()["state"].clone()
    }
    fn game(&self) -> Value {
        self.snapshot()["pending"]["state"].clone()
    }

    fn command(&mut self, command: GameCommand) -> Vec<Value> {
        let before = self.snapshot();
        let response = self.session.send(command);
        assert!(
            response.ok,
            "Public HELP command must succeed: {:?}",
            response.error
        );
        let next = json!(response.snapshot);
        assert_eq!(
            next["lastSeq"].as_u64().unwrap(),
            before["lastSeq"].as_u64().unwrap() + 1
        );
        assert_eq!(
            next["revision"].as_u64().unwrap(),
            before["revision"].as_u64().unwrap() + 1
        );
        let events = response
            .events
            .iter()
            .map(|event| json!(event))
            .collect::<Vec<_>>();
        crate::presentation::accept_response(&content(), &before, &next, &events, &mut self.ui);
        events
    }

    fn action(&mut self, action: &str) -> Vec<Value> {
        self.command(GameCommand::BattleAction {
            seq: 0,
            action: action.into(),
            index: None,
        })
    }
    fn tick(&mut self) -> Vec<Value> {
        self.command(GameCommand::BattleTick {
            seq: 0,
            elapsed_ms: 0,
            pointer: None,
        })
    }

    fn compose_is_read_only(&self, label: &str) {
        let saved = self.session.save();
        let ui = serde_json::to_vec(&self.ui).unwrap();
        let snapshot = self.snapshot();
        let first = crate::presentation::compose(&content(), &snapshot, &self.ui);
        let first = serde_json::to_value(&first).unwrap();
        for _ in 0..3 {
            let frame = crate::presentation::compose(&content(), &snapshot, &self.ui);
            assert_eq!(
                serde_json::to_value(&frame).unwrap(),
                first,
                "{label}: repeated composition must retain the same submit"
            );
            assert_eq!(
                self.session.save(),
                saved,
                "{label}: composition must not consume input, timers or RNG"
            );
            assert_eq!(
                serde_json::to_vec(&self.ui).unwrap(),
                ui,
                "{label}: composition must not add, consume or replay a cue"
            );
        }
    }

    fn round_trip(&mut self, label: &str) {
        self.compose_is_read_only(label);
        let saved = self.session.save();
        assert!(
            self.session.validate_save(&saved).is_ok(),
            "{label}: accepted public commands must leave a valid save: {:?}",
            self.session.validate_save(&saved)
        );
        let mut restored = GameSession::from_content(fixtures().content.clone()).unwrap();
        let response = restored.restore(&saved);
        assert!(
            response.ok,
            "{label}: public save must restore: {:?}",
            response.error
        );
        assert_eq!(
            restored.save(),
            saved,
            "{label}: save/restore must preserve every domain field"
        );
        assert_eq!(json!(restored.snapshot()), self.snapshot());
        self.session = restored;
        let restored_ui: PresentationState = serde_json::from_value(json!(&self.ui)).unwrap();
        assert!(
            crate::presentation::valid_sequence(&restored_ui),
            "{label}: queued submissions must remain restorable"
        );
        assert_eq!(json!(&restored_ui), json!(&self.ui));
        self.ui = restored_ui;
        self.compose_is_read_only(label);
    }

    fn present(&mut self) {
        let before = self.session.save();
        crate::presentation::update_presentation(&content(), &self.snapshot(), &mut self.ui, 0);
        assert_eq!(
            self.session.save(),
            before,
            "Releasing a visible cue cannot execute another domain tick"
        );
    }
}

fn adjusted_state(session: &PublicBattle, extra_commands: u64) -> Value {
    let mut state = session.state();
    for key in ["lastSeq", "revision"] {
        state[key] = json!(state[key].as_u64().unwrap() + extra_commands);
    }
    state
}

#[test]
fn queued_help_then_synchronous_help_is_restorable_and_does_not_reopen() {
    let (mut mixed, mut synchronous) = (PublicBattle::playing(), PublicBattle::playing());
    assert!(mixed.action("requestHelp").is_empty());
    assert!(mixed.action("help").is_empty());
    assert!(synchronous.action("help").is_empty());
    mixed.round_trip("requestHelp followed by legacy help at the same clock");
    assert_eq!(
        mixed.state(),
        adjusted_state(&synchronous, 1),
        "The synchronous call consumes the queued request exactly once"
    );
    for page in 1..=9 {
        mixed.action("continue");
        synchronous.action("continue");
        assert_eq!(mixed.game()["helpPage"], page);
    }
    mixed.round_trip("legacy helper exit after consuming the request");
    mixed.tick();
    synchronous.tick();
    assert_eq!(
        mixed.game()["help"],
        false,
        "A consumed request must not reopen HELP on the next tick"
    );
    assert_eq!(mixed.state(), adjusted_state(&synchronous, 1));
}

#[test]
fn queued_help_next_then_synchronous_continue_consumes_each_page_once() {
    let (mut mixed, mut synchronous) = (PublicBattle::playing(), PublicBattle::playing());
    mixed.action("help");
    synchronous.action("help");
    for page in 1..=9 {
        assert!(mixed.action("requestHelpNext").is_empty());
        assert!(mixed.action("continue").is_empty());
        assert!(synchronous.action("continue").is_empty());
        mixed.round_trip(&format!("queued next plus legacy continue, page {page}"));
        assert_eq!(
            mixed.state(),
            adjusted_state(&synchronous, page),
            "Only the extra public request may differ"
        );
        if page < 9 {
            mixed.tick();
            synchronous.tick();
            assert_eq!(
                mixed.game()["helpPage"],
                page,
                "The following tick must not accept the same page input again"
            );
            assert_eq!(mixed.state(), adjusted_state(&synchronous, page));
        }
    }
    assert_eq!(mixed.game()["help"], false);
}

#[test]
fn synchronous_aliases_resume_a_queued_help_caller_once_with_the_same_complete_state() {
    let (mut synchronous, mut queued) = (PublicBattle::playing(), PublicBattle::playing());
    for battle in [&mut synchronous, &mut queued] {
        battle.action("requestHelp");
        battle.tick();
        assert_eq!(battle.game()["help"], true);
        battle.round_trip("nested HELP entry");
    }
    let mut all_endpoints_match = true;
    let mut final_events = Vec::new();
    for page in 1..=9u64 {
        let events = synchronous.action(if page % 2 == 0 { "start" } else { "continue" });
        queued.action("requestHelpNext");
        let expected_events = queued.tick();
        if page < 9 {
            assert!(events.is_empty());
            assert!(expected_events.is_empty());
        }
        assert_eq!(synchronous.game()["helpPage"], page);
        all_endpoints_match &= adjusted_state(&synchronous, page) == queued.state();
        synchronous.compose_is_read_only(&format!("nested synchronous HELP page {page}"));
        if page < 9 {
            synchronous.round_trip(&format!("nested synchronous HELP page {page}"));
        }
        if page == 9 {
            final_events = events;
        }
    }
    synchronous.round_trip("synchronous exit must settle the suspended caller into a valid save");
    assert!(
        all_endpoints_match,
        "Every synchronous alias must match queued-next plus a real zero-ms tick, except command counters"
    );
    assert_eq!(
        final_events
            .iter()
            .filter(|event| event["type"] == "battleHelpReturned")
            .count(),
        1,
        "The legacy exit must emit exactly one final HELP/caller presentation cue"
    );
    assert_eq!(
        synchronous.ui.runtime.sequence.as_ref().unwrap().cues.len(),
        1
    );
    assert_eq!(
        synchronous
            .ui
            .runtime
            .sequence
            .as_ref()
            .unwrap()
            .cues
            .front()
            .unwrap()
            .kind,
        "battle-help-frame"
    );
    synchronous.present(); // Retain the final HELP submit.
    synchronous.round_trip("saved final HELP cue");
    synchronous.present(); // Expose the already completed caller; no domain tick.
    assert!(!crate::presentation::sequence_active(&synchronous.ui));
    let frame = crate::presentation::compose(&content(), &synchronous.snapshot(), &synchronous.ui);
    for sprite in [
        "battle-background",
        "battle-panel-0",
        "battle-time-0",
        "battle-help-marker",
    ] {
        assert!(
            frame.sprites.iter().any(|draw| draw.id == sprite),
            "Missing {sprite} on the first restored battle frame"
        );
    }
    assert!(
        frame
            .sprites
            .iter()
            .all(|draw| draw.resource_id != "install/pm0e/hgf09.flc")
    );
    synchronous.round_trip("resumed caller after cue release");
    assert!(
        synchronous.action("hoverCard").is_empty(),
        "A non-tick command must not re-emit the retained HELP return"
    );
    assert!(!crate::presentation::sequence_active(&synchronous.ui));
}

#[test]
fn synchronous_help_reentry_consumes_pending_navigation_and_clears_completed_history() {
    let (mut mixed, mut reference) = (PublicBattle::playing(), PublicBattle::playing());
    for battle in [&mut mixed, &mut reference] {
        battle.action("requestHelp");
        battle.tick();
        battle.action("requestHelpNext");
        battle.tick();
        assert_eq!(battle.game()["helpPage"], 1);
    }
    mixed.action("requestHelpNext");
    mixed.action("help");
    reference.action("help");
    mixed.round_trip("reenter an active helper after a queued next-page input");
    mixed.tick();
    reference.tick();
    assert_eq!(
        mixed.game()["helpPage"],
        0,
        "Synchronous reentry supersedes the queued navigation"
    );
    assert_eq!(
        mixed.state(),
        adjusted_state(&reference, 1),
        "Reentry keeps the suspended caller and consumes no extra work"
    );
    for _ in 0..9 {
        mixed.action("requestHelpNext");
        mixed.tick();
    }
    mixed.present();
    mixed.present();
    assert!(!crate::presentation::sequence_active(&mixed.ui));
    assert_eq!(mixed.game()["help"], false);
    assert!(mixed.action("help").is_empty());
    mixed.round_trip("legacy help immediately after a completed nested HELP caller");
    let frame = crate::presentation::compose(&content(), &mixed.snapshot(), &mixed.ui);
    assert_eq!(
        frame
            .sprites
            .iter()
            .find(|sprite| sprite.id == "battle-help")
            .unwrap()
            .resource_id,
        "install/pm0e/hgf01.flc",
        "Reentry must show page zero, not a retained page-eight submit"
    );
    assert!(
        !crate::presentation::sequence_active(&mixed.ui),
        "Reentry must not replay the completed return cue"
    );
}
