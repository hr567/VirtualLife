//! Cross-effect regressions: the input order is observed from public gameplay,
//! while these tests exercise the actual app clock/composer and saved queue.
use super::*;
use std::collections::VecDeque;

fn playing() -> PresentationState {
    PresentationState {
        screen: Screen::Game,
        ..Default::default()
    }
}

fn map_sound(frame: &SceneFrame) -> &SceneSound {
    let sounds = frame
        .sounds
        .iter()
        .filter(|sound| sound.id == "map-music")
        .collect::<Vec<_>>();
    assert_eq!(sounds.len(), 1);
    sounds[0]
}

#[test]
fn public_new_life_waits_for_its_ingress_before_starting_map_music() {
    use virtual_life_core::{GameCommand, GameSession};
    let c = content();
    let mut catalog = c.maps.clone();
    catalog["rules"] = c.rules.clone();
    for name in ["events", "questionnaires"] {
        catalog[name] = serde_json::from_slice::<Value>(
            &virtual_life_integration::read(root().join(format!("assets/catalog/{name}.json")))
                .unwrap(),
        )
        .unwrap();
    }
    let mut session = GameSession::from_content(catalog).unwrap();
    let before = serde_json::to_value(session.snapshot()).unwrap();
    let response = session.send(GameCommand::NewGame {
        seq: 0,
        seed: 1,
        length_preset: None,
        profile: serde_json::from_value(json!({"name":"回归","sex":"male","birthMonth":1,
            "birthDay":1,"bloodType":"A"}))
        .unwrap(),
    });
    assert!(response.ok);
    let response = serde_json::to_value(response).unwrap();
    let next = &response["snapshot"];
    let mut ui = playing();
    accept_response(
        &c,
        &before,
        next,
        response["events"].as_array().unwrap(),
        &mut ui,
    );
    assert_eq!(
        ui.runtime.sequence.as_ref().unwrap().cues[0].kind,
        "light-enter"
    );
    let mut frames = 0;
    while ui.runtime.sequence.as_ref().unwrap().cues[0].kind == "light-enter" {
        let frame = compose(&c, next, &ui);
        let music = map_sound(&frame);
        assert_eq!(music.resource_id, "cd/data/music/park.wav");
        assert!(
            music.paused,
            "00414870 calls light-enter before Play(map music)"
        );
        assert_eq!(music.restart_serial, 1);
        assert_eq!(music.position_ms, None);
        update_presentation(&c, next, &mut ui, 100);
        frames += 1;
        assert!(frames < 100);
    }
    let map = compose(&c, next, &ui);
    assert_eq!(map.submission, Some(NEW_GAME_MAP_FRONT));
    assert!(map.controls.is_empty());
    assert!(map_sound(&map).paused);
    finish_new_game_guide_submission(&map, &mut ui);

    for resource in ["install/help/pm0a01.flc", "install/help/pm0a02.flc"] {
        let page = compose(&c, next, &ui);
        assert_eq!(page.controls.len(), 1);
        assert_eq!(page.controls[0].id, "new-game-guide-continue");
        assert!(
            page.sprites
                .iter()
                .any(|sprite| sprite.resource_id == resource)
        );
        assert!(map_sound(&page).paused);
        update_presentation(&c, next, &mut ui, 1_000);
        finish_new_game_guide_submission(&page, &mut ui);
        assert!(
            compose(&c, next, &ui)
                .sprites
                .iter()
                .any(|sprite| sprite.resource_id == resource)
        );
        ui.runtime.new_game_guide_input.requested = true;
        let page = compose(&c, next, &ui);
        assert_eq!(page.submission, Some(NEW_GAME_GUIDE_END));
        finish_new_game_guide_submission(&page, &mut ui);
    }

    let game = compose(&c, next, &ui);
    assert!(!sequence_active(&ui));
    assert!(!map_sound(&game).paused);
    assert_eq!(map_sound(&game).restart_serial, 1);
}

#[test]
fn final_landing_stops_map_music_across_spirit_n1_and_turn_tail_but_manual_letter_keeps_it() {
    let c = content();
    let mut before = fixture("controlled-dice");
    before["phase"] = json!("playing");
    before["pending"] = Value::Null;
    before["mapId"] = json!("study");
    before["tileId"] = json!(0);
    before["mapFacing"] = json!(0);
    before["life"]["stage"] = json!(3);
    before["life"]["traveling"] = json!(false);
    let mut waiting = before.clone();
    waiting["phase"] = json!("event");
    waiting["pending"] = json!({"kind":"choice","spirit":0,"options":[{"index":0,"text":"继续"}]});
    waiting["spirits"]["active"] = json!(0);
    let mut ui = playing();
    accept_response(
        &c,
        &before,
        &waiting,
        &[
            json!({"type":"diceRolled","rolled":1}),
            json!({"type":"moved","landed":true,"fromTileId":0,"tiles":[0],"context":before}),
            json!({"type":"spiritAttached","spiritId":0,"afterContext":waiting}),
        ],
        &mut ui,
    );
    while let Some(cue) = ui
        .runtime
        .sequence
        .as_ref()
        .and_then(|queue| queue.cues.front())
    {
        let frame = compose(&c, &waiting, &ui);
        assert_eq!(
            map_sound(&frame).paused,
            cue.kind != "motion",
            "{}",
            cue.kind
        );
        advance_sequence(&mut ui);
    }
    assert!(ui.runtime.map_music_stopped);
    let description = compose(&c, &waiting, &ui);
    assert!(
        description
            .sprites
            .iter()
            .any(|sprite| sprite.id == "spirit-description")
    );
    assert!(map_sound(&description).paused);
    let identity = (
        map_sound(&description).resource_id.clone(),
        map_sound(&description).restart_serial,
    );
    let mut ui: PresentationState =
        serde_json::from_value(serde_json::to_value(ui).unwrap()).unwrap();
    let mut dialogue = waiting.clone();
    dialogue["pending"] = json!({"kind":"dialogue","text":"测试"});
    dialogue["scene"] = json!({"backgroundResource":"install/bmp/bg253.bmp"});
    accept_response(
        &c,
        &waiting,
        &dialogue,
        &[
            json!({"type":"spiritEncounterFinished","spiritId":0,"context":waiting}),
            json!({"type":"eventSceneEntered","context":waiting}),
        ],
        &mut ui,
    );
    while sequence_active(&ui) {
        assert!(map_sound(&compose(&c, &dialogue, &ui)).paused);
        advance_sequence(&mut ui);
    }
    assert!(
        map_sound(&compose(&c, &dialogue, &ui)).paused,
        "the stopped map player must survive underneath N1's own audio"
    );
    let mut after = before.clone();
    after["life"]["profession"] = json!(1);
    accept_response(
        &c,
        &dialogue,
        &after,
        &[
            json!({"type":"eventSceneLeft","context":before}),
            json!({"type":"spiritDeparted","spiritId":0,"context":before}),
            json!({"type":"experienceLevelChanged","beforeLevel":1,"afterLevel":2,"context":before}),
            json!({"type":"careerChanged","beforeCareer":0,"afterCareer":1,"beforeContext":before,"afterContext":after}),
            json!({"type":"lowHpWarning","context":after}),
            json!({"type":"turnCompleted"}),
            json!({"type":"birthday","resource":"install/bmp/jm01.bmp","context":after}),
            json!({"type":"lifeNotice","index":0,"context":after}),
        ],
        &mut ui,
    );
    let mut kinds = Vec::new();
    while let Some(cue) = ui
        .runtime
        .sequence
        .as_ref()
        .and_then(|queue| queue.cues.front())
    {
        kinds.push(cue.kind.clone());
        let frame = compose(&c, &after, &ui);
        let music = map_sound(&frame);
        assert!(
            music.paused,
            "{} must not overtake the native map Play",
            cue.kind
        );
        assert_eq!(
            (&music.resource_id, music.restart_serial),
            (&identity.0, identity.1)
        );
        assert_eq!(
            music.position_ms, None,
            "Stop/Play retains the native cursor"
        );
        advance_sequence(&mut ui);
    }
    assert!(kinds.iter().any(|kind| kind == "level-change"));
    assert!(kinds.iter().any(|kind| kind == "career-transformation"));
    assert!(kinds.iter().any(|kind| kind == "birthday"));
    assert!(!map_sound(&compose(&c, &after, &ui)).paused);
    after["missionLetter"] = json!({"text":"任务","remainingTurns":4});
    start_mission_letter(&mut ui, &after, true);
    while sequence_active(&ui) {
        assert!(
            !map_sound(&compose(&c, &after, &ui)).paused,
            "004157d0 re-reads a letter without stopping map music"
        );
        advance_sequence(&mut ui);
    }
}

#[test]
fn travel_music_follows_the_visible_map_in_game_system_pages_and_return_cues() {
    let c = content();
    let mut snapshot = fixture("controlled-dice");
    snapshot["pending"] = Value::Null;
    snapshot["life"]["stage"] = json!(6);
    snapshot["life"]["traveling"] = json!(true);
    snapshot["tileId"] = json!(0);
    // Original executable table 004771d4, independent of the adult stage track.
    for (map_id, resource) in [
        ("desert", "cd/data/music/desert.wav"),
        ("play", "cd/data/music/play.wav"),
        ("business", "cd/data/music/business.wav"),
        ("acient", "cd/data/music/acient.wav"),
    ] {
        snapshot["mapId"] = json!(map_id);
        let mut ui = playing();
        for screen in [
            Screen::Game,
            Screen::Help,
            Screen::MapOverview,
            Screen::Options,
            Screen::Saves,
        ] {
            ui.screen = screen;
            ui.saves.parent_return = Screen::Game;
            let frame = compose(&c, &snapshot, &ui);
            let music = frame
                .sounds
                .iter()
                .filter(|sound| sound.id == "map-music")
                .collect::<Vec<_>>();
            assert_eq!(music.len(), 1, "{map_id}: {screen:?}");
            assert_eq!(music[0].resource_id, resource, "{screen:?}");
            assert!(music[0].looped);
            assert_eq!(music[0].restart_serial, 0);
        }
        ui.screen = Screen::Game;
        for pending in ["status", "inventory"] {
            let mut panel = snapshot.clone();
            panel["pending"] = json!({"kind":pending});
            assert_eq!(
                compose(&c, &panel, &ui)
                    .sounds
                    .iter()
                    .find(|sound| sound.id == "map-music")
                    .unwrap()
                    .resource_id,
                resource
            );
        }
        let mut returned = snapshot.clone();
        returned["mapId"] = json!("social");
        returned["life"]["traveling"] = json!(false);
        accept_response(
            &c,
            &snapshot,
            &returned,
            &[json!({"type":"travelEnded","beforeContext":snapshot,"afterContext":returned})],
            &mut ui,
        );
        // Travel reloads do not invent either light-column transition.
        assert!(!sequence_active(&ui));
        assert_eq!(
            compose(&c, &returned, &ui)
                .sounds
                .iter()
                .find(|sound| sound.id == "map-music")
                .unwrap()
                .resource_id,
            "cd/data/music/social.wav"
        );
    }
}

#[test]
fn landed_payroll_keeps_music_stopped_through_rank_salary_and_mastery_then_restores_it() {
    let c = content();
    // Public replay: social 103 -> 98 with die=1, then the active spirit's
    // lottery finishes and emits payday(landed=true). Die=8 passes this tile.
    let before = json!({"lastSeq":15897,"phase":"playing","mapId":"social","tileId":98,
        "player":{"name":"流程回归","sex":"female"},"stats":{"money":14591},
        "life":{"stage":6,"profession":4,"professionLevel":1,"lifeLevel":1},"pending":null});
    for landed in [false, true] {
        for (previous_level, level, mastered) in
            [(1, 1, false), (1, 2, false), (2, 1, false), (4, 5, true)]
        {
            let mut after = before.clone();
            after["lastSeq"] = json!(15898);
            after["stats"]["money"] = json!(15491);
            after["life"]["professionLevel"] = json!(level);
            let mut ui = playing();
            accept_response(
                &c,
                &before,
                &after,
                &[
                    json!({"type":"payday","career":4,"landed":landed,"beforeContext":before,"afterContext":after,
                    "outcome":{"previousLevel":previous_level,"level":level,"mastered":mastered,
                        "salary":900,"spouseSalary":0,"total":900}}),
                ],
                &mut ui,
            );
            // Saved presentation queues must retain the landing distinction.
            let mut ui: PresentationState =
                serde_json::from_value(serde_json::to_value(ui).unwrap()).unwrap();
            assert!(valid_sequence(&ui));
            let mut seen_mastery = false;
            while let Some(cue) = ui
                .runtime
                .sequence
                .as_ref()
                .and_then(|queue| queue.cues.front())
            {
                seen_mastery |= cue.kind == "mastered";
                let frame = compose(&c, &after, &ui);
                assert_eq!(
                    frame
                        .sounds
                        .iter()
                        .find(|sound| sound.id == "map-music")
                        .unwrap()
                        .paused,
                    landed,
                    "landed={landed}, rank={previous_level}->{level}, cue={}",
                    cue.kind
                );
                let (id, resource) = if cue.kind == "mastered" || cue.data["mode"] == 1 {
                    ("payroll-levelup", "install/wav/levelup.wav")
                } else if cue.data["mode"] == 2 {
                    ("payroll-demotion-sound", "install/wav/life_low.wav")
                } else {
                    ("payroll-sound", "install/wav/money.wav")
                };
                assert!(frame.sounds.iter().any(|sound| sound.id == id
                    && sound.resource_id == resource
                    && sound.preserve_cursor));
                advance_sequence(&mut ui);
            }
            assert_eq!(seen_mastery, mastered);
            let settled = compose(&c, &after, &ui);
            assert_eq!(
                settled
                    .sounds
                    .iter()
                    .find(|sound| sound.id == "map-music")
                    .unwrap()
                    .resource_id,
                "cd/data/music/social.wav"
            );
            assert!(
                !settled
                    .sounds
                    .iter()
                    .find(|sound| sound.id == "map-music")
                    .unwrap()
                    .paused
            );
        }
    }
}

#[test]
fn passing_payday_stops_at_its_tile_then_resumes_with_the_paid_snapshot() {
    let c = content();
    // Public social-map replay: 103 -> salary 98 -> 94,99,104,109,114,119,123.
    // 004159a0 calls 00423780(0) between those two movement segments.
    let previous = json!({"lastSeq":15863,"revision":100,"phase":"playing",
        "mapId":"social","tileId":103,"mapFacing":2,"turn":32,
        "player":{"name":"流程回归","sex":"female"},
        "stats":{"money":14591,"hp":100,"maxHp":100,"experience":140},
        "life":{"stage":6,"profession":4,"professionLevel":1,"lifeLevel":1,"year":2022},
        "spirits":{"active":null,"positions":[]},
        "mapDecorations":{"loadSerial":3,"delaysMs":[6000,9000,6000,8000]},"pending":null});
    let mut before = previous.clone();
    before["tileId"] = json!(98);
    let mut after = before.clone();
    after["stats"]["money"] = json!(15491);
    let mut next = after.clone();
    next["lastSeq"] = json!(15864);
    next["tileId"] = json!(123);
    next["mapFacing"] = json!(3);
    let effects = [
        json!({"type":"diceRolled","rolled":8,"fromTileId":103,
            "plannedTiles":[98,94,99,104,109,114,119,123]}),
        json!({"type":"moved","fromTileId":103,"fromFacing":2,"facing":2,"tiles":[98],"context":previous}),
        json!({"type":"payday","career":4,"landed":false,"beforeContext":before,"afterContext":after,
            "outcome":{"previousLevel":1,"level":1,"mastered":false,"salary":900,"spouseSalary":0,"total":900}}),
        json!({"type":"moved","fromTileId":98,"fromFacing":2,"facing":3,"tiles":[94,99,104,109,114,119,123],"context":after}),
    ];
    let mut ui = playing();
    accept_response(&c, &previous, &next, &effects, &mut ui);
    assert!(
        ui.runtime.motion.is_none(),
        "new movement has only one ordered owner"
    );
    let queue = &ui.runtime.sequence.as_ref().unwrap().cues;
    assert_eq!(
        queue
            .iter()
            .map(|cue| cue.kind.as_str())
            .collect::<Vec<_>>(),
        ["motion", "motion", "payroll", "payroll-return", "motion"]
    );
    assert_eq!(queue[2].data["snapshot"]["tileId"], 98);
    assert_eq!(queue[2].data["snapshot"]["stats"]["money"], 15491);
    assert_eq!(
        queue[4].motion.as_ref().unwrap().snapshot["stats"]["money"],
        15491
    );
    assert!(
        queue[4]
            .motion
            .as_ref()
            .unwrap()
            .frames
            .iter()
            .any(|pose| !pose.walking && pose.actor_resource.is_some())
    );

    let mut restored = None;
    let mut visited = Vec::new();
    let mut seen_turn = false;
    for _ in 0..1200 {
        let Some(cue) = ui.runtime.sequence.as_ref().and_then(|q| q.cues.front()) else {
            break;
        };
        let label = if let Some(motion) = &cue.motion {
            if motion.frames[0].die.is_some() {
                "dice"
            } else if motion.snapshot["tileId"] == 103 {
                "approach"
            } else {
                "continue"
            }
        } else {
            cue.kind.as_str()
        };
        if visited.last().map(String::as_str) != Some(label) {
            visited.push(label.to_owned());
        }
        let frame = compose(&c, &next, &ui);
        assert!(frame.sounds.iter().any(|sound| sound.id == "map-music"
            && sound.resource_id == "cd/data/music/social.wav"
            && !sound.paused));
        if let Some(motion) = motion(&ui) {
            let pose = &motion.frames[motion.cursor];
            if pose.actor_resource.is_some() {
                assert!(frame.sounds.iter().any(|sound| sound.id == "map-walking"
                    && sound.looped
                    && sound.restart_serial == 0));
                seen_turn |= !pose.walking;
            }
        } else if cue.kind == "payroll-return" {
            assert_eq!(frame.submission, Some(PAYROLL_PASSED_MAP));
            assert_eq!(
                frame
                    .texts
                    .iter()
                    .find(|text| text.id == "money")
                    .unwrap()
                    .text,
                "15491"
            );
            assert_eq!(
                frame
                    .sprites
                    .iter()
                    .find(|sprite| sprite.id == "map-player")
                    .unwrap()
                    .frame,
                23
            );
            assert!(!frame.sounds.iter().any(|sound| sound.id == "map-walking"));
        } else {
            assert!(!frame.sounds.iter().any(|sound| sound.id == "map-walking"));
            let panel_visible = s(&cue.data["steps"][cue.frame as usize], "/kind") != "animation";
            assert_eq!(
                frame
                    .texts
                    .iter()
                    .any(|text| text.id == "payroll-value-0" && text.text == "900"),
                panel_visible
            );
            let mut expected = SceneFrame::default();
            map::compose(&mut expected, &c, &after, &ui);
            // The original nine-slot cache need not contain tile (0,0).
            // Compare every resident terrain surface at the paid position.
            let terrain = |frame: &SceneFrame| {
                frame
                    .sprites
                    .iter()
                    .filter(|sprite| {
                        sprite
                            .id
                            .strip_prefix("map-")
                            .is_some_and(|id| id.parse::<usize>().is_ok())
                    })
                    .map(|sprite| (sprite.id.clone(), sprite.x, sprite.y))
                    .collect::<Vec<_>>()
            };
            let expected_map = terrain(&expected);
            assert!(!expected_map.is_empty());
            assert_eq!(terrain(&frame), expected_map);
            if restored.is_none() {
                restored = Some(
                    serde_json::from_value::<PresentationState>(serde_json::to_value(&ui).unwrap())
                        .unwrap(),
                );
            }
        }
        if let Some(restored) = &restored {
            assert_eq!(
                serde_json::to_value(&restored.runtime.sequence).unwrap(),
                serde_json::to_value(&ui.runtime.sequence).unwrap()
            );
        }
        finish_payroll_return(&frame, &mut ui);
        if let Some(restored) = &mut restored {
            finish_payroll_return(&frame, restored);
        }
        update_presentation(&c, &next, &mut ui, 32);
        if let Some(restored) = &mut restored {
            update_presentation(&c, &next, restored, 32);
        }
    }
    assert_eq!(
        visited,
        ["dice", "approach", "payroll", "payroll-return", "continue"]
    );
    assert!(seen_turn);
    assert!(!sequence_active(&ui));
    assert!(!sequence_active(restored.as_ref().unwrap()));
}

#[test]
fn old_motion_capture_migrates_once_ahead_of_its_waiting_notice() {
    let c = content();
    let snapshot = fixture("controlled-dice");
    let mut ui = playing();
    events::accept(
        &c,
        &snapshot,
        &snapshot,
        &[json!({"type":"birthday","resource":"install/bmp/jm01.bmp"})],
        &mut ui,
    );
    ui.runtime.motion = Some(MotionSequence {
        snapshot: snapshot.clone(),
        started: true,
        cursor: 0,
        frames: vec![MotionPose::default(), MotionPose::default()],
        ..Default::default()
    });
    let mut legacy = serde_json::to_value(&ui).unwrap();
    legacy["runtime"]["map"]
        .as_object_mut()
        .unwrap()
        .remove("last_draw_clock");
    let mut restored: PresentationState = serde_json::from_value(legacy).unwrap();
    update_presentation(&c, &snapshot, &mut restored, 16);
    assert!(restored.runtime.motion.is_none());
    assert_eq!(motion(&restored).unwrap().cursor, 1);
    assert_eq!(
        restored
            .runtime
            .sequence
            .as_ref()
            .unwrap()
            .cues
            .iter()
            .map(|cue| cue.kind.as_str())
            .collect::<Vec<_>>(),
        ["motion", "birthday"]
    );
    let saved = serde_json::to_value(&restored).unwrap();
    assert!(saved["runtime"].get("motion").is_none());
    assert!(valid_sequence(&restored));
    let mut roundtrip: PresentationState = serde_json::from_value(saved).unwrap();
    update_presentation(&c, &snapshot, &mut roundtrip, 16);
    assert_eq!(
        roundtrip.runtime.sequence.as_ref().unwrap().cues[0].kind,
        "birthday"
    );
    assert_eq!(roundtrip.runtime.sequence.as_ref().unwrap().cues.len(), 1);
    advance_sequence(&mut roundtrip);
    assert!(!sequence_active(&roundtrip));
}

fn clock_fixture() -> (Value, Value, Value) {
    let manifest = json!({"resources":{"cd/data/map/test/art.flc":{"sha256":"a"}},
        "objects":[{"sha256":"a","media":{"frames":5,"width":20,"height":20,"speedRaw":100}}]});
    let maps = json!({"maps":[{"id":"test","sourceResource":"cd/data/map/test/test.mmi",
        "chips":[{"row":0,"column":0}],"chipOrigin":{"x":320,"y":245},"chipSize":{"width":0,"height":0},
        "legacySections":{"Spirit_0":{"File":"art.flc","Pos":{"signed":[10,10]},"Speed":{"signed":[10]},"Repeat":{"signed":[1]}},
            "PalCycling_0":{"FirstColor":{"signed":[5]},"LastColor":{"signed":[7]},"Type":{"signed":[0]},"Speed":{"signed":[10]}}}}]});
    let snapshot = json!({"phase":"playing","mapId":"test","tileId":0,"pending":null,
        "player":{"sex":"male"},"life":{"stage":3,"profession":-1},"stats":{"hp":100,"maxHp":100},
        "spirits":{"active":1,"positions":[{"row":0,"column":0},{"row":1,"column":1}]},
        "mapDecorations":{"loadSerial":1,"delaysMs":[5000]}});
    (manifest, maps, snapshot)
}

#[test]
fn rolling_into_an_event_keeps_decoration_and_palette_cycle_timing() {
    let (mut manifest, maps, snapshot) = clock_fixture();
    manifest["resources"]["install/ani/pm06a15.flc"] = json!({"sha256":"dice"});
    manifest["objects"]
        .as_array_mut()
        .unwrap()
        .push(json!({"sha256":"dice","media":{"frames":5}}));
    let c = SceneContent {
        manifest: &manifest,
        maps: &maps,
        rules: &Value::Null,
    };
    let mut ui = playing();
    update_presentation(&c, &snapshot, &mut ui, 0);
    let idle = compose(&c, &snapshot, &ui);
    let mut event = snapshot.clone();
    event["pending"] = json!({"kind":"dialogue"});
    accept_response(
        &c,
        &snapshot,
        &event,
        &[json!({"type":"diceRolled","rolled":1})],
        &mut ui,
    );
    assert!(motion(&ui).unwrap().next_pending);

    update_presentation(&c, &event, &mut ui, 100);
    let boundary = compose(&c, &event, &ui);
    assert_eq!(boundary.palette_overrides, idle.palette_overrides);
    assert_eq!(ui.runtime.map.decorations[0].displayed_frame, 0);

    update_presentation(&c, &event, &mut ui, 1);
    let rotated = compose(&c, &event, &ui);
    assert_eq!(ui.runtime.map.decorations[0].displayed_frame, 1);
    assert_ne!(rotated.palette_overrides, idle.palette_overrides);

    update_presentation(&c, &event, &mut ui, 1);
    let following = compose(&c, &event, &ui);
    assert_eq!(following.palette_overrides, rotated.palette_overrides);
}

#[test]
fn notices_and_spirit_descriptions_redraw_map_but_zoom_and_level_waits_do_not() {
    let (manifest, maps, snapshot) = clock_fixture();
    let c = SceneContent {
        manifest: &manifest,
        maps: &maps,
        rules: &Value::Null,
    };
    let mut ui = playing();
    update_presentation(&c, &snapshot, &mut ui, 16);
    let before = ui.runtime.map.clone();
    accept_response(
        &c,
        &snapshot,
        &snapshot,
        &[json!({"type":"birthday","resource":"install/bmp/jm01.bmp"})],
        &mut ui,
    );
    update_presentation(&c, &snapshot, &mut ui, 101);
    assert_ne!(
        ui.runtime.map.decorations[0].displayed_frame,
        before.decorations[0].displayed_frame
    );
    assert_ne!(ui.runtime.map.cycles[0].mapping, before.cycles[0].mapping);
    assert!(ui.runtime.map.spirit_frame(0, 0) > before.spirit_frame(0, 0));
    advance_sequence(&mut ui);
    let mut description = snapshot.clone();
    description["pending"] = json!({"kind":"choice","spirit":1});
    let before = (
        ui.runtime.map.spirit_frame(0, 0),
        ui.runtime.map.spirit_frame(1, 0),
    );
    update_presentation(&c, &description, &mut ui, 101);
    assert!(ui.runtime.map.spirit_frame(0, 0) > before.0);
    assert_eq!(ui.runtime.map.spirit_frame(1, 0), before.1);

    accept_response(
        &c,
        &snapshot,
        &snapshot,
        &[json!({"type":"eventSceneEntered","context":snapshot})],
        &mut ui,
    );
    update_presentation(&c, &snapshot, &mut ui, 16);
    let frozen = ui.runtime.map.clone();
    let captured = serde_json::to_value(&ui.runtime.event_map_frame).unwrap();
    for _ in 0..4 {
        update_presentation(&c, &snapshot, &mut ui, 101);
    }
    assert_eq!(
        ui.runtime.map.decorations[0].displayed_frame,
        frozen.decorations[0].displayed_frame
    );
    assert_eq!(ui.runtime.map.cycles[0].mapping, frozen.cycles[0].mapping);
    assert_eq!(ui.runtime.map.spirit_animations, frozen.spirit_animations);
    assert_eq!(
        serde_json::to_value(&ui.runtime.event_map_frame).unwrap(),
        captured
    );
    advance_sequence(&mut ui);

    accept_response(
        &c,
        &snapshot,
        &snapshot,
        &[
            json!({"type":"experienceLevelChanged","beforeLevel":1,"afterLevel":2,"context":snapshot}),
        ],
        &mut ui,
    );
    for _ in 0..25 {
        update_presentation(&c, &snapshot, &mut ui, 11);
    }
    assert_eq!(ui.runtime.sequence.as_ref().unwrap().cues[0].frame, 24);
    let held = ui.runtime.map.clone();
    for _ in 0..9 {
        update_presentation(&c, &snapshot, &mut ui, 100);
    }
    assert_eq!(
        ui.runtime.map.decorations[0].displayed_frame,
        held.decorations[0].displayed_frame
    );
    assert_eq!(ui.runtime.map.cycles[0].mapping, held.cycles[0].mapping);
    assert_eq!(ui.runtime.map.spirit_animations, held.spirit_animations);
}

#[test]
fn career_change_keeps_the_walk_pose_from_the_saved_event_front() {
    let c = content();
    let mut ui = playing();
    let start = json!({"mapId":"social","tileId":84,"mapFacing":3,"lastSeq":1,
        "player":{"sex":"male"},"life":{"stage":6,"profession":4},"stats":{"maxHp":100}});
    let mut landed = start.clone();
    landed["tileId"] = json!(87);
    landed["lastSeq"] = json!(2);
    accept_response(
        &c,
        &start,
        &landed,
        &[
            json!({"type":"moved","fromTileId":84,"tiles":[87],"landed":true,"facing":3,"context":start}),
            json!({"type":"eventSceneEntered","context":landed}),
        ],
        &mut ui,
    );
    for _ in 0..80 {
        events::update(&c, &mut ui, 100);
        if !sequence_active(&ui) {
            break;
        }
    }
    assert!(!sequence_active(&ui));
    let mut restored: PresentationState =
        serde_json::from_value(serde_json::to_value(ui).unwrap()).unwrap();
    let mut doctor = landed.clone();
    doctor["life"]["profession"] = json!(0);
    doctor["lastSeq"] = json!(3);
    accept_response(
        &c,
        &landed,
        &doctor,
        &[
            json!({"type":"eventSceneLeft","context":landed}),
            json!({"type":"careerChanged","beforeCareer":4,"afterCareer":0,"beforeContext":landed,"afterContext":doctor}),
        ],
        &mut restored,
    );
    for (step, resource, frame) in [
        (0, "m05w1d.flc", 23),
        (35, "m05w1d.flc", 23),
        (36, "m01w1d.flc", 0),
    ] {
        let sequence = restored.runtime.sequence.as_ref().unwrap();
        let mut cue = sequence
            .cues
            .iter()
            .find(|cue| cue.kind == "career-transformation")
            .unwrap()
            .clone();
        cue.frame = step;
        let mut scene = SceneFrame::default();
        assert!(native_transformation::compose(
            &mut scene, &c, &restored, &cue
        ));
        let actor = scene
            .sprites
            .iter()
            .find(|sprite| sprite.id == "map-player")
            .unwrap();
        assert!(
            actor.resource_id.ends_with(resource),
            "{}",
            actor.resource_id
        );
        assert_eq!(actor.frame, frame);
    }
}

#[test]
fn legacy_map_clock_baseline_does_not_replay_time_already_saved() {
    let (manifest, maps, snapshot) = clock_fixture();
    let c = SceneContent {
        manifest: &manifest,
        maps: &maps,
        rules: &Value::Null,
    };
    let mut ui = playing();
    update_presentation(&c, &snapshot, &mut ui, 5000);
    ui.runtime.map.cannon_elapsed = 0;
    let mut legacy = serde_json::to_value(&ui).unwrap();
    let old_map = legacy["runtime"]["map"].as_object_mut().unwrap();
    old_map.remove("last_draw_clock");
    old_map.remove("spirit_animations");
    let mut restored: PresentationState = serde_json::from_value(legacy).unwrap();
    update_presentation(&c, &snapshot, &mut ui, 16);
    update_presentation(&c, &snapshot, &mut restored, 16);
    assert_eq!(
        serde_json::to_value(&ui.runtime.map).unwrap(),
        serde_json::to_value(&restored.runtime.map).unwrap()
    );
    let last_spirit_tick = restored.runtime.map.spirit_animations.unwrap()[0][0]
        .last_tick
        .unwrap();
    assert_eq!(restored.runtime.map.clock - last_spirit_tick, 16);
}

#[test]
fn low_hp_domain_marker_waits_for_prior_cues_and_keeps_one_pcm_tail() {
    let original = content();
    let mut manifest = original.manifest.clone();
    let resource = "install/wav/life_low.wav";
    let hash = manifest["resources"][resource]["sha256"].as_str().unwrap();
    let bytes = virtual_life_integration::read(
        root().join(manifest["_objects"][hash]["path"].as_str().unwrap()),
    )
    .unwrap();
    let duration = crate::audio::WaveInfo::parse(&bytes).unwrap().duration();
    let duration_ms =
        duration.as_millis() as u64 + u64::from(!duration.subsec_nanos().is_multiple_of(1_000_000));
    manifest["_audioDurations"][resource] = json!(duration_ms);
    let c = SceneContent {
        manifest: &manifest,
        maps: original.maps,
        rules: original.rules,
    };
    let mut snapshot = fixture("controlled-dice");
    snapshot["pending"] = Value::Null;
    snapshot["life"]["traveling"] = json!(true);
    snapshot["stats"]["hp"] = snapshot["stats"]["maxHp"].clone();
    let mut warning = snapshot.clone();
    warning["stats"]["hp"] = json!(0);
    let mut ui = playing();
    ui.runtime.previous_snapshot = snapshot.clone();
    accept_response(
        &c,
        &snapshot,
        &snapshot,
        &[
            json!({"type":"experienceLevelChanged","beforeLevel":1,"afterLevel":2,"context":snapshot}),
            json!({"type":"lowHpWarning","hp":0,"maxHp":100,"context":warning}),
            json!({"type":"birthday","resource":"install/bmp/jm01.bmp"}),
        ],
        &mut ui,
    );
    for _ in 0..30 {
        if ui.runtime.sequence.as_ref().unwrap().cues[0].kind != "level-change" {
            break;
        }
        assert!(
            !ui.runtime
                .one_shots
                .iter()
                .any(|sound| sound.id == "map-low-hp")
        );
        update_presentation(&c, &snapshot, &mut ui, 10000);
    }
    assert_eq!(
        ui.runtime.sequence.as_ref().unwrap().cues[0].kind,
        "birthday"
    );
    let warning_sound = ui
        .runtime
        .one_shots
        .iter()
        .find(|sound| sound.id == "map-low-hp")
        .unwrap()
        .clone();
    assert_eq!(warning_sound.position_ms, Some(0));
    assert!(
        compose(&c, &snapshot, &ui)
            .sounds
            .iter()
            .any(|sound| sound.id == "map-low-hp")
    );
    ui.screen = Screen::Options;
    update_presentation(&c, &snapshot, &mut ui, 60000);
    assert_eq!(
        ui.runtime
            .one_shots
            .iter()
            .find(|sound| sound.id == "map-low-hp")
            .unwrap()
            .position_ms,
        Some(0)
    );
    ui.screen = Screen::Game;
    update_presentation(&c, &snapshot, &mut ui, 17);
    advance_sequence(&mut ui);
    snapshot["pending"] = json!({"kind":"choice","text":"","options":[]});
    update_presentation(&c, &snapshot, &mut ui, 1);
    let sound = ui
        .runtime
        .one_shots
        .iter()
        .find(|sound| sound.id == "map-low-hp")
        .unwrap();
    assert_eq!(sound.restart_serial, warning_sound.restart_serial);
    assert_eq!(sound.position_ms, Some(18));
    update_presentation(&c, &snapshot, &mut ui, (duration_ms - 18) as u32);
    assert!(
        !ui.runtime
            .one_shots
            .iter()
            .any(|sound| sound.id == "map-low-hp")
    );
    snapshot["turn"] = json!(n(&snapshot, "/turn") + 1);
    snapshot["stats"]["hp"] = json!(1);
    update_presentation(&c, &snapshot, &mut ui, 16);
    assert!(
        ui.runtime.one_shots.is_empty(),
        "a final snapshot is not a new warning event"
    );
}

#[test]
fn fps_uses_original_map_digits_and_stays_out_of_unrelated_screens() {
    let c = content();
    let mut snapshot = fixture("controlled-dice");
    snapshot["pending"] = Value::Null;
    let mut ui = playing();
    ui.profile["_showFps"] = json!(true);
    ui.profile["_fps"] = json!(42);
    for screen in [Screen::Game, Screen::Help] {
        ui.screen = screen;
        let frame = compose(&c, &snapshot, &ui);
        let fps = frame
            .texts
            .iter()
            .find(|text| text.id == "frame-rate")
            .unwrap();
        assert_eq!(fps.text, "42");
        assert_eq!(fps.bounds, Rect::new(501, 26, 80, 16));
        assert!(matches!(fps.font, TextFont::Original));
        assert_eq!(fps.color, [255, 0, 127, 255]);
    }
    for screen in [
        Screen::Menu,
        Screen::Profile,
        Screen::Options,
        Screen::MapOverview,
    ] {
        ui.screen = screen;
        assert!(
            !compose(&c, &snapshot, &ui)
                .texts
                .iter()
                .any(|text| text.id == "frame-rate")
        );
    }
    ui.screen = Screen::Game;
    let mut dialogue = snapshot.clone();
    dialogue["pending"] = json!({"kind":"dialogue","text":"对白"});
    assert!(
        !compose(&c, &dialogue, &ui)
            .texts
            .iter()
            .any(|text| text.id == "frame-rate")
    );
    accept_response(
        &c,
        &snapshot,
        &snapshot,
        &[json!({"type":"eventSceneEntered","context":snapshot})],
        &mut ui,
    );
    update_presentation(&c, &snapshot, &mut ui, 16);
    ui.profile["_fps"] = json!(99);
    assert_eq!(
        compose(&c, &snapshot, &ui)
            .texts
            .iter()
            .find(|text| text.id == "frame-rate")
            .unwrap()
            .text,
        "42"
    );
    advance_sequence(&mut ui);
    ui.runtime.sequence = Some(NativeSequence {
        snapshot: snapshot.clone(),
        cues: VecDeque::from([NativeCue {
            kind: "light-enter".into(),
            data: json!({"snapshot":snapshot}),
            ..Default::default()
        }]),
    });
    assert!(
        !compose(&c, &snapshot, &ui)
            .texts
            .iter()
            .any(|text| text.id == "frame-rate")
    );
    advance_sequence(&mut ui);
    ui.screen = Screen::Menu;
    ui.profile["_fpsFrames"] = json!(0);
    update_presentation(&c, &snapshot, &mut ui, 1000);
    assert_eq!(ui.profile["_fpsFrames"], 0);
    ui.screen = Screen::Game;
    update_presentation(&c, &snapshot, &mut ui, 1100);
    assert_eq!(ui.profile["_fps"], 1);
}

#[test]
fn same_map_reload_replaces_music_after_departure_but_stop_play_does_not() {
    let c = content();
    let mut before = fixture("controlled-dice");
    before["pending"] = Value::Null;
    before["phase"] = json!("playing");
    before["mapDecorations"]["loadSerial"] = json!(8);
    let mut after = before.clone();
    after["mapDecorations"]["loadSerial"] = json!(9);
    let mut ui = playing();
    ui.runtime.map_music_generation = 20;
    accept_response(
        &c,
        &before,
        &after,
        &[
            json!({"type":"mapDeparture","context":before}),
            json!({"type":"stageChanged","beforeContext":before,"afterContext":after}),
            json!({"type":"studyEnded","afterContext":after}),
        ],
        &mut ui,
    );
    assert_eq!(
        ui.runtime.map_music_generation, 21,
        "one load shared by multiple effects"
    );
    assert_eq!(ui.runtime.sequence.as_ref().unwrap().cues.len(), 1);
    let departure = compose(&c, &after, &ui);
    assert_eq!(map_sound(&departure).restart_serial, 20);
    assert!(map_sound(&departure).paused);
    advance_sequence(&mut ui);
    assert!(!sequence_active(&ui));
    assert_eq!(map_sound(&compose(&c, &after, &ui)).restart_serial, 21);
    assert!(!map_sound(&compose(&c, &after, &ui)).paused);
    accept_response(
        &c,
        &after,
        &after,
        &[json!({"type":"turnCompleted"})],
        &mut ui,
    );
    assert_eq!(map_sound(&compose(&c, &after, &ui)).restart_serial, 21);
    start_native_load(&mut ui, &after);
    assert!(map_sound(&compose(&c, &after, &ui)).paused);
    assert_eq!(map_sound(&compose(&c, &after, &ui)).restart_serial, 21);
}
