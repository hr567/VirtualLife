use super::*;
#[test]
fn end_image_accepts_both_original_held_mouse_buttons_and_keys() {
    let evidence: Value = serde_json::from_str(include_str!(
        "../../../../fixtures/original-ending-subtitle.json"
    ))
    .unwrap();
    assert!(
        a(&evidence, "/endImageInput")
            .iter()
            .any(|row| row["address"] == "00452D90" && row["bytes"] == "8b411c")
    );
    assert!(
        a(&evidence, "/mouseButtonState")
            .iter()
            .any(|row| row["address"] == "0045989C" && row["bytes"] == "894e1c")
    );
    let rules: Value = serde_json::from_str(include_str!(
        "../../../../../framework/data/catalog/rules.json"
    ))
    .unwrap();
    let empty = Value::Null;
    let content = SceneContent {
        manifest: &empty,
        maps: &empty,
        rules: &rules,
    };
    let mut frame = SceneFrame::default();
    compose(
        &mut frame,
        &content,
        &json!({"pending":{"state":{"phase":"endImage"}}}),
        &PresentationState::default(),
    );
    let control = frame
        .controls
        .iter()
        .find(|control| control.id == "ending-end-continue")
        .unwrap();
    assert_eq!(
        control.keys,
        ["Enter", "Space", "Escape", "MouseLeft", "MouseRight"]
    );
    assert!(control.native_held);
    assert_eq!(control.action, game("endingAction", "continue", None));
}
#[test]
fn movie_subtitles_follow_the_original_drawtext_alignment_and_rectangle() {
    let evidence: Value = serde_json::from_str(include_str!(
        "../../../../fixtures/original-ending-subtitle.json"
    ))
    .unwrap();
    assert_eq!(evidence["subtitle"]["flags"], 1);
    assert_eq!(evidence["subtitle"]["imported"]["name"], "DrawTextA");
    let rules: Value = serde_json::from_str(include_str!(
        "../../../../../framework/data/catalog/rules.json"
    ))
    .unwrap();
    let rules = &rules["epilogue"];
    let bounds = clip(&evidence["subtitle"]["rect"]);
    assert_eq!(rules["subtitleRect"], evidence["subtitle"]["rect"]);
    for victory in [false, true] {
        for (index, caption) in a(rules, &format!("/subtitles/{}", usize::from(victory)))
            .iter()
            .enumerate()
        {
            let mut frame = SceneFrame::default();
            let state = json!({"phase":"movie","victory":victory,"movie":{"phase":"subtitles","displayedSubtitle":index}});
            movie(&mut frame, &state, rules);
            let text = frame
                .texts
                .iter()
                .find(|text| text.id == "ending-subtitle")
                .unwrap();
            assert_eq!(text.text, s(caption, "/text"));
            assert!(
                text.centered,
                "Original DT_CENTER applies to both ending routes"
            );
            assert_eq!(text.bounds, bounds);
            assert_eq!(text.clip, Some(bounds));
        }
    }
}
#[test]
fn reincarnation_loads_its_original_cursor_before_the_first_pointer_input() {
    let rules: Value = serde_json::from_str(include_str!(
        "../../../../../framework/data/catalog/rules.json"
    ))
    .unwrap();
    let mut frame = SceneFrame::default();
    reincarnation(
        &mut frame,
        &rules["epilogue"]["choice"],
        &PresentationState::default(),
    );
    assert!(
        frame
            .required_resources
            .contains(&"install/bmp/end_mouse.bmp".into())
    );
    assert_eq!(frame.sprites[0].transparent, Transparency::Opaque);
    let cursor = frame
        .sprites
        .iter()
        .find(|sprite| sprite.id == "ending-cursor")
        .unwrap();
    assert_eq!((cursor.x, cursor.y), (-1000, -1000));
    assert_eq!(
        frame
            .controls
            .iter()
            .find(|control| control.id == "ending-choice-1")
            .unwrap()
            .action,
        game("endingAction", "choose", Some(1))
    );
}
#[test]
fn movie_frame_uses_saved_display_time_and_bounds() {
    let mut frame = SceneFrame::default();
    let rules = json!({"movie":"movie.webm","outro":"outro.webm","lossOutro":"loss.webm","music":"music.wav","video":{"x":0,"y":60,"width":640,"height":360,"scanlines":true}});
    let state = json!({"phase":"movie","victory":true,"movie":{"phase":"outro","clockMs":4000,"displayedVideoTimeMs":1234}});
    movie(&mut frame, &state, &rules);
    let video = frame.video.unwrap();
    assert_eq!(video.resource_id, "outro.webm");
    assert_eq!(video.time_ms, 1234);
    assert_eq!(video.bounds, Rect::new(0, 60, 640, 360));
    let mut loss = state.clone();
    loss["victory"] = json!(false);
    let mut frame = SceneFrame::default();
    movie(&mut frame, &loss, &rules);
    assert_eq!(frame.video.unwrap().resource_id, "loss.webm");
}
#[test]
fn summary_uses_wrapped_gbk_and_dynamic_palette() {
    for (background, index_map) in [
        ("cd/data/evaluate/bg/edw05.bmp", &[[1, 0]][..]),
        ("cd/data/evaluate/bg/edm02.bmp", &[][..]),
    ] {
        let mut frame = SceneFrame::default();
        summary(
            &mut frame,
            &json!({"background":background,"showText":true,"scrollY":2,"palette":[[12,13,14]],"paragraphs":[{"text":"ignored annotation","bytes":[65,10,66],"x":110,"y":20,"height":40}]}),
            &json!({"clip":[100,10,500,450],"fontSize":16,"lineHeight":20}),
        );
        assert_eq!(frame.sprites[0].transparent, Transparency::Opaque);
        assert_eq!(frame.sprites[0].index_map, index_map);
        assert_eq!(frame.palette_rgba, Some(vec![12, 13, 14, 255]));
        assert_eq!(frame.texts[0].text, "A\nB");
        assert_eq!(frame.texts[0].bounds.y, 22);
        assert!(frame.texts[0].edge_palette);
    }
}
#[test]
fn summary_requires_both_actor_images_before_they_are_visible() {
    let mut frame = SceneFrame::default();
    summary(
        &mut frame,
        &json!({"background":"summary.bmp","actor":{"resource":"actor.flc"},"portrait":"portrait.bmp","showActor":false}),
        &Value::Null,
    );
    assert!(frame.summary.is_none());
    assert_eq!(frame.required_resources, ["actor.flc", "portrait.bmp"]);
}
