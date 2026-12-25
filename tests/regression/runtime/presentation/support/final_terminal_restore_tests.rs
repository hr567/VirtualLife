//! AFTER-only persistence boundaries. The parent builds each terminal result
//! through the original action/tick prefix. Platform responses below are a
//! controlled storage transport; they exercise production decode_save and the
//! legacy loader, not a physical file picker or a natural full-life route.
use super::*;
use crate::{PlatformEvent, runtime::Actions};

fn cue(app: &App) -> &NativeCue {
    app.world()
        .resource::<GameHost>()
        .ui
        .runtime
        .sequence
        .as_ref()
        .unwrap()
        .cues
        .front()
        .unwrap()
}

fn cue_mut(ui: &mut PresentationState) -> &mut NativeCue {
    ui.runtime
        .sequence
        .as_mut()
        .unwrap()
        .cues
        .front_mut()
        .unwrap()
}

fn encoded(domain: &str, ui: &PresentationState) -> String {
    let mut envelope: Value = serde_json::from_str(domain).unwrap();
    envelope["presentation"] = json!(ui);
    envelope.to_string()
}

fn load_presentation(app: &mut App, payload: String, accepted: bool, label: &str) {
    let domain = saved(app);
    let old_cue = json!(cue(app));
    let old_sounds = app
        .world()
        .resource::<GameHost>()
        .ui
        .runtime
        .one_shots
        .clone();
    let old_epoch = app.world().resource::<GameHost>().audio_epoch;
    {
        let mut host = app.world_mut().resource_mut::<GameHost>();
        host.hidden = true;
        host.ui.saves.selected = 0;
        host.ui.saves.list = crate::scene::SaveListState::Ready;
        host.ui.saves.busy = false;
        host.ui.saves.confirm = false;
        host.ui.saves.slots = json!(vec![Value::Null; 8]);
        host.ui.saves.legacy = json!([{"valid":true,"slot":"audit39-controlled-legacy"}]);
        host.notice.clear();
    }
    app.world_mut()
        .resource_mut::<Actions>()
        .0
        .push_back(Action::Ui(UiAction::RestoreLegacy));
    app.update();
    let requests = app
        .world_mut()
        .resource_mut::<PlatformRequests>()
        .0
        .drain(..)
        .collect::<Vec<_>>();
    let loads: Vec<_> = requests
        .iter()
        .filter(|request| request.operation == "loadLegacy")
        .collect();
    assert_eq!(loads.len(), 1, "one real storage request for {label}");
    assert_eq!(loads[0].payload["slot"], "audit39-controlled-legacy");
    app.world_mut()
        .resource_mut::<PlatformEvents>()
        .0
        .push_back(PlatformEvent {
            id: loads[0].id,
            operation: "loadLegacy".into(),
            value: json!({"payload":payload,"slot":"audit39-controlled-legacy",
            "sourceToken":"audit39-controlled-storage-token"}),
            ..Default::default()
        });
    app.update();
    {
        let host = app.world().resource::<GameHost>();
        assert!(host.error.is_none(), "{label}: {:?}", host.error);
        assert_eq!(
            host.session.as_ref().unwrap().save(),
            domain,
            "loading presentation cannot repeat settlement, RNG or domain time: {label}"
        );
        if accepted {
            assert_eq!(
                host.audio_epoch,
                old_epoch.wrapping_add(1),
                "{label}: full restore owns new device buffers"
            );
            assert!(
                host.notice.starts_with("已恢复旧网页进度"),
                "{label}: {}",
                host.notice
            );
            assert!(
                host.ui.hover.is_none() && host.ui.pressed.is_none(),
                "live input is cleaned independently of the latched surface: {label}"
            );
            assert!(
                host.ui.runtime.device_audio,
                "device availability remains process-owned"
            );
        } else {
            assert_eq!(
                host.audio_epoch, old_epoch,
                "{label}: rejected data cannot replace audio ownership"
            );
            assert!(
                host.notice.starts_with("存档中的场景状态"),
                "{label}: {}",
                host.notice
            );
            assert_eq!(
                json!(cue(app)),
                old_cue,
                "{label}: rejected data cannot replace the current cue"
            );
            assert_eq!(
                json!(host.ui.runtime.one_shots),
                json!(old_sounds),
                "{label}: rejected data cannot consume Play"
            );
        }
    }
    app.world_mut().resource_mut::<GameHost>().hidden = false;
    ready(app);
    check(app);
}

fn roundtrip(app: &mut App, domain: &str, rng: &ReplayRng, label: &str) {
    let before_ui = app.world().resource::<GameHost>().ui.clone();
    assert!(
        valid_sequence(&before_ui),
        "a real submitted state must be restorable: {label}"
    );
    let before_cue = json!(cue(app));
    let before_pixels = app.world().resource::<PixelCanvas>().rgba.clone();
    let before_clocks = before_ui.profile["_finalCardClocks"].clone();
    let before_sounds = scene(app).sounds;
    load_presentation(app, encoded(domain, &before_ui), true, label);
    assert_eq!(
        json!(cue(app)),
        before_cue,
        "exact captured surfaces and wait position round-trip: {label}"
    );
    assert_eq!(
        app.world().resource::<PixelCanvas>().rgba,
        before_pixels,
        "the first loaded submission retains all pixels: {label}"
    );
    assert_eq!(
        json!(scene(app).sounds),
        json!(before_sounds),
        "saved player identities and cursors round-trip: {label}"
    );
    assert_eq!(
        app.world().resource::<GameHost>().ui.profile["_finalCardClocks"],
        before_clocks
    );
    assert!(
        app.world()
            .resource::<GameHost>()
            .ui
            .runtime
            .final_battle_front
            .is_none(),
        "the live-only previous-frame cache is not a second saved owner"
    );
    barrier(app, domain, rng);
}

#[test]
fn final_loss_restores_the_real_front_and_back_at_all_wait_boundaries() {
    let Boundary {
        mut app,
        rng,
        expected_domain,
        ..
    } = boundary(2, true);
    tick(&mut app, 17);
    let mut previous_ms = 0;
    for elapsed in [0, 413, 829, 830] {
        if elapsed != previous_ms {
            tick(&mut app, elapsed - previous_ms);
        }
        let expected_frame = match elapsed {
            0 => 1,
            413 => 42,
            829 => 83,
            830 => 84,
            _ => unreachable!(),
        };
        assert_eq!(
            (cue(&app).frame, cue(&app).elapsed_ms),
            (expected_frame, u64::from(elapsed))
        );
        actor(&scene(&app), LOSS, if elapsed < 830 { 23 } else { 24 });
        roundtrip(
            &mut app,
            &expected_domain,
            &rng,
            &format!("loss wait {elapsed}ms"),
        );
        for _ in 0..2 {
            tick(&mut app, 0);
            assert_eq!(
                (cue(&app).frame, cue(&app).elapsed_ms),
                (expected_frame, u64::from(elapsed))
            );
            barrier(&app, &expected_domain, &rng);
        }
        previous_ms = elapsed;
    }
    cleanup(&mut app, &expected_domain);
}

#[test]
fn final_item_palette_is_reapplied_to_the_saved_defeat_surface() {
    let Boundary {
        mut app,
        rng,
        expected_domain,
        ..
    } = boundary(2, false);
    let mut submitted = scene(&app);
    let mut item = SceneSprite {
        id: "final-held-0".into(),
        resource_id: "install/endfight/xgc01c.bmp".into(),
        x: 34,
        y: 339,
        z: 20,
        transparent: Transparency::Index(1),
        ..Default::default()
    };
    let mapping = battle::final_bitmap_index_map(&item.resource_id).unwrap();
    assert!(mapping.contains(&[245, 237]));
    item.index_map = mapping.to_vec();
    submitted.sprites.push(item);
    {
        let mut host = app.world_mut().resource_mut::<GameHost>();
        let snapshot = host.snapshot.clone();
        final_ending::capture(&submitted, &snapshot, &mut host.ui);
    }

    tick(&mut app, 17);
    let surfaces = cue(&app).final_ending.as_ref().unwrap();
    let stored = surfaces
        .front
        .sprites
        .iter()
        .find(|sprite| sprite.id == "final-held-0")
        .unwrap();
    assert!(stored.index_map.is_empty());
    let current = scene(&app);
    let item = current
        .sprites
        .iter()
        .find(|sprite| sprite.id == "final-held-0")
        .unwrap();
    assert_eq!(item.index_map.as_slice(), mapping);
    roundtrip(&mut app, &expected_domain, &rng, "loss with converted item");
}

#[test]
fn final_victory_restores_its_last_submission_before_one_untimed_cleanup() {
    let Boundary {
        mut app,
        rng,
        expected_domain,
        ..
    } = boundary(3, false);
    let audio = prepare_live_audio(&mut app, WIN_SOUND);
    tick(&mut app, 17);
    assert_eq!((cue(&app).frame, cue(&app).elapsed_ms), (84, 0));
    actor(&scene(&app), WIN, 62);
    roundtrip(&mut app, &expected_domain, &rng, "victory submitted");
    retained_audio(&app, &audio);
    for _ in 0..3 {
        tick(&mut app, 0);
        actor(&scene(&app), WIN, 62);
        barrier(&app, &expected_domain, &rng);
        retained_audio(&app, &audio);
    }
    cleanup(&mut app, &expected_domain);
}

#[test]
fn final_unstarted_restore_consumes_the_terminal_play_and_card_draw_only_once() {
    let Boundary {
        mut app,
        rng,
        expected_domain,
        ..
    } = boundary(2, true);
    let audio = prepare_live_audio(&mut app, LOSS_SOUND);
    // The real domain command accepts the effect; no presentation update has
    // yet consumed it. This is the serializable acceptance/submission boundary.
    app.world_mut()
        .resource_mut::<GameHost>()
        .send(json!({"type":"battleTick","elapsedMs":17}));
    assert_eq!(saved(&app), expected_domain);
    assert!(!cue(&app).started);
    assert_eq!((cue(&app).frame, cue(&app).elapsed_ms), (0, 0));
    assert!(cue(&app).final_ending.as_ref().unwrap().back.is_none());
    let ui = app.world().resource::<GameHost>().ui.clone();
    assert!(valid_sequence(&ui));
    let old_cue = json!(cue(&app));
    load_presentation(
        &mut app,
        encoded(&expected_domain, &ui),
        true,
        "loss unstarted",
    );
    assert_eq!(json!(cue(&app)), old_cue);
    assert!(
        sound(&scene(&app), LOSS_SOUND).paused,
        "loading alone cannot consume the pending Play"
    );
    tick(&mut app, 1);
    assert!(cue(&app).started);
    assert_eq!(
        (cue(&app).frame, cue(&app).elapsed_ms),
        (1, 0),
        "initial update cannot pay the first wait"
    );
    assert!(cue(&app).final_ending.as_ref().unwrap().back.is_some());
    retained_audio(&app, &audio);
    let clocks = app.world().resource::<GameHost>().ui.profile["_finalCardClocks"].clone();
    app.world_mut()
        .resource_mut::<GameHost>()
        .ui
        .runtime
        .one_shots
        .iter_mut()
        .find(|sound| sound.id == LOSS_SOUND)
        .unwrap()
        .paused = true;
    let ui = app.world().resource::<GameHost>().ui.clone();
    load_presentation(
        &mut app,
        encoded(&expected_domain, &ui),
        true,
        "loss started and device paused",
    );
    for dt in [1, 9, 400, 419] {
        tick(&mut app, dt);
        assert!(
            sound(&scene(&app), LOSS_SOUND).paused,
            "restoring a started cue cannot replay Play"
        );
        assert_eq!(
            app.world().resource::<GameHost>().ui.profile["_finalCardClocks"],
            clocks
        );
        barrier(&app, &expected_domain, &rng);
    }
    assert_eq!(cue(&app).elapsed_ms, 829);
    tick(&mut app, 1);
    actor(&scene(&app), LOSS, 24);
    cleanup(&mut app, &expected_domain);
}

#[test]
fn final_palette_waits_freeze_for_hidden_loading_and_error_host_states() {
    let Boundary {
        mut app,
        rng,
        expected_domain,
        ..
    } = boundary(2, false);
    tick(&mut app, 17);
    tick(&mut app, 413);
    for blocked in ["hidden", "loading", "error"] {
        let before_cue = json!(cue(&app));
        let before_clocks =
            app.world().resource::<GameHost>().ui.profile["_finalCardClocks"].clone();
        let before_sounds = app
            .world()
            .resource::<GameHost>()
            .ui
            .runtime
            .one_shots
            .clone();
        for _ in 0..2 {
            {
                let mut host = app.world_mut().resource_mut::<GameHost>();
                match blocked {
                    "hidden" => host.hidden = true,
                    "loading" => host.loading = true,
                    _ => host.error = Some("controlled unavailable-renderer witness".into()),
                }
                host.manual_frame = Some(10_000);
            }
            app.update();
            assert_eq!(
                json!(cue(&app)),
                before_cue,
                "{blocked} cannot spend native waits"
            );
            assert_eq!(saved(&app), expected_domain);
            let host = app.world().resource::<GameHost>();
            assert_eq!(host.frame_ms, 0);
            assert_eq!(host.ui.profile["_finalCardClocks"], before_clocks);
            assert_eq!(json!(host.ui.runtime.one_shots), json!(before_sounds));
        }
        {
            let mut host = app.world_mut().resource_mut::<GameHost>();
            host.hidden = false;
            host.loading = false;
            host.error = None;
        }
        tick(&mut app, 1);
        assert_eq!(
            cue(&app).elapsed_ms,
            before_cue["elapsed_ms"].as_u64().unwrap() + 1,
            "resume must not catch up the blocked wall-clock time"
        );
        barrier(&app, &expected_domain, &rng);
    }
}

fn rejected(
    app: &mut App,
    original: &PresentationState,
    label: &str,
    change: impl FnOnce(&mut NativeCue),
) {
    let mut damaged = original.clone();
    change(cue_mut(&mut damaged));
    assert!(
        !valid_sequence(&damaged),
        "validator accepted malformed {label}"
    );
    let payload = encoded(&saved(app), &damaged);
    load_presentation(app, payload, false, label);
}

#[test]
fn final_restore_rejects_malformed_terminal_states_and_wait_phase_metadata() {
    let Boundary {
        mut app,
        expected_domain,
        ..
    } = boundary(2, false);
    app.world_mut()
        .resource_mut::<GameHost>()
        .send(json!({"type":"battleTick","elapsedMs":17}));
    assert_eq!(saved(&app), expected_domain);
    let unstarted = app.world().resource::<GameHost>().ui.clone();
    assert!(valid_sequence(&unstarted));
    rejected(&mut app, &unstarted, "unstarted frame", |cue| cue.frame = 1);
    rejected(&mut app, &unstarted, "unstarted elapsed", |cue| {
        cue.elapsed_ms = 1
    });
    rejected(&mut app, &unstarted, "motion payload", |cue| {
        cue.motion = Some(MotionSequence::default())
    });
    rejected(&mut app, &unstarted, "event audio payload", |cue| {
        cue.audio = Some(NativeCueAudio::default())
    });
    for (path, replacement) in [
        ("/snapshot/pending/kind", json!("ending")),
        ("/snapshot/pending/game", json!("ordinary")),
        ("/snapshot/pending/state/phase", json!("playing")),
        ("/snapshot/pending/state/finished", json!(false)),
        ("/snapshot/pending/state/combatState", json!(11)),
        ("/snapshot/pending/state/drawnCombat", Value::Null),
        ("/snapshot/pending/state/enemyTracks/24/frame", json!(23)),
        ("/terminalElapsedMs", json!(u64::from(u32::MAX) + 1)),
    ] {
        rejected(&mut app, &unstarted, path, |cue| {
            *cue.data
                .pointer_mut(path)
                .expect("the real serialized terminal field exists") = replacement;
        });
    }
    tick(&mut app, 1);
    let started = app.world().resource::<GameHost>().ui.clone();
    assert!(valid_sequence(&started));
    rejected(&mut app, &started, "started without back", |cue| {
        cue.final_ending.as_mut().unwrap().back = None
    });
    rejected(&mut app, &started, "unstarted with back", |cue| {
        cue.started = false;
        cue.frame = 0;
    });
    rejected(&mut app, &started, "early final flip", |cue| cue.frame = 84);
    rejected(&mut app, &started, "frame/wait mismatch", |cue| {
        cue.elapsed_ms = 10
    });
    rejected(&mut app, &started, "past final wait", |cue| {
        cue.elapsed_ms = 831
    });
}

#[test]
fn final_restore_rejects_incomplete_or_unsafe_captured_surfaces() {
    let Boundary { mut app, .. } = boundary(2, true);
    tick(&mut app, 17);
    let ui = app.world().resource::<GameHost>().ui.clone();
    assert!(valid_sequence(&ui));
    rejected(&mut app, &ui, "missing surfaces", |cue| {
        cue.final_ending = None
    });
    rejected(&mut app, &ui, "empty front", |cue| {
        cue.final_ending.as_mut().unwrap().front.sprites.clear()
    });
    rejected(&mut app, &ui, "wrong front actor frame", |cue| {
        cue.final_ending
            .as_mut()
            .unwrap()
            .front
            .sprites
            .iter_mut()
            .find(|sprite| sprite.resource_id == LOSS)
            .unwrap()
            .frame = 24;
    });
    rejected(&mut app, &ui, "missing background", |cue| {
        cue.final_ending
            .as_mut()
            .unwrap()
            .front
            .sprites
            .retain(|sprite| sprite.id != "final-background");
    });
    rejected(&mut app, &ui, "wrong terminal actor frame", |cue| {
        cue.final_ending
            .as_mut()
            .unwrap()
            .back
            .as_mut()
            .unwrap()
            .sprites
            .iter_mut()
            .find(|sprite| sprite.resource_id == LOSS)
            .unwrap()
            .frame = 23;
    });
    rejected(&mut app, &ui, "duplicate terminal actor", |cue| {
        let back = cue.final_ending.as_mut().unwrap().back.as_mut().unwrap();
        let actor = back
            .sprites
            .iter()
            .find(|sprite| sprite.resource_id == LOSS)
            .unwrap()
            .clone();
        back.sprites.push(actor);
    });
    rejected(&mut app, &ui, "captured action", |cue| {
        cue.final_ending.as_mut().unwrap().front.tick =
            Some(json!({"type":"endingTick","elapsedMs":1}));
    });
    rejected(&mut app, &ui, "foreign sprite resource", |cue| {
        cue.final_ending.as_mut().unwrap().front.sprites[0].resource_id =
            "install/firebee/JB.FLC".into();
    });
    rejected(&mut app, &ui, "unbounded sprite count", |cue| {
        let front = &mut cue.final_ending.as_mut().unwrap().front;
        front.sprites = vec![front.sprites[0].clone(); 129];
    });
    rejected(&mut app, &ui, "unbounded text count", |cue| {
        let front = &mut cue.final_ending.as_mut().unwrap().front;
        front.texts = vec![front.texts[0].clone(); 33];
    });
    rejected(&mut app, &ui, "unbounded resource count", |cue| {
        cue.final_ending.as_mut().unwrap().front.required_resources = vec![LOSS.into(); 17];
    });
    rejected(&mut app, &ui, "already recolored saved surface", |cue| {
        cue.final_ending
            .as_mut()
            .unwrap()
            .front
            .palette_ops
            .push(NativePaletteOp::Toward {
                target: [255, 0, 0],
                steps: 1,
            });
    });
    rejected(&mut app, &ui, "wrong HP fill index", |cue| {
        cue.final_ending.as_mut().unwrap().front.fills[0].palette_index = Some(1);
    });
    rejected(&mut app, &ui, "unmapped text color", |cue| {
        cue.final_ending.as_mut().unwrap().front.texts[0].palette_index = None;
    });
    rejected(&mut app, &ui, "unbounded latched pointer", |cue| {
        cue.final_ending.as_mut().unwrap().pointer = (i32::MAX, i32::MIN);
    });
    rejected(&mut app, &ui, "foreign latched hover", |cue| {
        cue.final_ending.as_mut().unwrap().hover = Some("ending-continue".into());
    });
}

#[test]
fn final_hidden_back_retains_a_new_terminal_hover_resource_until_its_flip() {
    const HOVER: &str = "install/endfight/xtl.flc";
    let Boundary {
        mut app,
        rng,
        expected_domain,
        ..
    } = boundary(2, false);
    actor(&scene(&app), LOSS, 23);
    assert!(
        !scene(&app)
            .sprites
            .iter()
            .any(|sprite| sprite.resource_id == HOVER),
        "the actual preceding front has never drawn a card hover"
    );
    assert!(
        app.world().resource::<ImageBank>().has(HOVER),
        "normal final-combat preparation already owns the native hover object"
    );
    {
        let mut host = app.world_mut().resource_mut::<GameHost>();
        host.ui.pointer = (40, 410);
        host.ui.hover = Some("final-card-0".into());
    }
    tick(&mut app, 17);
    {
        let surfaces = cue(&app).final_ending.as_ref().unwrap();
        assert!(
            !surfaces
                .front
                .sprites
                .iter()
                .any(|sprite| sprite.resource_id == HOVER)
        );
        assert!(
            !surfaces
                .front
                .required_resources
                .iter()
                .any(|id| id == HOVER)
        );
        assert_eq!(
            sprite(surfaces.back.as_ref().unwrap(), "final-card-hover-0").resource_id,
            HOVER,
            "only the terminal back received the new mouse sample"
        );
    }
    for elapsed in [0, 829] {
        if elapsed != 0 {
            tick(&mut app, elapsed);
        }
        actor(&scene(&app), LOSS, 23);
        assert!(
            !scene(&app)
                .sprites
                .iter()
                .any(|sprite| sprite.resource_id == HOVER)
        );
        assert!(
            scene(&app).required_resources.iter().any(|id| id == HOVER),
            "the invisible back must participate in asset residency at {elapsed}ms"
        );
        assert!(app.world().resource::<ImageBank>().has(HOVER));
        assert!(!app.world().resource::<GameHost>().loading);
        barrier(&app, &expected_domain, &rng);
    }
    app.world_mut().resource_mut::<PlatformRequests>().0.clear();
    app.world_mut().resource_mut::<GameHost>().manual_frame = Some(1);
    // Deliberately bypass ready(): it would serve a late asset request and
    // conceal a loading gap exactly when the original terminal back is flipped.
    app.update();
    check(&app);
    assert!(
        !app.world().resource::<GameHost>().loading,
        "the 830ms flip needs no new loading pass"
    );
    assert!(app.world().resource::<ImageBank>().has(HOVER));
    assert!(
        !app.world()
            .resource::<PlatformRequests>()
            .0
            .iter()
            .any(|request| request.operation == "asset" && request.payload["resourceId"] == HOVER)
    );
    actor(&scene(&app), LOSS, 24);
    assert_eq!(
        sprite(&scene(&app), "final-card-hover-0").resource_id,
        HOVER
    );
    barrier(&app, &expected_domain, &rng);
    cleanup(&mut app, &expected_domain);
}

#[test]
fn final_unstarted_restore_retains_the_attack_release_in_the_last_back_buffer() {
    let Boundary {
        mut app,
        rng,
        expected_domain,
        ..
    } = boundary(2, false);
    assert_eq!(sprite(&scene(&app), "final-attack").frame, 0);
    {
        let mut host = app.world_mut().resource_mut::<GameHost>();
        host.ui.pointer = (400, 414);
        host.ui.hover = Some("final-attack".into());
        host.ui.runtime.battle_button_release_frame = Some(host.ui.runtime.frame_number + 1);
        host.send(json!({"type":"battleTick","elapsedMs":17}));
    }
    let ui = app.world().resource::<GameHost>().ui.clone();
    assert!(!cue(&app).started && cue(&app).final_ending.as_ref().unwrap().attack_released);
    load_presentation(
        &mut app,
        encoded(&expected_domain, &ui),
        true,
        "unstarted attack release",
    );
    assert!(
        app.world()
            .resource::<GameHost>()
            .ui
            .runtime
            .battle_button_release_frame
            .is_none()
    );
    tick(&mut app, 1);
    let back = cue(&app)
        .final_ending
        .as_ref()
        .unwrap()
        .back
        .as_ref()
        .unwrap();
    assert_eq!(sprite(back, "final-attack").frame, 2);
    assert_eq!(sprite(&scene(&app), "final-attack").frame, 0);
    tick(&mut app, 830);
    assert_eq!(sprite(&scene(&app), "final-attack").frame, 2);
    barrier(&app, &expected_domain, &rng);
}

#[test]
fn final_unstarted_restore_retains_the_held_terminal_cursor_after_live_input_is_cleared() {
    let Boundary {
        mut app,
        rng,
        expected_domain,
        ..
    } = boundary(2, false);
    let normal = crate::scene::Rect::new(0, 0, 24, 24);
    let held = crate::scene::Rect::new(0, 24, 24, 24);
    let front = scene(&app);
    assert_eq!(sprite(&front, "shell-cursor").source, Some(normal));
    assert_eq!(
        (
            sprite(&front, "shell-cursor").x,
            sprite(&front, "shell-cursor").y
        ),
        (40, 410)
    );
    {
        let mut host = app.world_mut().resource_mut::<GameHost>();
        // Explicit presentation/restore witness. The separate feature-enabled
        // final_cursor_input_tests exercise the real MouseButtonInput path;
        // this assignment changes no domain field, terminal frame or RNG.
        host.ui.runtime.mouse_left_down = true;
        host.ui.pointer = (105, 410);
        host.ui.hover = Some("final-card-1".into());
        assert!(
            host.ui.pressed.is_none(),
            "a disabled card has no actionable capture"
        );
        host.send(json!({"type":"battleTick","elapsedMs":17}));
    }
    assert_eq!(saved(&app), expected_domain);
    assert!(!cue(&app).started);
    let surfaces = cue(&app).final_ending.as_ref().unwrap();
    assert!(surfaces.left_down);
    assert!(surfaces.back.is_none());
    assert_eq!(sprite(&surfaces.front, "shell-cursor").source, Some(normal));
    let ui = app.world().resource::<GameHost>().ui.clone();
    let encoded_ui = json!(ui);
    assert!(
        encoded_ui["runtime"].get("mouse_left_down").is_none(),
        "raw device input is not a general saved-game field"
    );
    assert_eq!(
        encoded_ui["runtime"]["sequence"]["cues"][0]["final_ending"]["left_down"], true,
        "the accepted terminal sample belongs to this retained submission"
    );
    load_presentation(
        &mut app,
        encoded(&expected_domain, &ui),
        true,
        "unstarted held terminal cursor",
    );
    assert!(
        !app.world()
            .resource::<GameHost>()
            .ui
            .runtime
            .mouse_left_down,
        "the real loader clears process input without discarding the cue's sample"
    );
    assert!(!cue(&app).started);
    assert!(cue(&app).final_ending.as_ref().unwrap().left_down);
    assert!(cue(&app).final_ending.as_ref().unwrap().back.is_none());

    tick(&mut app, 1);
    let back = cue(&app)
        .final_ending
        .as_ref()
        .unwrap()
        .back
        .as_ref()
        .unwrap();
    assert_eq!(sprite(back, "shell-cursor").source, Some(held));
    assert_eq!(
        (
            sprite(back, "shell-cursor").x,
            sprite(back, "shell-cursor").y
        ),
        (105, 410)
    );
    assert_eq!(
        sprite(&scene(&app), "shell-cursor").source,
        Some(normal),
        "the old actual front still owns its unheld cursor during the red waits"
    );
    assert!(
        !app.world()
            .resource::<GameHost>()
            .ui
            .runtime
            .mouse_left_down,
        "preparing the saved back restores the current process sample afterward"
    );
    {
        let mut host = app.world_mut().resource_mut::<GameHost>();
        host.ui.pointer = (620, 470);
        host.ui.hover = None;
    }
    tick(&mut app, 413);
    let mut old_ui = app.world().resource::<GameHost>().ui.clone();
    let back = old_ui.runtime.sequence.as_mut().unwrap().cues[0]
        .final_ending
        .as_mut()
        .unwrap()
        .back
        .as_mut()
        .unwrap();
    back.sprites
        .iter_mut()
        .find(|sprite| sprite.id == "shell-cursor")
        .unwrap()
        .source = Some(crate::scene::Rect::new(24, 0, 24, 24));
    load_presentation(
        &mut app,
        encoded(&expected_domain, &old_ui),
        true,
        "legacy held cursor at413ms",
    );
    barrier(&app, &expected_domain, &rng);
    assert_eq!(sprite(&scene(&app), "shell-cursor").source, Some(normal));
    tick(&mut app, 417);
    actor(&scene(&app), LOSS, 24);
    let last = scene(&app);
    assert_eq!(sprite(&last, "shell-cursor").source, Some(held));
    assert_eq!(
        (
            sprite(&last, "shell-cursor").x,
            sprite(&last, "shell-cursor").y
        ),
        (105, 410)
    );
    barrier(&app, &expected_domain, &rng);
    app.world_mut()
        .resource_mut::<GameHost>()
        .ui
        .runtime
        .mouse_left_down = true;
    cleanup(&mut app, &expected_domain);
    assert!(
        !app.world()
            .resource::<GameHost>()
            .ui
            .runtime
            .mouse_left_down,
        "final-module destruction clears its transient raw input sample"
    );
}
