//! Server configuration for Skyblock Island Generator (`config/skyblock_islands-server.toml`).

pub const MOD_ID: &str = "skyblock_islands";
pub const CONFIG_FILE_NAME: &str = "skyblock_islands-server.toml";

/// Minimum allowed spacing between neighboring island centers (in blocks).
pub const MIN_ISLAND_SPACING: i32 = 64;
/// Default spacing between neighboring island centers (in blocks).
pub const DEFAULT_ISLAND_SPACING: i32 = 512;
/// Default Y level for the bedrock anchor beneath each starter island.
pub const DEFAULT_ISLAND_Y: i32 = 64;

/// Default TOML written to `config/skyblock_islands-server.toml` when missing.
pub const DEFAULT_CONFIG_TOML: &str = r#"# Skyblock Island Generator server configuration
# Reloads automatically when modified on disk.

# Distance in blocks between island grid slots (minimum: 64).
island_spacing = 512

# Y coordinate of the bedrock anchor beneath each starter island.
# Automatically clamped inside the target dimension's build height.
island_y = 64

# Automatically generate an island and teleport players on their first join.
auto_create_on_first_join = true

# Allow players to rebuild their starter island with /island reset.
allow_reset = true

# Place and stock the classic Skyblock starter chest (ice, lava, saplings, seeds, etc.).
# Set to false for harder packs like SkyForge: Horizon that start with only grass, dirt, and a tree.
spawn_starter_chest = true
"#;

/// Runtime server configuration parsed from `skyblock_islands-server.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerConfig {
    pub island_spacing: i32,
    pub island_y: i32,
    pub auto_create_on_first_join: bool,
    pub allow_reset: bool,
    pub spawn_starter_chest: bool,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            island_spacing: DEFAULT_ISLAND_SPACING,
            island_y: DEFAULT_ISLAND_Y,
            auto_create_on_first_join: true,
            allow_reset: true,
            spawn_starter_chest: true,
        }
    }
}

impl ServerConfig {
    /// Parse key-value TOML lines, falling back to defaults for omitted or invalid keys.
    pub fn parse_toml(text: &str) -> Self {
        let mut cfg = Self::default();
        for raw_line in text.lines() {
            let line = strip_inline_comment(raw_line).trim();
            if line.is_empty() || line.starts_with('[') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim();
            let value = value.trim();
            match key {
                "island_spacing" => {
                    if let Ok(parsed) = value.replace('_', "").parse::<i32>() {
                        cfg.island_spacing = parsed.max(MIN_ISLAND_SPACING);
                    }
                }
                "island_y" => {
                    if let Ok(parsed) = value.replace('_', "").parse::<i32>() {
                        cfg.island_y = parsed;
                    }
                }
                "auto_create_on_first_join" => {
                    if let Some(parsed) = parse_bool(value) {
                        cfg.auto_create_on_first_join = parsed;
                    }
                }
                "allow_reset" => {
                    if let Some(parsed) = parse_bool(value) {
                        cfg.allow_reset = parsed;
                    }
                }
                "spawn_starter_chest" => {
                    if let Some(parsed) = parse_bool(value) {
                        cfg.spawn_starter_chest = parsed;
                    }
                }
                _ => {}
            }
        }
        cfg
    }

    /// Clamp `island_y` inside a dimension's `(min_y, height)` so the entire island and oak tree fit.
    pub fn clamped_island_y(&self, level_height: Option<(i32, i32)>) -> i32 {
        match level_height {
            Some((min_y, height)) if height > 24 => {
                let low = min_y + 4;
                let high = min_y + height - 16;
                self.island_y.clamp(low, high)
            }
            _ => self.island_y,
        }
    }
}

fn parse_bool(value: &str) -> Option<bool> {
    match value {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

fn strip_inline_comment(line: &str) -> &str {
    let mut in_quotes = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if in_quotes {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_quotes = false;
            }
        } else if ch == '"' {
            in_quotes = true;
        } else if ch == '#' {
            return &line[..idx];
        }
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_toml_round_trips() {
        let cfg = ServerConfig::parse_toml(DEFAULT_CONFIG_TOML);
        assert_eq!(cfg, ServerConfig::default());
    }

    #[test]
    fn parses_overrides_and_clamps_spacing() {
        let text = r#"
            island_spacing = 16 # too small
            island_y = 96
            auto_create_on_first_join = false
            allow_reset = false
        "#;
        let cfg = ServerConfig::parse_toml(text);
        assert_eq!(cfg.island_spacing, MIN_ISLAND_SPACING);
        assert_eq!(cfg.island_y, 96);
        assert!(!cfg.auto_create_on_first_join);
        assert!(!cfg.allow_reset);
    }

    #[test]
    fn clamps_island_y_to_dimension_bounds() {
        let low = ServerConfig {
            island_y: -100,
            ..Default::default()
        };
        assert_eq!(low.clamped_island_y(Some((-64, 384))), -60);

        let high = ServerConfig {
            island_y: 400,
            ..Default::default()
        };
        assert_eq!(high.clamped_island_y(Some((-64, 384))), 304);
    }
}
