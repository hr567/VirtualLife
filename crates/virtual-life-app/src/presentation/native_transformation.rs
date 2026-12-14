//! 00419740 captures the map twice and changes the actor at FLIC frame 35.
use super::*;

fn context(base: &Value, fields: &Value) -> Value {
    let mut snapshot = base.clone();
    if let Some(fields) = fields.as_object() {
        for (key, value) in fields {
            snapshot[key] = value.clone();
        }
    }
    snapshot["pending"] = Value::Null;
    snapshot["scene"] = Value::Null;
    snapshot
}
pub(super) fn cues(previous: &Value, next: &Value, effect: &Value) -> Vec<NativeCue> {
    if s(effect, "/type") != "careerChanged"
        || n(effect, "/beforeCareer") == n(effect, "/afterCareer")
    {
        return Vec::new();
    }
    vec![NativeCue {
        kind: "career-transformation".into(),
        data: json!({
            "before":context(previous, &effect["beforeContext"]),
            "after":context(next, &effect["afterContext"])
        }),
        ..Default::default()
    }]
}
pub(super) fn valid(cue: &NativeCue) -> bool {
    cue.kind == "career-transformation"
        && cue.frame < 74
        && cue.data["before"].is_object()
        && cue.data["after"].is_object()
}
pub(super) fn update(cue: &mut NativeCue) -> bool {
    if b(&cue.data, "/clockStarted") {
        cue.frame += 1;
    } else {
        cue.data["clockStarted"] = json!(true);
    }
    cue.frame >= 74
}
pub(super) fn compose(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    ui: &PresentationState,
    cue: &NativeCue,
) -> bool {
    if !valid(cue) {
        return false;
    }
    let snapshot = &cue.data[if cue.frame <= 35 { "before" } else { "after" }];
    // 00419841 and 00419ABF capture both actors at the current map camera.
    map::compose(f, c, snapshot, ui);
    // The two original offscreen captures contain only background map layers,
    // animated map objects and the player, before any spirits or HUD are drawn.
    f.sprites.retain(|sp| {
        sp.id.starts_with("map-") || ui.runtime.map.decorations.iter().any(|d| d.id == sp.id)
    });
    f.texts.clear();
    f.controls.clear();
    f.fills.clear();
    native_terrain::palette(f, c, snapshot, native_terrain::Phase::Ready);
    // 00419CB2 flips the last capture before 00419CBE recreates the HUD.
    // Actor replacement changes only 162..201; every captured frame still
    // uses the old portrait's 202..221, including the final bookend.
    let before = &cue.data["before"];
    let character = ((if s(before, "/player/sex") == "female" {
        31
    } else {
        0
    }) + n(before, "/life/stage")
        + n(before, "/life/profession").max(0))
    .clamp(0, 61) as usize;
    if let Some(face) = c.rules["characters"]["portraits"][character].as_str() {
        f.palette_sections.push((c.resolve(face), 202, 221));
    }
    let r = &native_shell::data()["transformation"];
    if cue.frame > 0 {
        f.palette_overrides.clear();
        let range = &r["paletteRange"];
        f.palette_sections.push((
            s(r, "/animation/resource").into(),
            n(range, "/first") as u8,
            n(range, "/last") as u8,
        ));
    }
    if (1..=72).contains(&cue.frame) {
        let i = image(f, "career-transformation", &r["animation"], 90).unwrap();
        f.sprites[i].frame = cue.frame - 1;
        f.sprites[i].transparent = Transparency::FirstPixel;
    }
    // 00419849 starts one buffer before the first picture is submitted. The
    // visual loop neither seeks it nor waits for it; 00419CB9 stops it only
    // after the final picture. Preserve an unfinished device cursor even
    // when the short PCM has less time than the animation's visual clock.
    let audio = cue.audio.as_ref().filter(|_| ui.runtime.device_audio);
    if !audio.is_some_and(|audio| audio.finished) {
        sound(
            f,
            "career-transformation",
            s(r, "/sound"),
            false,
            cue.serial,
        );
        let sound = f.sounds.last_mut().unwrap();
        sound.position_ms = Some(audio.map_or(cue.elapsed_ms, |audio| audio.position_ms));
        sound.preserve_cursor = ui.runtime.device_audio;
    }
    f.requests.push(SceneRequest::CursorHidden(true));
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transformation_preserves_native_bookends_and_switches_only_at_flc_frame_35() {
        let rules: Value =
            serde_json::from_str(include_str!("../../../../assets/catalog/rules.json")).unwrap();
        let maps: Value =
            serde_json::from_str(include_str!("../../../../assets/catalog/maps.json")).unwrap();
        let manifest: Value =
            serde_json::from_str(include_str!("../../../../assets/manifest.json")).unwrap();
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
}
