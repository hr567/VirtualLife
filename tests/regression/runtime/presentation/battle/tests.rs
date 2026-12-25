use super::*;
fn final_content() -> (Value, Value, Value, Value) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |path: &str| {
        serde_json::from_slice::<Value>(&virtual_life_integration::read(root.join(path)).unwrap())
            .unwrap()
    };
    (
        read("assets/manifest.json"),
        read("assets/catalog/maps.json"),
        read("assets/catalog/rules.json"),
        read("tests/fixtures/browser-final-combat.json")["state"].clone(),
    )
}
#[test]
fn final_attack_keeps_release_art_and_observes_input_while_disabled() {
    let (manifest, maps, rules, mut snapshot) = final_content();
    let content = SceneContent {
        manifest: &manifest,
        maps: &maps,
        rules: &rules,
    };
    snapshot["pending"]["state"]["combatState"] = json!(2);
    let mut ui = PresentationState {
        screen: Screen::Game,
        hover: Some("final-attack".into()),
        ..Default::default()
    };
    let assert_button = |ui: &PresentationState, expected| {
        let mut frame = SceneFrame::default();
        compose(&mut frame, &content, &snapshot, ui);
        let control = frame
            .controls
            .iter()
            .find(|control| control.id == "final-attack")
            .unwrap();
        assert!(!control.enabled && control.hover_when_disabled);
        assert_eq!(
            frame
                .sprites
                .iter()
                .find(|sprite| sprite.id == "final-attack")
                .unwrap()
                .frame,
            expected
        );
    };
    assert_button(&ui, 1);
    ui.runtime.mouse_left_down = true;
    assert_button(&ui, 2);
    ui.runtime.mouse_left_down = false;
    ui.runtime.battle_button_release_frame = Some(ui.runtime.frame_number + 1);
    super::super::update_presentation(&content, &snapshot, &mut ui, 17);
    assert_button(&ui, 2);
    super::super::update_presentation(&content, &snapshot, &mut ui, 17);
    assert_button(&ui, 1);
}
#[test]
fn final_animation_color_keys_stay_fixed_across_frames() {
    let (_, _, rules, _) = final_content();
    let rules = &rules["finalBattle"];
    for (resource, later_frame, key) in [
        ("cd/data/endfight/xmc05.flc", 39, 1),
        ("cd/data/endfight/xmb09.flc", 53, 1),
        ("cd/data/endfight/bosswin.flc", 14, 1),
        ("install/endfight/xw02.flc", 2, 30),
    ] {
        for frame in [0, later_frame] {
            let mut scene = SceneFrame::default();
            let layer = json!({
                "resource": resource, "frame": frame, "x": 0, "y": 0,
                "firstPixelTransparent": true
            });
            final_layer(&mut scene, "final-layer-1", &layer, rules, 31);
            assert_eq!(scene.sprites[0].transparent, Transparency::Index(key));
            assert_eq!(scene.sprites[0].frame, frame);
        }
    }
}

#[test]
fn final_health_draws_low_health_over_the_empty_bar() {
    let (manifest, maps, rules, mut snapshot) = final_content();
    let content = SceneContent {
        manifest: &manifest,
        maps: &maps,
        rules: &rules,
    };
    snapshot["pending"]["state"]["displayedHp"] = json!(1_082);
    snapshot["pending"]["state"]["displayedEnemyHp"] = json!(132);
    let mut frame = SceneFrame::default();
    compose(
        &mut frame,
        &content,
        &snapshot,
        &PresentationState {
            screen: Screen::Game,
            ..Default::default()
        },
    );
    for (side, width) in [(0, 13), (1, 54)] {
        let empty = frame
            .fills
            .iter()
            .find(|fill| fill.id == format!("final-hp-empty-{side}"))
            .unwrap();
        let health = frame
            .sprites
            .iter()
            .find(|sprite| sprite.id == format!("final-hp-full-{side}"))
            .unwrap();
        assert_eq!(empty.palette_index, Some(0));
        assert_eq!(health.width, Some(width));
        assert!(empty.z < health.z);
    }
}

#[test]
fn final_health_and_changes_use_the_same_captured_iteration() {
    let (manifest, maps, rules, mut snapshot) = final_content();
    let content = SceneContent {
        manifest: &manifest,
        maps: &maps,
        rules: &rules,
    };
    let state = &mut snapshot["pending"]["state"];
    state["displayedHp"] = json!(1_027);
    state["displayedEnemyHp"] = json!(125);
    state["hpTextY"] = json!(300);
    state["enemyTextY"] = json!(0);
    state["drawnCombat"] = json!({
        "powers": [0, 0],
        "hand": [],
        "health": {"playerHp": 1_082, "enemyHp": 132, "playerDelta": 200, "enemyDamage": 0}
    });

    let mut frame = SceneFrame::default();
    compose(
        &mut frame,
        &content,
        &snapshot,
        &PresentationState {
            screen: Screen::Game,
            ..Default::default()
        },
    );
    for (side, width, id, expected, y) in [
        (0, 13, "final-enemy-damage", "Hp减去0点！", 0),
        (1, 54, "final-player-damage", "Hp加上200点！", 300),
    ] {
        let bar = frame
            .sprites
            .iter()
            .find(|sprite| sprite.id == format!("final-hp-full-{side}"))
            .unwrap();
        let text = frame.texts.iter().find(|text| text.id == id).unwrap();
        assert_eq!(bar.width, Some(width));
        assert_eq!(
            (text.bounds.x, text.bounds.y, text.text.as_str()),
            (50, y, expected)
        );
        assert_eq!(text.palette_index, Some(255));
    }
}

#[test]
fn final_card_resources_are_ready_before_any_hover_or_selection() {
    let (manifest, maps, rules, mut snapshot) = final_content();
    let c = SceneContent {
        manifest: &manifest,
        maps: &maps,
        rules: &rules,
    };
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    for hovered in [None, Some("final-card-0"), Some("final-card-1"), None] {
        ui.hover = hovered.map(str::to_owned);
        snapshot["pending"]["state"]["cards"][0]["selected"] = json!(hovered.is_some());
        let mut frame = SceneFrame::default();
        compose(&mut frame, &c, &snapshot, &ui);
        for resource in ["install/endfight/xtl.flc", "install/endfight/xtb.flc"] {
            assert!(
                frame.required_resources.iter().any(|id| id == resource),
                "{hovered:?}: {resource}"
            );
        }
    }
}
#[test]
fn final_card_clocks_follow_independent_native_deadlines_and_survive_hidden_frames() {
    let (manifest, maps, rules, mut snapshot) = final_content();
    // This controlled clock test starts with its first post-tick sample at
    // 100ms; restored nonzero clocks are covered by the browser regression.
    snapshot["pending"]["state"]["clockMs"] = json!(100);
    let c = SceneContent {
        manifest: &manifest,
        maps: &maps,
        rules: &rules,
    };
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    ui.hover = Some("final-card-0".into());
    update(&c, &snapshot, &mut ui, 100);
    assert_eq!(
        ui.profile[FINAL_CARD_CLOCKS]["hover"][0]["first"], true,
        "strict > 100ms"
    );
    update(&c, &snapshot, &mut ui, 1);
    assert_eq!(ui.profile[FINAL_CARD_CLOCKS]["hover"][0]["first"], false);
    assert_eq!(
        ui.profile[FINAL_CARD_CLOCKS]["hover"][0]["frame"], 0,
        "first call keeps frame zero"
    );
    update(&c, &snapshot, &mut ui, 100);
    assert_eq!(ui.profile[FINAL_CARD_CLOCKS]["hover"][0]["frame"], 0);
    update(&c, &snapshot, &mut ui, 1);
    assert_eq!(ui.profile[FINAL_CARD_CLOCKS]["hover"][0]["frame"], 1);
    ui.hover = Some("final-card-1".into());
    update(&c, &snapshot, &mut ui, 5000);
    assert_eq!(
        ui.profile[FINAL_CARD_CLOCKS]["hover"][0]["frame"], 1,
        "hidden object retains its frame"
    );
    assert_eq!(
        ui.profile[FINAL_CARD_CLOCKS]["hover"][1]["frame"], 0,
        "new object has its own first call"
    );
    ui.hover = Some("final-card-0".into());
    update(&c, &snapshot, &mut ui, 0);
    assert_eq!(
        ui.profile[FINAL_CARD_CLOCKS]["hover"][0]["frame"], 0,
        "overdue return advances once, never catches up"
    );
    snapshot["pending"]["state"]["cards"][0]["selected"] = json!(true);
    update(&c, &snapshot, &mut ui, 0);
    assert_eq!(ui.profile[FINAL_CARD_CLOCKS]["selected"][0]["frame"], 0);
    update(&c, &snapshot, &mut ui, 86);
    assert_eq!(
        ui.profile[FINAL_CARD_CLOCKS]["selected"][0]["frame"], 1,
        "selected object uses its own 85ms deadline"
    );
    assert_eq!(ui.profile[FINAL_CARD_CLOCKS]["hover"][0]["frame"], 0);
    let saved = ui.profile[FINAL_CARD_CLOCKS].clone();
    let mut restored: PresentationState =
        serde_json::from_value(serde_json::to_value(&ui).unwrap()).unwrap();
    restored.screen = Screen::Saves;
    update(&c, &snapshot, &mut restored, 5000);
    assert_eq!(
        restored.profile[FINAL_CARD_CLOCKS], saved,
        "system pages do not advance the clocks"
    );
    restored.screen = Screen::Game;
    update(&c, &snapshot, &mut restored, 0);
    assert_eq!(
        restored.profile[FINAL_CARD_CLOCKS], saved,
        "resume does not replay paused time"
    );
    let mut frame = SceneFrame::default();
    compose(&mut frame, &c, &snapshot, &restored);
    assert_eq!(
        frame
            .sprites
            .iter()
            .find(|sp| sp.id == "final-card-selected-0")
            .unwrap()
            .frame,
        1
    );
    assert_eq!(
        frame
            .sprites
            .iter()
            .find(|sp| sp.id == "final-card-hover-0")
            .unwrap()
            .frame,
        0
    );
    snapshot["pending"] = Value::Null;
    update(&c, &snapshot, &mut restored, 0);
    assert!(restored.profile[FINAL_CARD_CLOCKS].is_null());
}
fn public_session(phase: &str) -> (virtual_life_core::GameSession, Value, Value, Value) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |name: &str| {
        serde_json::from_slice::<Value>(&virtual_life_integration::read(root.join(name)).unwrap())
            .unwrap()
    };
    let maps = read("assets/catalog/maps.json");
    let rules = read("assets/catalog/rules.json");
    let mut content = maps.clone();
    content["rules"] = rules.clone();
    for name in ["events", "questionnaires"] {
        content[name] = read(&format!("assets/catalog/{name}.json"));
    }
    let mut session = virtual_life_core::GameSession::from_content(content).unwrap();
    let fixture = read("tests/fixtures/bevy-battle-controls.json");
    let restored = session.restore(fixture["cases"][phase]["save"].as_str().unwrap());
    assert!(
        restored.ok,
        "Public battle save must restore: {:?}",
        restored.error
    );
    (session, read("assets/manifest.json"), maps, rules)
}
fn public_control(session: &mut virtual_life_core::GameSession, c: &SceneContent<'_>, id: &str) {
    let snapshot = serde_json::to_value(session.snapshot()).unwrap();
    let mut frame = SceneFrame::default();
    compose(
        &mut frame,
        c,
        &snapshot,
        &PresentationState {
            screen: Screen::Game,
            ..Default::default()
        },
    );
    let control = frame
        .controls
        .iter()
        .find(|control| control.id == id && control.enabled)
        .unwrap_or_else(|| panic!("Missing public battle control {id}"));
    let Action::Game(mut command) = control.action.clone() else {
        panic!("Battle control must dispatch a domain command")
    };
    command["seq"] = json!(0);
    let response = session.send(serde_json::from_value(command).unwrap());
    assert!(
        response.ok,
        "Control {id} must be accepted by the core: {:?}",
        response.error
    );
}
#[test]
fn ordinary_public_help_input_opens_and_closes_all_original_help_pages() {
    let (mut session, manifest, maps, rules) = public_session("playing");
    let c = SceneContent {
        manifest: &manifest,
        maps: &maps,
        rules: &rules,
    };
    public_control(&mut session, &c, "battle-help");
    let requested = serde_json::to_value(session.snapshot()).unwrap();
    assert!(b(&requested, "/pending/state/pendingHelp"));
    assert!(!b(&requested, "/pending/state/help"));
    assert!(
        session
            .frame(virtual_life_core::FrameStep { elapsed_ms: 1 })
            .ok
    );
    let snapshot = serde_json::to_value(session.snapshot()).unwrap();
    assert!(b(&snapshot, "/pending/state/help"));
    assert_eq!(n(&snapshot, "/pending/state/helpPage"), 0);
    for page in 1..=9 {
        let before = serde_json::to_value(session.snapshot()).unwrap();
        let frame = crate::presentation::compose(
            &c,
            &before,
            &PresentationState {
                screen: Screen::Game,
                ..Default::default()
            },
        );
        let illustration = frame
            .sprites
            .iter()
            .find(|sprite| sprite.id == "battle-help")
            .expect("current help illustration");
        assert_eq!(
            illustration.resource_id,
            format!("install/pm0e/hgf{page:02}.flc")
        );
        assert_eq!((illustration.x, illustration.y), (0, 0));
        public_control(&mut session, &c, "battle-help-next");
        let requested = serde_json::to_value(session.snapshot()).unwrap();
        assert!(b(&requested, "/pending/state/pendingHelpNext"));
        assert_eq!(n(&requested, "/pending/state/helpPage"), page - 1);
        assert!(
            session
                .frame(virtual_life_core::FrameStep { elapsed_ms: 1 })
                .ok
        );
        let snapshot = serde_json::to_value(session.snapshot()).unwrap();
        assert_eq!(n(&snapshot, "/pending/state/helpPage"), page);
        assert_eq!(b(&snapshot, "/pending/state/help"), page < 9);
        assert_eq!(n(&snapshot, "/pending/state/drawnHelp/page"), page - 1);
        if page < 9 {
            assert!(
                session
                    .frame(virtual_life_core::FrameStep { elapsed_ms: 1 })
                    .ok
            );
        }
    }
    assert_eq!(
        s(
            &serde_json::to_value(session.snapshot()).unwrap(),
            "/pending/game"
        ),
        "ordinary"
    );
}
#[test]
fn ordinary_public_reward_input_finishes_real_battle_rewards() {
    let (mut session, manifest, maps, rules) = public_session("reward");
    let c = SceneContent {
        manifest: &manifest,
        maps: &maps,
        rules: &rules,
    };
    let mut skipped = 0;
    for _ in 0..8 {
        let snapshot = serde_json::to_value(session.snapshot()).unwrap();
        if s(&snapshot, "/pending/game") != "ordinary"
            || s(&snapshot, "/pending/state/phase") != "reward"
        {
            break;
        }
        // Original Escape/skip is sampled only during value_phase 2,
        // after its 1600 ms introduction and before its 1500 ms outro.
        for _ in 0..3 {
            if n(
                &serde_json::to_value(session.snapshot()).unwrap(),
                "/pending/state/bonus/valuePhase",
            ) == 2
            {
                break;
            }
            let response = session.frame(virtual_life_core::FrameStep { elapsed_ms: 1601 });
            assert!(response.ok);
        }
        assert_eq!(
            n(
                &serde_json::to_value(session.snapshot()).unwrap(),
                "/pending/state/bonus/valuePhase"
            ),
            2
        );
        public_control(&mut session, &c, "battle-reward");
        skipped += 1;
        let response = session.frame(virtual_life_core::FrameStep { elapsed_ms: 16 });
        assert!(
            response.ok,
            "Reward frame must resolve: {:?}",
            response.error
        );
        assert_eq!(
            n(
                &serde_json::to_value(session.snapshot()).unwrap(),
                "/pending/state/bonus/valuePhase"
            ),
            3
        );
        let response = session.frame(virtual_life_core::FrameStep { elapsed_ms: 1501 });
        assert!(response.ok);
    }
    let snapshot = serde_json::to_value(session.snapshot()).unwrap();
    assert!(skipped > 0);
    assert!(
        s(&snapshot, "/pending/game") != "ordinary"
            || s(&snapshot, "/pending/state/phase") != "reward",
        "All original reward panels must complete after their public skip input"
    );
}
#[test]
fn ordinary_attack_respects_original_cooldown_and_selected_cards() {
    let mut state = json!({"phase":"playing","selected":[true],"playerCooldown":2,"playerTenths":30,"playerSeconds":3});
    assert!(attack_ready(&state));
    state["playerTenths"] = json!(20);
    assert!(!attack_ready(&state));
    state["playerTenths"] = json!(30);
    state["enemyAttacking"] = json!(true);
    assert!(!attack_ready(&state));
    state["enemyAttacking"] = json!(false);
    state["selected"] = json!([false]);
    assert!(!attack_ready(&state));
}
#[test]
fn ordinary_attack_button_visibility_and_input_match_original_x86() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../../fixtures/original-battle-button.json"
    ))
    .unwrap();
    let (session, manifest, maps, rules) = public_session("playing");
    let base = serde_json::to_value(session.snapshot()).unwrap();
    let c = SceneContent {
        manifest: &manifest,
        maps: &maps,
        rules: &rules,
    };
    for case in fixture["cases"].as_array().unwrap() {
        let mut snapshot = base.clone();
        snapshot["pending"]["state"]
            .as_object_mut()
            .unwrap()
            .extend(case["state"].as_object().unwrap().clone());
        let st = &snapshot["pending"]["state"];
        let visible = case["buttonVisible"].as_bool().unwrap();
        let accepted = case["attackAccepted"].as_bool().unwrap();
        let name = case["name"].as_str().unwrap();
        for (hovered, pressed, expected_frame) in
            [(false, false, 0), (true, false, 1), (true, true, 2)]
        {
            let ui = PresentationState {
                screen: Screen::Game,
                hover: hovered.then(|| "battle-attack".into()),
                pressed: pressed.then(|| "battle-attack".into()),
                ..Default::default()
            };
            let mut frame = SceneFrame::default();
            compose(&mut frame, &c, &snapshot, &ui);
            let sprite = frame.sprites.iter().find(|sp| sp.id == "battle-attack");
            assert_eq!(sprite.is_some(), visible, "{name}: button visibility");
            let control = frame.controls.iter().find(|ctl| ctl.id == "battle-attack");
            assert_eq!(control.is_some(), visible, "{name}: pointer hitbox");
            if let (Some(sprite), Some(control)) = (sprite, control) {
                assert_eq!(
                    sprite.frame, expected_frame,
                    "{name}: native pointer feedback"
                );
                assert!(control.enabled, "{name}: ineffective clicks still animate");
                assert_eq!(
                    control.action,
                    if accepted {
                        game("battleAction", "attack", None)
                    } else {
                        Action::Noop
                    },
                    "{name}: actual attack dispatch"
                );
            }
        }
        let mut core: virtual_life_core::battle::BattleGame =
            serde_json::from_value(st.clone()).unwrap();
        assert_eq!(core.can_attack(), accepted, "{name}: core guard");
        assert_eq!(
            core.attack().is_ok(),
            accepted,
            "{name}: core rejects unavailable attacks"
        );
    }
}
#[test]
fn original_door_animation_has_no_skip_hitbox() {
    let rules = json!({"battle":{"rendering":{"versusDoors":[{"resource":"left.bmp","width":412,"height":480},{"resource":"right.bmp","width":412,"height":480}],"sounds":{}}}});
    let content = SceneContent {
        manifest: &Value::Null,
        maps: &Value::Null,
        rules: &rules,
    };
    let state = json!({"showOpening":true,"openingLeftX":-396,"openingRightX":624});
    let mut frame = SceneFrame::default();
    ordinary(
        &mut frame,
        &content,
        &Value::Null,
        &state,
        &PresentationState::default(),
    );
    assert!(frame.controls.is_empty());
    assert_eq!(frame.sprites[0].x, -396);
    assert_eq!(frame.sprites[1].x, 624);
    assert_eq!(frame.palette, Some("left.bmp".into()));
}
#[test]
fn ordinary_sound_stops_resolve_the_same_original_voice() {
    let state = json!({"input":{"sex":0,"stage":1},"enemy":0,"sounds":["playerWeak"],"soundStops":["playerWeak"]});
    let rules =
        json!({"battle":{"rendering":{"sounds":{"playerVoices":[["weak.wav","strong.wav"]]}}}});
    let content = SceneContent {
        manifest: &Value::Null,
        maps: &Value::Null,
        rules: &rules,
    };
    let (plays, stops) = native_audio(
        &content,
        &json!({"pending":{"kind":"battle","game":"ordinary","state":state}}),
        &Value::Null,
    );
    assert_eq!(
        plays,
        vec![("battle-cue-playerWeak".into(), "weak.wav".into())]
    );
    assert_eq!(stops, vec!["battle-cue-playerWeak"]);
}
#[test]
fn final_shop_controls_keep_original_buy_and_sell_coordinates() {
    let mut frame = SceneFrame::default();
    let rules = json!({"resourcesByAddress":{"0x004960bc":{"resource":"start.bmp","width":52,"height":177}},"shopCardPositions":[[10,20]],"heldShopPositions":[[50,60]]});
    final_controls(
        &mut frame,
        &json!({"phase":"shop","shopSelectedBuy":2,"items":[1],"itemScroll":0}),
        &rules,
        &PresentationState::default(),
        true,
    );
    assert!(frame.sampled_mouse_release);
    let offered = frame
        .controls
        .iter()
        .find(|control| control.id == "final-buy-0")
        .unwrap();
    assert_eq!(offered.bounds, Rect::new(10, 20, 48, 48));
    assert!(offered.native_mouse);
    let confirmation = frame
        .controls
        .iter()
        .find(|control| control.id == "final-trade-confirm")
        .unwrap();
    assert_eq!(confirmation.bounds, Rect::new(393, 423, 59, 25));
    assert_eq!(confirmation.action, game("battleAction", "buy", Some(2)));
    let held = frame
        .controls
        .iter()
        .find(|control| control.id == "final-item-0")
        .unwrap();
    assert_eq!(held.bounds, Rect::new(50, 60, 21, 25));
    assert!(held.native_mouse);
    for (selected, draw, cancel_frame) in [
        (Some(0), "hidden", None),
        (Some(0), "idle", Some(0)),
        (None, "cancelPressed", Some(2)),
        (None, "hidden", None),
    ] {
        let mut frame = SceneFrame::default();
        final_controls(
            &mut frame,
            &json!({
                "phase":"shop","shopSelectedSell":selected,"items":[1],"drawnShopTrade":draw,
            }),
            &rules,
            &PresentationState::default(),
            true,
        );
        let cancel_art = frame
            .sprites
            .iter()
            .find(|sprite| sprite.id == "final-trade-cancel");
        assert_eq!(cancel_art.map(|sprite| sprite.frame), cancel_frame);
        if let Some(cancel_art) = cancel_art {
            assert_eq!(cancel_art.index_map, [[163, 200]]);
        }
        assert_eq!(
            frame
                .controls
                .iter()
                .any(|control| control.id == "final-trade-cancel"),
            selected.is_some()
        );
    }
}
