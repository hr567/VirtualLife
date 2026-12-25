use super::*;
use crate::pixels::{ImageBank, PixelCanvas};
use std::{path::PathBuf, sync::OnceLock};
use virtual_life_core::{GameCommand, GameSession, Profile};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn catalogs() -> &'static (Value, Value, Value, Value, Value) {
    static DATA: OnceLock<(Value, Value, Value, Value, Value)> = OnceLock::new();
    DATA.get_or_init(|| {
        let read = |path: &str| {
            serde_json::from_slice::<Value>(
                &virtual_life_integration::read(root().join(path)).unwrap(),
            )
            .unwrap()
        };
        let mut manifest = read("assets/manifest.json");
        manifest["_objects"] = Value::Object(
            a(&manifest, "/objects")
                .iter()
                .map(|o| (s(o, "/sha256").to_owned(), o.clone()))
                .collect(),
        );
        manifest["_nativeProfile"] = read("assets/catalog/native-profile.json");
        let maps = read("assets/catalog/maps.json");
        let rules = read("assets/catalog/rules.json");
        let mut domain = maps.clone();
        domain["rules"] = rules.clone();
        domain["events"] = read("assets/catalog/events.json");
        domain["questionnaires"] = read("assets/catalog/questionnaires.json");
        (
            manifest,
            maps,
            rules,
            domain,
            read("tests/fixtures/original-hud-faceback.json"),
        )
    })
}

fn started() -> GameSession {
    let mut session = GameSession::from_content(catalogs().3.clone()).unwrap();
    let result = session.send(GameCommand::NewGame {
        seq: 0,
        seed: 1,
        length_preset: None,
        profile: Profile {
            name: "底板".into(),
            sex: "male".into(),
            birth_month: 1,
            birth_day: 1,
            blood_type: "A".into(),
        },
    });
    assert!(result.ok, "{:?}", result.error);
    session
}

fn cheat(session: &mut GameSession, code: &str) {
    let result = session.send(GameCommand::Cheat {
        seq: 0,
        code: code.into(),
    });
    assert!(result.ok, "{:?}", result.error);
}

fn snapshot(session: &GameSession) -> Value {
    serde_json::to_value(session.snapshot()).unwrap()
}

fn content() -> SceneContent<'static> {
    let (manifest, maps, rules, _, _) = catalogs();
    SceneContent {
        manifest,
        maps,
        rules,
    }
}

fn draw(frame: &SceneFrame) -> PixelCanvas {
    let manifest = &catalogs().0;
    let mut bank = ImageBank::default();
    for id in frame
        .sprites
        .iter()
        .map(|sp| &sp.resource_id)
        .chain(frame.sprites.iter().filter_map(|sp| sp.palette.as_ref()))
        .chain(frame.palette.iter())
        .chain(frame.palette_sections.iter().map(|part| &part.0))
    {
        if bank.has(id) {
            continue;
        }
        let hash = s(&manifest["resources"][id], "/sha256");
        bank.insert(
            id.clone(),
            virtual_life_integration::read(root().join(s(&manifest["_objects"][hash], "/path")))
                .unwrap(),
        );
    }
    let mut canvas = PixelCanvas::default();
    canvas.compose(frame, &mut bank);
    assert!(bank.failures.is_empty(), "{:?}", bank.failures);
    canvas
}

#[test]
fn longlife_faceback_matches_original_gdi_and_stays_below_hud_portrait() {
    let mut session = started();
    cheat(&mut session, "longlife");
    let ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    let frame = super::super::compose(&content(), &snapshot(&session), &ui);
    let backing = frame
        .sprites
        .iter()
        .find(|sp| sp.id == "hud-faceback")
        .expect("longlife must draw the original portrait backing")
        .clone();
    let fixture = &catalogs().4;
    let portrait = frame
        .sprites
        .iter()
        .find(|sp| sp.id == "portrait")
        .unwrap()
        .resource_id
        .clone();
    let mask = a(fixture, "/portraitMasks")
        .iter()
        .find(|row| s(row, "/portrait") == portrait)
        .unwrap();
    assert_eq!(backing.resource_id, s(&fixture["draw"], "/resource"));
    assert_eq!(
        (backing.x, backing.y),
        (n(&fixture["draw"], "/x"), n(&fixture["draw"], "/y"))
    );
    assert_eq!(backing.transparent, Transparency::Opaque);
    assert_eq!(backing.palette.as_deref(), Some("install/bmp/pm06a010.bmp"));
    for sprite in frame
        .sprites
        .iter()
        .filter(|sp| sp.id.starts_with("pm06a01") || sp.id == "portrait")
    {
        assert!(backing.z < sprite.z, "backing must precede {}", sprite.id);
    }

    let mut isolated = frame.clone();
    isolated.sprites = vec![backing];
    isolated.texts.clear();
    isolated.fills.clear();
    let canvas = draw(&isolated);
    let mut fnv = 2166136261_u32;
    for y in 34..147 {
        for x in 541..629 {
            for &byte in &canvas.rgba[(y * 640 + x) * 4..(y * 640 + x + 1) * 4] {
                fnv = (fnv ^ u32::from(byte)).wrapping_mul(16777619);
            }
        }
    }
    assert_eq!(u64::from(fnv), fixture["contexts"]["faceback"]["images"]["install/bmp/faceback.bmp"]["colorKeyedBlackRgbaFnv32"].as_u64().unwrap(),
        "every backing pixel, including original source237/245 rounding, must match offscreen GDI");

    let mut layered = frame;
    layered
        .sprites
        .retain(|sp| ["hud-faceback", "pm06a012", "portrait"].contains(&sp.id.as_str()));
    layered.texts.clear();
    layered.fills.clear();
    let shown = draw(&layered);
    layered.sprites.retain(|sp| sp.id != "hud-faceback");
    let hidden = draw(&layered);
    let changed = shown
        .rgba
        .chunks_exact(4)
        .zip(hidden.rgba.chunks_exact(4))
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(changed as i32, n(mask, "/visiblePixels"), "{portrait}");
    for sample in a(mask, "/samples") {
        let at = (n(sample, "/1") as usize * 640 + n(sample, "/0") as usize) * 4;
        let expected: Vec<u8> = a(sample, "")
            .iter()
            .skip(2)
            .map(|v| v.as_u64().unwrap() as u8)
            .collect();
        assert_eq!(&shown.rgba[at..at + 4], expected);
    }
}

#[test]
fn longlife_effect_context_does_not_inherit_a_future_selector() {
    let mut session = started();
    let ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    for (code, expected) in [("longlife", false), ("workstar", true)] {
        let previous = snapshot(&session);
        let context = session.presentation_context();
        cheat(&mut session, code);
        let next = snapshot(&session);
        let effect = json!({"type":"experienceLevelChanged", "beforeLevel":1, "afterLevel":2, "context":context});
        let cue = native_map_events::cues(&content(), &previous, &next, &effect)
            .pop()
            .unwrap();
        let mut frame = SceneFrame::default();
        assert!(native_map_events::compose(
            &mut frame,
            &content(),
            &ui,
            &cue
        ));
        assert_eq!(
            frame.sprites.iter().any(|sp| sp.id == "hud-faceback"),
            expected,
            "an earlier effect must retain its own longlife visibility while the current selector becomes {code}"
        );
    }
}
