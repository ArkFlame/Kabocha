# Version bump rule (mandatory)

Kabocha serves the current protocol natively and translates every older one. **Whenever `CURRENT_MC_VERSION` or its protocol number changes, the outgoing version becomes a translated "old" version in the same change.** A bump is not done until this is. Example: on the 26.4.1 to 26.4.2 bump, 26.4.1 joins the translated range and 26.4.2 is native.

Protocol changed:

1. Before regenerating, save the outgoing version's packet and registry ids to `assets/legacy_packets/<old>_packets.json` and `<old>_registries.json`.
2. Point `tools/pumpkin-codegen/src/legacy_remap.rs` and its output path in `main.rs` at `<old>` (now `26_3_*` and `remap/generated_26_3.rs`). The older tables under `src/remap/` are keyed by those ids, so chain them through the new step.
3. Regenerate with `cargo run --locked -p pumpkin-codegen`.
4. Translate every packet, id and data format that differs between `<old>` and the new version (`src/translate/`, `src/packet/`).
5. Add `<old>` to `KNOWN_VERSIONS`, set `TABLE_VERSION` to the new version (`src/legacy/mod.rs`), and lower nothing: the oldest supported version stays 1.7.2.
6. Update `docs/VERSION_SUPPORT.tsv` and `docs/MULTIVERSION.md`.

Protocol unchanged (a release that only renames the version): steps 5 and 6.

Check before calling it done: `cargo nextest run -p pumpkin-multiversion`, the headless client bot on the native version, and a real older client (at least 1.21.11): join, chest, crafting table, villager trade, death message.

`TABLE_VERSION != CURRENT_MC_VERSION` turns translation off and kicks every older client as outdated. The test guarding it must never be loosened.
