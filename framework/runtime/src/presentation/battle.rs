//! Original ordinary and final encounters: layer order, palette ranges and input rectangles.
use super::*;
use std::sync::OnceLock;

const WHITE: [u8; 4] = [255, 255, 255, 255];
const RED: [u8; 4] = [255, 0, 0, 255];
const FINAL_CARD_CLOCKS: &str = "_finalCardClocks";

/// 004411fa/004412cb construct five independent hover/selection FLIC objects.
/// 004435d8/00443665 update only the visible object, without resetting it when
/// the pointer leaves. 004585c0 advances at most once after a strict deadline;
/// its first expired call decodes frame zero instead of skipping that frame.
pub(super) fn update(
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &mut PresentationState,
    elapsed_ms: u32,
) {
    if ui.screen != Screen::Game
        || s(snapshot, "/pending/kind") != "battle"
        || !matches!(s(snapshot, "/pending/game"), "ordinary" | "final")
        || ui
            .runtime
            .battle_button_release_frame
            .is_some_and(|frame| ui.runtime.frame_number > frame)
    {
        ui.runtime.battle_button_release_frame = None;
    }
    if ui.screen != Screen::Game {
        return;
    }
    if s(snapshot, "/pending/kind") != "battle" || s(snapshot, "/pending/game") != "final" {
        if let Some(profile) = ui.profile.as_object_mut() {
            profile.remove(FINAL_CARD_CLOCKS);
        }
        return;
    }
    let st = &snapshot["pending"]["state"];
    if !["hover", "selected"].iter().all(|name| {
        let tracks = a(&ui.profile[FINAL_CARD_CLOCKS], &format!("/{name}"));
        tracks.len() == 5 && tracks.iter().all(Value::is_object)
    }) {
        let tracks = vec![json!({"frame":0,"lastTick":0,"first":true}); 5];
        // Legacy saves have no presentation tracks. Their fresh native objects
        // still observe the battle's sampled time, including time before restore.
        let clock = st["clockMs"]
            .as_u64()
            .unwrap_or(0)
            .saturating_sub(u64::from(elapsed_ms));
        ui.profile[FINAL_CARD_CLOCKS] = json!({"clock":clock,"hover":tracks,"selected":tracks});
    }
    let visible =
        !["opening", "intro", "shop"].contains(&s(st, "/phase")) && !b(st, "/cardsMoving");
    let hovered = ui.hover.clone();
    let clocks = &mut ui.profile[FINAL_CARD_CLOCKS];
    let clock = clocks["clock"]
        .as_u64()
        .unwrap_or(0)
        .saturating_add(u64::from(elapsed_ms));
    clocks["clock"] = json!(clock);
    for (name, address) in [("hover", 0x496094), ("selected", 0x496098)] {
        let resource = final_resource(&c.rules["finalBattle"], address);
        let interval = n(resource, "/frameDurationMs").max(1) as u64;
        let frames = n(resource, "/frameCount").max(1) as u64;
        let captured = st["drawnCombat"]["hand"].is_array();
        let hand = a(
            st,
            if captured {
                "/drawnCombat/hand"
            } else {
                "/cards"
            },
        );
        for (index, card) in hand.iter().enumerate() {
            let i = if captured {
                n(card, "/slot").clamp(0, 4) as usize
            } else {
                index.min(4)
            };
            let wanted = visible
                && if name == "hover" {
                    hovered.as_deref() == Some(&format!("final-card-{i}"))
                } else {
                    b(card, "/selected")
                };
            let track = &mut clocks[name][i];
            if !wanted || clock.saturating_sub(track["lastTick"].as_u64().unwrap_or(0)) <= interval
            {
                continue;
            }
            track["lastTick"] = json!(clock);
            if track["first"].as_bool().unwrap_or(true) {
                track["first"] = json!(false);
            } else {
                track["frame"] =
                    json!((track["frame"].as_u64().unwrap_or(0) % frames + 1) % frames);
            }
        }
    }
}

fn attack_release_visible(ui: &PresentationState) -> bool {
    ui.runtime
        .battle_button_release_frame
        .is_some_and(|frame| ui.runtime.frame_number <= frame)
}

fn label(
    f: &mut SceneFrame,
    id: &str,
    value: impl Into<String>,
    x: i32,
    y: i32,
    size: u32,
    color: [u8; 4],
    bold: bool,
) {
    text(f, id, value, Rect::new(x, y, 640, size + 4), color);
    if let Some(t) = f.texts.last_mut() {
        t.font = TextFont::Gdi { size, bold };
        t.line_height = size;
    }
}
fn at(f: &mut SceneFrame, id: &str, meta: &Value, x: i32, y: i32, z: i32) -> Option<usize> {
    let index = image(f, id, meta, z)?;
    f.sprites[index].x = x;
    f.sprites[index].y = y;
    Some(index)
}
fn versus_at(f: &mut SceneFrame, id: &str, meta: &Value, x: i32, y: i32, z: i32) {
    if let Some(index) = at(f, id, meta, x, y, z) {
        // 00434937 installs the left-door palette before all four BMPs are
        // constructed. Their mode-0 path still converts through StretchBlt;
        // numeric key 1 is applied to the converted destination indices.
        static DATA: OnceLock<Value> = OnceLock::new();
        let maps = DATA.get_or_init(|| {
            serde_json::from_str(include_str!(
                "../../../data/catalog/native-battle-versus-gdi.json"
            ))
            .expect("embedded original battle VS GDI catalog")
        });
        f.sprites[index].index_map = a(&maps["indexMaps"][s(meta, "/resource")], "")
            .iter()
            .map(|pair| [n(pair, "/0") as u8, n(pair, "/1") as u8])
            .collect();
    }
}
fn portrait_index_map(
    background: usize,
    sex: usize,
    class: usize,
    enemy: usize,
    resource: &str,
) -> Vec<[u8; 2]> {
    // 00433785..004337EF install the constructor palette before 0042F400
    // creates all eight portraits. Later effects replace only 62..101; the
    // already converted destination indices, including aliases, stay fixed.
    static DATA: OnceLock<Value> = OnceLock::new();
    let data = DATA.get_or_init(|| {
        serde_json::from_str(include_str!(
            "../../../data/catalog/native-battle-portraits-gdi.json"
        ))
        .expect("embedded original battle portrait GDI catalog")
    });
    let Some(group) = data["resources"][resource].as_u64() else {
        return Vec::new();
    };
    if background >= 9 || sex >= 2 || class >= 31 || enemy >= 15 {
        return Vec::new();
    }
    let context = ((background * 2 + sex) * 31 + class) * 15 + enemy;
    let pair = n(&data["contexts"][context], "") as usize;
    let map = n(&data["contextMaps"][pair][group as usize], "") as usize;
    a(&data["maps"][map], "")
        .iter()
        .map(|pair| [n(pair, "/0") as u8, n(pair, "/1") as u8])
        .collect()
}
fn portrait_at(f: &mut SceneFrame, id: &str, meta: &Value, x: i32, y: i32, context: [usize; 4]) {
    if let Some(index) = at(f, id, meta, x, y, 70) {
        let [background, sex, class, enemy] = context;
        f.sprites[index].index_map =
            portrait_index_map(background, sex, class, enemy, s(meta, "/resource"));
    }
}
fn retained_index_map(context: [usize; 4], resource: &str) -> Option<Vec<[u8; 2]>> {
    // 00433785..004337EF install all five palette bands before the
    // background, panels and other retained BMPs are constructed. Effects
    // later replace 62..101 without rebuilding these converted surfaces.
    static DATA: OnceLock<Value> = OnceLock::new();
    let data = DATA.get_or_init(|| {
        serde_json::from_str(include_str!(
            "../../../data/catalog/native-battle-retained-gdi.json"
        ))
        .expect("embedded original battle retained BMP GDI catalog")
    });
    let [background, sex, class, enemy] = context;
    if background >= 9 || sex >= 2 || class >= 31 || enemy >= 15 {
        return None;
    }
    let group = data["resources"][resource].as_u64()? as usize;
    let context = ((background * 2 + sex) * 31 + class) * 15 + enemy;
    let pair = data["contexts"][context].as_u64()? as usize;
    let map = data["contextMaps"][pair][group].as_u64()? as usize;
    Some(
        a(&data["maps"][map], "")
            .iter()
            .map(|pair| [n(pair, "/0") as u8, n(pair, "/1") as u8])
            .collect(),
    )
}
fn ordinary_titles(f: &mut SceneFrame, r: &Value, st: &Value, context: [usize; 4], playing: bool) {
    let captured = a(st, "/drawnTitles");
    let masks: [u8; 2] = if captured.len() == 2 {
        std::array::from_fn(|side| (n(&captured[side], "") & 15) as u8)
    } else {
        // Old web captures did not retain draw calls. Keep their existing
        // display until the next core tick records an exact frame mask.
        let visible = [
            b(st, "/strongAttack") && b(st, "/playerAttacking") && n(st, "/attackPhase") == 1,
            b(st, "/enemyAttacking") && n(st, "/attackPhase") == 4 && n(st, "/enemyEffect") == 1,
        ];
        std::array::from_fn(|side| {
            if !playing || b(st, "/resultStarted") || !visible[side] {
                return 0;
            }
            a(
                st,
                if side == 0 {
                    "/playerPortraitTimers"
                } else {
                    "/enemyPortraitTimers"
                },
            )
            .iter()
            .take(4)
            .enumerate()
            .fold(0, |mask, (slot, timer)| {
                mask | if timer.as_i64() == Some(0) {
                    1 << slot
                } else {
                    0
                }
            })
        })
    };
    let [_, sex, _, enemy] = context;
    for (side, mask) in masks.into_iter().enumerate() {
        if mask == 0 {
            continue;
        }
        let titles = if side == 1 {
            &r["enemyPortraits"][enemy]
        } else {
            let (stage, career) = (n(st, "/input/stage"), n(st, "/input/career"));
            // 0042F624..0042F8C3 select student titles before career. Actor
            // selection and the constructor palette remain career-first.
            if stage < 5 || career < 0 {
                &r["studentPortraits"][sex][stage.clamp(0, 4) as usize]
            } else {
                &r["careerPortraits"][sex][career as usize]
            }
        };
        for slot in 0..4 {
            if mask & (1 << slot) == 0 {
                continue;
            }
            portrait_at(
                f,
                &format!(
                    "battle-{}-portrait-{slot}",
                    if side == 0 { "player" } else { "enemy" }
                ),
                &titles[slot],
                (if side == 0 { 300 } else { 200 }) + slot as i32 * 80,
                100,
                context,
            );
        }
    }
}
fn ordinary_captured_bitmaps(f: &mut SceneFrame, rules: &Value, st: &Value) -> bool {
    let draws = &st["drawnBitmaps"];
    if !draws.is_object() {
        return false;
    }
    let r = &rules["rendering"];
    let hand = a(draws, "/hand");
    for (order, draw) in hand.iter().enumerate() {
        let slot = n(draw, "/slot").max(0) as usize;
        let selected = b(draw, "/selected");
        let position = if selected {
            &r["selectedCardPositions"][slot]
        } else {
            &rules["cardPositions"][slot]
        };
        let mut id = format!("battle-card-{slot}");
        if hand[..order]
            .iter()
            .any(|previous| n(previous, "/slot") == slot as i32)
        {
            id.push_str(&format!("-repeat-{order}"));
        }
        at(
            f,
            &id,
            &r[if selected { "selectedCards" } else { "cards" }][n(draw, "/kind").max(0) as usize],
            if selected {
                n(position, "/0")
            } else {
                n(draw, "/x")
            },
            n(position, "/1"),
            30,
        );
    }
    for (position, draw) in a(draws, "/used").iter().enumerate() {
        let slot = n(draw, "/slot").max(0) as usize;
        let p = &r["comboCardPositions"][n(draws, "/comboCount").saturating_sub(1).max(0) as usize]
            [position];
        at(
            f,
            &format!("battle-used-card-{slot}"),
            &r["cards"][n(draw, "/kind").max(0) as usize],
            n(p, "/0"),
            n(p, "/1"),
            40,
        );
    }
    if let Some(effect) = draws["godEffect"].as_u64() {
        for slot in 0..8 {
            let word = if slot < 4 {
                slot
            } else {
                effect as usize * 4 + slot
            };
            at(
                f,
                &format!("battle-god-{slot}"),
                &r["words"][word],
                (if slot < 4 { 100 } else { 140 }) + (slot % 4) as i32 * 80,
                // 0042F216/0042F24E blit the words before the god FLIC.
                if slot < 4 { 50 } else { 120 },
                40,
            );
        }
    }
    true
}
fn crop(f: &mut SceneFrame, id: &str, meta: &Value, x: i32, y: i32, z: i32, source: Rect) {
    if let Some(index) = at(f, id, meta, x, y, z) {
        let sp = &mut f.sprites[index];
        sp.source = Some(source);
        sp.width = Some(source.width);
        sp.height = Some(source.height);
    }
}
fn strip(f: &mut SceneFrame, id: &str, meta: &Value, x: i32, y: i32, width: i32, z: i32) {
    if width <= 0 {
        return;
    }
    if let Some(index) = at(f, id, meta, x, y, z) {
        f.sprites[index].width = Some(width as u32);
        f.sprites[index].repeat = true;
    }
}
fn fill(f: &mut SceneFrame, id: &str, x: i32, y: i32, width: i32, height: i32, z: i32) {
    if width > 0 && height > 0 {
        f.fills.push(SceneFill {
            id: id.into(),
            bounds: Rect::new(x, y, width as u32, height as u32),
            color: [0, 0, 0, 255],
            z,
            ..Default::default()
        });
    }
}
fn find_meta<'a>(value: &'a Value, resource: &str) -> Option<&'a Value> {
    if s(value, "/resource") == resource && value.get("frameCount").is_some() {
        return Some(value);
    }
    match value {
        Value::Array(items) => items.iter().find_map(|v| find_meta(v, resource)),
        Value::Object(items) => items.values().find_map(|v| find_meta(v, resource)),
        _ => None,
    }
}
fn ordinary_animation(f: &mut SceneFrame, id: &str, layer: &Value, r: &Value, z: i32) {
    let mut meta = find_meta(r, s(layer, "/resource"))
        .cloned()
        .unwrap_or_else(|| layer.clone());
    if let (Some(meta), Some(layer)) = (meta.as_object_mut(), layer.as_object()) {
        meta.extend(layer.iter().map(|(k, v)| (k.clone(), v.clone())));
    }
    animation(f, id, &meta, z);
}
fn enabled_control(
    f: &mut SceneFrame,
    id: &str,
    label: &str,
    bounds: Rect,
    action: Action,
    enabled: bool,
    keys: &[&str],
) {
    control(f, id, label, bounds, action, keys);
    f.controls.last_mut().unwrap().enabled = enabled;
}
fn selected(v: &Value) -> bool {
    v.as_bool().unwrap_or(false)
}
// 00433f0e draws/polls the button before 00433f2d/00433f3a check
// the selected cards and enemy attack. An ineffective click still animates it.
fn attack_button_currently_visible(st: &Value) -> bool {
    s(st, "/phase") == "playing"
        && !b(st, "/help")
        && !b(st, "/resultStarted")
        && !b(st, "/won")
        && !b(st, "/lost")
        && !b(st, "/playerAttacking")
        && !b(st, "/dealing")
        && n(st, "/playerCooldown") < n(st, "/playerTenths") / 10
        && n(st, "/playerCooldown") <= n(st, "/playerSeconds")
}
fn attack_button_visible(st: &Value) -> bool {
    st.pointer("/drawnHud/attackButton")
        .and_then(Value::as_bool)
        .unwrap_or_else(|| attack_button_currently_visible(st))
}
fn attack_ready(st: &Value) -> bool {
    attack_button_currently_visible(st)
        && !b(st, "/enemyAttacking")
        && a(st, "/selected").iter().any(selected)
}

pub(super) fn compose(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &PresentationState,
) {
    let state = &snapshot["pending"]["state"];
    f.tick = Some(json!({ "type": "battleTick" }));
    f.hold_on_exit = true;
    if s(snapshot, "/pending/game") == "final" {
        final_battle(f, c, snapshot, state, ui);
    } else {
        let first_sprite = f.sprites.len();
        let first_control = f.controls.len();
        ordinary(f, c, snapshot, state, ui);
        if state["drawnScene"].is_object() && s(state, "/drawnScene/phase") != s(state, "/phase") {
            // This last submitted image belongs to an iteration that has
            // already returned. Its controls cannot accept another input.
            f.controls.truncate(first_control);
        }
        let context = [
            n(state, "/background"),
            n(state, "/input/sex"),
            n(state, "/playerClass"),
            n(state, "/enemy"),
        ]
        .map(|value| value.max(0) as usize);
        for sprite in &mut f.sprites[first_sprite..] {
            if !sprite.id.starts_with("versus-")
                && let Some(mapping) = retained_index_map(context, &sprite.resource_id)
            {
                sprite.index_map = mapping;
            }
        }
    }
}

mod ordinary;
pub(crate) use ordinary::*;

mod feedback;
pub(crate) use feedback::*;

/// Domain ticks record native Play/Stop calls, not sound-buffer lifetimes.
/// 0045A370 stops then plays at the retained cursor; only 0045A420 rewinds.
/// Feed these calls to the shared WAV queue so a cleared event array on the
/// next tick cannot truncate the PCM or restart a repeatedly played buffer.
pub(super) fn native_audio(
    c: &SceneContent<'_>,
    snapshot: &Value,
    previous: &Value,
) -> (Vec<(String, String)>, Vec<String>) {
    let mut plays = Vec::new();
    let mut stops = Vec::new();
    if s(snapshot, "/pending/kind") != "battle" {
        return (plays, stops);
    }
    let st = &snapshot["pending"]["state"];
    let old = &previous["pending"]["state"];
    let entered = previous["pending"]["kind"] != snapshot["pending"]["kind"]
        || previous["pending"]["game"] != snapshot["pending"]["game"];
    // A clock value identifies neither an input call nor a display iteration.
    // Keep the clock fallback for old saves with no recorded call identity.
    let new_calls = entered
        || if st["soundSerial"].is_number() {
            st["soundSerial"] != old["soundSerial"]
        } else {
            st["clockMs"] != old["clockMs"]
        };
    if s(snapshot, "/pending/game") == "final" {
        if !new_calls {
            return (plays, stops);
        }
        for cue in a(st, "/sounds") {
            let resource = s(cue, "");
            if !resource.is_empty() {
                plays.push((format!("final-cue-{resource}"), resource.to_owned()));
            }
        }
        for cue in a(st, "/soundStops") {
            stops.push(format!("final-cue-{}", s(cue, "")));
        }
    } else {
        let r = &c.rules["battle"]["rendering"]["sounds"];
        if b(st, "/showOpening") && (entered || !b(old, "/showOpening")) {
            plays.push(("battle-door".into(), s(r, "/closeDoor").into()));
        }
        if !new_calls {
            return (plays, stops);
        }
        for cue in a(st, "/sounds") {
            let name = s(cue, "");
            let resource = ordinary_cue(st, r, name);
            if !resource.is_empty() {
                plays.push((format!("battle-cue-{name}"), resource.into()));
            }
        }
        for cue in a(st, "/soundStops") {
            stops.push(format!("battle-cue-{}", s(cue, "")));
        }
    }
    (plays, stops)
}

mod final_battle;
pub(super) use final_battle::*;

mod final_controls;
pub(super) use final_controls::*;

#[cfg(all(test, framework_regression))]
crate::regression!("presentation/battle");
