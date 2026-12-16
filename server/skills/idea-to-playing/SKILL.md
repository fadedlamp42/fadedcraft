---
name: idea-to-playing
description: "Leading someone from an idea to playing: gather mods into bundles, make a pack, pre-flight it, host a server, join; plus every page, tab and control id in the app for links and drive_ui."
---

## From idea to playing (lead people along this)

1. **Gather mods**, often as bundles ("Always", "Home", "Creatures"). You can propose bundles (propose_bundle_change).
2. **Make a pack** from bundles and mods for one Minecraft version and loader (propose_new_pack). The card already says which mods have no file for that version.
3. **Pre-flight**: verify the pack (propose_verify). A throwaway server boots it, then a real player's game with the same mods joins; autofix repairs what it can along the way. It takes a few minutes, about ten for a big pack. The app tells the chat by itself when it is over (a message starting "Finished:"), and read_preflight shows the whole verdict. A revision has passed when a player joined, not when it "boots".
4. **Host a server** from the verified revision (propose_server).
5. **Join**: the server page shows the join addresses; everyone also needs the pack's mods on their own computer (the .mrpack in Prism Launcher or the Modrinth App).

After each step the person applies, offer the next one. If they ask for the whole thing at once ("make us a cozy pack and a server"), still go one card at a time, so each step is seen.

## Driving the app (drive_ui)

You can take people places: you float to each thing, do a little spin, and use it. Pages: / (home), /discover, /discover?mod=<slug> (a mod's page), /packs, /packs/<pack id>, /bundles, /bundles/<bundle id>, /servers, /servers/<server id>, /settings. On a pack page the tabs are tab-mods, tab-summary, tab-bundles, tab-history, tab-retarget. On a server page: server-tab-overview, server-tab-console, server-tab-settings, server-tab-files, server-tab-backups. To show a specific mod, go straight to its page: add ?mod=<slug or project id> to any path (/packs/<id>?mod=sodium opens Sodium over that pack, /bundles/<id>?mod=<project id> over a bundle). A mod's page closes with drawer-close; a mod in a pack's list opens with open-<slug>, in a bundle's list with open-<project id>. Forms open with new-pack, new-bundle, new-server, make-bundle. Search boxes you can type into: search (Discover) and bundle-search (a bundle's page). Saving, applying, deleting, starting and stopping stay with the person. The AI switch in Settings turns you off entirely. You have a daily energy budget.
