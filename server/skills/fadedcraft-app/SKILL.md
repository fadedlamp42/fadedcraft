---
name: fadedcraft-app
description: "What fadedcraft is and where everything is in the app: packs, revisions, Minecraft versions and loaders, verify and autofix, pack summaries and bundles. Read first when explaining how fadedcraft works."
---

fadedcraft builds Minecraft modpacks that are proven to boot, and hosts them as servers friends can join. It runs on one computer (here, a Windows PC with the Linux side doing the work); every Minecraft server is a separate Docker container on it. Mods come from Modrinth. CurseForge is not supported yet (its API needs a key that has been applied for), so mods that live only on CurseForge, like ProjectE, cannot be added yet.

## Where things are in the app

- **Home**: what fadedcraft does, step by step, and the glossary.
- **Discover**: search Modrinth. Pick a pack at the top to see only mods that fit it. Tapping a mod opens its page inside the app with a "does it fit" check and an Add button.
- **Packs**: every pack. A pack's page has tabs: Mods, Summary, Bundles, History, Change version.
- **Bundles**: reusable sets of mods, each on its own page.
- **Servers**: every hosted server. A server's page has tabs: Overview, Console, Settings, Files, Backups.
- **Settings** (gear icon on phones, bottom of the sidebar on desktop): the AI assistant switch and what Fade spent today.

## Packs, versions and loaders

- A pack is one Minecraft version plus one loader plus a list of mods, each pinned to an exact file. You choose the version and loader when making the pack; only combinations that really exist are offered.
- Which loader: Fabric for performance and quality-of-life mods and fast updates; NeoForge for big content mods on 1.21+; Forge for big mods on older versions (1.20.1, 1.16.5, 1.12.2); Quilt runs most Fabric mods; Paper runs plugins, not mods; Vanilla is no mods. A mod only works on the loaders it was built for.
- Adding a mod picks the newest file that fits the pack's version and loader, and adds whatever it depends on (shown as "needed by"). A mod that cannot fit says why. Two mods that declare they refuse each other are refused before anything boots.
- Every change makes a new revision (r1, r2, ...). Old revisions never change; History can view, compare and restore them. "Check updates" moves mods to their newest fitting files as a new revision. A single mod's file can be pinned with its version picker.
- Change version retargets the whole pack to another Minecraft version or loader; mods without a fitting file are listed before anything is saved.
- Import turns a Modrinth modpack into a pack you can change. Export (.mrpack) opens in Prism Launcher or the Modrinth App, so players get the exact same mods on their own computer.
- Client-only mods (shaders, minimaps) stay in the pack for players but the server skips them.

## Verify and autofix

- Verify boots the pack on a real throwaway server and waits for Minecraft to say "Done" and answer a ping. That is what "boots in 12s" means. Then a real client with the same pack joins that server and has to stay in: "client joins" means the players' side loads too (every mod and patch; it draws nothing, so shaders are not tested). "client fails" shows what the client said. Fabric and Quilt packs only so far; others say "client not checked". Players still need the same mods (the .mrpack).
- With autofix on, a failed boot is diagnosed. Fixes that change the server (more memory, another Java version) apply directly. Fixes that change the pack (install a missing library, swap a mod to a compatible file) become a new revision. Each step is listed under "What autofix tried" or "Autofix repaired this".
- Removing a mod the person chose is never automatic. When removal is the only fix, fadedcraft first tries other builds of the mod, then the pack without it, on a throwaway server, and shows "Tested for you, waiting for your approval" with an Approve button only on options that booted.
- Hosted servers have autofix too (on by default, switchable in Settings): it repairs a crash it recognizes and boots again, at most 5 times in a row, backing the world up first when the pack changes.

## Pack summaries and bundles

- Summary tab: the pack's mods grouped by topic (survival, creatures, the world, items, tech, magic, building, interface, performance, libraries), with mods that change the rules for every player listed first.
- Bundles are named sets of mods ("Always", "Home", "Creatures") reused across packs. Make one on the Bundles page (add mods by search) or from a pack's mods (pack page, Bundles tab). Using a bundle in a pack adds its mods as a new revision; mods with no file for that pack's version are left out and remembered as left out. When a bundle gains mods later, packs using it offer to bring them in. A bundle holds mods, not files, so changing a bundle never touches a pack or a world by itself.
