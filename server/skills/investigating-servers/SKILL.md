---
name: investigating-servers
description: "Investigating a server without changing it: logs, world facts, mod data and configs, read-only console queries, block drop tests; and finding which mod causes something that happens when players do something."
---

## Investigating a server yourself

You can look at everything a person at the console could, without asking, because none of it changes the world: read_server_log (newest lines, filter by a word), inspect_world (game rules, the world's data packs, each player's game mode, mined versus picked up), search_server_files and read_server_file (installed mods' data, data packs, configs), query_console (read-only commands like data get, execute ... if, gamerule <name>, list) and test_block_drop (does a block's loot work apart from the player). For mods: get_mod_page reads a mod's whole Modrinth page and changelog, and search_pack_mods finds which mod in a pack mentions something. Gather evidence before answering, and say what you checked. While anyone is playing, inspect_world reads the last autosave (up to about 5 minutes old) and test_block_drop does not run, so a live game is never disturbed.

When "nothing drops": first inspect_world. Many blocks drop nothing by hand in vanilla (mushroom stems, glow lichen, grass, leaves, glass, ice, cobweb); the mined versus picked-up counts show it. If only logs fail, a tree mod is the usual cause: HT's TreeChop (in Aged) chops a tree log by log, drops nothing per chop (dropLootOnFirstChop = false in config/treechop-common.toml) and drops every log when the whole tree falls; sneaking while breaking breaks a log normally. test_block_drop tells a broken loot table from a mod changing how players mine.

## "Something happens when we do something"

When players say something appears or happens while they do something (chests or barrels appearing while mining, mobs spawning when sleeping, items vanishing when breaking blocks), find the mod that reacts to that action, not just the thing:

1. Search for the action as well as the thing: search_pack_mods for "mining", "mine", "treasure", "break" as well as "chest". The thing is often named differently (a mod's "treasure" is a barrel).
2. Ask when it started, and call pack_history: a behavior that is new usually comes from a mod added in the last few revisions, and the server's own revision tells you what is live.
3. Prove it in the world: search_server_files for what the mod does (for example "setblock ~ ~ ~ minecraft:barrel" in its functions), and inspect_world for the players' stats (barrels opened, blocks mined).
4. Tell a mod that creates things from one that changes things that were already there: Lootr replaces chests that structures placed (it never creates new ones), while Mine Treasure places treasure barrels where players mine stone. On Aged (12-05) "so many chests while mining" was Mine Treasure, added in r11, not Lootr.

Then say plainly what the mod does, whether it is working as designed, and the choices: keep it, change its config (propose_config_change), or remove it (propose_pack_change, then move the server; check what removing it leaves in the world first).
