pub mod argument_type_id_remap;
pub mod attribute_id_remap;
pub mod block_entity_type_id_remap;
pub mod block_state_remap;
pub mod custom_stat_id_remap;
pub mod data_component_type_id_remap;
pub mod enchantment_id_remap;
pub mod entity_id_remap;
pub mod environment_attribute_id_remap;
pub mod item_id_remap;
pub mod menu_id_remap;
pub mod painting_variant_id_remap;
pub mod particle_id_remap;
pub mod recipe_serializer_id_remap;
pub mod sign;
pub mod slot_display_id_remap;
pub mod sound_id_remap;

#[allow(dead_code, reason = "both directions are generated for every registry")]
pub(crate) mod generated_26_3;

use pumpkin_util::version::JavaMinecraftVersion;

/// A current registry id as 26.3 numbers it, which the older tables are keyed by. 26.4 shares the
/// current ids.
pub(crate) fn to_26_3(table: &[u16], id: u16, version: JavaMinecraftVersion) -> u16 {
    if version >= JavaMinecraftVersion::V_26_4 {
        return id;
    }
    table.get(usize::from(id)).copied().unwrap_or(id)
}
