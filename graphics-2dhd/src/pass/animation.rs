use super::*;

pub(super) fn cutout(index: u32) -> [f32; 4] {
    [
        (512 + index % 48 * 32) as f32,
        (3744 + index / 48 * 32) as f32,
        32.,
        32.,
    ]
}
pub(super) fn billboard(person: &str, dir: u32, frame: u32) -> Option<[f32; 4]> {
    if person == "night" {
        return Some([((frame % 12) * 128) as f32, 3872., 128., 128.]);
    }
    if let Some(n) = [
        "mouse",
        "mouse-grey",
        "mouse-pink",
        "fish",
        "comet",
        "cub",
        "ember",
        "mallet",
        "tinder",
        "skater",
    ]
    .iter()
    .position(|&id| id == person)
    {
        return Some(cutout(48 + n as u32 * 8 + frame % 8));
    }
    let unit = if let Some(n) = person.strip_prefix("mos") {
        40 + n.parse::<u32>().ok()?.checked_sub(1)?
    } else if let Some(n) = person
        .strip_prefix('m')
        .or_else(|| person.strip_prefix('w'))
    {
        let job = n.parse::<u32>().ok()?.checked_sub(1)?;
        if job >= 29 {
            return None;
        }
        let id = job + if person.starts_with('w') { 29 } else { 0 };
        if frame >= 96 {
            return None;
        }
        return Some([
            (frame * 40) as f32,
            (id * 48) as f32,
            if dir >= 2 { -40. } else { 40. },
            48.,
        ]);
    } else {
        let first = person.as_bytes().first()?.checked_sub(b'1')?;
        let role = ["dl", "fd", "sa", "xr", "yb"]
            .iter()
            .position(|&n| Some(n) == person.get(1..))?;
        if first >= 8 {
            return None;
        }
        first as u32 * 5 + role as u32
    };
    if unit >= 55 {
        return None;
    }
    let n = unit * 16 + frame % 16;
    Some([(n % 60 * 64) as f32, (2784 + n / 60 * 64) as f32, 64., 64.])
}
pub fn portrait(id: &str) -> Option<Box2> {
    let [x, y, _, _] = billboard(id, 0, 60)?;
    Some([x as i32 + 6, y as i32, 27, 27])
}
// The world reads a storage buffer. The UI uses sampled textures, so passing
// the atlas through as a HUD sprite would allocate a second 60 MiB GPU copy.
pub(super) fn crop_portrait(sheet: &PixelImage, [x, y, w, h]: Box2) -> PixelImage {
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for row in y..y + h {
        let first = (row as usize * sheet.width as usize + x as usize) * 4;
        rgba.extend_from_slice(&sheet.rgba[first..first + w as usize * 4]);
    }
    PixelImage {
        width: w as u32,
        height: h as u32,
        rgba,
        indices: None,
    }
}
pub(super) fn append(
    data: &mut Vec<f32>,
    transform: Mat4,
    placement: [f32; 4],
    cell: [f32; 4],
    surface: f32,
) {
    data.extend(transform.to_cols_array());
    data.extend(transform.inverse().transpose().to_cols_array());
    data.extend(placement);
    data.extend(cell);
    data.extend([surface, 0., 0., 0.]);
}

// The source animation clock owns timing, including job-specific turn and skill lengths.
pub(super) static CLIPS: std::sync::LazyLock<HashMap<String, u32>> =
    std::sync::LazyLock::new(|| {
        serde_json::from_str(include_str!("../../assets/stages/clips.json"))
            .expect("pixel clip lengths")
    });
pub(super) fn actor_pose(stem: &str, frame: u32, fight: bool) -> (u32, u32) {
    let len = CLIPS.get(stem).copied().unwrap_or(24).max(1);
    let progress = |count| frame.min(len - 1) * count / len;
    if fight {
        if stem.ends_with('s') {
            return (0, 48 + progress(8));
        }
        let step = progress(12) as usize;
        let key = match stem.as_bytes().last() {
            Some(b'2') => [48, 88, 89, 90, 91, 65, 66, 68, 69, 71, 73, 75][step],
            Some(b'3') => [48, 76, 77, 78, 92, 93, 94, 95, 69, 70, 72, 75][step],
            Some(b'4') => [48, 65, 66, 67, 77, 79, 80, 79, 78, 77, 76, 48][step],
            _ => 64 + step as u32,
        };
        return (0, key);
    }
    let angle = |b: u8| u32::from(b.saturating_sub(b'a').min(3));
    let bytes = stem.as_bytes();
    let end = angle(*bytes.last().unwrap_or(&b'a'));
    let back = |dir| matches!(dir, 1 | 2);
    let stride = |dir| if back(dir) { 24 } else { 0 };
    if bytes.len() < 6 || bytes.get(3) != Some(&b't') {
        return (end, stride(end) + frame % 24);
    }
    let start = angle(bytes[4]);
    let t = progress(10);
    let dir = if t < 5 { start } else { end };
    let key = if t == 0 || t == 9 {
        stride(dir)
    } else if back(start) == back(end) {
        (if back(dir) { 62 } else { 60 }) + u32::from((3..=6).contains(&t))
    } else {
        56 + if back(start) {
            (8 - t) / 2
        } else {
            (t - 1) / 2
        }
    };
    (dir, key)
}

pub(super) fn idle(ms: u32) -> u32 {
    // Brief blink between two much longer breathing cycles.
    48 + [
        0, 0, 1, 2, 3, 4, 4, 4, 5, 6, 7, 7, 0, 0, 1, 2, 3, 4, 4, 4, 4, 3, 2, 1,
    ][(ms / 110 % 24) as usize]
}

pub(super) fn performance(action: &str, ms: u32) -> (u32, f32) {
    if ms >= 2800 {
        return (idle(ms - 2800), 0.);
    }
    let beat = (ms / 100) as usize;
    let mut height = 0.;
    let key = match action {
        "walk" => ms * 24 / 1400 % 24,
        "hurry" => ms * 24 / 700 % 24,
        "jump" => {
            let flight = ((ms as f32 - 760.) / 930.).clamp(0., 1.);
            height = 67. * 4. * flight * (1. - flight);
            match ms {
                400..=549 | 1810..=1919 => 76,
                550..=709 | 1690..=1809 => 92,
                710..=879 | 1560..=1689 => 93,
                880..=1029 | 1410..=1559 => 94,
                1030..=1409 => 95,
                _ => 48,
            }
        }
        "kneel" => [
            48, 48, 48, 48, 76, 76, 77, 78, 79, 80, 81, 81, 81, 81, 81, 81, 81, 81, 81, 81, 81, 80,
            79, 78, 77, 76, 48, 48,
        ][beat],
        "greet" => [
            48, 48, 48, 48, 82, 83, 84, 85, 86, 87, 86, 85, 84, 85, 86, 87, 86, 85, 84, 85, 86, 85,
            84, 83, 82, 48, 48, 48,
        ][beat],
        "use" => [
            48, 48, 48, 48, 88, 88, 89, 89, 90, 90, 91, 91, 91, 91, 91, 90, 90, 90, 91, 91, 91, 91,
            90, 89, 88, 48, 48, 48,
        ][beat],
        _ => idle(ms),
    };
    (key, height)
}

// A spell or reaction can have a completely different silhouette from the
// idle cycle. Keep its decoded frame and palette, replacing only the pixel pitch.
// Pack 64-square sprites sequentially in the atlas scratch area for this pass.
pub(super) fn live_cutout(d: &Layer, out: &mut Vec<u8>) -> Option<[f32; 4]> {
    const BYTES: usize = 64 * 64 * 4;
    let slot = out.len() / BYTES;
    if slot >= 60 {
        return None;
    }
    let image = d.image.as_ref()?;
    let indices = image.indices.as_ref()?;
    let key = d.key?;
    let [sx, sy, w, h] = d.source;
    if sx < 0
        || sy < 0
        || w <= 0
        || h <= 0
        || sx.checked_add(w)? > image.width as i32
        || sy.checked_add(h)? > image.height as i32
    {
        return None;
    }
    let offset = |x: i32, y: i32| (sy + y) as usize * image.width as usize + (sx + x) as usize;
    let visible = |i: u8| d.mapping.as_ref().map_or(i, |m| m[i as usize]) != key;
    let (mut left, mut top, mut right, mut bottom) = (w, h, 0, 0);
    for y in 0..h {
        let row = indices.get(offset(0, y)..offset(w, y))?;
        if let Some(first) = row.iter().position(|&i| visible(i)) {
            left = left.min(first as i32);
            top = top.min(y);
            right = right.max(row.iter().rposition(|&i| visible(i))? as i32 + 1);
            bottom = y + 1;
        }
    }
    let span = (right - left).max(bottom - top);
    if span <= 0 {
        return None;
    }
    let width = ((right - left) * 60 / span).max(1);
    let height = ((bottom - top) * 60 / span).max(1);
    let mut sprite = [0u8; BYTES];
    for y in 0..height {
        for x in 0..width {
            let mut sum = [0u32; 3];
            let mut count = 0;
            let start = y * span / 60;
            let col = x * span / 60;
            for v in start..((y + 1) * span / 60).max(start + 1).min(bottom - top) {
                for u in col..((x + 1) * span / 60).max(col + 1).min(right - left) {
                    let i = offset(left + u, top + v);
                    let index = indices[i];
                    if !visible(index) {
                        continue;
                    }
                    let pixel = if let Some(palette) = &d.palette {
                        &palette[index as usize][..3]
                    } else {
                        image.rgba.get(i * 4..i * 4 + 3)?
                    };
                    for c in 0..3 {
                        sum[c] += pixel[c] as u32;
                    }
                    count += 1;
                }
            }
            if count == 0 {
                continue;
            }
            let p = (((62 - height + y) * 64 + (64 - width) / 2 + x) * 4) as usize;
            for c in 0..3 {
                sprite[p + c] = (((sum[c] / count + 8) / 16) * 16 + [3, 1, 9][c]).min(255) as u8;
            }
            sprite[p + 3] = 255;
        }
    }
    let placed = out.len();
    out.extend_from_slice(&sprite);
    for y in 1..63 {
        for x in 1..63 {
            let p = (64 * y + x) * 4;
            if sprite[p + 3] == 0
                && [p - 4, p + 4, p - 256, p + 256]
                    .iter()
                    .any(|&j| sprite[j + 3] > 0)
            {
                out[placed + p..placed + p + 4].copy_from_slice(&[33, 28, 48, 255]);
            }
        }
    }
    Some([0., 4000. + slot as f32 * 64., 64., 64.])
}

pub(super) fn sprite(
    d: &Layer,
    f: &RenderFrame,
    live: &mut Vec<u8>,
    ms: u32,
) -> Option<([f32; 4], [f32; 4])> {
    let id = d.actor()?;
    let stem = d.asset.rsplit('/').next()?.trim_end_matches(".flc");
    let fight = d.asset.contains("/n222/character/");
    let (dir, key) = if fight || d.asset.contains("/charani/") {
        actor_pose(stem, d.frame, fight)
    } else if d.name.starts_with("profile-actor") || matches!(id, "m27" | "w27") {
        (0, idle(ms))
    } else {
        (
            0,
            match id {
                "mallet" => u32::from(d.source[1] > 0),
                "tinder" => d.source[1].max(0) as u32 / 102,
                "comet" => u32::from(stem.ends_with('1')) + 2 * u32::from(stem.ends_with('2')),
                "mouse" | "mouse-pink" | "mouse-grey" => ms / 115,
                _ => d.frame,
            },
        )
    };
    let mut cell = billboard(id, dir, key)?;
    if cell[2] == 32. {
        let [x, y, w, h] = d.destination.map(|n| n as f32);
        return Some(([x + w * 0.5, y + h, w, h], cell));
    }
    let [x, y, _, size] = actor(d, f)?.placement;
    if cell[2] == 64.
        && !stem.ends_with('a')
        && let Some(dynamic) = live_cutout(d, live)
    {
        cell = dynamic;
    }
    let h = if id == "night" {
        size * 116.
    } else if d.asset.contains("/charani/") {
        size * 96.
    } else {
        size * 100.
    };
    Some(([x, y, h * cell[2].abs() / cell[3], h], cell))
}

pub(super) fn perform(shot: &Shot, ms: u32, rect: [f32; 4], cast: &mut Vec<f32>) {
    let [x, y, sx, sy] = rect;
    let t = (ms as f32 / 2800.).min(1.);
    let pulse = (t * std::f32::consts::PI).sin().max(0.);
    let (pose, jump) = performance(&shot.action, ms);
    let staged = shot.model.starts_with("set-") && shot.actor.len() == 3;
    let mut put = |id: &str, cx: f32, cy: f32, h: f32, dir: u32, key: u32| {
        if let Some(cell) = billboard(id, dir, key) {
            append(
                cast,
                Mat4::IDENTITY,
                [
                    x + cx * sx,
                    y + cy * sy,
                    h * sx * cell[2].abs() / cell[3],
                    h * sy,
                ],
                cell,
                2.,
            );
        }
    };
    if shot.model == "studio" {
        put("m29", 135., 370., 148., 3, idle(ms));
    }
    if !staged {
        return;
    }
    let side = if shot.variant % 2 == 0 { 1. } else { -1. };
    let actor_x = if shot.action == "hurry" {
        // A solo runner crosses the stage. With a second actor at ±88,
        // decelerate on approach and leave room for both silhouettes.
        let travel = if shot.partner.is_empty() {
            260. * t
        } else {
            145. * t * (2. - t)
        };
        320. + side * (145. - travel)
    } else if shot.action == "walk" {
        320. + side * (99. - 100. * t)
    } else {
        320. + side * 48.
    };
    put(
        &shot.actor,
        actor_x,
        349. - jump,
        118.,
        if side > 0. { 0 } else { 3 },
        pose,
    );
    put(
        &shot.partner,
        320. - side * 88.,
        351.,
        120.,
        if side > 0. { 3 } else { 0 },
        performance("greet", ms.saturating_sub(710)).0,
    );
    if shot.title == "怪兽" || shot.title == "雷暴来客" {
        put(
            "mos05",
            220.,
            236. - 25. * pulse,
            155.,
            0,
            (ms / 100) % CLIPS["mos05a"],
        );
    }
    if (1..=48).contains(&shot.prop) {
        let carpet = shot.title == "飞毯";
        let floating = shot.title == "飞碟";
        let (ox, oy, w, h) = if carpet {
            (actor_x, 367. - jump, 145., 51.)
        } else if floating {
            (100. + t * 410., 164. - 18. * pulse, 123., 92.)
        } else {
            (
                actor_x - side * 64.,
                228. - jump * 0.5 - 22. * pulse,
                54. + pulse * 26.,
                54. + pulse * 26.,
            )
        };
        append(
            cast,
            Mat4::IDENTITY,
            [x + ox * sx, y + oy * sy, w * sx, h * sy],
            cutout(shot.prop - 1),
            // Story icons are presented in front of the scenery. The
            // character and physical set retain their regular depth tests.
            11.,
        );
    }
}
