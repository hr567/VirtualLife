use super::*;
pub struct Draw {
    pub key: String,
    pub placement: [f32; 4],
    pub yaw: f32,
    pub pose: usize,
    pub actor: bool,
    pub slot: Option<u8>,
    pub scissor: Option<Box2>,
}

pub fn actor(d: &Layer, f: &RenderFrame) -> Option<Draw> {
    let name = d.actor()?;
    let image = d.image.as_ref()?;
    let [x, y, w, h] = d.destination.map(|v| v as f32);
    let [sx, sy, sw, sh] = d.source;
    if sw < 1 || sh < 1 {
        return None;
    }
    let mut bounds = [sw, sh, 0, 0];
    let key = d.key?;
    let indices = image.indices.as_ref()?;
    // Screen-aligned sprites in the legacy battle files include a variable
    // transparent border. Anchor the rig to the feet inside that border.
    for row in 0..sh {
        let start = ((row + sy) * image.width as i32 + sx) as usize;
        let pixels = indices.get(start..start + sw as usize)?;
        let solid = |&i: &u8| d.mapping.as_ref().map_or(i, |m| m[i as usize]) != key;
        if let Some(first) = pixels.iter().position(solid) {
            bounds[0] = bounds[0].min(first as i32);
            bounds[1] = bounds[1].min(row);
            bounds[2] = bounds[2].max(pixels.iter().rposition(solid)? as i32 + 1);
            bounds[3] = row + 1;
        }
    }
    if bounds[3] <= bounds[1] {
        return None;
    }
    let [l, t, r, b] = bounds.map(|v| v as f32);
    let mut center = x + w * (l + r) * 0.5 / sw as f32;
    let mut base = y + h * b / sh as f32;
    let mut size = h * (b - t) / sh as f32 / 90.;
    let mut yaw = if d.asset.contains("/n222/character/") {
        -0.72
    } else {
        0.38
    };
    let mut pose = d.frame as usize % 24;
    if d.asset.contains("/charani/") {
        let file = d.asset.rsplit('/').next()?.strip_suffix(".flc")?.as_bytes();
        let angle = |ch: u8| match ch {
            b'a' => -0.8f32,
            b'b' => -2.34,
            b'c' => 2.34,
            _ => 0.8,
        };
        yaw = angle(*file.last()?);
        if file.get(3) == Some(&b't') {
            let start = angle(*file.get(4)?);
            let turn = (yaw - start).sin().atan2((yaw - start).cos());
            yaw = start + turn * (d.frame as f32 / 9.).min(1.);
            pose = 0;
        }
        center = x + w * 0.5;
        let child = name.ends_with("27");
        base = y + h * if child { 0.712 } else { 0.752 };
        size = h * if child { 0.00345 } else { 0.00476 };
    } else if d.name.starts_with("profile-actor-") {
        size *= 0.89;
        base -= h * 0.04;
        yaw = -0.38;
    } else if d.asset.contains("/n222/") {
        let attack = d.asset.contains("/character/") && !d.asset.ends_with("s.flc")
            || d.asset.ends_with("b.flc");
        if attack {
            pose = 24 + pose;
        }
    } else if name == "tinder" {
        yaw = -1.18;
        pose = ((sy / 102) * 5) as usize % 24;
        size = h / 95.;
    } else if name == "mallet" {
        yaw = if sy > 0 { 1.03 } else { 0. };
        size = w / 100.;
    } else if name == "comet" {
        yaw = if d.asset.ends_with("1.bmp") {
            -0.31
        } else if d.asset.ends_with("2.bmp") {
            0.31
        } else {
            0.
        };
    } else if name == "cub" {
        size = size.min(w / 82.);
        if !d.asset.ends_with("gau01.flc") {
            pose += 24;
        }
    } else if name == "fish" && d.name == "gas-target" {
        yaw = std::f32::consts::PI;
        size = w / 98.;
        base -= h * 0.12;
    } else if name.starts_with("mouse") {
        size = size.min(w / 114.);
    }
    Some(Draw {
        key: f.model_key(name),
        placement: [center, base, size, size],
        yaw,
        pose,
        actor: true,
        slot: None,
        scissor: None,
    })
}

pub fn scenery(f: &RenderFrame, art: &Art, layers: &[Layer]) -> Option<(usize, Draw, Box2)> {
    let cam = &f.camera;
    let v = &cam.view;
    let layout = art.layouts.get(&cam.scene)?;
    let hd = art.selected == GraphicsStyle::Hd;
    let mut name = if hd {
        layout.hd.as_ref()?.model.as_str()
    } else {
        layout.model.as_deref()?
    };
    let mut resident = None;
    if name == "reels"
        && v.page == viewport::Page::Map
        && let Some((i, l)) = layers
            .iter()
            .enumerate()
            .find(|(_, l)| l.role == Role::Terrain)
        && let Some((id, x, y)) = l.board_tile()
    {
        name = id;
        resident = Some((
            i,
            [
                (l.destination[0] - x) as f32,
                (l.destination[1] - y) as f32,
                1.,
                1.,
            ],
        ));
    }
    let [w, h] = v.extent();
    let mut clip = [0, 0, w, h];
    let (i, placement) = if let Some(board) = resident {
        clip = v.world?.dst;
        board
    } else if hd && name.starts_with("set-") {
        let index = layers
            .iter()
            .position(|l| matches!(l.role, Role::Event | Role::Summary))?;
        let l = &layers[index];
        let mut rect = l.destination;
        if l.role == Role::Event {
            if v.page == viewport::Page::Story {
                rect = v.parts[0].dst;
            } else if v.page == viewport::Page::Reference {
                rect = [70, 31, 500, 268];
            }
        } else if v.page == viewport::Page::Summary && v.portrait() {
            rect = v.parts[0].dst;
        }
        clip = rect;
        let [x, y, w, h] = rect.map(|x| x as f32);
        let scale = (w / 640.).max(h / 480.);
        let center = if l.role == Role::Summary && !v.portrait() {
            0.73
        } else {
            0.5
        };
        (
            index,
            [
                x + w * center - 320. * scale,
                y + h * 0.5 - 240. * scale,
                scale,
                scale,
            ],
        )
    } else if name == "reels" || name == "gallery" || name == "folio" {
        let idx = layers.iter().position(|l| match name {
            "reels" => l.group == "spirit-panel" || l.name == "spirit-panel",
            "folio" => l.role == Role::Summary,
            _ => l.role == Role::Event,
        })?;
        let [x, y, w, h] = layers[idx].destination.map(|p| p as f32);
        (idx, [x, y, w / 640., h / 480.])
    } else if name.starts_with("arcade-") {
        let idx = layers.iter().position(|l| l.role == Role::Board)?;
        let layer = &layers[idx];
        let [x, y, w, h] = layer.destination.map(|p| p as f32);
        clip = layer.clip;
        let [_, _, sw, sh] = layer.source;
        let factor = if layer.refined { 2. } else { 1. };
        (
            idx + 1,
            [
                x,
                y,
                w * factor / sw.max(1) as f32,
                h * factor / sh.max(1) as f32,
            ],
        )
    } else if let Some(i) = layers.iter().position(|d| d.role == Role::Terrain) {
        let (mut x, mut y, mut sx, mut sy) = (0., 0., 1., 1.);
        if let Some(world) = v.world {
            clip = world.dst;
            x = (world.dst[0] - world.src[0]) as f32;
            y = (world.dst[1] - world.src[1]) as f32;
        } else if v.page == viewport::Page::Overview {
            clip = v.base.dst;
            x = clip[0] as f32;
            y = clip[1] as f32;
            sx = clip[2] as f32 / 640.;
            sy = clip[3] as f32 / 480.;
        }
        sx /= cam.columns.max(1) as f32;
        sy /= cam.rows.max(1) as f32;
        (i, [x - sx * cam.x as f32, y - sy * cam.y as f32, sx, sy])
    } else {
        let i = layers
            .iter()
            .position(|d| matches!(d.role, Role::Backdrop | Role::MenuArt))?;
        let d = &layers[i];
        let [x, y, w, h] = d.destination.map(|n| n as f32);
        clip = d.clip;
        if name == "studio" {
            let s = h / 480.;
            (
                i + 1,
                [
                    x + w * 0.5 - s * if v.portrait() { 184. } else { 320. },
                    y,
                    s,
                    s,
                ],
            )
        } else if name == "wardrobe" {
            let [x, y, w, h] = clip.map(|v| v as f32);
            (i + 1, [x, y, w / 275., h / 435.])
        } else {
            (i + 1, [x, y, w / 640., h / 480.])
        }
    };
    Some((
        i,
        Draw {
            key: if hd {
                f.model_key(&format!("hd2d/{name}"))
            } else {
                f.model_key(name)
            },
            placement,
            yaw: 0.,
            pose: 0,
            actor: false,
            slot: None,
            scissor: None,
        },
        clip,
    ))
}
