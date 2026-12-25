use super::*;
fn bmp(
    f: &mut SceneFrame,
    id: &str,
    dir: &str,
    name: &str,
    x: i32,
    y: i32,
    z: i32,
    source: Option<Rect>,
) -> usize {
    let i = sprite(f, id, format!("install/{dir}/{name}.bmp"), x, y, z);
    if let Some(source) = source {
        f.sprites[i].width = Some(source.width);
        f.sprites[i].height = Some(source.height);
        f.sprites[i].source = Some(source);
    }
    i
}
struct Playfield {
    scene: &'static str,
    folder: &'static str,
    artwork: [&'static str; 2],
    origin: (i32, i32),
}
impl Playfield {
    fn draw(&self, f: &mut SceneFrame, show_board: bool, shake: i32, crop: Option<Rect>) {
        f.camera = CameraState::new(self.scene);
        let [background, board] = self.artwork;
        for (part, file, x, y, z, role, source) in [
            ("background", background, 0, shake, 0, Role::Backdrop, crop),
            (
                "board",
                board,
                self.origin.0,
                self.origin.1 + shake,
                1,
                Role::Board,
                None,
            ),
        ]
        .into_iter()
        .take(1 + usize::from(show_board))
        {
            let index = bmp(
                f,
                &format!("{}-{part}", self.scene),
                self.folder,
                file,
                x,
                y,
                z,
                source,
            );
            f.sprites[index].transparent = Transparency::Opaque;
            f.sprites[index].role = role;
        }
    }
}
fn flc(
    f: &mut SceneFrame,
    id: &str,
    dir: &str,
    name: &str,
    x: i32,
    y: i32,
    z: i32,
    frame: u32,
) -> usize {
    let i = sprite(f, id, format!("install/{dir}/{name}.flc"), x, y, z);
    f.sprites[i].frame = frame;
    i
}
fn gas_animation(f: &mut SceneFrame, id: &str, v: &Value, z: i32, clip: Option<Rect>) {
    let frame = v["decodedFrame"]
        .as_i64()
        .unwrap_or_else(|| i64::from(n(v, "/frame")));
    let i = sprite(f, id, s(v, "/resource"), n(v, "/x"), n(v, "/y"), z);
    // Show the prepared first frame while the animation's own clock is waiting.
    f.sprites[i].frame = frame.max(0) as u32;
    f.sprites[i].clip = clip;
}
fn action(
    f: &mut SceneFrame,
    id: &str,
    label: &str,
    r: Rect,
    name: &str,
    index: Option<usize>,
    keys: &[&str],
) {
    control(f, id, label, r, game("minigameAction", name, index), keys)
}
fn start(f: &mut SceneFrame, name: &str, keys: &[&str], mouse_press: bool) {
    action(
        f,
        "minigame-start",
        name,
        Rect::new(0, 0, 640, 480),
        "start",
        None,
        keys,
    );
    if mouse_press {
        let control = f.controls.last_mut().unwrap();
        control.on_press = Some(control.action.clone());
        control.native_held = true;
        control.keys.push("MouseLeft".into());
    }
}
fn held(f: &mut SceneFrame, id: &str, label: &str, r: Rect, side: &str, keys: &[&str], st: &Value) {
    let pressed = Action::Game(
        json!({"type":"minigameAction","action":"input","left":side=="left"||b(st,"/left"),"right":side=="right"||b(st,"/right"),"fire":b(st,"/fire")}),
    );
    control(f, id, label, r, pressed.clone(), keys);
    let ctrl = f.controls.last_mut().unwrap();
    ctrl.on_press = Some(pressed);
    ctrl.on_release = Some(Action::Game(
        json!({"type":"minigameAction","action":"input","left":side!="left"&&b(st,"/left"),"right":side!="right"&&b(st,"/right"),"fire":b(st,"/fire")}),
    ));
}
fn score(f: &mut SceneFrame, id: &str, value: i32, x: i32, y: i32) {
    text(f, id, value.to_string(), Rect::new(x, y, 120, 16), [255; 4]);
    f.texts.last_mut().unwrap().font = TextFont::Ascii;
}

pub(super) fn compose(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &PresentationState,
) {
    let state = &snapshot["pending"]["state"];
    let name = s(snapshot, "/pending/game");
    f.hold_on_exit |= matches!(name, "gas" | "tracking" | "firebee" | "fire" | "hammer");
    match name {
        "tracking" => tracking(f, c, state, ui),
        "hammer" => hammer(f, state, ui),
        "fist" => fist(f, state),
        "gas" => gas(f, state),
        "fire" => fire(f, state),
        "firebee" => firebee(f, state),
        "spiritSlots" => {
            super::map::compose(f, c, snapshot, ui);
            f.controls.clear();
            let first = f.sprites.len();
            let palette = ui
                .runtime
                .spirit_slot_palette
                .clone()
                .or_else(|| slot_palette(f));
            slots(f, c, state);
            for sprite in &mut f.sprites[first..] {
                sprite.bitmap_palette.clone_from(&palette);
            }
        }
        _ => {}
    }
    if name != "spiritSlots"
        && (s(state, "/phase") == "reward" || name == "fire" && b(state, "/rewardStarted"))
    {
        // The fire loop drains keyboard records at 0044FBDA before the
        // bonus polls again. The held right mouse button survives both polls.
        let keys: &[&str] = if name == "fire" {
            &["MouseRight"]
        } else {
            &["Escape:up", "MouseRight"]
        };
        action(
            f,
            "minigame-finish-reward",
            "完成小游戏奖励",
            // 00453B79..00453B8D accepts Escape or the right mouse button.
            // A normal left click and Enter/Space do not skip the counter.
            Rect::new(0, 0, 0, 0),
            "finishRewardAnimation",
            None,
            keys,
        );
        f.controls.last_mut().unwrap().native_held = true;
    }
    f.tick = Some(json!({"type":"minigameTick"}));
}

fn bonus_at(f: &mut SceneFrame, kind: &str, state: &Value, _clock: u64) {
    if !b(state, "/visible") || b(state, "/finished") {
        return;
    }
    let (x, y) = match kind {
        "ham" | "fire" => (191, 142),
        "targ" => (213, 125),
        "fly" => (133, 96),
        _ => (173, 96),
    };
    bmp(
        f,
        "bonus-description",
        "public/bonus",
        &format!("{kind}desc"),
        x,
        y,
        100,
        None,
    );
    let i = flc(
        f,
        "bonus-animation",
        "public/bonus",
        &format!("{kind}bns"),
        x + 51,
        y + 62,
        101,
        0,
    );
    f.sprites[i].playback = Some(Playback {
        interval_ms: 40,
        once: true,
        max_advances: 1,
        immediate: true,
    });
    for (key, units, dy) in [
        ("value", "valueUnits", 7),
        ("increment", "incrementUnits", 70),
    ] {
        let value = n(state, &format!("/{key}"));
        let mut digits = value
            .unsigned_abs()
            .to_string()
            .chars()
            .map(|ch| ch.to_digit(10).unwrap_or(0))
            .collect::<Vec<_>>();
        if let Some(unit) = state[units].as_u64()
            && let Some(last) = digits.last_mut()
        {
            *last = unit as u32;
        }
        let width = n(state, "/digitCount").max(0) as usize;
        for index in 0..width {
            if index + digits.len() < width {
                continue;
            }
            let digit = digits[index + digits.len() - width];
            bmp(
                f,
                &format!("bonus-{key}-{index}"),
                "public/bonus",
                &format!("{kind}fig"),
                x + 157 + index as i32 * 28,
                y + dy,
                102,
                Some(Rect::new(digit as i32 * 26, 0, 26, 38)),
            );
        }
    }
}

mod tracking;
use tracking::*;

mod hammer;
use hammer::*;

mod fist;
use fist::*;

mod gas;
use gas::*;

mod result;
pub(super) use result::*;

mod firebee;
pub(super) use firebee::*;

mod fire;
use fire::*;

mod slots;
pub(crate) use slots::*;

#[cfg(all(test, framework_regression))]
crate::regression!("presentation/minigames");
