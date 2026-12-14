//! Original level panels (00424ae0), spirit appearance (0041ea10) and
//! departure (00420030), using resources and trajectories executed from x86.
use super::*;
use std::sync::OnceLock;

fn data() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!(
            "../../../../assets/catalog/native-map-events.json"
        ))
        .unwrap()
    })
}
fn context(snapshot: &Value, effect: &Value, field: &str) -> Value {
    let mut result = snapshot.clone();
    if let Some(fields) = effect[field].as_object() {
        for (k, v) in fields {
            result[k] = v.clone();
        }
    }
    result["pending"] = Value::Null;
    result["scene"] = Value::Null;
    result
}
fn cue(kind: &str, snapshot: Value, index: usize) -> NativeCue {
    let mut data = json!({"snapshot":snapshot,"index":index});
    if matches!(kind, "level-change" | "spirit-die-help") {
        data["submissionVersion"] = json!(1);
    }
    NativeCue {
        kind: kind.into(),
        data,
        ..Default::default()
    }
}
fn attachment(snapshot: &Value, spirit: i32) -> Option<usize> {
    let travel = b(snapshot, "/life/traveling");
    let travel_index = ["desert", "play", "business", "acient"]
        .iter()
        .position(|id| *id == s(snapshot, "/mapId"));
    a(data(), "/attach").iter().position(|row| {
        n(row, "/spirit") == spirit
            && n(row, "/sex") == 0
            && b(row, "/traveling") == travel
            && if travel {
                row["travelIndex"].as_u64() == travel_index.map(|i| i as u64)
            } else {
                n(row, "/stage") == n(snapshot, "/life/stage")
            }
    })
}
fn departure(snapshot: &Value, spirit: i32) -> Option<usize> {
    let stage = match n(snapshot, "/life/stage") {
        4 => 3,
        v => v,
    };
    a(data(), "/leave").iter().position(|row| {
        n(row, "/stage") == stage
            && n(row, "/spirit") == spirit
            && n(row, "/facing") == n(snapshot, "/mapFacing").clamp(0, 3)
    })
}
pub(super) fn cues(
    _c: &SceneContent<'_>,
    previous: &Value,
    next: &Value,
    effect: &Value,
) -> Vec<NativeCue> {
    match s(effect, "/type") {
        "experienceLevelChanged" => {
            let before = n(effect, "/beforeLevel");
            let after = n(effect, "/afterLevel");
            if before == after {
                return vec![];
            }
            let mut row = cue(
                "level-change",
                context(next, effect, "context"),
                usize::from(after < before),
            );
            row.data["beforeLevel"] = json!(before);
            vec![row]
        }
        "spiritAttached" => {
            let snapshot = context(next, effect, "afterContext");
            attachment(&snapshot, n(effect, "/spiritId"))
                .map(|i| vec![cue("spirit-appear", snapshot, i)])
                .unwrap_or_default()
        }
        "spiritEncounterFinished" if n(effect, "/spiritId") == 0 => {
            let snapshot = context(next, effect, "context");
            attachment(&snapshot, 0)
                .map(|i| {
                    let mut row = cue("spirit-die-help", snapshot, i);
                    row.data["audioSerial"] = previous["revision"].clone();
                    vec![row]
                })
                .unwrap_or_default()
        }
        "spiritDeparted" => {
            let snapshot = context(previous, effect, "context");
            departure(&snapshot, n(effect, "/spiritId"))
                .map(|i| {
                    let mut row = cue("spirit-leave", snapshot, i);
                    row.data["voiceMs"] =
                        json!(n(&data()["leave"][i], "/sounds/0/durationMs").max(1));
                    vec![row]
                })
                .unwrap_or_default()
        }
        _ => vec![],
    }
}
fn record(cue: &NativeCue) -> &'static Value {
    let key = match cue.kind.as_str() {
        "level-change" => "levels",
        "spirit-leave" => "leave",
        _ => "attach",
    };
    &data()[key][n(&cue.data, "/index").max(0) as usize]
}
pub(super) fn departure_voice(cue: &NativeCue) -> &'static str {
    s(record(cue), "/sounds/0/resource")
}
pub(super) fn level_voice(cue: &NativeCue) -> &'static str {
    s(record(cue), "/sounds/0/resource")
}

struct SpiritAudioOwner {
    index: usize,
    serial: u64,
    description: bool,
    legacy_appearance_ms: u64,
    clock_started: bool,
}
fn spirit_audio_owner(snapshot: &Value, ui: &PresentationState) -> Option<SpiritAudioOwner> {
    if ui.screen != Screen::Game || super::native_result(snapshot, ui) {
        return None;
    }
    if let Some(cue) = ui.runtime.sequence.as_ref().and_then(|q| q.cues.front()) {
        if !valid(cue) {
            return None;
        }
        return match cue.kind.as_str() {
            "spirit-appear" => Some(SpiritAudioOwner {
                index: n(&cue.data, "/index") as usize,
                serial: cue.data["snapshot"]["revision"].as_u64().unwrap_or(0),
                description: false,
                legacy_appearance_ms: cue.elapsed_ms,
                clock_started: cue.started,
            }),
            "spirit-die-help" => Some(SpiritAudioOwner {
                index: n(&cue.data, "/index") as usize,
                serial: cue.data["audioSerial"].as_u64().unwrap_or(0),
                description: true,
                legacy_appearance_ms: 0,
                clock_started: cue.started,
            }),
            _ => None,
        };
    }
    let spirit = snapshot["pending"]["spirit"].as_i64()?;
    Some(SpiritAudioOwner {
        index: attachment(snapshot, spirit as i32)?,
        serial: snapshot["revision"].as_u64().unwrap_or(0),
        description: true,
        legacy_appearance_ms: 0,
        clock_started: true,
    })
}
fn initial_spirit_audio(owner: &SpiritAudioOwner) -> SpiritEncounterAudio {
    SpiritEncounterAudio {
        attachment_index: owner.index,
        serial: owner.serial,
        appearance: NativeCueAudio {
            position_ms: owner.legacy_appearance_ms,
            finished: false,
        },
        description: owner.description.then(NativeCueAudio::default),
    }
}
/// Also called before the first draw after restore. Old description/help saves
/// contain no PCM cursor; retain their zero-position fallback without guessing.
pub(crate) fn prepare_spirit_audio(snapshot: &Value, ui: &mut PresentationState) -> bool {
    if ui.screen != Screen::Game {
        return false;
    }
    let Some(owner) = spirit_audio_owner(snapshot, ui) else {
        ui.runtime.spirit_audio = None;
        return false;
    };
    let current = &mut ui.runtime.spirit_audio;
    if !current
        .as_ref()
        .is_some_and(|state| state.attachment_index == owner.index && state.serial == owner.serial)
    {
        *current = Some(initial_spirit_audio(&owner));
        return true;
    }
    if owner.description {
        current
            .as_mut()
            .unwrap()
            .description
            .get_or_insert_with(NativeCueAudio::default);
    }
    false
}
pub(super) fn advance_spirit_audio(
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &mut PresentationState,
    dt: u32,
) {
    let description_started = ui
        .runtime
        .spirit_audio
        .as_ref()
        .is_some_and(|state| state.description.is_some());
    let initialized = prepare_spirit_audio(snapshot, ui);
    if initialized
        || ui.runtime.device_audio
        || !spirit_audio_owner(snapshot, ui).is_some_and(|owner| owner.clock_started)
    {
        return;
    }
    if let Some(state) = &mut ui.runtime.spirit_audio {
        let row = &data()["attach"][state.attachment_index];
        for (index, audio) in [
            (0, Some(&mut state.appearance)),
            (1, state.description.as_mut()),
        ] {
            // A restored handoff can expose the description before its first
            // draw. The previous appearance interval never advances a new voice.
            if index == 1 && !description_started {
                continue;
            }
            let Some(audio) = audio else {
                continue;
            };
            if audio.finished {
                continue;
            }
            audio.position_ms = audio.position_ms.saturating_add(u64::from(dt));
            let resource = s(&row["sounds"][index], "/resource");
            let duration = c.manifest["_audioDurations"][resource]
                .as_u64()
                .or_else(|| row["sounds"][index]["durationMs"].as_u64());
            if let Some(duration) = duration {
                audio.finished = audio.position_ms >= duration;
                audio.position_ms = audio.position_ms.min(duration);
            }
        }
    }
}
pub(super) fn valid_spirit_audio(ui: &PresentationState) -> bool {
    ui.runtime.spirit_audio.as_ref().is_none_or(|state| {
        state.attachment_index < a(data(), "/attach").len()
            && state.appearance.position_ms <= 604_800_000
            && state
                .description
                .as_ref()
                .is_none_or(|audio| audio.position_ms <= 604_800_000)
    })
}
/// The fixed catalog, rather than a saved resource string, owns both identities.
#[cfg(any(feature = "web-client", test))]
pub(crate) fn spirit_audio_identities(
    state: &SpiritEncounterAudio,
) -> [(&'static str, &'static str); 2] {
    let row = &data()["attach"][state.attachment_index];
    [
        ("spirit-appearance", s(row, "/sounds/0/resource")),
        ("spirit-description", s(row, "/sounds/1/resource")),
    ]
}
fn spirit_sounds(f: &mut SceneFrame, ui: &PresentationState, owner: SpiritAudioOwner) {
    let legacy;
    let state = if let Some(state) = ui
        .runtime
        .spirit_audio
        .as_ref()
        .filter(|state| state.attachment_index == owner.index && state.serial == owner.serial)
    {
        state
    } else {
        legacy = initial_spirit_audio(&owner);
        &legacy
    };
    let row = &data()["attach"][owner.index];
    let starting_description = NativeCueAudio::default();
    let description = owner
        .description
        .then(|| state.description.as_ref().unwrap_or(&starting_description));
    for (index, id, audio) in [
        (0, "spirit-appearance", Some(&state.appearance)),
        (1, "spirit-description", description),
    ] {
        let Some(audio) = audio.filter(|audio| !audio.finished) else {
            continue;
        };
        positioned_sound(
            f,
            id,
            s(&row["sounds"][index], "/resource"),
            audio.position_ms,
            state.serial,
        );
        f.sounds.last_mut().unwrap().preserve_cursor = true;
    }
}
fn transform_frames(cue: &NativeCue) -> u32 {
    n(record(cue), "/resources/0/frameCount").max(1) as u32
}
fn appearance_frames(cue: &NativeCue) -> u32 {
    transform_frames(cue) + n(record(cue), "/resources/2/frameCount").max(1) as u32
}
pub(super) fn redraws_map(cue: &NativeCue) -> bool {
    cue.kind == "spirit-appear" && cue.frame < appearance_frames(cue)
}
pub(super) fn valid(cue: &NativeCue) -> bool {
    let i = n(&cue.data, "/index");
    if i < 0 {
        return false;
    }
    match cue.kind.as_str() {
        "level-change" => (0..=1).contains(&i) && super::events::valid_submission(cue, 25, 26),
        "spirit-appear" => {
            (i as usize) < a(data(), "/attach").len() && cue.frame < appearance_frames(cue) + 1
        }
        "spirit-die-help" => {
            (i as usize) < a(data(), "/attach").len()
                && n(record(cue), "/spirit") == 0
                && super::events::valid_submission(cue, 11, 12)
        }
        "spirit-leave" => {
            (i as usize) < a(data(), "/leave").len()
                && (cue.frame as usize) <= a(record(cue), "/frames").len()
                && n(&cue.data, "/voiceMs") > 0
        }
        _ => false,
    }
}
#[cfg(test)]
pub(super) fn update(_c: &SceneContent<'_>, cue: &mut NativeCue, dt: u32) -> bool {
    update_with_audio(_c, cue, dt, None)
}
pub(super) fn update_with_audio(
    _c: &SceneContent<'_>,
    cue: &mut NativeCue,
    dt: u32,
    voice_finished: Option<bool>,
) -> bool {
    if !valid(cue) {
        return false;
    }
    super::events::prepare_submission(cue);
    let first = !b(&cue.data, "/clockStarted");
    cue.data["clockStarted"] = json!(true);
    let voice_wait = cue.kind == "spirit-leave" && cue.frame == 0;
    if voice_wait && voice_finished == Some(false) {
        // 0042014D waits on the buffer's PLAYING bit, including while its
        // device is suspended or its sink has not been created yet.
        return false;
    }
    if first && !(voice_wait && voice_finished == Some(true)) {
        return false;
    }
    let delay = match cue.kind.as_str() {
        "level-change" => {
            if cue.frame == 9 {
                0
            } else if cue.frame == 24 {
                1000
            } else if cue.frame == 25 {
                5001
            } else {
                10
            }
        }
        "spirit-appear" => {
            if cue.frame < transform_frames(cue) {
                10
            } else if cue.frame < appearance_frames(cue) {
                50
            } else {
                1000
            }
        }
        "spirit-die-help" => {
            if cue.frame == 0 {
                0
            } else if cue.frame == 11 {
                100
            } else {
                10
            }
        }
        "spirit-leave" => {
            if cue.frame == 0 {
                if voice_finished == Some(true) {
                    0
                } else {
                    n(&cue.data, "/voiceMs").max(1) as u64
                }
            } else {
                10
            }
        }
        _ => return false,
    };
    let elapsed = cue.data["stepMs"]
        .as_u64()
        .unwrap_or(0)
        .saturating_add(u64::from(dt));
    if elapsed >= delay {
        cue.frame += 1;
        cue.data["stepMs"] = json!(0);
    } else {
        cue.data["stepMs"] = json!(elapsed);
    }
    if cue.kind == "spirit-leave" && cue.frame > 0 {
        let elapsed = n(&cue.data, "/actorMs").max(0) as u64 + u64::from(dt);
        if elapsed > 100 {
            cue.data["actorFrame"] = json!(n(&cue.data, "/actorFrame") + 1);
            cue.data["actorMs"] = json!(0);
        } else {
            cue.data["actorMs"] = json!(elapsed);
        }
    }
    !valid(cue)
}
fn map_frame(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    ui: &PresentationState,
    snapshot: &Value,
    hide_attached: bool,
) {
    let mut frozen = ui.clone();
    frozen.camera = (0, 0);
    frozen.profile["_cameraManual"] = json!(false);
    map::compose(f, c, snapshot, &frozen);
    f.controls.clear();
    f.tick = None;
    if hide_attached && let Some(id) = snapshot["spirits"]["active"].as_u64() {
        f.sprites.retain(|sp| sp.id != format!("spirit-{id}"));
    }
}
fn positioned_sound(f: &mut SceneFrame, id: &str, path: &str, elapsed: u64, serial: u64) {
    sound(f, id, path, false, serial);
    if let Some(s) = f.sounds.last_mut() {
        s.position_ms = Some(elapsed);
    }
}
fn draw_layer(f: &mut SceneFrame, id: &str, layer: &Value, frame: u32, z: i32) {
    if let Some(index) = image(f, id, layer, z) {
        f.sprites[index].frame = frame;
        f.sprites[index].transparent = Transparency::Index(1);
    }
}
fn level_panel(f: &mut SceneFrame, ui: &PresentationState, cue: &NativeCue) {
    let r = record(cue);
    let snapshot = &cue.data["snapshot"];
    let mode = n(&cue.data, "/index");
    let panel = &r["resources"][0];
    let frame = super::events::submission_frame(cue);
    let opening = frame < 9;
    let top = if opening { (8 - frame) as i32 * 28 } else { 0 };
    let height = if opening { frame * 56 } else { 450 };
    if height > 0 {
        let i = sprite(f, "level-panel", s(panel, "/resource"), 155, 15 + top, 200);
        f.sprites[i].source = Some(Rect::new(0, top, 330, height));
        f.sprites[i].width = Some(330);
        f.sprites[i].height = Some(height);
        let exp = n(snapshot, "/stats/experience");
        let level = n(snapshot, "/life/lifeLevel");
        let hp = n(snapshot, "/stats/maxHp");
        let values = if mode == 0 {
            [exp, level, 200 - exp % 200, hp]
        } else {
            [level + 1, level, exp, hp]
        };
        for (i, row) in a(r, "/numbers").iter().enumerate() {
            text(
                f,
                &format!("level-number-{i}"),
                values[i].to_string(),
                Rect::new(155 + n(row, "/x"), 15 + n(row, "/y"), 120, 16),
                [255; 4],
            );
            let t = f.texts.last_mut().unwrap();
            t.font = TextFont::Original;
            t.palette = Some(s(panel, "/resource").into());
            t.palette_index = Some(255);
            t.z = 201;
            t.clip = Some(Rect::new(155, 15 + top, 330, height));
        }
    }
    if frame >= 10 {
        draw_layer(
            f,
            "level-effect",
            &r["resources"][1],
            (frame - 10).min(13),
            202,
        );
    }
    if !cue.audio.as_ref().is_some_and(|audio| audio.finished) {
        positioned_sound(
            f,
            "level-change",
            s(r, "/sounds/0/resource"),
            if ui.runtime.device_audio {
                cue.audio
                    .as_ref()
                    .map_or(cue.elapsed_ms, |audio| audio.position_ms)
            } else {
                cue.elapsed_ms
            },
            cue.serial,
        );
        f.sounds.last_mut().unwrap().preserve_cursor = true;
    }
    if frame == 25 {
        control(
            f,
            "level-continue",
            "继续",
            Rect::new(0, 0, 640, 480),
            Action::Ui(UiAction::AdvancePresentation),
            &["Enter", "Space", "Escape"],
        );
    }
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
    let r = record(cue);
    let snapshot = &cue.data["snapshot"];
    map_frame(
        f,
        c,
        ui,
        snapshot,
        matches!(cue.kind.as_str(), "spirit-appear" | "spirit-leave")
            && (cue.kind != "spirit-leave" || cue.frame > 0),
    );
    match cue.kind.as_str() {
        "level-change" => level_panel(f, ui, cue),
        "spirit-appear" => {
            draw_layer(
                f,
                "spirit-transform",
                &r["resources"][0],
                cue.frame.min(transform_frames(cue) - 1),
                150,
            );
            if cue.frame >= transform_frames(cue) {
                draw_layer(
                    f,
                    "spirit-name",
                    &r["resources"][2],
                    (cue.frame - transform_frames(cue))
                        .min(n(r, "/resources/2/frameCount").max(1) as u32 - 1),
                    151,
                );
            }
            spirit_sounds(
                f,
                ui,
                SpiritAudioOwner {
                    index: n(&cue.data, "/index") as usize,
                    serial: snapshot["revision"].as_u64().unwrap_or(0),
                    description: false,
                    legacy_appearance_ms: cue.elapsed_ms,
                    clock_started: cue.started,
                },
            );
        }
        "spirit-die-help" => {
            let frame = super::events::submission_frame(cue);
            if frame > 0 {
                draw_layer(
                    f,
                    "spirit-die-help",
                    &r["resources"][4],
                    (frame - 1).min(9),
                    150,
                );
            }
            spirit_sounds(
                f,
                ui,
                SpiritAudioOwner {
                    index: n(&cue.data, "/index") as usize,
                    serial: cue.data["audioSerial"].as_u64().unwrap_or(0),
                    description: true,
                    legacy_appearance_ms: 0,
                    clock_started: cue.started,
                },
            );
        }
        "spirit-leave" => {
            if cue.frame == 0 {
                if !(ui.runtime.device_audio
                    && cue.audio.as_ref().is_some_and(|audio| audio.finished))
                {
                    positioned_sound(
                        f,
                        "spirit-departure",
                        s(r, "/sounds/0/resource"),
                        if ui.runtime.device_audio {
                            cue.audio
                                .as_ref()
                                .map_or(cue.elapsed_ms, |audio| audio.position_ms)
                        } else {
                            cue.elapsed_ms
                        },
                        cue.serial,
                    );
                    f.sounds.last_mut().unwrap().preserve_cursor = true;
                }
            } else {
                let row = &r["frames"][(cue.frame - 1) as usize]["layers"][0];
                let count = n(row, "/frameCount").max(1) as u32;
                draw_layer(
                    f,
                    "spirit-departing",
                    row,
                    n(&cue.data, "/actorFrame").max(0) as u32 % count,
                    110,
                );
                f.sprites.last_mut().unwrap().transparent = Transparency::FirstFramePixel;
                f.sprites.last_mut().unwrap().clip = Some(Rect::new(0, 0, 640, 480));
            }
        }
        _ => return false,
    }
    if cue.kind != "level-change" || super::events::submission_frame(cue) < 25 {
        f.requests.push(SceneRequest::CursorHidden(true));
    }
    true
}
/// The description remains a domain decision, so closing it resumes the exact
/// pending encounter instead of consuming a presentation-only acknowledgement.
pub(super) fn spirit_panel(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &PresentationState,
) -> bool {
    let Some(spirit) = snapshot["pending"]["spirit"].as_i64() else {
        return false;
    };
    let Some(index) = attachment(snapshot, spirit as i32) else {
        return false;
    };
    let r = &data()["attach"][index];
    map_frame(f, c, ui, snapshot, true);
    let i = sprite(
        f,
        "spirit-description",
        s(r, "/resources/3/resource"),
        133,
        66,
        150,
    );
    f.sprites[i].transparent = Transparency::Index(1);
    // 0041EF7B constructs this temporary BMP under the map's shared palette.
    // GDI turns its 651 black source-221 pixels into index 0; leaving 221
    // unchanged would borrow the current portrait's final color. Other
    // aliases stay visually equivalent until this blocking panel is freed.
    // All ready/cycling contexts are pinned in original-map-overlay-gdi.json.
    if matches!(
        f.sprites[i].resource_id.as_str(),
        "cd/data/spirit/sen-03.bmp" | "cd/data/spirit/sen-04.bmp" | "cd/data/spirit/sen-05.bmp"
    ) {
        f.sprites[i].index_map.push([221, 0]);
    }
    let i = sprite(
        f,
        "spirit-description-actor",
        s(r, "/resources/1/resource"),
        388,
        272,
        151,
    );
    f.sprites[i].transparent = Transparency::Index(1);
    f.sprites[i].playback = Some(Playback {
        interval_ms: 100,
        max_advances: 1,
        ..Default::default()
    });
    // Both original objects survive the appearance/description boundary. Their
    // independent completed flags also survive a restore during this panel.
    spirit_sounds(
        f,
        ui,
        SpiritAudioOwner {
            index,
            serial: snapshot["revision"].as_u64().unwrap_or(0),
            description: true,
            legacy_appearance_ms: 0,
            clock_started: true,
        },
    );
    control(
        f,
        "spirit-continue",
        "继续",
        Rect::new(0, 0, 640, 480),
        Action::Game(json!({"type":"chooseOption","index":0})),
        &["Enter", "Space", "Escape"],
    );
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    fn with_content(run: impl FnOnce(&SceneContent<'_>, Value)) {
        let rules: Value =
            serde_json::from_str(include_str!("../../../../assets/catalog/rules.json")).unwrap();
        let maps: Value =
            serde_json::from_str(include_str!("../../../../assets/catalog/maps.json")).unwrap();
        let manifest: Value =
            serde_json::from_str(include_str!("../../../../assets/manifest.json")).unwrap();
        let snapshot = json!({"mapId":"study","tileId":0,"mapFacing":0,"player":{"sex":"male"},"life":{"stage":3,"profession":-1,"lifeLevel":3},"stats":{"experience":450,"maxHp":136},"spirits":{"active":0,"positions":[]}});
        run(
            &SceneContent {
                manifest: &manifest,
                maps: &maps,
                rules: &rules,
            },
            snapshot,
        )
    }
    #[test]
    fn level_panel_uses_original_numbers_crop_and_unskippable_intro() {
        with_content(|c, snapshot| {
            let mut cue=cues(c,&snapshot,&snapshot,&json!({"type":"experienceLevelChanged","beforeLevel":1,"afterLevel":3,"context":snapshot})).pop().unwrap();
            let ui = PresentationState::default();
            let mut f = SceneFrame::default();
            cue.frame = 9;
            assert!(compose(&mut f, c, &ui, &cue));
            assert_eq!(
                f.texts
                    .iter()
                    .filter(|t| t.id.starts_with("level-number"))
                    .map(|t| t.text.as_str())
                    .collect::<Vec<_>>(),
                ["450", "3", "150", "136"]
            );
            assert!(f.controls.is_empty());
            cue.frame = 25;
            let mut f = SceneFrame::default();
            compose(&mut f, c, &ui, &cue);
            assert_eq!(f.controls[0].id, "level-continue");
            cue.frame = 0;
            assert!(!update(c, &mut cue, 10000));
            assert_eq!(cue.frame, 0);
            assert!(!update(c, &mut cue, 10000));
            assert_eq!(cue.frame, 1);
        });
    }
    #[test]
    fn spirit_resources_and_trajectories_match_executed_original_in_every_case() {
        with_content(|c, snapshot| {
            for (i, row) in a(data(), "/attach").iter().enumerate() {
                let mut cue = cue("spirit-appear", snapshot.clone(), i);
                let ui = PresentationState::default();
                for frame in 0..appearance_frames(&cue) {
                    cue.frame = frame;
                    let mut f = SceneFrame::default();
                    assert!(compose(&mut f, c, &ui, &cue));
                    let expected = &row["frames"][frame as usize]["layers"];
                    for (layer, actual) in expected.as_array().unwrap().iter().zip(
                        f.sprites
                            .iter()
                            .filter(|sp| sp.id == "spirit-transform" || sp.id == "spirit-name"),
                    ) {
                        assert_eq!(actual.resource_id, s(layer, "/resource"));
                        assert_eq!(
                            (actual.x, actual.y, actual.frame),
                            (n(layer, "/x"), n(layer, "/y"), n(layer, "/frame") as u32)
                        );
                    }
                }
            }
            for (i, row) in a(data(), "/leave").iter().enumerate() {
                let mut cue = cue("spirit-leave", snapshot.clone(), i);
                cue.data["voiceMs"] = json!(1000);
                let ui = PresentationState::default();
                for (frame, original) in a(row, "/frames").iter().enumerate() {
                    cue.frame = frame as u32 + 1;
                    let mut f = SceneFrame::default();
                    assert!(compose(&mut f, c, &ui, &cue));
                    let sp = f
                        .sprites
                        .iter()
                        .find(|sp| sp.id == "spirit-departing")
                        .unwrap();
                    let expected = &original["layers"][0];
                    assert!(
                        f.sprites
                            .iter()
                            .any(|hud| hud.id == "pm06a010" && hud.z < sp.z)
                    );
                    assert_eq!(
                        (sp.x, sp.y, sp.resource_id.as_str()),
                        (
                            n(expected, "/x"),
                            n(expected, "/y"),
                            s(expected, "/resource")
                        )
                    );
                }
            }
        });
    }
    #[test]
    fn all_travel_maps_select_their_original_spirit_model() {
        with_content(|c, mut snapshot| {
            snapshot["life"]["traveling"] = json!(true);
            snapshot["life"]["stage"] = json!(2);
            for (map, age) in [("desert", 8), ("play", 5), ("business", 7), ("acient", 6)] {
                snapshot["mapId"] = json!(map);
                let cue = cues(
                    c,
                    &snapshot,
                    &snapshot,
                    &json!({"type":"spiritAttached","spiritId":0,"afterContext":snapshot}),
                )
                .pop()
                .unwrap();
                assert_eq!(
                    s(record(&cue), "/resources/0/resource"),
                    format!("cd/data/spirit/{age}xr_tran.flc")
                );
            }
        });
    }
    #[test]
    fn spirit_voice_waits_use_pcm_duration_and_appearance_survives_description_handoff() {
        with_content(|c, mut snapshot| {
            snapshot["revision"] = json!(42);
            let mut leaving = cues(
                c,
                &snapshot,
                &snapshot,
                &json!({"type":"spiritDeparted","spiritId":0,"context":snapshot}),
            )
            .pop()
            .unwrap();
            assert_eq!(n(&leaving.data, "/voiceMs"), 2719);
            assert!(!update(c, &mut leaving, 0));
            assert!(!update(c, &mut leaving, 2718));
            assert_eq!(leaving.frame, 0);
            assert!(!update(c, &mut leaving, 1));
            assert_eq!(leaving.frame, 1);
            let mut appearing = cues(
                c,
                &snapshot,
                &snapshot,
                &json!({"type":"spiritAttached","spiritId":0,"afterContext":snapshot}),
            )
            .pop()
            .unwrap();
            appearing.frame = appearance_frames(&appearing);
            appearing.elapsed_ms = 1360;
            let ui = PresentationState::default();
            let mut before = SceneFrame::default();
            compose(&mut before, c, &ui, &appearing);
            snapshot["pending"] = json!({"spirit":0});
            let mut after = SceneFrame::default();
            assert!(spirit_panel(&mut after, c, &snapshot, &ui));
            let a = before
                .sounds
                .iter()
                .find(|s| s.id == "spirit-appearance")
                .unwrap();
            let b = after
                .sounds
                .iter()
                .find(|s| s.id == "spirit-appearance")
                .unwrap();
            assert_eq!(
                (&a.resource_id, a.restart_serial),
                (&b.resource_id, b.restart_serial)
            );
            assert_eq!(a.position_ms, Some(1360));
            assert_eq!(
                b.position_ms,
                Some(0),
                "legacy description has no saved decoder cursor"
            );
            assert!(a.preserve_cursor && b.preserve_cursor);
            let mut next = snapshot.clone();
            next["revision"] = json!(43);
            next["pending"] = Value::Null;
            let cue = cues(
                c,
                &snapshot,
                &next,
                &json!({"type":"spiritEncounterFinished","spiritId":0,"context":next}),
            )
            .pop()
            .unwrap();
            let mut ending = SceneFrame::default();
            assert!(compose(&mut ending, c, &ui, &cue));
            for id in ["spirit-appearance", "spirit-description"] {
                assert_eq!(
                    ending
                        .sounds
                        .iter()
                        .find(|s| s.id == id)
                        .unwrap()
                        .restart_serial,
                    42
                );
            }
        });
    }
}
