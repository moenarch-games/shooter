# Skyline

What stands behind the walls of the open yards, Split and Cargo: a works district close by and a city far off, in the paints of the [ordnance](ordnance.md). All of it is original, scripted geometry ([`recipes/skyline.py`](recipes/skyline.py), which takes its paints, its shapes and its baking from [`recipes/ordnance.py`](recipes/ordnance.py)).

| Piece | What it is |
| --- | --- |
| `tower` | a block of control rooms, 46 m and its aerials: two pale shoulders round a dark core with one lit slot |
| `spire` | a relay mast of 88 m: blades round a shaft, lit decks |
| `works` | a smelting hall, 38 m wide: saw-tooth roof, three chimneys, a hopper tower, a pipe bridge |
| `reactor` | a cooling tower of 40 m, a domed block beside it |
| `crane` | a tower crane, 44 m, its jib along the wall |
| `city` | the far city, 150 m wide and 82 m high, for the circle round everything |
| `ground` | 60 m of the floor outside, in plates, with a road |
| `lane` | the chevrons on the yard's own floor |

Metres, +Y up. A piece stands with the middle of its foot at the origin and faces the yard along -Z. It has no back, because nobody gets behind it. A piece is one mesh of its name on one painted material. Beside it come `<piece>.glow`, its windows and strips, and `<piece>.beacon`, the warning lamps of its masts, which have no picture and take their colour from the client, and `<piece>.shadow`, the boxes the sun sees of it.

The client places them in [`skyline.rs`](../crates/shooter-client/src/skyline.rs): which piece stands where behind which wall, how large, and the light in the windows of each map (`ENDS`, `SIDES`, `CITY`, `ICE`, `AMBER`).

## Editing

- From the yard's floor a wall hides what is lower than half its distance behind the wall. Outline and light above 15 m count; what lies below is seen from the galleries only.
- Half of everything is haze (`Lighting::of` in `scene.rs`), so leave small things out, or paint them (`grooves`, `louvres`, `number`).
- `rows` lights some of the windows of a front, always the same ones.
- `DENSITY` says how much of the atlas a piece gets.
