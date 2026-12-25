use super::*;
use serde_json::json;
#[test]
fn first_map_warms_the_first_fight_before_the_enemy_roll_and_limits_unrelated_assets() {
    let manifest: Value =
        serde_json::from_str(include_str!("../../../../framework/data/manifest.json")).unwrap();
    let maps: Value =
        serde_json::from_str(include_str!("../../../../framework/data/catalog/maps.json")).unwrap();
    let rules: Value = serde_json::from_str(include_str!(
        "../../../../framework/data/catalog/rules.json"
    ))
    .unwrap();
    let mut snapshot =
        json!({"mapId":"park","player":{"sex":"female"},"life":{"stage":2,"profession":-1}});
    let r = &rules["battle"]["rendering"];
    let ids = plan(&manifest, &maps, &rules, &snapshot, Screen::Game);
    let has = |meta: &Value| ids.iter().any(|id| meta["resource"] == *id);
    assert!(has(&r["versusPlayerPortraits"][1][26]));
    assert!(has(&r["effectOverlays"][8]));
    assert!(has(&r["enemyActors"][0][4]));
    assert!(has(&r["actors"][1][27][4]));
    assert!(has(&r["playerStrongEffects"][1][27]));
    assert!(has(&r["studentPortraits"][1][2][3]));
    assert!(has(&r["bonus"]["gain"]));
    assert!(ids.iter().any(|id| id == "install/bmp/skill.bmp"));
    assert!(!has(&r["actors"][0][0][0]));
    assert!(!has(&r["enemyActors"][14][0]));
    assert!(ids.iter().all(|id| !id.ends_with(".webm")));
    let last_background = ids
        .iter()
        .position(|id| *id == r["backgroundOverlays"][4]["resource"])
        .unwrap();
    let hashes = ids[..=last_background]
        .iter()
        .map(|id| manifest["resources"][id]["sha256"].as_str().unwrap())
        .collect::<HashSet<_>>();
    let bytes = manifest["objects"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|obj| hashes.contains(obj["sha256"].as_str().unwrap()))
        .map(|obj| obj["bytes"].as_u64().unwrap())
        .sum::<u64>();
    assert!(
        bytes <= 32 * 1024 * 1024,
        "first battle outside the verified memory cache: {bytes}"
    );
    snapshot["activeCondition"] = json!({"setup":{"mission":{"kind":2,"target":5}}});
    let mission = plan(&manifest, &maps, &rules, &snapshot, Screen::Game);
    assert!(
        mission
            .iter()
            .any(|id| *id == r["enemyActors"][3][0]["resource"])
    );
    assert!(
        !mission
            .iter()
            .any(|id| *id == r["enemyActors"][0][0]["resource"])
    );
    snapshot["pending"] = json!({"kind":"battle","game":"ordinary",
        "state":{"input":{"stage":2,"career":-1,"sex":1},"enemy":13,"background":7,"playerClass":27}});
    let fight = plan(&manifest, &maps, &rules, &snapshot, Screen::Game);
    assert!(
        fight
            .iter()
            .any(|id| *id == r["enemyStrongEffects"][13][1]["resource"])
    );
    assert!(
        fight
            .iter()
            .any(|id| *id == r["sounds"]["enemyAttack"][13][1])
    );
    assert!(
        !fight
            .iter()
            .any(|id| *id == r["enemyActors"][0][0]["resource"])
    );
}
fn catalog() -> (Value, Value, Value) {
    let mut manifest = json!({"resources":{}});
    for resource in [
        "install/bmp/pm0301.bmp",
        "cd/data/map/park.bmp",
        "cd/data/map/school.bmp",
        "cd/data/map/study.bmp",
        "cd/data/map/adult.bmp",
        "cd/data/map/lost.bmp",
        "cd/data/map/cloud.flc",
        "install/scene/current.bmp",
        "install/sound/current.wav",
        "install/sound/next.wav",
        "install/unused/large-ending.webm",
        "install/fire/help.bmp",
    ] {
        manifest["resources"][resource] = json!({"sha256":resource});
    }
    let maps = json!({"maps":[{"id":"park","sourceResource":"cd/data/map/park.mmi","backgroundTiles":[{"resourceId":"cd/data/map/park.bmp"}],"legacySections":{"Spirit_0":{"File":"CLOUD.FLC"}}},{"id":"school","sourceResource":"cd/data/map/school.mmi","backgroundTiles":[{"resourceId":"cd/data/map/school.bmp"}]},{"id":"study","sourceResource":"cd/data/map/study.mmi","backgroundTiles":[{"resourceId":"cd/data/map/study.bmp"}]},{"id":"lost","sourceResource":"cd/data/map/lost.mmi","backgroundTiles":[{"resourceId":"cd/data/map/lost.bmp"}]},{"id":"adult","sourceResource":"cd/data/map/adult.mmi","backgroundTiles":[{"resourceId":"cd/data/map/adult.bmp"}]}]});
    let rules = json!({"stages":[{"id":3,"mapPath":"map/school","musicPath":"sound/current.wav","stageTurns":100},{"id":4,"mapPath":"map/study","musicPath":"sound/next.wav"},{"id":5,"mapPath":"map/lost"},{"id":6,"mapPath":"map/adult"}]});
    (manifest, maps, rules)
}
#[test]
fn scene_then_current_map_then_graduation_targets_are_ordered_and_deduplicated() {
    let (manifest, maps, rules) = catalog();
    let snapshot = json!({"scene":{"backgroundResource":"scene\\current.bmp","duplicate":"install/scene/current.bmp","text":"not a downloadable/path"},"mapId":"school","player":{"sex":"male"},"life":{"stage":3,"stageTurn":95}});
    let resources = plan(&manifest, &maps, &rules, &snapshot, Screen::Game);
    assert_eq!(
        &resources[..3],
        [
            "install/bmp/pm0301.bmp",
            "install/scene/current.bmp",
            "cd/data/map/school.bmp"
        ]
    );
    for next in ["study", "lost", "adult"] {
        assert!(resources.contains(&format!("cd/data/map/{next}.bmp")));
    }
    assert!(resources.contains(&"install/sound/current.wav".into()));
    assert!(resources.contains(&"install/sound/next.wav".into()));
    assert_eq!(
        resources
            .iter()
            .filter(|v| *v == "install/scene/current.bmp")
            .count(),
        1
    );
    assert!(!resources.iter().any(|v| v.contains("large-ending")));
}
#[test]
fn menu_predicts_initial_map_decoration_while_distant_graduation_stays_unloaded() {
    let (manifest, maps, rules) = catalog();
    let snapshot =
        json!({"mapId":"school","player":{"sex":"female"},"life":{"stage":3,"stageTurn":20}});
    let resources = plan(&manifest, &maps, &rules, &snapshot, Screen::Menu);
    assert_eq!(resources[1], "cd/data/map/park.bmp");
    assert!(resources.contains(&"cd/data/map/cloud.flc".into()));
    assert!(!resources.contains(&"cd/data/map/study.bmp".into()));
}
#[test]
fn large_ending_movie_is_predicted_only_after_entering_that_flow() {
    let (mut manifest, maps, mut rules) = catalog();
    manifest["resources"]["install/movie/ending.webm"] = json!({});
    rules["epilogue"] = json!({"movie":{"resource":"movie/ending.webm"}});
    let inactive = plan(&manifest, &maps, &rules, &json!({}), Screen::Menu);
    assert!(!inactive.contains(&"install/movie/ending.webm".into()));
    let active = plan(
        &manifest,
        &maps,
        &rules,
        &json!({"pending":{"kind":"ending","state":{"victory":true}}}),
        Screen::Game,
    );
    assert!(active.contains(&"install/movie/ending.webm".into()));
}
