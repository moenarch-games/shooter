"""Blender entry point. Apply Shooter routes to the producer's two hall plans."""

import sys
from pathlib import Path

source, output = sys.argv[sys.argv.index("--") + 1 :]
sys.path.insert(0, str(Path(source) / "adapters/blender"))
from arena_hall import build, plan


def part(key, x, z, turn=0, y=0):
    return dict(key=key, at=[x, y, z], turn=turn)


def terminal():
    yard = plan("terminal", 40, 56, 73)
    # Open a cross aisle between the quay and the two long stacks. Keep the
    # centre under the hoist open and stagger the southern loading islands.
    parts = yard["parts"]
    parts[:] = [
        p
        for p in parts
        if not (
            p["key"] in ("container", "reefer")
            and abs(p["at"][0]) == 9
            or p["key"] == "crate"
        )
    ]
    for s in (-1, 1):
        parts.extend(
            [
                part("container", s * 8, 11 + 2 * s),
                part("reefer", s * 5, 20, 1),
                part("crate", s * 10, 19),
            ]
        )
        # Glazed barriers above the low quay keep jumpers inside the play area.
        for z in range(-26, 28, 4):
            parts.append(part("observation", s * 20.34, z, -s % 4, 1.35))
        for x in range(-18, 20, 4):
            parts.append(part("observation", x, s * 28.34, 1 + s, 1.35))
    return yard


def laboratory():
    lab = plan("laboratory", 32, 48, 73)
    # Interleave the specimen banks with transverse cuts into the outside aisles.
    parts = lab["parts"]
    parts[:] = [
        p
        for p in parts
        if not (
            p["key"] == "bench"
            and (abs(p["at"][0]) > 12 or p["at"][2] == -13 and abs(p["at"][0]) < 5)
        )
    ]
    for s in (-1, 1):
        parts.extend(
            [
                part("bench", s * 3, 10),
                part("bench", s * 8, 14, 1),
                part("bench", s * 3, 18, 1),
            ]
        )
    return lab


build(Path(output), [terminal(), laboratory()], export=True)
