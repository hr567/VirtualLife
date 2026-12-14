//! 004452B0 keeps the old front during 83 red palette waits. 0044533C
//! then submits the completed back before palette/surface/audio destruction.
use super::*;
use std::sync::OnceLock;
use virtual_life_core::final_battle::{FinalBattleGame, FinalBattlePhase, FinalBattleRules};

const PALETTE: &str = "install/endfight/xw02.flc";
const CURSOR: &str = "install/public/e2mouse.bmp";
const LOSS: &str = "cd/data/endfight/bosswin.flc";
const WIN: &str = "cd/data/endfight/xmb09.flc";
const LAST_SUBMIT: u32 = 84;

fn rules() -> &'static FinalBattleRules {
    static RULES: OnceLock<FinalBattleRules> = OnceLock::new();
    RULES.get_or_init(|| {
        let catalog: Value =
            serde_json::from_str(include_str!("../../../../assets/catalog/rules.json")).unwrap();
        serde_json::from_value(catalog["finalBattle"].clone()).unwrap()
    })
}
fn freeze(mut frame: SceneFrame) -> SceneFrame {
    frame.controls.clear();
    frame.tick = None;
    frame
        .requests
        .retain(|request| matches!(request, SceneRequest::CursorHidden(true)));
    frame.stopped_sounds.clear();
    frame.sounds.retain(|sound| sound.id == "final-music");
    let sprites = &frame.sprites;
    let palette = &frame.palette;
    frame.required_resources.retain(|resource| {
        palette.as_ref() == Some(resource)
            || sprites.iter().any(|sprite| &sprite.resource_id == resource)
    });
    for sprite in &mut frame.sprites {
        sprite.playback = None;
        // The fixed bitmap map is derived when the saved surface is rendered.
        if battle::final_bitmap_index_map(&sprite.resource_id).is_some() {
            sprite.index_map.clear();
        }
    }
    frame
}

/// Called after successful pixel composition, including the resolved cursor.
pub(crate) fn capture(frame: &SceneFrame, snapshot: &Value, ui: &mut PresentationState) {
    if events::blocking(ui) {
        return;
    }
    if ui.screen == Screen::Game
        && s(snapshot, "/pending/game") == "final"
        && ["ready", "playing"].contains(&s(snapshot, "/pending/state/phase"))
        && frame
            .sprites
            .iter()
            .any(|sprite| sprite.id == "final-background")
    {
        ui.runtime.final_battle_front = Some(freeze(frame.clone()));
    } else {
        ui.runtime.final_battle_front = None;
    }
}

pub(super) fn cue(
    c: &SceneContent<'_>,
    previous: &Value,
    effect: &Value,
    ui: &mut PresentationState,
) -> NativeCue {
    let mut snapshot = previous.clone();
    snapshot["pending"] = json!({"kind":"battle","game":"final","state":effect["drawnState"]});
    // Normal clients have a real submitted front. A host used without a pixel
    // compositor can only reconstruct its preterminal view; never substitute
    // such a reconstruction when a real submission is available.
    let front = ui.runtime.final_battle_front.take().unwrap_or_else(|| {
        let mut view = ui.clone();
        view.runtime.sequence = None;
        freeze(super::compose(c, previous, &view))
    });
    NativeCue {
        kind: "final-battle-ending".into(),
        data: json!({"snapshot":snapshot,"terminalElapsedMs":effect["elapsedMs"]}),
        final_ending: Some(FinalBattleEnding {
            front,
            back: None,
            pointer: ui.pointer,
            hover: ui.hover.clone(),
            left_down: ui.runtime.mouse_left_down,
            attack_released: ui.runtime.battle_button_release_frame
                == Some(ui.runtime.frame_number.saturating_add(1)),
        }),
        serial: ui.runtime.frame_number,
        ..Default::default()
    }
}

pub(super) fn prepare(c: &SceneContent<'_>, ui: &mut PresentationState) {
    let Some(cue) = ui
        .runtime
        .sequence
        .as_ref()
        .and_then(|sequence| sequence.cues.front())
        .filter(|cue| cue.kind == "final-battle-ending" && !cue.started)
    else {
        return;
    };
    let Some(surface) = cue.final_ending.as_ref() else {
        return;
    };
    let snapshot = cue.data["snapshot"].clone();
    let elapsed = cue.data["terminalElapsedMs"]
        .as_u64()
        .unwrap_or(0)
        .min(u64::from(u32::MAX)) as u32;
    let pointer = surface.pointer;
    let hover = surface.hover.clone();
    let left_down = surface.left_down;
    let release_frame = surface.attack_released.then_some(ui.runtime.frame_number);
    let live_hover = std::mem::replace(&mut ui.hover, hover);
    let live_pointer = std::mem::replace(&mut ui.pointer, pointer);
    let live_left_down = std::mem::replace(&mut ui.runtime.mouse_left_down, left_down);
    let live_release =
        std::mem::replace(&mut ui.runtime.battle_button_release_frame, release_frame);
    // The domain tick has already drawn the combat objects. Only its UI-owned
    // card clocks and Play/Stop calls remain to be consumed, exactly once.
    battle::update(c, &snapshot, ui, elapsed);
    clocks::accept_submitted_frame(c, &snapshot, ui);
    let mut view = ui.clone();
    view.runtime.sequence = None;
    view.runtime.final_battle_front = None;
    let back = freeze(super::compose(c, &snapshot, &view));
    ui.hover = live_hover;
    ui.pointer = live_pointer;
    ui.runtime.mouse_left_down = live_left_down;
    ui.runtime.battle_button_release_frame = live_release;
    if let Some(cue) = ui
        .runtime
        .sequence
        .as_mut()
        .and_then(|sequence| sequence.cues.front_mut())
        && let Some(surface) = &mut cue.final_ending
    {
        surface.back = Some(back);
    }
}

pub(super) fn advance(cue: &mut NativeCue, first: bool) -> bool {
    if !first && cue.frame == LAST_SUBMIT {
        return true;
    }
    if n(&cue.data, "/snapshot/pending/state/hp") > 0 {
        cue.frame = LAST_SUBMIT;
        cue.elapsed_ms = 0;
    } else {
        cue.elapsed_ms = cue.elapsed_ms.min(830);
        cue.frame = if cue.elapsed_ms == 830 {
            LAST_SUBMIT
        } else {
            (cue.elapsed_ms / 10 + 1).min(83) as u32
        };
    }
    false
}

pub(super) fn compose(ui: &PresentationState) -> Option<SceneFrame> {
    let cue = ui.runtime.sequence.as_ref()?.cues.front()?;
    if cue.kind != "final-battle-ending" {
        return None;
    }
    let surfaces = cue.final_ending.as_ref()?;
    let source = if cue.frame == LAST_SUBMIT {
        surfaces.back.as_ref()?
    } else {
        &surfaces.front
    };
    let mut frame = source.clone();
    // Saved transition frames can still contain the old empty bar layer.
    for fill in &mut frame.fills {
        if fill.id.starts_with("final-hp-empty-") {
            fill.z = battle::FINAL_HEALTH_BACKGROUND_Z;
        }
    }
    for sprite in &mut frame.sprites {
        // Older saves captured the pressed cursor outside the bitmap.
        if sprite.resource_id == CURSOR && sprite.source == Some(Rect::new(24, 0, 24, 24)) {
            sprite.source = Some(Rect::new(0, 24, 24, 24));
        }
        if sprite.id.starts_with("final-layer-") && sprite.transparent == Transparency::FirstPixel {
            sprite.transparent =
                Transparency::Index(battle::final_layer_color_key(&sprite.resource_id));
        }
        battle::apply_final_bitmap_palette(sprite);
    }
    frame.hold_on_exit = true;
    frame.key = format!("native-presentation:final-battle-ending:{}", cue.serial);
    // The native back remains allocated while only the old front is visible.
    // Keep its resources resident even when a new terminal hover or layer was
    // absent from the previous submit; switching at830ms cannot trigger a load.
    let mut required: std::collections::BTreeSet<String> =
        frame.required_resources.iter().cloned().collect();
    for surface in std::iter::once(&surfaces.front).chain(surfaces.back.iter()) {
        required.extend(surface.required_resources.iter().cloned());
        required.extend(surface.palette.iter().cloned());
        for sprite in &surface.sprites {
            required.insert(sprite.resource_id.clone());
            required.extend(sprite.palette.iter().cloned());
        }
        for text in &surface.texts {
            required.extend(text.palette.iter().cloned());
        }
        for fill in &surface.fills {
            required.extend(fill.palette.iter().cloned());
        }
    }
    frame.required_resources = required.into_iter().collect();
    if cue.started && n(&cue.data, "/snapshot/pending/state/hp") <= 0 {
        frame.palette_ops.push(NativePaletteOp::Toward {
            target: [255, 0, 0],
            steps: cue.frame.min(83) as u8,
        });
    }
    Some(frame)
}

pub(super) fn cleanup(ui: &mut PresentationState) {
    ui.runtime.final_battle_front = None;
    ui.runtime.mouse_left_down = false;
    ui.runtime.battle_button_release_frame = None;
    ui.runtime
        .one_shots
        .retain(|sound| !sound.id.starts_with("final-"));
    if let Some(profile) = ui.profile.as_object_mut() {
        profile.remove("_finalCardClocks");
    }
}

fn rect_valid(rect: &Rect) -> bool {
    (-4096..=4096).contains(&rect.x)
        && (-4096..=4096).contains(&rect.y)
        && rect.width <= 4096
        && rect.height <= 4096
}
fn resource_valid(resource: &str) -> bool {
    resource == CURSOR
        || rules()
            .resources_by_address
            .as_object()
            .is_some_and(|entries| entries.values().any(|meta| meta["resource"] == resource))
        || rules()
            .enemy_animations
            .iter()
            .any(|meta| meta.asset_path == resource)
        || rules()
            .player_animations
            .iter()
            .any(|meta| meta.asset_path == resource)
}
fn surface_valid(frame: &SceneFrame) -> bool {
    let mut backgrounds = frame
        .sprites
        .iter()
        .filter(|sprite| sprite.id == "final-background");
    if !backgrounds.next().is_some_and(|sprite| {
        sprite.resource_id == PALETTE
            && sprite.frame < 3
            && sprite.x == 0
            && sprite.y == 0
            && sprite.transparent == Transparency::Opaque
    }) || backgrounds.next().is_some()
    {
        return false;
    }
    let mut cursors = frame
        .sprites
        .iter()
        .filter(|sprite| sprite.id == "shell-cursor");
    if !cursors
        .next()
        .is_some_and(|sprite| sprite.resource_id == CURSOR)
        || cursors.next().is_some()
    {
        return false;
    }
    frame.palette.as_deref() == Some(PALETTE)
        && frame.controls.is_empty()
        && frame.tick.is_none()
        && frame.requests.len() == 1
        && matches!(frame.requests[0], SceneRequest::CursorHidden(true))
        && frame.video.is_none()
        && frame.summary.is_none()
        && frame.offset == (0, 0)
        && frame.transform.is_none()
        && frame.color_scale.is_none()
        && frame.palette_sections.is_empty()
        && frame.palette_overrides.is_empty()
        && frame.palette_rgba.is_none()
        && frame.palette_ops.is_empty()
        && frame.stopped_sounds.is_empty()
        && frame.sprites.len() <= 128
        && frame.texts.len() <= 32
        && frame.fills.len() <= 2
        && frame.required_resources.len() <= 16
        && frame
            .required_resources
            .iter()
            .all(|resource| resource_valid(resource))
        && frame.sounds.len() == 1
        && frame.sounds[0].id == "final-music"
        && frame.sounds[0].looped
        && !frame.sounds[0].paused
        && frame.sounds[0].resource_id
            == s(&rules().resources_by_address["0x00496208"], "/resource")
        && frame.sprites.iter().all(|sprite| {
            (sprite.id.starts_with("final-") || sprite.id == "shell-cursor")
                && resource_valid(&sprite.resource_id)
                && sprite.playback.is_none()
                && sprite.frame < 4096
                && sprite.palette.is_none()
                && sprite.palette_effect.is_none()
                && sprite.color_scale.is_none()
                && sprite.index_map.is_empty()
                && sprite.rgb_index_map.is_empty()
                && (-4096..=4096).contains(&sprite.x)
                && (-4096..=4096).contains(&sprite.y)
                && sprite.width.is_none_or(|value| value <= 4096)
                && sprite.height.is_none_or(|value| value <= 4096)
                && sprite.source.as_ref().is_none_or(rect_valid)
                && sprite.clip.as_ref().is_none_or(rect_valid)
        })
        && frame.texts.iter().all(|text| {
            text.id.starts_with("final-")
                && text.text.len() <= 2048
                && rect_valid(&text.bounds)
                && text.clip.as_ref().is_none_or(rect_valid)
                && text.palette.is_none()
                && matches!(text.palette_index, Some(81 | 255))
        })
        && frame.fills.iter().all(|fill| {
            fill.id.starts_with("final-hp-empty-")
                && rect_valid(&fill.bounds)
                && fill.palette.is_none()
                && fill.palette_index == Some(0)
        })
}
pub(super) fn valid(cue: &NativeCue) -> bool {
    if cue.motion.is_some() || cue.audio.is_some() {
        return false;
    }
    let Some(surface) = cue.final_ending.as_ref() else {
        return false;
    };
    if !(-4096..=4096).contains(&surface.pointer.0) || !(-4096..=4096).contains(&surface.pointer.1)
    {
        return false;
    }
    let pending = &cue.data["snapshot"]["pending"];
    if pending["kind"] != "battle"
        || pending["game"] != "final"
        || cue.data["terminalElapsedMs"]
            .as_u64()
            .is_none_or(|ms| ms > u64::from(u32::MAX))
    {
        return false;
    }
    let Ok(game) = serde_json::from_value::<FinalBattleGame>(pending["state"].clone()) else {
        return false;
    };
    if !game.valid_saved_state(rules())
        || !game.finished
        || game.phase != FinalBattlePhase::Finished
        || game.drawn_combat.is_none()
        || ![11, 12].contains(&game.combat_state)
    {
        return false;
    }
    let victory = game.hp > 0;
    let (actor, last, index) = if victory {
        (WIN, 62, 23)
    } else {
        (LOSS, 24, 24)
    };
    let actor_frame = |frame: &SceneFrame, expected: u32| {
        let mut matches = frame
            .sprites
            .iter()
            .filter(|sprite| sprite.resource_id == actor);
        matches
            .next()
            .is_some_and(|sprite| sprite.frame == expected && sprite.x == 0 && sprite.y == 0)
            && matches.next().is_none()
    };
    if game.combat_state != if victory { 11 } else { 12 }
        || game.enemy_tracks[index].frame != last
        || !game
            .layers
            .iter()
            .any(|layer| layer.asset_path == actor && layer.frame == last)
        || !surface_valid(&surface.front)
        || !actor_frame(&surface.front, last - 1)
        || surface
            .back
            .as_ref()
            .is_some_and(|frame| !surface_valid(frame) || !actor_frame(frame, last))
        || surface
            .hover
            .as_deref()
            .is_some_and(|id| !id.starts_with("final-") || id.len() > 96)
    {
        return false;
    }
    if !cue.started {
        return cue.frame == 0 && cue.elapsed_ms == 0 && surface.back.is_none();
    }
    surface.back.is_some()
        && if victory {
            cue.frame == LAST_SUBMIT && cue.elapsed_ms == 0
        } else {
            cue.elapsed_ms <= 830
                && cue.frame
                    == if cue.elapsed_ms == 830 {
                        LAST_SUBMIT
                    } else {
                        (cue.elapsed_ms / 10 + 1).min(83) as u32
                    }
        }
}
