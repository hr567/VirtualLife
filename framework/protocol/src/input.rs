use super::*;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum UiAction {
    MainMenu,
    NewProfile,
    StartGame,
    OpenSaves,
    Save,
    Load,
    SelectSave(usize),
    ActivateSaveSlot(usize),
    Import(usize),
    Export(usize),
    ExportCurrent,
    RetrySaves,
    RestoreLegacy,
    RestoreLegacyAutosave,
    ConfirmSave,
    CancelSave,
    Options,
    MainOptions,
    SetLengthPreset(u16),
    SetGraphicsStyle(GraphicsStyle),
    OpenHelp,
    OpenManual,
    OpenMission,
    ConfirmName,
    CancelName,
    RequestExit {
        application: bool,
    },
    ConfirmExit,
    CancelExit,
    MapOverview,
    Back,
    SetField {
        field: String,
        value: Value,
    },
    /// Resolve a relationship row after this poll's keyboard selection.
    RelationshipAnswerClick {
        index: usize,
        double: bool,
    },
    AdjustAllocation {
        field: String,
        delta: i32,
    },
    AutoAllocate,
    ConfirmAllocation,
    SetVolume(i32),
    SetVolumeAt {
        level: i32,
        pixel: i32,
    },
    EditName,
    AdvancePresentation,
    /// Native chosen dice first present their release artwork, then submit.
    ChooseDie {
        value: u8,
        release: Option<(i32, i32)>,
    },
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Action {
    Noop,
    Game(Value),
    Ui(UiAction),
}

/// Geometry used by the original percentage-based vertical scrollbar.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NativeScroll {
    pub item_count: u32,
    pub visible_items: u32,
    pub top_button_height: u32,
    /// Status lists map held pixels directly to rows, unlike the percentage scrollbar.
    #[serde(default)]
    pub pixel_step: Option<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SceneControl {
    pub id: String,
    pub label: String,
    pub bounds: Rect,
    pub action: Action,
    pub enabled: bool,
    /// Stationary final-battle cards still draw hover while selection is disabled.
    /// This never grants press, held-button, release, touch or keyboard input.
    #[serde(default)]
    pub hover_when_disabled: bool,
    pub z: i32,
    pub keys: Vec<String>,
    pub on_press: Option<Action>,
    pub on_release: Option<Action>,
    pub on_hover: Option<Action>,
    pub on_leave: Option<Action>,
    /// Native desktop buttons test the release position, including both endpoints.
    /// Browser-only controls and touch contacts retain press ownership.
    #[serde(default)]
    pub native_mouse: bool,
    /// Explicit native held-button polling, including a press begun in an earlier scene.
    #[serde(default)]
    pub native_held: bool,
    /// Keep the pointer region available to touch without enabling mouse interaction.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub touch_only: bool,
    /// Original save lists have a wider double-click region than their selection region.
    #[serde(default)]
    pub double_click_bounds: Option<Rect>,
    /// Some native lists select on one release and activate on a double release.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_double_click: Option<Action>,
    /// Hold on the track to update the action's scroll and scrollPercent fields.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_scroll: Option<NativeScroll>,
}
