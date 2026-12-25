//! Ordered compressed-resource predictions. Decoding and canvas composition stay on demand.
use crate::presentation::{ordinary_cue, ordinary_versus_portrait, rewards};
use crate::scene::{Screen, character_animation};
use serde_json::Value;
use std::collections::HashSet;

struct Planner<'a> {
    manifest: &'a Value,
    maps: &'a Value,
    rules: &'a Value,
    seen: HashSet<String>,
    ordered: Vec<String>,
}
impl Planner<'_> {
    fn add(&mut self, path: &str) {
        if path.is_empty() {
            return;
        }
        let normalized = path.replace('\\', "/").to_lowercase();
        let normalized = normalized.strip_prefix("./").unwrap_or(&normalized);
        for candidate in [
            normalized.to_owned(),
            format!("install/{normalized}"),
            format!("cd/data/{normalized}"),
            format!("cd/{normalized}"),
        ] {
            if self.manifest["resources"].get(&candidate).is_some() {
                if self.seen.insert(candidate.clone()) {
                    self.ordered.push(candidate)
                }
                return;
            }
        }
    }
    fn collect(&mut self, value: &Value) {
        match value {
            Value::String(value) if value.contains('/') || value.contains('\\') => self.add(value),
            Value::Array(values) => {
                for value in values {
                    self.collect(value)
                }
            }
            Value::Object(values) => {
                for value in values.values() {
                    self.collect(value)
                }
            }
            _ => {}
        }
    }
    fn group(&mut self, prefix: &str) {
        let manifest = self.manifest;
        if let Some(resources) = manifest["resources"].as_object() {
            for key in resources.keys() {
                if key.starts_with(prefix) {
                    self.add(key)
                }
            }
        }
    }
    fn map(&mut self, id: &str) {
        let maps = self.maps;
        if let Some(map) = maps["maps"]
            .as_array()
            .and_then(|maps| maps.iter().find(|map| map["id"] == id))
        {
            self.map_art(map)
        }
    }
    fn map_art(&mut self, map: &Value) {
        if let Some(tiles) = map["backgroundTiles"].as_array() {
            for tile in tiles {
                self.add(tile["resourceId"].as_str().unwrap_or(""));
            }
        }
        let source = map["sourceResource"].as_str().unwrap_or("");
        let directory = source.rsplit_once('/').map(|(dir, _)| dir).unwrap_or("");
        if let Some(sections) = map["legacySections"].as_object() {
            for (name, fields) in sections {
                if ["Spirit_", "Floater_"].iter().any(|prefix| {
                    name.strip_prefix(*prefix).is_some_and(|index| {
                        !index.is_empty() && index.bytes().all(|b| b.is_ascii_digit())
                    })
                }) && let Some(file) = fields["File"].as_str()
                {
                    self.add(&format!(
                        "{directory}/{}",
                        file.replace('\\', "/").to_lowercase()
                    ));
                }
            }
        }
    }
    fn character(&mut self, index: usize) {
        let rules = self.rules;
        let characters = &rules["characters"];
        if let Some(suffixes) = characters["animationSuffixes"].as_array() {
            for facing in 0..suffixes.len() {
                self.add(&character_animation(rules, index, facing));
            }
        }
        if let Some(portrait) = characters["portraits"][index].as_str() {
            self.add(portrait)
        }
    }
    // The ordinary battle constructor selects these resources before combat.
    // On the map only predict known participants. Never sample the gameplay RNG.
    fn battle(&mut self, snapshot: &Value, active: bool) {
        let r = &self.rules["battle"]["rendering"];
        let life = &snapshot["life"];
        let predicted;
        let state = if active {
            &snapshot["pending"]["state"]
        } else {
            let sex = usize::from(snapshot["player"]["sex"] == "female");
            let stage = number(life, "stage", 2);
            let career = number(life, "profession", -1);
            let class = if career < 0 {
                25 + stage.min(5)
            } else {
                career
            };
            predicted = serde_json::json!({"input":{"sex":sex,"stage":stage,"career":career},"playerClass":class});
            &predicted
        };
        let input = &state["input"];
        let sex = number(input, "sex", 0).max(0) as usize;
        let stage = number(input, "stage", 2);
        let career = number(input, "career", -1);
        let class = number(state, "playerClass", 0).max(0) as usize;
        let sounds = &r["sounds"];
        for path in [
            "install/public/mouse01.bmp",
            "install/font/ascfont.16",
            "install/font/stdfont.16",
            crate::assets::UI_FONT_RESOURCE,
        ] {
            self.add(path);
        }
        let first = number(&snapshot["battlePersistent"], "visits", 0) == 0;
        if active {
            let background = number(state, "background", 0).max(0) as usize;
            self.collect(&r["backgrounds"][background]);
            self.collect(&r["backgroundOverlays"][background]);
        }
        for meta in [
            &r["versusDoors"],
            &r["versusPlayerPortraits"][sex][ordinary_versus_portrait(state)],
            &r["actors"][sex][class][0],
            &sounds["closeDoor"],
            &sounds["music"],
        ] {
            self.collect(meta);
        }
        // A specific combat mission overrides even the fixed school opponent.
        // Once the battle exists its selected enemy is authoritative.
        let mission = &snapshot["activeCondition"]["setup"]["mission"];
        let enemy = match (number(mission, "kind", -1), number(mission, "target", -1)) {
            _ if active => state["enemy"].as_u64(),
            (2, target @ 2..=16) => Some((target - 2) as u64),
            _ if stage == 2 => Some(0),
            _ => None,
        };
        if let Some(enemy) = enemy.map(|v| v as usize) {
            for meta in [
                &r["versusEnemyPortraits"][enemy],
                &r["enemyActors"][enemy],
                &r["enemyPortraits"][enemy],
                &r["enemyStrongEffects"][enemy],
                &sounds["enemyAttack"][enemy],
                &sounds["enemyDefence"][enemy],
                &sounds["enemyDamage"][enemy],
            ] {
                self.collect(meta);
            }
        }
        if first {
            self.collect(&r["effectOverlays"]);
        }
        for key in [
            "panels",
            "cards",
            "selectedCards",
            "timeDigits",
            "healthBar",
            "hpDigits",
            "attackButton",
            "playerCardFlips",
            "enemyCardFlips",
            "healthFlares",
            "cross",
            "words",
        ] {
            self.collect(&r[key]);
        }
        self.collect(if stage < 5 || career < 0 {
            &r["studentPortraits"][sex][stage.clamp(0, 4) as usize]
        } else {
            &r["careerPortraits"][sex][career as usize]
        });
        for key in [
            "card",
            "showCards",
            "cardSelect",
            "cardCombo",
            "cooldownReady",
            "shield",
        ] {
            self.collect(&sounds[key]);
        }
        for cue in ["playerWeak", "playerStrong", "playerHit", "playerLoss"] {
            self.add(ordinary_cue(state, sounds, cue));
        }
        self.collect(&r["actors"][sex][class]);
        self.collect(&r["playerStrongEffects"][sex][class]);
        for key in [
            "cardCombo",
            "elementEffects",
            "godEffects",
            "shields",
            "bonus",
        ] {
            self.collect(&r[key]);
        }
        self.add("install/public/bonus/bonus.wav");
        self.add(rewards::SKILL);
        if active {
            // Includes retained layers and all ten help tracks on restored battles.
            self.collect(state);
        } else if first {
            // The backdrop is rolled only at entry. Cover all nine first-battle choices.
            self.collect(&r["backgrounds"]);
            self.collect(&r["backgroundOverlays"]);
        }
    }
}
fn number(v: &Value, key: &str, default: i64) -> i64 {
    v[key].as_i64().unwrap_or(default)
}
fn string<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}
fn stage(rules: &Value, id: i64) -> Option<&Value> {
    rules["stages"]
        .as_array()?
        .iter()
        .find(|value| value["id"] == id)
}

/// Returns only resolvable manifest resource IDs, in likely-use order with no duplicates.
/// The browser service controls foreground priority, two background requests and pause conditions.
pub fn plan(
    manifest: &Value,
    maps: &Value,
    rules: &Value,
    snapshot: &Value,
    screen: Screen,
) -> Vec<String> {
    let mut p = Planner {
        manifest,
        maps,
        rules,
        seen: HashSet::new(),
        ordered: Vec::new(),
    };
    p.add("install/bmp/pm0301.bmp");
    if matches!(screen, Screen::Menu | Screen::Profile) {
        p.map("park");
    }
    let pending = &snapshot["pending"];
    let state = &pending["state"];
    p.collect(&snapshot["scene"]);
    let ordinary = pending["kind"] == "battle" && pending["game"] == "ordinary";
    if !ordinary {
        p.collect(state);
    }
    match string(pending, "kind") {
        "minigame" => {
            let directory = match string(pending, "game") {
                "tracking" => "gbs",
                "hammer" => "hammer",
                "fist" => "fistgame",
                "gas" => "gas",
                "fire" => "fire",
                "firebee" => "firebee",
                "spiritSlots" => "spirit",
                _ => "",
            };
            if !directory.is_empty() {
                p.group(&format!("install/{directory}/"));
            }
            p.group("install/public/bonus/");
            p.group("install/sound/gb/");
        }
        "battle" if ordinary => p.battle(snapshot, true),
        "battle" if string(pending, "game") == "final" => {
            p.collect(&rules["finalBattle"]["openingVideo"]);
            p.collect(&rules["finalBattle"]["openingAudio"]);
            p.collect(&rules["finalBattle"]);
        }
        "ending" => {
            p.collect(&rules["endingSummary"]["music"]);
            let epilogue = &rules["epilogue"];
            for key in ["movie", "outro", "lossOutro", "music", "credits", "choice"] {
                p.collect(&epilogue[key]);
            }
            p.collect(
                &epilogue["narration"][usize::from(state["victory"].as_bool().unwrap_or(false))],
            );
        }
        "competition" => p.collect(&rules["competition"]),
        "relationship" => {
            p.group("install/pm0l/");
            p.add("install/public/button/exita.flc");
            p.add("sound/music/n2love.wav");
            p.collect(&rules["relationships"]);
        }
        "inventory" => {
            p.collect(&rules["inventory"]["rendering"]);
            if let Some(entries) = state["entries"].as_array() {
                for entry in entries {
                    let id = number(entry, "id", -1);
                    if id >= 0 {
                        p.collect(
                            &rules["inventory"][string(state, "tab")][id as usize]["animation"],
                        );
                    }
                }
            }
        }
        "status" => match string(state, "page") {
            "house" => {
                let housing = &pending["housing"];
                if let Some(styles) = rules["statusRendering"]["house"]["styles"].as_array()
                    && let Some(style) = styles
                        .iter()
                        .find(|style| style["style"] == housing["style"])
                {
                    p.collect(style)
                }
                p.collect(&rules["statusRendering"]["house"]["sound"]);
            }
            "investment" | "skills" | "careerHistory" => {
                p.collect(&rules["statusRendering"][string(state, "page")])
            }
            _ => {}
        },
        _ => {}
    }
    if rewards::is_mission_dialogue(snapshot) {
        for path in [
            rewards::MISSION,
            rewards::PICTURE,
            rewards::SPY,
            rewards::PANEL,
        ] {
            p.add(path);
        }
    }
    p.map(snapshot["mapId"].as_str().unwrap_or("park"));
    let life = &snapshot["life"];
    let current_stage = number(life, "stage", 2);
    let current = stage(rules, current_stage);
    if let Some(current) = current {
        p.add(string(current, "musicPath"));
    }
    let female = if string(&snapshot["player"], "sex") == "female" {
        31
    } else {
        0
    };
    let profession = number(life, "profession", -1);
    let character =
        (female + current_stage + if profession == -1 { 0 } else { profession }).max(0) as usize;
    p.character(character);
    if snapshot["player"].is_null() {
        p.character((31 + current_stage).max(0) as usize);
    }
    if !snapshot["spirits"].is_null()
        && current_stage != 2
        && !life["traveling"].as_bool().unwrap_or(false)
        && let Some(age) = [1, 1, 1, 2, 2, 4, 3].get(current_stage.max(0) as usize)
    {
        for spirit in ["xr", "dl", "sa", "fd", "yb"] {
            for direction in ["3a", "3b", "3c", "3d"] {
                p.add(&format!("spirit/{age}{spirit}{direction}.flc"));
            }
        }
    }
    for index in 1..=5 {
        p.add(&format!("install/bmp/pm020{index}.bmp"));
    }
    p.group("install/bmp/pm06a");
    p.group("install/ani/pm06a");
    for index in 1..=8 {
        p.add(&format!("install/bmp/zhan0{index}.bmp"));
    }
    for path in [
        "install/bmp/frame.bmp",
        "install/bmp/talk.bmp",
        "install/ani/3.flc",
    ] {
        p.add(path)
    }
    if screen == Screen::Game && !life.is_null() {
        if pending.is_null() || pending["kind"] == "dialogue" {
            p.battle(snapshot, false);
        }
        p.add(rewards::SKILL);
        if let Some(skills) = life["skills"].as_array() {
            for (id, level) in skills.iter().take(25).enumerate() {
                if level.as_i64().unwrap_or(0) > 0 {
                    p.add(&character_animation(rules, female as usize + 6 + id, 0));
                }
            }
        }
    }
    p.collect(&rules["inventory"]["rendering"]);
    p.collect(&rules["optionsRendering"]);
    let status = &rules["statusRendering"];
    let portrait = number(
        &snapshot["statusOverview"],
        "portraitIndex",
        character as i64,
    )
    .max(0) as usize;
    for key in [
        "background",
        "hpLabel",
        "hpFrame",
        "hpFill",
        "back",
        "buttons",
        "disabledButtons",
    ] {
        p.collect(&status[key]);
    }
    p.collect(&status["portraits"][portrait]);
    if let Some(current) = current {
        let turns = number(current, "stageTurns", 0);
        if !life.is_null() && turns > 0 && turns - number(life, "stageTurn", 0) <= 5 {
            let next: &[i64] = match current_stage {
                0 => &[1],
                1 => &[2],
                2 => &[3],
                3 => &[4, 5, 6],
                4 => &[6],
                _ => &[],
            };
            for &id in next {
                if let Some(next) = stage(rules, id) {
                    let source = format!("cd/data/{}.mmi", string(next, "mapPath"));
                    if let Some(next_map) = maps["maps"]
                        .as_array()
                        .and_then(|maps| maps.iter().find(|map| map["sourceResource"] == source))
                    {
                        p.map_art(next_map)
                    }
                    p.add(string(next, "musicPath"));
                    p.character((female + id).max(0) as usize);
                }
            }
        }
    }
    // The small minigame groups follow the current scene and likely encounters.
    for directory in [
        "gbs",
        "hammer",
        "fistgame",
        "gas",
        "fire",
        "firebee",
        "public/bonus",
    ] {
        p.group(&format!("install/{directory}/"));
    }
    p.group("install/sound/gb/");
    p.ordered
}

#[cfg(all(test, framework_regression))]
crate::regression!("prefetch");
