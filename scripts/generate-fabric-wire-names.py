#!/usr/bin/env python3
"""Generate port/hzr-fabric/wire-1.21.1.txt from a vanilla 1.21.1 registries.json.

Use the unmodified data generator report, before any cross-version renames.
Each section is in zero-based protocol ID order. Only minecraft: is elided.
"""
import json
import sys
from pathlib import Path

REGISTRIES = (
    "item", "block", "data_component_type", "entity_type",
    "block_entity_type", "sound_event", "particle_type", "attribute",
    "command_argument_type", "mob_effect", "game_event", "recipe_serializer",
    "menu", "villager_profession",
)


def generate(report):
    sections = []
    for registry in REGISTRIES:
        key = "minecraft:" + registry
        entries = report[key]["entries"]
        paths = []
        for name, entry in sorted(entries.items(), key=lambda pair: pair[1]["protocol_id"]):
            if entry["protocol_id"] != len(paths) or ":" not in name:
                raise ValueError(f"Invalid vanilla entry in {key}: {name}")
            paths.append(name.removeprefix("minecraft:"))
        lines = [" ".join(paths[i:i + 6]) for i in range(0, len(paths), 6)]
        sections.append("\n".join([key, *lines]))
    return "\n\n".join(sections)


if __name__ == "__main__":
    print(generate(json.loads(Path(sys.argv[1]).read_text())))
