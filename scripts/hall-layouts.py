"""Blender entry point. Apply Shooter routes to the hall plans of kits/recipes/hall_plan.py.

A part with ``moves`` runs in the game: scripts/pack-halls.py hands its module's moving
node or belt surface to the simulation. The same module without it stays parked."""

import sys
from pathlib import Path

(output,) = sys.argv[sys.argv.index("--") + 1 :]
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "kits/recipes"))
import arena_bays as bays
import hall_parts
import shooter_arena as kit
from arena_hall import build, plan


def part(key, x, z, turn=0, y=0, **moves):
    placed = dict(key=key, at=[x, y, z], turn=turn)
    return dict(placed, moves=moves) if moves else placed


def lift(m):
    """The freight lift with a telescoping skirt under its car. The game's car is one solid
    column, so nobody walks underneath, and the skirt shows it. Parked, it is below the floor."""
    bays.BUILDERS["freight"](m)
    m.lo.y = -3.3
    m.node = "car"
    for i in range(10):
        inset = 0.02 + 0.05 * (i % 2)
        top = -0.25 - 0.3 * i
        m.box(
            (inset - 1.59, top - 0.3, inset - 1.98),
            (1.59 - inset, top, 1.98 - inset),
            "hazard" if i == 0 else ("steel", "gunmetal")[i % 2],
            bevel=0,
        )


def drop(m):
    """A bridge span without its +X rail, to step off onto what runs below."""
    kit.walkway(m)
    m.ports(2, 4, 0.4)
    m.solid((-1, 0, -2), (1, 0.4, 2), "walkable")
    for y in (0.78, 1.42):
        m.block((-0.94, y, 0), (0.09, 0.08, 4), "yellow")
    for z in (-1.9, 0, 1.9):
        m.block((-0.94, 0.91, z), (0.11, 1.04, 0.11), "steel")
    m.solid((-1, 0.4, -2), (-0.88, 1.46, 2))
    m.block((0.95, 0.405, 0), (0.08, 0.02, 3.9), "hazard", detail=True)


hall_parts.PARTS["lift"] = ((4, 6.6, 4), lift)
hall_parts.PARTS["drop"] = ((2, 1.46, 4), drop)


def overhead(parts):
    """Swap what hangs high up for its simpler level: nobody comes near enough to tell."""

    def simpler(builder):
        def make(m):
            m.level = 1
            builder(m)

        return make

    for p in parts:
        key = p["key"]
        if p["at"][1] > 6 and key in hall_parts.PARTS:
            p["key"] = f"high-{key}"
            size, builder = hall_parts.PARTS[key]
            hall_parts.PARTS.setdefault(p["key"], (size, simpler(builder)))


def extend_ends(hall):
    """Leave a cross aisle and 10 m for the kit-built rooms at either end.
    Keep the ramps, machinery and freight lanes where they meet the crossing."""
    hall["depth"] += 24
    return hall


def terminal():
    yard = extend_ends(plan("terminal", 40, 56, 73))
    end = yard["depth"] // 2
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
        for z in range(-end + 2, end, 4):
            parts.append(part("observation", s * 20.34, z, -s % 4, 1.35))
        for x in range(-18, 20, 4):
            parts.append(part("observation", x, s * (end + 0.34), 1 + s, 1.35))
        # A second bank keeps the boundary above the new roofs.
        for x in range(-18, 20, 4):
            parts.append(part("observation", x, s * (end + 0.34), 1 + s, 5.61))
        for z in range(end - 14, end, 4):
            for side in (-1, 1):
                parts.append(part("observation", side * 20.34, s * z, -side % 4, 5.61))
    return yard


def laboratory():
    lab = extend_ends(plan("laboratory", 32, 48, 73))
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
    # The north observation windows overlook the rooms from above the canopy.
    for p in parts:
        if p["key"] == "observation" and p["turn"] == 0:
            p["at"][1:] = [4.25, -lab["depth"] / 2 + 0.38]
    return lab


def foundry():
    hall = extend_ends(plan("foundry", 40, 56, 73))
    # Both lifts run, half a cycle apart. They open the passage roofs north of the ramps. A
    # second crossing in front of the furnace joins the roofs and drops onto the casting line,
    # which carries its riders back to the middle.
    parts = hall["parts"]
    replaced = ("freight", "arcade", "belt", "scanner", "crate", "generator")
    parts[:] = [
        p
        for p in parts
        if p["key"] not in replaced
        and not (p["key"] in ("assembly-arm", "canopy") and -17 < p["at"][2] < -14)
    ]
    for p in parts:
        if p["key"] == "assembly-arm":
            p["at"][0] = 2.3 if p["at"][0] > 0 else -2.3
    # The plan's pit is on the west. The east car stands 2 cm proud of the plain floor.
    for x, y, phase in ((-16, 0, 0), (16, 0.02, 0.5)):
        parts.append(part("lift", x, 0, y=y, travel=4, dwell=3, phase=phase))
    for z in range(-20, 2, 2):
        for x in (-0.6, 0.6):
            parts.append(part("belt", x, z, 3, speed=3))
    for x in range(-12, 16, 4):
        parts.append(part("bridge" if x else "drop", x, -16, 3, 2.6))
    for s in (-1, 1):
        parts.extend(
            [
                # The canopies shelter a service bay each, open toward the line.
                part("generator", s * 11.4, -7, s % 4),
                part("crate", s * 9.2, -5.6),
                part("generator", s * 11.4, -23, s % 4),
                part("rack", s * 7.2, -11),
                # South of the crossing: a loading court with staggered cover.
                part("container", s * 7, 11 + 2 * s, 1),
                part("container", s * 9, 21 - 2 * s),
                part("rack", s * 2.6, 17 + 3 * s),
                part("crate", s * 3.2, 9),
                part("crate", s * 14.4, 22),
                part("flue", s * 15.4, 25.6),
                part("sign-sector-a" if s < 0 else "sign-sector-d", s * 7, 27.97, 2, 4),
            ]
        )
    # The south wall gets the north's windows, cables and crane.
    for x in range(-18, 20, 4):
        parts.append(part("louvre", x, 27.86, 2, 7.62))
        parts.append(part("cables", x, 27.68, 2, 6.21))
        parts.append(part("gantry", x, 16, 0, 8.52))
    parts.append(part("hoist", -4, 16, 0, 5.02))
    parts.append(part("ladle", 0, 24))
    # Move the wall fittings with the shell, above the room roofs.
    for p in parts:
        x, y, z = p["at"]
        if abs(z) > 27 and (p["key"] in ("louvre", "cables") or p["key"].startswith("sign-sector")):
            p["at"] = [x, max(y, 5.4), z + (12 if z > 0 else -12)]
    overhead(parts)
    return hall


build(Path(output), [terminal(), laboratory(), foundry()], export=True)
