use super::*;

pub(super) fn slot_palette(frame: &SceneFrame) -> Option<BitmapPalette> {
    Some(BitmapPalette {
        base: frame.palette.clone()?,
        sections: frame.palette_sections.clone(),
        overrides: frame.palette_overrides.clone(),
        effect: None,
    })
}

pub(crate) fn prepare_spirit_slot_palette(
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &mut PresentationState,
) {
    if s(snapshot, "/pending/game") != "spiritSlots" {
        ui.runtime.spirit_slot_palette = None;
    } else if ui.screen == Screen::Game
        && !super::super::events::blocking(ui)
        && ui.runtime.spirit_slot_palette.is_none()
        && let Some(map) = super::super::native_terrain::map(c, snapshot)
    {
        // 0041F7E4 constructs the board before 0041F9E5 redraws the map.
        // Later palette cycles recolor those same indexed surfaces.
        let mut frame = SceneFrame::default();
        super::super::native_terrain::palette(
            &mut frame,
            c,
            snapshot,
            super::super::native_terrain::Phase::Ready,
        );
        frame
            .palette_overrides
            .extend(super::super::map::cycle_overrides(
                map,
                &ui.runtime.map.cycles,
            ));
        ui.runtime.spirit_slot_palette = slot_palette(&frame);
    }
}

pub(super) fn slots(f: &mut SceneFrame, c: &SceneContent<'_>, st: &Value) {
    f.camera = CameraState::new("spiritSlots");
    let spirit = n(st, "/spirit");
    let name = if spirit == 2 {
        if b(st, "/positiveMoney") { "l1" } else { "l2" }
    } else if spirit == 3 {
        "l4"
    } else {
        "l3"
    };
    sprite(
        f,
        "spirit-panel",
        c.resolve(&format!("spirit/{name}.bmp")),
        191,
        141,
        200,
    );
    if spirit != 2 {
        let i = sprite(
            f,
            "spirit-attribute",
            c.resolve("spirit/l6.bmp"),
            216,
            186,
            201,
        );
        f.sprites[i].source = Some(Rect::new(0, n(st, "/attribute/value") * 21, 49, 21));
    }
    for index in if spirit == 2 { 0 } else { 1 }..4 {
        let i = sprite(
            f,
            &format!("spirit-digit-{index}"),
            c.resolve("spirit/l5.bmp"),
            303 + index * 32,
            185,
            201,
        );
        f.sprites[i].source = Some(Rect::new(
            0,
            n(st, &format!("/digits/{index}/value")) * 21,
            11,
            21,
        ));
    }
    if s(st, "/phase") == "spinning" {
        action(
            f,
            "spirit-stop",
            "停止神灵转盘",
            Rect::new(0, 0, 640, 480),
            "stop",
            None,
            &["Enter", "Space", "Escape"],
        );
    }
}
