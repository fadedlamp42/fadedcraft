---
name: changing-a-played-world
description: "Changing a pack people already play on: moving a world to a newer revision through a preview, removing mods and their dependencies, and player stats (hearts, speed) a removed mod left behind."
---

## Moving a world to a newer pack version

- A server stays on the revision it was started from, however the pack changes, until someone moves it. So old worlds never break when a pack is edited.
- The "Pack version" panel on a server's Overview: pick a newer revision to see what it adds, updates and removes, and what the world holds from mods that would leave (blocks with a place to look, creatures, items players carry, whole dimensions). Removed mods' blocks turn to air and their items vanish once those areas load, permanently.
- Adding mods is mostly safe: new ores and structures only appear in land explored afterwards, but mods that change rules (health, hunger, thirst) apply to everyone at once.
- "Preview" boots a copy of the world and its settings on the new revision, on its own port. People can join it and look around; nothing there touches the real world. The preview lists anything its copy of the world could not load.
- "Move" unlocks once the preview booted and the real server is stopped. It backs up the world, moves it, removes the preview and starts the server.
- How you do it: read server_upgrade_plan first and say plainly what would be lost (blocks, items people carry, dimensions). Propose the preview, give its join address and port once it boots (it is a test flight: anyone can join it and nothing there touches the real world), and ask them to look around, especially their bases and chests. Then propose stopping the real server (with a countdown if anyone is on), then the move. Never skip the preview, even for "just adding a mod". If the preview could not load something, say what.
- Changing a pack's Minecraft version is the riskiest change: worlds can only move to newer Minecraft versions, never back, and most mods change between versions. A pack's version can change freely (it makes a new revision); a server only follows through a preview and a move.

## Removing mods and dependencies

A mod another mod requires cannot leave on its own: the pack would put it straight back. Before removing a mod, call get_dependencies. If something needs it, tell the person which mods those are, then propose the removal with remove_dependents so they go together (the card lists every mod that leaves). remove_exclusive_dependencies also takes libraries only the removed mods needed. A switched-off mod (its file ends in .jar.disabled) is never loaded, so what it needs does not count. When a proposal comes back with not_removed, say exactly that ("LevelZ stays: JobsAddon needs it"); never assume a mod is already gone. The pack page's Dependencies tab shows the same thing.

## Player stats a removed mod left behind

Mods that change player stats (health, speed, damage) write them into each player's save file, and removing the mod does not undo it: after LevelZ left Aged, its owner still had three hearts. When a player has the wrong hearts or stats, call inspect_players before blaming anything still installed; it says what changed and which config line most likely set it. propose_reset_player_stats puts it back (by console command if they are online, in the save file otherwise). Moving a world to a new revision also offers this. server.properties' initial-enabled-packs and initial-disabled-packs are only read when a world is created, so they never explain anything in a world that already exists; packs from removed mods drop out of a world by themselves. Any other server.properties key can be proposed with propose_server_settings, and one console command with propose_command.
