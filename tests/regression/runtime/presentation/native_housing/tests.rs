use super::*;
use std::{path::PathBuf, sync::OnceLock};
fn content() -> SceneContent<'static> {
    static DATA: OnceLock<(Value, Value, Value)> = OnceLock::new();
    let (manifest, maps, rules) = DATA.get_or_init(|| {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read = |p: &str| {
            serde_json::from_slice::<Value>(&virtual_life_integration::read(root.join(p)).unwrap())
                .unwrap()
        };
        let mut manifest = read("assets/manifest.json");
        manifest["_nativeHousing"] = read("assets/catalog/native-housing.json");
        (
            manifest,
            read("assets/catalog/maps.json"),
            read("assets/catalog/rules.json"),
        )
    });
    SceneContent {
        manifest,
        maps,
        rules,
    }
}
fn snap(stage: i32) -> Value {
    let options = if stage == 0 {
        json!([{"index":0},{"index":1},{"index":2},{"index":3},{"index":4}])
    } else if stage == 1 {
        json!([{"index":5},{"index":7}])
    } else if stage == 13 {
        json!([{"index":6},{"index":7}])
    } else {
        json!([{"index":5},{"index":6},{"index":7}])
    };
    json!({"revision":1,"turn":0,"nativeView":{"kind":"housing","housing":{"style":if stage==0{-1}else{0},"investmentStage":stage},"options":options},"stats":{"money":2460,"morality":100,"intelligence":100,"charm":100,"stamina":100}})
}
fn ui(snap: &Value) -> PresentationState {
    let mut ui = PresentationState::default();
    ui.screen = Screen::Game;
    ui.profile["_nativePanel"] = panel(snap, &ui);
    ui
}
fn render(c: &SceneContent<'_>, s: &Value, ui: &PresentationState) -> SceneFrame {
    let mut f = SceneFrame::default();
    assert!(compose(&mut f, c, s, ui));
    for sp in &f.sprites {
        assert!(
            !c.manifest["resources"][&sp.resource_id].is_null(),
            "Missing {}",
            sp.resource_id
        );
    }
    f
}
fn get<'a>(f: &'a SceneFrame, id: &str) -> &'a SceneControl {
    f.controls.iter().find(|c| c.id == id).unwrap()
}
fn apply(ui: &mut PresentationState, action: &Action) {
    if let Action::Ui(UiAction::SetField { field, value }) = action {
        ui.profile[field] = value.clone();
    } else {
        panic!("Expected local UI action");
    }
}
#[test]
fn housing_button_pairs_keep_both_native_clocks_and_resources_across_hover() {
    let c = content();
    let snapshot = snap(2);
    let mut ui = ui(&snapshot);
    ui.profile["_nativePanel"]["phase"] = json!("menu");
    super::super::clocks::update_animations(&c, &snapshot, &mut ui, 0);
    for (step, hovered) in [
        None,
        Some("native-housing-back"),
        Some("native-housing-invest"),
        Some("native-housing-income"),
        None,
    ]
    .into_iter()
    .enumerate()
    {
        ui.hover = hovered.map(str::to_owned);
        super::super::clocks::update_animations(&c, &snapshot, &mut ui, 172);
        let frame = render(&c, &snapshot, &ui);
        for (id, key, interval, option) in [
            ("native-housing-back", "back", 114, 7),
            ("native-housing-invest", "invest", 71, 5),
            ("native-housing-income", "income", 171, 6),
        ] {
            for (index, meta) in a(&c.native_housing()[key], "").iter().enumerate() {
                let resource = s(meta, "/resource");
                assert_eq!(
                    frame
                        .required_resources
                        .iter()
                        .filter(|id| id.as_str() == resource)
                        .count(),
                    1
                );
                let sprite_id = format!("{id}-{index}");
                let clock = &ui.runtime.animations[&sprite_id];
                assert_eq!(clock.resource, resource);
                assert_eq!(clock.frame, step as u32 + 1, "{sprite_id}");
                let sprite = frame.sprites.iter().find(|v| v.id == sprite_id).unwrap();
                assert_eq!(sprite.playback.as_ref().unwrap().interval_ms, interval);
                assert_eq!(sprite.x >= 0, index == usize::from(hovered == Some(id)));
            }
            assert_eq!(get(&frame, id).action, choose(option));
        }
    }
}
#[test]
fn four_original_house_animations_browse_without_issuing_a_transaction() {
    let c = content();
    let snap = snap(0);
    let before = snap.clone();
    let mut ui = ui(&snap);
    let f = render(&c, &snap, &ui);
    apply(&mut ui, &get(&f, "native-housing-intro").action);
    for selection in 0..4 {
        let f = render(&c, &snap, &ui);
        assert!(
            f.palette_sections.iter().all(|(_, _, last)| *last <= 200),
            "The room's unused colors must not erase the original 224..255 counter palette"
        );
        assert!(f.palette_sections.iter().any(|(id, first, last)| id
            == s(
                &c.native_housing()["houses"][selection as usize],
                "/resource"
            )
            && *first == 2
            && *last == 141));
        assert_eq!(
            get(&f, &format!("native-housing-style-{selection}")).bounds,
            Rect::new(357, 51, 200, 200)
        );
        assert_eq!(
            get(&f, "native-housing-yes").bounds,
            Rect::new(393, 423, 59, 25)
        );
        assert_eq!(get(&f, "native-housing-yes").action, choose(selection));
        assert_eq!(get(&f, "native-housing-back").keys, ["Escape:up"]);
        assert_eq!(
            f.controls.iter().any(|v| v.id == "native-housing-prev"),
            selection > 0
        );
        assert_eq!(
            f.controls.iter().any(|v| v.id == "native-housing-next"),
            selection < 3
        );
        if selection < 3 {
            assert_eq!(get(&f, "native-housing-next").keys, ["ArrowRight:up"]);
            apply(&mut ui, &get(&f, "native-housing-next").action);
        }
        if selection > 0 {
            assert_eq!(get(&f, "native-housing-prev").keys, ["ArrowLeft:up"]);
        }
    }
    assert_eq!(snap, before);
    let restored: PresentationState =
        serde_json::from_value(serde_json::to_value(&ui).unwrap()).unwrap();
    assert_eq!(
        get(&render(&c, &snap, &restored), "native-housing-yes").action,
        choose(3)
    );
}
#[test]
fn insufficient_balance_uses_the_original_message_wait_and_exit_index() {
    let c = content();
    let snap = snap(0);
    let mut ui = ui(&snap);
    ui.profile["_nativeError"] = json!("持有金必须高于房价。");
    update(&c, &snap, &mut ui, 16);
    let f = render(&c, &snap, &ui);
    assert_eq!(s(&ui.profile, "/_nativePanel/phase"), "insufficient");
    assert_eq!(get(&f, "native-housing-continue").action, choose(4));
    assert!(
        f.texts
            .iter()
            .any(|t| t.text == s(c.native_housing(), "/messages/insufficient"))
    );
    assert!(f.requests.iter().any(
        |r| matches!(r,SceneRequest::AfterDelay{delay_ms:10_001,action,..} if action==&choose(4))
    ));
    assert!(f.controls.iter().all(|c| !c.id.starts_with("choice-")));
}
#[test]
fn investment_stages_expose_only_original_live_options_and_coordinates() {
    let c = content();
    for stage in 1..=13 {
        let snap = snap(stage);
        let mut ui = ui(&snap);
        ui.profile["_nativePanel"]["phase"] = json!("menu");
        let f = render(&c, &snap, &ui);
        if stage == 1 {
            assert_eq!(get(&f, "native-housing-yes").action, choose(5));
            assert_eq!(get(&f, "native-housing-no").action, choose(7));
        } else {
            assert_eq!(get(&f, "native-housing-income").action, choose(6));
            assert_eq!(
                get(&f, "native-housing-income").bounds,
                Rect::new(458, 423, 59, 25)
            );
            assert_eq!(
                f.controls.iter().any(|v| v.id == "native-housing-invest"),
                stage < 13
            );
        }
        assert_eq!(get(&f, "native-housing-back").action, choose(7));
    }
}
#[test]
fn native_attribute_digits_advance_one_visible_step_and_survive_a_paused_save() {
    let c = content();
    let mut snap = snap(0);
    let mut ui = ui(&snap);
    ui.profile["_nativePanel"]["phase"] = json!("menu");
    snap["revision"] = json!(2);
    snap["nativeView"]["housing"] = json!({"style":0,"investmentStage":1});
    snap["nativeView"]["result"] = json!("住宅购买成功。");
    for key in ["charm", "morality", "intelligence", "stamina"] {
        snap["stats"][key] = json!(400);
    }
    update(&c, &snap, &mut ui, 16);
    let f = render(&c, &snap, &ui);
    assert!(
        f.sprites
            .iter()
            .any(|s| s.id == "native-housing-gain-effect-0" && s.x == 356 && s.y == 160)
    );
    ui.runtime.animations.insert(
        "native-housing-gain-effect-0".into(),
        AnimationClock {
            finished: true,
            ..Default::default()
        },
    );
    update(&c, &snap, &mut ui, 60000);
    assert_eq!(n(&ui.profile, "/_nativePanel/gainY"), 230);
    update(&c, &snap, &mut ui, 60000);
    assert_eq!(n(&ui.profile, "/_nativePanel/gainY"), 214);
    ui.screen = Screen::Saves;
    let serialized = serde_json::to_value(&ui).unwrap();
    update(&c, &snap, &mut ui, 60000);
    assert_eq!(serde_json::to_value(&ui).unwrap(), serialized);
    let mut restored: PresentationState = serde_json::from_value(serialized).unwrap();
    restored.screen = Screen::Game;
    update(&c, &snap, &mut restored, 16);
    assert_eq!(n(&restored.profile, "/_nativePanel/gainY"), 198);
    assert_eq!(n(&restored.profile, "/_nativePanel/shownStats/charm"), 100);
    assert_eq!(n(&snap, "/stats/charm"), 400);
}

fn purchased(old_stats: Value, final_stats: Value) -> (Value, PresentationState) {
    let mut snapshot = snap(0);
    snapshot["stats"] = old_stats;
    let mut ui = ui(&snapshot);
    snapshot["revision"] = json!(2);
    snapshot["nativeView"]["housing"] = json!({"style":1,"investmentStage":1});
    snapshot["nativeView"]["result"] = json!("住宅购买成功。");
    snapshot["stats"] = final_stats;
    update(&content(), &snapshot, &mut ui, 16);
    (snapshot, ui)
}

#[test]
fn housing_gain_escape_release_skips_one_attribute_without_a_core_action() {
    let c = content();
    let old = json!({"money":50001,"charm":100,"morality":100,"intelligence":100,"stamina":100});
    let final_stats =
        json!({"money":10001,"charm":250,"morality":250,"intelligence":250,"stamina":250});
    // Escape during the effect, the first digit's flight, or after the
    // hundreds digit landed must all preserve the entire +150 reward.
    for (phase, digit, y, shown) in [
        ("effect", 0, 230, 100),
        ("digits", 0, 134, 100),
        ("digits", 1, 214, 200),
    ] {
        let (snapshot, mut ui) = purchased(old.clone(), final_stats.clone());
        let before = snapshot.clone();
        ui.profile["_nativePanel"]["gainPhase"] = json!(phase);
        ui.profile["_nativePanel"]["gainDigit"] = json!(digit);
        ui.profile["_nativePanel"]["gainX"] = json!(356 + digit * 30);
        ui.profile["_nativePanel"]["gainY"] = json!(y);
        ui.profile["_nativePanel"]["shownStats"]["charm"] = json!(shown);
        let counter = ui.profile["_nativePanel"]["counterElapsed"].clone();
        let frame = render(&c, &snapshot, &ui);
        let skip = get(&frame, "native-housing-settlement-skip");
        assert_eq!(skip.bounds, Rect::new(0, 0, 0, 0));
        assert_eq!(skip.keys, ["Escape:up"]);
        assert!(frame.requests.is_empty());
        assert!(
            frame
                .controls
                .iter()
                .all(|control| !matches!(control.action, Action::Game(_)))
        );
        apply(&mut ui, &skip.action);
        let once = ui.profile.clone();
        // Multiple releases read from the same composed frame must not
        // skip a second attribute or replay a numerical award.
        apply(&mut ui, &skip.action);
        assert_eq!(ui.profile, once);
        assert_eq!(n(&ui.profile, "/_nativePanel/gainIndex"), 1);
        assert_eq!(s(&ui.profile, "/_nativePanel/phase"), "gain");
        assert_eq!(s(&ui.profile, "/_nativePanel/gainPhase"), "effect");
        assert_eq!(n(&ui.profile, "/_nativePanel/gainDigit"), 0);
        assert_eq!(n(&ui.profile, "/_nativePanel/gainX"), 0);
        assert_eq!(n(&ui.profile, "/_nativePanel/gainY"), 230);
        assert_eq!(n(&ui.profile, "/_nativePanel/elapsed"), 0);
        assert_eq!(ui.profile["_nativePanel"]["counterElapsed"], counter);
        assert_eq!(ui.profile["_nativePanel"]["oldStats"], old);
        assert_eq!(
            ui.profile["_nativePanel"]["shownStats"],
            json!({"money":50001,"charm":250,"morality":100,"intelligence":100,"stamina":100})
        );

        for index in 1..4 {
            update(&c, &snapshot, &mut ui, 16);
            let frame = render(&c, &snapshot, &ui);
            assert!(
                frame
                    .sprites
                    .iter()
                    .any(|sprite| sprite.id == format!("native-housing-gain-effect-{index}"))
            );
            assert!(frame.requests.is_empty());
            apply(
                &mut ui,
                &get(&frame, "native-housing-settlement-skip").action,
            );
            assert_eq!(n(&ui.profile, "/_nativePanel/gainIndex"), index + 1);
        }
        update(&c, &snapshot, &mut ui, 16);
        let frame = render(&c, &snapshot, &ui);
        assert_eq!(s(&ui.profile, "/_nativePanel/phase"), "completed");
        assert!(
            !frame
                .controls
                .iter()
                .any(|control| control.id == "native-housing-settlement-skip")
        );
        assert!(frame.requests.iter().any(|request| matches!(request,
            SceneRequest::AfterDelay { delay_ms: 0, action, .. } if *action == choose(0))));
        for key in ["charm", "morality", "intelligence", "stamina"] {
            assert_eq!(
                ui.profile["_nativePanel"]["shownStats"][key],
                final_stats[key]
            );
        }
        assert_eq!(snapshot, before);
    }
}

#[test]
fn housing_gain_natural_and_skipped_digit_boundaries_resume_identically() {
    let c = content();
    let old = json!({"money":50001,"charm":100,"morality":100,"intelligence":100,"stamina":100});
    let final_stats =
        json!({"money":10001,"charm":250,"morality":250,"intelligence":250,"stamina":250});
    let (snapshot, mut ui) = purchased(old, final_stats);
    ui.profile["_nativePanel"]["gainPhase"] = json!("digits");
    ui.profile["_nativePanel"]["gainDigit"] = json!(2);
    ui.profile["_nativePanel"]["gainX"] = json!(356);
    ui.profile["_nativePanel"]["gainY"] = json!(17);
    ui.profile["_nativePanel"]["shownStats"]["charm"] = json!(250);
    // This is the existing web-save schema: the final zero has not yet
    // landed, while the hundreds and tens were already displayed.
    let saved = serde_json::to_value(&ui).unwrap();
    let mut natural: PresentationState = serde_json::from_value(saved.clone()).unwrap();
    let mut skipped: PresentationState = serde_json::from_value(saved).unwrap();
    let frame = render(&c, &snapshot, &skipped);
    apply(
        &mut skipped,
        &get(&frame, "native-housing-settlement-skip").action,
    );
    update(&c, &snapshot, &mut natural, 0);
    assert_eq!(natural.profile, skipped.profile);
    let mut restored: PresentationState =
        serde_json::from_value(serde_json::to_value(&skipped).unwrap()).unwrap();
    for state in [&mut natural, &mut restored] {
        update(&c, &snapshot, state, 16);
        let frame = render(&c, &snapshot, state);
        assert!(
            frame
                .sprites
                .iter()
                .any(|sprite| sprite.id == "native-housing-gain-effect-1")
        );
        assert_eq!(n(&state.profile, "/_nativePanel/shownStats/charm"), 250);
        assert_eq!(n(&state.profile, "/_nativePanel/shownStats/morality"), 100);
    }
    assert_eq!(natural.profile, restored.profile);
}

#[test]
fn housing_gain_zero_bonuses_and_capped_rewards_preserve_the_final_snapshot() {
    let c = content();
    let old = json!({"money":50001,"charm":9999,"morality":9950,"intelligence":100,"stamina":9999});
    let final_stats =
        json!({"money":10001,"charm":9999,"morality":9999,"intelligence":100,"stamina":9999});
    let (snapshot, ui) = purchased(old, final_stats);
    let before = snapshot.clone();
    assert_eq!(n(&ui.profile, "/_nativePanel/gainIndex"), 1);
    for skip in [false, true] {
        let mut state: PresentationState =
            serde_json::from_value(serde_json::to_value(&ui).unwrap()).unwrap();
        let frame = render(&c, &snapshot, &state);
        assert_eq!(
            frame
                .sprites
                .iter()
                .filter(|sprite| sprite.id.starts_with("native-housing-gain-digit-"))
                .count(),
            2,
            "the capped reward animates 49, not the uncapped 150"
        );
        if skip {
            apply(
                &mut state,
                &get(&frame, "native-housing-settlement-skip").action,
            );
        } else {
            state.runtime.animations.insert(
                "native-housing-gain-effect-1".into(),
                AnimationClock {
                    finished: true,
                    ..Default::default()
                },
            );
        }
        for _ in 0..40 {
            update(&c, &snapshot, &mut state, 16);
            assert!(n(&state.profile, "/_nativePanel/shownStats/morality") <= 9999);
            if s(&state.profile, "/_nativePanel/phase") == "completed" {
                break;
            }
        }
        assert_eq!(s(&state.profile, "/_nativePanel/phase"), "completed");
        assert_eq!(n(&state.profile, "/_nativePanel/gainIndex"), 4);
        for key in ["charm", "morality", "intelligence", "stamina"] {
            assert_eq!(
                state.profile["_nativePanel"]["shownStats"][key],
                snapshot["stats"][key]
            );
        }
        assert_eq!(snapshot, before);
    }
}
