use super::JavaConnectionState;
use pumpkin_data::packet::LOWEST_SUPPORTED_MC_VERSION;
use pumpkin_util::version::JavaMinecraftVersion;

use crate::legacy::ids;
use crate::remap;
use crate::translate::{
    advancement, animation, attribute, block, chat, chunk, commands, entity, entity_data,
    explosion, game_event, inventory, light, login, message, movement, particle, player_info,
    player_spawn, plugin_message, recipe, registry, registry_ids, resource_pack, serverbound,
    sound, tags, team, time,
};

type PayloadTranslator = fn(&[u8], JavaMinecraftVersion) -> Option<Vec<u8>>;
type IdAndPayloadTranslator = fn(&[u8], JavaMinecraftVersion) -> Option<(i32, Vec<u8>)>;

/// The core connection state of the plugin's `state`.
const fn protocol_state(state: JavaConnectionState) -> pumpkin_protocol::ConnectionState {
    use pumpkin_protocol::ConnectionState as P;
    match state {
        JavaConnectionState::Handshake => P::HandShake,
        JavaConnectionState::Status => P::Status,
        JavaConnectionState::Login => P::Login,
        JavaConnectionState::Config => P::Config,
        JavaConnectionState::Play => P::Play,
    }
}

/// Current id of the client's `client_id` in `state`. Ids are only unique within a state.
fn serverbound_id(
    state: JavaConnectionState,
    client_id: i32,
    version: JavaMinecraftVersion,
) -> Option<i32> {
    ids::serverbound_to_current(protocol_state(state), client_id, version)
}

/// Client id of the current `current_id` in `state`. `None` when the client has no such packet.
fn clientbound_id(
    state: JavaConnectionState,
    current_id: i32,
    version: JavaMinecraftVersion,
) -> Option<i32> {
    ids::clientbound_id(protocol_state(state), current_id, version)
}

pub struct PacketTranslator;

impl PacketTranslator {
    /// Translates an incoming play packet ID from the client's version into the current one.
    #[must_use]
    pub fn translate_serverbound_packet_id(
        packet_id: i32,
        version: JavaMinecraftVersion,
    ) -> Option<i32> {
        if version >= LOWEST_SUPPORTED_MC_VERSION {
            return Some(packet_id);
        }
        serverbound_id(JavaConnectionState::Play, packet_id, version)
    }

    /// Translates an outgoing current play packet ID into the client's version.
    #[must_use]
    pub fn translate_clientbound_packet_id(
        current_id: i32,
        version: JavaMinecraftVersion,
    ) -> Option<i32> {
        if version >= LOWEST_SUPPORTED_MC_VERSION {
            return Some(current_id);
        }
        clientbound_id(JavaConnectionState::Play, current_id, version)
    }

    /// Translates a sound ID from 26.3 to the client's version.
    #[must_use]
    pub fn translate_sound_id(sound_id: u16, version: JavaMinecraftVersion) -> u16 {
        remap::sound_id_remap::remap_sound_id_for_version(sound_id, version)
    }

    /// Translates a block state ID from 26.3 to the client's version.
    #[must_use]
    pub fn translate_block_state(state_id: u16, version: JavaMinecraftVersion) -> u16 {
        remap::block_state_remap::remap_block_state_for_version(state_id, version)
    }

    /// Translates an item ID from 26.3 to the client's version.
    #[must_use]
    pub fn translate_item_id(item_id: u16, version: JavaMinecraftVersion) -> u16 {
        remap::item_id_remap::remap_item_id_for_version(item_id, version)
    }

    /// Translates an incoming item ID from the client's version to 26.3.
    #[must_use]
    pub fn translate_item_id_to_server(item_id: u16, version: JavaMinecraftVersion) -> u16 {
        crate::translate::inventory::item_from_client(item_id, version)
    }

    /// Translates an entity type ID from 26.3 to the client's version.
    #[must_use]
    pub fn translate_entity_id(entity_id: u16, version: JavaMinecraftVersion) -> u16 {
        remap::entity_id_remap::remap_entity_id_for_version(entity_id, version)
    }

    /// Translates a particle ID from 26.3 to the client's version.
    #[must_use]
    pub fn translate_particle_id(particle_id: u16, version: JavaMinecraftVersion) -> u16 {
        remap::particle_id_remap::remap_particle_id_for_version(particle_id, version)
    }

    /// Translates a menu ID from 26.3 to the client's version.
    #[must_use]
    pub fn translate_menu_id(menu_id: u8, version: JavaMinecraftVersion) -> u8 {
        remap::menu_id_remap::remap_menu_id_for_version(menu_id, version)
    }

    /// Translates an attribute ID from 26.3 to the client's version.
    #[must_use]
    pub fn translate_attribute_id(attr_id: u8, version: JavaMinecraftVersion) -> u8 {
        remap::attribute_id_remap::remap_attribute_id_for_version(u32::from(attr_id), version) as u8
    }

    /// Translates a custom stat ID from 26.3 to the client's version.
    #[must_use]
    pub fn translate_custom_stat_id(stat_id: u16, version: JavaMinecraftVersion) -> u16 {
        remap::custom_stat_id_remap::remap_custom_stat_id_for_version(u32::from(stat_id), version)
            as u16
    }

    /// Translates a painting variant ID from 26.3 to the client's version.
    #[must_use]
    pub fn translate_painting_variant(variant_id: u32, version: JavaMinecraftVersion) -> u32 {
        remap::painting_variant_id_remap::remap_motive_id_for_version(variant_id, version)
    }

    /// Translates an incoming packet (from an older client to 26.3).
    /// Returns the normalized 26.3 packet ID and potentially translated payload.
    /// `rotation` is the player's yaw and pitch, only read for packets that lack them.
    #[must_use]
    pub fn translate_incoming_packet(
        packet_id: i32,
        raw_payload: &[u8],
        version: JavaMinecraftVersion,
        rotation: impl FnOnce() -> (f32, f32),
    ) -> Option<(i32, Vec<u8>)> {
        if version >= LOWEST_SUPPORTED_MC_VERSION {
            return None;
        }

        let new_id = Self::translate_serverbound_packet_id(packet_id, version)?;
        if new_id == ids::serverbound::play::INTERACT.current() {
            return serverbound::interact_to_current(raw_payload, version);
        }
        if new_id == ids::serverbound::play::PLAYER_COMMAND.current() {
            return serverbound::player_command_to_current(raw_payload, version);
        }
        if new_id == ids::serverbound::play::CLIENT_COMMAND.current() {
            return serverbound::client_command_to_current(raw_payload, version);
        }
        if new_id == ids::serverbound::play::USE_ITEM_ON.current() {
            return serverbound::use_item_on_to_current(raw_payload, version, rotation);
        }
        // Dropped when unreadable: kept as is, the client's item ids would be stored
        if new_id == ids::serverbound::play::SET_CREATIVE_MODE_SLOT.current() {
            return inventory::creative_slot_to_current(raw_payload, version)
                .map(|payload| (new_id, payload));
        }
        if new_id == ids::serverbound::play::CONTAINER_CLICK.current() {
            return inventory::container_click_to_current(raw_payload, version)
                .map(|payload| (new_id, payload));
        }
        let translated_payload =
            serverbound::play_to_current(new_id, raw_payload, version, rotation)
                .unwrap_or_else(|| raw_payload.to_vec());
        Some((new_id, translated_payload))
    }

    /// Translates an incoming pre-play packet (status / login / config) to 26.3. Ids are only
    /// unique within a state, so the lookup is limited to `state`'s table.
    #[must_use]
    pub fn translate_connection_incoming(
        state: JavaConnectionState,
        packet_id: i32,
        raw_payload: &[u8],
        version: JavaMinecraftVersion,
    ) -> Option<(i32, Vec<u8>)> {
        if version >= LOWEST_SUPPORTED_MC_VERSION {
            return None;
        }
        let new_id = serverbound_id(state, packet_id, version)?;

        let translated_payload = match state {
            JavaConnectionState::Login if new_id == ids::serverbound::login::HELLO.current() => {
                login::hello_to_current(raw_payload, version)
            }
            JavaConnectionState::Login if new_id == ids::serverbound::login::KEY.current() => {
                login::key_to_current(raw_payload, version)
            }
            JavaConnectionState::Config
                if new_id == ids::serverbound::config::RESOURCE_PACK.current() =>
            {
                resource_pack::response_to_current(raw_payload, version)
            }
            JavaConnectionState::Config
                if new_id == ids::serverbound::config::CUSTOM_PAYLOAD.current() =>
            {
                plugin_message::to_current(raw_payload, version)
            }
            _ => None,
        };
        Some((
            new_id,
            translated_payload.unwrap_or_else(|| raw_payload.to_vec()),
        ))
    }

    fn connection_outgoing_payload(
        state: JavaConnectionState,
        current_id: i32,
        raw_payload: &[u8],
        version: JavaMinecraftVersion,
    ) -> Option<Vec<u8>> {
        match state {
            JavaConnectionState::Login
                if current_id == ids::clientbound::login::HELLO.current() =>
            {
                login::encryption_request_from_core(raw_payload, version)
            }
            JavaConnectionState::Login
                if current_id == ids::clientbound::login::LOGIN_FINISHED.current() =>
            {
                login::login_success_from_current(raw_payload, version)
            }
            JavaConnectionState::Config
                if current_id == ids::clientbound::config::DISCONNECT.current() =>
            {
                chat::component_from_current(raw_payload, version)
            }
            JavaConnectionState::Config
                if current_id == ids::clientbound::config::RESOURCE_PACK_PUSH.current() =>
            {
                resource_pack::push_from_current(raw_payload, version)
            }
            JavaConnectionState::Config
                if current_id == ids::clientbound::config::UPDATE_TAGS.current() =>
            {
                tags::update_tags_from_current(raw_payload, version)
            }
            JavaConnectionState::Config
                if current_id == ids::clientbound::config::CUSTOM_PAYLOAD.current() =>
            {
                plugin_message::from_current(raw_payload, version)
            }
            _ => None,
        }
    }

    /// Maps an outgoing pre-play 26.3 packet id to the client's id for `state`.
    /// `None` when the packet does not exist for the client and must be dropped.
    #[must_use]
    pub fn translate_connection_outgoing_id(
        state: JavaConnectionState,
        current_id: i32,
        version: JavaMinecraftVersion,
    ) -> Option<i32> {
        if version >= LOWEST_SUPPORTED_MC_VERSION {
            return Some(current_id);
        }
        clientbound_id(state, current_id, version)
    }

    /// Translates an outgoing pre-play 26.3 packet to the client's id and payload.
    /// `None` when the packet does not exist for the client and must be dropped.
    #[must_use]
    pub fn translate_connection_outgoing(
        state: JavaConnectionState,
        current_id: i32,
        raw_payload: &[u8],
        version: JavaMinecraftVersion,
    ) -> Option<(i32, Vec<u8>)> {
        let client_id = Self::translate_connection_outgoing_id(state, current_id, version)?;
        if version >= LOWEST_SUPPORTED_MC_VERSION {
            return Some((client_id, raw_payload.to_vec()));
        }
        if version < JavaMinecraftVersion::V_1_8
            && current_id == ids::clientbound::login::LOGIN_COMPRESSION.current()
        {
            return None;
        }
        if matches!(state, JavaConnectionState::Config)
            && current_id == ids::clientbound::config::REGISTRY_DATA.current()
        {
            let payload = registry::registry_data_from_current(raw_payload, version)?;
            return Some((client_id, payload));
        }
        if matches!(state, JavaConnectionState::Config)
            && current_id == ids::clientbound::config::TRANSFER.current()
        {
            return Some((
                client_id,
                chat::transfer_from_current(raw_payload, version)?,
            ));
        }
        let payload = Self::connection_outgoing_payload(state, current_id, raw_payload, version)
            .unwrap_or_else(|| raw_payload.to_vec());
        Some((client_id, payload))
    }

    /// Translates an outgoing packet (from the current server to an older client): packet id,
    /// plus the payload for packets whose encoding changed.
    #[must_use]
    pub fn translate_outgoing_packet(
        packet_id: i32,
        raw_payload: &[u8],
        version: JavaMinecraftVersion,
    ) -> Option<(i32, Vec<u8>)> {
        if version >= LOWEST_SUPPORTED_MC_VERSION {
            return None;
        }
        if let Some(translate) = Self::play_outgoing_packet(packet_id) {
            return translate(raw_payload, version);
        }

        let client_id = Self::translate_clientbound_packet_id(packet_id, version)?;
        // A 26.3 payload the client cannot read is dropped, not sent
        let payload = match Self::play_outgoing_payload(packet_id) {
            Some(translate) => translate(raw_payload, version)?,
            None => raw_payload.to_vec(),
        };
        Some((client_id, payload))
    }

    /// Packets whose client id depends on the version or payload.
    fn play_outgoing_packet(current_id: i32) -> Option<IdAndPayloadTranslator> {
        use ids::clientbound::play;

        Some(match current_id {
            id if id == play::ADD_ENTITY.current() => entity::add_entity_from_current,
            id if id == play::ENTITY_POSITION_SYNC.current() => {
                movement::position_sync_from_current
            }
            id if id == play::SWING_ANIMATION.current() => animation::swing_from_current,
            id if id == play::PLAYER_CHAT.current() => message::player_chat_from_current,
            id if id == play::DISGUISED_CHAT.current() => message::disguised_chat_from_current,
            id if id == play::PLAYER_COMBAT_KILL.current() => message::combat_kill_from_current,
            id if id == play::SET_TITLE_TEXT.current() => chat::set_title_text_from_current,
            id if id == play::SET_SUBTITLE_TEXT.current() => chat::set_subtitle_text_from_current,
            id if id == play::SET_ACTION_BAR_TEXT.current() => {
                chat::set_action_bar_text_from_current
            }
            id if id == play::SET_TITLES_ANIMATION.current() => {
                chat::set_titles_animation_from_current
            }
            id if id == play::CLEAR_TITLES.current() => chat::clear_titles_from_current,
            id if id == play::PLAYER_INFO_UPDATE.current() => {
                player_info::player_info_packet_from_current
            }
            id if id == play::PLAYER_INFO_REMOVE.current() => {
                player_info::player_info_remove_packet_from_current
            }
            id if id == play::SYSTEM_CHAT.current() => chat::system_chat_from_current,
            id if id == play::SET_CURSOR_ITEM.current() => {
                inventory::set_cursor_item_packet_from_current
            }
            id if id == play::SET_PLAYER_INVENTORY.current() => {
                inventory::set_player_inventory_packet_from_current
            }
            _ => return None,
        })
    }

    /// Payload translation of packets whose layout changed since the client's version.
    fn play_outgoing_payload(current_id: i32) -> Option<PayloadTranslator> {
        use ids::clientbound::play;

        Some(match current_id {
            id if id == play::LOGIN.current() => player_spawn::login_from_current,
            id if id == play::COMMANDS.current() => commands::commands_from_current,
            id if id == play::RESPAWN.current() => player_spawn::respawn_from_current,
            id if id == play::SET_DEFAULT_SPAWN_POSITION.current() => {
                player_spawn::spawn_position_from_current
            }
            id if id == play::UPDATE_ADVANCEMENTS.current() => {
                advancement::update_advancements_from_current
            }
            id if id == play::LEVEL_CHUNK_WITH_LIGHT.current() => chunk::chunk_from_current,
            id if id == play::LIGHT_UPDATE.current() => light::light_update_from_current,
            id if id == play::FORGET_LEVEL_CHUNK.current() => chat::forget_level_chunk_from_current,
            id if id == play::SET_PLAYER_TEAM.current() => team::set_player_team_from_current,
            id if id == play::RESOURCE_PACK_PUSH.current() => resource_pack::push_from_current,
            id if id == play::CUSTOM_PAYLOAD.current() => plugin_message::play_from_current,
            id if id == play::DISCONNECT.current() => chat::component_from_current,
            id if id == play::BOSS_EVENT.current() => chat::boss_bar_from_current,
            id if id == play::MAP_ITEM_DATA.current() => message::map_data_from_current,
            id if id == play::CONTAINER_SET_DATA.current() => {
                inventory::container_set_data_from_current
            }
            id if id == play::PROJECTILE_POWER.current() => message::projectile_power_from_current,
            id if id == play::CHUNKS_BIOMES.current() => message::chunks_biomes_from_current,
            id if id == play::TRANSFER.current() => chat::transfer_from_current,
            id if id == play::TAB_LIST.current() => chat::tab_list_from_current,
            id if id == play::SERVER_DATA.current() => chat::server_data_from_current,
            id if id == play::CHANGE_DIFFICULTY.current() => chat::change_difficulty_from_current,
            id if id == play::KEEP_ALIVE.current() => chat::keep_alive_from_current,
            id if id == play::SET_HELD_SLOT.current() => chat::set_held_slot_from_current,
            id if id == play::SET_HEALTH.current() => chat::set_health_from_current,
            id if id == play::SET_EXPERIENCE.current() => chat::set_experience_from_current,
            id if id == play::ROTATE_HEAD.current() => chat::rotate_head_from_current,
            id if id == play::TAKE_ITEM_ENTITY.current() => chat::take_item_entity_from_current,
            id if id == play::SET_ENTITY_LINK.current() => chat::set_entity_link_from_current,
            id if id == play::SET_DISPLAY_OBJECTIVE.current() => {
                chat::display_objective_from_current
            }
            id if id == play::SET_OBJECTIVE.current() => chat::set_objective_from_current,
            id if id == play::SET_SCORE.current() => chat::set_score_from_current,
            id if id == play::OPEN_SIGN_EDITOR.current() => chat::open_sign_editor_from_current,
            id if id == play::UPDATE_MOB_EFFECT.current() => chat::update_mob_effect_from_current,
            id if id == play::REMOVE_MOB_EFFECT.current() => chat::remove_mob_effect_from_current,
            id if id == play::BLOCK_EVENT.current() => chat::block_event_from_current,
            id if id == play::BLOCK_DESTRUCTION.current() => chat::block_destruction_from_current,
            id if id == play::LEVEL_EVENT.current() => chat::level_event_from_current,
            id if id == play::MOVE_ENTITY_POS.current() => movement::pos_from_current,
            id if id == play::MOVE_ENTITY_POS_ROT.current() => movement::pos_rot_from_current,
            id if id == play::MOVE_ENTITY_ROT.current() => movement::rot_from_current,
            id if id == play::TELEPORT_ENTITY.current() => movement::teleport_entity_from_current,
            id if id == play::SET_ENTITY_MOTION.current() => movement::entity_motion_from_current,
            id if id == play::PLAYER_ROTATION.current() => movement::player_rotation_from_current,
            id if id == play::PLAYER_POSITION.current() => movement::player_position_from_current,
            id if id == play::ANIMATE.current() => animation::animate_from_current,
            id if id == play::SET_TIME.current() => time::set_time_from_current,
            id if id == play::RECIPE_BOOK_ADD.current() => recipe::recipe_book_add_from_current,
            id if id == play::PLACE_GHOST_RECIPE.current() => {
                recipe::place_ghost_recipe_from_current
            }
            id if id == play::UPDATE_RECIPES.current() => recipe::update_recipes_from_current,
            id if id == play::UPDATE_TAGS.current() => tags::play_update_tags_from_current,
            id if id == play::BLOCK_UPDATE.current() => block::block_update_from_current,
            id if id == play::BLOCK_ENTITY_DATA.current() => block::block_entity_data_from_current,
            id if id == play::SECTION_BLOCKS_UPDATE.current() => {
                block::section_blocks_update_from_current
            }
            id if id == play::SET_ENTITY_DATA.current() => {
                entity_data::set_entity_data_from_current
            }
            id if id == play::REMOVE_ENTITIES.current() => {
                entity_data::remove_entities_from_current
            }
            id if id == play::CONTAINER_SET_CONTENT.current() => {
                inventory::container_set_content_from_current
            }
            id if id == play::CONTAINER_SET_SLOT.current() => {
                inventory::container_set_slot_from_current
            }
            id if id == play::SET_EQUIPMENT.current() => inventory::set_equipment_from_current,
            id if id == play::SOUND.current() => sound::sound_from_current,
            id if id == play::EXPLODE.current() => explosion::explode_from_current,
            id if id == play::GAME_EVENT.current() => game_event::game_event_from_current,
            id if id == play::LEVEL_PARTICLES.current() => particle::level_particles_from_current,
            id if id == play::UPDATE_ATTRIBUTES.current() => {
                attribute::update_attributes_from_current
            }
            id if id == play::SOUND_ENTITY.current() => sound::sound_entity_from_current,
            id if id == play::STOP_SOUND.current() => sound::stop_sound_from_current,
            id if id == play::AWARD_STATS.current() => registry_ids::award_stats_from_current,
            id if id == play::COOLDOWN.current() => registry_ids::cooldown_from_current,
            id if id == play::DAMAGE_EVENT.current() => registry_ids::damage_event_from_current,
            id if id == play::MERCHANT_OFFERS.current() => inventory::merchant_offers_from_current,
            id if id == play::OPEN_SCREEN.current() => inventory::open_screen_from_current,
            id if id == play::COMMAND_SUGGESTIONS.current() => {
                commands::command_suggestions_from_current
            }
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pumpkin_data::packet::CURRENT_MC_VERSION;

    const V1_21_11: JavaMinecraftVersion = JavaMinecraftVersion::V_1_21_11;

    /// Ids and bytes below are the 26.3 server's (`assets/` before the 26.4 update).
    #[test]
    fn packets_for_26_3_carry_26_3_ids_and_layouts() {
        use ids::clientbound::play;

        const V26_3: JavaMinecraftVersion = JavaMinecraftVersion::V_26_3;
        let translate = |id: i32, payload: &[u8]| {
            PacketTranslator::translate_outgoing_packet(id, payload, V26_3)
        };

        // `vault`'s first state: 37636 is 35519 in 26.3.
        let block = [0, 0, 0, 0, 0, 0, 0, 0, 0x84, 0xA6, 0x02];
        assert_eq!(
            translate(play::BLOCK_UPDATE.current(), &block),
            Some((8, vec![0, 0, 0, 0, 0, 0, 0, 0, 0xBF, 0x95, 0x02]))
        );
        // Host, port and the var int 26.4 appended.
        assert_eq!(
            translate(play::TRANSFER.current(), &[1, b'a', 5, 0]),
            Some((132, vec![1, b'a', 5]))
        );
        // `diamond` and `zombie`.
        assert_eq!(
            crate::remap::item_id_remap::remap_item_id_for_version(1035, V26_3),
            1012
        );
        assert_eq!(
            crate::remap::item_id_remap::remap_item_id_from_version(1012, V26_3),
            1035
        );
        assert_eq!(
            crate::remap::entity_id_remap::remap_entity_id_for_version(156, V26_3),
            154
        );
    }

    #[test]
    fn encryption_request_for_26_3_stays_in_the_rsa_layout() {
        // Server id, public key, verify token, should authenticate.
        let request = [0, 1, 0xAA, 1, 0xBB, 1];
        assert_eq!(
            crate::translate::login::encryption_request_from_core(
                &request,
                JavaMinecraftVersion::V_26_3
            ),
            Some(request.to_vec())
        );
    }

    #[test]
    fn renamed_packets_use_the_older_row() {
        use ids::{clientbound, serverbound};

        assert_eq!(
            PacketTranslator::translate_clientbound_packet_id(
                clientbound::play::SET_HELD_SLOT.current(),
                V1_21_11
            ),
            Some(clientbound::play::SET_CARRIED_ITEM.to_id(V1_21_11))
        );
        assert_eq!(
            PacketTranslator::translate_serverbound_packet_id(
                serverbound::play::SWING.to_id(V1_21_11),
                V1_21_11
            ),
            Some(serverbound::play::PUNCH.current())
        );
        let v1_20 = JavaMinecraftVersion::V_1_20;
        assert_eq!(
            PacketTranslator::translate_connection_outgoing_id(
                JavaConnectionState::Login,
                clientbound::login::LOGIN_FINISHED.current(),
                v1_20
            ),
            Some(clientbound::login::GAME_PROFILE.to_id(v1_20))
        );
    }

    #[test]
    fn only_new_play_packets_are_missing_for_1_21_11() {
        use ids::clientbound::play;

        let new = [
            play::ADD_TRANSIENT_BLOCK.current(),
            play::GAME_RULE_VALUES.current(),
            play::LOW_DISK_SPACE_WARNING.current(),
            play::POST_EFFECTS.current(),
            play::SWING_ANIMATION.current(),
            play::ADD_ENTITY_MOTION.current(),
        ];
        let current_ids = (0..256).filter(|&id| {
            ids::clientbound_id(
                pumpkin_protocol::ConnectionState::Play,
                id,
                CURRENT_MC_VERSION,
            )
            .is_some()
        });
        for current in current_ids {
            let id = PacketTranslator::translate_clientbound_packet_id(current, V1_21_11);
            assert_eq!(id.is_none(), new.contains(&current), "{current}");
        }
    }

    #[test]
    fn every_1_21_11_serverbound_play_packet_maps() {
        let mapped = |id| PacketTranslator::translate_serverbound_packet_id(id, V1_21_11).is_some();
        let last = (0..256)
            .rfind(|&id| mapped(id))
            .expect("1.21.11 has play packets");
        assert!((0..=last).all(mapped));
    }
}
