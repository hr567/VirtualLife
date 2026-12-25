//! Resolve published resource names without changing the captured evidence.
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

#[derive(serde::Deserialize)]
struct Layout {
    default: String,
    routes: Vec<Route>,
}

#[derive(serde::Deserialize)]
struct Route {
    root: String,
    prefix: String,
    #[serde(default)]
    suffixes: Vec<String>,
}

static LAYOUT: LazyLock<Layout> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../tools/resources/layout.json"))
        .expect("resource layout")
});

pub fn source_path(name: impl AsRef<Path>) -> PathBuf {
    let name = name.as_ref();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let relative = name.strip_prefix(root).unwrap_or(name);
    let Ok(asset) = relative.strip_prefix("assets") else {
        return name.to_owned();
    };
    let file = asset.to_string_lossy().replace('\\', "/");
    let dir = LAYOUT
        .routes
        .iter()
        .find(|rule| {
            file.starts_with(&rule.prefix)
                && (rule.suffixes.is_empty()
                    || rule.suffixes.iter().any(|suffix| file.ends_with(suffix)))
        })
        .map_or(&LAYOUT.default, |rule| &rule.root);
    root.join(dir).join(asset)
}
pub fn read(path: impl AsRef<Path>) -> std::io::Result<Vec<u8>> {
    let path = path.as_ref();
    let path = if path.is_absolute() && path.to_string_lossy().contains("..") {
        let mut clean = PathBuf::new();
        for part in path.components() {
            if part == std::path::Component::ParentDir {
                clean.pop();
            } else {
                clean.push(part);
            }
        }
        clean
    } else {
        path.to_owned()
    };
    std::fs::read(source_path(&path))
}
pub fn read_to_string(path: impl AsRef<Path>) -> std::io::Result<String> {
    String::from_utf8(read(path)?)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}
