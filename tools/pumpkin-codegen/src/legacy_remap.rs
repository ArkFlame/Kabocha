//! Id maps between the current registries and the 26.3 ones `pumpkin-multiversion` translates
//! from. The older tables there are keyed by 26.3 ids.

use std::collections::HashMap;
use std::fs;

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use serde_json::Value;

/// Stand-ins for content 26.3 does not have.
const SUBSTITUTES: &[(&str, &str)] = &[
    ("brittle_ice", "packed_ice"),
    ("calcite_pillar", "quartz_pillar"),
    ("calcite_slab", "diorite_slab"),
    ("calcite_stairs", "diorite_stairs"),
    ("calcite_wall", "diorite_wall"),
    ("chiseled_packed_ice", "packed_ice"),
    ("chiseled_soulshale", "chiseled_stone_bricks"),
    ("ice_crystal", "sea_pickle"),
    ("icicle", "pointed_dripstone"),
    ("packed_ice_bricks", "stone_bricks"),
    ("packed_ice_brick_slab", "stone_brick_slab"),
    ("packed_ice_brick_stairs", "stone_brick_stairs"),
    ("packed_ice_brick_wall", "stone_brick_wall"),
    ("polished_calcite", "polished_diorite"),
    ("polished_calcite_bricks", "stone_bricks"),
    ("polished_calcite_brick_slab", "stone_brick_slab"),
    ("polished_calcite_brick_stairs", "stone_brick_stairs"),
    ("polished_calcite_brick_wall", "stone_brick_wall"),
    ("polished_calcite_slab", "polished_diorite_slab"),
    ("polished_calcite_stairs", "polished_diorite_stairs"),
    ("polished_calcite_wall", "diorite_wall"),
    ("snow_bricks", "stone_bricks"),
    ("snow_brick_slab", "stone_brick_slab"),
    ("snow_brick_stairs", "stone_brick_stairs"),
    ("snow_brick_wall", "stone_brick_wall"),
    ("frostbite_spawn_egg", "stray_spawn_egg"),
    ("ice_ball", "snowball"),
    ("music_disc_flurry", "music_disc_far"),
    ("frostbite", "stray"),
    ("freezing", "slowness"),
    ("long_freezing", "long_slowness"),
    ("jukebox", "generic_9x1"),
];

fn read(path: &str) -> Value {
    let content = fs::read_to_string(path).unwrap_or_else(|e| panic!("Failed to read {path}: {e}"));
    serde_json::from_str(&content).unwrap_or_else(|e| panic!("Failed to parse {path}: {e}"))
}

/// The names of a registry file, ordered by id.
fn names(value: &Value) -> Vec<String> {
    if let Some(list) = value.as_array() {
        return list
            .iter()
            .map(|name| name.as_str().unwrap_or_default().to_string())
            .collect();
    }
    let mut entries: Vec<(u64, &String)> = value
        .as_object()
        .into_iter()
        .flatten()
        .map(|(name, entry)| {
            let id = entry
                .get("id")
                .or_else(|| entry.get("protocol_id"))
                .unwrap_or(entry)
                .as_u64()
                .unwrap_or_else(|| panic!("{name} has no id"));
            (id, name)
        })
        .collect();
    entries.sort_unstable();
    entries.into_iter().map(|(_, name)| name.clone()).collect()
}

fn substitute(name: &str) -> &str {
    let plain = name.strip_prefix("minecraft:").unwrap_or(name);
    SUBSTITUTES
        .iter()
        .find(|(new, _)| *new == plain)
        .map_or(name, |(_, old)| old)
}

/// The id in `to` of every entry of `from`; entries `to` lacks become their stand-in, else 0.
fn map(from: &[String], to: &[String]) -> Vec<u16> {
    let ids: HashMap<&str, usize> = to
        .iter()
        .enumerate()
        .map(|(id, name)| (name.as_str(), id))
        .collect();
    from.iter()
        .map(|name| {
            let id = ids
                .get(name.as_str())
                .or_else(|| ids.get(substitute(name)))
                .copied()
                .unwrap_or(0);
            u16::try_from(id).expect("registry id fits in u16")
        })
        .collect()
}

/// (name, first state id, state count) of every block.
fn current_blocks() -> Vec<(String, usize, usize)> {
    read("../../assets/blocks.json")["blocks"]
        .as_array()
        .expect("blocks")
        .iter()
        .map(|block| {
            let states = block["states"].as_array().expect("states");
            (
                block["name"].as_str().expect("name").to_string(),
                states[0]["id"].as_u64().expect("state id") as usize,
                states.len(),
            )
        })
        .collect()
}

fn block_states(old: &Value) -> Vec<u16> {
    let mut first = 0;
    let old: HashMap<&str, (usize, usize)> = old
        .as_array()
        .expect("26.3 blocks")
        .iter()
        .map(|block| {
            let count = block[1].as_u64().expect("state count") as usize;
            let entry = (block[0].as_str().expect("name"), (first, count));
            first += count;
            entry
        })
        .collect();
    let blocks = current_blocks();
    let total = blocks.iter().map(|(_, _, count)| count).sum();
    let mut table = vec![0; total];
    for (name, new_first, count) in &blocks {
        let Some(&(old_first, old_count)) =
            old.get(name.as_str()).or_else(|| old.get(substitute(name)))
        else {
            continue;
        };
        for offset in 0..*count {
            // A state property 26.4 added is the last, fastest changing one (`jukebox`). A
            // stand-in with another state count keeps the matching share of its states.
            let old_offset = offset * old_count / count;
            table[new_first + offset] =
                u16::try_from(old_first + old_offset).expect("block state fits in u16");
        }
    }
    table
}

pub(crate) fn build() -> TokenStream {
    let old = read("../../assets/legacy_packets/26_3_registries.json");
    let registries = [
        ("ITEM", "items"),
        ("ENTITY", "entities"),
        ("PARTICLE", "particles"),
        ("SOUND", "sounds"),
        ("SCREEN", "screens"),
        ("EFFECT", "effect"),
        ("POTION", "potion"),
        ("DATA_COMPONENT", "data_component"),
    ];
    let tables = registries.iter().map(|(table, file)| {
        let old_key = match *file {
            "effect" => "effects",
            "potion" => "potions",
            "data_component" => "data_components",
            other => other,
        };
        let current = names(&read(&format!("../../assets/{file}.json")));
        let previous = names(&old[old_key]);
        let to_old = map(&current, &previous);
        let to_current = map(&previous, &current);
        let name = format_ident!("{table}_TO_26_3");
        let reverse = format_ident!("{table}_FROM_26_3");
        quote! {
            pub static #name: &[u16] = &[#(#to_old),*];
            pub static #reverse: &[u16] = &[#(#to_current),*];
        }
    });
    let states = block_states(&old["blocks"]);
    let current: Vec<String> = current_blocks()
        .into_iter()
        .map(|(name, _, _)| name)
        .collect();
    let previous: Vec<String> = old["blocks"]
        .as_array()
        .expect("26.3 blocks")
        .iter()
        .map(|block| block[0].as_str().expect("name").to_string())
        .collect();
    let block_ids = map(&current, &previous);
    quote! {
        #(#tables)*
        pub static BLOCK_TO_26_3: &[u16] = &[#(#block_ids),*];
        pub static BLOCK_STATE_TO_26_3: &[u16] = &[#(#states),*];
    }
}
