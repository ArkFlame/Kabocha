//! COMMANDS.

use pumpkin_data::command_registry::suggestion_type;
use pumpkin_protocol::{
    VarInt,
    java::client::play::{ArgumentType, StringProtoArgBehavior},
    ser::{NetworkReadExt, NetworkReadSliceExt, NetworkWriteExt},
};
use pumpkin_util::{identifier::Identifier, version::JavaMinecraftVersion};

use crate::remap::argument_type_id_remap::remap_argument_type_id_for_version;
use crate::translate::registry::client_lacks_registry;

const FLAG_ARGUMENT: u8 = 2;
const FLAG_HAS_REDIRECT: u8 = 8;
const FLAG_HAS_SUGGESTION_TYPE: u8 = 16;
/// New in 1.21.6.
const FLAG_IS_RESTRICTED: u8 = 32;
/// `brigadier:string`, the fallback of argument types the client lacks.
const STRING_ID: u32 = 5;

/// Rebuilds the 26.3 argument type from its registry id. Before 1.19 the parser itself is a
/// string, so only the variant matters; field values are placeholders and are never read.
fn argument_type_for_id(id: u32) -> Option<ArgumentType> {
    let resource = || Identifier::vanilla_static("");
    Some(match id {
        0 => ArgumentType::Bool,
        1 => ArgumentType::Float {
            min: None,
            max: None,
        },
        2 => ArgumentType::Double {
            min: None,
            max: None,
        },
        3 => ArgumentType::Integer {
            min: None,
            max: None,
        },
        4 => ArgumentType::Long {
            min: None,
            max: None,
        },
        5 => ArgumentType::String(StringProtoArgBehavior::SingleWord),
        6 => ArgumentType::Entity { flags: 0 },
        7 => ArgumentType::GameProfile,
        8 => ArgumentType::BlockPos,
        9 => ArgumentType::ColumnPos,
        10 => ArgumentType::Vec3 {
            center_correct: true,
        },
        11 => ArgumentType::Vec2 {
            center_correct: true,
        },
        12 => ArgumentType::BlockState,
        13 => ArgumentType::BlockPredicate,
        14 => ArgumentType::ItemStack,
        15 => ArgumentType::ItemPredicate,
        16 => ArgumentType::Color,
        17 => ArgumentType::HexColor,
        18 => ArgumentType::Component,
        19 => ArgumentType::Style,
        20 => ArgumentType::Message,
        21 => ArgumentType::NbtCompound,
        22 => ArgumentType::NbtTag,
        23 => ArgumentType::NbtPath,
        24 => ArgumentType::Objective,
        25 => ArgumentType::ObjectiveCriteria,
        26 => ArgumentType::Operation,
        27 => ArgumentType::Particle,
        28 => ArgumentType::Angle,
        29 => ArgumentType::Rotation,
        30 => ArgumentType::ScoreboardSlot,
        31 => ArgumentType::ScoreHolder { flags: 0 },
        32 => ArgumentType::Swizzle,
        33 => ArgumentType::Team,
        34 => ArgumentType::ItemSlot,
        35 => ArgumentType::ItemSlots,
        36 => ArgumentType::ResourceLocation,
        37 => ArgumentType::Function,
        38 => ArgumentType::EntityAnchor,
        39 => ArgumentType::IntRange,
        40 => ArgumentType::FloatRange,
        41 => ArgumentType::Dimension,
        42 => ArgumentType::Gamemode,
        43 => ArgumentType::Time {
            min: 0,
            max: i32::MAX,
        },
        44 => ArgumentType::ResourceOrTag {
            identifier: resource(),
        },
        45 => ArgumentType::ResourceOrTagKey {
            identifier: resource(),
        },
        46 => ArgumentType::Resource {
            identifier: resource(),
        },
        47 => ArgumentType::ResourceKey {
            identifier: resource(),
        },
        48 => ArgumentType::ResourceSelector {
            identifier: resource(),
        },
        49 => ArgumentType::TemplateMirror,
        50 => ArgumentType::TemplateRotation,
        51 => ArgumentType::Heightmap,
        52 => ArgumentType::LootTable { context: 0 },
        53 => ArgumentType::LootPredicate { context: 0 },
        54 => ArgumentType::LootModifier { context: 0 },
        55 => ArgumentType::ContextFloatProvider { context: 0 },
        56 => ArgumentType::ContextIntProvider { context: 0 },
        57 => ArgumentType::SlotSource { context: 0 },
        58 => ArgumentType::Dialog,
        59 => ArgumentType::Feature,
        60 => ArgumentType::SwingAnimation,
        61 => ArgumentType::Uuid,
        _ => return None,
    })
}

eras! {
    pub enum CommandsFormat {
        /// Parser names are namespaced identifiers.
        Identifiers = V_1_7_2,
        /// Argument type ids.
        V1_19 = V_1_19,
        /// Time arguments carry a minimum.
        V1_19_4 = V_1_19_4,
        /// Restricted flag.
        V1_21_6 = V_1_21_6,
    }
}

/// Properties following an argument type id, as core writes them.
enum Properties {
    None,
    /// Flags, then a min and max of the given size.
    Range(usize),
    VarInt,
    Byte,
    /// Time minimum.
    Int,
    /// Registry id. `lookup`: the client resolves the registry when building the node.
    Registry {
        lookup: bool,
    },
}

fn properties(id: u32) -> Properties {
    let id = id as i32;
    let of = |argument: ArgumentType| argument.to_id(&JavaMinecraftVersion::V_26_3);
    let resource = || Identifier::vanilla_static("");
    if id
        == of(ArgumentType::Float {
            min: None,
            max: None,
        })
        || id
            == of(ArgumentType::Integer {
                min: None,
                max: None,
            })
    {
        Properties::Range(4)
    } else if id
        == of(ArgumentType::Double {
            min: None,
            max: None,
        })
        || id
            == of(ArgumentType::Long {
                min: None,
                max: None,
            })
    {
        Properties::Range(8)
    } else if id == of(ArgumentType::String(StringProtoArgBehavior::SingleWord)) {
        Properties::VarInt
    } else if id == of(ArgumentType::Entity { flags: 0 })
        || id == of(ArgumentType::ScoreHolder { flags: 0 })
    {
        Properties::Byte
    } else if id
        == of(ArgumentType::Time {
            min: 0,
            max: i32::MAX,
        })
    {
        Properties::Int
    } else if id
        == of(ArgumentType::ResourceOrTag {
            identifier: resource(),
        })
        || id
            == of(ArgumentType::Resource {
                identifier: resource(),
            })
    {
        Properties::Registry { lookup: true }
    } else if id
        == of(ArgumentType::ResourceOrTagKey {
            identifier: resource(),
        })
        || id
            == of(ArgumentType::ResourceKey {
                identifier: resource(),
            })
    {
        Properties::Registry { lookup: false }
    } else {
        Properties::None
    }
}

/// Copies or drops an argument's properties. `write` is false when the argument became a string.
fn copy_properties(
    read: &mut &[u8],
    out: &mut Vec<u8>,
    properties: &Properties,
    write: bool,
    format: CommandsFormat,
) -> Option<()> {
    let mut sink = Vec::new();
    let target = if write { out } else { &mut sink };
    match properties {
        Properties::None => {}
        Properties::Range(size) => {
            let flags = read.get_u8().ok()?;
            target.write_u8(flags).ok()?;
            let count = usize::from(flags & 1) + usize::from((flags >> 1) & 1);
            target
                .write_slice(read.read_slice_borrowed(count * size).ok()?)
                .ok()?;
        }
        Properties::VarInt => target.write_var_int(&read.get_var_int().ok()?).ok()?,
        Properties::Byte => target.write_u8(read.get_u8().ok()?).ok()?,
        Properties::Int => {
            let min = read.get_i32_be().ok()?;
            if format >= CommandsFormat::V1_19_4 {
                target.write_i32_be(min).ok()?;
            }
        }
        Properties::Registry { .. } => target.write_string(read.get_str_borrowed().ok()?).ok()?,
    }
    Some(())
}

/// COMMANDS before 1.19: Brigadier parsers are namespaced strings (`brigadier:integer`,
/// `minecraft:entity`, ...), not registry ids. Types the client lacks are written as a
/// quotable string, matching the reference writer's identifier table.
fn commands_identifiers_from_current(
    mut payload: &[u8],
    version: JavaMinecraftVersion,
) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let count = payload.get_var_int().ok()?;
    out.write_var_int(&count).ok()?;
    for _ in 0..count.0 {
        let mut flags = payload.get_u8().ok()?;
        flags &= !FLAG_IS_RESTRICTED;
        out.write_u8(flags).ok()?;
        let children = payload.get_list(|read| read.get_var_int()).ok()?;
        out.write_list(&children, |out, child| out.write_var_int(child))
            .ok()?;
        if flags & FLAG_HAS_REDIRECT != 0 {
            out.write_var_int(&payload.get_var_int().ok()?).ok()?;
        }
        if flags & 3 != 0 {
            out.write_string(payload.get_str_borrowed().ok()?).ok()?;
        }
        if flags & 3 == FLAG_ARGUMENT {
            let id = payload.get_var_int().ok()?.0 as u32;
            let current = properties(id);
            let (identifier, is_string) =
                argument_type_for_id(id)?.legacy_identifier_name_for_version(&version);
            out.write_string(identifier).ok()?;
            if is_string {
                // A string parser carries the word/phrase behaviour. A type remapped to a
                // string has no such value, so consume its current properties and write 0.
                let behavior = if matches!(current, Properties::VarInt) {
                    payload.get_var_int().ok()?
                } else {
                    let mut sink = Vec::new();
                    copy_properties(
                        &mut payload,
                        &mut sink,
                        &current,
                        false,
                        CommandsFormat::Identifiers,
                    )?;
                    VarInt(0)
                };
                out.write_var_int(&behavior).ok()?;
            } else if id == 4 && version < JavaMinecraftVersion::V_1_14 {
                // Before 1.14 a bounded long uses 32-bit bounds, not 64-bit ones.
                let flags = payload.get_u8().ok()?;
                out.write_u8(flags).ok()?;
                if flags & 1 != 0 {
                    let min = payload
                        .get_i64_be()
                        .ok()?
                        .clamp(i64::from(i32::MIN), i64::from(i32::MAX));
                    out.write_i32_be(min as i32).ok()?;
                }
                if flags & 2 != 0 {
                    let max = payload
                        .get_i64_be()
                        .ok()?
                        .clamp(i64::from(i32::MIN), i64::from(i32::MAX));
                    out.write_i32_be(max as i32).ok()?;
                }
            } else {
                copy_properties(
                    &mut payload,
                    &mut out,
                    &current,
                    true,
                    CommandsFormat::Identifiers,
                )?;
            }
        }
        if flags & FLAG_HAS_SUGGESTION_TYPE != 0 {
            out.write_string(payload.get_str_borrowed().ok()?).ok()?;
        }
    }
    out.write_var_int(&payload.get_var_int().ok()?).ok()?;
    Some(out)
}

/// COMMAND_SUGGESTIONS (TAB_COMPLETE). Before 1.13 the transaction id, start, length and tooltips
/// are dropped; before 1.20.3 tooltips are JSON.
pub fn command_suggestions_from_current(
    mut payload: &[u8],
    version: JavaMinecraftVersion,
) -> Option<Vec<u8>> {
    let flattened = version >= JavaMinecraftVersion::V_1_13;
    let mut out = Vec::new();
    for _ in 0..3 {
        let value = payload.get_var_int().ok()?;
        if flattened {
            out.write_var_int(&value).ok()?;
        }
    }
    let count = payload.get_var_int().ok()?;
    out.write_var_int(&count).ok()?;
    for _ in 0..count.0 {
        out.write_string(payload.get_str_borrowed().ok()?).ok()?;
        let tooltip = if payload.get_bool().ok()? {
            Some(
                payload
                    .get_component(&pumpkin_data::packet::CURRENT_MC_VERSION)
                    .ok()?,
            )
        } else {
            None
        };
        if flattened {
            out.write_bool(tooltip.is_some()).ok()?;
            if let Some(tooltip) = &tooltip {
                out.write_component(tooltip, &version).ok()?;
            }
        }
    }
    Some(out)
}

/// TAB_COMPLETE before 1.13 serverbound: the client sends only its text, so the current reader's
/// transaction id is prepended as zero.
pub fn tab_complete_to_current(mut payload: &[u8]) -> Option<Vec<u8>> {
    let text = payload.get_str_borrowed().ok()?;
    let mut out = Vec::new();
    out.write_var_int(&VarInt(0)).ok()?;
    out.write_string(text).ok()?;
    Some(out)
}

/// Core writes the 26.4 layout: argument and suggestion types as `command_registries` ids.
/// Everything below reads 26.3's.
fn commands_to_26_3(mut payload: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let count = payload.get_var_int().ok()?;
    out.write_var_int(&count).ok()?;
    for _ in 0..count.0 {
        let flags = payload.get_u8().ok()?;
        out.write_u8(flags).ok()?;
        let children = payload.get_list(|read| read.get_var_int()).ok()?;
        out.write_list(&children, |out, child| out.write_var_int(child))
            .ok()?;
        if flags & FLAG_HAS_REDIRECT != 0 {
            out.write_var_int(&payload.get_var_int().ok()?).ok()?;
        }
        if flags & 3 != 0 {
            out.write_string(payload.get_str_borrowed().ok()?).ok()?;
        }
        if flags & 3 == FLAG_ARGUMENT {
            argument_from_current(&mut payload)?
                .write_to_buffer(&mut out, &JavaMinecraftVersion::V_26_3)
                .ok()?;
        }
        if flags & FLAG_HAS_SUGGESTION_TYPE != 0 {
            out.write_string(match payload.get_var_int().ok()?.0 {
                suggestion_type::AVAILABLE_SOUNDS => "minecraft:available_sounds",
                suggestion_type::SUMMONABLE_ENTITIES => "minecraft:summonable_entities",
                suggestion_type::POST_EFFECTS => "minecraft:post_effects",
                suggestion_type::LITERAL => "minecraft:literal",
                _ => "minecraft:ask_server",
            })
            .ok()?;
        }
    }
    out.write_var_int(&payload.get_var_int().ok()?).ok()?;
    Some(out)
}

fn argument_from_current(read: &mut &[u8]) -> Option<ArgumentType> {
    let id = read.get_var_int().ok()?.0;
    let mut argument = (0..)
        .map_while(argument_type_for_id)
        .find(|argument| argument.serializable_id() == id)?;
    match &mut argument {
        ArgumentType::Float { min, max } => (*min, *max) = range(read, |r| r.get_f32_be().ok())?,
        ArgumentType::Double { min, max } => (*min, *max) = range(read, |r| r.get_f64_be().ok())?,
        ArgumentType::Integer { min, max } => (*min, *max) = range(read, |r| r.get_i32_be().ok())?,
        ArgumentType::Long { min, max } => (*min, *max) = range(read, |r| r.get_i64_be().ok())?,
        ArgumentType::Time { min, max } => {
            let (low, high) = range(read, |r| r.get_i32_be().ok())?;
            (*min, *max) = (low.unwrap_or(i32::MIN), high.unwrap_or(i32::MAX));
        }
        ArgumentType::String(behavior) => {
            *behavior = match read.get_var_int().ok()?.0 {
                0 => StringProtoArgBehavior::SingleWord,
                1 => StringProtoArgBehavior::QuotablePhrase,
                _ => StringProtoArgBehavior::GreedyPhrase,
            };
            return Some(argument);
        }
        ArgumentType::Entity { flags } => *flags = read.get_u8().ok()?,
        ArgumentType::ScoreHolder { flags } => *flags = u8::from(read.get_bool().ok()?),
        ArgumentType::Vec3 { center_correct } | ArgumentType::Vec2 { center_correct } => {
            *center_correct = read.get_bool().ok()?;
        }
        ArgumentType::ResourceOrTag { identifier }
        | ArgumentType::ResourceOrTagKey { identifier }
        | ArgumentType::Resource { identifier }
        | ArgumentType::ResourceKey { identifier }
        | ArgumentType::ResourceSelector { identifier } => {
            *identifier = Identifier::parse(read.get_str_borrowed().ok()?).ok()?;
        }
        ArgumentType::LootTable { context }
        | ArgumentType::LootPredicate { context }
        | ArgumentType::LootModifier { context }
        | ArgumentType::ContextFloatProvider { context }
        | ArgumentType::ContextIntProvider { context }
        | ArgumentType::SlotSource { context } => *context = read.get_var_int().ok()?.0,
        _ => {}
    }
    Some(argument)
}

fn range<T>(
    read: &mut &[u8],
    value: impl Fn(&mut &[u8]) -> Option<T>,
) -> Option<(Option<T>, Option<T>)> {
    let flags = read.get_u8().ok()?;
    let min = if flags & 1 == 0 {
        None
    } else {
        Some(value(read)?)
    };
    let max = if flags & 2 == 0 {
        None
    } else {
        Some(value(read)?)
    };
    Some((min, max))
}

/// COMMANDS: argument type ids as the client's. Types the client lacks become quotable strings
/// (ViaVersion `CommandRewriter`), as do registry lookups of registries the client lacks.
pub fn commands_from_current(current: &[u8], version: JavaMinecraftVersion) -> Option<Vec<u8>> {
    let previous = commands_to_26_3(current)?;
    let mut payload = previous.as_slice();
    let format = CommandsFormat::of(version);
    if format == CommandsFormat::Identifiers {
        return commands_identifiers_from_current(payload, version);
    }
    let mut out = Vec::new();
    let count = payload.get_var_int().ok()?;
    out.write_var_int(&count).ok()?;
    for _ in 0..count.0 {
        let mut flags = payload.get_u8().ok()?;
        if format < CommandsFormat::V1_21_6 {
            flags &= !FLAG_IS_RESTRICTED;
        }
        out.write_u8(flags).ok()?;
        let children = payload.get_list(|read| read.get_var_int()).ok()?;
        out.write_list(&children, |out, child| out.write_var_int(child))
            .ok()?;
        if flags & FLAG_HAS_REDIRECT != 0 {
            out.write_var_int(&payload.get_var_int().ok()?).ok()?;
        }
        if flags & 3 != 0 {
            out.write_string(payload.get_str_borrowed().ok()?).ok()?;
        }
        if flags & 3 == FLAG_ARGUMENT {
            let id = payload.get_var_int().ok()?.0 as u32;
            let properties = properties(id);
            let mut client_id = remap_argument_type_id_for_version(id, version);
            if let Properties::Registry { lookup: true } = properties {
                let registry = (&mut &*payload).get_str_borrowed().ok()?;
                if client_lacks_registry(registry, version) {
                    client_id = STRING_ID;
                }
            }
            let replaced = client_id == STRING_ID && id != STRING_ID;
            out.write_var_int(&VarInt(client_id as i32)).ok()?;
            copy_properties(&mut payload, &mut out, &properties, !replaced, format)?;
            if replaced {
                out.write_var_int(&VarInt(StringProtoArgBehavior::QuotablePhrase as i32))
                    .ok()?;
            }
        }
        if flags & FLAG_HAS_SUGGESTION_TYPE != 0 {
            out.write_string(payload.get_str_borrowed().ok()?).ok()?;
        }
    }
    out.write_var_int(&payload.get_var_int().ok()?).ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use crate::reference::ReferenceWrite;

    use pumpkin_protocol::{
        ClientPacket,
        java::client::play::{CCommands, ProtoNode, ProtoNodeType},
    };

    use super::*;

    #[test]
    fn stable_argument_types_match_a_direct_1_21_5_encode() {
        let nodes = || {
            vec![
                ProtoNode {
                    children: vec![VarInt(1)].into_boxed_slice(),
                    node_type: ProtoNodeType::Root,
                },
                ProtoNode {
                    children: vec![VarInt(2)].into_boxed_slice(),
                    node_type: ProtoNodeType::Literal {
                        name: "give",
                        is_executable: false,
                        redirect_target: None,
                        restricted: true,
                    },
                },
                ProtoNode {
                    children: Box::new([]),
                    node_type: ProtoNodeType::Argument {
                        name: "count",
                        is_executable: true,
                        redirect_target: None,
                        parser: ArgumentType::Integer {
                            min: Some(1),
                            max: None,
                        },
                        override_suggestion_type: None,
                        restricted: false,
                    },
                },
            ]
            .into_boxed_slice()
        };
        let mut current = Vec::new();
        CCommands::new(nodes(), VarInt(0))
            .write_packet_data(&mut current, &pumpkin_data::packet::CURRENT_MC_VERSION)
            .unwrap();
        let version = JavaMinecraftVersion::V_1_21_5;
        let mut expected = Vec::new();
        CCommands::new(nodes(), VarInt(0))
            .write_legacy(&mut expected, &version)
            .unwrap();
        assert_eq!(commands_from_current(&current, version), Some(expected));
    }

    fn resource_tree(registry: &'static str) -> Vec<u8> {
        let nodes = vec![
            ProtoNode {
                children: vec![VarInt(1)].into_boxed_slice(),
                node_type: ProtoNodeType::Root,
            },
            ProtoNode {
                children: Box::new([]),
                node_type: ProtoNodeType::Argument {
                    name: "id",
                    is_executable: true,
                    redirect_target: None,
                    parser: ArgumentType::Resource {
                        identifier: Identifier::vanilla_static(registry),
                    },
                    override_suggestion_type: None,
                    restricted: false,
                },
            },
        ]
        .into_boxed_slice();
        let mut current = Vec::new();
        CCommands::new(nodes, VarInt(0))
            .write_packet_data(&mut current, &pumpkin_data::packet::CURRENT_MC_VERSION)
            .unwrap();
        current
    }

    fn sends_registry(registry: &'static str, version: JavaMinecraftVersion) -> bool {
        let out = commands_from_current(&resource_tree(registry), version).unwrap();
        let id = format!("minecraft:{registry}");
        out.windows(id.len()).any(|w| w == id.as_bytes())
    }

    #[test]
    fn registry_lookups_the_client_lacks_become_strings() {
        assert!(!sends_registry(
            "world_clock",
            JavaMinecraftVersion::V_1_21_11
        ));
        assert!(sends_registry("world_clock", JavaMinecraftVersion::V_26_1));
        assert!(!sends_registry(
            "damage_type",
            JavaMinecraftVersion::V_1_19_3
        ));
        assert!(sends_registry(
            "damage_type",
            JavaMinecraftVersion::V_1_19_4
        ));
        assert!(sends_registry("mob_effect", JavaMinecraftVersion::V_1_19_3));
    }

    #[test]
    fn identifiers_match_a_direct_1_18_2_encode() {
        let nodes = || {
            vec![
                ProtoNode {
                    children: vec![VarInt(1), VarInt(2), VarInt(3), VarInt(4)].into_boxed_slice(),
                    node_type: ProtoNodeType::Root,
                },
                ProtoNode {
                    children: Box::new([]),
                    node_type: ProtoNodeType::Argument {
                        name: "count",
                        is_executable: true,
                        redirect_target: None,
                        parser: ArgumentType::Integer {
                            min: Some(1),
                            max: None,
                        },
                        override_suggestion_type: None,
                        restricted: false,
                    },
                },
                ProtoNode {
                    children: Box::new([]),
                    node_type: ProtoNodeType::Argument {
                        name: "mode",
                        is_executable: true,
                        redirect_target: None,
                        parser: ArgumentType::Gamemode,
                        override_suggestion_type: None,
                        restricted: false,
                    },
                },
                ProtoNode {
                    children: Box::new([]),
                    node_type: ProtoNodeType::Argument {
                        name: "time",
                        is_executable: true,
                        redirect_target: None,
                        parser: ArgumentType::Time {
                            min: 5,
                            max: i32::MAX,
                        },
                        override_suggestion_type: None,
                        restricted: false,
                    },
                },
                ProtoNode {
                    children: Box::new([]),
                    node_type: ProtoNodeType::Argument {
                        name: "entity",
                        is_executable: true,
                        redirect_target: None,
                        parser: ArgumentType::Entity { flags: 2 },
                        override_suggestion_type: None,
                        restricted: false,
                    },
                },
            ]
            .into_boxed_slice()
        };
        let mut current = Vec::new();
        CCommands::new(nodes(), VarInt(0))
            .write_packet_data(&mut current, &pumpkin_data::packet::CURRENT_MC_VERSION)
            .unwrap();
        let version = JavaMinecraftVersion::V_1_18_2;
        let mut expected = Vec::new();
        CCommands::new(nodes(), VarInt(0))
            .write_legacy(&mut expected, &version)
            .unwrap();
        assert_eq!(commands_from_current(&current, version), Some(expected));
    }

    #[test]
    fn suggestions_before_1_13_drop_the_metadata() {
        let mut payload = Vec::new();
        payload.write_var_int(&VarInt(3)).ok();
        payload.write_var_int(&VarInt(2)).ok();
        payload.write_var_int(&VarInt(4)).ok();
        payload.write_var_int(&VarInt(2)).ok();
        payload.write_string("alpha").ok();
        payload.write_bool(false).ok();
        payload.write_string("beta").ok();
        payload.write_bool(false).ok();
        let out = command_suggestions_from_current(&payload, JavaMinecraftVersion::V_1_12).unwrap();
        let mut expected = Vec::new();
        expected.write_var_int(&VarInt(2)).ok();
        expected.write_string("alpha").ok();
        expected.write_string("beta").ok();
        assert_eq!(out, expected);
    }

    #[test]
    fn tab_complete_prepends_a_request_id() {
        let mut payload = Vec::new();
        payload.write_string("he").ok();
        let out = tab_complete_to_current(&payload).unwrap();
        let mut expected = Vec::new();
        expected.write_var_int(&VarInt(0)).ok();
        expected.write_string("he").ok();
        assert_eq!(out, expected);
    }
}
