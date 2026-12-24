"""Blender entry point. Apply Shooter routes to the producer's hall plans.

A part with ``moves`` runs in the game: scripts/pack-halls.py hands its module's moving
node or belt surface to the simulation. The same module without it stays parked."""

import sys
from pathlib import Path

source, output = sys.argv[sys.argv.index("--") + 1 :]
sys.path.insert(0, str(Path(source) / "adapters/blender"))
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


def walkway(m):
    """A belt low enough to step onto. It has no side frames, so one can feed the next."""
    m.ports(0, 2, 0.3)
    m.solid((-1, 0, -1.2), (1, 0.3, 1.2), "walkable")
    m.motion = {"surface": "body", "direction": [1, 0, 0], "speed": 1.0}
    m.box((-1, 0, -1.2), (1, 0.282, 1.2), "gunmetal", {"+y": "grate"}, bevel=0)
    for s in (-1, 1):
        m.block((0, 0.15, s * 1.198), (1.8, 0.07, 0.004), "glow", detail=True)
        m.block((0, 0.284, s * 1.13), (2, 0.004, 0.1), "hazard", bevel=0)
    m.node = "tread"
    for i in range(16):
        m.block((-0.9375 + 0.125 * i, 0.29, 0), (0.041, 0.018, 2.1), "steel", bevel=0)


def collar(m):
    """The still floor between a reactor's core and the walkway round it."""
    m.solid((-2.8, 0, -2.8), (2.8, 0.3, 2.8), "walkable")
    m.box((-2.8, 0, -2.8), (2.8, 0.3, 2.8), "gunmetal", {"+y": "deck"}, bevel=0)
    for s in (-1, 1):
        m.block((0, 0.302, s * 2.72), (5.6, 0.004, 0.1), "yellow", bevel=0)
        m.block((s * 2.72, 0.302, 0), (0.1, 0.004, 5.34), "yellow", bevel=0)


hall_parts.PARTS["lift"] = ((4, 6.6, 4), lift)
hall_parts.PARTS["drop"] = ((2, 1.46, 4), drop)
hall_parts.PARTS["walkway"] = ((2, 0.3, 2.4), walkway)
hall_parts.PARTS["collar"] = ((5.6, 0.305, 5.6), collar)


def simplify(parts, *walls):
    """Swap what hangs high up, and the modules in `walls`, for their simpler level: nobody comes
    near enough to the first to tell, and the second repeat all round a hall."""

    def simpler(builder):
        def make(m):
            m.level = 1
            builder(m)

        return make

    for p in parts:
        key = p["key"]
        if (p["at"][1] > 6 or key in walls) and key in hall_parts.PARTS:
            p["key"] = f"plain-{key}"
            size, builder = hall_parts.PARTS[key]
            hall_parts.PARTS.setdefault(p["key"], (size, simpler(builder)))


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


def foundry():
    hall = plan("foundry", 40, 56, 73)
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
    # The producer's pit is on the west. The east car stands 2 cm proud of the plain floor.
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
    simplify(parts)
    return hall


def round_about(quarter, key, x, z, turn=0, y=0, **moves):
    """A part turned with its place, by quarters round the middle of the hall."""
    for _ in range(quarter):
        x, z = z, -x
    return part(key, x, z, (turn + quarter) % 4, y, **moves)


def reactor():
    hall = plan("reactor", 48, 48, 73)
    # Three loops round one core: a walkway that carries its riders, a gallery three metres
    # up, and the aisle along the shield banks. The hall looks the same turned by half.
    parts = hall["parts"]
    parts[:] = [part("core", 0, 0), part("annulus", 0, 0, y=5.62), part("collar", 0, 0)]

    def add(quarters, *args, **kw):
        parts.extend(round_about(q, *args, **kw) for q in quarters)

    every, ends, sides = range(4), (0, 2), (1, 3)
    add(every, "pier", -2.34, -2.34)
    for x in (-4.2, -2.2, -0.2, 1.8):
        add(every, "walkway", x, -4, speed=2.5)
    # The gallery: junctions at the corners, tunnels beside each middle, open bays between,
    # and a gangway toward the core from each side to drop onto the walkway.
    add(every, "junction", -12, -12)
    add(every, "arcade", 0, -12)
    for x in (-4, 4):
        add(every, "passage", x, -12, 1)
    for x in (-8, 8):
        add(every, "bridge", x, -12, 1, 2.6)
    add(every, "bridge", 0, -8, 0, 2.6)
    # A ramp up at two sides, a lift at the other two, half a round apart. The producer's pit
    # is under the western one.
    add(ends, "arcade", 0, -16)
    add(ends, "ramp-tall", 8, -16, 1)
    for x, y, phase in ((-20, 0, 0), (20, 0.02, 0.5)):
        parts.append(part("lift", x, 0, y=y, travel=4, dwell=3, phase=phase))
    add(sides, "arcade", 4, -20)
    add(sides, "bridge", 4, -16, 0, 2.6)
    # Coolant pumps in the corners, staggered cover along the aisle and in the court.
    add(every, "turbine", -18.4, -18.4)
    add(every, "generator", -7.5, -19.5, 1)
    add(every, "crate", -11, -16.4)
    add(every, "crate", 7.7, -7.7)
    add(ends, "rack", 9.6, -21.2, 1)
    add(sides, "rack", 11, -20)
    # Shield banks for walls, and the coolant mains under the roof.
    for x in range(-22, 24, 4):
        add(every, "shield", x, -23.56)
    for z in range(-21, -3, 4):
        add(every, "truss", 0, z, 1, 9.1)
        add(every, "cables", 0, z, 1, 7.8)
    parts.append(part("sign-sector-a", 0, -22.6, 0, 4))
    parts.append(part("sign-sector-d", 0, 22.6, 2, 4))
    simplify(parts, "shield")
    return hall


LAYOUTS = {
    "terminal": terminal,
    "laboratory": laboratory,
    "foundry": foundry,
    "reactor": reactor,
}

if __name__ == "__main__":
    build(Path(output), [make() for make in LAYOUTS.values()], export=True)
