use super::*;

fn catalogs() -> (Value, Value) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let metadata: Value = serde_json::from_slice(
        &virtual_life_integration::read(root.join("assets/catalog/native-profile.json")).unwrap(),
    )
    .unwrap();
    (json!({"_nativeProfile":metadata}), Value::Null)
}
fn state() -> PresentationState {
    PresentationState {
        screen: Screen::Profile,
        profile: json!({"name":"丁马克","sex":"male","birthMonth":1,"birthDay":1,"bloodType":"A"}),
        ..Default::default()
    }
}
fn field(frame: &SceneFrame, id: &str) -> (String, Value) {
    match &frame.controls.iter().find(|v| v.id == id).unwrap().action {
        Action::Ui(UiAction::SetField { field, value }) => (field.clone(), value.clone()),
        _ => panic!("creator field control"),
    }
}
#[test]
fn profile_uses_original_buttons_fonts_blood_and_zodiac() {
    let (manifest, empty) = catalogs();
    let c = SceneContent {
        manifest: &manifest,
        maps: &empty,
        rules: &empty,
    };
    let mut frame = SceneFrame::default();
    profile(&mut frame, &c, &state());
    assert_eq!(frame.controls.len(), 11);
    assert!(
        frame
            .texts
            .iter()
            .all(|v| matches!(v.font, TextFont::Original) && v.palette_index == Some(31))
    );
    assert_eq!(
        frame
            .sprites
            .iter()
            .find(|v| v.id == "profile-male")
            .unwrap()
            .frame,
        2
    );
    assert_eq!(
        frame
            .sprites
            .iter()
            .find(|v| v.id == "profile-female")
            .unwrap()
            .frame,
        0
    );
    assert_eq!(
        frame
            .sprites
            .iter()
            .find(|v| v.id == "profile-zodiac")
            .unwrap()
            .resource_id,
        "install/bmp/pm04k12.bmp"
    );
    assert_eq!(
        frame
            .sprites
            .iter()
            .find(|v| v.id == "profile-name")
            .unwrap()
            .y,
        91
    );
    assert_eq!(
        field(&frame, "profile-blood-next"),
        ("bloodType".into(), json!("AB"))
    );
    assert_eq!(
        field(&frame, "profile-blood-previous"),
        ("bloodType".into(), json!("O"))
    );
}
#[test]
fn profile_preserves_original_february29_table_and_unclamped_month_change() {
    let (manifest, empty) = catalogs();
    let c = SceneContent {
        manifest: &manifest,
        maps: &empty,
        rules: &empty,
    };
    let mut ui = state();
    ui.profile["birthDay"] = json!(31);
    let mut january = SceneFrame::default();
    profile(&mut january, &c, &ui);
    assert_eq!(
        field(&january, "profile-month-next"),
        ("birthMonth".into(), json!(2))
    );
    ui.profile["birthMonth"] = json!(2);
    let mut february = SceneFrame::default();
    profile(&mut february, &c, &ui);
    assert_eq!(
        february
            .texts
            .iter()
            .find(|v| v.id == "profile-day-value")
            .unwrap()
            .text,
        "31"
    );
    assert_eq!(field(&february, "profile-day-previous").1, json!(30));
    assert_eq!(field(&february, "profile-day-next").1, json!(1));
    ui.profile["birthDay"] = json!(1);
    let mut first = SceneFrame::default();
    profile(&mut first, &c, &ui);
    assert_eq!(field(&first, "profile-day-previous").1, json!(29));
}
#[test]
fn profile_actor_cursors_survive_gender_changes_and_buttons_advance_together() {
    let (manifest, empty) = catalogs();
    let c = SceneContent {
        manifest: &manifest,
        maps: &empty,
        rules: &empty,
    };
    let mut ui = state();
    super::super::clocks::update_presentation(&c, &empty, &mut ui, 0);
    super::super::clocks::update_presentation(&c, &empty, &mut ui, 101);
    assert_eq!(ui.runtime.animations["profile-actor-0"].frame, 1);
    assert_eq!(ui.runtime.animations["profile-actor-1"].frame, 0);
    super::super::clocks::update_presentation(&c, &empty, &mut ui, 14);
    assert_eq!(ui.runtime.animations["profile-confirm-0"].frame, 1);
    assert_eq!(ui.runtime.animations["profile-confirm-1"].frame, 1);
    ui.profile["sex"] = json!("female");
    super::super::clocks::update_presentation(&c, &empty, &mut ui, 1000);
    assert_eq!(ui.runtime.animations["profile-actor-0"].frame, 1);
    assert_eq!(ui.runtime.animations["profile-actor-1"].frame, 0);
    super::super::clocks::update_presentation(&c, &empty, &mut ui, 101);
    assert_eq!(ui.runtime.animations["profile-actor-1"].frame, 1);
    ui.profile["sex"] = json!("male");
    super::super::clocks::update_presentation(&c, &empty, &mut ui, 0);
    assert_eq!(ui.runtime.animations["profile-actor-0"].frame, 2);
}
