//! Original ordinary and final encounters: layer order, palette ranges and input rectangles.
use super::*;
use std::sync::OnceLock;

#[cfg(test)]
#[path = "battle_versus_gdi_tests.rs"]
mod versus_gdi_tests;

#[cfg(test)]
#[path = "battle_portraits_gdi_tests.rs"]
mod portraits_gdi_tests;

#[cfg(test)]
#[path = "battle_card_draws_tests.rs"]
mod card_draws_tests;

#[cfg(test)]
#[path = "battle_retained_gdi_tests.rs"]
mod retained_gdi_tests;

#[cfg(test)]
#[path = "battle_damage_text_tests.rs"]
mod damage_text_tests;
#[cfg(test)]
#[path = "battle_hud_draws_tests.rs"]
mod hud_draws_tests;
#[cfg(test)]
#[path = "battle_phase_draws_tests.rs"]
mod phase_draws_tests;

#[cfg(test)]
#[path = "final_battle_draws_tests.rs"]
mod final_battle_draws_tests;

#[cfg(test)]
#[path = "battle_help_draws_tests.rs"]
mod battle_help_draws_tests;

#[cfg(test)]
#[path = "battle_help_compat_tests.rs"]
mod battle_help_compat_tests;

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
                "../../../../assets/catalog/native-battle-versus-gdi.json"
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
            "../../../../assets/catalog/native-battle-portraits-gdi.json"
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
            "../../../../assets/catalog/native-battle-retained-gdi.json"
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

fn ordinary_versus_portrait(st: &Value) -> usize {
    let stage = n(st, "/input/stage");
    let career = n(st, "/input/career");
    if stage < 2 {
        25
    } else if stage < 4 {
        26
    } else if stage == 4 {
        27
    } else if career < 0 {
        28
    } else {
        career as usize
    }
}

fn require_battle_art<'a>(f: &mut SceneFrame, images: impl IntoIterator<Item = &'a Value>) {
    f.required_resources.extend(
        images
            .into_iter()
            .filter_map(|image| image["resource"].as_str())
            .map(str::to_owned),
    );
}

fn ordinary_versus(
    f: &mut SceneFrame,
    rules: &Value,
    snapshot: &Value,
    st: &Value,
    [enemy, sex, class]: [usize; 3],
) {
    let r = &rules["rendering"];
    f.palette = Some(s(&r["versusDoors"][0], "/resource").into());
    let left = n(st, "/openingLeftX");
    let right = n(st, "/openingRightX") - 228;
    for (side, x) in [left, 228 + right].into_iter().enumerate() {
        versus_at(
            f,
            &format!("versus-door-{side}"),
            &r["versusDoors"][side],
            x,
            0,
            1,
        );
    }
    let portrait = ordinary_versus_portrait(st);
    versus_at(
        f,
        "versus-enemy",
        &r["versusEnemyPortraits"][enemy],
        23 + left,
        24,
        2,
    );
    versus_at(
        f,
        "versus-player",
        &r["versusPlayerPortraits"][sex][portrait],
        523 + right,
        347,
        2,
    );
    let rank = n(&st["persistent"]["enemies"][enemy], "/rank");
    for (i, value, x, y) in [
        (0, s(&rules["enemyNames"][enemy], "").to_owned(), 34, 161),
        (1, (rank + 1).to_string(), 34, 213),
        (
            2,
            s(&rules["enemyDescriptions"][enemy], "").to_owned(),
            34,
            267,
        ),
        (
            3,
            if rank == 9 {
                "0".into()
            } else {
                n(st, "/enemyHp").to_string()
            },
            34,
            322,
        ),
        (4, s(snapshot, "/player/name").to_owned(), 526, 137),
        (5, n(st, "/input/lifeLevel").to_string(), 556, 189),
        (6, s(&r["classNames"][sex][class], "").to_owned(), 526, 243),
        (7, n(st, "/hp").to_string(), 504, 298),
    ] {
        label(
            f,
            &format!("versus-label-{i}"),
            value,
            x + if i < 4 { left } else { right },
            y,
            16,
            WHITE,
            false,
        );
    }
}

fn ordinary_help_image(f: &mut SceneFrame, rendering: &Value, state: &Value, background: usize) {
    if background < 5 {
        image(
            f,
            "battle-foreground",
            &rendering["backgroundOverlays"][background],
            10,
        );
    }
    let track = if state["drawnHelp"].is_object() {
        &state["drawnHelp"]["animation"]
    } else {
        &state["tracks"][format!("help{}", n(state, "/helpPage"))]
    };
    ordinary_animation(f, "battle-help", track, rendering, 20);
}

fn ordinary(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    snapshot: &Value,
    st: &Value,
    ui: &PresentationState,
) {
    let rules = &c.rules["battle"];
    let r = &rules["rendering"];
    let phase = st
        .pointer("/drawnScene/phase")
        .and_then(Value::as_str)
        .unwrap_or_else(|| s(st, "/phase"));
    let enemy = n(st, "/enemy").max(0) as usize;
    let sex = n(st, "/input/sex").max(0) as usize;
    let class = n(st, "/playerClass").max(0) as usize;
    let background = n(st, "/background").max(0) as usize;
    let opening = b(st, "/showOpening");
    let resumed_from_help = st["helpBackdrop"].is_object();
    let intro_drawn = s(st, "/drawnScene/phase") == "intro";
    let returning_to_intro =
        intro_drawn && !b(st, "/help") && !resumed_from_help && st["drawnHelp"].is_object();
    let help =
        b(st, "/help") || st["drawnHelp"].is_object() && !resumed_from_help && !returning_to_intro;
    f.hold_while_loading = true;
    if help || opening && n(st, "/persistent/visits") == 0 {
        // Load the whole guide once so a page change cannot become a network wait.
        require_battle_art(f, a(r, "/effectOverlays").iter().take(9));
    }
    if phase != "reward" {
        // These layers must be available before a dialogue can advance or a hand can be dealt.
        for group in ["panels", "cards", "selectedCards", "hpDigits"] {
            require_battle_art(f, a(r, &format!("/{group}")));
        }
        require_battle_art(
            f,
            [
                &r["backgrounds"][background],
                &r["actors"][sex][class][0],
                &r["enemyActors"][enemy][0],
                &r["timeDigits"],
                &r["healthBar"],
                &r["attackButton"],
            ],
        );
    }
    sound(f, "battle-music", s(r, "/sounds/music"), true, 0);
    if opening {
        // The portraits are still offscreen when the doors start moving.
        require_battle_art(f, a(r, "/versusDoors"));
        require_battle_art(
            f,
            [
                &r["versusEnemyPortraits"][enemy],
                &r["versusPlayerPortraits"][sex][ordinary_versus_portrait(st)],
            ],
        );
        f.required_resources.extend(
            [
                "install/font/ascfont.16",
                "install/font/stdfont.16",
                crate::font::UI_FONT_RESOURCE,
            ]
            .map(str::to_owned),
        );
        let handoff = phase == "intro" && (intro_drawn || st["drawnHelp"].is_object());
        if !handoff {
            ordinary_versus(f, rules, snapshot, st, [enemy, sex, class]);
            return;
        }
    }
    if let Some(i) = image(f, "battle-background", &r["backgrounds"][background], 0) {
        f.camera = CameraState::new(format!("battle-{background}"));
        f.sprites[i].role = Role::Backdrop;
    }
    f.palette = Some(s(&r["backgrounds"][background], "/resource").into());
    for (meta, first, last) in [
        (&r["panels"][2], 142, 161),
        (&r["cards"][0], 202, 254),
        (&r["enemyActors"][enemy][0], 102, 141),
        (&r["actors"][sex][class][0], 162, 201),
    ] {
        f.palette_sections
            .push((s(meta, "/resource").into(), first, last));
    }
    if phase != "intro" && !s(st, "/paletteResource").is_empty() {
        f.palette_sections
            .push((s(st, "/paletteResource").into(), 62, 101));
    }
    if phase == "reward" && !help {
        reward(f, st, &r["bonus"]);
        control(
            f,
            "battle-reward",
            "完成战斗奖励",
            Rect::new(0, 0, 0, 0),
            game("battleAction", "finishRewardAnimation", None),
            &["Escape:up", "MouseRight"],
        );
        f.controls.last_mut().unwrap().native_held = true;
        return;
    }
    // The intro, help, and combat loops all query 00459A20.
    f.sampled_mouse_release = true;
    if help {
        // 00432DE0 polls mouse input without blitting a cursor.
        f.requests.push(SceneRequest::CursorHidden(true));
        // 00432DE0 submits the page it drew before accepting the input that
        // resets the next page. The ninth page also has its own final submit.
        ordinary_help_image(f, r, st, background);
        if b(st, "/help") {
            control(
                f,
                "battle-help-next",
                "下一页战斗教学",
                Rect::new(0, 0, 640, 480),
                game("battleAction", "requestHelpNext", None),
                &["Enter"],
            );
        }
        return;
    }
    let playing = phase != "intro";
    if playing {
        for (index, panel) in a(r, "/panels").iter().enumerate() {
            image(f, &format!("battle-panel-{index}"), panel, 1);
        }
        for digit in 0..2 {
            let number = if digit == 0 {
                n(st, "/remaining") / 10
            } else {
                n(st, "/remaining") % 10
            };
            crop(
                f,
                &format!("battle-time-{digit}"),
                &r["timeDigits"],
                304 + digit * 16,
                37,
                2,
                Rect::new(0, number * 23, 16, 23),
            );
        }
        at(f, "battle-help-marker", &r["healthBar"], 620, 0, 2);
        ordinary_health(f, st, r);
    }
    let actor_resources: Vec<&str> = a(&r["actors"][sex][class], "")
        .iter()
        .chain(a(&r["enemyActors"][enemy], ""))
        .map(|v| s(v, "/resource"))
        .collect();
    let mut effects_started = false;
    for (i, layer) in a(st, "/layers").iter().enumerate() {
        let resource = s(layer, "/resource");
        let actor = actor_resources.contains(&resource);
        let ready = a(r, "/healthFlares")
            .iter()
            .any(|v| s(v, "/resource") == resource);
        if !ready && !actor {
            effects_started = true;
        }
        ordinary_animation(
            f,
            &format!("battle-layer-{i}"),
            layer,
            r,
            if ready {
                5
            } else if actor && !effects_started {
                10 + i as i32
            } else {
                40 + i as i32
            },
        );
    }
    if a(st, "/layers").is_empty() {
        for (i, name) in [
            format!("player{}", n(st, "/playerActor")),
            format!("enemy{}", n(st, "/enemyActor")),
        ]
        .iter()
        .enumerate()
        {
            ordinary_animation(
                f,
                &format!("battle-initial-{i}"),
                &st["tracks"][name],
                r,
                10 + i as i32,
            );
        }
    }
    if background < 5 {
        image(
            f,
            "battle-foreground",
            &r["backgroundOverlays"][background],
            25,
        );
    }
    for i in 5..8 {
        if playing || i == 5 {
            image(f, &format!("battle-front-panel-{i}"), &r["panels"][i], 26);
        }
    }
    // The original helpers draw before hand compaction and phase/result
    // changes. Old saves keep their former inference until their next tick.
    if !ordinary_captured_bitmaps(f, rules, st) && playing && !b(st, "/resultStarted") {
        for i in 0..n(st, "/cardCount").max(0) as usize {
            let card = &st["cards"][i];
            let is_selected = selected(&st["selected"][i]) && !b(st, "/dealing");
            let position = if is_selected {
                &r["selectedCardPositions"][i]
            } else {
                &rules["cardPositions"][i]
            };
            let x = if is_selected {
                n(position, "/0")
            } else {
                n(&st["cardX"][i], "")
            };
            at(
                f,
                &format!("battle-card-{i}"),
                &r[if is_selected {
                    "selectedCards"
                } else {
                    "cards"
                }][n(card, "/kind").max(0) as usize],
                x,
                n(position, "/1"),
                30,
            );
        }
        if b(st, "/playerAttacking") && n(st, "/attackPhase") == 0 {
            let mut slot = 0;
            for i in 0..n(st, "/cardCount").max(0) as usize {
                if selected(&st["usedSelected"][i]) {
                    let p = &r["comboCardPositions"]
                        [n(st, "/comboCount").saturating_sub(1) as usize][slot];
                    slot += 1;
                    at(
                        f,
                        &format!("battle-used-card-{i}"),
                        &r["cards"][n(&st["usedCards"][i], "/kind").max(0) as usize],
                        n(p, "/0"),
                        n(p, "/1"),
                        40,
                    );
                }
            }
        }
        if n(st, "/attackPhase") == 9 {
            for i in 0..8 {
                let word = if i < 4 {
                    i
                } else {
                    4 + n(st, "/godEffect") as usize * 4 + i - 4
                };
                at(
                    f,
                    &format!("battle-god-{i}"),
                    &r["words"][word],
                    (if i < 4 { 100 } else { 140 }) + (i % 4) as i32 * 80,
                    if i < 4 { 50 } else { 120 },
                    70,
                );
            }
        }
    }
    // A helper can draw its last glyphs before the caller changes phase or
    // starts the result. Retain that frame independently of the final flags.
    ordinary_titles(f, r, st, [background, sex, class, enemy], playing);
    if b(st, "/lost") && b(st, "/resultStarted") && n(st, "/remaining") != 0 {
        at(f, "battle-loss", &r["cross"], 163, n(st, "/lossY"), 90);
    }
    if phase == "intro" {
        control(
            f,
            "battle-start",
            "开始战斗",
            Rect::new(0, 0, 640, 480),
            game("battleAction", "requestStart", None),
            &["Enter"],
        );
    } else {
        control(
            f,
            "battle-help",
            "战斗帮助",
            Rect::new(620, 0, 19, 23),
            game("battleAction", "requestHelp", None),
            &["F1"],
        );
        if phase == "playing" {
            for i in 0..n(st, "/cardCount").max(0) as usize {
                let p = &rules["cardPositions"][i];
                enabled_control(
                    f,
                    &format!("battle-card-{i}"),
                    &format!("选择战斗卡片 {}", i + 1),
                    Rect::new(n(p, "/0"), n(p, "/1"), 48, 60),
                    game("battleAction", "selectCard", Some(i)),
                    !b(st, "/playerAttacking") && !b(st, "/dealing") && !b(st, "/resultStarted"),
                    &[],
                );
                let ctl = f.controls.last_mut().unwrap();
                ctl.on_hover = Some(game("battleAction", "hoverCard", Some(i)));
                ctl.on_leave = Some(game("battleAction", "hoverCard", None));
            }
        }
        if attack_button_visible(st) {
            let sprite_index = f.sprites.len();
            button(
                f,
                "battle-attack",
                &r["attackButton"],
                if attack_ready(st) {
                    game("battleAction", "attack", None)
                } else {
                    Action::Noop
                },
                "出招",
                80,
                ui,
            );
            // Original 0045A090 draws its pressed image on a release, before
            // starting the attack. Pointer-up has already cleared ui.pressed.
            if let Some(sprite) = f.sprites.get_mut(sprite_index) {
                if let Some(native_frame) = st["drawnHud"]["attackButtonFrame"].as_u64() {
                    sprite.frame = native_frame.min(2) as u32;
                } else if b(st, "/drawnHud/attackButtonPressed") || attack_release_visible(ui) {
                    sprite.frame = 2;
                }
            }
        }
        label(
            f,
            "battle-enemy-name",
            s(&rules["enemyNames"][enemy], ""),
            10,
            1,
            16,
            RED,
            true,
        );
        let powers = a(st, "/drawnHud/powers");
        for (index, id, path, y) in [
            (0, "battle-attack-power", "/attackPower", 426),
            (1, "battle-defense-power", "/defensePower", 441),
        ] {
            let value = if powers.len() == 2 {
                powers[index].as_i64()
            } else {
                Some(i64::from(n(st, path)))
            };
            if let Some(value) = value {
                label(f, id, value.to_string(), 478, y, 16, RED, true);
            }
        }
    }
    let talk = st
        .pointer("/drawnScene/text")
        .and_then(Value::as_str)
        .unwrap_or_else(|| s(st, "/text"));
    if !talk.is_empty() {
        label(f, "battle-talk", talk, 120, 360, 16, WHITE, true);
        f.texts.last_mut().unwrap().bounds = Rect::new(120, 360, 400, 100);
    }
    let damage_draws = a(st, "/drawnHud/damage");
    for (side, show, damage, x) in [
        (0, "/shownPlayerDamage", "/playerDamage", 420),
        (1, "/shownEnemyDamage", "/enemyDamage", 100),
    ] {
        // 00430F20 submits the old damage before 00431E10 can apply a new
        // impact. Old saves without this history retain their prior fallback.
        let value = if damage_draws.len() == 2 {
            damage_draws[side].as_i64().map(|value| value as i32)
        } else {
            b(st, show).then(|| n(st, damage))
        };
        if let Some(value) = value {
            label(
                f,
                &format!("battle-damage-{x}"),
                format!(
                    "{}{}{}",
                    s(r, "/damagePrefix"),
                    value,
                    s(r, "/damageSuffix")
                ),
                x,
                2,
                16,
                RED,
                true,
            );
        }
    }
    let drawn_hover = &st["drawnBitmaps"]["hovered"];
    let hover = drawn_hover["slot"]
        .as_u64()
        .map(|slot| (slot, &drawn_hover["card"]))
        .or_else(|| {
            st["hoveredCard"]
                .as_u64()
                .filter(|&slot| {
                    slot < n(st, "/cardCount") as u64
                        && !b(st, "/dealing")
                        && !b(st, "/resultStarted")
                })
                .map(|slot| (slot, &st["cards"][slot as usize]))
        });
    if let Some((slot, card)) = hover {
        let p = &rules["cardPositions"][slot as usize];
        if n(card, "/kind") < 4 {
            for (id, title, value, y) in [
                ("attack", s(r, "/cardAttackLabel"), n(card, "/attack"), 70),
                (
                    "defense",
                    s(r, "/cardDefenseLabel"),
                    n(card, "/defense"),
                    82,
                ),
            ] {
                label(
                    f,
                    &format!("battle-card-{id}-label"),
                    title,
                    n(p, "/0") + 10,
                    n(p, "/1") + y,
                    12,
                    RED,
                    false,
                );
                label(
                    f,
                    &format!("battle-card-{id}-value"),
                    value.to_string(),
                    n(p, "/0") + 60,
                    n(p, "/1") + y,
                    12,
                    RED,
                    false,
                );
            }
        } else {
            for (i, description) in a(
                &r["cardDescriptions"][n(card, "/kind").saturating_sub(4) as usize],
                "",
            )
            .iter()
            .enumerate()
            {
                label(
                    f,
                    &format!("battle-card-description-{i}"),
                    s(description, ""),
                    n(p, "/0") + 10,
                    n(p, "/1") + 70 + i as i32 * 12,
                    12,
                    RED,
                    false,
                );
            }
        }
    }
}

fn ordinary_health(f: &mut SceneFrame, st: &Value, r: &Value) {
    let images = &r["hpDigits"];
    for side in 0..2 {
        let width = n(st, if side == 1 { "/maxHp" } else { "/enemyMaxHp" }).min(270);
        let fallback_hp = n(
            st,
            if side == 1 {
                "/displayedHp"
            } else {
                "/displayedEnemyHp"
            },
        );
        let hp = st
            .pointer(if side == 1 {
                "/drawnHud/hp/0"
            } else {
                "/drawnHud/hp/1"
            })
            .and_then(Value::as_i64)
            .map_or(fallback_hp, |hp| hp as i32);
        let band = hp / 270;
        let remainder = hp % 270;
        let x = if side == 1 { 621 - width } else { 16 };
        at(
            f,
            &format!("hp-start-{side}"),
            &images[if side == 1 { 8 } else { 0 }],
            if side == 1 { 617 - width } else { 10 },
            20,
            3,
        );
        at(
            f,
            &format!("hp-end-{side}"),
            &images[if side == 1 { 9 } else { 2 }],
            if side == 1 { 621 } else { width + 16 },
            20,
            3,
        );
        strip(f, &format!("hp-border-{side}"), &images[1], x, 20, width, 3);
        if band > 0 {
            strip(
                f,
                &format!("hp-under-{side}"),
                &images[(band + 2).min(7) as usize],
                x,
                23,
                width,
                4,
            );
        } else if side == 0 {
            // Original clears the enemy interior before its colored strips.
            // Equal z would put fills after all sprites and erase the HP.
            // The player's reversed native fill rectangles write no pixels.
            fill(f, &format!("hp-empty-{side}"), x, 23, width, 10, 3);
        }
        strip(
            f,
            &format!("hp-full-{side}"),
            &images[(band + 3).clamp(0, 7) as usize],
            if side == 1 { 622 - remainder } else { 16 },
            23,
            remainder,
            4,
        );
    }
    for (name, numerator, denominator, factor, start, end) in [
        (
            "player",
            st.pointer("/drawnHud/tenths/0")
                .and_then(Value::as_i64)
                .map_or(n(st, "/playerTenths"), |value| value as i32),
            n(st, "/playerCooldown") * 10,
            148,
            474,
            623,
        ),
        (
            "enemy",
            st.pointer("/drawnHud/tenths/1")
                .and_then(Value::as_i64)
                .map_or(n(st, "/enemyTenths"), |value| value as i32),
            n(st, "/enemyCooldown") * 10,
            146,
            15,
            162,
        ),
    ] {
        if numerator < denominator && denominator > 0 {
            let x = numerator * factor / denominator + start;
            fill(f, &format!("{name}-cooldown"), x, 45, end - x, 11, 4);
        }
    }
}

fn reward(f: &mut SceneFrame, st: &Value, r: &Value) {
    let bonus = &st["bonus"];
    if !b(bonus, "/visible") {
        return;
    }
    let loss = n(st, "/bonusKind") == 2;
    let animation_meta = &r[if loss { "loss" } else { "gain" }];
    image(
        f,
        "battle-bonus-title",
        &r[if n(st, "/bonusKind") == 1 {
            "experience"
        } else {
            "money"
        }],
        100,
    );
    let mut animation_meta = animation_meta.clone();
    animation_meta["frame"] = json!(0);
    if let Some(index) = animation(
        f,
        &format!("battle-bonus-animation-{}", n(st, "/bonusKind")),
        &animation_meta,
        101,
    ) {
        f.sprites[index].playback = Some(Playback {
            interval_ms: 40,
            once: true,
            max_advances: 1,
            immediate: true,
        });
    }
    for (name, field, units, y) in [
        ("value", "/value", "/valueUnits", 103),
        ("increment", "/increment", "/incrementUnits", 166),
    ] {
        let mut digits: Vec<u32> = n(bonus, field)
            .unsigned_abs()
            .to_string()
            .chars()
            .filter_map(|ch| ch.to_digit(10))
            .collect();
        if !bonus.pointer(units).unwrap_or(&Value::Null).is_null()
            && let Some(last) = digits.last_mut()
        {
            *last = n(bonus, units) as u32;
        }
        for (i, digit) in digits.iter().enumerate() {
            crop(
                f,
                &format!("bonus-{name}-{i}"),
                &r["digits"],
                330 + (n(bonus, "/digitCount") - digits.len() as i32 + i as i32) * 28,
                y,
                102,
                Rect::new(*digit as i32 * 26, 0, 26, 38),
            );
        }
    }
}

fn ordinary_cue<'a>(st: &Value, r: &'a Value, name: &str) -> &'a str {
    let sex = n(st, "/input/sex").max(0) as usize;
    let stage = n(st, "/input/stage");
    let enemy = n(st, "/enemy").max(0) as usize;
    let career = if stage < 4 {
        [29, 26, 27, 28][stage.max(0) as usize]
    } else if n(st, "/input/career") < 0 {
        25
    } else {
        n(st, "/input/career")
    } as usize;
    match name {
        "playerWeak" => s(&r["playerVoices"][sex][if stage < 3 { 0 } else { 1 }], ""),
        "playerStrong" => s(&r["playerCareerVoice"][sex][career], ""),
        "enemyDefence" => s(&r["enemyDefence"][enemy], ""),
        "shieldBounce0" => s(&r["cardSelect"][0], ""),
        "shieldBounce1" => s(&r["cardSelect"][1], ""),
        "playerHit" => s(&r["playerVoices"][sex][if stage < 3 { 2 } else { 3 }], ""),
        "enemyStrong" => s(&r["enemyAttack"][enemy][1], ""),
        "enemyDamage" => s(&r["enemyDamage"][enemy], ""),
        "playerLoss" => s(&r["playerVoices"][sex][if stage < 3 { 4 } else { 5 }], ""),
        name if name.starts_with("combo") => s(
            &r["cardCombo"][name[5..].parse::<usize>().unwrap_or(1).saturating_sub(1)],
            "",
        ),
        name => s(&r[name], ""),
    }
}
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

fn final_resource(rules: &Value, address: u32) -> &Value {
    &rules["resourcesByAddress"][format!("0x{address:08x}")]
}
fn final_image(rules: &Value, address: u32, x: i32, y: i32) -> Value {
    let mut meta = final_resource(rules, address).clone();
    if meta.is_object() {
        meta["x"] = json!(x);
        meta["y"] = json!(y);
        meta["transparent"] = json!(1);
    }
    meta
}

pub(super) fn final_bitmap_index_map(resource: &str) -> Option<&'static [[u8; 2]]> {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Catalog {
        index_maps: std::collections::BTreeMap<String, Vec<[u8; 2]>>,
    }
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    // 00443F16 sets the palette before the combat bitmap constructors.
    // Keep the converted indices through later palette effects.
    CATALOG
        .get_or_init(|| {
            serde_json::from_str(include_str!(
                "../../../../assets/catalog/native-final-battle-gdi.json"
            ))
            .expect("embedded final-battle bitmap GDI catalog")
        })
        .index_maps
        .get(resource)
        .map(Vec::as_slice)
}

pub(super) fn apply_final_bitmap_palette(sprite: &mut SceneSprite) {
    if let Some(mapping) = final_bitmap_index_map(&sprite.resource_id) {
        sprite.index_map = mapping.to_vec();
    }
}

fn final_animation(
    f: &mut SceneFrame,
    id: &str,
    resource: &Value,
    frame: i32,
    x: i32,
    y: i32,
    z: i32,
) {
    let mut meta = resource.clone();
    if !meta.is_object() {
        return;
    }
    meta["x"] = json!(x);
    meta["y"] = json!(y);
    meta["frame"] = json!(frame);
    meta["transparent"] = json!(1);
    animation(f, id, &meta, z);
}
pub(super) fn final_layer_color_key(resource: &str) -> u8 {
    // These indexed surfaces take their key from the first decoded frame.
    // The final-battle catalog's keyed FLCs start at 1, except XW02.
    if resource == "install/endfight/xw02.flc" {
        30
    } else {
        1
    }
}

fn final_layer(f: &mut SceneFrame, id: &str, layer: &Value, rules: &Value, z: i32) {
    let resource = if !s(layer, "/resource").is_empty() {
        s(layer, "/resource")
    } else {
        s(layer, "/assetPath")
    };
    let meta = rules["resourcesByAddress"]
        .as_object()
        .into_iter()
        .flat_map(|v| v.values())
        .chain(
            rules["runtimeObjects"]
                .as_object()
                .into_iter()
                .flat_map(|v| v.values()),
        )
        .find(|v| s(v, "/resource") == resource);
    let mut merged = meta.cloned().unwrap_or_else(|| layer.clone());
    if !merged.is_object() {
        return;
    }
    merged["resource"] = json!(resource);
    merged["x"] = layer["x"].clone();
    merged["y"] = layer["y"].clone();
    merged["frame"] = layer["frame"].clone();
    merged["transparent"] = if b(layer, "/firstPixelTransparent") {
        json!(final_layer_color_key(resource))
    } else {
        layer["transparentIndex"].clone()
    };
    if ["flc", "fli"].contains(&s(&merged, "/kind")) {
        animation(f, id, &merged, z);
    } else {
        crop(
            f,
            id,
            &merged,
            n(layer, "/x"),
            n(layer, "/y"),
            z,
            Rect::new(0, n(layer, "/frame") * 66, 55, 66),
        );
    }
}

fn final_battle(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    snapshot: &Value,
    st: &Value,
    ui: &PresentationState,
) {
    let rules = &c.rules["finalBattle"];
    let phase = s(st, "/phase");
    let farewell = st["shopFarewell"].as_str().filter(|_| phase == "opening");
    let shop = phase == "shop" || farewell.is_some();
    if phase == "playing" && b(st, "/drawnOpeningClear") {
        // 004540EA/00454104 clear both surfaces before 0045410D closes
        // the decoder. The browser presents these pixels before requests.
        return;
    }
    if phase == "opening" && farewell.is_none() {
        let time = n(st, "/clockMs")
            .saturating_sub(n(st, "/openingStartedMs"))
            .max(0) as u64;
        f.video = Some(SceneVideo {
            resource_id: s(rules, "/openingVideo").into(),
            time_ms: time,
            fps: 24,
            bounds: Rect::new(0, 60, 640, 360),
        });
        sound(f, "final-opening", s(rules, "/openingAudio"), false, 0);
        f.sounds.last_mut().unwrap().position_ms = Some(time);
        control(
            f,
            "final-continue",
            "跳过最终战开场",
            Rect::new(0, 0, 640, 480),
            game("battleAction", "continue", None),
            &["Escape:up"],
        );
        f.controls.last_mut().unwrap().touch_only = true;
        return;
    }
    // These two sets of objects already exist before the first card contact.
    // Retain their resources even when none of the five cards is highlighted.
    for address in [0x496094, 0x496098] {
        f.required_resources
            .push(s(final_resource(rules, address), "/resource").into());
    }
    sound(
        f,
        "final-music",
        s(final_resource(rules, 0x496208), "/resource"),
        true,
        0,
    );
    if phase == "intro" || shop {
        image(
            f,
            "final-intro-background",
            &final_image(rules, 0x4960a4, 0, 0),
            0,
        );
        f.palette = Some(s(final_resource(rules, 0x4960a4), "/resource").into());
        if shop {
            image(
                f,
                "final-shop-panel",
                &final_image(
                    rules,
                    0x4960a8,
                    328,
                    st["shopDisplayedPanelY"]
                        .as_i64()
                        .map(|v| v as i32)
                        .unwrap_or_else(|| n(st, "/shopPanelY")),
                ),
                2,
            );
            image(
                f,
                "final-money-panel",
                &final_image(rules, 0x496200, 27, 333),
                3,
            );
            image(
                f,
                "final-card-count",
                &final_image(rules, 0x496088, 209, 322),
                3,
            );
        }
        image(
            f,
            "final-dialogue-panel",
            &final_image(rules, 0x496204, 0, 356),
            4,
        );
        for (i, layer) in a(st, "/layers").iter().enumerate() {
            final_layer(
                f,
                &format!("final-intro-layer-{i}"),
                layer,
                rules,
                5 + i as i32,
            );
        }
        let step = st["introDisplayStep"]
            .as_i64()
            .map(|v| v as i32)
            .unwrap_or_else(|| n(st, "/introStep"));
        if !shop && (step == 2 || step > 3) {
            image(
                f,
                "final-valuation-panel",
                &final_image(rules, 0x495fc4, 328, 9),
                40,
            );
        }
        if shop {
            final_items(f, st, rules, true);
        }
    } else {
        let background_resource = s(final_resource(rules, 0x4961fc), "/resource");
        let background = a(st, "/layers").iter().find(|layer| {
            s(layer, "/resource") == background_resource
                || s(layer, "/assetPath") == background_resource
        });
        final_animation(
            f,
            "final-background",
            final_resource(rules, 0x4961fc),
            background.map(|v| n(v, "/frame")).unwrap_or(0),
            0,
            0,
            0,
        );
        f.sprites.last_mut().unwrap().transparent = Transparency::Opaque;
        f.camera = CameraState::new("final");
        f.sprites.last_mut().unwrap().role = Role::Backdrop;
        f.palette = Some(background_resource.into());
        final_health(f, st, rules);
        image(
            f,
            "final-attack-label",
            &final_image(rules, 0x49608c, 387, 440),
            5,
        );
        image(
            f,
            "final-defense-label",
            &final_image(rules, 0x496090, 387, 456),
            5,
        );
        let captured = st["drawnCombat"]["hand"].is_array();
        let hand = a(
            st,
            if captured {
                "/drawnCombat/hand"
            } else {
                "/cards"
            },
        );
        let mut drawn_slots = [false; 5];
        for (draw_index, card) in hand.iter().enumerate() {
            let i = if captured {
                n(card, "/slot").clamp(0, 4) as usize
            } else {
                draw_index.min(4)
            };
            let id = if drawn_slots[i] {
                format!("final-card-{i}-repeat-{draw_index}")
            } else {
                format!("final-card-{i}")
            };
            drawn_slots[i] = true;
            let is_selected = b(card, "/selected") && (captured || !b(st, "/cardsMoving"));
            let p = &rules[if is_selected {
                "selectedCardPositions"
            } else {
                "cardPositions"
            }][i];
            let x = if is_selected {
                n(p, "/0")
            } else {
                n(card, "/x")
            };
            let y = n(p, "/1");
            let meta = final_image(
                rules,
                (if is_selected { 0x4960f0 } else { 0x496128 }) + n(card, "/kind") as u32 * 4,
                x,
                y,
            );
            if is_selected {
                image(f, &id, &meta, 10);
            } else {
                crop(f, &id, &meta, x, y, 10, Rect::new(0, 0, 55, 66));
            }
            for (wanted, address, name, z) in [
                (is_selected, 0x496098, "selected", 11),
                (
                    ui.hover.as_deref() == Some(&format!("final-card-{i}"))
                        && !b(st, "/cardsMoving"),
                    0x496094,
                    "hover",
                    12,
                ),
            ] {
                if wanted {
                    let resource = final_resource(rules, address);
                    let frame = n(
                        &ui.profile[FINAL_CARD_CLOCKS],
                        &format!("/{name}/{i}/frame"),
                    );
                    final_animation(
                        f,
                        &format!("final-card-{name}-{i}"),
                        resource,
                        frame,
                        if name == "hover" {
                            n(&rules["cardPositions"][i], "/0")
                        } else {
                            x
                        },
                        y,
                        if captured { 10 } else { z },
                    );
                }
            }
        }
        final_items(f, st, rules, false);
        if let Some(kind) = final_preview_item(st) {
            image(
                f,
                "final-selected-item",
                &final_image(rules, 0x496100 + kind as u32 * 4, 463, 293),
                22,
            );
            image(
                f,
                "final-use-item",
                &final_image(rules, 0x4960c4, 538, 344),
                22,
            );
        }
        for (i, layer) in a(st, "/layers").iter().enumerate() {
            if Some(layer) != background {
                final_layer(f, &format!("final-layer-{i}"), layer, rules, 30 + i as i32);
            }
        }
        let scroll = n(st, "/itemScroll");
        let arrows = st
            .pointer("/drawnCombat/itemHud/arrows")
            .and_then(Value::as_array);
        for (side, (left, x, address, visible)) in [
            (true, 3, 0x4960b4, scroll > 0),
            (
                false,
                417,
                0x4960b8,
                scroll + 16 < a(st, "/items").len() as i32,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let frame = match arrows {
                Some(arrows) => arrows.get(side).and_then(Value::as_i64),
                None => visible.then_some(0),
            };
            if let Some(frame) = frame {
                final_animation(
                    f,
                    &format!("final-scroll-{left}"),
                    final_resource(rules, address),
                    frame as i32,
                    x,
                    342,
                    18,
                );
            }
        }
    }
    let first_control = f.controls.len();
    final_controls(f, st, rules, ui, shop);
    final_text(f, snapshot, st, rules, ui, farewell);
    if farewell.is_some() {
        f.controls.truncate(first_control);
        // The right side is overwritten after both text blits, at the
        // incremented panel position capped at row nine.
        if let Some(index) = image(
            f,
            "final-shop-farewell",
            &final_image(rules, 0x4960a4, 328, n(st, "/shopPanelY")),
            901,
        ) {
            f.sprites[index].transparent = Transparency::Opaque;
        }
    }
    if phase != "intro" && !shop {
        for sprite in &mut f.sprites {
            apply_final_bitmap_palette(sprite);
        }
    }
}

fn final_preview_item(st: &Value) -> Option<usize> {
    let kind = match st
        .pointer("/drawnCombat/itemHud")
        .filter(|hud| hud.is_object())
    {
        Some(hud) => hud["preview"].as_u64(),
        None => st["selectedItem"]
            .as_u64()
            .and_then(|index| st["items"].get(index as usize))
            .and_then(Value::as_u64),
    }?;
    (kind < 10).then_some(kind as usize)
}

fn final_items(f: &mut SceneFrame, st: &Value, r: &Value, shop: bool) {
    let positions = &r[if shop {
        "heldShopPositions"
    } else {
        "heldBattlePositions"
    }];
    let scroll = final_item_offset(st, a(positions, "").len(), shop);
    for (slot, item) in a(st, "/items")
        .iter()
        .skip(scroll)
        .take(a(positions, "").len())
        .enumerate()
    {
        let kind = n(item, "");
        if !(0..=9).contains(&kind) {
            continue;
        }
        let p = &positions[slot];
        image(
            f,
            &format!("final-held-{slot}"),
            &final_image(
                r,
                (if shop { 0x495ff4 } else { 0x495fc8 }) + kind as u32 * 4,
                n(p, "/0"),
                n(p, "/1"),
            ),
            20,
        );
    }
    if let Some(selected) = st[if shop {
        "shopSelectedSell"
    } else {
        "selectedItem"
    }]
    .as_u64()
        && let Some(p) = selected
            .checked_sub(scroll as u64)
            .and_then(|i| positions.get(i as usize))
    {
        image(
            f,
            "final-item-selection",
            &final_image(r, 0x495ff0, n(p, "/0") - 1, n(p, "/1") - 1),
            21,
        );
    }
}

fn final_item_offset(st: &Value, slots: usize, shop: bool) -> usize {
    let scroll = n(st, "/itemScroll").max(0) as usize;
    if shop {
        scroll.min(a(st, "/items").len().saturating_sub(slots))
    } else {
        scroll
    }
}
pub(super) const FINAL_HEALTH_BACKGROUND_Z: i32 = 2;

fn final_health(f: &mut SceneFrame, st: &Value, r: &Value) {
    let health = |captured: &str, fallback: &str| {
        st.pointer(captured)
            .and_then(Value::as_i64)
            .map_or_else(|| n(st, fallback), |hp| hp as i32)
    };
    for (side, hp, range, x, y) in [
        (
            0,
            health("/drawnCombat/health/enemyHp", "/displayedEnemyHp"),
            6000,
            12,
            12,
        ),
        (
            1,
            health("/drawnCombat/health/playerHp", "/displayedHp"),
            12000,
            17,
            317,
        ),
    ] {
        let band = (hp / range).max(0);
        let remainder = (hp % range / (range / 600)).max(0);
        image(
            f,
            &format!("final-hp-start-{side}"),
            &final_image(r, 0x495f2c, x - 4, y),
            2,
        );
        image(
            f,
            &format!("final-hp-end-{side}"),
            &final_image(r, 0x495f34, x + if side == 1 { 601 } else { 600 }, y),
            2,
        );
        strip(
            f,
            &format!("final-hp-border-{side}"),
            &final_image(r, 0x495f30, 0, 0),
            x,
            y,
            600,
            2,
        );
        if band > 0 {
            strip(
                f,
                &format!("final-hp-under-{side}"),
                &final_image(r, 0x495f34 + band.min(5) as u32 * 4, 0, 0),
                x,
                y + 3,
                600,
                3,
            );
        } else {
            fill(
                f,
                &format!("final-hp-empty-{side}"),
                x,
                y + 3,
                600,
                10,
                FINAL_HEALTH_BACKGROUND_Z,
            );
            // 00442445/0044257C pass destination index0 to DirectDraw's
            // colour fill; the fallback helper writes that same byte.
            f.fills.last_mut().unwrap().palette_index = Some(0);
        }
        strip(
            f,
            &format!("final-hp-full-{side}"),
            &final_image(r, 0x495f38 + band.min(4) as u32 * 4, 0, 0),
            x,
            y + 3,
            remainder,
            3,
        );
    }
}
fn final_button(
    f: &mut SceneFrame,
    id: &str,
    label: &str,
    rect: Rect,
    action: &str,
    index: Option<usize>,
    address: Option<u32>,
    r: &Value,
    ui: &PresentationState,
    enabled: bool,
) {
    if let Some(address) = address {
        let attack = address == 0x4960c0;
        let sprite_index = f.sprites.len();
        button(
            f,
            id,
            &final_image(r, address, rect.x, rect.y),
            game("battleAction", action, index),
            label,
            if attack { 25 } else { 90 },
            ui,
        );
        let control = f.controls.last_mut().unwrap();
        control.enabled = enabled;
        control.hover_when_disabled = attack;
        // 0045A090 samples held and released input even while the later
        // combat-state guard prevents an attack.
        if attack
            && (attack_release_visible(ui)
                || ui.runtime.mouse_left_down && ui.hover.as_deref() == Some(id))
            && let Some(sprite) = f.sprites.get_mut(sprite_index)
        {
            sprite.frame = 2;
        }
    } else {
        enabled_control(
            f,
            id,
            label,
            rect,
            game("battleAction", action, index),
            enabled,
            &[],
        );
    }
}
fn final_controls(f: &mut SceneFrame, st: &Value, r: &Value, ui: &PresentationState, shop: bool) {
    if s(st, "/phase") == "intro" {
        control(
            f,
            "final-continue",
            "继续最终战介绍",
            Rect::new(0, 0, 640, 480),
            game("battleAction", "continue", None),
            &["Enter"],
        );
        return;
    }
    // Both the shop and the combat loop query the last mouse record via 00459A20.
    f.sampled_mouse_release = true;
    if shop {
        for (i, p) in a(r, "/shopCardPositions").iter().enumerate() {
            control(
                f,
                &format!("final-buy-{i}"),
                &format!("查看最终战道具 {}", i + 1),
                Rect::new(n(p, "/0"), n(p, "/1"), 48, 48),
                game("battleAction", "inspectBuy", Some(i)),
                &[],
            );
        }
        final_button(
            f,
            "final-start",
            "开始最终战",
            Rect::new(542, 385, 52, 59),
            "continue",
            None,
            Some(0x4960bc),
            r,
            ui,
            true,
        );
        let selected_buy = st["shopSelectedBuy"]
            .as_u64()
            .filter(|_| st["shopAnimation"].is_null());
        let selected_sell = st["shopSelectedSell"].as_u64();
        let selected = selected_buy.or(selected_sell);
        let (confirm, confirm_label) = if selected_buy.is_some() {
            ("buy", "购买最终战道具")
        } else {
            ("sell", "出售最终战道具")
        };
        let trade_draw = st["drawnShopTrade"].as_str();
        let visible = trade_draw.map_or(selected.is_some(), |draw| draw != "hidden");
        for (id, resource, x, action, label, index, pressed) in [
            (
                "final-trade-confirm",
                "install/public/button/y01.bmp",
                393,
                confirm,
                confirm_label,
                selected.map(|i| i as usize),
                "confirmPressed",
            ),
            (
                "final-trade-cancel",
                "install/public/button/n01.bmp",
                458,
                "cancelShop",
                "取消道具交易",
                None,
                "cancelPressed",
            ),
        ] {
            f.required_resources.push(resource.into());
            if visible
                && let Some(sprite) = button_art(
                    f,
                    id,
                    &json!({"resource":resource,"x":x,"y":423,"width":59,"height":75,"transparent":1}),
                    90,
                    ui,
                )
            {
                // The two shop button bitmaps are copied into the palette installed by 004453F0.
                sprite.index_map.push([163, 200]);
                if trade_draw == Some(pressed) {
                    sprite.frame = 2;
                }
            }
            if selected.is_some() {
                control(
                    f,
                    id,
                    label,
                    Rect::new(x, 423, 59, 25),
                    game("battleAction", action, index),
                    &[],
                );
            }
        }
    } else {
        let cards = a(st, "/cards");
        let positions = a(r, "/cardPositions");
        let hand_ready = !b(st, "/cardsMoving")
            || cards.len() == positions.len()
                && cards
                    .iter()
                    .zip(positions)
                    .all(|(card, position)| n(card, "/x") == n(position, "/0"));
        for (i, p) in positions.iter().take(cards.len()).enumerate() {
            enabled_control(
                f,
                &format!("final-card-{i}"),
                &format!("选择最终战卡片 {}", i + 1),
                Rect::new(n(p, "/0"), n(p, "/1"), 48, 60),
                game("battleAction", "selectCard", Some(i)),
                n(st, "/combatState") == 0 && hand_ready,
                &[],
            );
            // 00443651 tests stationary hover before the later 004437D8
            // combat-state guard on click selection. Observe without acting.
            f.controls.last_mut().unwrap().hover_when_disabled = !b(st, "/cardsMoving");
        }
        final_button(
            f,
            "final-attack",
            "最终战出招",
            Rect::new(375, 389, 53, 51),
            "attack",
            None,
            Some(0x4960c0),
            r,
            ui,
            n(st, "/combatState") == 0,
        );
        if st["selectedItem"].as_u64().is_some() {
            enabled_control(
                f,
                "final-use",
                "使用最终战道具",
                Rect::new(538, 344, 47, 25),
                game("battleAction", "useItem", None),
                n(st, "/combatState") == 0 && !b(st, "/itemUsed"),
                &[],
            );
        }
    }
    let positions = &r[if shop {
        "heldShopPositions"
    } else {
        "heldBattlePositions"
    }];
    let scroll = final_item_offset(st, a(positions, "").len(), shop);
    for (slot, p) in a(positions, "")
        .iter()
        .take(a(st, "/items").len().saturating_sub(scroll))
        .enumerate()
    {
        enabled_control(
            f,
            &format!("final-item-{slot}"),
            &format!("选择最终战道具 {}", slot + scroll + 1),
            Rect::new(n(p, "/0"), n(p, "/1"), 21, 25),
            game(
                "battleAction",
                if shop { "inspectSell" } else { "selectItem" },
                Some(slot + scroll),
            ),
            if shop {
                st["shopAnimation"].is_null()
            } else {
                !b(st, "/itemUsed")
            },
            &[],
        );
    }
    for (left, label, action, x) in [
        (
            true,
            "最终战道具向左",
            "scrollLeft",
            if shop { 24 } else { 3 },
        ),
        (
            false,
            "最终战道具向右",
            "scrollRight",
            if shop { 295 } else { 417 },
        ),
    ] {
        if if left {
            scroll > 0
        } else {
            scroll + a(positions, "").len() < a(st, "/items").len()
        } {
            final_button(
                f,
                &format!("final-scroll-{left}"),
                label,
                Rect::new(
                    x,
                    if shop { 45 } else { 342 },
                    if shop { 21 } else { 30 },
                    if shop { 29 } else { 20 },
                ),
                action,
                None,
                if shop {
                    Some(if left { 0x4960ac } else { 0x4960b0 })
                } else {
                    None
                },
                r,
                ui,
                true,
            );
        }
    }
}
fn final_text(
    f: &mut SceneFrame,
    snapshot: &Value,
    st: &Value,
    r: &Value,
    ui: &PresentationState,
    farewell: Option<&str>,
) {
    let phase = s(st, "/phase");
    let shop = phase == "shop" || farewell.is_some();
    let step = st["introDisplayStep"]
        .as_i64()
        .map(|v| v as i32)
        .unwrap_or_else(|| n(st, "/introStep"));
    if phase == "intro" || shop {
        if shop || step > 0 {
            let message = if shop {
                farewell.unwrap_or_else(|| s(st, "/shopMessage"))
            } else if st["introDisplayedMessage"].is_string() {
                s(st, "/introDisplayedMessage")
            } else {
                s(&r["introTexts"][(step - 1).clamp(0, 3) as usize], "")
            };
            label(f, "final-dialogue", message, 128, 371, 16, WHITE, true);
            f.texts.last_mut().unwrap().bounds = Rect::new(128, 371, 400, 84);
            if farewell.is_some() {
                label(
                    f,
                    "final-farewell-line",
                    s(st, "/shopMessage"),
                    128,
                    371,
                    16,
                    WHITE,
                    true,
                );
                f.texts.last_mut().unwrap().bounds = Rect::new(128, 371, 400, 84);
            }
        }
        if shop {
            label(
                f,
                "final-money",
                n(st, "/money").to_string(),
                77,
                334,
                14,
                WHITE,
                false,
            );
            label(
                f,
                "final-item-count",
                a(st, "/items").len().to_string(),
                269,
                326,
                14,
                WHITE,
                false,
            );
        } else if step == 2 || step > 3 {
            let career = snapshot
                .pointer("/life/profession")
                .and_then(Value::as_i64)
                .unwrap_or(-1);
            let (labels, values): (Vec<String>, Vec<String>) = if step == 2 {
                (
                    a(r, "/battleIndexLabels")
                        .iter()
                        .map(|v| s(v, "").into())
                        .collect(),
                    vec![
                        snapshot
                            .pointer("/life/lifeLevel")
                            .and_then(Value::as_i64)
                            .unwrap_or(1)
                            .to_string(),
                        if career < 0 {
                            s(r, "/unemployedCareerName").into()
                        } else {
                            s(&r["careerNames"][career as usize], "").into()
                        },
                        format!(
                            "{:.1}",
                            n(&r["careerHpMultipliers"][(career + 1) as usize], "") as f64 / 10.0
                        ),
                        format!(
                            "{:.1}",
                            n(&r["careerPower"][(career + 1) as usize], "") as f64 / 10.0
                        ),
                        "0.0".into(),
                        format!("{:.1}", n(st, "/power") as f64 / 10.0),
                        n(st, "/hp").to_string(),
                    ],
                )
            } else {
                (
                    a(r, "/valuationLabels")
                        .iter()
                        .map(|v| s(v, "").to_owned())
                        .chain(std::iter::once(s(r, "/totalValuationLabel").into()))
                        .collect(),
                    a(st, "/valuation")
                        .iter()
                        .map(|v| n(v, "").to_string())
                        .chain(std::iter::once(n(st, "/money").to_string()))
                        .collect(),
                )
            };
            for (i, title) in labels.iter().enumerate() {
                let p = &r["valuationLabelPositions"][i];
                let value_p = &r["valuationValuePositions"][i];
                label(
                    f,
                    &format!("final-stat-title-{i}"),
                    title,
                    328 + n(p, "/0"),
                    9 + n(p, "/1"),
                    14,
                    WHITE,
                    false,
                );
                label(
                    f,
                    &format!("final-stat-value-{i}"),
                    values.get(i).cloned().unwrap_or_default(),
                    328 + n(value_p, "/0"),
                    9 + n(value_p, "/1"),
                    14,
                    WHITE,
                    false,
                );
            }
        }
    } else {
        let first_combat_text = f.texts.len();
        label(
            f,
            "final-attack-value",
            st.pointer("/drawnCombat/powers/0")
                .and_then(Value::as_i64)
                .unwrap_or_else(|| i64::from(n(st, "/attack")))
                .to_string(),
            403,
            440,
            14,
            RED,
            false,
        );
        label(
            f,
            "final-defense-value",
            st.pointer("/drawnCombat/powers/1")
                .and_then(Value::as_i64)
                .unwrap_or_else(|| i64::from(n(st, "/defense")))
                .to_string(),
            403,
            456,
            14,
            RED,
            false,
        );
        let (player_delta, enemy_damage) = match st
            .pointer("/drawnCombat/health")
            .filter(|health| health.is_object())
        {
            Some(health) => (
                health["playerDelta"].as_i64(),
                health["enemyDamage"].as_i64(),
            ),
            None => {
                let delta = n(st, "/hpDelta");
                (
                    (n(st, "/hpTextY") > 300 && delta != 0).then_some(i64::from(delta)),
                    (n(st, "/enemyTextY") > 0).then(|| i64::from(n(st, "/enemyHpDelta"))),
                )
            }
        };
        if let Some(delta) = player_delta {
            let change = if delta < 0 { "减去" } else { "加上" };
            label(
                f,
                "final-player-damage",
                format!("Hp{change}{}点！", delta.unsigned_abs()),
                50,
                300,
                16,
                WHITE,
                false,
            );
        }
        if let Some(damage) = enemy_damage {
            label(
                f,
                "final-enemy-damage",
                format!("Hp减去{damage}点！"),
                50,
                0,
                16,
                WHITE,
                false,
            );
        }
        if let Some(kind) = final_preview_item(st) {
            label(
                f,
                "final-item-description",
                s(&r["itemDescriptions"][kind], ""),
                470,
                381,
                16,
                WHITE,
                true,
            );
            f.texts.last_mut().unwrap().bounds = Rect::new(470, 381, 160, 64);
        }
        if !b(st, "/cardsMoving") {
            for (i, card) in a(st, "/cards").iter().enumerate() {
                if ui.hover.as_deref() == Some(&format!("final-card-{i}")) {
                    let p = &r["cardPositions"][i];
                    // 00443707/00443756 draw each number separately at x+60;
                    // concatenation would position it from the label's advance.
                    for (id, value_id, text, field, dy) in [
                        (
                            "final-card-attack",
                            "final-card-attack-value",
                            "攻击力",
                            "/attack",
                            60,
                        ),
                        (
                            "final-card-defense",
                            "final-card-defense-value",
                            "防御力",
                            "/defense",
                            72,
                        ),
                    ] {
                        label(
                            f,
                            id,
                            text,
                            n(p, "/0") + 10,
                            n(p, "/1") + dy,
                            12,
                            RED,
                            false,
                        );
                        label(
                            f,
                            value_id,
                            n(card, field).to_string(),
                            n(p, "/0") + 60,
                            n(p, "/1") + dy,
                            12,
                            RED,
                            false,
                        );
                    }
                }
            }
        }
        // Actual offscreen DirectDraw/GetDC readback with the final combat
        // palette maps red to81 and white to255 (all12 observed cases).
        // Keep COLORREF as metadata, but retain the written destination index
        // so later palette updates recolour it. Intro/shop use another palette.
        // This is a measured modern GDI mapping, not a historical font oracle.
        for text in &mut f.texts[first_combat_text..] {
            // 00444628..004447D7 draws health, powers, hover and item text
            // before the combat actor at00445237/0044528A. Keep each label
            // beside its original UI pass; opaque actors cover these glyphs.
            text.z = match text.id.as_str() {
                "final-player-damage" | "final-enemy-damage" => 4,
                "final-attack-value" | "final-defense-value" => 6,
                "final-card-attack"
                | "final-card-defense"
                | "final-card-attack-value"
                | "final-card-defense-value" => 13,
                "final-item-description" => 19,
                _ => text.z,
            };
            text.palette_index = match text.color {
                RED => Some(81),
                WHITE => Some(255),
                _ => text.palette_index,
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn final_content() -> (Value, Value, Value, Value) {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read = |path: &str| {
            serde_json::from_slice::<Value>(&std::fs::read(root.join(path)).unwrap()).unwrap()
        };
        (
            read("assets/manifest.json"),
            read("assets/catalog/maps.json"),
            read("assets/catalog/rules.json"),
            read("tests/fixtures/browser-final-combat.json")["state"].clone(),
        )
    }
    #[test]
    fn final_attack_keeps_release_art_and_observes_input_while_disabled() {
        let (manifest, maps, rules, mut snapshot) = final_content();
        let content = SceneContent {
            manifest: &manifest,
            maps: &maps,
            rules: &rules,
        };
        snapshot["pending"]["state"]["combatState"] = json!(2);
        let mut ui = PresentationState {
            screen: Screen::Game,
            hover: Some("final-attack".into()),
            ..Default::default()
        };
        let assert_button = |ui: &PresentationState, expected| {
            let mut frame = SceneFrame::default();
            compose(&mut frame, &content, &snapshot, ui);
            let control = frame
                .controls
                .iter()
                .find(|control| control.id == "final-attack")
                .unwrap();
            assert!(!control.enabled && control.hover_when_disabled);
            assert_eq!(
                frame
                    .sprites
                    .iter()
                    .find(|sprite| sprite.id == "final-attack")
                    .unwrap()
                    .frame,
                expected
            );
        };
        assert_button(&ui, 1);
        ui.runtime.mouse_left_down = true;
        assert_button(&ui, 2);
        ui.runtime.mouse_left_down = false;
        ui.runtime.battle_button_release_frame = Some(ui.runtime.frame_number + 1);
        super::super::update_presentation(&content, &snapshot, &mut ui, 17);
        assert_button(&ui, 2);
        super::super::update_presentation(&content, &snapshot, &mut ui, 17);
        assert_button(&ui, 1);
    }
    #[test]
    fn final_animation_color_keys_stay_fixed_across_frames() {
        let (_, _, rules, _) = final_content();
        let rules = &rules["finalBattle"];
        for (resource, later_frame, key) in [
            ("cd/data/endfight/xmc05.flc", 39, 1),
            ("cd/data/endfight/xmb09.flc", 53, 1),
            ("cd/data/endfight/bosswin.flc", 14, 1),
            ("install/endfight/xw02.flc", 2, 30),
        ] {
            for frame in [0, later_frame] {
                let mut scene = SceneFrame::default();
                let layer = json!({
                    "resource": resource, "frame": frame, "x": 0, "y": 0,
                    "firstPixelTransparent": true
                });
                final_layer(&mut scene, "final-layer-1", &layer, rules, 31);
                assert_eq!(scene.sprites[0].transparent, Transparency::Index(key));
                assert_eq!(scene.sprites[0].frame, frame);
            }
        }
    }

    #[test]
    fn final_health_draws_low_health_over_the_empty_bar() {
        let (manifest, maps, rules, mut snapshot) = final_content();
        let content = SceneContent {
            manifest: &manifest,
            maps: &maps,
            rules: &rules,
        };
        snapshot["pending"]["state"]["displayedHp"] = json!(1_082);
        snapshot["pending"]["state"]["displayedEnemyHp"] = json!(132);
        let mut frame = SceneFrame::default();
        compose(
            &mut frame,
            &content,
            &snapshot,
            &PresentationState {
                screen: Screen::Game,
                ..Default::default()
            },
        );
        for (side, width) in [(0, 13), (1, 54)] {
            let empty = frame
                .fills
                .iter()
                .find(|fill| fill.id == format!("final-hp-empty-{side}"))
                .unwrap();
            let health = frame
                .sprites
                .iter()
                .find(|sprite| sprite.id == format!("final-hp-full-{side}"))
                .unwrap();
            assert_eq!(empty.palette_index, Some(0));
            assert_eq!(health.width, Some(width));
            assert!(empty.z < health.z);
        }
    }

    #[test]
    fn final_health_and_changes_use_the_same_captured_iteration() {
        let (manifest, maps, rules, mut snapshot) = final_content();
        let content = SceneContent {
            manifest: &manifest,
            maps: &maps,
            rules: &rules,
        };
        let state = &mut snapshot["pending"]["state"];
        state["displayedHp"] = json!(1_027);
        state["displayedEnemyHp"] = json!(125);
        state["hpTextY"] = json!(300);
        state["enemyTextY"] = json!(0);
        state["drawnCombat"] = json!({
            "powers": [0, 0],
            "hand": [],
            "health": {"playerHp": 1_082, "enemyHp": 132, "playerDelta": 200, "enemyDamage": 0}
        });

        let mut frame = SceneFrame::default();
        compose(
            &mut frame,
            &content,
            &snapshot,
            &PresentationState {
                screen: Screen::Game,
                ..Default::default()
            },
        );
        for (side, width, id, expected, y) in [
            (0, 13, "final-enemy-damage", "Hp减去0点！", 0),
            (1, 54, "final-player-damage", "Hp加上200点！", 300),
        ] {
            let bar = frame
                .sprites
                .iter()
                .find(|sprite| sprite.id == format!("final-hp-full-{side}"))
                .unwrap();
            let text = frame.texts.iter().find(|text| text.id == id).unwrap();
            assert_eq!(bar.width, Some(width));
            assert_eq!(
                (text.bounds.x, text.bounds.y, text.text.as_str()),
                (50, y, expected)
            );
            assert_eq!(text.palette_index, Some(255));
        }
    }

    #[test]
    fn final_card_resources_are_ready_before_any_hover_or_selection() {
        let (manifest, maps, rules, mut snapshot) = final_content();
        let c = SceneContent {
            manifest: &manifest,
            maps: &maps,
            rules: &rules,
        };
        let mut ui = PresentationState {
            screen: Screen::Game,
            ..Default::default()
        };
        for hovered in [None, Some("final-card-0"), Some("final-card-1"), None] {
            ui.hover = hovered.map(str::to_owned);
            snapshot["pending"]["state"]["cards"][0]["selected"] = json!(hovered.is_some());
            let mut frame = SceneFrame::default();
            compose(&mut frame, &c, &snapshot, &ui);
            for resource in ["install/endfight/xtl.flc", "install/endfight/xtb.flc"] {
                assert!(
                    frame.required_resources.iter().any(|id| id == resource),
                    "{hovered:?}: {resource}"
                );
            }
        }
    }
    #[test]
    fn final_card_clocks_follow_independent_native_deadlines_and_survive_hidden_frames() {
        let (manifest, maps, rules, mut snapshot) = final_content();
        // This controlled clock test starts with its first post-tick sample at
        // 100ms; restored nonzero clocks are covered by the browser regression.
        snapshot["pending"]["state"]["clockMs"] = json!(100);
        let c = SceneContent {
            manifest: &manifest,
            maps: &maps,
            rules: &rules,
        };
        let mut ui = PresentationState {
            screen: Screen::Game,
            ..Default::default()
        };
        ui.hover = Some("final-card-0".into());
        update(&c, &snapshot, &mut ui, 100);
        assert_eq!(
            ui.profile[FINAL_CARD_CLOCKS]["hover"][0]["first"], true,
            "strict > 100ms"
        );
        update(&c, &snapshot, &mut ui, 1);
        assert_eq!(ui.profile[FINAL_CARD_CLOCKS]["hover"][0]["first"], false);
        assert_eq!(
            ui.profile[FINAL_CARD_CLOCKS]["hover"][0]["frame"], 0,
            "first call keeps frame zero"
        );
        update(&c, &snapshot, &mut ui, 100);
        assert_eq!(ui.profile[FINAL_CARD_CLOCKS]["hover"][0]["frame"], 0);
        update(&c, &snapshot, &mut ui, 1);
        assert_eq!(ui.profile[FINAL_CARD_CLOCKS]["hover"][0]["frame"], 1);
        ui.hover = Some("final-card-1".into());
        update(&c, &snapshot, &mut ui, 5000);
        assert_eq!(
            ui.profile[FINAL_CARD_CLOCKS]["hover"][0]["frame"], 1,
            "hidden object retains its frame"
        );
        assert_eq!(
            ui.profile[FINAL_CARD_CLOCKS]["hover"][1]["frame"], 0,
            "new object has its own first call"
        );
        ui.hover = Some("final-card-0".into());
        update(&c, &snapshot, &mut ui, 0);
        assert_eq!(
            ui.profile[FINAL_CARD_CLOCKS]["hover"][0]["frame"], 0,
            "overdue return advances once, never catches up"
        );
        snapshot["pending"]["state"]["cards"][0]["selected"] = json!(true);
        update(&c, &snapshot, &mut ui, 0);
        assert_eq!(ui.profile[FINAL_CARD_CLOCKS]["selected"][0]["frame"], 0);
        update(&c, &snapshot, &mut ui, 86);
        assert_eq!(
            ui.profile[FINAL_CARD_CLOCKS]["selected"][0]["frame"], 1,
            "selected object uses its own 85ms deadline"
        );
        assert_eq!(ui.profile[FINAL_CARD_CLOCKS]["hover"][0]["frame"], 0);
        let saved = ui.profile[FINAL_CARD_CLOCKS].clone();
        let mut restored: PresentationState =
            serde_json::from_value(serde_json::to_value(&ui).unwrap()).unwrap();
        restored.screen = Screen::Saves;
        update(&c, &snapshot, &mut restored, 5000);
        assert_eq!(
            restored.profile[FINAL_CARD_CLOCKS], saved,
            "system pages do not advance the clocks"
        );
        restored.screen = Screen::Game;
        update(&c, &snapshot, &mut restored, 0);
        assert_eq!(
            restored.profile[FINAL_CARD_CLOCKS], saved,
            "resume does not replay paused time"
        );
        let mut frame = SceneFrame::default();
        compose(&mut frame, &c, &snapshot, &restored);
        assert_eq!(
            frame
                .sprites
                .iter()
                .find(|sp| sp.id == "final-card-selected-0")
                .unwrap()
                .frame,
            1
        );
        assert_eq!(
            frame
                .sprites
                .iter()
                .find(|sp| sp.id == "final-card-hover-0")
                .unwrap()
                .frame,
            0
        );
        snapshot["pending"] = Value::Null;
        update(&c, &snapshot, &mut restored, 0);
        assert!(restored.profile[FINAL_CARD_CLOCKS].is_null());
    }
    fn public_session(phase: &str) -> (virtual_life_core::GameSession, Value, Value, Value) {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read = |name: &str| {
            serde_json::from_slice::<Value>(&std::fs::read(root.join(name)).unwrap()).unwrap()
        };
        let maps = read("assets/catalog/maps.json");
        let rules = read("assets/catalog/rules.json");
        let mut content = maps.clone();
        content["rules"] = rules.clone();
        for name in ["events", "questionnaires"] {
            content[name] = read(&format!("assets/catalog/{name}.json"));
        }
        let mut session = virtual_life_core::GameSession::from_content(content).unwrap();
        let fixture = read("tests/fixtures/bevy-battle-controls.json");
        let restored = session.restore(fixture["cases"][phase]["save"].as_str().unwrap());
        assert!(
            restored.ok,
            "Public battle save must restore: {:?}",
            restored.error
        );
        (session, read("assets/manifest.json"), maps, rules)
    }
    fn public_control(
        session: &mut virtual_life_core::GameSession,
        c: &SceneContent<'_>,
        id: &str,
    ) {
        let snapshot = serde_json::to_value(session.snapshot()).unwrap();
        let mut frame = SceneFrame::default();
        compose(
            &mut frame,
            c,
            &snapshot,
            &PresentationState {
                screen: Screen::Game,
                ..Default::default()
            },
        );
        let control = frame
            .controls
            .iter()
            .find(|control| control.id == id && control.enabled)
            .unwrap_or_else(|| panic!("Missing public battle control {id}"));
        let Action::Game(mut command) = control.action.clone() else {
            panic!("Battle control must dispatch a domain command")
        };
        command["seq"] = json!(0);
        let response = session.send(serde_json::from_value(command).unwrap());
        assert!(
            response.ok,
            "Control {id} must be accepted by the core: {:?}",
            response.error
        );
    }
    #[test]
    fn ordinary_public_help_input_opens_and_closes_all_original_help_pages() {
        let (mut session, manifest, maps, rules) = public_session("playing");
        let c = SceneContent {
            manifest: &manifest,
            maps: &maps,
            rules: &rules,
        };
        public_control(&mut session, &c, "battle-help");
        let requested = serde_json::to_value(session.snapshot()).unwrap();
        assert!(b(&requested, "/pending/state/pendingHelp"));
        assert!(!b(&requested, "/pending/state/help"));
        assert!(
            session
                .frame(virtual_life_core::FrameStep { elapsed_ms: 1 })
                .ok
        );
        let snapshot = serde_json::to_value(session.snapshot()).unwrap();
        assert!(b(&snapshot, "/pending/state/help"));
        assert_eq!(n(&snapshot, "/pending/state/helpPage"), 0);
        for page in 1..=9 {
            let before = serde_json::to_value(session.snapshot()).unwrap();
            let frame = crate::presentation::compose(
                &c,
                &before,
                &PresentationState {
                    screen: Screen::Game,
                    ..Default::default()
                },
            );
            let illustration = frame
                .sprites
                .iter()
                .find(|sprite| sprite.id == "battle-help")
                .expect("current help illustration");
            assert_eq!(
                illustration.resource_id,
                format!("install/pm0e/hgf{page:02}.flc")
            );
            assert_eq!((illustration.x, illustration.y), (0, 0));
            public_control(&mut session, &c, "battle-help-next");
            let requested = serde_json::to_value(session.snapshot()).unwrap();
            assert!(b(&requested, "/pending/state/pendingHelpNext"));
            assert_eq!(n(&requested, "/pending/state/helpPage"), page - 1);
            assert!(
                session
                    .frame(virtual_life_core::FrameStep { elapsed_ms: 1 })
                    .ok
            );
            let snapshot = serde_json::to_value(session.snapshot()).unwrap();
            assert_eq!(n(&snapshot, "/pending/state/helpPage"), page);
            assert_eq!(b(&snapshot, "/pending/state/help"), page < 9);
            assert_eq!(n(&snapshot, "/pending/state/drawnHelp/page"), page - 1);
            if page < 9 {
                assert!(
                    session
                        .frame(virtual_life_core::FrameStep { elapsed_ms: 1 })
                        .ok
                );
            }
        }
        assert_eq!(
            s(
                &serde_json::to_value(session.snapshot()).unwrap(),
                "/pending/game"
            ),
            "ordinary"
        );
    }
    #[test]
    fn ordinary_public_reward_input_finishes_real_battle_rewards() {
        let (mut session, manifest, maps, rules) = public_session("reward");
        let c = SceneContent {
            manifest: &manifest,
            maps: &maps,
            rules: &rules,
        };
        let mut skipped = 0;
        for _ in 0..8 {
            let snapshot = serde_json::to_value(session.snapshot()).unwrap();
            if s(&snapshot, "/pending/game") != "ordinary"
                || s(&snapshot, "/pending/state/phase") != "reward"
            {
                break;
            }
            // Original Escape/skip is sampled only during value_phase 2,
            // after its 1600 ms introduction and before its 1500 ms outro.
            for _ in 0..3 {
                if n(
                    &serde_json::to_value(session.snapshot()).unwrap(),
                    "/pending/state/bonus/valuePhase",
                ) == 2
                {
                    break;
                }
                let response = session.frame(virtual_life_core::FrameStep { elapsed_ms: 1601 });
                assert!(response.ok);
            }
            assert_eq!(
                n(
                    &serde_json::to_value(session.snapshot()).unwrap(),
                    "/pending/state/bonus/valuePhase"
                ),
                2
            );
            public_control(&mut session, &c, "battle-reward");
            skipped += 1;
            let response = session.frame(virtual_life_core::FrameStep { elapsed_ms: 16 });
            assert!(
                response.ok,
                "Reward frame must resolve: {:?}",
                response.error
            );
            assert_eq!(
                n(
                    &serde_json::to_value(session.snapshot()).unwrap(),
                    "/pending/state/bonus/valuePhase"
                ),
                3
            );
            let response = session.frame(virtual_life_core::FrameStep { elapsed_ms: 1501 });
            assert!(response.ok);
        }
        let snapshot = serde_json::to_value(session.snapshot()).unwrap();
        assert!(skipped > 0);
        assert!(
            s(&snapshot, "/pending/game") != "ordinary"
                || s(&snapshot, "/pending/state/phase") != "reward",
            "All original reward panels must complete after their public skip input"
        );
    }
    #[test]
    fn ordinary_attack_respects_original_cooldown_and_selected_cards() {
        let mut state = json!({"phase":"playing","selected":[true],"playerCooldown":2,"playerTenths":30,"playerSeconds":3});
        assert!(attack_ready(&state));
        state["playerTenths"] = json!(20);
        assert!(!attack_ready(&state));
        state["playerTenths"] = json!(30);
        state["enemyAttacking"] = json!(true);
        assert!(!attack_ready(&state));
        state["enemyAttacking"] = json!(false);
        state["selected"] = json!([false]);
        assert!(!attack_ready(&state));
    }
    #[test]
    fn ordinary_attack_button_visibility_and_input_match_original_x86() {
        let fixture: Value = serde_json::from_str(include_str!(
            "../../../../tests/fixtures/original-battle-button.json"
        ))
        .unwrap();
        let (session, manifest, maps, rules) = public_session("playing");
        let base = serde_json::to_value(session.snapshot()).unwrap();
        let c = SceneContent {
            manifest: &manifest,
            maps: &maps,
            rules: &rules,
        };
        for case in fixture["cases"].as_array().unwrap() {
            let mut snapshot = base.clone();
            snapshot["pending"]["state"]
                .as_object_mut()
                .unwrap()
                .extend(case["state"].as_object().unwrap().clone());
            let st = &snapshot["pending"]["state"];
            let visible = case["buttonVisible"].as_bool().unwrap();
            let accepted = case["attackAccepted"].as_bool().unwrap();
            let name = case["name"].as_str().unwrap();
            for (hovered, pressed, expected_frame) in
                [(false, false, 0), (true, false, 1), (true, true, 2)]
            {
                let ui = PresentationState {
                    screen: Screen::Game,
                    hover: hovered.then(|| "battle-attack".into()),
                    pressed: pressed.then(|| "battle-attack".into()),
                    ..Default::default()
                };
                let mut frame = SceneFrame::default();
                compose(&mut frame, &c, &snapshot, &ui);
                let sprite = frame.sprites.iter().find(|sp| sp.id == "battle-attack");
                assert_eq!(sprite.is_some(), visible, "{name}: button visibility");
                let control = frame.controls.iter().find(|ctl| ctl.id == "battle-attack");
                assert_eq!(control.is_some(), visible, "{name}: pointer hitbox");
                if let (Some(sprite), Some(control)) = (sprite, control) {
                    assert_eq!(
                        sprite.frame, expected_frame,
                        "{name}: native pointer feedback"
                    );
                    assert!(control.enabled, "{name}: ineffective clicks still animate");
                    assert_eq!(
                        control.action,
                        if accepted {
                            game("battleAction", "attack", None)
                        } else {
                            Action::Noop
                        },
                        "{name}: actual attack dispatch"
                    );
                }
            }
            let mut core: virtual_life_core::battle::BattleGame =
                serde_json::from_value(st.clone()).unwrap();
            assert_eq!(core.can_attack(), accepted, "{name}: core guard");
            assert_eq!(
                core.attack().is_ok(),
                accepted,
                "{name}: core rejects unavailable attacks"
            );
        }
    }
    #[test]
    fn original_door_animation_has_no_skip_hitbox() {
        let rules = json!({"battle":{"rendering":{"versusDoors":[{"resource":"left.bmp","width":412,"height":480},{"resource":"right.bmp","width":412,"height":480}],"sounds":{}}}});
        let content = SceneContent {
            manifest: &Value::Null,
            maps: &Value::Null,
            rules: &rules,
        };
        let state = json!({"showOpening":true,"openingLeftX":-396,"openingRightX":624});
        let mut frame = SceneFrame::default();
        ordinary(
            &mut frame,
            &content,
            &Value::Null,
            &state,
            &PresentationState::default(),
        );
        assert!(frame.controls.is_empty());
        assert_eq!(frame.sprites[0].x, -396);
        assert_eq!(frame.sprites[1].x, 624);
        assert_eq!(frame.palette, Some("left.bmp".into()));
    }
    #[test]
    fn ordinary_sound_stops_resolve_the_same_original_voice() {
        let state = json!({"input":{"sex":0,"stage":1},"enemy":0,"sounds":["playerWeak"],"soundStops":["playerWeak"]});
        let rules =
            json!({"battle":{"rendering":{"sounds":{"playerVoices":[["weak.wav","strong.wav"]]}}}});
        let content = SceneContent {
            manifest: &Value::Null,
            maps: &Value::Null,
            rules: &rules,
        };
        let (plays, stops) = native_audio(
            &content,
            &json!({"pending":{"kind":"battle","game":"ordinary","state":state}}),
            &Value::Null,
        );
        assert_eq!(
            plays,
            vec![("battle-cue-playerWeak".into(), "weak.wav".into())]
        );
        assert_eq!(stops, vec!["battle-cue-playerWeak"]);
    }
    #[test]
    fn final_shop_controls_keep_original_buy_and_sell_coordinates() {
        let mut frame = SceneFrame::default();
        let rules = json!({"resourcesByAddress":{"0x004960bc":{"resource":"start.bmp","width":52,"height":177}},"shopCardPositions":[[10,20]],"heldShopPositions":[[50,60]]});
        final_controls(
            &mut frame,
            &json!({"phase":"shop","shopSelectedBuy":2,"items":[1],"itemScroll":0}),
            &rules,
            &PresentationState::default(),
            true,
        );
        assert!(frame.sampled_mouse_release);
        let offered = frame
            .controls
            .iter()
            .find(|control| control.id == "final-buy-0")
            .unwrap();
        assert_eq!(offered.bounds, Rect::new(10, 20, 48, 48));
        assert!(offered.native_mouse);
        let confirmation = frame
            .controls
            .iter()
            .find(|control| control.id == "final-trade-confirm")
            .unwrap();
        assert_eq!(confirmation.bounds, Rect::new(393, 423, 59, 25));
        assert_eq!(confirmation.action, game("battleAction", "buy", Some(2)));
        let held = frame
            .controls
            .iter()
            .find(|control| control.id == "final-item-0")
            .unwrap();
        assert_eq!(held.bounds, Rect::new(50, 60, 21, 25));
        assert!(held.native_mouse);
        for (selected, draw, cancel_frame) in [
            (Some(0), "hidden", None),
            (Some(0), "idle", Some(0)),
            (None, "cancelPressed", Some(2)),
            (None, "hidden", None),
        ] {
            let mut frame = SceneFrame::default();
            final_controls(
                &mut frame,
                &json!({
                    "phase":"shop","shopSelectedSell":selected,"items":[1],"drawnShopTrade":draw,
                }),
                &rules,
                &PresentationState::default(),
                true,
            );
            let cancel_art = frame
                .sprites
                .iter()
                .find(|sprite| sprite.id == "final-trade-cancel");
            assert_eq!(cancel_art.map(|sprite| sprite.frame), cancel_frame);
            if let Some(cancel_art) = cancel_art {
                assert_eq!(cancel_art.index_map, [[163, 200]]);
            }
            assert_eq!(
                frame
                    .controls
                    .iter()
                    .any(|control| control.id == "final-trade-cancel"),
                selected.is_some()
            );
        }
    }
}
