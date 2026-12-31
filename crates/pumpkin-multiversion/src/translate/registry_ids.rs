//! Packets whose layout is stable but whose registry ids are not: AWARD_STATS, COOLDOWN and
//! DAMAGE_EVENT.

use pumpkin_data::{item::Item, statistic::StatisticCategory};
use pumpkin_protocol::{
    VarInt,
    ser::{NetworkReadExt, NetworkReadSliceExt, NetworkWriteExt},
};
use pumpkin_util::version::JavaMinecraftVersion;

use crate::remap::{
    custom_stat_id_remap::remap_custom_stat_id_for_version,
    entity_id_remap::remap_entity_id_for_version, item_id_remap::remap_item_id_for_version,
};
use crate::translate::{
    registry::{current_names, id_remap_or_drop},
    tags::BlockIds,
};

/// AWARD_STATS. Entries naming something the client lacks are left out. Before 1.13 statistics
/// are named by string, so the client gets an empty list.
pub fn award_stats_from_current(
    mut payload: &[u8],
    version: JavaMinecraftVersion,
) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let Some(blocks) = BlockIds::new(version) else {
        out.write_var_int(&VarInt(0)).ok()?;
        return Some(out);
    };
    let mut entries = Vec::new();
    let mut written = 0;
    for _ in 0..payload.get_var_int().ok()?.0 {
        let category = payload.get_var_int().ok()?;
        let id = payload.get_var_int().ok()?;
        let value = payload.get_var_int().ok()?;
        let Some(id) = stat_id(category.0, u16::try_from(id.0).ok()?, &blocks, version) else {
            continue;
        };
        entries.write_var_int(&category).ok()?;
        entries.write_var_int(&VarInt(id as i32)).ok()?;
        entries.write_var_int(&value).ok()?;
        written += 1;
    }
    out.write_var_int(&VarInt(written)).ok()?;
    out.extend_from_slice(&entries);
    Some(out)
}

fn stat_id(
    category: i32,
    id: u16,
    blocks: &BlockIds,
    version: JavaMinecraftVersion,
) -> Option<u32> {
    use StatisticCategory as C;

    Some(if category == C::Mined as i32 {
        blocks.get(u32::from(id))?
    } else if category >= C::Crafted as i32 && category <= C::Dropped as i32 {
        let item = remap_item_id_for_version(id, version);
        // Air stands for an item the client lacks
        u32::from((item != 0).then_some(item)?)
    } else if category == C::Killed as i32 || category == C::KilledBy as i32 {
        u32::from(remap_entity_id_for_version(id, version))
    } else {
        remap_custom_stat_id_for_version(u32::from(id), version)
    })
}

/// COOLDOWN: an item id before the cooldown group of 1.21.2.
pub fn cooldown_from_current(mut payload: &[u8], version: JavaMinecraftVersion) -> Option<Vec<u8>> {
    if version >= JavaMinecraftVersion::V_1_21_2 {
        return Some(payload.to_vec());
    }
    let item = Item::from_registry_key(payload.get_str_borrowed().ok()?)?;
    let id = remap_item_id_for_version(item.id, version);
    let mut out = Vec::new();
    out.write_var_int(&VarInt(i32::from((id != 0).then_some(id)?)))
        .ok()?;
    out.write_var_int(&payload.get_var_int().ok()?).ok()?;
    Some(out)
}

/// DAMAGE_EVENT: the damage type is an index into the registry the client was sent. A type the
/// client lacks becomes `generic`, so the hurt animation still plays.
pub fn damage_event_from_current(
    mut payload: &[u8],
    version: JavaMinecraftVersion,
) -> Option<Vec<u8>> {
    let Some(table) = id_remap_or_drop("damage_type", version) else {
        return Some(payload.to_vec());
    };
    let entity_id = payload.get_var_int().ok()?;
    let damage_type = usize::try_from(payload.get_var_int().ok()?.0).ok()?;
    let damage_type = table.get(damage_type).copied().flatten().or_else(|| {
        let generic = current_names("damage_type")?
            .iter()
            .position(|name| name.ends_with("generic"))?;
        table.get(generic).copied().flatten()
    })?;
    let mut out = Vec::new();
    out.write_var_int(&entity_id).ok()?;
    out.write_var_int(&VarInt(damage_type as i32)).ok()?;
    out.extend_from_slice(payload);
    Some(out)
}

#[cfg(test)]
mod tests {
    use pumpkin_data::Block;

    use super::*;

    const V1_16_5: JavaMinecraftVersion = JavaMinecraftVersion::V_1_16_4;

    fn var_ints(values: &[u32]) -> Vec<u8> {
        let mut out = Vec::new();
        for &value in values {
            out.write_var_int(&VarInt(value as i32)).unwrap();
        }
        out
    }

    #[test]
    fn stats_carry_client_ids() {
        let item = |item: &Item| u32::from(remap_item_id_for_version(item.id, V1_16_5));
        assert_ne!(item(&Item::DIAMOND), u32::from(Item::DIAMOND.id));
        let stone = u32::from(Block::STONE.id.as_u16());
        let payload = var_ints(&[2, 0, stone, 4, 2, u32::from(Item::DIAMOND.id), 7]);
        assert_eq!(
            award_stats_from_current(&payload, V1_16_5),
            // Stone is block 1 in every version.
            Some(var_ints(&[2, 0, 1, 4, 2, item(&Item::DIAMOND), 7]))
        );
        assert_eq!(
            award_stats_from_current(&payload, JavaMinecraftVersion::V_1_12_2),
            Some(vec![0])
        );
    }

    #[test]
    fn cooldown_is_an_item_id_before_1_21_2() {
        let mut payload = Vec::new();
        payload.write_string("minecraft:ender_pearl").unwrap();
        payload.write_var_int(&VarInt(20)).unwrap();
        let pearl = remap_item_id_for_version(Item::ENDER_PEARL.id, V1_16_5);
        assert_eq!(
            cooldown_from_current(&payload, V1_16_5),
            Some(var_ints(&[u32::from(pearl), 20]))
        );
        assert_eq!(
            cooldown_from_current(&payload, JavaMinecraftVersion::V_1_21_2),
            Some(payload.clone())
        );
    }
}
