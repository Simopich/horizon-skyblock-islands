//! Skyblock Island Generator (`MIT`, pure `horizon-mod-api`).
//!
//! Server-side Skyblock starter island generator for Horizon:
//! - `/island create` — allocates a spaced spiral grid slot, builds the classic L-shaped
//!   starter island with an oak tree, bedrock anchor, and stocked starter chest, sets spawn,
//!   and teleports the player safely.
//! - `/island home` — teleports the player back to their island spawn point.
//! - `/island reset` — clears the previous island area and rebuilds a fresh starter island.
//! - `/island info` — prints island slot index, coordinates, dimension, and starter tips.
//! - Auto-creates an island on a player's first join when `auto_create_on_first_join = true`.
//! - Persists assignments per player UUID in `<world>/horizon-mod-data/skyblock_islands/islands.toml`.

pub mod config;
pub mod storage;
pub mod template;

use std::sync::Mutex;

use mod_api::{
    BlockPos, BlockUpdateFlags, Compound, Command, Config, ConfigKind, ConfigLoadingEvent,
    ConfigPath, ConfigReloadingEvent, Flow, GlobalPos, Hooks, HostSide, Identifier, LevelRef,
    PlayerLoggedInEvent, PlayerRef, PlayerRespawnConfig, RegisterCommandsEvent,
    RegisterConfigsEvent, RunModCommandEvent, ServerHost, ServerStartedEvent, ServerStoppingEvent,
    SoundSource, Tag, Text, WorldSaveStartEvent,
};

use config::{CONFIG_FILE_NAME, DEFAULT_CONFIG_TOML, MOD_ID, ServerConfig};
use storage::{DATA_FILE_NAME, DEFAULT_DIMENSION, IslandRecord, IslandStore, format_uuid};
use template::{
    CLEAR_MAX_OFFSET, CLEAR_MIN_OFFSET, SPAWN_ROTATION, STARTER_CHEST_ITEMS, chest_position,
    spawn_position, starter_island_blocks,
};

const TELEPORT_SOUND: &str = "minecraft:entity.enderman.teleport";

#[derive(Default)]
pub struct SkyblockIslands {
    config: Mutex<ServerConfig>,
    store: Mutex<IslandStore>,
}

impl SkyblockIslands {
    fn current_config(&self) -> ServerConfig {
        self.config
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn apply_config_text(&self, text: &str) {
        let parsed = ServerConfig::parse_toml(text);
        *self.config.lock().unwrap_or_else(|e| e.into_inner()) = parsed;
    }

    fn ensure_loaded(&self, host: &dyn ServerHost) {
        let already_loaded = self.store.lock().unwrap_or_else(|e| e.into_inner()).loaded;
        if already_loaded {
            return;
        }
        let Ok(path) = ConfigPath::new(DATA_FILE_NAME) else {
            return;
        };
        let loaded = match host.world_data_files().read(&path) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes);
                IslandStore::from_toml(&text)
            }
            Err(_) => IslandStore {
                loaded: true,
                ..Default::default()
            },
        };
        *self.store.lock().unwrap_or_else(|e| e.into_inner()) = loaded;
    }

    fn save_if_dirty(&self, host: &dyn ServerHost) {
        let payload = {
            let store = self.store.lock().unwrap_or_else(|e| e.into_inner());
            if !store.loaded || !store.dirty {
                return;
            }
            store.to_toml()
        };
        let Ok(path) = ConfigPath::new(DATA_FILE_NAME) else {
            return;
        };
        if host
            .world_data_files()
            .write(&path, payload.as_bytes())
            .is_ok()
        {
            self.store.lock().unwrap_or_else(|e| e.into_inner()).dirty = false;
        }
    }

    fn create_or_get_island(
        &self,
        host: &mut dyn ServerHost,
        player: PlayerRef,
        notify_existing: bool,
    ) {
        self.ensure_loaded(host);
        let uuid = player.uuid();
        if let Some(existing) = self
            .store
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(uuid)
            .cloned()
        {
            if notify_existing {
                let _ = player.tell(
                    host,
                    Text::literal(format!(
                        "You already have island #{} at ({}, {}, {}). Use /island home or /island reset.",
                        existing.slot, existing.origin[0], existing.origin[1], existing.origin[2]
                    )),
                );
            }
            return;
        }

        let cfg = self.current_config();
        let dimension = DEFAULT_DIMENSION;
        let Some(level) = host.level(dimension) else {
            let _ = player.tell(
                host,
                Text::literal("Could not access the Overworld level to generate your island."),
            );
            return;
        };

        let island_y = cfg.clamped_island_y(level.height(host));
        let record = self
            .store
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .allocate(uuid, dimension, cfg.island_spacing, island_y);

        build_island(host, level, record.origin, cfg.spawn_starter_chest);
        set_player_respawn(host, player, &record);
        teleport_to_island(host, player, &record);
        self.save_if_dirty(host);

        let _ = player.tell(
            host,
            Text::literal(format!(
                "Welcome to Skyblock! Created island #{} at ({}, {}, {}). Check your starter chest!",
                record.slot, record.origin[0], record.origin[1], record.origin[2]
            )),
        );
    }

    fn send_home(&self, host: &mut dyn ServerHost, player: PlayerRef) {
        self.ensure_loaded(host);
        let record = self
            .store
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(player.uuid())
            .cloned();
        let Some(record) = record else {
            let _ = player.tell(
                host,
                Text::literal("You do not have an island yet. Run /island create to start!"),
            );
            return;
        };

        if teleport_to_island(host, player, &record) {
            let _ = player.action_bar(host, Text::literal("Teleported to your island."));
        } else {
            let _ = player.tell(
                host,
                Text::literal("Failed to teleport to your island. Is its dimension loaded?"),
            );
        }
    }

    fn reset_island(&self, host: &mut dyn ServerHost, player: PlayerRef) {
        self.ensure_loaded(host);
        let cfg = self.current_config();
        if !cfg.allow_reset {
            let _ = player.tell(
                host,
                Text::literal("Island resets are currently disabled by the server configuration."),
            );
            return;
        }

        let uuid = player.uuid();
        let existing = self
            .store
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(uuid)
            .cloned();
        let Some(existing) = existing else {
            self.create_or_get_island(host, player, false);
            return;
        };

        let Some(level) = host.level(&existing.dimension) else {
            let _ = player.tell(
                host,
                Text::literal("Could not access your island's dimension to reset it."),
            );
            return;
        };

        clear_island_area(host, level, existing.origin);
        let new_y = cfg.clamped_island_y(level.height(host));
        let new_origin = [existing.origin[0], new_y, existing.origin[2]];
        build_island(host, level, new_origin, cfg.spawn_starter_chest);

        let updated = self
            .store
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .mark_reset(uuid, &existing.dimension, new_origin)
            .unwrap_or(existing);

        set_player_respawn(host, player, &updated);
        teleport_to_island(host, player, &updated);
        self.save_if_dirty(host);

        let _ = player.tell(
            host,
            Text::literal(format!(
                "Reset island #{} at ({}, {}, {}). Fresh tree and starter chest are ready!",
                updated.slot, updated.origin[0], updated.origin[1], updated.origin[2]
            )),
        );
    }

    fn send_info(&self, host: &mut dyn ServerHost, player: PlayerRef) {
        self.ensure_loaded(host);
        let record = self
            .store
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(player.uuid())
            .cloned();
        let Some(record) = record else {
            let _ = player.tell(
                host,
                Text::literal(
                    "You do not have a Skyblock island yet. Run /island create to generate one.",
                ),
            );
            return;
        };

        let spawn = spawn_position(record.origin);
        let _ = player.tell(
            host,
            Text::literal(format!(
                "Island #{} | Dimension: {} | Anchor: ({}, {}, {}) | Spawn: ({:.1}, {:.1}, {:.1}) | Builds: {}",
                record.slot,
                record.dimension,
                record.origin[0],
                record.origin[1],
                record.origin[2],
                spawn[0],
                spawn[1],
                spawn[2],
                record.created_count,
            )),
        );
        let _ = player.tell(
            host,
            Text::literal(
                "Tip: Build a cobblestone generator with your lava bucket and ice! Use /island home to return.",
            ),
        );
        let _ = player.tell(
            host,
            Text::literal(format!("UUID: {}", format_uuid(record.uuid))),
        );
    }
}

fn ensure_chunks_loaded(host: &mut dyn ServerHost, level: LevelRef, min: [i32; 3], max: [i32; 3]) {
    let min_cx = min[0].div_euclid(16);
    let max_cx = max[0].div_euclid(16);
    let min_cz = min[2].div_euclid(16);
    let max_cz = max[2].div_euclid(16);
    for cx in min_cx..=max_cx {
        for cz in min_cz..=max_cz {
            let _ = level.load_chunk(host, [cx, cz]);
        }
    }
}

fn clear_island_area(host: &mut dyn ServerHost, level: LevelRef, origin: [i32; 3]) {
    let min = [
        origin[0] + CLEAR_MIN_OFFSET[0],
        origin[1] + CLEAR_MIN_OFFSET[1],
        origin[2] + CLEAR_MIN_OFFSET[2],
    ];
    let max = [
        origin[0] + CLEAR_MAX_OFFSET[0],
        origin[1] + CLEAR_MAX_OFFSET[1],
        origin[2] + CLEAR_MAX_OFFSET[2],
    ];
    ensure_chunks_loaded(host, level, min, max);

    let Some(air_key) = host.block_key("minecraft:air") else {
        return;
    };
    let Some(air_state) = host.block_state_default(air_key) else {
        return;
    };
    let flags = BlockUpdateFlags::CLIENTS
        | BlockUpdateFlags::SKIP_BLOCK_ENTITY_SIDE_EFFECTS
        | BlockUpdateFlags::SUPPRESS_DROPS;

    for x in min[0]..=max[0] {
        for y in min[1]..=max[1] {
            for z in min[2]..=max[2] {
                let pos = [x, y, z];
                if level.block_state(host, pos) == Some(air_state) {
                    continue;
                }
                let _ = level.set_block(host, pos, air_state, flags);
            }
        }
    }
}

fn build_island(
    host: &mut dyn ServerHost,
    level: LevelRef,
    origin: [i32; 3],
    spawn_starter_chest: bool,
) {
    let min = [origin[0] - 4, origin[1], origin[2] - 4];
    let max = [origin[0] + 8, origin[1] + 10, origin[2] + 6];
    ensure_chunks_loaded(host, level, min, max);

    let flags = BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS;
    for entry in starter_island_blocks() {
        if !spawn_starter_chest && entry.block_id == "minecraft:chest" {
            continue;
        }
        let Some(block_key) = host.block_key(entry.block_id) else {
            continue;
        };
        let Some(block_state) = host.block_state_default(block_key) else {
            continue;
        };
        let pos = [
            origin[0] + entry.offset[0],
            origin[1] + entry.offset[1],
            origin[2] + entry.offset[2],
        ];
        let _ = level.set_block(host, pos, block_state, flags);
    }

    if spawn_starter_chest {
        stock_starter_chest(host, level, chest_position(origin));
    }
}

fn stock_starter_chest(host: &mut dyn ServerHost, level: LevelRef, chest_pos: [i32; 3]) {
    let Some(chest) = host.block_entity(level, chest_pos) else {
        return;
    };

    let mut items_tag = Vec::with_capacity(STARTER_CHEST_ITEMS.len());
    for entry in STARTER_CHEST_ITEMS {
        let mut item = Compound::new();
        item.insert("Slot".into(), Tag::Byte(entry.slot as i8));
        item.insert("id".into(), Tag::String(entry.item_id.into()));
        item.insert("count".into(), Tag::Int(entry.count as i32));
        items_tag.push(Tag::Compound(item));
    }
    let mut nbt = Compound::new();
    nbt.insert("Items".into(), Tag::List(items_tag));
    let _ = chest.merge_data(host, nbt);
    let _ = chest.set_changed(host);
}

fn set_player_respawn(host: &mut dyn ServerHost, player: PlayerRef, record: &IslandRecord) {
    let Ok(dim_id) = Identifier::try_from(record.dimension.clone()) else {
        return;
    };
    let spawn_block = BlockPos::new(record.origin[0], record.origin[1] + 3, record.origin[2]);
    let respawn = PlayerRespawnConfig {
        position: GlobalPos::new(dim_id, spawn_block),
        yaw: SPAWN_ROTATION[0],
        forced: true,
    };
    let _ = player.set_respawn_config(host, Some(respawn));
}

fn teleport_to_island(host: &mut dyn ServerHost, player: PlayerRef, record: &IslandRecord) -> bool {
    let target = spawn_position(record.origin);
    let entity = player.entity();
    let current_dim = player.dimension(host).map(|d| d.to_string());
    let moved = if current_dim.as_deref() == Some(record.dimension.as_str()) {
        entity.teleport_to(host, target, Some(SPAWN_ROTATION))
    } else {
        entity.teleport_to_level(host, &record.dimension, target, Some(SPAWN_ROTATION))
    };

    if moved {
        let _ = entity.reset_fall_distance(host);
        let _ = player.set_velocity(host, [0.0, 0.0, 0.0]);
        let _ = player.play_sound(host, TELEPORT_SOUND, SoundSource::Players, 0.7, 1.1);
    }
    moved
}

#[mod_api::horizon_mod]
impl Hooks for SkyblockIslands {
    fn register_configs(&self, _host: HostSide<'_>, event: &mut RegisterConfigsEvent<'_>) {
        event.configs.push(
            Config::new(MOD_ID, ConfigKind::Server, DEFAULT_CONFIG_TOML).file(CONFIG_FILE_NAME),
        );
    }

    fn config_loading(&self, _host: HostSide<'_>, event: &mut ConfigLoadingEvent<'_>) {
        if event.config.mod_id == MOD_ID && event.config.kind == ConfigKind::Server {
            self.apply_config_text(&event.config.text);
        }
    }

    fn config_reloading(&self, _host: HostSide<'_>, event: &mut ConfigReloadingEvent<'_>) {
        if event.config.mod_id == MOD_ID && event.config.kind == ConfigKind::Server {
            self.apply_config_text(&event.config.text);
        }
    }

    fn server_started(&self, host: &mut dyn ServerHost, _event: &mut ServerStartedEvent) {
        if let Ok(path) = ConfigPath::new("server.toml")
            && let Ok(bytes) = host.data_files().read(&path)
            && let Ok(text) = std::str::from_utf8(&bytes)
        {
            self.apply_config_text(text);
        }
        self.ensure_loaded(host);
    }

    fn world_save_start(&self, host: &mut dyn ServerHost, _event: &mut WorldSaveStartEvent) {
        self.save_if_dirty(host);
    }

    fn server_stopping(&self, host: &mut dyn ServerHost, _event: &mut ServerStoppingEvent) {
        self.save_if_dirty(host);
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event.commands.push(Command::new("island create"));
        event.commands.push(Command::new("island home"));
        event.commands.push(Command::new("island reset"));
        event.commands.push(Command::new("island info"));
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        let literals = &event.command.literals;
        if literals.first().map(String::as_str) != Some("island") {
            return Flow::Continue;
        }
        let Some(player) = event.command.player() else {
            return Flow::Cancel;
        };

        match literals.get(1).map(String::as_str) {
            Some("create") => self.create_or_get_island(host, player, true),
            Some("home") => self.send_home(host, player),
            Some("reset") => self.reset_island(host, player),
            Some("info") => self.send_info(host, player),
            _ => {
                let _ = player.tell(
                    host,
                    Text::literal("Usage: /island <create|home|reset|info>"),
                );
            }
        }
        Flow::Cancel
    }

    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        if !self.current_config().auto_create_on_first_join {
            return;
        }
        self.ensure_loaded(host);
        let Some(player) = host.player(event.player) else {
            return;
        };
        let has_island = self
            .store
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(event.player)
            .is_some();
        if !has_island {
            self.create_or_get_island(host, player, false);
        }
    }
}
