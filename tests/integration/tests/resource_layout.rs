use std::path::Path;
use virtual_life_integration::source_path;

#[test]
fn published_objects_have_a_unique_source() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(source_path("assets/manifest.json")).unwrap())
            .unwrap();
    let objects = manifest["objects"].as_array().unwrap();
    assert!(!objects.is_empty());
    let layout: serde_json::Value =
        serde_json::from_str(include_str!("../../../tools/resources/layout.json")).unwrap();
    let mut roots = vec![layout["default"].as_str().unwrap()];
    for route in layout["routes"].as_array().unwrap() {
        let owner = route["root"].as_str().unwrap();
        if !roots.contains(&owner) {
            roots.push(owner);
        }
    }
    for object in objects {
        let name = object["path"].as_str().unwrap();
        let file = name.strip_prefix("assets/").unwrap();
        let path = source_path(name);
        assert_eq!(source_path(root.join(name)), path);
        assert_eq!(
            roots
                .iter()
                .map(|owner| root.join(owner).join(file))
                .filter(|candidate| candidate.is_file())
                .collect::<Vec<_>>(),
            [path],
            "{name}"
        );
    }
}
