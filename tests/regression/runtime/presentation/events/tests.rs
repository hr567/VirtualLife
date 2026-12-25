use super::*;
fn content() -> SceneContent<'static> {
    static C: OnceLock<(Value, Value, Value)> = OnceLock::new();
    let (manifest, maps, rules) = C.get_or_init(|| {
        (
            serde_json::from_str(include_str!("../../../../../framework/data/manifest.json"))
                .unwrap(),
            serde_json::from_str(include_str!(
                "../../../../../framework/data/catalog/maps.json"
            ))
            .unwrap(),
            serde_json::from_str(include_str!(
                "../../../../../framework/data/catalog/rules.json"
            ))
            .unwrap(),
        )
    });
    SceneContent {
        manifest,
        maps,
        rules,
    }
}
fn ui() -> PresentationState {
    PresentationState {
        screen: Screen::Game,
        ..Default::default()
    }
}
#[test]
fn skill_screens_use_the_earned_slot_and_original_stage_or_career_art() {
    use virtual_life_core::legacy_vm::{SkillDefinition, skill_effects};
    let c = content();
    let rules: Vec<SkillDefinition> = serde_json::from_value(c.rules["skills"].clone()).unwrap();
    for sex in ["female", "male"] {
        for rule in &rules {
            for level in 1..=3 {
                let mut levels = [0; 26];
                levels[rule.id] = level;
                let effects = skill_effects(rule.trigger as i16, &rules, &levels, &|address| {
                    Some(if address == 0x4b64a2 { -1 } else { 100 })
                })
                .unwrap();
                let mut effect = json!({"type":"skillApplied","effect":effects.activations[0]});
                if rule.id == 25 {
                    // Also exercise the stale label serialized by older clients.
                    effect["effect"]["name"] = json!("实习医生");
                }
                let before = json!({"player":{"sex":sex},"life":{"stage":level+1,"profession":-1}});
                let mut ui = ui();
                accept(&c, &before, &before, &[effect], &mut ui);
                assert!(valid_sequence(&ui));
                let mut f = SceneFrame::default();
                assert!(compose(&mut f, &c, &ui));
                assert!(f.fills.is_empty());
                assert_eq!(f.sprites[0].resource_id, "install/bmp/skill.bmp");
                let actor = &f.sprites[1];
                assert_eq!((actor.x, actor.y), (336, 118));
                assert!(
                    c.manifest["resources"].get(&actor.resource_id).is_some(),
                    "{}",
                    actor.resource_id
                );
                assert_eq!(actor.playback.as_ref().unwrap().interval_ms, 50);
                assert_eq!(f.texts[0].bounds.y, 331);
                assert_eq!(f.texts[1].bounds.y, 409);
                if rule.id == 25 {
                    let (stage, money, model) =
                        [("初中", 500, 28), ("高中", 1000, 28), ("大学", 2000, 29)]
                            [level as usize - 1];
                    let prefix = if sex == "female" { "w" } else { "m" };
                    assert!(
                        actor
                            .resource_id
                            .ends_with(&format!("/{prefix}{model}w1a.flc"))
                    );
                    assert_eq!(f.texts[0].text, stage);
                    assert_eq!(f.texts[0].bounds.x, 423);
                    assert_eq!(f.texts[1].text, format!("每次战斗金钱加{money}"));
                    assert!(!f.description.contains("医生"));
                } else {
                    assert!(f.texts[0].text.starts_with(&rule.name));
                    assert_eq!(f.texts[1].text.ends_with('%'), rule.trigger == 4);
                }
                assert_eq!(f.controls[0].bounds, Rect::new(0, 0, 640, 480));
            }
        }
    }
}

#[test]
fn mission_dialogue_and_multiplier_retain_the_illustration_across_settlement() {
    let c = content();
    let before = json!({"scene":{"backgroundResource":"install/mission/les01.bmp"},
        "pending":{"kind":"dialogue","dialogueId":21000,"text":"奖励"}});
    let mut ui = ui();
    let dialogue = super::super::compose(&c, &before, &ui);
    accept(
        &c,
        &before,
        &json!({}),
        &[json!({"type":"missionResolved","success":true,
        "multiplier":2,"effects":{"amplifiedPositiveReward":true}})],
        &mut ui,
    );
    let mut f = SceneFrame::default();
    assert!(compose(&mut f, &c, &ui));
    for frame in [&dialogue, &f] {
        assert_eq!(frame.sprites[0].resource_id, "install/bmp/missionbg.bmp");
        let picture = frame
            .sprites
            .iter()
            .find(|sp| sp.id == "mission-illustration")
            .unwrap();
        assert_eq!(picture.resource_id, "install/mission/les01.bmp");
        assert_eq!((picture.x, picture.y), (107, 55));
    }
    assert_eq!(f.texts[0].text, "任务奖励翻 2 倍!");
    assert_eq!(f.texts[0].bounds.y, 405);
    assert_eq!(f.controls[0].keys, ["Enter", "Space"]);
}

#[test]
fn the_recovery_front_precedes_the_birthday_and_uses_the_recovered_values() {
    let c = content();
    let mut ui = ui();
    let before = json!({"mapId":"social", "stats":{"hp":0,"money":2000},"lastSeq":9});
    let recovered = json!({"mapId":"social", "stats":{"hp":100,"money":1000},"lastSeq":10});
    accept(
        &c,
        &before,
        &recovered,
        &[
            json!({"type":"turnCompleted", "outcome":{"recoveredFromZeroHp":true},
            "recoveryContext":recovered,"recoveryCost":1000}),
            json!({"type":"birthday", "context":recovered,"resource":"install/bmp/pm0kc02.bmp"}),
        ],
        &mut ui,
    );
    let cues = &ui.runtime.sequence.as_ref().unwrap().cues;
    assert_eq!(
        [cues[0].kind.as_str(), cues[1].kind.as_str()],
        ["health-recovery", "birthday"]
    );
    assert_eq!(cues[0].data["snapshot"]["stats"], recovered["stats"]);
    let mut frame = SceneFrame::default();
    assert!(compose(&mut frame, &c, &ui));
    assert_eq!(frame.description, "生命恢复，支付 1000 元");
    assert!(
        frame
            .fills
            .iter()
            .all(|fill| fill.id != "health-recovery-note")
    );
}

#[test]
fn the_demotion_actor_decodes_once_when_the_bounce_clock_changes() {
    let c = content();
    for (interval, expected) in [(0, [0, 1, 15]), (1, [0, 2, 0])] {
        let mut ui = ui();
        let cue = NativeCue {
            kind: "payroll".into(),
            data: json!({"mode":2,"steps":[
                {"kind":"bounce","sprite":{"frame":0}},
                {"kind":"bounce","sprite":{"frame":1}},
                {"kind":"bounce","sprite":{"frame":15}},
            ]}),
            ..Default::default()
        };
        ui.runtime.sequence = Some(NativeSequence {
            snapshot: Value::Null,
            cues: VecDeque::from([cue]),
        });
        for frame in expected {
            update(&c, &mut ui, interval);
            let cue = &ui.runtime.sequence.as_ref().unwrap().cues[0];
            assert_eq!(cue.data["bounceActorFrame"], frame);
        }
    }
}

#[test]
fn n1_transition_queue_retains_intermediate_frames_and_restores_without_catchup() {
    let c = content();
    let mut ui = ui();
    let snapshot = json!({"lastSeq":5});
    let scene = json!({"patternResource":"install/bmp/bug06.bmp","patternScrollMode":2,"patternSerial":1,"backgroundResource":"install/bmp/bg253.bmp","backgroundMode":8,"backgroundSerial":1});
    accept(
        &c,
        &snapshot,
        &snapshot,
        &[
            json!({"type":"background","scene":scene}),
            json!({"type":"portraits","transition":1,"scene":scene}),
        ],
        &mut ui,
    );
    update(&c, &mut ui, 16);
    update(&c, &mut ui, 50000);
    assert_eq!(ui.runtime.sequence.as_ref().unwrap().cues[0].frame, 1);
    let mut restored: PresentationState =
        serde_json::from_value(serde_json::to_value(&ui).unwrap()).unwrap();
    let mut first_portrait_frame = None;
    for _ in 0..130 {
        if let Some(cue) = ui.runtime.sequence.as_ref().and_then(|s| s.cues.front()) {
            let expected_frame = cue.frame + if cue.kind == "portraits" { 45 } else { 0 };
            assert_eq!(ui.runtime.background.frame, expected_frame);
            if cue.kind == "portraits" {
                first_portrait_frame.get_or_insert((cue.frame, ui.runtime.background.frame));
            }
        }
        let mut a = SceneFrame::default();
        let mut b = SceneFrame::default();
        assert_eq!(compose(&mut a, &c, &ui), compose(&mut b, &c, &restored));
        assert_eq!(
            serde_json::to_value(a).unwrap(),
            serde_json::to_value(b).unwrap()
        );
        update(&c, &mut ui, 16);
        update(&c, &mut restored, 16);
    }
    assert_eq!(first_portrait_frame, Some((0, 45)));
    assert!(!blocking(&ui));
}
#[test]
fn n1_background_modes_keep_original_flash_palette_and_wave_bounds() {
    let c = content();
    let mut ui = ui();
    assert!(
        data()["background"]["wave"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.as_i64().unwrap() != 0)
    );
    for mode in 0..=8 {
        let scene = json!({"backgroundResource":"install/bmp/bg253.bmp","backgroundMode":mode});
        for frame in [0, 1, 4, 5, 20, 21, 40, 41, 66, 67, 101] {
            ui.runtime.background.frame = frame;
            let mut f = SceneFrame::default();
            background(&mut f, &c, &scene, &ui);
            if mode == 5 || mode == 6 {
                assert_eq!(f.sprites.len(), 268);
                assert_eq!(f.sprites[0].source, Some(Rect::new(0, 0, 500, 1)));
            } else if mode == 2 && frame % 21 < 5 || mode == 3 && (frame % 41 + 1) < 2 {
                assert_eq!(f.fills[0].bounds, Rect::new(70, 31, 500, 268));
            } else if mode == 7 && frame >= 41 {
                assert!(f.sprites.is_empty());
            } else {
                assert_eq!(f.sprites[0].clip, Some(Rect::new(70, 31, 500, 268)));
                if mode == 8 && frame >= 40 {
                    assert_eq!(f.sprites[0].palette_effect.as_ref().unwrap().ceiling, 240);
                }
            }
        }
    }
    let scene =
        json!({"patternResource":"install/bmp/bug06.bmp","patternScrollMode":2,"patternSerial":9});
    advance_scene(&scene, &mut ui, 16);
    advance_scene(&scene, &mut ui, 251);
    assert_eq!(ui.runtime.pattern.y, 480);
    advance_scene(&scene, &mut ui, 240);
    let replacement =
        json!({"patternResource":"install/bmp/bug02.bmp","patternScrollMode":1,"patternSerial":10});
    advance_scene(&replacement, &mut ui, 10);
    assert_eq!(ui.runtime.pattern.elapsed, 250);
    assert_eq!(ui.runtime.pattern.y, 0);
    advance_scene(&replacement, &mut ui, 1);
    assert_eq!(ui.runtime.pattern.y, 1);
}
#[test]
fn notices_payroll_and_movies_use_original_assets_and_never_expose_map_controls() {
    let c = content();
    let mut ui = ui();
    let snapshot = json!({"lastSeq":4,"player":{"name":"玩家"}});
    accept(
        &c,
        &snapshot,
        &snapshot,
        &[
            json!({"type":"birthday","resource":"install/bmp/jm01.bmp"}),
            json!({"type":"lifeNotice","index":1}),
            json!({"type":"payday","career":0,"outcome":{"previousLevel":4,"level":5,"mastered":true,"salary":8000,"spouseSalary":0,"total":8000}}),
        ],
        &mut ui,
    );
    let kinds: Vec<_> = ui
        .runtime
        .sequence
        .as_ref()
        .unwrap()
        .cues
        .iter()
        .map(|v| v.kind.as_str())
        .collect();
    assert_eq!(
        kinds,
        ["birthday", "lifeNotice", "payroll", "payroll", "mastered"]
    );
    for _ in 0..600 {
        let mut frame = SceneFrame::default();
        if !compose(&mut frame, &c, &ui) {
            break;
        }
        assert!(
            frame
                .controls
                .iter()
                .all(|v| matches!(v.action, Action::Ui(_)))
        );
        for sp in frame.sprites {
            assert!(
                c.manifest["resources"].get(&sp.resource_id).is_some(),
                "{}",
                sp.resource_id
            );
        }
        update(&c, &mut ui, 1000);
    }
    assert!(!blocking(&ui));
    start_movie(&mut ui, "opening", Value::Null);
    let mut f = SceneFrame::default();
    compose(&mut f, &c, &ui);
    assert_eq!(f.video.as_ref().unwrap().fps, 15);
    advance(&mut ui);
    assert!(!blocking(&ui));
    start_movie(&mut ui, "prologue", Value::Null);
    update(&c, &mut ui, 16);
    update(&c, &mut ui, 5375);
    let mut f = SceneFrame::default();
    compose(&mut f, &c, &ui);
    assert_eq!(
        f.video.as_ref().unwrap().resource_id,
        "derived/proepi/aopen02.webm"
    );
    update(&c, &mut ui, 250);
    let mut f = SceneFrame::default();
    compose(&mut f, &c, &ui);
    assert!(
        f.sounds
            .iter()
            .any(|s| s.resource_id == "cd/data/proepi/enter.wav")
    );
    update(&c, &mut ui, 501);
    update(&c, &mut ui, 1);
    let mut f = SceneFrame::default();
    compose(&mut f, &c, &ui);
    assert!(f.texts.iter().any(|text| text.text == "孩子"));
    assert!(
        f.controls
            .iter()
            .all(|control| matches!(control.action, Action::Ui(_)))
    );
    for _ in 0..20 {
        let mut f = SceneFrame::default();
        assert!(compose(&mut f, &c, &ui));
        let video = f.video.unwrap();
        assert_eq!(video.resource_id, "derived/proepi/aopen02.webm");
        let movie = &ui.runtime.sequence.as_ref().unwrap().cues[0].data["movie"];
        if movie["phase"] == "outro" {
            assert_eq!(Some(video.time_ms), movie["outgoingVideoTimeMs"].as_u64());
            assert!(f.texts.is_empty());
            break;
        }
        update(&c, &mut ui, 100000);
    }
    update(&c, &mut ui, 1);
    let mut f = SceneFrame::default();
    assert!(compose(&mut f, &c, &ui));
    let video = f.video.unwrap();
    assert_eq!(video.resource_id, "derived/proepi/aopen03.webm");
    assert_eq!(video.time_ms, 1);
    update(&c, &mut ui, 11_665);
    let mut f = SceneFrame::default();
    assert!(compose(&mut f, &c, &ui));
    assert_eq!(f.video.unwrap().time_ms, 11_666);
    update(&c, &mut ui, 1);
    assert!(!blocking(&ui));
}

#[test]
fn starting_or_skipping_prologue_preserves_new_game_ingress() {
    let mut ui = ui();
    ui.runtime.sequence = Some(NativeSequence {
        snapshot: json!({"mapId":"park"}),
        cues: VecDeque::from([NativeCue {
            kind: "light-enter".into(),
            serial: 17,
            ..Default::default()
        }]),
    });
    start_movie(&mut ui, "prologue", Value::Null);
    let sequence = ui.runtime.sequence.as_ref().unwrap();
    assert_eq!(sequence.snapshot["mapId"], "park");
    assert_eq!(
        sequence
            .cues
            .iter()
            .map(|v| v.kind.as_str())
            .collect::<Vec<_>>(),
        ["prologue", "light-enter"]
    );
    advance(&mut ui);
    assert!(blocking(&ui));
    assert_eq!(ui.runtime.sequence.as_ref().unwrap().cues[0].serial, 17);
}

#[test]
fn imported_sequences_reject_out_of_range_frames_and_malformed_movie_state() {
    let mut ui = ui();
    start_movie(&mut ui, "prologue", Value::Null);
    assert!(valid_sequence(&ui));
    ui.runtime.sequence.as_mut().unwrap().cues[0].data =
        json!({"movie":{"phase":"subtitles","segment":7}});
    assert!(!valid_sequence(&ui));
    start_movie(&mut ui, "payroll", Value::Null);
    assert!(!valid_sequence(&ui));
    let cue = &mut ui.runtime.sequence.as_mut().unwrap().cues[0];
    cue.data = json!({"mode":0,"career":0,"steps":[{"delayMs":25}]});
    cue.frame = 1;
    assert!(!valid_sequence(&ui));
}
