//! Original Windows save records, from 0x40ed40 / 0x40f330.
//! Browser checksums and metadata deliberately live outside this byte format.
use super::*;
use encoding_rs::GBK;

pub const NATIVE_SAVE_BYTES: usize = 7980;
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeSavePreview {
    pub title: String,
    pub name: String,
    pub sex: String,
    pub map_id: String,
    pub stage: i16,
    pub turn: u32,
    pub incarnation: i16,
    pub camera: [i32; 2],
}
fn error(message: impl Into<String>) -> GameError {
    GameError {
        code: "invalid_native_save".into(),
        message: message.into(),
    }
}
fn word(b: &[u8], p: usize) -> i16 {
    i16::from_le_bytes(b[p..p + 2].try_into().unwrap())
}
fn native_career_history_row(b: &[u8], index: usize) -> Value {
    let offset = index * 2;
    json!({
        "year": word(b, 0x1ae + offset),
        "career": word(b, 0x274 + offset),
        "rank": word(b, 0x33a + offset),
    })
}
fn int(b: &[u8], p: usize) -> i32 {
    i32::from_le_bytes(b[p..p + 4].try_into().unwrap())
}
fn put_word(b: &mut [u8], p: usize, v: i16) {
    b[p..p + 2].copy_from_slice(&v.to_le_bytes());
}
fn put_int(b: &mut [u8], p: usize, v: i32) {
    b[p..p + 4].copy_from_slice(&v.to_le_bytes());
}
fn decode_text(b: &[u8]) -> Result<String, GameError> {
    let end = b
        .iter()
        .position(|&v| v == 0)
        .ok_or_else(|| error("原版文字缺少结尾。"))?;
    let (s, _, bad) = GBK.decode(&b[..end]);
    if bad || s.chars().any(char::is_control) {
        return Err(error("原版文字的GBK编码无效。"));
    }
    Ok(s.into_owned())
}
fn put_text(b: &mut [u8], s: &str) -> Result<(), GameError> {
    let (encoded, _, bad) = GBK.encode(s);
    if bad || encoded.len() >= b.len() || s.chars().any(char::is_control) {
        return Err(error("姓名或存档标题超出原版GBK容量，不能无损保存。"));
    }
    b.fill(0);
    b[..encoded.len()].copy_from_slice(&encoded);
    Ok(())
}
const NODE_KEYS: [&str; 13] = [
    "Event",
    "NextChip1Row",
    "NextChip1Column",
    "NextChip2Row",
    "NextChip2Column",
    "Map1Row",
    "Map2Row",
    "Map3Row",
    "Map4Row",
    "Map1Column",
    "Map2Column",
    "Map3Column",
    "Map4Column",
];
fn node(map: &Map, tile: usize) -> Result<[i32; 13], GameError> {
    let t = map.chips.get(tile).ok_or_else(|| error("地图格不存在。"))?;
    let section = map
        .extra
        .get("legacySections")
        .and_then(|sections| sections.get(format!("Chip_{}_{}", t.row, t.column)))
        .ok_or_else(|| error("原版地图格资料缺失。"))?;
    let mut words = [0; 13];
    for (i, key) in NODE_KEYS.iter().enumerate() {
        words[i] = section[*key]["signed"][0]
            .as_i64()
            .and_then(|v| i32::try_from(v).ok())
            .ok_or_else(|| error("原版地图格资料缺失。"))?;
    }
    Ok(words)
}
impl GameSession {
    pub(super) fn final_native_career_slot(&self) -> Value {
        self.state
            .native_save_backing
            .as_deref()
            .filter(|bytes| bytes.len() == NATIVE_SAVE_BYTES)
            .map(|bytes| native_career_history_row(bytes, 98))
            .unwrap_or_else(|| json!({"year": 0, "career": 0, "rank": 0}))
    }

    pub fn native_save_eligibility(&self) -> Result<(), GameError> {
        let s = &self.state;
        if s.phase != "playing"
            || s.legacy_player.is_none()
            || s.player.is_none()
            || s.map_id.is_none()
            || s.tile_id.is_none()
            || s.vm.is_some()
            || s.pending.is_some()
            || s.pending_allocation.is_some()
            || s.host_activity.is_some()
            || s.turn_in_progress
            || !s.action_queue.is_empty()
            || !s.deferred_map_effects.is_empty()
            || s.pending_mission_letter.is_some()
            || s.pending_level_loss.is_some()
            || s.queued_die.is_some()
        {
            return Err(error("须在没有待处理事件的稳定地图上保存。"));
        }
        if s.career_history.len() > 99 || self.ending_history().iter().any(|h| h.len() > 99) {
            return Err(error("历史记录超过原版99项容量，不能无损转换。"));
        }
        Ok(())
    }
    pub fn can_native_save(&self) -> bool {
        self.native_save_eligibility().is_ok()
    }
    fn native_map(&self, id: &str) -> Result<&Map, GameError> {
        self.maps
            .iter()
            .find(|m| m.id == id)
            .ok_or_else(|| error("存档地图不存在。"))
    }
    fn native_main_map(stage: i16) -> Result<&'static str, GameError> {
        match stage {
            0..=2 => Ok("park"),
            3..=4 => Ok("study"),
            5 => Ok("lost"),
            6 => Ok("social"),
            _ => Err(error("存档人生阶段无效。")),
        }
    }
    fn native_center(&self, pos: &MapPosition) -> Result<[i32; 2], GameError> {
        let map = self.native_map(&pos.map_id)?;
        let t = map
            .chips
            .get(pos.tile_id)
            .ok_or_else(|| error("存档地图位置无效。"))?;
        let get = |key: &str, field: &str| {
            map.extra
                .get(key)
                .and_then(|v| v.get(field))
                .and_then(Value::as_i64)
                .unwrap_or(0) as i32
        };
        let col = t.column + 1;
        let row = t.row + 1;
        Ok([
            get("chipOrigin", "x") + (get("chipSize", "width") * col) / 2 - col / 2 - 320,
            get("chipOrigin", "y") + (get("chipSize", "height") * row) / 2 - 245,
        ])
    }
    fn native_position(&self, b: &[u8], offset: usize, id: &str) -> Result<MapPosition, GameError> {
        let map = self.native_map(id)?;
        let row = int(b, offset + 64);
        let column = int(b, offset + 68);
        let facing = int(b, offset + 60);
        if !(0..=3).contains(&facing) {
            return Err(error("存档人物朝向无效。"));
        }
        let tile_id = map
            .tile_index(&Coordinate { row, column })
            .ok_or_else(|| error("存档位置不在原版地图上。"))?;
        let expected = node(map, tile_id)?;
        if expected
            .iter()
            .enumerate()
            .any(|(i, v)| int(b, offset + i * 4) != *v)
        {
            return Err(error("存档地图格与原版地图不匹配。"));
        }
        Ok(MapPosition {
            map_id: id.into(),
            tile_id,
            facing: Some(facing as u8),
        })
    }
    pub(super) fn saved_study_camera(&self, origin: &MapPosition) -> Option<[i32; 2]> {
        let bytes = self.state.native_save_backing.as_deref()?;
        bytes.get(0x164..0x1ac)?;
        let saved = self.native_position(bytes, 0x164, "study").ok()?;
        (saved == *origin).then(|| [int(bytes, 0x198), int(bytes, 0x19c)])
    }
    pub(super) fn saved_travel_camera(&self, origin: &MapPosition) -> Option<[i32; 2]> {
        if let Some(camera) = self.state.travel_origin_camera {
            return Some(camera);
        }
        let bytes = self.state.native_save_backing.as_deref()?;
        bytes.get(0xd0..0x118)?;
        let saved = self.native_position(bytes, 0xd0, &origin.map_id).ok()?;
        (saved == *origin).then(|| [int(bytes, 0x104), int(bytes, 0x108)])
    }
    fn write_native_position(
        &self,
        b: &mut [u8],
        offset: usize,
        pos: &MapPosition,
        camera: [i32; 2],
    ) -> Result<(), GameError> {
        let map = self.native_map(&pos.map_id)?;
        let t = map
            .chips
            .get(pos.tile_id)
            .ok_or_else(|| error("存档位置无效。"))?;
        for (i, v) in node(map, pos.tile_id)?.into_iter().enumerate() {
            put_int(b, offset + i * 4, v);
        }
        put_int(b, offset + 52, camera[0]);
        put_int(b, offset + 56, camera[1]);
        put_int(
            b,
            offset + 60,
            i32::from(pos.facing.or_else(|| map.initial_facing()).unwrap_or(0)),
        );
        put_int(b, offset + 64, t.row);
        put_int(b, offset + 68, t.column);
        Ok(())
    }
    fn native_title(&self, p: &LegacyPlayer, name: &str) -> Result<String, GameError> {
        let life = p.life();
        let title = if life.profession == -1 {
            ["幼儿", "小学", "初中", "高中", "大学", "无业", "医生"]
                .get(life.stage as usize)
                .copied()
                .ok_or_else(|| error("阶段无效。"))?
        } else {
            self.rules
                .as_ref()
                .and_then(|r| {
                    r["statusRendering"]["careerRankNames"][life.profession as usize]
                        [life.profession_level.saturating_sub(1) as usize]
                        .as_str()
                })
                .ok_or_else(|| error("职业称号无效。"))?
        };
        Ok(format!(
            "{} {} 第{}轮回 第{}回合",
            name, title, life.incarnation, life.stage_turn
        ))
    }
    pub fn export_native_save(&self) -> Result<Vec<u8>, GameError> {
        self.native_save_eligibility()?;
        let pos = MapPosition {
            map_id: self.state.map_id.clone().unwrap(),
            tile_id: self.state.tile_id.unwrap(),
            facing: self.state.map_facing,
        };
        self.export_native_save_with_camera(self.native_center(&pos)?)
    }
    pub fn record_travel_origin_camera(&mut self, camera: [i32; 2]) {
        if self.state.travel_origin.is_some() {
            self.state.travel_origin_camera = Some(camera);
        }
    }

    pub fn export_native_save_with_camera(&self, camera: [i32; 2]) -> Result<Vec<u8>, GameError> {
        self.native_save_eligibility()?;
        let s = &self.state;
        let p = s.legacy_player.as_ref().unwrap();
        let life = p.life();
        let profile = s.player.as_ref().unwrap();
        let mut b = s
            .native_save_backing
            .clone()
            .filter(|b| b.len() == NATIVE_SAVE_BYTES)
            .unwrap_or_else(|| {
                let mut b = vec![0; NATIVE_SAVE_BYTES];
                put_int(&mut b, 0x419, -1);
                put_int(&mut b, 0x421, -1);
                put_int(&mut b, 0x425, 1);
                for i in 0..10 {
                    put_word(&mut b, 0x1e54 + i * 4, -1);
                }
                b
            });
        put_text(&mut b[..80], &self.native_title(p, &profile.name)?)?;
        put_int(&mut b, 0x50, 1);
        b[0x54..0xd0].copy_from_slice(&p.bytes()[..124]);
        // strcpy in the original name dialog leaves bytes after the NUL from
        // a previous longer name. Preserve those bytes when the name is unchanged.
        if decode_text(&b[0x54..0x60]).ok().as_deref() != Some(profile.name.as_str()) {
            put_text(&mut b[0x54..0x60], &profile.name)?;
        }
        put_int(&mut b, 0xc4, i32::from(s.entry_step_pending));
        b[0x46b..0x49f].copy_from_slice(&p.bytes()[0x90..0xc4]);
        let pos = MapPosition {
            map_id: s.map_id.clone().unwrap(),
            tile_id: s.tile_id.unwrap(),
            facing: s.map_facing,
        };
        if life.traveling {
            let origin = s
                .travel_origin
                .as_ref()
                .ok_or_else(|| error("旅行缺少出发地图，不能无损保存。"))?;
            if origin.map_id != Self::native_main_map(life.stage)? {
                return Err(error("旅行出发地图与人生阶段不匹配。"));
            }
            let idx = ["desert", "play", "business", "acient"]
                .iter()
                .position(|id| *id == pos.map_id)
                .ok_or_else(|| error("旅行地图无效。"))?;
            let origin_camera = match self.saved_travel_camera(origin) {
                Some(camera) => camera,
                None => self.native_center(origin)?,
            };
            self.write_native_position(&mut b, 0xd0, origin, origin_camera)?;
            put_int(&mut b, 0x118, idx as i32);
            self.write_native_position(&mut b, 0x11c, &pos, camera)?;
        } else {
            if pos.map_id != Self::native_main_map(life.stage)? {
                return Err(error("地图与人生阶段不匹配。"));
            }
            self.write_native_position(&mut b, 0xd0, &pos, camera)?;
        }
        if let Some(origin) = &s.study_origin {
            if origin.map_id != "study" {
                return Err(error("留学出发地图无效。"));
            }
            let cam = match self.saved_study_camera(origin) {
                Some(camera) => camera,
                None => self.native_center(origin)?,
            };
            self.write_native_position(&mut b, 0x164, origin, cam)?;
        }
        // The original writes the entire backing arrays, including inactive
        // slots that a later increase in the count can expose.
        put_word(&mut b, 0x1ac, s.career_history.len() as i16);
        for (i, row) in s.career_history.iter().enumerate() {
            for (key, start) in [("year", 2), ("career", 200), ("rank", 398)] {
                let v = row[key]
                    .as_i64()
                    .and_then(|v| i16::try_from(v).ok())
                    .ok_or_else(|| error("职业历史不能无损转换。"))?;
                put_word(&mut b, 0x1ac + start + i * 2, v);
            }
        }
        if s.career_levels.len() != 25 {
            return Err(error("职业等级记录不完整。"));
        }
        for (i, &v) in s.career_levels.iter().enumerate() {
            b[0x400 + i] = u8::try_from(v).map_err(|_| error("职业等级超出原版容量。"))?;
        }
        if let Some(m) = &s.active_mission {
            put_int(&mut b, 0x421, i32::from(m.index));
            put_int(&mut b, 0x425, m.multiplier);
        } else if int(&b, 0x429) == 1 {
            // A resolved mission clears the index and multiplier on the native save path.
            put_int(&mut b, 0x421, -1);
            put_int(&mut b, 0x425, 1);
        }
        put_int(&mut b, 0x429, i32::from(s.active_mission.is_some()));
        if let Some(c) = &s.active_condition {
            if c.setup.original_words.len() != 29 {
                return Err(error("任务条件记录不完整。"));
            }
            put_int(&mut b, 0x419, c.deadline);
            for (i, &v) in c.setup.original_words.iter().enumerate() {
                put_word(&mut b, 0x431 + i * 2, v as i16);
            }
        } else {
            put_int(&mut b, 0x419, -1);
        }
        if let Some(threshold) = s
            .active_condition
            .as_ref()
            .and_then(|condition| condition.stat_threshold)
            .or(s.last_mission_stat_threshold)
        {
            put_int(&mut b, 0x41d, threshold);
        }
        for (i, pos) in s.spirits.positions.iter().enumerate() {
            put_int(&mut b, 0x49f + i * 4, pos.column);
            put_int(&mut b, 0x4b3 + i * 4, pos.row);
        }
        put_int(&mut b, 0x4c7, s.spirits.expires_turn);
        b[0x4cb] = u8::from(s.spirits.active.is_some());
        b[0x4cc..0x1dcc].fill(0);
        for (i, h) in self.ending_history().iter().enumerate() {
            let base = 0x4cc + i * 400;
            put_int(&mut b, base, h.len() as i32);
            for (j, &v) in h.iter().enumerate() {
                put_int(&mut b, base + 4 + j * 4, v);
            }
        }
        let battle = s
            .battle_persistent
            .clone()
            .or_else(|| self.battle_rules().ok().map(|r| BattlePersistent::new(&r)))
            .ok_or_else(|| error("战斗记录不完整。"))?;
        if battle.enemies.len() != 15
            || battle.equipped_ids.len() != 6
            || s.known_equipment.len() != 18
            || s.carried_equipment.len() != 8
            || s.inventory.ordinary.len() != 13
            || s.inventory.special.len() != 27
            || s.relationship_candidates.len() != 8
        {
            return Err(error("存档物品或战斗记录不完整。"));
        }
        for (index, value) in self.native_minigame_first_visits().into_iter().enumerate() {
            put_int(&mut b, 0x1dcc + index * 4, value);
        }
        b[0x1dd4] = battle.visits;
        b[0x1dd5] = s.housing.investment_stage;
        b[0x1dd6] = s.housing.style as u8;
        b[0x1dd7] = s.shop_visits;
        b[0x1dd8] = self.career_visit_count();
        b[0x1dd9] = u8::from(self.has_visited_school_exam());
        put_int(&mut b, 0x1dda, i32::from(s.first_equipment_visit));
        for (i, e) in s.known_equipment.iter().enumerate() {
            b[0x1dde + i * 2] = u8::from(e.learned);
            b[0x1ddf + i * 2] = e.level;
        }
        for (i, &v) in s.inventory.ordinary.iter().enumerate() {
            put_word(&mut b, 0x1e02 + i * 2, v);
        }
        for (i, &v) in s.inventory.special.iter().enumerate() {
            put_word(&mut b, 0x1e1c + i * 2, v);
        }
        put_word(&mut b, 0x1e52, s.housing.furniture);
        for (i, e) in s.carried_equipment.iter().enumerate() {
            put_word(&mut b, 0x1e54 + i * 4, e.id);
            put_word(&mut b, 0x1e56 + i * 4, e.level);
        }
        for (i, &v) in s.relationship_candidates.iter().enumerate() {
            b[0x1e7c + i] = v as u8;
        }
        b[0x1e84] = s.gift_level;
        b[0x1e85] = s.fortune_visits;
        for (i, e) in battle.enemies.iter().enumerate() {
            put_word(&mut b, 0x1e86 + i * 2, e.encounters);
            put_word(&mut b, 0x1ea4 + i * 2, e.wins);
            put_word(&mut b, 0x1ec2 + i * 2, e.rank);
            put_word(&mut b, 0x1ef0 + i * 4, e.hp);
            put_word(&mut b, 0x1ef2 + i * 4, e.respawn_level);
        }
        for (i, &v) in battle.equipped_ids.iter().enumerate() {
            b[0x1ee0 + i] = i8::try_from(v).map_err(|_| error("装备栏不能无损转换。"))? as u8;
        }
        for (i, &v) in s.relationship_new_targets.iter().enumerate() {
            b[0x1ee6 + i] = v as u8;
        }
        b[0x1eee] = s.dating_target as u8;
        b[0x1eef] = s.spouse_index as u8;
        self.validate_native_save(&b)?;
        Ok(b)
    }
    fn parse_native_save(&self, b: &[u8]) -> Result<(State, NativeSavePreview), GameError> {
        if b.len() != NATIVE_SAVE_BYTES {
            return Err(error("原版存档必须为7980字节。"));
        }
        if int(b, 0x50) != 1 {
            return Err(error("原版存档槽为空或已损坏。"));
        }
        let title = decode_text(&b[..80])?;
        let name = decode_text(&b[0x54..0x60])?;
        if name.is_empty() {
            return Err(error("存档姓名为空。"));
        }
        let mut memory = vec![0; 196];
        memory[..124].copy_from_slice(&b[0x54..0xd0]);
        memory[0x90..].copy_from_slice(&b[0x46b..0x49f]);
        let player: LegacyPlayer =
            serde_json::from_value(json!({"memory":memory})).map_err(|e| error(e.to_string()))?;
        let life = player.life();
        let read = |a| player.i16(a).unwrap();
        if !(0..=1).contains(&read(0x4b6498))
            || !(-1..25).contains(&life.profession)
            || life.profession >= 0 && !(1..=5).contains(&life.profession_level)
            || !(1..=50).contains(&life.life_level)
            || life.incarnation < 1
            || read(0x4b64aa) < 0
            || life.stage_turn < 0
            || !(0..=1).contains(&player.i32(0x4b64ac).unwrap())
            || !(0..=1).contains(&player.i32(0x4b64e8).unwrap())
            || life.skills.iter().any(|v| !(0..=3).contains(v))
        {
            return Err(error("原版角色字段无效。"));
        }
        let main = Self::native_main_map(life.stage)?;
        let origin = self.native_position(b, 0xd0, main)?;
        let (pos, base) = if life.traveling {
            let id = ["desert", "play", "business", "acient"]
                .get(usize::try_from(int(b, 0x118)).unwrap_or(usize::MAX))
                .ok_or_else(|| error("旅行地图编号无效。"))?;
            (self.native_position(b, 0x11c, id)?, 0x11c)
        } else {
            (origin.clone(), 0xd0)
        };
        let sex = if read(0x4b6498) == 0 {
            "male"
        } else {
            "female"
        }
        .to_owned();
        let mut s = self.state.clone();
        s.phase = "playing".into();
        s.map_id = Some(pos.map_id.clone());
        s.tile_id = Some(pos.tile_id);
        s.map_facing = pos.facing;
        s.turn = read(0x4b64aa) as u32;
        s.player = Some(Profile {
            name: name.clone(),
            sex: sex.clone(),
            birth_month: 1,
            birth_day: 1,
            blood_type: "A".into(),
        });
        s.stats = player.stats();
        // Keep the original entry bits intact for a lossless roundtrip. roll()
        // also consumes 0x4b64b0, which remains set immediately after travel entry.
        s.entry_step_pending = player.i32(0x4b64e8).unwrap() != 0;
        s.vm = None;
        s.pending = None;
        s.pending_allocation = None;
        s.host_activity = None;
        s.turn_in_progress = false;
        s.action_queue.clear();
        s.deferred_map_effects.clear();
        s.pending_mission_letter = None;
        s.pending_level_loss = None;
        s.queued_die = None;
        s.scene = json!({});
        s.blockers.clear();
        s.message.clear();
        s.last_roll_steps = 0;
        s.travel_origin = life.traveling.then_some(origin);
        s.travel_origin_camera = life.traveling.then(|| [int(b, 0x104), int(b, 0x108)]);
        s.study_origin = if [4, 5].contains(&life.stage) || b[0x164..0x1ac].iter().any(|&v| v != 0)
        {
            Some(self.native_position(b, 0x164, "study")?)
        } else {
            None
        };
        let career_count = word(b, 0x1ac);
        if !(0..=99).contains(&career_count) {
            return Err(error("职业历史超过原版容量。"));
        }
        s.career_history = (0..career_count as usize)
            .map(|index| native_career_history_row(b, index))
            .collect();
        if s.career_history.iter().any(|h| {
            !(-1..25).contains(&h["career"].as_i64().unwrap())
                || !(0..=5).contains(&h["rank"].as_i64().unwrap())
        }) {
            return Err(error("职业历史字段无效。"));
        }
        s.career_levels = b[0x400..0x419].iter().map(|&v| i16::from(v)).collect();
        if s.career_levels.iter().any(|v| !(0..=5).contains(v)) {
            return Err(error("职业等级无效。"));
        }
        if !(0..=1).contains(&int(b, 0x429)) || !(0..=1).contains(&int(b, 0x42d)) {
            return Err(error("任务标志无效。"));
        }
        s.active_mission = if int(b, 0x429) == 1 {
            let index = int(b, 0x421);
            let words = self
                .rules
                .as_ref()
                .and_then(|r| r["missions"][index as usize]["words"].as_array())
                .ok_or_else(|| error("任务编号无效。"))?
                .iter()
                .map(|v| {
                    v.as_i64()
                        .map(|v| v as i16)
                        .ok_or_else(|| error("任务资料无效。"))
                })
                .collect::<Result<Vec<_>, _>>()?;
            if words.len() != 11 || int(b, 0x425) < 1 {
                return Err(error("任务资料不完整。"));
            }
            Some(ActiveMission {
                index: i16::try_from(index).map_err(|_| error("任务编号无效。"))?,
                words,
                multiplier: int(b, 0x425),
            })
        } else {
            None
        };
        s.active_condition = if int(b, 0x419) >= 0 {
            let words = (0..29)
                .map(|i| word(b, 0x431 + i * 2) as u16)
                .collect::<Vec<_>>();
            let setup = self
                .program
                .as_ref()
                .ok_or_else(|| error("原版事件资料缺失。"))?
                .condition_setup(i32::from(words[0] as i16))
                .map_err(error)?;
            if setup.original_words != words {
                return Err(error("任务条件与原版资源不匹配。"));
            }
            let threshold = setup.stat_target.as_ref().map(|_| int(b, 0x41d));
            Some(ActiveCondition {
                setup,
                deadline: int(b, 0x419),
                stat_threshold: threshold,
            })
        } else {
            None
        };
        s.last_mission_stat_threshold = None;
        let god = read(0x4b64d6);
        if b[0x4cb] > 1 || !(-1..5).contains(&god) || (b[0x4cb] == 1) != (god >= 0) {
            return Err(error("神灵附身字段无效。"));
        }
        s.spirits = Spirits {
            positions: std::array::from_fn(|i| Coordinate {
                row: int(b, 0x4b3 + i * 4),
                column: int(b, 0x49f + i * 4),
            }),
            active: (god >= 0).then_some(god as usize),
            expires_turn: int(b, 0x4c7),
        };
        let mut history: [Vec<i32>; 16] = std::array::from_fn(|_| Vec::new());
        for (i, h) in history.iter_mut().enumerate() {
            let start = 0x4cc + i * 400;
            let n = int(b, start);
            if !(0..=99).contains(&n) {
                return Err(error("人生历史超过原版容量。"));
            }
            *h = (0..n as usize).map(|j| int(b, start + 4 + j * 4)).collect();
        }
        let years = |h: &[i32]| {
            h.iter()
                .map(|&v| i16::try_from(v).map_err(|_| error("历史年份超过游戏字段容量。")))
                .collect::<Result<Vec<_>, _>>()
        };
        s.promotion_years = years(&history[7])?;
        s.housing = HousingState {
            style: b[0x1dd6] as i8,
            furniture: word(b, 0x1e52),
            investment_stage: b[0x1dd5],
            purchase_years: years(&history[8])?,
        };
        for (i, idx) in [11, 12, 10].into_iter().enumerate() {
            if history[idx].len() > 1 {
                return Err(error("当前关系记录不能无损表示多项同类年份。"));
            }
            s.relationship_years[i] = years(&history[idx])?.first().copied();
        }
        s.life_history = Some(history);
        if !(-1..=3).contains(&s.housing.style)
            || !(0..=15).contains(&s.housing.furniture)
            || s.housing.investment_stage > 13
            || s.housing.style == 3 && s.housing.furniture > 14
            || s.housing.style == -1
                && (s.housing.furniture != 0 || s.housing.investment_stage != 0)
            || s.housing.style >= 0 && s.housing.investment_stage == 0
        {
            return Err(error("住宅字段无效。"));
        }
        s.minigame_first_visits = Some([int(b, 0x1dcc), int(b, 0x1dd0)]);
        s.shop_visits = b[0x1dd7];
        if b[0x1dd8] > 3 || b[0x1dd9] > 1 {
            return Err(error("职业或考试访问记录无效。"));
        }
        s.career_visits = Some(b[0x1dd8]);
        s.school_exam_visited = Some(b[0x1dd9] != 0);
        s.first_equipment_visit = match int(b, 0x1dda) {
            0 => false,
            1 => true,
            _ => return Err(error("装备访问标志无效。")),
        };
        s.known_equipment = (0..18)
            .map(|i| EquipmentKnowledge {
                learned: b[0x1dde + i * 2] != 0,
                level: b[0x1ddf + i * 2],
            })
            .collect();
        if (0..18).any(|i| b[0x1dde + i * 2] > 1 || b[0x1ddf + i * 2] > 4) {
            return Err(error("已知装备字段无效。"));
        }
        s.inventory = Inventory {
            ordinary: (0..13).map(|i| word(b, 0x1e02 + i * 2)).collect(),
            special: (0..27).map(|i| word(b, 0x1e1c + i * 2)).collect(),
        };
        let carried = (0..10)
            .map(|i| EquipmentSlot {
                id: word(b, 0x1e54 + i * 4),
                level: word(b, 0x1e56 + i * 4),
            })
            .collect::<Vec<_>>();
        if carried
            .iter()
            .any(|e| !(-1..18).contains(&e.id) || !(0..=4).contains(&e.level))
        {
            return Err(error("携带装备字段无效。"));
        }
        s.carried_equipment = carried[..8].to_vec();
        s.relationship_candidates = b[0x1e7c..0x1e84].iter().map(|&v| v as i8).collect();
        s.relationship_new_targets = std::array::from_fn(|i| b[0x1ee6 + i] as i8);
        s.dating_target = b[0x1eee] as i8;
        s.spouse_index = b[0x1eef] as i8;
        if s.relationship_candidates
            .iter()
            .chain(s.relationship_new_targets.iter())
            .chain([&s.dating_target, &s.spouse_index])
            .any(|v| !(-1..8).contains(v))
        {
            return Err(error("关系目标字段无效。"));
        }
        s.gift_level = b[0x1e84];
        s.fortune_visits = b[0x1e85];
        if !(1..=4).contains(&s.gift_level) || s.fortune_visits > 11 || s.shop_visits > 2 {
            return Err(error("商店访问或礼物等级无效。"));
        }
        let battle = BattlePersistent {
            enemies: (0..15)
                .map(|i| crate::battle::BattleEnemy {
                    hp: word(b, 0x1ef0 + i * 4),
                    respawn_level: word(b, 0x1ef2 + i * 4),
                    encounters: word(b, 0x1e86 + i * 2),
                    wins: word(b, 0x1ea4 + i * 2),
                    rank: word(b, 0x1ec2 + i * 2),
                })
                .collect(),
            cards: vec![],
            visits: b[0x1dd4],
            equipped_ids: b[0x1ee0..0x1ee6]
                .iter()
                .map(|&v| i16::from(v as i8))
                .collect(),
        };
        if battle
            .enemies
            .iter()
            .any(|e| !(0..=9).contains(&e.rank) || !(0..=9).contains(&e.respawn_level))
            || battle.equipped_ids.iter().any(|v| !(-1..18).contains(v))
        {
            return Err(error("战斗记录无效。"));
        }
        s.battle_persistent = Some(battle);
        s.legacy_player = Some(player);
        s.native_save_backing = Some(b.to_vec());
        let preview = NativeSavePreview {
            title,
            name,
            sex,
            map_id: pos.map_id,
            stage: life.stage,
            turn: s.turn,
            incarnation: life.incarnation,
            camera: [int(b, base + 52), int(b, base + 56)],
        };
        Ok((s, preview))
    }
    pub fn validate_native_save(&self, b: &[u8]) -> Result<NativeSavePreview, GameError> {
        self.parse_native_save(b).map(|(_, p)| p)
    }
    pub fn restore_native_save(&mut self, b: &[u8]) -> GameResponse {
        match self.parse_native_save(b) {
            Ok((s, _)) => {
                self.state = s;
                // 004150A0 consumes the menu's load-selection flag even when
                // the saved entry bit is clear.
                self.state.native_load_entry_pending = true;
                // Original load keeps the process RNG, clears remaining cards and
                // loads the current map once. Spirit coordinates come from disk.
                self.load_map_decorations().expect("validated map exists");
                self.response(None, vec![json!({"type":"stateRestored"})])
            }
            Err(e) => self.response(Some(("invalid_native_save", e.message)), vec![]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn content() -> Value {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read = |name: &str| {
            serde_json::from_str::<Value>(
                &std::fs::read_to_string(root.join(format!("assets/catalog/{name}.json"))).unwrap(),
            )
            .unwrap()
        };
        let mut c = read("maps");
        for n in ["events", "rules", "questionnaires"] {
            c[n] = read(n);
        }
        c
    }
    fn started() -> GameSession {
        let mut s = GameSession::from_content(content()).unwrap();
        assert!(
            s.send(GameCommand::NewGame {
                seq: 0,
                profile: Profile {
                    name: "存档测试".into(),
                    sex: "male".into(),
                    birth_month: 2,
                    birth_day: 31,
                    blood_type: "AB".into()
                },
                seed: 17,
                length_preset: None
            })
            .ok
        );
        s
    }
    #[test]
    fn native_save_roundtrip_preserves_all_file_bytes_and_uses_current_process_rng() {
        let s = started();
        assert!(s.can_native_save());
        let bytes = s.export_native_save_with_camera([-245, 1234]).unwrap();
        assert_eq!(bytes.len(), 7980);
        let mut target = started();
        target.state.rng = ReplayRng::new(998);
        target.state.deferred_map_effects = vec![json!({"type":"careerChanged"})];
        let mut expected = target.state.rng.clone();
        let map = target.native_map("park").unwrap();
        let delays = map.decoration_delays(&mut expected);
        let before = target.save();
        let p = target.validate_native_save(&bytes).unwrap();
        assert_eq!(target.save(), before);
        assert_eq!(p.name, "存档测试");
        assert_eq!(p.camera, [-245, 1234]);
        let response = target.restore_native_save(&bytes);
        assert!(response.ok, "{:?}", response.error);
        assert_eq!(target.state.rng, expected);
        assert!(target.state.deferred_map_effects.is_empty());
        assert_eq!(
            target.state.map_decorations.as_ref().unwrap().delays_ms,
            delays
        );
        assert_eq!(target.state.player.as_ref().unwrap().birth_month, 1);
        assert_eq!(target.state.player.as_ref().unwrap().blood_type, "A");
        assert!(
            target
                .state
                .battle_persistent
                .as_ref()
                .unwrap()
                .cards
                .is_empty()
        );
        assert_eq!(
            target.export_native_save_with_camera(p.camera).unwrap(),
            bytes
        );
    }
    #[test]
    fn native_save_keeps_unwritten_career_slots_in_the_backing_arrays() {
        let mut session = started();
        let mut input = session.export_native_save().unwrap();
        put_word(&mut input, 0x1ac, 98);
        for (offset, value) in [(0x272, 2011), (0x338, 4), (0x3fe, 3)] {
            put_word(&mut input, offset, value);
        }

        assert!(session.restore_native_save(&input).ok);
        assert_eq!(session.state.career_history.len(), 98);
        let saved = session.export_native_save().unwrap();
        assert_eq!(&saved[0x1ac..0x400], &input[0x1ac..0x400]);

        session
            .state
            .legacy_player
            .as_mut()
            .unwrap()
            .set_i16(0x4b64a2, 4)
            .unwrap();
        let career_years = session.state.life_history.as_ref().unwrap()[6].clone();
        session.choose_career(0).unwrap();

        assert_eq!(session.state.career_history.len(), 99);
        assert_eq!(
            session.state.life_history.as_ref().unwrap()[6],
            career_years
        );
        let changed = session.export_native_save().unwrap();
        assert_eq!(word(&changed, 0x1ac), 99);
        assert_eq!(&changed[0x1ae..0x400], &input[0x1ae..0x400]);
    }

    #[test]
    fn native_save_rejects_incomplete_states_and_corrupt_records_without_mutating() {
        let mut s = started();
        let bytes = s.export_native_save().unwrap();
        let before = s.save();
        for n in [0, 1, 7979] {
            assert!(!s.restore_native_save(&bytes[..n]).ok);
            assert_eq!(s.save(), before);
        }
        for (offset, value) in [
            (0x50, 0),
            (0x110, 999),
            (0x10c, 4),
            (0x1ac, 100),
            (0x4cc, 100),
            (0x1e54, 18),
        ] {
            let mut b = bytes.clone();
            put_int(&mut b, offset, value);
            assert!(!s.restore_native_save(&b).ok, "offset {offset:x}");
            assert_eq!(s.save(), before);
        }
        s.state.pending = Some(json!({"kind":"dialogue"}));
        assert!(!s.can_native_save());
        s.state.pending = None;
        s.state.turn_in_progress = true;
        assert!(s.export_native_save().is_err());
        s.state.turn_in_progress = false;
        s.state.deferred_map_effects = vec![json!({"type":"careerChanged"})];
        assert!(!s.can_native_save());
        assert!(s.validate_save(&s.save()).is_err());
        s.state.deferred_map_effects = vec![json!({"type":"unknownCue"})];
        assert!(s.validate_save(&s.save()).is_err());
        s.state.deferred_map_effects.clear();
        s.state.life_history = Some(std::array::from_fn(|i| {
            if i == 0 { vec![2000; 100] } else { vec![] }
        }));
        assert!(s.export_native_save().is_err());
    }
    #[test]
    fn native_save_preserves_native_only_fields_and_extra_equipment_slots() {
        let mut s = started();
        let mut bytes = s.export_native_save().unwrap();
        put_word(&mut bytes, 0x1e54 + 8 * 4, 2);
        put_word(&mut bytes, 0x1e56 + 8 * 4, 3);
        put_word(&mut bytes, 0x1e54 + 9 * 4, 17);
        put_word(&mut bytes, 0x1e56 + 9 * 4, 4);
        bytes[0x1dd8] = 2;
        bytes[0x1dd9] = 1;
        put_int(&mut bytes, 0x1dcc, 0);
        put_int(&mut bytes, 0x1dd0, 0);
        assert!(s.restore_native_save(&bytes).ok);
        assert_eq!(s.state.carried_equipment.len(), 8);
        assert_eq!(s.export_native_save().unwrap(), bytes);
    }
    #[test]
    fn native_travel_entry_trigger_is_consumed_by_the_first_roll() {
        let vectors: Value = serde_json::from_str(include_str!(
            "../../../../tests/fixtures/original-save.json"
        ))
        .unwrap();
        let case = vectors["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|case| case["name"] == "travel-play")
            .unwrap();
        let hex = case["bytesHex"].as_str().unwrap();
        let mut trigger_bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        // Original 0x4159a0 leaves 0x4b64b0=1 after entering travel. The
        // save/load routines retain it; 0x4150a0 turns it into one entry step
        // and clears it before checking whether this roll reaches the end.
        put_int(&mut trigger_bytes, 0x8c, 1);
        put_int(&mut trigger_bytes, 0xc4, 0);
        let mut entry_bytes = trigger_bytes.clone();
        put_int(&mut entry_bytes, 0x8c, 0);
        put_int(&mut entry_bytes, 0xc4, 1);
        let mut trigger = started();
        let mut entry = started();
        for (session, bytes) in [(&mut trigger, &trigger_bytes), (&mut entry, &entry_bytes)] {
            let preview = session.validate_native_save(bytes).unwrap();
            assert!(session.restore_native_save(bytes).ok);
            assert_eq!(
                session
                    .export_native_save_with_camera(preview.camera)
                    .unwrap(),
                *bytes
            );
            assert!(
                session
                    .send(GameCommand::Cheat {
                        seq: 0,
                        code: "workstar".into()
                    })
                    .ok
            );
            let before = session.save();
            assert!(session.validate_roll(Some(1)).is_ok());
            assert!(session.validate_roll(Some(9)).is_err());
            assert_eq!(
                session.save(),
                before,
                "validation must not consume either entry flag"
            );
        }
        for command in [
            GameCommand::RollDice {
                seq: 0,
                value: Some(1),
            },
            GameCommand::RelationshipAction {
                seq: 0,
                action: "close".into(),
                index: None,
                hover_index: None,
            },
        ] {
            let actual = trigger.send(command.clone());
            let expected = entry.send(command);
            assert!(actual.ok, "{:?}", actual.error);
            assert_eq!(
                serde_json::to_value(&actual).unwrap(),
                serde_json::to_value(&expected).unwrap()
            );
            assert_eq!(
                trigger.state.rng, entry.state.rng,
                "both original entry flags skip the first movement draw"
            );
            assert!(
                !actual
                    .events
                    .iter()
                    .any(|event| event.kind == GameEffectKind::TravelEnded)
            );
        }
        assert_eq!(trigger.state.phase, "playing");
        assert_eq!(trigger.state.map_id.as_deref(), Some("play"));
        assert!(
            trigger
                .state
                .legacy_player
                .as_ref()
                .unwrap()
                .life()
                .traveling
        );
        assert_eq!(
            trigger
                .state
                .legacy_player
                .as_ref()
                .unwrap()
                .i32(0x4b64b0)
                .unwrap(),
            0
        );
        assert!(!trigger.state.entry_step_pending);

        // A later real endpoint must still set the same trigger and return.
        let map = trigger.current_map().unwrap();
        let end = map
            .chips
            .iter()
            .position(|tile| tile.next.is_empty())
            .unwrap();
        let before_end = map
            .chips
            .iter()
            .position(|tile| {
                tile.next
                    .iter()
                    .any(|next| map.tile_index(next) == Some(end))
            })
            .unwrap();
        for session in [&mut trigger, &mut entry] {
            session.state.tile_id = Some(before_end);
        }
        let actual = trigger.send(GameCommand::RollDice {
            seq: 0,
            value: Some(1),
        });
        let expected = entry.send(GameCommand::RollDice {
            seq: 0,
            value: Some(1),
        });
        assert!(actual.ok, "{:?}", actual.error);
        assert_eq!(
            serde_json::to_value(&actual).unwrap(),
            serde_json::to_value(&expected).unwrap()
        );
        assert_eq!(
            trigger.state.rng, entry.state.rng,
            "the entry rule must not repeat on the next roll"
        );
        assert!(
            actual
                .events
                .iter()
                .any(|event| event.kind == GameEffectKind::TravelEnded)
        );
        assert_eq!(actual.snapshot.map_id.as_deref(), Some("study"));
        assert!(!actual.snapshot.life.unwrap().traveling);
    }
    #[test]
    fn native_mission_saves_keep_the_last_attribute_threshold_and_clear_settled_metadata() {
        let mut session = started();
        let mission = |session: &GameSession, index: i16| {
            let words: Vec<i16> = serde_json::from_value(
                session.rules.as_ref().unwrap()["missions"][index as usize]["words"].clone(),
            )
            .unwrap();
            let setup = session
                .program
                .as_ref()
                .unwrap()
                .condition_setup(i32::from(words[6]))
                .unwrap();
            (
                ActiveMission {
                    index,
                    words,
                    multiplier: 3,
                },
                setup,
            )
        };

        let (attribute, setup) = mission(&session, 11);
        session.state.active_mission = Some(attribute);
        session.state.active_condition = Some(ActiveCondition {
            setup,
            deadline: 36,
            stat_threshold: Some(400),
        });
        session.resolve_mission(true, &mut Vec::new()).unwrap();
        assert_eq!(session.state.last_mission_stat_threshold, Some(400));

        let (travel, setup) = mission(&session, 37);
        let target = setup.mission.as_ref().unwrap();
        let player = session.state.legacy_player.as_mut().unwrap();
        player.set_i16(0x4b64cc, target.target as i16).unwrap();
        player.set_i16(0x4b64ce, target.kind as i16).unwrap();
        session.state.active_mission = Some(travel);
        session.state.active_condition = Some(ActiveCondition {
            setup,
            deadline: 36,
            stat_threshold: None,
        });
        let active = session.export_native_save().unwrap();
        assert_eq!(
            [
                int(&active, 0x419),
                int(&active, 0x41d),
                int(&active, 0x421),
                int(&active, 0x425),
                int(&active, 0x429)
            ],
            [36, 400, 37, 3, 1]
        );

        let mut restored = started();
        let response = restored.restore_native_save(&active);
        assert!(response.ok, "{:?}", response.error);
        assert_eq!(restored.export_native_save().unwrap(), active);
        restored.resolve_mission(true, &mut Vec::new()).unwrap();
        let finished = restored.export_native_save().unwrap();
        assert_eq!(
            [
                int(&finished, 0x419),
                int(&finished, 0x41d),
                int(&finished, 0x421),
                int(&finished, 0x425),
                int(&finished, 0x429)
            ],
            [-1, 400, -1, 1, 0]
        );
    }

    #[test]
    fn native_save_travel_study_and_mission_keep_origins_and_conditions() {
        let mut s = started();
        let study = s.native_map("study").unwrap();
        let tile = study.tile_index(&study.start).unwrap();
        let origin = MapPosition {
            map_id: "study".into(),
            tile_id: tile,
            facing: Some(2),
        };
        s.state
            .legacy_player
            .as_mut()
            .unwrap()
            .set_i16(0x4b649e, 4)
            .unwrap();
        s.state
            .legacy_player
            .as_mut()
            .unwrap()
            .set_i32(0x4b64ac, 1)
            .unwrap();
        s.state.study_origin = Some(origin.clone());
        s.state.travel_origin = Some(origin.clone());
        s.record_travel_origin_camera([0, 0]);
        let travel = s.native_map("acient").unwrap();
        s.state.tile_id = travel.tile_index(&travel.start);
        s.state.map_id = Some("acient".into());
        s.state.map_facing = Some(1);
        let words = s.rules.as_ref().unwrap()["missions"][0]["words"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_i64().unwrap() as i16)
            .collect::<Vec<_>>();
        let setup = s
            .program
            .as_ref()
            .unwrap()
            .condition_setup(i32::from(words[6]))
            .unwrap();
        s.state.active_condition = Some(
            ActiveCondition::from_setup(&setup, &|a| {
                if a == 0x4b648a {
                    s.state.legacy_player.as_ref().unwrap().i32(a).ok()
                } else {
                    s.state
                        .legacy_player
                        .as_ref()
                        .unwrap()
                        .i16(a)
                        .ok()
                        .map(i32::from)
                }
            })
            .unwrap(),
        );
        s.state.active_mission = Some(ActiveMission {
            index: 0,
            words,
            multiplier: 2,
        });
        let bytes = s.export_native_save_with_camera([99, 88]).unwrap();
        assert_eq!([int(&bytes, 0x104), int(&bytes, 0x108)], [0, 0]);
        let mut t = started();
        let response = t.restore_native_save(&bytes);
        assert!(response.ok, "{:?}", response.error);
        assert_eq!(t.state.study_origin, Some(origin.clone()));
        assert_eq!(t.state.travel_origin, Some(origin));
        assert_eq!(t.state.travel_origin_camera, Some([0, 0]));
        assert_eq!(t.state.active_condition, s.state.active_condition);
        assert_eq!(t.state.active_mission, s.state.active_mission);
        assert_eq!(t.export_native_save_with_camera([99, 88]).unwrap(), bytes);
        let mut events = Vec::new();
        t.return_from_travel(&mut events).unwrap();
        assert_eq!(events[0]["camera"], json!([0, 0]));
        assert!(t.state.travel_origin_camera.is_none());
    }

    #[test]
    fn native_save_reexam_restores_the_saved_study_camera() {
        let vectors: Value = serde_json::from_str(include_str!(
            "../../../../tests/fixtures/original-save.json"
        ))
        .unwrap();
        let lost = vectors["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|case| case["name"] == "stage-5")
            .unwrap();
        let hex = lost["bytesHex"].as_str().unwrap();
        let mut bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        put_int(&mut bytes, 0x198, 0);
        put_int(&mut bytes, 0x19c, 0);

        let mut session = started();
        assert!(session.restore_native_save(&bytes).ok);
        let mut events = Vec::new();
        session.complete_school_exam(2, &mut events).unwrap();
        let changed = events
            .iter()
            .find(|event| event["type"] == "stageChanged")
            .unwrap();
        assert_eq!(changed["mapId"], "study");
        assert_eq!(changed["camera"], json!([0, 0]));
    }

    #[test]
    fn legacy_save_checks_actual_old_envelopes_and_current_serialization() {
        let mut s = started();
        let own = s.save();
        assert!(s.validate_legacy_save(&own).is_ok());
        let sorted = serde_json::from_str::<Value>(&own).unwrap().to_string();
        assert!(s.validate_legacy_save(&sorted).is_ok());
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
        for name in ["bevy-n1-choice", "bevy-battle-controls"] {
            let f: Value = serde_json::from_str(
                &std::fs::read_to_string(root.join(format!("{name}.json"))).unwrap(),
            )
            .unwrap();
            fn strings(v: &Value, out: &mut Vec<String>) {
                match v {
                    Value::String(s) if s.starts_with("{\"format\":\"virtual-life-bevy-save\"") => {
                        out.push(s.clone())
                    }
                    Value::Array(a) => {
                        for v in a {
                            strings(v, out)
                        }
                    }
                    Value::Object(o) => {
                        for v in o.values() {
                            strings(v, out)
                        }
                    }
                    _ => {}
                }
            }
            let mut records = vec![];
            strings(&f, &mut records);
            assert!(!records.is_empty());
            for record in records {
                let parsed = s.validate_legacy_save(&record);
                assert!(parsed.is_ok(), "{name}: {parsed:?}");
                let before = s.save();
                let mut bad: Value = serde_json::from_str(&record).unwrap();
                bad["state"]["turn"] = json!(12345);
                assert!(!s.restore_legacy_save(&bad.to_string()).ok);
                assert_eq!(s.save(), before);
                bad["contentHash"] = json!("e29c223560cbafc1");
                assert!(s.validate_legacy_save(&bad.to_string()).is_err());
                assert!(s.restore_legacy_save(&record).ok);
            }
        }
    }

    #[test]
    fn legacy_blocked_event_is_preserved_without_guessing_a_branch() {
        let mut source = started();
        let unmodified = LegacyProgram::from_json(&content()["events"].to_string()).unwrap();
        let mut vm = LegacyVm::new(26288);
        let error = vm
            .advance(&unmodified, &mut || source.state.rng.next_rand())
            .unwrap_err();
        assert_eq!(vm.program_counter, 0);
        source.state.vm = Some(vm);
        source.state.turn_in_progress = true;
        source.block("event_decode", error, Value::Null);
        source
            .state
            .blockers
            .push("unresolved_custom_blocker".into());
        let old = source.save();
        let mut target = started();
        assert!(target.restore_legacy_save(&old).ok);
        assert_eq!(target.state.phase, "blocked");
        assert_eq!(target.state.pending, source.state.pending);
        assert_eq!(target.state.vm, source.state.vm);
        assert_eq!(target.state.rng, source.state.rng);
        assert_eq!(target.state.blockers, source.state.blockers);
        assert!(!target.can_native_save());
        assert!(target.export_native_save().is_err());
        assert_eq!(source.save(), old);
    }
    #[test]
    fn legacy_active_type_two_fortune_replays_answers_with_repaired_tables() {
        let mut source = started();
        let mut record: FortuneRecord = serde_json::from_value(
            source.questionnaires.as_ref().unwrap()["fortune"]["records"][38].clone(),
        )
        .unwrap();
        record.raw_scores.clear();
        for question in &mut record.questions {
            question.scores = vec![0; question.options.len()];
        }
        record.runtime_compatible = true;
        let mut game = FortuneGame::new(record).unwrap();
        while game.phase == FortunePhase::Question {
            game.answer(0).unwrap();
        }
        source.state.phase = "event".into();
        source.state.pending = Some(json!({"kind":"fortune"}));
        source.state.host_activity = Some(HostActivity::Fortune { game: game.clone() });
        let old = source.save();
        let mut target = started();
        assert!(target.restore_legacy_save(&old).ok);
        let Some(HostActivity::Fortune { game: actual }) = &target.state.host_activity else {
            panic!("missing migrated questionnaire")
        };
        let mut expected = FortuneGame::new(
            serde_json::from_value(
                source.questionnaires.as_ref().unwrap()["fortune"]["records"][38].clone(),
            )
            .unwrap(),
        )
        .unwrap();
        for &answer in &game.answers {
            expected.answer(answer).unwrap();
        }
        assert_eq!(actual, &expected);
        assert_eq!(target.state.rng, source.state.rng);
        assert_eq!(source.save(), old);
    }

    #[test]
    fn native_save_matches_original_x86_save_load_vectors() {
        let vectors: Value = serde_json::from_str(include_str!(
            "../../../../tests/fixtures/original-save.json"
        ))
        .unwrap();
        fn unhex(s: &str) -> Vec<u8> {
            (0..s.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
                .collect()
        }
        for case in vectors["cases"].as_array().unwrap() {
            let name = case["name"].as_str().unwrap();
            let bytes = unhex(case["bytesHex"].as_str().unwrap());
            let mut session = started();
            session.state.rng = ReplayRng::new(case["rngBefore"].as_u64().unwrap());
            let preview = session
                .validate_native_save(&bytes)
                .unwrap_or_else(|e| panic!("{name}: {e:?}"));
            let response = session.restore_native_save(&bytes);
            assert!(response.ok, "{name}: {:?}", response.error);
            let after = &case["afterLoad"];
            assert_eq!(
                session.state.rng.state as u64,
                case["rngAfter"].as_u64().unwrap(),
                "{name} RNG state"
            );
            assert_eq!(
                session.state.rng.draws,
                after["rngDraws"].as_u64().unwrap(),
                "{name} RNG draws"
            );
            assert_eq!(
                json!(session.state.map_decorations.as_ref().unwrap().delays_ms),
                after["mapLoads"][0]["delaysMs"],
                "{name} decoration clocks"
            );
            assert_eq!(
                &session.state.legacy_player.as_ref().unwrap().bytes()[..124],
                unhex(after["playerHex"].as_str().unwrap()),
                "{name} player globals"
            );
            assert_eq!(
                &session.state.legacy_player.as_ref().unwrap().bytes()[0x90..],
                unhex(after["skillsHex"].as_str().unwrap()),
                "{name} skills"
            );
            assert_eq!(
                json!(session.ending_history()),
                after["lifeHistory"],
                "{name} life history"
            );
            assert_eq!(
                session.state.map_id.as_deref(),
                case["input"]["position"]["mapId"].as_str(),
                "{name} map"
            );
            assert_eq!(
                session.state.map_facing.map(u64::from),
                after["facing"].as_u64(),
                "{name} facing"
            );
            assert_eq!(json!(preview.camera), after["camera"], "{name} camera");
            assert!(
                session
                    .state
                    .battle_persistent
                    .as_ref()
                    .unwrap()
                    .cards
                    .is_empty()
            );
            let exported = session
                .export_native_save_with_camera(preview.camera)
                .unwrap_or_else(|e| panic!("{name} export: {e:?}"));
            let differences = bytes
                .iter()
                .zip(&exported)
                .enumerate()
                .filter(|(_, (a, b))| a != b)
                .take(30)
                .map(|(i, (a, b))| format!("{i:x}:{a:x}->{b:x}"))
                .collect::<Vec<_>>();
            assert!(
                differences.is_empty(),
                "{name} full 7980-byte native roundtrip: {differences:?}"
            );
        }
    }
    #[test]
    fn native_name_padding_and_spaces_are_lossless_and_bad_gbk_is_atomic() {
        let mut s = started();
        let mut bytes = s.export_native_save().unwrap();
        bytes[0x54..0x60].copy_from_slice(b"A\0long-name!");
        assert!(s.restore_native_save(&bytes).ok);
        assert_eq!(
            &s.export_native_save().unwrap()[0x54..0x60],
            &bytes[0x54..0x60]
        );
        s.state.player.as_mut().unwrap().name = "   ".into();
        let spaces = s.export_native_save().unwrap();
        assert_eq!(s.validate_native_save(&spaces).unwrap().name, "   ");
        let before = s.save();
        let mut bad = spaces.clone();
        bad[0x54..0x60].fill(0);
        bad[0x54] = 0x81;
        bad[0x55] = 0x30;
        assert!(!s.restore_native_save(&bad).ok);
        assert_eq!(s.save(), before);
        bad[0x54..0x60].fill(b'A');
        assert!(!s.restore_native_save(&bad).ok);
        assert_eq!(s.save(), before);
        bad[0x54..0x60].copy_from_slice(b"ABCDEFGHIJK\0");
        assert_eq!(s.validate_native_save(&bad).unwrap().name, "ABCDEFGHIJK");
        for name in ["ABCDEFGHIJKL", "😀"] {
            s.state.player.as_mut().unwrap().name = name.into();
            assert!(s.export_native_save().is_err());
        }
    }
}
