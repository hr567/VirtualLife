use super::*;

/// The last diagnostic projection belongs to this Bevy system, not game state.
#[derive(Default)]
pub struct PublishedSceneCache(Option<SceneDiagnostics>);

#[derive(serde::Serialize)]
struct DiagnosticControl {
    display: Rect,
    id: String,
    label: String,
    bounds: Rect,
    enabled: bool,
}

#[derive(serde::Serialize)]
struct SceneDiagnostics {
    viewport: [i32; 2],
    #[serde(skip_serializing_if = "Option::is_none")]
    volume: Option<u8>,
    screen: Screen,
    description: String,
    controls: Vec<DiagnosticControl>,
    loading: bool,
    error: Option<String>,
    notice: String,
    generation: u32,
    #[cfg(feature = "test-api")]
    snapshot: Value,
}

impl SceneDiagnostics {
    fn display(frame: &SceneFrame, control: &SceneControl) -> Rect {
        let b = control.bounds;
        let view = &frame.camera.view;
        if view.page == virtual_life_protocol::viewport::Page::Reference {
            return b;
        }
        let rect = [b.x, b.y, b.width as i32, b.height as i32];
        let [x, y, w, h] = if view.modal {
            view.base.project(rect)
        } else {
            view.bounds(rect)
        };
        Rect::new(x, y, w.max(0) as u32, h.max(0) as u32)
    }
    fn volume(host: &GameHost, frame: &SceneFrame) -> Option<u8> {
        (matches!(host.ui.screen, Screen::Options | Screen::MainOptions)
            && frame
                .controls
                .iter()
                .any(|c| c.enabled && matches!(c.action, Action::Ui(UiAction::SetVolumeAt { .. }))))
        .then_some(host.ui.volume)
    }
    fn loading(host: &GameHost) -> bool {
        host.loading || host.native_load_front.is_some() && host.error.is_none()
    }

    fn matches(&self, host: &GameHost, frame: &SceneFrame) -> bool {
        self.screen == host.ui.screen
            && self.viewport == frame.camera.view.extent()
            && self.volume == Self::volume(host, frame)
            && self.generation == host.generation
            && self.description == frame.description
            && self.loading == Self::loading(host)
            && self.error == host.error
            && self.notice == host.notice
            && self.controls.len() == frame.controls.len()
            && self.controls.iter().zip(&frame.controls).all(|(old, new)| {
                old.id == new.id
                    && old.label == new.label
                    && old.bounds == new.bounds
                    && old.display == Self::display(frame, new)
                    && old.enabled == new.enabled
            })
            && {
                #[cfg(feature = "test-api")]
                {
                    same_json_representation(&self.snapshot, &host.snapshot)
                }
                #[cfg(not(feature = "test-api"))]
                {
                    true
                }
            }
    }

    fn capture(host: &GameHost, frame: &SceneFrame) -> Self {
        Self {
            viewport: frame.camera.view.extent(),
            volume: Self::volume(host, frame),
            screen: host.ui.screen,
            description: frame.description.clone(),
            controls: frame
                .controls
                .iter()
                .map(|control| DiagnosticControl {
                    display: Self::display(frame, control),
                    id: control.id.clone(),
                    label: control.label.clone(),
                    bounds: control.bounds,
                    enabled: control.enabled,
                })
                .collect(),
            loading: Self::loading(host),
            error: host.error.clone(),
            notice: host.notice.clone(),
            generation: host.generation,
            #[cfg(feature = "test-api")]
            snapshot: host.snapshot.clone(),
        }
    }
}

pub fn publish_scene(
    host: ResMut<GameHost>,
    current: Res<CurrentScene>,
    mut requests: ResMut<PlatformRequests>,
    mut last: Local<PublishedSceneCache>,
) {
    // The upstream systems also mutate animation/input fields that diagnostics
    // do not expose. Check this projection before allocating any JSON, even
    // when those writes mark the entire resources changed on a stable screen.
    if last.0.is_some()
        && ((!host.is_changed() && !current.is_changed())
            || last
                .0
                .as_ref()
                .is_some_and(|previous| previous.matches(&host, &current.0)))
    {
        return;
    }
    let state = SceneDiagnostics::capture(&host, &current.0);
    let payload = serde_json::to_value(&state).expect("Scene diagnostics serialize");
    last.0 = Some(state);
    requests.0.push_back(PlatformRequest {
        id: 0,
        operation: "scene".into(),
        payload,
    });
}

#[cfg(all(test, not(framework_regression)))]
mod diagnostic_tests {
    use super::*;

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<GameHost>()
            .init_resource::<CurrentScene>()
            .init_resource::<PlatformRequests>()
            .add_systems(Update, publish_scene);
        app
    }

    fn control(id: &str) -> SceneControl {
        SceneControl {
            id: id.into(),
            label: format!("控件 {id}"),
            bounds: Rect::new(-1, 20, 100, 40),
            action: Action::Ui(UiAction::Back),
            enabled: true,
            hover_when_disabled: false,
            z: 4,
            keys: vec!["Enter".into()],
            on_press: None,
            on_release: None,
            on_hover: None,
            on_leave: None,
            native_mouse: true,
            native_held: false,
            touch_only: false,
            double_click_bounds: None,
            on_double_click: None,
            native_scroll: None,
        }
    }

    // Compare the cache with direct JSON serialization on every frame.
    fn reference_payload(host: &GameHost, current: &SceneFrame) -> Value {
        let controls: Vec<Value> = current
            .controls
            .iter()
            .map(|c| json!({"id":c.id,"label":c.label,"bounds":c.bounds,"display":c.bounds,"enabled":c.enabled}))
            .collect();
        let state = json!({"viewport":[640,480],"screen":format!("{:?}",host.ui.screen),"description":current.description,"controls":controls,"loading":host.loading,"error":host.error,"notice":host.notice,"generation":host.generation});
        #[cfg(feature = "test-api")]
        let state = {
            let mut state = state;
            state["snapshot"] = host.snapshot.clone();
            state
        };
        state
    }

    fn check_frame(app: &mut App, previous: &mut Option<String>) {
        let expected = reference_payload(
            app.world().resource::<GameHost>(),
            &app.world().resource::<CurrentScene>().0,
        )
        .to_string();
        let changed = previous.as_ref() != Some(&expected);
        app.update();
        let requests: Vec<_> = app
            .world_mut()
            .resource_mut::<PlatformRequests>()
            .0
            .drain(..)
            .collect();
        assert_eq!(requests.len(), usize::from(changed));
        if changed {
            assert_eq!(requests[0].id, 0);
            assert_eq!(requests[0].operation, "scene");
            assert_eq!(requests[0].payload.to_string(), expected);
        }
        *previous = Some(expected);
    }

    #[test]
    fn diagnostic_cache_matches_payload_changes_and_scene_generation() {
        let mut app = app();
        let mut previous = None;
        app.world_mut().resource_mut::<CurrentScene>().0.controls =
            vec![control("menu-0"), control("second")];
        check_frame(&mut app, &mut previous);
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<GameHost>().generation += 1;
        check_frame(&mut app, &mut previous);
        for screen in [
            Screen::Profile,
            Screen::Game,
            Screen::Options,
            Screen::Saves,
            Screen::MapOverview,
            Screen::Menu,
        ] {
            app.world_mut().resource_mut::<GameHost>().ui.screen = screen;
            check_frame(&mut app, &mut previous);
        }
        app.world_mut().resource_mut::<GameHost>().loading = false;
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<GameHost>().error = Some("资源错误".into());
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<GameHost>().error = None;
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<GameHost>().notice = "保存成功。".into();
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<CurrentScene>().0.description = "场景说明".into();
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<CurrentScene>().0.controls[0].id = "changed".into();
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<CurrentScene>().0.controls[0].label = "新名称".into();
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<CurrentScene>().0.controls[0].bounds =
            Rect::new(23, -40, 90, 31);
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<CurrentScene>().0.controls[0].enabled = false;
        check_frame(&mut app, &mut previous);
        app.world_mut()
            .resource_mut::<CurrentScene>()
            .0
            .controls
            .swap(0, 1);
        check_frame(&mut app, &mut previous);
        app.world_mut()
            .resource_mut::<CurrentScene>()
            .0
            .controls
            .pop();
        check_frame(&mut app, &mut previous);
        app.world_mut()
            .resource_mut::<CurrentScene>()
            .0
            .controls
            .push(control("third"));
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<GameHost>().snapshot =
            json!({"lastSeq":9,"pending":{"state":{"clockMs":1}}});
        check_frame(&mut app, &mut previous);
    }

    #[test]
    fn stable_diagnostics_ignore_animation_and_input_resource_writes() {
        let mut app = app();
        let mut previous = None;
        app.world_mut().resource_mut::<CurrentScene>().0.controls = vec![control("first")];
        check_frame(&mut app, &mut previous);
        let requests_changed_at = app
            .world()
            .get_resource_ref::<PlatformRequests>()
            .unwrap()
            .last_changed();
        for frame in 0..120 {
            {
                let mut host = app.world_mut().resource_mut::<GameHost>();
                host.ui.time_ms = frame * 16;
                host.ui.pointer = (frame as i32, 5);
                host.ui.hover = Some("first".into());
                host.ui.profile["_nativePanel"] = json!({"elapsed":frame * 16});
            }
            {
                let mut current = app.world_mut().resource_mut::<CurrentScene>();
                current.0.controls[0].action = Action::Ui(UiAction::SetVolume(frame as i32));
                current.0.controls[0].keys = vec!["Space".into()];
                current.0.controls[0].z = frame as i32;
                current.0.sprites = vec![SceneSprite {
                    frame: frame as u32,
                    ..Default::default()
                }];
            }
            app.update();
            assert!(app.world().resource::<PlatformRequests>().0.is_empty());
            assert_eq!(
                app.world()
                    .get_resource_ref::<PlatformRequests>()
                    .unwrap()
                    .last_changed(),
                requests_changed_at
            );
        }
        check_frame(&mut app, &mut previous);
    }

    #[cfg(feature = "test-api")]
    #[test]
    fn test_diagnostics_publish_every_snapshot_change_without_relying_on_sequence_numbers() {
        let mut app = app();
        let mut previous = None;
        app.world_mut().resource_mut::<GameHost>().snapshot = json!({
            "lastSeq":7,
            "pending":{"state":{"clockMs":99,"values":[0.0,null,{"active":false}]}},
            "nativeView":{"kind":"fortune","text":"完整快照"}
        });
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<GameHost>().snapshot["pending"]["state"]["clockMs"] =
            json!(100);
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<GameHost>().snapshot["pending"]["state"]["values"][0] =
            json!(-0.0);
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<GameHost>().snapshot["pending"]["state"]["values"][0] =
            json!(0.0);
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<GameHost>().snapshot["pending"]["state"]["values"][0] =
            json!(0);
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<GameHost>().snapshot["pending"]["state"]["values"][2]["active"] =
            json!(true);
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<GameHost>().snapshot["nativeView"] = Value::Null;
        check_frame(&mut app, &mut previous);
        check_frame(&mut app, &mut previous);
    }
}
