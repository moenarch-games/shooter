"""Bake two-channel deposits and abrasion masks for the pinned Shooter arena kit.

Run with Blender in the Shooter checkout, an Asset Tooling checkout beside it.
The output contains the kit's atlas cell coordinates and box-filtered mip chains.
"""
import runpy
from pathlib import Path

import numpy as np

source = Path(__file__).resolve().parents[1] / "kits/recipes"
shared = Path(__file__).resolve().parents[2] / "asset-tooling/adapters/blender"
kit = runpy.run_path(str(source / "shooter_arena.py"))
robot = runpy.run_path(str(source / "combat_robot.py"))
kit["use_sources"](robot, runpy.run_path(str(shared / "kit_common.py")))
noise, smooth = robot["noise"], robot["smoothstep"]
n = 128
x, y = robot["grid"](n)


def weather(seed, floor):
    # Vertical runoff below panel joints, broader polishing along floor traffic.
    fleck = noise(seed, 22, 3, n)
    stain = noise(seed + 1, 5, 4, n, (1, 1) if floor else (3, 0.32))
    _, _, _, scratches = robot["painted"](robot["STEEL"], n, seed + 2)
    edge = np.minimum.reduce([x, 1-x, y, 1-y, abs(y-0.5)])
    deposits = smooth(0.42, 0.79, stain + 0.22*(fleck-0.5))
    deposits = 0.65*deposits + 0.5*np.exp(-edge*26)*(0.4+fleck)
    abrasion = smooth(0.61, 0.86, fleck + 0.25*np.exp(-edge*60)) + scratches
    return np.clip(np.stack([deposits, abrasion], axis=2), 0, 1)


out = bytearray()
for i, cell in enumerate(["panel", "teal", "panel-dark", "deck", "grate"]):
    left, top, size = kit["CELLS"][cell]
    assert size*4 == kit["ATLAS_EDGE"]
    out.extend([left//size, top//size])
    mask = weather(9120 + 10*i, cell in ("deck", "grate"))
    while len(mask) >= 4:
        out.extend(np.rint(mask*255).astype("uint8").tobytes())
        half = len(mask)//2
        mask = mask.reshape(half, 2, half, 2, 2).mean(axis=(1, 3))
Path("crates/shooter-client/assets/arena-wear.rg").write_bytes(out)
