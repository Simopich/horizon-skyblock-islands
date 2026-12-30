//! Persistent per-player island assignments and spiral grid slot allocation.

use std::collections::BTreeMap;

/// File name inside `<world>/horizon-mod-data/skyblock_islands/`.
pub const DATA_FILE_NAME: &str = "islands.toml";

/// Default dimension where starter islands are generated.
pub const DEFAULT_DIMENSION: &str = "minecraft:overworld";

/// Persistent record for a single player's Skyblock island.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IslandRecord {
    pub uuid: u128,
    pub slot: u32,
    pub dimension: String,
    pub origin: [i32; 3],
    pub created_count: u32,
}

/// In-memory store synchronized to `<world>/horizon-mod-data/skyblock_islands/islands.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IslandStore {
    pub next_slot: u32,
    pub islands: BTreeMap<u128, IslandRecord>,
    pub loaded: bool,
    pub dirty: bool,
}

impl IslandStore {
    pub fn get(&self, uuid: u128) -> Option<&IslandRecord> {
        self.islands.get(&uuid)
    }

    /// Allocate a brand-new island record using the next free spiral grid slot.
    pub fn allocate(&mut self, uuid: u128, dimension: &str, spacing: i32, island_y: i32) -> IslandRecord {
        let slot = self.next_slot;
        self.next_slot = self.next_slot.saturating_add(1);
        let (gx, gz) = spiral_grid_coords(slot);
        let record = IslandRecord {
            uuid,
            slot,
            dimension: dimension.to_owned(),
            origin: [
                gx.saturating_mul(spacing),
                island_y,
                gz.saturating_mul(spacing),
            ],
            created_count: 1,
        };
        self.islands.insert(uuid, record.clone());
        self.dirty = true;
        record
    }

    /// Update an existing player record after `/island reset`, preserving their slot index.
    pub fn mark_reset(&mut self, uuid: u128, dimension: &str, new_origin: [i32; 3]) -> Option<IslandRecord> {
        let record = self.islands.get_mut(&uuid)?;
        record.dimension = dimension.to_owned();
        record.origin = new_origin;
        record.created_count = record.created_count.saturating_add(1);
        self.dirty = true;
        Some(record.clone())
    }

    /// Serialize the store into clean, human-readable TOML.
    pub fn to_toml(&self) -> String {
        let mut out = String::new();
        out.push_str("# Skyblock Island Generator world data (managed automatically)\n");
        out.push_str(&format!("next_slot = {}\n", self.next_slot));

        for record in self.islands.values() {
            out.push_str("\n[[island]]\n");
            out.push_str(&format!("uuid = \"{}\"\n", format_uuid(record.uuid)));
            out.push_str(&format!("slot = {}\n", record.slot));
            out.push_str(&format!("dimension = \"{}\"\n", escape_toml_string(&record.dimension)));
            out.push_str(&format!("origin_x = {}\n", record.origin[0]));
            out.push_str(&format!("origin_y = {}\n", record.origin[1]));
            out.push_str(&format!("origin_z = {}\n", record.origin[2]));
            out.push_str(&format!("created_count = {}\n", record.created_count));
        }

        out
    }

    /// Parse the store from TOML. Unknown fields are ignored; malformed entries are skipped.
    pub fn from_toml(text: &str) -> Self {
        let mut store = Self {
            next_slot: 0,
            islands: BTreeMap::new(),
            loaded: true,
            dirty: false,
        };

        let mut current: Option<PartialRecord> = None;

        for raw_line in text.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line == "[[island]]" {
                if let Some(record) = current.take().and_then(PartialRecord::finish) {
                    store.insert_loaded(record);
                }
                current = Some(PartialRecord::default());
                continue;
            }
            let Some((key, raw_value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim();
            let value = raw_value.trim();

            if let Some(partial) = current.as_mut() {
                match key {
                    "uuid" => {
                        if let Some(unquoted) = unquote_toml_string(value) {
                            partial.uuid = parse_uuid(&unquoted);
                        }
                    }
                    "slot" => partial.slot = value.parse::<u32>().ok(),
                    "dimension" => {
                        if let Some(unquoted) = unquote_toml_string(value) {
                            partial.dimension = Some(unquoted);
                        }
                    }
                    "origin_x" => partial.origin_x = value.parse::<i32>().ok(),
                    "origin_y" => partial.origin_y = value.parse::<i32>().ok(),
                    "origin_z" => partial.origin_z = value.parse::<i32>().ok(),
                    "created_count" => partial.created_count = value.parse::<u32>().ok(),
                    _ => {}
                }
            } else if key == "next_slot"
                && let Ok(parsed) = value.parse::<u32>()
            {
                store.next_slot = parsed;
            }
        }

        if let Some(record) = current.take().and_then(PartialRecord::finish) {
            store.insert_loaded(record);
        }

        store
    }

    fn insert_loaded(&mut self, record: IslandRecord) {
        let min_next = record.slot.saturating_add(1);
        if self.next_slot < min_next {
            self.next_slot = min_next;
        }
        self.islands.insert(record.uuid, record);
    }
}

#[derive(Default)]
struct PartialRecord {
    uuid: Option<u128>,
    slot: Option<u32>,
    dimension: Option<String>,
    origin_x: Option<i32>,
    origin_y: Option<i32>,
    origin_z: Option<i32>,
    created_count: Option<u32>,
}

impl PartialRecord {
    fn finish(self) -> Option<IslandRecord> {
        Some(IslandRecord {
            uuid: self.uuid?,
            slot: self.slot?,
            dimension: self.dimension.unwrap_or_else(|| DEFAULT_DIMENSION.to_owned()),
            origin: [self.origin_x?, self.origin_y?, self.origin_z?],
            created_count: self.created_count.unwrap_or(1).max(1),
        })
    }
}

/// Map a zero-based slot index to unique `(x, z)` coordinates on an outward square spiral.
///
/// Sequence: `(0,0), (1,0), (1,1), (0,1), (-1,1), (-1,0), (-1,-1), (0,-1), (1,-1), ...`
pub fn spiral_grid_coords(slot: u32) -> (i32, i32) {
    if slot == 0 {
        return (0, 0);
    }
    let mut x: i32 = 0;
    let mut z: i32 = 0;
    let mut dx: i32 = 1;
    let mut dz: i32 = 0;
    let mut segment_length: u32 = 1;
    let mut segment_passed: u32 = 0;
    let mut segments_done: u32 = 0;

    for _ in 0..slot {
        x += dx;
        z += dz;
        segment_passed += 1;
        if segment_passed == segment_length {
            segment_passed = 0;
            // Rotate 90 degrees: (1,0) -> (0,1) -> (-1,0) -> (0,-1)
            let next_dx = -dz;
            let next_dz = dx;
            dx = next_dx;
            dz = next_dz;
            segments_done += 1;
            if segments_done.is_multiple_of(2) {
                segment_length += 1;
            }
        }
    }

    (x, z)
}

/// Format a `u128` UUID as canonical hyphenated lowercase hex.
pub fn format_uuid(uuid: u128) -> String {
    let hex = format!("{uuid:032x}");
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

/// Parse a hyphenated or bare 32-character hex UUID into `u128`.
pub fn parse_uuid(text: &str) -> Option<u128> {
    let compact: String = text.chars().filter(|c| *c != '-').collect();
    if compact.len() != 32 {
        return None;
    }
    u128::from_str_radix(&compact, 16).ok()
}

fn escape_toml_string(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

fn unquote_toml_string(value: &str) -> Option<String> {
    let inner = value.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::with_capacity(inner.len());
    let mut escaped = false;
    for ch in inner.chars() {
        if escaped {
            out.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else {
            out.push(ch);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn spiral_coords_are_unique_and_start_at_origin() {
        let first_nine: Vec<(i32, i32)> = (0..9).map(spiral_grid_coords).collect();
        assert_eq!(
            first_nine,
            vec![
                (0, 0),
                (1, 0),
                (1, 1),
                (0, 1),
                (-1, 1),
                (-1, 0),
                (-1, -1),
                (0, -1),
                (1, -1),
            ]
        );

        let unique: HashSet<(i32, i32)> = (0..200).map(spiral_grid_coords).collect();
        assert_eq!(unique.len(), 200);
    }

    #[test]
    fn uuid_round_trips() {
        let id = 0x1234_5678_9abc_def0_0fed_cba9_8765_4321u128;
        let formatted = format_uuid(id);
        assert_eq!(formatted, "12345678-9abc-def0-0fed-cba987654321");
        assert_eq!(parse_uuid(&formatted), Some(id));
        assert_eq!(parse_uuid("123456789abcdef00fedcba987654321"), Some(id));
        assert_eq!(parse_uuid("not-a-uuid"), None);
    }

    #[test]
    fn store_toml_round_trips() {
        let mut store = IslandStore::default();
        let a = store.allocate(1, "minecraft:overworld", 512, 64);
        let b = store.allocate(2, "minecraft:overworld", 512, 64);
        assert_eq!(a.origin, [0, 64, 0]);
        assert_eq!(b.origin, [512, 64, 0]);

        let text = store.to_toml();
        let loaded = IslandStore::from_toml(&text);
        assert_eq!(loaded.next_slot, 2);
        assert_eq!(loaded.islands, store.islands);
        assert!(loaded.loaded);
        assert!(!loaded.dirty);
    }
}
