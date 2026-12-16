use std::{cell::RefCell, collections::VecDeque, rc::Rc};

use bevy::prelude::*;
use js_sys::{Function, Reflect, Uint8Array};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use virtual_life_app::{PlatformEvent, PlatformEvents, PlatformRequests};
use wasm_bindgen::{JsCast, prelude::*};

#[wasm_bindgen(module = "/../../web/platform.js")]
extern "C" {
    #[wasm_bindgen(js_name = createPlatform, catch)]
    fn create_platform(callback: &Function) -> Result<JsValue, JsValue>;
}

/// JS handles intentionally remain on the browser thread, outside Send resources.
struct BrowserPlatform {
    handle: JsValue,
    incoming: Rc<RefCell<VecDeque<PlatformEvent>>>,
    _callback: Closure<dyn FnMut(JsValue)>,
}

#[derive(Deserialize)]
struct EventMetadata {
    id: u32,
    operation: String,
    value: Value,
    error: Option<String>,
}

impl BrowserPlatform {
    fn new() -> Result<Self, JsValue> {
        let incoming = Rc::new(RefCell::new(VecDeque::new()));
        let received = incoming.clone();
        let callback = Closure::<dyn FnMut(JsValue)>::new(move |event: JsValue| {
            // Deserialize only metadata; binary bytes never travel through JSON.
            let metadata = js_sys::Object::new();
            for field in ["id", "operation", "value", "error"] {
                if let Ok(value) = Reflect::get(&event, &JsValue::from_str(field)) {
                    let _ = Reflect::set(&metadata, &JsValue::from_str(field), &value);
                }
            }
            match serde_wasm_bindgen::from_value::<EventMetadata>(metadata.into()) {
                Ok(metadata) => {
                    let bytes = Reflect::get(&event, &JsValue::from_str("bytes"))
                        .ok()
                        .filter(|value| value.is_instance_of::<Uint8Array>())
                        .map(|value| value.unchecked_into::<Uint8Array>().to_vec())
                        .unwrap_or_default();
                    received.borrow_mut().push_back(PlatformEvent {
                        id: metadata.id,
                        operation: metadata.operation,
                        value: metadata.value,
                        error: metadata.error,
                        bytes,
                    });
                }
                Err(error) => received.borrow_mut().push_back(PlatformEvent {
                    id: 0,
                    operation: "platformError".into(),
                    value: Value::Null,
                    error: Some(format!("浏览器操作返回无效数据：{error}")),
                    bytes: Vec::new(),
                }),
            }
        });
        let handle = create_platform(callback.as_ref().unchecked_ref())?;
        Ok(Self {
            handle,
            incoming,
            _callback: callback,
        })
    }

    fn request(&self, id: u32, operation: &str, payload: &Value) -> Result<(), JsValue> {
        let request =
            Reflect::get(&self.handle, &JsValue::from_str("request"))?.dyn_into::<Function>()?;
        let payload = payload
            .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        request.call3(
            &self.handle,
            &JsValue::from_f64(f64::from(id)),
            &JsValue::from_str(operation),
            &payload,
        )?;
        Ok(())
    }
}

impl Drop for BrowserPlatform {
    fn drop(&mut self) {
        if let Ok(dispose) = Reflect::get(&self.handle, &JsValue::from_str("dispose"))
            && let Some(dispose) = dispose.dyn_ref::<Function>()
        {
            let _ = dispose.call0(&self.handle);
        }
    }
}

pub struct BrowserPlatformPlugin;

impl Plugin for BrowserPlatformPlugin {
    fn build(&self, app: &mut App) {
        #[cfg(feature = "test-api")]
        app.init_resource::<Preview>()
            .add_systems(Last, preview.after(present_canvas).before(load_style));
        app.insert_resource(bevy::render::error_handler::RenderErrorHandler(
            on_gpu_error,
        ));
        app.init_resource::<StyleLoader>()
            .init_resource::<PlatformRequests>()
            .init_resource::<PlatformEvents>()
            .add_systems(Startup, initialize)
            .add_systems(
                PreUpdate,
                receive_events.before(virtual_life_app::input::GameInputSystems),
            )
            .add_systems(Last, (present_canvas, load_style, send_requests).chain());
    }
}

fn initialize(world: &mut World) {
    match BrowserPlatform::new() {
        Ok(platform) => world.insert_non_send(platform),
        Err(error) => world
            .resource_mut::<PlatformEvents>()
            .0
            .push_back(PlatformEvent {
                id: 0,
                operation: "platformError".into(),
                value: Value::Null,
                error: Some(format!("浏览器平台初始化失败：{error:?}")),
                bytes: Vec::new(),
            }),
    }
}

fn present_canvas(
    pixels: Res<virtual_life_app::pixels::PixelCanvas>,
    mut display: ResMut<virtual_life_render::DisplayFrame>,
    mut revision: Local<Option<u64>>,
) {
    if *revision != Some(pixels.revision) {
        let mut frame = pixels.frame.clone();
        frame.revision = pixels.revision;
        display.0 = std::sync::Arc::new(frame);
        *revision = Some(pixels.revision);
    }
}
fn receive_events(
    platform: Option<NonSend<BrowserPlatform>>,
    mut events: ResMut<PlatformEvents>,
    #[cfg(feature = "test-api")] mut review: ResMut<Preview>,
    mut loader: ResMut<StyleLoader>,
    mut art: ResMut<Art>,
    mut surface: ResMut<virtual_life_render::SurfaceSize>,
    mut viewport: ResMut<virtual_life_app::input::CanvasViewport>,
) {
    if let Some(platform) = platform {
        for event in platform.incoming.borrow_mut().drain(..) {
            #[cfg(feature = "test-api")]
            if event.operation == "reviewScene" {
                review.0 = review_frame(&event.value, event.bytes);
                continue;
            }
            if event.operation == "styleAsset" {
                loader.receive(event, &mut art);
            } else if event.operation == "viewportSize" {
                if let (Some(width), Some(height)) = (
                    event.value["width"].as_f64(),
                    event.value["height"].as_f64(),
                ) && width.is_finite()
                    && height.is_finite()
                    && width > 0.0
                    && height > 0.0
                {
                    #[cfg(feature = "test-api")]
                    {
                        viewport.reference = event.value["reference"] == true;
                    }
                    viewport.size = Some((width as f32, height as f32));
                    viewport.insets = std::array::from_fn(|i| {
                        event.value["insets"][i].as_f64().unwrap_or(0.).max(0.) as f32
                    });
                }
            } else if matches!(event.operation.as_str(), "marginPointer" | "canvasPointer") {
                let pointer = event.value[0]
                    .as_f64()
                    .zip(event.value[1].as_f64())
                    .filter(|(x, y)| x.is_finite() && y.is_finite())
                    .map(|(x, y)| (x as f32, y as f32));
                if event.operation == "marginPointer" {
                    viewport.margin_pointer = pointer;
                } else {
                    viewport.cursor = pointer;
                }
            } else {
                events.0.push_back(event);
            }
        }
    }
    // Changing display density alone may not fire ResizeObserver or matchMedia.
    if let Some((width, height)) = viewport.size
        && let Some(window) = web_sys::window()
    {
        let scale = window
            .device_pixel_ratio()
            .clamp(0.25, 8.)
            .min(8192. / f64::from(width.max(height)));
        surface.set_if_neq(virtual_life_render::SurfaceSize(
            (f64::from(width) * scale).round().max(1.) as u32,
            (f64::from(height) * scale).round().max(1.) as u32,
        ));
    }
}

fn send_requests(
    platform: Option<NonSend<BrowserPlatform>>,
    mut requests: ResMut<PlatformRequests>,
    mut events: ResMut<PlatformEvents>,
) {
    let Some(platform) = platform else {
        return;
    };
    for request in requests.0.drain(..) {
        if let Err(error) = platform.request(request.id, &request.operation, &request.payload) {
            events.0.push_back(PlatformEvent {
                id: request.id,
                operation: request.operation,
                value: Value::Null,
                error: Some(format!("浏览器操作执行失败：{error:?}")),
                bytes: Vec::new(),
            });
        }
    }
}

use serde_json::json;
use std::{collections::HashSet, sync::Arc};
use virtual_life_app::PlatformRequest;
use virtual_life_render::{Art, DisplayFrame, GraphicsStyle, Layout, PixelImage, Receipt};

#[derive(Default, Resource)]
struct StyleLoader {
    started: u64,
    preview_ms: Option<u32>,
    scene: String,
    requested: GraphicsStyle,
    epoch: u32,
    pending: HashSet<String>,
    failed: HashSet<String>,
    status: Option<(u32, GraphicsStyle, &'static str)>,
}

impl StyleLoader {
    fn receive(&mut self, event: PlatformEvent, art: &mut Art) {
        let Some(id) = event.value["resourceId"].as_str() else {
            return;
        };
        if event.id != self.epoch || !self.pending.remove(id) {
            return;
        }
        let bytes = event.bytes;
        let ok = if event.error.is_some() {
            false
        } else if id.starts_with("model/") {
            if let Some(model) = virtual_life_render::Model::parse(&bytes) {
                art.models.insert(id.into(), Arc::new(model));
                true
            } else {
                false
            }
        } else if id.starts_with("map/") {
            if let Ok(layout) = serde_json::from_slice::<Layout>(&bytes)
                && layout.id == self.scene
                && layout
                    .hd
                    .as_ref()
                    .is_some_and(|s| !s.model.is_empty() && !s.keys.is_empty())
            {
                art.layouts.insert(self.scene.clone(), Arc::new(layout));
                true
            } else {
                false
            }
        } else {
            let width = event.value["width"].as_u64().unwrap_or(0) as u32;
            let height = event.value["height"].as_u64().unwrap_or(0) as u32;
            if id == "font" && bytes.len() == 4000 * 3040 {
                art.images.insert(
                    id.to_owned(),
                    Arc::new(PixelImage {
                        width: 4000,
                        height: 3040,
                        rgba: vec![],
                        indices: Some(bytes),
                    }),
                );
                true
            } else if id.starts_with("art/")
                && (id != "art/hd2d/pixels" || (width, height) == (3840, 4064))
                && width > 0
                && height > 0
                && width <= 4096
                && height <= 4096
                && bytes.len() == (width * height * 4) as usize
            {
                art.images.insert(
                    id.to_owned(),
                    Arc::new(PixelImage {
                        width,
                        height,
                        rgba: bytes,
                        indices: None,
                    }),
                );
                true
            } else {
                false
            }
        };
        if ok {
            art.generation += 1;
        } else {
            self.failed.insert(id.into());
        }
    }
}
fn load_style(
    display: Res<DisplayFrame>,
    host: Option<Res<virtual_life_app::runtime::GameHost>>,
    mut loader: ResMut<StyleLoader>,
    mut art: ResMut<Art>,
    mut requests: ResMut<PlatformRequests>,
    receipt: Res<Receipt>,
) {
    let frame = &display.0;
    let scene = &frame.camera.scene;
    let requested = frame.style;
    let clock = host.as_ref().map_or(0, |h| h.ui.time_ms);
    if &loader.scene != scene || loader.requested != requested {
        loader.started = clock;
        loader.epoch = loader.epoch.wrapping_add(1);
        loader.scene.clone_from(scene);
        loader.requested = requested;
        loader.pending.clear();
        loader.failed.clear();
        art.layouts.retain(|k, _| k == scene);
        art.images.retain(|k, _| {
            requested != GraphicsStyle::Original
                && matches!(k.as_str(), "font" | "art/satin" | "art/hd2d/pixels")
        });
        art.models.clear();
        art.selected = GraphicsStyle::Original;
        art.fallback = false;
        art.generation += 1;
    }
    let mut selected = requested;
    let mut needed = HashSet::new();
    if selected != GraphicsStyle::Original && (!scene.is_empty() || selected == GraphicsStyle::Hd) {
        let mut images = HashSet::from(["font".to_string()]);
        let mut models = HashSet::new();
        if let Some(layout) = art.layouts.get(scene) {
            if selected == GraphicsStyle::Diorama {
                images.extend(frame.layers.iter().filter_map(|d| d.plate(layout)));
                if frame.camera.view.page == virtual_life_render::viewport::Page::Map {
                    models.insert(frame.model_key("toolbar"));
                    if scene == "spiritSlots"
                        && let Some((name, _, _)) = frame.layers.iter().find_map(|d| d.board_tile())
                    {
                        models.insert(frame.model_key(name));
                    }
                }
                if scene == "menu" {
                    models.insert(frame.model_key("m27"));
                }
                if let Some(model) = layout.stage() {
                    models.insert(frame.model_key(model));
                }
                models.extend(
                    frame
                        .layers
                        .iter()
                        .filter_map(|d| d.actor().map(|name| frame.model_key(name))),
                );
                if !models.is_empty() {
                    images.insert("art/satin".into());
                }
            }
        } else if !scene.is_empty() {
            needed.insert(format!("map/{scene}"));
        }
        if models.iter().any(|id| loader.failed.contains(id)) || loader.failed.contains("art/satin")
        {
            selected = GraphicsStyle::Hd;
            models.clear();
            images.retain(|id| id == "font");
        }
        if selected == GraphicsStyle::Hd {
            images.insert("art/hd2d/pixels".to_owned());
            if let Some(shot) = art.layouts.get(scene).and_then(|l| l.hd.as_ref()) {
                models.insert(frame.model_key(&format!("hd2d/{}", shot.model)));
                if scene == "spiritSlots"
                    && let Some((board, _, _)) = frame.layers.iter().find_map(|s| s.board_tile())
                {
                    models.insert(frame.model_key(&format!("hd2d/{board}")));
                }
            }
        }
        if art.images.len() > images.len() + 8 {
            art.images.retain(|id, _| images.contains(id));
        }
        if art.models.len() > models.len() + 3 {
            art.models.retain(|id, _| models.contains(id));
        }
        needed.extend(images.into_iter().filter(|id| !art.images.contains_key(id)));
        needed.extend(models.into_iter().filter(|id| !art.models.contains_key(id)));
        if needed.iter().any(|id| loader.failed.contains(id)) {
            selected = GraphicsStyle::Original;
            needed.clear();
        }
        for id in needed {
            if loader.pending.insert(id.clone()) {
                requests.0.push_back(PlatformRequest {
                    id: loader.epoch,
                    operation: "styleAsset".into(),
                    payload: json!({"resourceId":id}),
                });
            }
        }
    }
    if loader.pending.is_empty() && art.selected != selected {
        art.selected = selected;
        art.fallback = requested != selected;
        art.generation += 1;
    }
    if art.selected == GraphicsStyle::Hd {
        let time = frame
            .review_ms
            .unwrap_or_else(|| clock.saturating_sub(loader.started) as u32);
        if art.hd_ms != time {
            art.hd_ms = time;
        }
    }
    if loader.preview_ms != frame.review_ms {
        loader.preview_ms = frame.review_ms;
        art.generation += 1;
        loader.status = None;
    }
    let [_, generation, bytes, count] = *receipt.0.lock().unwrap();
    let status = if !loader.pending.is_empty() || count == 0 || generation != art.generation {
        "loading"
    } else if art.fallback || selected != requested {
        "fallback"
    } else {
        "ready"
    };
    if loader.status != Some((loader.epoch, art.selected, status)) {
        loader.status = Some((loader.epoch, art.selected, status));
        requests.0.push_back(PlatformRequest{id:0,operation:"graphicsStatus".into(),payload:json!({"requested":requested,"style":art.selected,"status":status,"scene":scene,"bytes":bytes,"time":frame.review_ms})});
    }
}

// Only available in localhost test builds. Use the production projection and GPU passes
// to review art independently of save data, story branches or the simulation clock.
#[cfg(feature = "test-api")]
#[derive(Resource, Default)]
struct Preview(Option<virtual_life_render::RenderFrame>);

#[cfg(feature = "test-api")]
fn preview(preview: Res<Preview>, mut display: ResMut<DisplayFrame>) {
    if let Some(frame) = &preview.0
        && (preview.is_changed() || display.is_changed())
    {
        display.0 = Arc::new(frame.clone());
    }
}
#[cfg(feature = "test-api")]
fn review_frame(value: &Value, bytes: Vec<u8>) -> Option<virtual_life_render::RenderFrame> {
    use virtual_life_render::{CameraState, Layer, RenderFrame, Role};
    let scene = value["scene"].as_str()?;
    if !scene.starts_with("event/") && !scene.starts_with("summary/") {
        return None;
    }
    let style = serde_json::from_value(value["style"].clone()).ok()?;
    let mut bank = virtual_life_app::pixels::ImageBank::default();
    bank.insert(scene.to_owned(), bytes);
    let image = bank.image(scene, 0)?;
    let (role, x, y) = if scene.starts_with("summary/") {
        (Role::Summary, 0, 0)
    } else if (image.width, image.height) == (500, 268) {
        (Role::Event, 70, 31)
    } else {
        (Role::Event, 0, 0)
    };
    let mut layers = vec![];
    if role == Role::Event {
        layers.push(Layer {
            name: "event-frame".into(),
            role: Role::Panel,
            ..Layer::fill([0, 0, 640, 480], [255; 4])
        });
    }
    layers.push(Layer::raster(
        role,
        [x, y, image.width as i32, image.height as i32],
        image,
    ));
    Some(RenderFrame {
        review_ms: value["time"].as_u64().map(|n| n as u32),
        style,
        camera: CameraState::new(scene),
        layers,
        revision: u64::MAX,
        ..Default::default()
    })
}

#[derive(Resource)]
struct GpuRestart;
#[derive(Resource)]
struct GpuStopped;
fn on_gpu_error(
    error: &bevy::render::error_handler::RenderError,
    main: &mut World,
    _render: &mut World,
) -> bevy::render::error_handler::RenderErrorPolicy {
    use bevy::render::error_handler::{ErrorType, RenderErrorPolicy};
    if matches!(error.ty, ErrorType::DeviceLost) && !main.contains_resource::<GpuRestart>() {
        main.insert_resource(GpuRestart);
        return RenderErrorPolicy::Recover(Default::default());
    }
    if !main.contains_resource::<GpuStopped>() {
        main.insert_resource(GpuStopped);
        if let Some(mut host) = main.get_resource_mut::<virtual_life_app::runtime::GameHost>() {
            host.hidden = true;
        }
        main.resource_mut::<PlatformRequests>()
            .0
            .push_back(PlatformRequest {
                id: 0,
                operation: "fatal".into(),
                payload: json!({"message":"WebGPU 设备不可用。请导出已有存档后重新加载游戏。"}),
            });
    }
    RenderErrorPolicy::StopRendering
}
