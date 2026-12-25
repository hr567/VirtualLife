"""Resolve published names using the same routing table as the site builder."""
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
LAYOUT = json.loads((Path(__file__).with_name("layout.json")).read_text(encoding="utf8"))


def source_path(name):
    path = Path(name)
    if path.is_absolute() and path.is_relative_to(ROOT):
        path = path.relative_to(ROOT)
    if not path.parts or path.parts[0] != "assets":
        return ROOT / path
    if ".." in path.parts or len(path.parts) == 1:
        raise ValueError(name)
    file = path.relative_to("assets").as_posix()
    for route in LAYOUT["routes"]:
        if file.startswith(route["prefix"]) and (
            "suffixes" not in route or file.endswith(tuple(route["suffixes"]))
        ):
            return ROOT / route["root"] / file
    return ROOT / LAYOUT["default"] / file
