//! Chat, death screen and map packets, whose layouts changed several times.

use pumpkin_data::packet::CURRENT_MC_VERSION;
use pumpkin_protocol::{
    ClientPacket, ConnectionState, VarInt,
    codec::bit_set::BitSet,
    java::client::play::{CMapItemData, MapIcon, MapPatch},
    ser::{NetworkReadExt, NetworkReadSliceExt, NetworkWriteExt},
};
use pumpkin_util::{
    text::{TextComponent, color::NamedColor},
    version::JavaMinecraftVersion,
};

use crate::legacy::{LegacyWriteExt, ids};

const SIGNATURE_LEN: usize = 256;

/// The client's id of a current packet, whatever it was named then.
fn client_id(packet: ids::PacketId, version: JavaMinecraftVersion) -> Option<i32> {
    ids::clientbound_id(ConnectionState::Play, packet.current(), version)
}

fn read_bytes<'a>(payload: &mut &'a [u8], len: usize) -> Option<&'a [u8]> {
    let (bytes, rest) = payload.split_at_checked(len)?;
    *payload = rest;
    Some(bytes)
}

fn read_component(payload: &mut &[u8]) -> Option<TextComponent> {
    payload.get_component(&CURRENT_MC_VERSION).ok()
}

fn read_opt_component(payload: &mut &[u8]) -> Option<Option<TextComponent>> {
    if payload.get_bool().ok()? {
        read_component(payload).map(Some)
    } else {
        Some(None)
    }
}

fn write_opt_component(
    out: &mut Vec<u8>,
    component: Option<&TextComponent>,
    version: JavaMinecraftVersion,
) -> Option<()> {
    out.write_bool(component.is_some()).ok()?;
    if let Some(component) = component {
        out.write_component_legacy(component, &version).ok()?;
    }
    Some(())
}

/// A chat message as the chat type's decoration shows it, for clients that only take it that way.
fn decorate(
    chat_type: i32,
    sender: TextComponent,
    target: Option<TextComponent>,
    content: TextComponent,
) -> TextComponent {
    let target = || target.clone().unwrap_or_else(|| TextComponent::text(""));
    // Registry order, sent as `index + 1`.
    let (key, with) = match chat_type - 1 {
        0 => ("chat.type.text", vec![sender, content]),
        1 => ("chat.type.emote", vec![sender, content]),
        2 => ("commands.message.display.incoming", vec![sender, content]),
        3 => ("commands.message.display.outgoing", vec![target(), content]),
        4 => ("chat.type.announcement", vec![sender, content]),
        5 => ("chat.type.team.text", vec![target(), sender, content]),
        6 => ("chat.type.team.sent", vec![target(), sender, content]),
        // `raw`, which core uses for its own chat format, shows the content alone.
        _ => return content,
    };
    #[expect(deprecated, reason = "the key is picked at run time")]
    let message = TextComponent::translate(key, with);
    if matches!(chat_type - 1, 2 | 3) {
        message.color_named(NamedColor::Gray).italic()
    } else {
        message
    }
}

fn as_system_chat(
    message: &TextComponent,
    version: JavaMinecraftVersion,
) -> Option<(i32, Vec<u8>)> {
    let mut payload = Vec::new();
    payload.write_component(message, &CURRENT_MC_VERSION).ok()?;
    payload.write_bool(false).ok()?;
    super::chat::system_chat_from_current(&payload, version)
}

/// The chat type reference: a registry holder (`id + 1`) since 1.21, the plain id before.
fn write_chat_type(out: &mut Vec<u8>, holder: VarInt, version: JavaMinecraftVersion) -> Option<()> {
    let value = if version >= JavaMinecraftVersion::V_1_21 {
        holder.0
    } else {
        holder.0 - 1
    };
    out.write_var_int(&VarInt(value)).ok()
}

/// `PLAYER_CHAT`: a system message before 1.19.3, no global index before 1.21.5 and a long array
/// filter mask before 26.3.
pub fn player_chat_from_current(
    mut payload: &[u8],
    version: JavaMinecraftVersion,
) -> Option<(i32, Vec<u8>)> {
    let global_index = payload.get_var_int().ok()?;
    let sender = payload.get_uuid().ok()?;
    let index = payload.get_var_int().ok()?;
    let signature = if payload.get_bool().ok()? {
        Some(read_bytes(&mut payload, SIGNATURE_LEN)?)
    } else {
        None
    };
    let message = payload.get_str_borrowed().ok()?;
    let timestamp = payload.get_i64_be().ok()?;
    let salt = payload.get_i64_be().ok()?;
    let previous_start = payload;
    for _ in 0..payload.get_var_int().ok()?.0 {
        if payload.get_var_int().ok()?.0 == 0 {
            read_bytes(&mut payload, SIGNATURE_LEN)?;
        }
    }
    let previous = &previous_start[..previous_start.len() - payload.len()];
    let unsigned = read_opt_component(&mut payload)?;
    let filter = payload.get_var_int().ok()?;
    let mask = if filter.0 == 2 {
        let len = usize::try_from(payload.get_var_int().ok()?.0).ok()?;
        read_bytes(&mut payload, len)?
    } else {
        &[]
    };
    let chat_type = payload.get_var_int().ok()?;
    let sender_name = read_component(&mut payload)?;
    let target_name = read_opt_component(&mut payload)?;

    if version < JavaMinecraftVersion::V_1_19_3 {
        // Fully filtered messages are never sent.
        let content = unsigned.unwrap_or_else(|| TextComponent::text(message.to_string()));
        return as_system_chat(
            &decorate(chat_type.0, sender_name, target_name, content),
            version,
        );
    }

    let mut out = Vec::new();
    if version >= JavaMinecraftVersion::V_1_21_5 {
        out.write_var_int(&global_index).ok()?;
    }
    out.write_uuid(&sender).ok()?;
    out.write_var_int(&index).ok()?;
    out.write_bool(signature.is_some()).ok()?;
    out.extend_from_slice(signature.unwrap_or_default());
    out.write_string(message).ok()?;
    out.write_i64_be(timestamp).ok()?;
    out.write_i64_be(salt).ok()?;
    out.extend_from_slice(previous);
    write_opt_component(&mut out, unsigned.as_ref(), version)?;
    out.write_var_int(&filter).ok()?;
    if filter.0 == 2 {
        let words = mask.chunks(8).map(|chunk| {
            let mut word = [0; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            i64::from_le_bytes(word)
        });
        BitSet(words.collect())
            .encode_with_version(&mut out, &version)
            .ok()?;
    }
    write_chat_type(&mut out, chat_type, version)?;
    out.write_component_legacy(&sender_name, &version).ok()?;
    write_opt_component(&mut out, target_name.as_ref(), version)?;
    Some((
        client_id(ids::clientbound::play::PLAYER_CHAT, version)?,
        out,
    ))
}

/// `DISGUISED_CHAT`: a system message before 1.19.3.
pub fn disguised_chat_from_current(
    mut payload: &[u8],
    version: JavaMinecraftVersion,
) -> Option<(i32, Vec<u8>)> {
    let content = read_component(&mut payload)?;
    let chat_type = payload.get_var_int().ok()?;
    let sender_name = read_component(&mut payload)?;
    let target_name = read_opt_component(&mut payload)?;
    if version < JavaMinecraftVersion::V_1_19_3 {
        return as_system_chat(
            &decorate(chat_type.0, sender_name, target_name, content),
            version,
        );
    }
    let mut out = Vec::new();
    out.write_component_legacy(&content, &version).ok()?;
    write_chat_type(&mut out, chat_type, version)?;
    out.write_component_legacy(&sender_name, &version).ok()?;
    write_opt_component(&mut out, target_name.as_ref(), version)?;
    Some((
        client_id(ids::clientbound::play::DISGUISED_CHAT, version)?,
        out,
    ))
}

/// `PLAYER_COMBAT_KILL`: the death event of `COMBAT_EVENT` before 1.17, with a killer id (none,
/// `-1`) before 1.20. 1.7 shows the death screen from health alone.
pub fn combat_kill_from_current(
    mut payload: &[u8],
    version: JavaMinecraftVersion,
) -> Option<(i32, Vec<u8>)> {
    const ENTITY_DIED: i32 = 2;
    let player_id = payload.get_var_int().ok()?;
    let message = read_component(&mut payload)?;
    let mut out = Vec::new();
    let packet = if version >= JavaMinecraftVersion::V_1_17 {
        ids::clientbound::play::PLAYER_COMBAT_KILL
    } else {
        out.write_var_int(&VarInt(ENTITY_DIED)).ok()?;
        ids::clientbound::play::COMBAT_EVENT
    };
    let id = if version >= JavaMinecraftVersion::V_1_17 {
        client_id(packet, version)?
    } else {
        Some(packet.to_id(version)).filter(|&id| id != -1)?
    };
    out.write_var_int(&player_id).ok()?;
    if version < JavaMinecraftVersion::V_1_20 {
        out.write_i32_be(-1).ok()?;
    }
    out.write_component_legacy(&message, &version).ok()?;
    Some((id, out))
}

/// Map decoration types the client knows; later ones crash or corrupt its icon sheet.
fn map_icon_count(version: JavaMinecraftVersion) -> i32 {
    match version {
        v if v < JavaMinecraftVersion::V_1_9 => 5,
        v if v < JavaMinecraftVersion::V_1_11 => 7,
        v if v < JavaMinecraftVersion::V_1_13 => 10,
        v if v < JavaMinecraftVersion::V_1_20_2 => 27,
        v if v < JavaMinecraftVersion::V_1_20_5 => 34,
        _ => i32::MAX,
    }
}

/// A map colour byte is `base colour * 4 + shade`; unknown base colours become stone.
fn map_color(color: u8, version: JavaMinecraftVersion) -> u8 {
    const STONE: u8 = 11;
    let base_colors = match version {
        v if v < JavaMinecraftVersion::V_1_12 => 36,
        v if v < JavaMinecraftVersion::V_1_16 => 52,
        v if v < JavaMinecraftVersion::V_1_17 => 59,
        _ => return color,
    };
    if color / 4 < base_colors {
        color
    } else {
        STONE * 4 + color % 4
    }
}

/// `MAP_ITEM_DATA`. 1.7 sends maps as item damage columns, which is not translated.
pub fn map_data_from_current(mut payload: &[u8], version: JavaMinecraftVersion) -> Option<Vec<u8>> {
    if version < JavaMinecraftVersion::V_1_8 {
        return None;
    }
    let map_id = payload.get_var_int().ok()?;
    let scale = payload.get_i8().ok()?;
    let locked = payload.get_bool().ok()?;
    let icons = if payload.get_bool().ok()? {
        let mut icons = Vec::new();
        for _ in 0..payload.get_var_int().ok()?.0 {
            let icon_type = payload.get_var_int().ok()?;
            let x = payload.get_i8().ok()?;
            let z = payload.get_i8().ok()?;
            let direction = payload.get_i8().ok()?;
            let name = read_opt_component(&mut payload)?;
            if icon_type.0 < map_icon_count(version) {
                icons.push(MapIcon::new(icon_type, x, z, direction, name));
            }
        }
        Some(icons)
    } else {
        None
    };
    let columns = payload.get_u8().ok()?;
    let colors;
    let patch = if columns > 0 {
        let rows = payload.get_u8().ok()?;
        let x = payload.get_i8().ok()?;
        let z = payload.get_i8().ok()?;
        let len = usize::try_from(payload.get_var_int().ok()?.0).ok()?;
        colors = read_bytes(&mut payload, len)?
            .iter()
            .map(|&color| map_color(color, version))
            .collect::<Vec<_>>();
        Some(MapPatch::new(columns, rows, x, z, &colors))
    } else {
        None
    };
    let mut out = Vec::new();
    // Tracking position is gone since 1.17; vanilla maps have it on.
    CMapItemData::new(map_id, scale, true, locked, icons.as_deref(), patch)
        .write_packet_data(&mut out, &version)
        .ok()?;
    Some(out)
}

/// `PROJECTILE_POWER`: one acceleration since 1.21. 1.20.5 wanted a vector, which the current
/// packet no longer has, and older clients have no packet.
pub fn projectile_power_from_current(
    payload: &[u8],
    version: JavaMinecraftVersion,
) -> Option<Vec<u8>> {
    (version >= JavaMinecraftVersion::V_1_21).then(|| payload.to_vec())
}

/// `CHUNKS_BIOMES`: paletted biome data with current ids, which older clients would misread.
/// Nothing in core sends it.
pub fn chunks_biomes_from_current(_: &[u8], _: JavaMinecraftVersion) -> Option<Vec<u8>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use JavaMinecraftVersion as V;
    use pumpkin_protocol::java::client::play::{
        CCombatDeath, CDisguisedChatMessage, CPlayerChatMessage, FilterType,
    };

    fn current(packet: &impl ClientPacket) -> Vec<u8> {
        let mut out = Vec::new();
        packet
            .write_packet_data(&mut out, &CURRENT_MC_VERSION)
            .expect("serialize");
        out
    }

    fn player_chat() -> Vec<u8> {
        current(&CPlayerChatMessage::new(
            VarInt(7),
            uuid::Uuid::from_u128(1),
            VarInt(3),
            None,
            "hi".into(),
            4,
            5,
            Box::default(),
            None,
            FilterType::PartiallyFiltered(BitSet(Box::new([1]))),
            VarInt(1),
            TextComponent::text("a"),
            None,
        ))
    }

    /// `"a"` as each era writes a plain component.
    fn component(version: V) -> Vec<u8> {
        if version >= V::V_1_20_3 {
            vec![8, 0, 1, b'a']
        } else {
            vec![3, b'"', b'a', b'"']
        }
    }

    fn player_chat_bytes(version: V, global: bool, chat_type: u8, mask: &[u8]) -> Vec<u8> {
        let mut out = if global { vec![7] } else { Vec::new() };
        out.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
        out.extend_from_slice(&[3, 0, 2, b'h', b'i']);
        out.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 5]);
        out.extend_from_slice(&[0, 0, 2]);
        out.extend_from_slice(mask);
        out.push(chat_type);
        out.extend(component(version));
        out.push(0);
        out
    }

    #[test]
    fn player_chat_layout_per_era() {
        let longs: &[u8] = &[1, 0, 0, 0, 0, 0, 0, 0, 1];
        for (version, global, chat_type, mask) in [
            (V::V_26_3, true, 1, &[1, 1][..]),
            (V::V_26_1, true, 1, longs),
            (V::V_1_21_4, false, 1, longs),
            (V::V_1_20_2, false, 0, longs),
        ] {
            let (_, out) = player_chat_from_current(&player_chat(), version).expect("chat");
            assert_eq!(
                out,
                player_chat_bytes(version, global, chat_type, mask),
                "{version:?}"
            );
        }
    }

    #[test]
    fn chat_before_1_19_3_is_a_system_message() {
        for version in [V::V_1_12_2, V::V_1_16_4, V::V_1_19] {
            let (id, out) = player_chat_from_current(&player_chat(), version).expect("chat");
            let system = if version >= V::V_1_19 {
                ids::clientbound::play::SYSTEM_CHAT
            } else {
                ids::clientbound::play::CHAT
            };
            assert_eq!(id, system.to_id(version));
            assert!(String::from_utf8_lossy(&out).contains(r#""translate":"chat.type.text""#));
        }
    }

    #[test]
    fn raw_chat_shows_only_the_content() {
        let a = TextComponent::text("a");
        let raw = i32::from(pumpkin_data::world::RAW) + 1;
        assert_eq!(decorate(raw, TextComponent::empty(), None, a.clone()), a);
    }

    #[test]
    fn disguised_chat_layout_per_era() {
        let a = TextComponent::text("a");
        let payload = current(&CDisguisedChatMessage::new(&a, VarInt(5), &a, None));
        for (version, chat_type) in [(V::V_1_21, 5), (V::V_1_20_3, 4), (V::V_1_20, 4)] {
            let (_, out) = disguised_chat_from_current(&payload, version).expect("chat");
            let c = component(version);
            assert_eq!(
                out,
                [&c[..], &[chat_type], &c, &[0]].concat(),
                "{version:?}"
            );
        }
    }

    #[test]
    fn combat_kill_layout_per_era() {
        let a = TextComponent::text("a");
        let payload = current(&CCombatDeath::new(VarInt(9), &a));
        for (version, prefix) in [
            (V::V_1_16_4, &[2, 9, 255, 255, 255, 255][..]),
            (V::V_1_12_2, &[2, 9, 255, 255, 255, 255]),
            (V::V_1_17, &[9, 255, 255, 255, 255]),
            (V::V_1_20, &[9]),
            (V::V_26_1, &[9]),
        ] {
            let (_, out) = combat_kill_from_current(&payload, version).expect("death");
            assert_eq!(out, [prefix, &component(version)].concat(), "{version:?}");
        }
        assert!(combat_kill_from_current(&payload, V::V_1_7_6).is_none());
    }

    #[test]
    fn map_layout_per_era() {
        let icons = [
            MapIcon::new(VarInt(2), 3, 4, 5, None),
            MapIcon::new(VarInt(26), 0, 0, 0, None),
        ];
        // Base colour 61 (1.17) and 1 (grass), shade 1.
        let colors = [245, 5];
        let payload = current(&CMapItemData::new(
            VarInt(1),
            2,
            true,
            false,
            Some(&icons),
            Some(MapPatch::new(2, 1, 6, 7, &colors)),
        ));
        let out = |version| map_data_from_current(&payload, version).expect("map");
        // Id, scale, [tracking], [locked], [has icons], icons, patch.
        assert_eq!(out(V::V_1_8), [1, 2, 1, 0x25, 3, 4, 2, 1, 6, 7, 2, 45, 5]);
        assert_eq!(
            out(V::V_1_12_2),
            [1, 2, 1, 1, 0x25, 3, 4, 2, 1, 6, 7, 2, 45, 5]
        );
        assert_eq!(
            out(V::V_1_16_4),
            [
                1, 2, 1, 0, 2, 2, 3, 4, 5, 0, 26, 0, 0, 0, 0, 2, 1, 6, 7, 2, 45, 5
            ]
        );
        assert_eq!(out(V::V_26_1), payload);
        assert!(map_data_from_current(&payload, V::V_1_7_6).is_none());
    }
}
