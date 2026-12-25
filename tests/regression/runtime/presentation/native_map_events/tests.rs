use super::*;
fn with_content(run: impl FnOnce(&SceneContent<'_>, Value)) {
    let rules: Value = serde_json::from_str(include_str!(
        "../../../../../framework/data/catalog/rules.json"
    ))
    .unwrap();
    let maps: Value = serde_json::from_str(include_str!(
        "../../../../../framework/data/catalog/maps.json"
    ))
    .unwrap();
    let manifest: Value =
        serde_json::from_str(include_str!("../../../../../framework/data/manifest.json")).unwrap();
    let snapshot = json!({"mapId":"study","tileId":0,"mapFacing":0,"player":{"sex":"male"},"life":{"stage":3,"profession":-1,"lifeLevel":3},"stats":{"experience":450,"maxHp":136},"spirits":{"active":0,"positions":[]}});
    run(
        &SceneContent {
            manifest: &manifest,
            maps: &maps,
            rules: &rules,
        },
        snapshot,
    )
}
#[test]
fn level_panel_uses_original_numbers_crop_and_unskippable_intro() {
    with_content(|c, snapshot| {
        let mut cue=cues(c,&snapshot,&snapshot,&json!({"type":"experienceLevelChanged","beforeLevel":1,"afterLevel":3,"context":snapshot})).pop().unwrap();
        let ui = PresentationState::default();
        let mut f = SceneFrame::default();
        cue.frame = 9;
        assert!(compose(&mut f, c, &ui, &cue));
        assert_eq!(
            f.texts
                .iter()
                .filter(|t| t.id.starts_with("level-number"))
                .map(|t| t.text.as_str())
                .collect::<Vec<_>>(),
            ["450", "3", "150", "136"]
        );
        assert!(f.controls.is_empty());
        cue.frame = 25;
        let mut f = SceneFrame::default();
        compose(&mut f, c, &ui, &cue);
        assert_eq!(f.controls[0].id, "level-continue");
        cue.frame = 0;
        assert!(!update(c, &mut cue, 10000));
        assert_eq!(cue.frame, 0);
        assert!(!update(c, &mut cue, 10000));
        assert_eq!(cue.frame, 1);
    });
}
#[test]
fn spirit_resources_and_trajectories_match_executed_original_in_every_case() {
    with_content(|c, snapshot| {
        for (i, row) in a(data(), "/attach").iter().enumerate() {
            let mut cue = cue("spirit-appear", snapshot.clone(), i);
            let ui = PresentationState::default();
            for frame in 0..appearance_frames(&cue) {
                cue.frame = frame;
                let mut f = SceneFrame::default();
                assert!(compose(&mut f, c, &ui, &cue));
                let expected = &row["frames"][frame as usize]["layers"];
                for (layer, actual) in expected.as_array().unwrap().iter().zip(
                    f.sprites
                        .iter()
                        .filter(|sp| sp.id == "spirit-transform" || sp.id == "spirit-name"),
                ) {
                    assert_eq!(actual.resource_id, s(layer, "/resource"));
                    assert_eq!(
                        (actual.x, actual.y, actual.frame),
                        (n(layer, "/x"), n(layer, "/y"), n(layer, "/frame") as u32)
                    );
                }
            }
        }
        for (i, row) in a(data(), "/leave").iter().enumerate() {
            let mut cue = cue("spirit-leave", snapshot.clone(), i);
            cue.data["voiceMs"] = json!(1000);
            let ui = PresentationState::default();
            for (frame, original) in a(row, "/frames").iter().enumerate() {
                cue.frame = frame as u32 + 1;
                let mut f = SceneFrame::default();
                assert!(compose(&mut f, c, &ui, &cue));
                let sp = f
                    .sprites
                    .iter()
                    .find(|sp| sp.id == "spirit-departing")
                    .unwrap();
                let expected = &original["layers"][0];
                assert!(
                    f.sprites
                        .iter()
                        .any(|hud| hud.id == "pm06a010" && hud.z < sp.z)
                );
                assert_eq!(
                    (sp.x, sp.y, sp.resource_id.as_str()),
                    (
                        n(expected, "/x"),
                        n(expected, "/y"),
                        s(expected, "/resource")
                    )
                );
            }
        }
    });
}
#[test]
fn all_travel_maps_select_their_original_spirit_model() {
    with_content(|c, mut snapshot| {
        snapshot["life"]["traveling"] = json!(true);
        snapshot["life"]["stage"] = json!(2);
        for (map, age) in [("desert", 8), ("play", 5), ("business", 7), ("acient", 6)] {
            snapshot["mapId"] = json!(map);
            let cue = cues(
                c,
                &snapshot,
                &snapshot,
                &json!({"type":"spiritAttached","spiritId":0,"afterContext":snapshot}),
            )
            .pop()
            .unwrap();
            assert_eq!(
                s(record(&cue), "/resources/0/resource"),
                format!("cd/data/spirit/{age}xr_tran.flc")
            );
        }
    });
}
#[test]
fn spirit_voice_waits_use_pcm_duration_and_appearance_survives_description_handoff() {
    with_content(|c, mut snapshot| {
        snapshot["revision"] = json!(42);
        let mut leaving = cues(
            c,
            &snapshot,
            &snapshot,
            &json!({"type":"spiritDeparted","spiritId":0,"context":snapshot}),
        )
        .pop()
        .unwrap();
        assert_eq!(n(&leaving.data, "/voiceMs"), 2719);
        assert!(!update(c, &mut leaving, 0));
        assert!(!update(c, &mut leaving, 2718));
        assert_eq!(leaving.frame, 0);
        assert!(!update(c, &mut leaving, 1));
        assert_eq!(leaving.frame, 1);
        let mut appearing = cues(
            c,
            &snapshot,
            &snapshot,
            &json!({"type":"spiritAttached","spiritId":0,"afterContext":snapshot}),
        )
        .pop()
        .unwrap();
        appearing.frame = appearance_frames(&appearing);
        appearing.elapsed_ms = 1360;
        let ui = PresentationState::default();
        let mut before = SceneFrame::default();
        compose(&mut before, c, &ui, &appearing);
        snapshot["pending"] = json!({"spirit":0});
        let mut after = SceneFrame::default();
        assert!(spirit_panel(&mut after, c, &snapshot, &ui));
        let a = before
            .sounds
            .iter()
            .find(|s| s.id == "spirit-appearance")
            .unwrap();
        let b = after
            .sounds
            .iter()
            .find(|s| s.id == "spirit-appearance")
            .unwrap();
        assert_eq!(
            (&a.resource_id, a.restart_serial),
            (&b.resource_id, b.restart_serial)
        );
        assert_eq!(a.position_ms, Some(1360));
        assert_eq!(
            b.position_ms,
            Some(0),
            "legacy description has no saved decoder cursor"
        );
        assert!(a.preserve_cursor && b.preserve_cursor);
        let mut next = snapshot.clone();
        next["revision"] = json!(43);
        next["pending"] = Value::Null;
        let cue = cues(
            c,
            &snapshot,
            &next,
            &json!({"type":"spiritEncounterFinished","spiritId":0,"context":next}),
        )
        .pop()
        .unwrap();
        let mut ending = SceneFrame::default();
        assert!(compose(&mut ending, c, &ui, &cue));
        for id in ["spirit-appearance", "spirit-description"] {
            assert_eq!(
                ending
                    .sounds
                    .iter()
                    .find(|s| s.id == id)
                    .unwrap()
                    .restart_serial,
                42
            );
        }
    });
}

fn update(_c: &SceneContent<'_>, cue: &mut NativeCue, dt: u32) -> bool {
    update_with_audio(_c, cue, dt, None)
}
