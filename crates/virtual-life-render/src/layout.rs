//! Project native art and generated HD primitives together. All rectangles
//! below are atlas cuts in the original artwork; sizing lives in viewport.
use super::*;
use viewport::{Area, Page, SCREEN, View, intersection};

fn place(out: &mut Vec<Layer>, d: &Layer, a: Area, crop: bool) {
    let clip = if crop {
        intersection(d.clip, a.src)
    } else {
        d.clip
    };
    if clip[2] <= 0 || clip[3] <= 0 {
        return;
    }
    let mut item = d.clone();
    item.destination = a.project(d.destination);
    item.clip = a.project(clip);
    if item.role == Role::Decal {
        let [x, y, w, h] = item.diamond;
        item.diamond = a.project([x, y, w, h]);
    }
    out.push(item);
}
fn cover(src: Box2, dst: Box2) -> Area {
    let [x, y, w, h] = dst;
    let dw = w.max((h * src[2] + src[3] - 1) / src[3]);
    let dh = h.max((w * src[3] + src[2] - 1) / src[2]);
    Area {
        src,
        dst: [x + (w - dw) / 2, y + (h - dh) / 2, dw, dh],
    }
}
fn panel(out: &mut Vec<Layer>, b: Box2, style: GraphicsStyle) {
    let [x, y, w, h] = b;
    let (edge, body) = match style {
        GraphicsStyle::Original => ([241, 183, 87, 255], [69, 32, 20, 251]),
        GraphicsStyle::Hd => ([246, 198, 117, 255], [22, 45, 65, 248]),
        GraphicsStyle::Diorama => ([236, 174, 102, 255], [46, 42, 72, 248]),
    };
    out.push(Layer::fill([x + 2, y + 3, w, h], [9, 11, 24, 96]));
    if style == GraphicsStyle::Diorama {
        out.push(Layer {
            role: Role::Panel,
            ..Layer::fill(b, [31, 54, 91, 255])
        });
        return;
    }
    out.push(Layer::fill(b, edge));
    out.push(Layer::fill([x + 1, y + 1, w - 2, h - 2], body));
}
fn frame(out: &mut Vec<Layer>, a: Area, style: GraphicsStyle, pad: i32) {
    let [x, y, w, h] = a.dst;
    panel(out, [x - pad, y - pad, w + 2 * pad, h + 2 * pad], style);
}
fn name(d: &Layer) -> &str {
    if d.group.is_empty() {
        &d.name
    } else {
        &d.group
    }
}

pub(super) fn arrange(f: &RenderFrame, layers: Vec<Layer>, selected: GraphicsStyle) -> Vec<Layer> {
    let v = &f.camera.view;
    let [x, y, w, h] = v.safe;
    let [width, height] = v.size;
    let full = [0, 0, width, height];
    let style = if selected == GraphicsStyle::Hd && f.style != GraphicsStyle::Original
        || selected == GraphicsStyle::Diorama && f.style == selected
    {
        selected
    } else {
        GraphicsStyle::Original
    };
    let mut out = Vec::with_capacity(layers.len() + 20);
    let mut backdrop = Layer {
        role: Role::Surround,
        color: match style {
            GraphicsStyle::Original => [75, 46, 32, 255],
            GraphicsStyle::Hd => [24, 57, 78, 255],
            GraphicsStyle::Diorama => [50, 43, 77, 255],
        },
        ..Layer::fill(full, [255; 4])
    };
    if let Some(image) = layers.iter().find(|d| {
        d.image.is_some()
            && d.destination[2] >= 480
            && d.destination[3] >= 300
            && d.key.is_none()
            && d.role != Role::Terrain
    }) {
        backdrop.image = image.image.clone();
        backdrop.palette = image.palette.clone();
        backdrop.mapping = image.mapping.clone();
        backdrop.source = image.source;
    }
    out.push(backdrop);
    let parts = &v.parts;
    let mut hud = false;
    let mut menu = false;
    let mut story = false;
    let mut arena = false;
    for d in &layers {
        let id = name(d);
        let [l, t, dw, dh] = d.destination;
        if id.ends_with("-cursor")
            && let Some([px, py]) = v.pointer
        {
            let mut cursor = d.clone();
            cursor.destination = [px, py, dw, dh];
            cursor.clip = cursor.destination;
            out.push(cursor);
            continue;
        }
        if matches!(
            id,
            "notice"
                | "name-dialog"
                | "title"
                | "draft"
                | "error"
                | "retry-label"
                | "error-panel"
                | "error-text"
        ) || id.starts_with("name-dialog-")
        {
            place(&mut out, d, v.base, false);
            continue;
        }
        let background =
            matches!(d.role, Role::Backdrop | Role::World | Role::Art) && dw >= 600 && dh >= 440;
        match v.page {
            Page::Menu => {
                if background {
                    // Extend the clear side edges, never the baked controls.
                    let mut scenery = d.clone();
                    scenery.role = Role::MenuArt;
                    scenery.frame = i32::from(v.portrait()) as u32;
                    scenery.destination = v.safe;
                    scenery.clip = full;
                    out.push(scenery);
                    if v.portrait() && style == GraphicsStyle::Original {
                        let title = Area::fit(
                            [463, 20, 149, 110],
                            [
                                x + w / 2 - 101,
                                y + 7,
                                202,
                                (parts[0].dst[1] - y - 44).max(1),
                            ],
                        );
                        frame(&mut out, title, style, 3);
                        place(&mut out, d, title, true);
                    }
                } else if id == "menu-background" {
                    if t < 120 && t + dh < 126 {
                        let a = Area::fit(
                            [170, 20, 300, 95],
                            [x, y + 5, w, (parts[0].dst[1] - y - 33).max(1)],
                        );
                        place(&mut out, d, a, false);
                    }
                } else if id.starts_with("menu-") {
                    if !menu {
                        let [ax, ay, aw, _] = parts[0].dst;
                        let bottom = parts[3].dst[1] + parts[3].dst[3];
                        let top = ay - 20;
                        panel(&mut out, [ax - 9, top, aw + 18, bottom - top + 20], style);
                        menu = true;
                    }
                    let i = id
                        .strip_prefix("menu-")
                        .and_then(|n| n.parse::<usize>().ok())
                        .unwrap_or(0);
                    place(&mut out, d, parts[i.min(3)], false);
                } else {
                    place(&mut out, d, v.base, false);
                }
            }
            Page::Profile => {
                if id == "profile-background" && (background || d.role == Role::Fill) {
                    for a in &parts[..3] {
                        frame(&mut out, *a, style, 2);
                        place(&mut out, d, *a, true);
                    }
                } else if id.starts_with("profile-") || id == "profile-background" {
                    let a = if id.starts_with("profile-confirm") || id.starts_with("profile-cancel")
                    {
                        parts[3]
                    } else if id.starts_with("profile-actor") || l < 250 {
                        parts[0]
                    } else if t < 241 {
                        parts[1]
                    } else {
                        parts[2]
                    };
                    place(&mut out, d, a, false);
                } else {
                    place(&mut out, d, v.base, false);
                }
            }
            Page::Inventory | Page::Status | Page::Saves | Page::Counter => {
                if dw >= 635 && dh >= 460 && (id.contains("background") || d.key.is_none()) {
                    for a in parts {
                        frame(&mut out, *a, style, 1);
                        place(&mut out, d, *a, true);
                    }
                } else if id.contains("confirm") || id.starts_with("notice") {
                    place(&mut out, d, v.base, false);
                } else {
                    let center = [(l + dw / 2) as f32, (t + dh / 2) as f32];
                    let a = if v.page == Page::Counter {
                        if t >= 350 && (100..530).contains(&l) {
                            *parts.last().unwrap()
                        } else if center[1] < 43. {
                            v.region(d.destination)
                        } else {
                            parts[0]
                        }
                    } else if v.page == Page::Saves && id.starts_with("save-slot-") {
                        parts[0]
                    } else if v.page == Page::Inventory && id.starts_with("inventory-hp") {
                        parts[2]
                    } else {
                        v.region(d.destination)
                    };
                    place(&mut out, d, a, false);
                }
            }
            Page::Options => {
                if background {
                    place(&mut out, d, v.base, true);
                } else if id.ends_with("-back") {
                    place(&mut out, d, parts[0], false);
                } else {
                    place(&mut out, d, v.base, false);
                }
            }
            Page::Map => {
                let world = v.world.unwrap();
                let tall = v.portrait();
                if View::world_layer(&d.role, id)
                    || id.starts_with("map-") && matches!(d.role, Role::Art | Role::World)
                {
                    place(&mut out, d, world, true);
                    continue;
                }
                if matches!(
                    id,
                    "pm06a011" | "pm06a013" | "pm06a012" | "pm06a010" | "hud-faceback"
                ) && !hud
                {
                    let [_, fy, fw, fh] = world.dst;
                    panel(&mut out, [x, y, w, fy - y], style);
                    if tall {
                        panel(&mut out, [x, fy + fh, w, y + h - fy - fh], style);
                    } else {
                        panel(&mut out, [x + fw, fy, w - fw, fh], style);
                    }
                    hud = true;
                }
                match id {
                    "pm06a011" | "pm06a013" => {}
                    "pm06a012" if tall => {}
                    "pm06a010" | "hp-frame" | "hp-bar" | "money" | "intelligence" | "morality"
                    | "charm" | "stamina" => {
                        for a in &parts[..if tall { 2 } else { 1 }] {
                            place(&mut out, d, *a, true);
                        }
                    }
                    "portrait" | "hud-faceback" if tall => place(&mut out, d, parts[2], true),
                    "name" | "hud-title" | "hud-title-shadow" | "hud-mastery-star" if tall => {
                        place(&mut out, d, parts[3], true)
                    }
                    "age" if tall => place(&mut out, d, parts[4], true),
                    "hud-help" if tall => place(&mut out, d, parts[5], false),
                    "dice-cannon" if tall => place(&mut out, d, parts[10], false),
                    "hud-mission" => place(&mut out, d, parts[parts.len() - 2], false),
                    "hud-0" | "hud-1" | "hud-2" | "hud-3" if tall => {
                        let slot = (id.as_bytes()[4] - b'0') as usize;
                        place(&mut out, d, parts[6 + slot], false);
                    }
                    "hud-tooltip" | "hud-tooltip-text" if tall => {}
                    "pm06a012" | "portrait" | "name" | "age" | "dice-cannon" => {
                        place(&mut out, d, parts[1], false)
                    }
                    _ if id.starts_with("hud-") => place(&mut out, d, parts[1], false),
                    _ if id.starts_with("dice-")
                        && id.as_bytes().get(5).is_some_and(u8::is_ascii_digit) =>
                    {
                        place(&mut out, d, *parts.last().unwrap(), false)
                    }
                    _ => place(&mut out, d, v.base, false),
                }
            }
            Page::Overview => {
                if id == "overview-back" {
                    frame(&mut out, parts[0], style, 1);
                    place(&mut out, d, parts[0], false);
                } else if id == "overview-player" || id.starts_with("overview-spirit-") {
                    let src = d.destination;
                    let target = Area::fit(src, v.base.project(src));
                    place(&mut out, d, target, false);
                } else {
                    place(&mut out, d, v.base, true);
                }
            }
            Page::Battle => {
                if background {
                    place(&mut out, d, cover(SCREEN, full), false);
                } else {
                    let a = if id.contains("card") || t >= 350 {
                        parts[2]
                    } else if t + dh / 2 < 68 {
                        parts[0]
                    } else {
                        parts[1]
                    };
                    place(&mut out, d, a, false);
                }
            }
            Page::Arcade => {
                let modern = style != GraphicsStyle::Original;
                if modern && id == "fire-bottom" {
                    continue;
                }
                if background || (modern && d.role == Role::Backdrop && dw >= 600) {
                    // The score and title are painted onto the original backdrop.
                    let start = if modern && f.camera.scene == "fire" {
                        3
                    } else if modern {
                        2
                    } else {
                        1
                    };
                    for a in &parts[start..] {
                        place(&mut out, d, *a, true);
                    }
                } else {
                    if !arena {
                        frame(&mut out, parts[0], style, 3);
                        arena = true;
                    }
                    let a = if t >= 414
                        && (id.ends_with("score") || l >= 410 || parts[2].src[0] == 202)
                    {
                        parts[2]
                    } else if l < 92 && dw <= 105 {
                        parts[1]
                    } else if t < 45 && l > 480 {
                        parts[3]
                    } else {
                        parts[0]
                    };
                    // The old lower strip hid the entering silhouette below the stage.
                    place(&mut out, d, a, modern && id == "fire-actor");
                }
            }
            Page::Story => {
                if !story {
                    for a in &parts[..2] {
                        frame(&mut out, *a, style, 4);
                    }
                    story = true;
                }
                if id == "event-frame" || id.starts_with("pattern-") || id == "event-pattern" {
                    continue;
                }
                let a = match id {
                    "leftPortraitResource" => parts[2],
                    "rightPortraitResource" => parts[3],
                    "event-text" => Area::fit(
                        [181, 278, 278, 24],
                        [parts[1].dst[0], parts[1].dst[1] - 30, parts[1].dst[2], 28],
                    ),
                    _ if id.starts_with("event-text-")
                        || id.starts_with("choice-")
                        || matches!(
                            id,
                            "event-speaker" | "event-selector" | "event-next" | "event-talk"
                        ) =>
                    {
                        parts[1]
                    }
                    _ => parts[0],
                };
                place(&mut out, d, a, true);
            }
            Page::Summary if v.portrait() => {
                if background || (style == GraphicsStyle::Hd && d.role == Role::Summary) {
                    place(&mut out, d, parts[0], true);
                    frame(&mut out, parts[1], style, 2);
                } else if l >= 380 {
                    place(&mut out, d, parts[0], false);
                } else {
                    place(
                        &mut out,
                        d,
                        Area::fit([86, 10, 290, 445], parts[1].dst),
                        false,
                    );
                }
            }
            Page::Summary
                if style == GraphicsStyle::Hd
                    && !background
                    && d.role != Role::Summary
                    && l < 380
                    && dw < 600 =>
            {
                // The scrolling copy originally occupied x=100..356. Keep its
                // line spacing, timing and clip together inside the left pane.
                let mut column = v.base;
                column.src[0] += 81;
                place(&mut out, d, column, false);
            }
            _ => place(&mut out, d, v.base, false),
        }
    }
    out
}
