# Ordnance

What is shot, dropped, thrown and stood on in the arena, in the paints of the resupply stations: cream and gunmetal, orange and teal, hazard stripes, everything worn at its edges. All of it is original, scripted geometry ([`recipes/ordnance.py`](recipes/ordnance.py)).

| Piece | What it is | Frame |
| --- | --- | --- |
| `rocket` | body, warhead and four fins, 0.6 m | flies along +Z, its middle at the origin |
| `shells`, `rockets`, `bullets` | a rack of shells, two rockets in a frame, a can with its belt out | stands on y = 0 |
| `cable` | a metre of rope, one strand lit | runs along +Z |
| `claw` | one of the grapple's three jaws | hinged about X at the origin, bites along +Z |
| `blade` | the energy blade as it is swung, a metre | hilt at the origin, tip along +Z, lit edge toward +X |
| `pad` | the machine a module is made on, 1.2 m within its clamps and 4 cm high where feet go | stands on y = 0 |
| `pad-tick` | one of the twelve lamps round a pad | lies at +Z |
| `point-segment` | a twelfth of the ring round a control point of 5 m radius, a 5.6 cm kerb | the point's middle at the origin, the kerb at +Z |
| `point-post` | a post on that ring, 1.1 m, leaning in | faces the middle along +Z |
| `sign-free`, `sign-blue`, `sign-red`, `sign-contested` | the sign over a control point: open ring, hexagon, triangle, crossed blades | upright, a metre high |

Metres, +Y up. A piece is one mesh of that name, on one painted material (colour, relief, and occlusion with roughness and metal). What shines on it is a second mesh, `<piece>.glow`, without a picture: the client gives it the colour of the weapon, the team or the state.

The client draws them in [`ordnance.rs`](../crates/shooter-client/src/ordnance.rs) and makes the soft light round them itself (`ordnance/soft.rs`): the flame, the beams, the curtain round a control point and the trail of a swing.

## Editing

- `Piece.solid` shapes are the outline and are drawn. `detail=True` lays stripes, bolts and lettering a millimetre over it, for the bake only.
- The client's build refuses a mesh of more than 1,800 triangles for a metre of its longest side, plus 400 ([performance.md](../docs/performance.md), Models).
- Nothing here is solid in the simulation. What a robot walks over stays under 6 cm; posts and clamps stand where they are easily seen.
- `DENSITY` says how much of the atlas a piece gets. What comes close to the camera gets more.
