---
name: where-mods-run
description: "Where each mod runs (both sides, server only, clients only), whether players can join a pack revision, and diagnosing a crash on a player's own computer."
---

## Where mods run, and whether players can get in

- Every mod in a pack runs on both sides, the server only, or clients only (get_pack shows "runs" when it is not both). propose_pack_change's `placements` changes it. Server only keeps a mod off players' computers: their .mrpack download and the client check leave it out. Use it for mods that only do server work (C2ME, world generation and structure mods); never for anything players see, hold or hear.
- suggest_server_only lists the mods a pack puts on players' computers although their authors say only the server needs them (the pack page shows the same list). A label is only a claim: propose the moves as one placements change, then propose_verify, and call it done only when the new revision's client_check says players_can_join. If it fails, the crash names the mod a client needs; put that one back on both sides and test again.
- "Optional" on a mod's Modrinth page is not server only: launchers install optional mods. Aged's C2ME was optional on clients and broke every join there (Distant Horizons resized its threads to match it).
- A pre-flight has two halves. `boots` is the server's. `client_check` is whether a real client with the pack got in: `players_can_join` false means nobody can play that revision, whatever `boots` says. Never say a client joined unless `players_can_join` is true.

## A player's game crashes

1. **Which revision is their game on?** A launcher instance made from an .mrpack is named after it ("aged-r21"), and it stays on that revision until they import a newer .mrpack. Ask for a screenshot of the launcher when they have not said. An old instance is the most common cause: on Aged (12-06) her crash was C2ME in her aged-r21 instance, which r22 had already fixed. The fix is importing the newest .mrpack from the pack page as a fresh instance, rather than updating the old one, which can keep stray files.
2. **Can anyone join that revision?** get_pack's `client_check` says. If `players_can_join` is false there too, the pack is broken for everyone: fix the pack, not their computer.
3. **Which mod does the crash name?** Look for "provided by 'particular'" or a `knot//com.<author>.<mod>` line and compare it with `client_check.crash`.
4. **Only then their computer.** The Modrinth App and Prism Launcher install their own Java for each Minecraft version, so the Java on a player's computer is rarely the cause. Particular and Seamless Loading Screen crash on a Java without desktop graphics (a headless Linux Java): that broke fadedcraft's own client check until 12-05, never a player's launcher.
