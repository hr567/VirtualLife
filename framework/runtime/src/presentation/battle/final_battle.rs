use super::*;

pub(super) fn final_resource(rules: &Value, address: u32) -> &Value {
    &rules["resourcesByAddress"][format!("0x{address:08x}")]
}
pub(super) fn final_image(rules: &Value, address: u32, x: i32, y: i32) -> Value {
    let mut meta = final_resource(rules, address).clone();
    if meta.is_object() {
        meta["x"] = json!(x);
        meta["y"] = json!(y);
        meta["transparent"] = json!(1);
    }
    meta
}

pub(in crate::presentation) fn final_bitmap_index_map(
    resource: &str,
) -> Option<&'static [[u8; 2]]> {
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
                "../../../../data/catalog/native-final-battle-gdi.json"
            ))
            .expect("embedded final-battle bitmap GDI catalog")
        })
        .index_maps
        .get(resource)
        .map(Vec::as_slice)
}

pub(in crate::presentation) fn apply_final_bitmap_palette(sprite: &mut SceneSprite) {
    if let Some(mapping) = final_bitmap_index_map(&sprite.resource_id) {
        sprite.index_map = mapping.to_vec();
    }
}

pub(super) fn final_animation(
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
pub(in crate::presentation) fn final_layer_color_key(resource: &str) -> u8 {
    // These indexed surfaces take their key from the first decoded frame.
    // The final-battle catalog's keyed FLCs start at 1, except XW02.
    if resource == "install/endfight/xw02.flc" {
        30
    } else {
        1
    }
}

pub(super) fn final_layer(f: &mut SceneFrame, id: &str, layer: &Value, rules: &Value, z: i32) {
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

pub(super) fn final_battle(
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
