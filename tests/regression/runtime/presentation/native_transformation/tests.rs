use super::*;
#[test]
fn transformation_preserves_native_bookends_and_switches_only_at_flc_frame_35() {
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
    let c = SceneContent {
        manifest: &manifest,
        maps: &maps,
        rules: &rules,
    };
    let previous = json!({"mapId":maps["maps"][0]["id"],"tileId":0,"player":{"sex":"male"},"life":{"stage":4,"profession":1},"stats":{"maxHp":100}});
    let mut next = previous.clone();
    next["life"]["profession"] = json!(2);
    let mut cue = cues(&previous,&next,&json!({"type":"careerChanged","beforeCareer":1,"afterCareer":2,"beforeContext":previous,"afterContext":next})).pop().unwrap();
    let ui = PresentationState::default();
    let mut old_actor = String::new();
    let mut new_actor = String::new();
    for step in [0, 1, 35, 36, 72, 73] {
        cue.frame = step;
        let mut f = SceneFrame::default();
        assert!(compose(&mut f, &c, &ui, &cue));
        let actor = &f
            .sprites
            .iter()
            .find(|sp| sp.id == "map-player")
            .unwrap()
            .resource_id;
        if step == 0 {
            old_actor = actor.clone();
        }
        if step == 36 {
            new_actor = actor.clone();
            assert_ne!(new_actor, old_actor);
        }
        assert_eq!(
            *actor,
            if step <= 35 {
                old_actor.clone()
            } else {
                new_actor.clone()
            }
        );
        assert!(f.controls.is_empty() && f.texts.is_empty());
        assert!(!f.sprites.iter().any(|sp| sp.id.starts_with("spirit-")
            || sp.id.starts_with("hud-")
            || sp.id == "portrait"));
        let animation = f.sprites.iter().find(|sp| sp.id == "career-transformation");
        if (1..=72).contains(&step) {
            let sp = animation.unwrap();
            assert_eq!(sp.frame, step - 1);
            assert_eq!(sp.resource_id, "install/ani/light03.flc");
        } else {
            assert!(animation.is_none());
        }
        assert_eq!(
            f.sounds
                .iter()
                .find(|s| s.id == "career-transformation")
                .unwrap()
                .resource_id,
            "install/wav/yy12.wav"
        );
    }
    cue.frame = 0;
    assert!(!update(&mut cue));
    assert_eq!(cue.frame, 0);
    assert!(!update(&mut cue));
    assert_eq!(cue.frame, 1);
    cue.frame = 73;
    assert!(update(&mut cue));
    assert!(!valid(&cue));
    assert!(
        cues(
            &previous,
            &next,
            &json!({"type":"careerChanged","beforeCareer":1,"afterCareer":1})
        )
        .is_empty()
    );
}
