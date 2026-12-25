//! Native save bytes observed at the original instruction-dialog return boundary.
use super::*;

fn started() -> GameSession {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |name: &str| -> Value {
        serde_json::from_slice(
            &virtual_life_integration::read(root.join(format!("assets/catalog/{name}.json")))
                .unwrap(),
        )
        .unwrap()
    };
    let mut content = read("maps");
    for name in ["events", "rules", "questionnaires"] {
        content[name] = read(name);
    }
    let mut session = GameSession::from_content(content).unwrap();
    assert!(
        session
            .send(GameCommand::NewGame {
                seq: 0,
                seed: 1,
                length_preset: None,
                profile: Profile {
                    name: "小游戏".into(),
                    sex: "male".into(),
                    birth_month: 1,
                    birth_day: 1,
                    blood_type: "A".into()
                },
            })
            .ok
    );
    session
}

fn fixture_flags(name: &str) -> [i32; 2] {
    let evidence: Value = serde_json::from_str(include_str!(
        "../../../fixtures/original-minigame-save-flags.json"
    ))
    .unwrap();
    serde_json::from_value(
        evidence["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["name"] == name)
            .unwrap()["flags"]
            .clone(),
    )
    .unwrap()
}

fn flags(bytes: &[u8]) -> [i32; 2] {
    [0x1dcc, 0x1dd0].map(|offset| i32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()))
}

/// Native writes are forbidden during a game. Project only its dormant file-owned
/// fields onto an otherwise unchanged stable state, then restore the exact state.
/// The completion test below also uses genuine completed-game native exports.
fn projected_flags(session: &mut GameSession) -> [i32; 2] {
    let original = session.state.clone();
    session.state.phase = "playing".into();
    session.state.host_activity = None;
    session.state.pending = None;
    session.state.vm = None;
    let exported = session.export_native_save();
    session.state = original;
    flags(&exported.unwrap())
}

fn enter(session: &mut GameSession, variant: u32) {
    session.state.rng = ReplayRng::new(
        (0..1000)
            .find(|seed| ReplayRng::new(*seed).next_rand() % 6 == variant)
            .unwrap(),
    );
    session.state.phase = "event".into();
    session.begin_minigame().unwrap();
    assert_eq!(
        session.state.pending.as_ref().unwrap()["game"],
        if variant == 0 { "gas" } else { "tracking" }
    );
}

fn action(session: &mut GameSession, action: &str, index: Option<usize>) -> GameResponse {
    session.send(
        serde_json::from_value(
            json!({"type":"minigameAction", "seq":0, "action":action, "index":index}),
        )
        .unwrap(),
    )
}

fn tick(session: &mut GameSession, elapsed_ms: u32) {
    let response = session.send(GameCommand::MinigameTick {
        seq: 0,
        elapsed_ms,
        fire_buttons: None,
    });
    assert!(response.ok, "{:?}", response.error);
}

fn old_capture(session: &mut GameSession) -> String {
    // Removing this optional extension through typed State produces the exact old
    // Rust field order and checksum, without inventing a legacy envelope checksum.
    let mut old = serde_json::to_value(&session.state).unwrap();
    old.as_object_mut().unwrap().remove("minigameFirstVisits");
    session.state = serde_json::from_value(old).unwrap();
    session.save()
}

#[test]
fn native_minigame_flags_gas_changes_only_after_manual_or_timed_dismissal() {
    for automatic in [false, true] {
        let mut session = started();
        assert_eq!(
            flags(&session.export_native_save().unwrap()),
            fixture_flags("new-life")
        );
        assert!(
            session.state.native_save_backing.is_none(),
            "fresh state must work without backing bytes"
        );
        enter(&mut session, 0);
        tick(&mut session, 11_999);
        assert_eq!(
            projected_flags(&mut session),
            fixture_flags("gas-ready-before-dismissal")
        );
        assert!(!action(&mut session, "throw", None).ok);
        assert_eq!(
            projected_flags(&mut session),
            [1, 1],
            "a rejected command cannot mark an intro visited"
        );
        if automatic {
            tick(&mut session, 1);
        } else {
            assert!(action(&mut session, "start", None).ok);
        }
        let name = if automatic {
            "gas-ready-after-12000ms-timeout"
        } else {
            "gas-ready-after-dismissal"
        };
        assert_eq!(projected_flags(&mut session), fixture_flags(name));
        let saved = session.save();
        assert!(session.restore(&saved).ok);
        assert_eq!(session.save(), saved);
        assert_eq!(projected_flags(&mut session), [0, 1]);
        assert!(action(&mut session, "help", None).ok);
        assert!(action(&mut session, "start", None).ok);
        assert_eq!(projected_flags(&mut session), [0, 1]);
    }
}

#[test]
fn native_minigame_flags_tracking_waits_for_dismissal_even_after_timeout() {
    let mut session = started();
    enter(&mut session, 1);
    assert_eq!(
        projected_flags(&mut session),
        fixture_flags("tracking-ready-before-dismissal")
    );
    tick(&mut session, 12_000);
    assert_eq!(
        projected_flags(&mut session),
        fixture_flags("tracking-ready-after-12000ms-without-dismissal")
    );
    assert!(!action(&mut session, "choose", Some(0)).ok);
    assert_eq!(projected_flags(&mut session), [1, 1]);
    assert!(action(&mut session, "start", None).ok);
    assert_eq!(
        projected_flags(&mut session),
        fixture_flags("tracking-ready-after-dismissal")
    );
    assert!(action(&mut session, "help", None).ok);
    assert!(action(&mut session, "start", None).ok);
    assert_eq!(projected_flags(&mut session), [1, 0]);
}

#[test]
fn native_minigame_flags_preserve_imported_values_and_read_only_old_captures() {
    for original in [[1, 1], [0, 1], [1, 0], [0, 0], [-3, 7]] {
        let mut session = started();
        let mut bytes = session.export_native_save().unwrap();
        for (index, value) in original.into_iter().enumerate() {
            bytes[0x1dcc + index * 4..0x1dd0 + index * 4].copy_from_slice(&i32::to_le_bytes(value));
        }
        assert!(session.restore_native_save(&bytes).ok);
        assert_eq!(session.export_native_save().unwrap(), bytes);
        let old = old_capture(&mut session);
        assert!(session.restore(&old).ok);
        assert_eq!(
            session.save(),
            old,
            "read-only legacy fallback must not materialize new fields"
        );
        assert_eq!(session.export_native_save().unwrap(), bytes);
        assert_eq!(session.save(), old);
    }
    for variant in 0..2 {
        for already_started in [false, true] {
            let mut session = started();
            enter(&mut session, variant);
            if already_started {
                assert!(action(&mut session, "start", None).ok);
            }
            let old = old_capture(&mut session);
            assert!(session.restore(&old).ok);
            assert_eq!(session.save(), old);
            assert_eq!(
                projected_flags(&mut session),
                [1, 1],
                "old captures without backing retain the old fallback until a legal command"
            );
            assert_eq!(session.save(), old);
            assert!(!action(&mut session, "invalid", None).ok);
            assert_eq!(projected_flags(&mut session), [1, 1]);
            if already_started {
                tick(&mut session, 0);
            } else {
                assert!(action(&mut session, "start", None).ok);
            }
            assert_eq!(
                projected_flags(&mut session),
                if variant == 0 { [0, 1] } else { [1, 0] }
            );
        }
    }
}

#[test]
fn native_minigame_flags_reset_on_new_life_and_reincarnation() {
    for new_life in [false, true] {
        let mut session = started();
        enter(&mut session, 0);
        assert!(action(&mut session, "start", None).ok);
        enter(&mut session, 1);
        assert!(action(&mut session, "start", None).ok);
        assert_eq!(
            projected_flags(&mut session),
            fixture_flags("both-intros-dismissed")
        );
        if new_life {
            let profile = session.state.player.clone().unwrap();
            assert!(
                session
                    .send(GameCommand::NewGame {
                        seq: 0,
                        seed: 2,
                        length_preset: None,
                        profile
                    })
                    .ok
            );
        } else {
            session.reincarnate(&mut vec![]).unwrap();
        }
        assert_eq!(
            flags(&session.export_native_save().unwrap()),
            fixture_flags("reincarnation")
        );
    }
}

#[test]
fn native_minigame_flags_completed_games_export_the_original_cleared_flag() {
    for variant in 0..2 {
        let mut session = started();
        // The real VM host opcode plus a terminating continuation isolates the
        // minigame from unrelated original event rewards and map transitions.
        session.program = Some(LegacyProgram::from_json(r#"{"program":{"nodes":[{"words":[30000,23,30001,0,0,0]},{"words":[30001,12,0,0,0,0]}]}}"#).unwrap());
        session.state.rng = ReplayRng::new(
            (0..1000)
                .find(|seed| ReplayRng::new(*seed).next_rand() % 6 == variant)
                .unwrap(),
        );
        session.state.phase = "event".into();
        session.state.vm = Some(LegacyVm::new(30000));
        session.advance_vm(&mut vec![]);
        assert!(action(&mut session, "start", None).ok);
        for _ in 0..10_000 {
            let command = match session.state.host_activity.as_ref() {
                Some(HostActivity::Gas { game }) => match game.phase {
                    GasPhase::Playing if !game.ending_pending => Some(("throw", None)),
                    GasPhase::Reward => Some(("finishRewardAnimation", None)),
                    _ => None,
                },
                Some(HostActivity::Tracking { game }) => match game.phase {
                    TrackingPhase::Memorize => Some(("startShuffle", None)),
                    TrackingPhase::Choose => Some(("choose", Some((game.target + 1) % 5))),
                    TrackingPhase::Summary => Some(("finishSummary", None)),
                    TrackingPhase::Reward => Some(("finishRewardAnimation", None)),
                    _ => None,
                },
                None => break,
                other => panic!("unexpected activity {other:?}"),
            };
            if let Some((name, index)) = command {
                assert!(action(&mut session, name, index).ok);
            }
            if session.state.host_activity.is_some() {
                tick(&mut session, 117);
            }
        }
        assert!(session.state.host_activity.is_none());
        assert!(session.state.vm.is_none());
        assert_eq!(session.state.phase, "playing");
        let bytes = session.export_native_save().unwrap();
        assert_eq!(flags(&bytes), if variant == 0 { [0, 1] } else { [1, 0] });
        let mut target = started();
        assert!(target.restore_native_save(&bytes).ok);
        assert_eq!(target.export_native_save().unwrap(), bytes);
    }
}
