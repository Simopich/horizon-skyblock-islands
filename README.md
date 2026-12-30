# Skyblock Island Generator (`skyblock_islands`)

A standalone, MIT-licensed, pure `horizon-mod-api` (API `0.2`, server-side WebAssembly) Skyblock starter island generator for **Horizon** (Minecraft `26.4.1`).

## Features

- **Commands** (available to all players, permission level 0):
  - `/island create` — allocates a new spiral grid slot, generates the classic L-shaped Skyblock starter island, stocks the starter chest, sets your forced respawn point, and teleports you safely onto it.
  - `/island home` — teleports you back to your island spawn point with zeroed velocity and reset fall distance.
  - `/island reset` — clears the previous island area (suppressing drops and block-entity spills), rebuilds a clean starter island with a fresh tree and chest, and teleports you back.
  - `/island info` — displays your island slot index, dimension, anchor/spawn coordinates, build count, and starter tips.
- **Classic Starter Island Template**:
  - 27-column L-shaped island (3 layers deep: dirt + grass) with a bedrock anchor at the center `(0, 0, 0)`.
  - Full oak tree (5-log trunk + layered oak canopy).
  - Stocked starter chest containing:
    - `2× minecraft:ice`
    - `1× minecraft:lava_bucket`
    - `2× minecraft:oak_sapling`
    - `8× minecraft:bone_meal`
    - `2× minecraft:sugar_cane`
    - `1× minecraft:cactus`
    - `4× minecraft:melon_slice`
    - `2× minecraft:pumpkin_seeds`
    - `4× minecraft:wheat_seeds`
    - `1× minecraft:brown_mushroom`
    - `1× minecraft:red_mushroom`
    - `4× minecraft:sand`
    - `4× minecraft:bread`
- **Multiplayer Grid Isolation**:
  - Islands are assigned on an outward square spiral: `(0,0), (1,0), (1,1), (0,1), (-1,1), ...` scaled by `island_spacing` (default `512` blocks).
- **Per-World Persistence**:
  - Saves player UUID assignments, slot indices, origins, dimensions, and reset counts to `<world>/horizon-mod-data/skyblock_islands/islands.toml` via Horizon's WASM-safe `world_data_files()` API.
  - Automatically copied, backed up, and deleted alongside the world save.
  - Flushed immediately on create/reset, on `world_save_start`, and on `server_stopping`.
- **Auto-Create on First Join**:
  - Configurable via `auto_create_on_first_join = true` so new players immediately receive an island when logging in.

## Configuration

The mod registers `config/skyblock_islands-server.toml` (auto-created on first run, hot-reloaded when edited):

```toml
island_spacing = 512
island_y = 64
auto_create_on_first_join = true
allow_reset = true
```

| Key | Default | Description |
| --- | --- | --- |
| `island_spacing` | `512` | Distance in blocks between neighboring island centers (minimum: `64`). |
| `island_y` | `64` | Y coordinate of the bedrock anchor beneath each island (clamped to dimension bounds). |
| `auto_create_on_first_join` | `true` | Automatically generate an island and teleport players on their first join. |
| `allow_reset` | `true` | Allow players to run `/island reset`. |

## Creating a Void World on Horizon

`skyblock_islands` generates islands at runtime when players join or run `/island create`. To give players a true empty void around their islands, configure the server's world generator as a flat void preset using `minecraft:the_void`:

1. Create a fresh world (or remove the old `world/` folder after backing it up).
2. In `server.properties`:
   ```properties
   level-type=minecraft\:flat
   generator-settings={"biome":"minecraft\:the_void","layers":[]}
   ```
3. Start the server and install `skyblock_islands.hmod`.
4. (Recommended) Pair with `forgiving_void` so players who slip off their island are rescued with Slow Falling.

## SDK Limitations

- **Runtime worldgen / chunk replacement**: `skyblock_islands` does not override Horizon's default terrain generator directly from WASM; void worlds should be configured via `server.properties` (above) or a datapack.
- **No direct filesystem access on WASM**: `ServerHost::world_dir()` is unavailable in WASM mods, so persistence uses Horizon's sandboxed `ServerHost::world_data_files()` API (`horizon-mod-data/skyblock_islands/islands.toml`).

## Building & Testing

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo horizon-mod build --wasm
cargo horizon-mod check target/horizon-mod/skyblock_islands.hmod
```

## License

MIT — see [LICENSE](LICENSE).
