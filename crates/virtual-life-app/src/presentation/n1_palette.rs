//! N1 keeps the indices of each constructed surface while later opcodes
//! change the primary palette. The two portraits are constructed left first.
use super::*;

const FRAME: &str = "install/bmp/frame.bmp";
const PORTRAITS: [(&str, &str, &str, u8, u8); 2] = [
    (
        "/leftId",
        "leftPortraitResource",
        "leftPortraitPaletteResource",
        202,
        221,
    ),
    (
        "/rightId",
        "rightPortraitResource",
        "rightPortraitPaletteResource",
        142,
        161,
    ),
];

impl N1Surfaces {
    fn empty() -> Self {
        Self {
            installed: BitmapPalette {
                base: FRAME.into(),
                sections: Vec::new(),
                overrides: Vec::new(),
                effect: None,
            },
            portraits: [None, None],
            background: None,
        }
    }

    fn install(&mut self, resource: String, low: u8, high: u8) {
        if resource.is_empty() {
            return;
        }
        let sections = &mut self.installed.sections;
        if let Some((current, _, _)) = sections.iter_mut().find(|(_, first, _)| *first == low) {
            *current = resource;
        } else {
            sections.push((resource, low, high));
        }
    }

    /// Old presentation saves record the visible resources. Seed the
    /// installed bands from that scene and track subsequent writes in order.
    pub(super) fn restored(c: &SceneContent<'_>, scene: &Value) -> Self {
        let mut state = Self::empty();
        state.install(c.resolve(s(scene, "/patternResource")), 2, 21);
        let background = c.resolve(s(scene, "/backgroundResource"));
        if !background.is_empty() {
            state.install(background, 22, 61);
            state.background = Some(state.installed.clone());
        }
        for (_, field, retained, low, high) in PORTRAITS {
            let resource = scene[field].as_str().or_else(|| scene[retained].as_str());
            state.install(c.resolve(resource.unwrap_or_default()), low, high);
        }
        for (i, (_, field, _, _, _)) in PORTRAITS.into_iter().enumerate() {
            if scene[field].is_string() {
                state.portraits[i] = Some(state.installed.clone());
            }
        }
        state
    }

    pub(super) fn bind(
        &self,
        sprite: &mut SceneSprite,
        at_construction: Option<&BitmapPalette>,
        effect: &Option<PaletteEffect>,
    ) {
        sprite.bitmap_palette = at_construction.cloned();
        sprite.palette = Some(self.installed.base.clone());
        sprite.palette_sections.clone_from(&self.installed.sections);
        sprite.palette_effect.clone_from(effect);
    }
}

pub(super) fn background_effect(mode: i32, frame: u32) -> Option<PaletteEffect> {
    matches!(mode, 4 | 7 | 8).then(|| PaletteEffect {
        grayscale: mode == 4,
        subtract: if mode == 7 {
            ((frame.min(40) + 1) * 6) as u8
        } else {
            0
        },
        ceiling: if mode == 8 {
            (frame.min(40) * 6) as u8
        } else {
            255
        },
    })
}

pub(super) struct N1PalettePlan {
    pub(super) surfaces: Option<N1Surfaces>,
    // The most recent background draw as the VM executes this batch of
    // blocking calls. A newly installed band has not been animated yet.
    background_frame: Option<u32>,
    background_mode: i32,
}

impl N1PalettePlan {
    pub(super) fn new(c: &SceneContent<'_>, previous: &Value, ui: &PresentationState) -> Self {
        let scene = &previous["scene"];
        let surfaces = ui.runtime.n1_surfaces.clone().or_else(|| {
            (super::native_event_dialogue(previous)
                || super::map::n1_choice_options(previous).is_some())
            .then(|| N1Surfaces::restored(c, scene))
        });
        Self {
            surfaces,
            background_frame: ui
                .runtime
                .background
                .started
                .then_some(ui.runtime.background.frame),
            background_mode: n(scene, "/backgroundMode"),
        }
    }

    pub(super) fn opcode(&mut self, c: &SceneContent<'_>, effect: &Value, next: &Value) {
        match s(effect, "/type") {
            "eventSceneEntered" => {
                self.surfaces = Some(N1Surfaces::empty());
                self.background_frame = None;
                self.background_mode = 0;
            }
            "eventSceneLeft" => self.surfaces = None,
            "pattern" => {
                self.surfaces.get_or_insert_with(N1Surfaces::empty).install(
                    c.resolve(s(effect, "/scene/patternResource")),
                    2,
                    21,
                );
            }
            "background" => {
                let surfaces = self.surfaces.get_or_insert_with(N1Surfaces::empty);
                surfaces.install(c.resolve(s(effect, "/scene/backgroundResource")), 22, 61);
                surfaces.background = Some(surfaces.installed.clone());
                self.background_mode = n(&effect["scene"], "/backgroundMode");
                self.background_frame = None;
            }
            "portraits" | "dialogue" => {
                let scene = effect
                    .get("scene")
                    .filter(|scene| scene.is_object())
                    .unwrap_or(&next["scene"]);
                let surfaces = self
                    .surfaces
                    .get_or_insert_with(|| N1Surfaces::restored(c, scene));
                for (i, (arg, field, _, low, high)) in PORTRAITS.into_iter().enumerate() {
                    if n(effect, arg) == 0 {
                        continue;
                    }
                    surfaces.install(
                        c.resolve(scene[field].as_str().unwrap_or_default()),
                        low,
                        high,
                    );
                    let mut palette = surfaces.installed.clone();
                    palette.effect = self
                        .background_frame
                        .and_then(|frame| background_effect(self.background_mode, frame));
                    surfaces.portraits[i] = Some(palette);
                }
            }
            _ => {}
        }
    }

    pub(super) fn record_cue(&mut self, cue: &mut NativeCue) {
        cue.n1_surfaces.clone_from(&self.surfaces);
        let frames = n(&cue.data, "/frames").max(1) as u32;
        self.background_frame = Some(
            self.background_frame
                .map_or(frames - 1, |frame| frame.saturating_add(frames)),
        );
    }
}
