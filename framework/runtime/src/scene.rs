//! Renderer-independent original 640 × 480 scene description.
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};

/// Compare the stored JSON representation without allocating a serialized string.
/// In particular, preserve the sign of floating-point zero in cached snapshots.
pub(crate) fn same_json_representation(old: &Value, new: &Value) -> bool {
    match (old, new) {
        (Value::Number(old), Value::Number(new)) if old.is_f64() && new.is_f64() => {
            old.as_f64().unwrap().to_bits() == new.as_f64().unwrap().to_bits()
        }
        (Value::Array(old), Value::Array(new)) => {
            old.len() == new.len()
                && old
                    .iter()
                    .zip(new)
                    .all(|(a, b)| same_json_representation(a, b))
        }
        (Value::Object(old), Value::Object(new)) => {
            old.len() == new.len()
                && old.iter().zip(new).all(|((a_key, a), (b_key, b))| {
                    a_key == b_key && same_json_representation(a, b)
                })
        }
        _ => old == new,
    }
}

pub use virtual_life_protocol::*;
pub(crate) const RELATIONSHIP_EXIT_BOUNDS: Rect = Rect {
    x: 519,
    y: 292,
    width: 62,
    height: 62,
};
pub(crate) const REINCARNATION_BUTTONS: [&str; 2] = ["ending-choice-0", "ending-choice-1"];
pub(crate) const REINCARNATION_CURSOR: &str = "ending-cursor";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Screen {
    #[default]
    Menu,
    Profile,
    Game,
    Options,
    Saves,
    MapOverview,
    MainOptions,
    Help,
    ExitConfirm,
    Exited,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct SuspendedSystemBack {
    pub(crate) elapsed: u64,
    pub(crate) frames: [u32; 2],
    pub(crate) first: bool,
    pub(crate) suspended_at: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PresentationState {
    #[serde(skip)]
    pub graphics_style: GraphicsStyle,
    #[serde(skip)]
    pub saves: SaveMenuState,
    pub screen: Screen,
    pub time_ms: u64,
    pub scene_ms: u64,
    pub hover: Option<String>,
    pub pressed: Option<String>,
    pub pointer: (i32, i32),
    pub camera: (i32, i32),
    pub profile: Value,
    pub allocations: Value,
    pub volume: u8,
    pub runtime: PresentationRuntime,
}
impl Default for PresentationState {
    fn default() -> Self {
        Self {
            graphics_style: GraphicsStyle::Original,
            saves: SaveMenuState::default(),
            screen: Screen::Menu,
            time_ms: 0,
            scene_ms: 0,
            hover: None,
            pressed: None,
            pointer: (-1, -1),
            camera: (0, 0),
            profile: json!({"name":"","sex":"male","birthMonth":1,"birthDay":1,"bloodType":"A"}),
            allocations: json!({"intelligence":0,"morality":0,"charm":0,"stamina":0}),
            volume: 50,
            runtime: PresentationRuntime::default(),
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SaveListState {
    #[default]
    Loading,
    Ready,
    Unavailable,
}
#[derive(Clone, Debug)]
pub struct SaveMenuState {
    pub parent_return: Screen,
    pub selected: usize,
    pub slots: Value,
    pub list: SaveListState,
    pub busy: bool,
    pub confirm: bool,
    pub can_save: bool,
    pub mode: NativeSaveMode,
    pub legacy: Value,
    pub legacy_autosave: Value,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NativeSaveMode {
    Save,
    #[default]
    Load,
}
impl Default for SaveMenuState {
    fn default() -> Self {
        Self {
            parent_return: Screen::Menu,
            selected: 0,
            slots: Value::Null,
            list: SaveListState::Loading,
            busy: false,
            confirm: false,
            can_save: false,
            mode: NativeSaveMode::Load,
            legacy: Value::Null,
            legacy_autosave: Value::Null,
        }
    }
}
#[derive(Clone, Debug, Default)]
pub(crate) struct MissionInput {
    pub point: Option<(i32, i32)>,
    pub key_confirm: bool,
    pub mouse_release: bool,
    pub requested: bool,
    pub return_poll: bool,
    #[cfg(feature = "device-input")]
    pub released_control: Option<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct MainMenuHoverAudio {
    pub(crate) button: String,
    pub(crate) entered: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct NewGameGuideInput {
    pub(crate) key_confirm: bool,
    pub(crate) mouse_release: bool,
    pub(crate) requested: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct MapHudInput {
    pub hovered: Option<usize>,
    pub pressed: Option<usize>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PresentationRuntime {
    pub frame_number: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub travel_return_camera: Option<(i32, i32)>,
    /// N1 draws the old selection before polling directions and flipping.
    #[serde(skip)]
    pub n1_choice_arrow_row: Option<usize>,
    /// Last successfully composed final-combat front. A terminal cue takes
    /// ownership of it; ordinary restores start by submitting a fresh front.
    #[serde(skip)]
    pub final_battle_front: Option<SceneFrame>,
    /// Raw current mouse sample; action eligibility is unrelated to cursor art.
    #[serde(skip)]
    pub mouse_left_down: bool,
    #[serde(skip)]
    pub hammer_strike_held: bool,
    #[serde(skip)]
    pub(crate) motion_hud: MapHudInput,
    #[serde(skip)]
    pub(crate) main_menu_hover_audio: Option<MainMenuHoverAudio>,
    #[serde(skip)]
    pub(crate) profile_hover_audio: std::collections::BTreeMap<String, bool>,
    #[serde(skip)]
    pub(crate) profile_field_buttons: Vec<String>,
    #[serde(skip)]
    pub(crate) new_game_guide_input: NewGameGuideInput,
    #[serde(skip)]
    pub(crate) competition_return_release: bool,
    #[serde(skip)]
    pub(crate) competition_rank_submitted: bool,
    #[serde(skip)]
    pub(crate) mission_input: MissionInput,
    #[serde(skip)]
    pub(crate) mission_open_release: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) housing_preview_tracks: Option<HousingPreviewTracks>,
    #[serde(skip)]
    pub(crate) allocation_held: Option<String>,
    #[serde(skip)]
    pub(crate) allocation_release: Option<String>,
    #[serde(skip)]
    pub(crate) stat_shop_growth: Option<StatShopGrowth>,
    #[serde(skip)]
    pub(crate) furniture_growth: Option<StatShopGrowth>,
    /// The battle button draws its pressed image on the release iteration,
    /// even when the gameplay guards reject the attack.
    #[serde(skip)]
    pub battle_button_release_frame: Option<u64>,
    pub map: MapAnimationState,
    /// Native terrain surfaces retain their construction indices until eviction.
    /// Decoded resource residency and the current display palette are separate.
    #[serde(default)]
    pub terrain: MapTerrainState,
    /// The slot surfaces keep the map palette from before their first redraw.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) spirit_slot_palette: Option<BitmapPalette>,
    pub animations: std::collections::BTreeMap<String, AnimationClock>,
    /// The shop's previous shelf poll records a slot, shared by all categories.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) item_shop_hover_x: Option<i32>,
    /// Keep the property preview from ticking on its entry frame.
    #[serde(skip)]
    pub(crate) status_preview_entry_poll: bool,
    /// 00427550 constructs fifty actor instances and two shared reveal objects.
    /// Their dormant frame/deadline state survives direction and round changes.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub tracking_actor_clocks: std::collections::BTreeMap<String, AnimationClock>,
    /// The native idle loop checks completion before updating/drawing its actors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tracking_idle_finished_before_draw: Option<(usize, u8)>,
    pub previous_snapshot: Value,
    pub one_shots: Vec<SceneSound>,
    /// 0041EA10 owns both buffers across appearance, description and die help.
    /// Finished buffers remain recorded until the whole encounter releases them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spirit_audio: Option<SpiritEncounterAudio>,
    /// 00423780 retains its three buffers across rank, salary and mastery.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payroll_audio: Option<PayrollAudio>,
    /// A configured real device owns native buffer lifetimes. This is process
    /// state, never a saved-game or deterministic playback setting.
    #[serde(skip)]
    pub device_audio: bool,
    /// Explicit device failure bypasses native audio waits. A suspended device
    /// and the deterministic model clock are separate states.
    #[serde(skip)]
    pub audio_disabled: bool,
    pub last_key: String,
    /// Read-only compatibility for old web saves. Live movement belongs to the
    /// ordered sequence; presentation migrates this field before advancing it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<MotionSequence>,
    pub tracking_round: i32,
    pub tracking_transformed: bool,
    /// The actor surfaces submitted before this iteration's movement and flags.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tracking_actor_frame: Option<TrackingActorFrame>,
    pub competition_answer: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) competition_arrival_pointer: Option<CompetitionPointerSample>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) competition_map_draw: Option<CompetitionMapDraw>,
    pub options_elapsed: u64,
    pub options_frames: [u32; 2],
    pub options_first: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) suspended_system_back: Option<SuspendedSystemBack>,
    /// Original slider retains its exact thumb pixel until the panel is rebuilt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_thumb_pixel: Option<i32>,
    pub overview_elapsed: u64,
    pub overview_frame: u32,
    #[serde(default)]
    pub overview_first: bool,
    pub pattern: PatternAnimationState,
    pub preload_key: String,
    pub preload_resources: Vec<String>,
    #[serde(default)]
    pub sequence: Option<NativeSequence>,
    #[serde(default)]
    pub background: BackgroundAnimationState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) n1_surfaces: Option<N1Surfaces>,
    #[serde(default)]
    pub event_map_frame: Option<SceneFrame>,
    /// Native map music stops at the final tile until the turn returns to map.
    #[serde(default)]
    pub map_music_stopped: bool,
    /// Monotonic native map-buffer lifetime, including same-map reloads.
    #[serde(default)]
    pub map_music_generation: u64,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct BackgroundAnimationState {
    pub key: String,
    pub frame: u32,
    pub started: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct N1Surfaces {
    pub(crate) installed: BitmapPalette,
    pub(crate) portraits: [Option<BitmapPalette>; 2],
    pub(crate) background: Option<BitmapPalette>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NativeSequence {
    pub snapshot: Value,
    pub cues: std::collections::VecDeque<NativeCue>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct NativeCue {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub final_ending: Option<FinalBattleEnding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<MotionSequence>,
    pub scene: Value,
    pub data: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub n1_surfaces: Option<N1Surfaces>,
    pub frame: u32,
    pub elapsed_ms: u64,
    pub started: bool,
    pub serial: u64,
    /// The cursor of a native event-owned buffer, independent of notice time.
    /// Old web saves have only elapsed_ms and acquire this state on resume.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio: Option<NativeCueAudio>,
    /// The audible map state at this point, before later domain work settles.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map_music_stopped: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map_music_generation: Option<u64>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct NativeCueAudio {
    pub position_ms: u64,
    pub finished: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FinalBattleEnding {
    pub front: SceneFrame,
    pub back: Option<SceneFrame>,
    pub pointer: (i32, i32),
    pub hover: Option<String>,
    #[serde(default)]
    pub left_down: bool,
    #[serde(default)]
    pub attack_released: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PayrollBufferAudio {
    pub position_ms: u64,
    pub finished: bool,
    /// Deterministic playback never consumes saved device feedback.
    pub model_position_ms: u64,
    /// Changes only when a completed buffer receives a new explicit Play.
    pub serial: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PayrollAudio {
    pub owner_serial: u64,
    pub cue_serial: u64,
    pub phase: u8,
    pub levelup: Option<PayrollBufferAudio>,
    pub demotion: Option<PayrollBufferAudio>,
    pub money: Option<PayrollBufferAudio>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SpiritEncounterAudio {
    pub attachment_index: usize,
    pub serial: u64,
    pub appearance: NativeCueAudio,
    /// None means the description has not started, not that its buffer ended.
    pub description: Option<NativeCueAudio>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PatternAnimationState {
    pub key: String,
    pub elapsed: u64,
    pub counter: u8,
    pub x: i32,
    pub y: i32,
    pub direction: i32,
}
impl Default for PatternAnimationState {
    fn default() -> Self {
        Self {
            key: String::new(),
            elapsed: 0,
            counter: 0,
            x: 0,
            y: 0,
            direction: 1,
        }
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MotionSequence {
    pub snapshot: Value,
    pub frames: Vec<MotionPose>,
    pub cursor: usize,
    pub started: bool,
    pub next_pending: bool,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MotionPose {
    pub actor_resource: Option<String>,
    pub actor_position: Option<(i32, i32)>,
    pub actor_frame: u32,
    pub die: Option<(String, u32)>,
    pub facing: u8,
    pub walking: bool,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AnimationClock {
    pub resource: String,
    pub frame: u32,
    pub elapsed_ms: u64,
    pub initial: bool,
    pub finished: bool,
}
pub(crate) const N1_DIALOGUE_FIRST_FRONT: u32 = 0x0040b55e;
pub(crate) const N1_CHOICE_FIRST_FRONT: u32 = 0x0040b8ea;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub(crate) struct CompetitionPointerSample {
    pub point: (i32, i32),
    pub held: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum CompetitionMapDraw {
    Entry(u64),
    Balloon(u64),
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub(crate) struct HousingPreviewClock {
    pub frame: u32,
    pub last_tick: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct HousingPreviewTracks {
    pub scope: String,
    pub frames: [Option<HousingPreviewClock>; 4],
}

#[derive(Clone, Debug)]
pub(crate) struct StatShopGrowth {
    pub index: i32,
    pub group: usize,
    pub digits: Vec<u8>,
    pub shown: i32,
    pub submission: u32,
    pub rendered: bool,
    pub step: StatShopGrowthStep,
}
#[derive(Clone, Copy, Debug)]
pub(crate) enum StatShopGrowthStep {
    Effect { frame: u32, elapsed_ms: u64 },
    Overlap,
    Flight { digit: usize, x: i32, y: i32 },
    Complete,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TrackingActorFrame {
    pub round: u8,
    pub revealed_target: usize,
    pub phase: String,
    pub draw_phase: String,
    pub before: [virtual_life_core::minigames::TrackingObject; 5],
    pub after: [virtual_life_core::minigames::TrackingObject; 5],
    pub transformed: bool,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MapAnimationState {
    pub map_id: String,
    pub load_serial: i64,
    pub clock: u64,
    #[serde(default)]
    pub last_draw_clock: Option<u64>,
    #[serde(deserialize_with = "deserialize_map_decorations")]
    pub decorations: Vec<MapDecoration>,
    pub cycles: Vec<PaletteCycle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) spirit_animations: Option<[[MapSpiritAnimation; 4]; 5]>,
    /// Shared animation counters retained for older browser saves.
    #[serde(default)]
    pub spirit_frame: u32,
    #[serde(default)]
    pub spirit_elapsed: u64,
    pub cannon_frame: u32,
    pub cannon_elapsed: u64,
    pub cannon_animating: bool,
}

impl MapAnimationState {
    pub(crate) fn order_decorations(decorations: &mut [MapDecoration]) {
        // Same-layer floaters are loaded in numeric section order.
        decorations.sort_by_key(|item| {
            if item.foreground {
                let number = item
                    .id
                    .rsplit_once('_')
                    .and_then(|(_, number)| number.parse::<usize>().ok());
                (false, number.unwrap_or(usize::MAX))
            } else {
                (true, 0)
            }
        });
    }

    pub(crate) fn spirit_frame(&self, spirit: usize, direction: usize) -> u32 {
        self.spirit_animations
            .as_ref()
            .map_or(self.spirit_frame, |animations| {
                animations[spirit][direction].frame
            })
    }
}

fn deserialize_map_decorations<'de, D: Deserializer<'de>>(
    decoder: D,
) -> Result<Vec<MapDecoration>, D::Error> {
    let mut decorations = Vec::deserialize(decoder)?;
    MapAnimationState::order_decorations(&mut decorations);
    Ok(decorations)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct MapSpiritAnimation {
    pub frame: u32,
    pub last_tick: Option<u64>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapTerrainState {
    pub map_id: String,
    pub load_serial: i64,
    pub slots: [Option<MapTerrainSlot>; 9],
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapTerrainSlot {
    pub row: i32,
    pub column: i32,
    /// Fixed original GDI source-index to destination-index conversion.
    pub index_map: usize,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MapDecoration {
    pub id: String,
    pub resource: String,
    pub position: (i32, i32),
    pub dimensions: (i32, i32),
    pub foreground: bool,
    pub frame: u32,
    pub displayed_frame: u32,
    pub frames: u32,
    pub interval: u64,
    pub repeat: bool,
    pub delay: u64,
    pub last_tick: Option<u64>,
    pub initial: bool,
    pub playing: bool,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PaletteCycle {
    pub first: u8,
    pub last: u8,
    pub kind: u8,
    pub interval: u64,
    pub last_tick: Option<u64>,
    pub position: u8,
    pub direction: i8,
    pub mapping: Vec<u8>,
}
impl PaletteCycle {
    pub(crate) fn due(&self, clock: u64) -> bool {
        self.last_tick
            .is_none_or(|last| clock.saturating_sub(last) > self.interval)
    }
}
pub struct SceneContent<'a> {
    pub manifest: &'a Value,
    pub maps: &'a Value,
    pub rules: &'a Value,
}
/// 004012A0 builds the model prefix from the selected directory.
pub(crate) fn character_animation(rules: &Value, character: usize, facing: usize) -> String {
    let characters = &rules["characters"];
    let directory = characters["directories"][character].as_str().unwrap_or("");
    let suffix = characters["animationSuffixes"][facing]
        .as_str()
        .unwrap_or("");
    let model = directory
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("");
    let suffix = if suffix
        .get(..3)
        .is_some_and(|p| p.eq_ignore_ascii_case("m00"))
    {
        format!("{model}{}", &suffix[3..])
    } else {
        suffix.to_owned()
    };
    format!("{directory}{suffix}")
}

impl SceneContent<'_> {
    pub fn native_ui(&self) -> &Value {
        &self.manifest["_nativeUi"]
    }
    pub fn native_profile(&self) -> &Value {
        &self.manifest["_nativeProfile"]
    }
    pub fn native_housing(&self) -> &Value {
        &self.manifest["_nativeHousing"]
    }
    pub fn native_fortune(&self) -> &Value {
        &self.manifest["_nativeFortune"]
    }
    pub fn native_school(&self) -> &Value {
        &self.manifest["_nativeSchool"]
    }
    pub fn native_allocation(&self) -> &Value {
        &self.manifest["_nativeAllocation"]
    }
    pub fn resolve(&self, path: &str) -> String {
        let path = path.replace('\\', "/").to_lowercase();
        let path = path.trim_start_matches("./");
        // Older web saves used an underscore for these five original backdrops.
        // Resolve that historical typo only at display time, preserving checksums.
        if let Some(number) = path
            .strip_prefix("cd/data/spirit/sen_")
            .and_then(|s| s.strip_suffix(".bmp"))
            && ["01", "02", "03", "04", "05"].contains(&number)
        {
            let original = format!("cd/data/spirit/sen-{number}.bmp");
            if self.manifest["resources"].get(&original).is_some() {
                return original;
            }
        }
        for candidate in [
            path.to_owned(),
            format!("install/{path}"),
            format!("cd/data/{path}"),
            format!("cd/{path}"),
        ] {
            if self.manifest["resources"].get(&candidate).is_some() {
                return candidate;
            }
        }
        path.to_owned()
    }
    pub fn media(&self, resource: &str) -> Value {
        let resource = self.resolve(resource);
        let hash = self.manifest["resources"][&resource]["sha256"]
            .as_str()
            .unwrap_or("");
        let mut media = self.manifest["_objects"]
            .get(hash)
            .map(|object| object["media"].clone())
            .or_else(|| {
                self.manifest["objects"]
                    .as_array()
                    .and_then(|objects| objects.iter().find(|object| object["sha256"] == hash))
                    .map(|o| o["media"].clone())
            })
            .unwrap_or(Value::Null);
        if media.is_object() {
            if media["frameCount"].is_null() {
                media["frameCount"] = media["frames"].clone();
            }
            if media["frameDelayMs"].is_null() {
                let speed = media["speedRaw"].as_u64().unwrap_or(0);
                media["frameDelayMs"] = json!(if media["magic"] == "af11" {
                    (speed * 1000).div_ceil(70)
                } else {
                    speed
                });
            }
        }
        media
    }
}
