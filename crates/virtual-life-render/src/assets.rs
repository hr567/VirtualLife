use super::*;

impl Layer {
    pub fn plate(&self, layout: &Layout) -> Option<String> {
        let Some(im) = self.image.as_ref() else {
            return None;
        };
        if self.repeat
            || self.key.is_some()
            || self.live_palette
            || im.width > 2048
            || im.height > 2048
        {
            return None;
        }
        let asset = if self.asset.is_empty() && matches!(self.role, Role::Event | Role::Summary) {
            &layout.source
        } else {
            &self.asset
        };
        (asset.ends_with(".bmp") || (self.role == Role::Terrain && asset.contains("/map/")))
            .then(|| format!("art/{asset}"))
    }

    pub fn actor(&self) -> Option<&str> {
        let (path, file) = self.asset.rsplit_once('/')?;
        let stem = file.strip_suffix(".flc").unwrap_or(file);
        if path.contains("/charani/") || path.contains("/n222/character/") {
            return stem.get(..3);
        }
        if path.ends_with("/mflc") || path.ends_with("/firebee") {
            if stem.starts_with("mos") {
                return stem.get(..5);
            }
            if stem == "xma01" {
                return Some("night");
            }
        }
        if path.ends_with("/spirit") && stem.len() == 5 && stem.as_bytes()[3] == b'3' {
            return stem.get(..3);
        }
        if path.ends_with("/gbs")
            && matches!(
                stem,
                "gbu01" | "gbu02" | "gbu07" | "gbu08" | "gbu09" | "gbu11" | "gbu13"
            )
        {
            return Some("skater");
        }
        match self.asset.as_str() {
            "install/ani/pm0316.flc" => Some("m27"),
            "install/ani/pm0317.flc" => Some("w27"),
            "install/fistgame/boss01.flc" => Some("mos15"),
            "install/hammer/mouse01.bmp"
            | "install/hammer/mouse02.bmp"
            | "install/hammer/mouse03.bmp" => Some("mouse"),
            "install/gas/fish.flc" => Some("fish"),
            "install/fire/1.flc" | "install/fire/2.flc" => Some("ember"),
            "install/endfight/xma01.flc" | "cd/data/endfight/xma01.flc" => Some("night"),
            _ => None,
        }
    }
}

impl RenderFrame {
    pub fn model_key(&self, name: &str) -> String {
        let [w, h] = self.camera.view.size;
        let suffix = if w > 0 && w < h { ".mobile" } else { "" };
        format!("model/{name}{suffix}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(asset: &str) -> Layer {
        Layer {
            asset: asset.into(),
            ..Layer::raster(
                Role::Sprite,
                [0, 0, 10, 20],
                Arc::new(PixelImage {
                    width: 10,
                    height: 20,
                    ..Default::default()
                }),
            )
        }
    }

    #[test]
    fn every_mapped_clip_has_both_model_files() {
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read("../../assets/manifest.json").unwrap()).unwrap();
        let mut models = std::collections::HashSet::new();
        for source in manifest["resources"].as_object().unwrap().keys() {
            let sprite = layer(source);
            if let Some(model) = sprite.actor() {
                models.insert(model.to_owned());
            }
        }
        for model in models {
            for suffix in ["", ".mobile"] {
                let file = format!("../../artwork/exported/{model}{suffix}.glb");
                assert!(std::path::Path::new(&file).is_file(), "missing {file}");
            }
        }
    }

    #[test]
    fn walk_and_turn_share_a_rig() {
        for suffix in [
            "w1a", "w1b", "w1c", "w1d", "tab", "tba", "tbc", "tcb", "tcd", "tdc", "tad", "tda",
        ] {
            assert_eq!(
                layer(&format!("cd/data/charani/m15/m15{suffix}.flc")).actor(),
                Some("m15")
            );
        }
    }

    #[test]
    fn effects_do_not_replace_the_actor() {
        assert_eq!(
            layer("cd/data/n222/character/m01dc/m01dcf2.flc").actor(),
            Some("m01")
        );
        assert_eq!(layer("cd/data/n222/cheffict/m01dce.flc").actor(), None);
        assert_eq!(layer("cd/data/spirit/1dl_tran.flc").actor(), None);
    }

    #[test]
    fn keyed_and_tiled_sprites_keep_original_alpha_and_repeat() {
        let mut sprite = layer("install/bmp/pm0201.bmp");
        let layout = Layout::default();
        assert!(sprite.plate(&layout).is_some());
        sprite.key = Some(0);
        assert!(sprite.plate(&layout).is_none());
        sprite.key = None;
        sprite.repeat = true;
        assert!(sprite.plate(&layout).is_none());
    }

    #[test]
    fn rotating_to_portrait_switches_geometry_not_identity() {
        let mut frame = RenderFrame::default();
        frame.camera.view.size = [800, 480];
        assert_eq!(frame.model_key("park"), "model/park");
        frame.camera.view.size = [480, 800];
        assert_eq!(frame.model_key("park"), "model/park.mobile");
    }

    #[test]
    fn review_and_game_share_the_same_source() {
        let mut card = layer("");
        card.role = Role::Event;
        let layout = Layout {
            source: "install/bmp/bg228.bmp".into(),
            ..Default::default()
        };
        assert_eq!(card.plate(&layout), layer(&layout.source).plate(&layout));
    }
}
