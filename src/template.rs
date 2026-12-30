//! Classic Skyblock L-shaped starter island template and starter chest loot.

/// A single block placement relative to an island's bedrock anchor `origin`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RelativeBlock {
    pub offset: [i32; 3],
    pub block_id: &'static str,
}

/// A starter chest slot entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChestItem {
    pub slot: u32,
    pub item_id: &'static str,
    pub count: u32,
}

/// Relative offset of the starter chest (resting on top of the grass layer).
pub const CHEST_OFFSET: [i32; 3] = [0, 3, 3];

/// Relative offset of the oak tree trunk base (resting on top of the grass layer).
pub const TREE_OFFSET: [i32; 3] = [3, 3, 0];

/// Safe player spawn offset above the bedrock anchor `(0, 0, 0)` on top of the grass at `y = 2`.
pub const SPAWN_OFFSET: [f64; 3] = [0.5, 3.0, 0.5];

/// Default spawn rotation `[yaw, pitch]` facing toward the starter chest and oak tree.
pub const SPAWN_ROTATION: [f32; 2] = [-45.0, 12.0];

/// Clearing volume bounds `(min_offset, max_offset)` used by `/island reset`.
pub const CLEAR_MIN_OFFSET: [i32; 3] = [-8, -4, -8];
pub const CLEAR_MAX_OFFSET: [i32; 3] = [10, 16, 10];

/// Classic Skyblock starter chest contents (all valid Minecraft 26.4.1 item IDs).
pub const STARTER_CHEST_ITEMS: &[ChestItem] = &[
    ChestItem { slot: 0, item_id: "minecraft:ice", count: 2 },
    ChestItem { slot: 1, item_id: "minecraft:lava_bucket", count: 1 },
    ChestItem { slot: 2, item_id: "minecraft:oak_sapling", count: 2 },
    ChestItem { slot: 3, item_id: "minecraft:bone_meal", count: 8 },
    ChestItem { slot: 4, item_id: "minecraft:sugar_cane", count: 2 },
    ChestItem { slot: 5, item_id: "minecraft:cactus", count: 1 },
    ChestItem { slot: 6, item_id: "minecraft:melon_slice", count: 4 },
    ChestItem { slot: 7, item_id: "minecraft:pumpkin_seeds", count: 2 },
    ChestItem { slot: 8, item_id: "minecraft:wheat_seeds", count: 4 },
    ChestItem { slot: 9, item_id: "minecraft:brown_mushroom", count: 1 },
    ChestItem { slot: 10, item_id: "minecraft:red_mushroom", count: 1 },
    ChestItem { slot: 11, item_id: "minecraft:sand", count: 4 },
    ChestItem { slot: 12, item_id: "minecraft:bread", count: 4 },
];

/// Compute the world-space spawn position for an island anchor `origin`.
pub fn spawn_position(origin: [i32; 3]) -> [f64; 3] {
    [
        origin[0] as f64 + SPAWN_OFFSET[0],
        origin[1] as f64 + SPAWN_OFFSET[1],
        origin[2] as f64 + SPAWN_OFFSET[2],
    ]
}

/// Compute the world-space block coordinate for the starter chest.
pub fn chest_position(origin: [i32; 3]) -> [i32; 3] {
    [
        origin[0] + CHEST_OFFSET[0],
        origin[1] + CHEST_OFFSET[1],
        origin[2] + CHEST_OFFSET[2],
    ]
}

/// Build the full list of relative blocks for the classic L-shaped Skyblock starter island.
///
/// Layout (27 grass/dirt columns, 3 layers deep):
/// - Arm A: `dx in -1..=4, dz in -1..=1` (6x3)
/// - Arm B: `dx in -1..=1, dz in  2..=4` (3x3)
/// - Bedrock anchor at `(0, 0, 0)`
/// - Oak tree at `(3, 3, 0)` with a 5-log trunk and classic layered canopy
/// - Starter chest at `(0, 3, 3)`
pub fn starter_island_blocks() -> Vec<RelativeBlock> {
    let mut blocks = Vec::with_capacity(160);

    // 1. L-shaped dirt & grass island with bedrock anchor at (0, 0, 0)
    for dx in -1..=4 {
        for dz in -1..=4 {
            let in_arm_a = (-1..=4).contains(&dx) && (-1..=1).contains(&dz);
            let in_arm_b = (-1..=1).contains(&dx) && (2..=4).contains(&dz);
            if !in_arm_a && !in_arm_b {
                continue;
            }
            for dy in 0..=2 {
                let block_id = if dx == 0 && dy == 0 && dz == 0 {
                    "minecraft:bedrock"
                } else if dy == 2 {
                    "minecraft:grass_block"
                } else {
                    "minecraft:dirt"
                };
                blocks.push(RelativeBlock {
                    offset: [dx, dy, dz],
                    block_id,
                });
            }
        }
    }

    // 2. Oak tree canopy (placed before trunk or skipping trunk coords)
    let [tx, ty, tz] = TREE_OFFSET;
    let trunk_top = ty + 4; // 5 logs total: ty..=ty+4

    for layer in 0..=3 {
        let y = ty + 2 + layer;
        let radius: i32 = if layer <= 1 { 2 } else { 1 };
        for lx in -radius..=radius {
            for lz in -radius..=radius {
                // Skip trunk positions inside the canopy
                if lx == 0 && lz == 0 && y <= trunk_top {
                    continue;
                }
                // Chamfer corners on the outer layers for a natural vanilla oak silhouette
                if lx.abs() == radius && lz.abs() == radius {
                    if layer == 3 {
                        continue;
                    }
                    if layer == 2 && (lx + lz).abs() > 1 {
                        continue;
                    }
                    if layer == 1 && lx == 2 && lz == 2 {
                        continue;
                    }
                    if layer == 0 && (lx == -2 && lz == -2) {
                        continue;
                    }
                }
                blocks.push(RelativeBlock {
                    offset: [tx + lx, y, tz + lz],
                    block_id: "minecraft:oak_leaves",
                });
            }
        }
    }

    // 3. Oak tree trunk (5 logs tall)
    for dy in 0..=4 {
        blocks.push(RelativeBlock {
            offset: [tx, ty + dy, tz],
            block_id: "minecraft:oak_log",
        });
    }

    // 4. Starter chest
    blocks.push(RelativeBlock {
        offset: CHEST_OFFSET,
        block_id: "minecraft:chest",
    });

    blocks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_contains_bedrock_tree_and_chest() {
        let blocks = starter_island_blocks();

        let count_id = |id: &str| blocks.iter().filter(|b| b.block_id == id).count();
        assert_eq!(count_id("minecraft:bedrock"), 1);
        assert_eq!(count_id("minecraft:grass_block"), 27);
        assert_eq!(count_id("minecraft:dirt"), 53); // 27 * 2 - 1 bedrock
        assert_eq!(count_id("minecraft:oak_log"), 5);
        assert!(count_id("minecraft:oak_leaves") >= 40);
        assert_eq!(count_id("minecraft:chest"), 1);

        assert!(
            blocks
                .iter()
                .any(|b| b.offset == [0, 0, 0] && b.block_id == "minecraft:bedrock")
        );
        assert!(
            blocks
                .iter()
                .any(|b| b.offset == CHEST_OFFSET && b.block_id == "minecraft:chest")
        );
    }

    #[test]
    fn starter_chest_slots_are_unique_and_in_bounds() {
        let mut seen = std::collections::HashSet::new();
        for item in STARTER_CHEST_ITEMS {
            assert!(item.slot < 27);
            assert!(item.count > 0);
            assert!(item.item_id.starts_with("minecraft:"));
            assert!(seen.insert(item.slot), "duplicate slot {}", item.slot);
        }
    }

    #[test]
    fn spawn_point_is_above_grass_and_bedrock() {
        assert_eq!(spawn_position([512, 64, 0]), [512.5, 67.0, 0.5]);
        assert_eq!(chest_position([512, 64, 0]), [512, 67, 3]);
    }
}
