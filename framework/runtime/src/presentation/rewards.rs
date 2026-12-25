//! Original skill screen (0041C2A0) and mission dialogue (004181A0).
//! Settlement has already happened. Presenting or restoring a page never pays it again.
use super::*;

pub(crate) const SKILL: &str = "install/bmp/skill.bmp";
pub(crate) const MISSION: &str = "install/bmp/missionbg.bmp";
pub(crate) const PANEL: &str = "install/bmp/jpm0x05.bmp";
pub(crate) const SPY: &str = "install/bmp/spy.bmp";
pub(crate) const PICTURE: &str = "install/bmp/mispic.bmp";
const NEXT: &str = "install/ani/3.flc";

pub(super) fn valid_skill(effect: &Value) -> bool {
    matches!(effect["skillId"].as_u64(), Some(0..=25))
        && matches!(effect["level"].as_u64(), Some(1..=3))
        && effect["amount"]
            .as_i64()
            .is_some_and(|v| i16::try_from(v).is_ok())
        && effect["percentage"].is_boolean()
        && matches!(
            effect["address"].as_u64(),
            Some(0x4b6486 | 0x4b6488 | 0x4b648a | 0x4b648e | 0x4b6490 | 0x4b6492 | 0x4b6494)
        )
}

fn backdrop(f: &mut SceneFrame, resource: &str) {
    let i = sprite(f, "reward-background", resource, 0, 0, 0);
    f.sprites[i].transparent = Transparency::Opaque;
    f.sprites[i].role = Role::Backdrop;
    f.palette = Some(resource.into());
    f.hold_while_loading = true;
    f.requests.push(SceneRequest::CursorHidden(true));
}

// 0040E840 centers by encoded byte count in an 8-pixel cell grid.
fn centered(f: &mut SceneFrame, id: &str, value: &str, x: i32, y: i32, cells: i32) {
    let bytes = encoding_rs::GBK.encode(value).0;
    let left = x + (cells - bytes.len() as i32) * 4;
    line(f, id, &bytes, left, y, 255);
}

fn line(f: &mut SceneFrame, id: &str, bytes: &[u8], x: i32, y: i32, color: u8) {
    let value = encoding_rs::GBK.decode(bytes).0;
    text(
        f,
        id,
        value,
        Rect::new(x, y, bytes.len() as u32 * 8, 16),
        [255; 4],
    );
    let t = f.texts.last_mut().unwrap();
    t.font = TextFont::N1Bytes(bytes.to_vec());
    t.palette.clone_from(&f.palette);
    t.palette_index = Some(color);
}

fn confirm(f: &mut SceneFrame, keys: &[&str]) {
    control(
        f,
        "reward-notice-continue",
        "继续",
        Rect::new(0, 0, 640, 480),
        Action::Ui(UiAction::AdvancePresentation),
        keys,
    );
}

pub(super) fn skill(f: &mut SceneFrame, c: &SceneContent<'_>, snapshot: &Value, cue: &NativeCue) {
    let effect = &cue.data["effect"];
    let id = n(effect, "/skillId") as usize;
    let level = n(effect, "/level") as usize;
    let rule = &c.rules["skills"][id];
    let skills = &c.rules["statusRendering"]["skills"];
    let trigger = n(rule, "/trigger") as usize;
    let attr = n(rule, "/attribute") as usize;
    // Old captures may contain the first doctor rank as the name of skill 25.
    // Resolve by slot, never by the serialized label or the current profession.
    let (title, model) = if id == 25 {
        let stage = cue.data["stage"]
            .as_i64()
            .unwrap_or_else(|| i64::from(n(snapshot, "/life/stage")))
            .clamp(0, 5);
        (
            map::stage_name(stage as i32).unwrap().to_owned(),
            stage as usize,
        )
    } else {
        let rank = ["", "入门", "进阶", "专业"][level];
        (format!("{}{rank}级", s(rule, "/name")), 6 + id)
    };
    let attribute = s(&skills["attributeNames"][attr], "");
    let prefix = [
        "每次战斗",
        "每次事件",
        "每次游戏",
        "经过起始点",
        "经过发薪格",
    ][trigger];
    let amount = n(effect, "/amount");
    let suffix = if trigger == 4 { "%" } else { "" };
    let award = format!("{prefix}{attribute}加{amount}{suffix}");
    backdrop(f, SKILL);
    let sex = usize::from(snapshot["player"]["sex"] == "female");
    let actor = c.resolve(&character_animation(c.rules, sex * 31 + model, 0));
    f.palette_sections.push((actor.clone(), 162, 201));
    let i = sprite(f, "skill-actor", actor, 336, 118, 1);
    f.sprites[i].transparent = Transparency::FirstFramePixel;
    f.sprites[i].playback = Some(Playback {
        interval_ms: 50,
        max_advances: 1,
        immediate: true,
        ..Default::default()
    });
    centered(f, "skill-title", &title, 379, 331, 15);
    centered(f, "skill-effect", &award, 360, 409, 20);
    f.description = format!("技能奖励。{title}。{award}。");
    confirm(f, &["Enter", "Space", "Escape", "MouseRight"]);
}

fn mission(f: &mut SceneFrame, illustration: &str) {
    backdrop(f, MISSION);
    f.hold_on_exit = true;
    // 0041856E..004185A9 installs two independent BMP palette ranges.
    // The base palette alone leaves both the detective and the picture black.
    f.palette_sections.push((SPY.into(), 142, 161));
    sprite(f, "mission-spy", SPY, 424, 0, 1);
    sprite(f, "mission-frame", PICTURE, 104, 32, 2);
    if !illustration.is_empty() {
        f.palette_sections.push((illustration.into(), 162, 211));
        let i = sprite(f, "mission-illustration", illustration, 107, 55, 3);
        f.sprites[i].transparent = Transparency::Opaque;
    }
    sprite(f, "mission-panel", PANEL, 0, 360, 4);
    let i = sprite(f, "mission-next", NEXT, 504, 443, 5);
    f.sprites[i].playback = Some(Playback {
        interval_ms: 250,
        max_advances: 1,
        ..Default::default()
    });
    f.palette_sections.push((NEXT.into(), 222, 254));
}

pub(super) fn multiplier(f: &mut SceneFrame, cue: &NativeCue) {
    mission(f, s(&cue.scene, "/backgroundResource"));
    let times = n(&cue.data, "/multiplier");
    centered(
        f,
        "mission-multiplier",
        &format!("任务奖励翻 {times} 倍!"),
        0,
        405,
        80,
    );
    f.description = format!("任务完成。{times} 倍任务奖励。奖励已到账。");
    confirm(f, &["Enter", "Space"]);
}

pub(crate) fn is_mission_dialogue(snapshot: &Value) -> bool {
    let pending = &snapshot["pending"];
    pending["kind"] == "dialogue"
        && !native_event_dialogue(snapshot)
        && (s(snapshot, "/scene/backgroundResource").starts_with("install/mission/")
            || snapshot["scene"]["patternResource"] == MISSION
            || (24999..=25014).contains(&n(pending, "/dialogueId")))
}

pub(super) fn mission_dialogue(f: &mut SceneFrame, snapshot: &Value) -> bool {
    if !is_mission_dialogue(snapshot) {
        return false;
    }
    let pending = &snapshot["pending"];
    let illustration = s(snapshot, "/scene/backgroundResource");
    let page = n(pending, "/dialogueId");
    mission(
        f,
        match page {
            24999 => "install/bmp/money.bmp",
            25000..=25014 => "",
            _ => illustration,
        },
    );
    let speaker = s(pending, "/speaker");
    if !speaker.is_empty() {
        line(
            f,
            "mission-speaker",
            &encoding_rs::GBK.encode(speaker).0,
            127,
            365,
            140,
        );
    }
    // 0040BFC0 indents the first row by four bytes, then writes 48 bytes per row.
    let bytes = encoding_rs::GBK.encode(s(pending, "/text")).0;
    let (first, rest) = bytes.split_at(bytes.len().min(44));
    for (row, bytes) in std::iter::once(first).chain(rest.chunks(48)).enumerate() {
        line(
            f,
            &format!("mission-text-{row}"),
            bytes,
            if row == 0 { 159 } else { 127 },
            381 + 16 * row as i32,
            255,
        );
    }
    control(
        f,
        "event-continue",
        "继续对话",
        Rect::new(0, 0, 640, 480),
        Action::Game(json!({"type":"advanceEvent"})),
        &["Enter", "Space"],
    );
    true
}
