"""Plan in glTF metres. Each turn is a right-handed quarter turn around +Y."""

import random

THEMES = ("foundry", "laboratory", "terminal", "reactor", "dam")


def plan(theme, width, depth, seed):
    if theme not in THEMES or type(seed) is not int or not 0 <= seed <= 2**31 - 1:
        raise ValueError("Unknown hall or invalid seed")
    if any(
        type(n) is not int or n % 4 or not lo <= n <= hi
        for n, lo, hi in [(width, 24, 64), (depth, 36, 80)]
    ):
        raise ValueError("Use 4 m bays, width 24–64 m and depth 36–80 m")
    w, d = width // 2, depth // 2
    lane = w - 4
    rng = random.Random(seed)
    parts = []

    def add(key, x, y, z, turn=0):
        parts.append({"key": key, "at": [x, y, z], "turn": turn % 4})

    # Shared approach and three-metre landing. Beyond it each hall has its own bays.
    for s in (-1, 1):
        x = s * lane
        add("junction", x, 0, 4, 0 if s < 0 else 2)
        if d == 18:
            add("ramp-short", x, 0, 11)
        else:
            add("ramp-tall", x, 0, 12)
        add("freight" if s < 0 else "arcade", x, 0, 0)
    for x in range(-lane + 4, lane, 4):
        add("bridge", x, 2.6, 4, 1)

    BUILDERS[theme](add, w, d, rng)
    return {
        "schema": 1,
        "theme": theme,
        "width": width,
        "depth": depth,
        "seed": seed,
        "parts": parts,
    }


def crane(add, w, z):
    for x in range(-w + 2, w, 4):
        add("gantry", x, 8.52, z)
    add("hoist", 2, 5.02, z)


def foundry(add, w, d, rng):
    for s in (-1, 1):
        x = s * (w - 4)
        for z in range(-4, -d + 3, -4):
            opening = (z // 4 + (s == 1)) % 3 == 0
            add("junction" if opening else "passage", x, 0, z, 0 if s < 0 else 2)
        for z in range(-d + 2, d, 4):
            add("pier", s * (w - 0.63), 0, z)
            add("stripe", s * (w - 6.52), 0, z)
            add("rack", s * (w - 1.72), 6.82, z)
            add("cables", s * (w - 2.26), 8.0, z, 1)
            if z >= 8 and rng.random() < 0.78:
                add("crate", s * (w - 5.62), 0, z)
        add("sign-sector-a" if s < 0 else "sign-sector-d", x, 4, -d + 0.03)
        add("flue", s * 3.94, 0, -d + 3.1)
        add("ladle", s * 3.66, 0, -d + 7.3)
    for x in range(-w + 2, w, 4):
        add("louvre", x, 7.62, -d + 0.14)
        add("cables", x, 6.21, -d + 0.32)
        for z in range(-d + 8, d, 8):
            add("truss", x, 9.86, z)
    crane(add, w, -3)
    for offset in range(10, w - 9, 8):
        for side in (-1, 1):
            for z in range(-d + 5, 0, 8):
                add("canopy", side * offset, 0, z)
                add(rng.choice(("crate", "generator")), side * offset, 0, z, side)
    add("furnace", 0, 0, -d + 4)
    for z in range(-d + 8, 2, 2):
        add("scanner" if z == -4 else "belt", 0, 0, z, 3)
    for z in range(-d + 12, -1, 6):
        if z != -4:
            for s in (-1, 1):
                add("assembly-arm", s * 1.72, 0, z, -s)


def laboratory(add, w, d, rng):
    # A continuous vaulted spine with cross aisles between instrument islands.
    for z in range(-d + 2, d - 1, 4):
        if abs(z - 4) > 1:
            add("vault", 0, 0, z)
        for s in (-1, 1):
            add("observation", s * (w - 0.46), 0, z, -s)
    for s in (-1, 1):
        for x in range(4, w - 4, 6):
            for z in range(-d + 5, 1, 6):
                add("bench", s * (x - 0.75), 0, z, -s)
        for z in range(-d + 6, -2, 8):
            add("bench", s * (w - 2.82), 0, z, -s)
    for x in range(-w + 2, w, 4):
        add("observation", x, 0, -d + 0.38)
    add("airlock", 0, 0, -d + 3)


def terminal(add, w, d, rng):
    crane(add, w, -5)
    crane(add, w, -d + 4)
    add("booth", 0, 0, -d + 1.6)
    for s in (-1, 1):
        for z in (-5, -d + 4):
            add("crane-leg", s * (w - 1), 0, z)
        for z in range(-d + 1, d, 12):
            if abs(z + 5) > 3.5 and z > -d + 8:
                add("mast", s * (w - 1.44), 0, z, -s)
        for z in range(-d + 2, d, 4):
            add("stripe", s * 2.7, 0, z)
        for i, z in enumerate(range(-d + 5, -2, 10)):
            x = s * (4.32 if z >= -5 or (i + s) % 3 else 5.25)
            for y in range(1 + (i + (s == 1)) % 2):
                add("reefer" if (i + y + s) % 3 == 0 else "container", x, 2 * y, z, 1)
        for x in range(9, w - 3, 4):
            for z in range(-d + 5, -9, 10):
                for y in range(rng.randint(1, 2)):
                    add("reefer" if y == 1 else "container", s * x, 2 * y, z, 1)
        add("crate", s * 3.55, 0, 10)


def reactor(add, w, d, rng):
    # Concentric service loops with breaks between the outer shield banks.
    for z in range(-d + 8, -6, 14):
        add("core", 0, 0, z)
        add("annulus", 0, 5.62, z)
        for s in (-1, 1):
            for dz in (-4, 0, 4):
                add("shield", s * 6.28, 0, z + dz, -s)
            for dz in (-2.7, 2.7):
                add("pier", s * 2.73, 0, z + dz)
    for x in range(-w + 2, w, 4):
        add("shield", x, 0, -d + 0.44)
    for side in (-1, 1):
        for z in range(-d + 2, d, 4):
            add("shield", side * (w - 0.44), 0, z, -side)
        for z in range(9, d - 2, 6):
            add("generator", side * 3.54, 0, z, 1)


def dam(add, w, d, rng):
    add("headgate", 0, 0, -d + 0.21)
    for s in (-1, 1):
        for z in range(-d + 2, d, 4):
            add("clerestory", s * (w - 0.14), 6.6, z, -s)
        for z in range(-d + 4, d, 8):
            if z > -3:
                continue
            add("buttress", s * (w - 2), 0, z, 0 if s > 0 else 2)
        for z in range(-d + 2, -3, 4):
            add("penstock", s * 5.87, 0, z)
        for z in range(-d + 4, -3, 6):
            add("turbine", s * 2.69, 0, z, -s)
        for x in range(10, w - 6, 5):
            for z in range(-d + 4, -3, 6):
                add("turbine", s * x, 0, z, -s)
    for x in range(-w + 2, w, 4):
        add("clerestory", x, 6.6, -d + 0.14)
        for z in range(-d + 4, d, 8):
            add("truss", x, 13.88, z)


BUILDERS = {
    "foundry": foundry,
    "laboratory": laboratory,
    "terminal": terminal,
    "reactor": reactor,
    "dam": dam,
}
