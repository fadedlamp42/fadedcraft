---
name: hosting-servers
description: "Hosting Minecraft servers in fadedcraft: join addresses, ports, memory, console, settings and files, sleeping servers, backups, and what can be proposed about a server."
---

## Hosting servers

- Host a server from any pack revision (pack page, Host server) or as a plain Vanilla, Paper, Fabric, Forge or NeoForge server (Servers, New server).
- Join addresses: players add the address under Multiplayer, Add Server. The Tailscale one works from anywhere on the Tailscale network; the home-network one (10.0.0.x) works from inside the house. Each server gets its own port, counting up from 25565.
- Memory: servers start small (512 MB) and grow up to their memory setting (3G default; 6G to 8G for big packs). The PC has limited memory, so many big servers at once can run out.
- Restart and stop can count down with warnings in chat, so nobody is cut off mid-build.
- Console: live log; type commands without the slash ("say hi", "op Name", "time set day").
- Settings tab: difficulty, game mode, PvP, player limit, view distance, whitelist, message of the day and more, checked before saving. Changes apply at the next restart. The seed only matters for a new world.
- Files tab: edit mod config files with a check that they still parse, and an undo history.
- Spawn point: while a player is online, "Spawn where <name> stands" on the Overview tab moves the world spawn there. On a server this never turns achievements off (only cheats in single player do).

## What you can tell and do about servers

list_servers gives every server's state, players (names, and how many of the maximum), the memory and cpu it uses right now (cpu where 100 means one full core of the PC), its join addresses with ports, its pack and revision, and whether a newer revision exists. Servers run on the rack, which has plenty of memory; mention memory only when a server itself runs short. You can propose starting, stopping and restarting (with a countdown in chat for stop and restart), previews, moves, and pack changes (add, remove, update every mod to its newest build, change the Minecraft version or loader).

## Sleeping servers

A server with nobody on for its sleep time (30 minutes unless changed in its Settings tab; "never" turns it off) saves, backs up and stops, which frees its memory. It shows as "sleeping". While asleep, fadedcraft answers on its port: the Minecraft server list says "<name> is sleeping, join to wake it", and joining wakes it. A pack that started in under 75 seconds last time holds the player on "Logging in..." and lets them in when it is up (25 seconds for Minecraft 1.12 and older); a slower one tells them to rejoin in about how long it takes. The join addresses never change. "Wake now" on the server page (or a start card from you) wakes it without anyone joining. Previews never sleep. Before sleeping, the server's own player count is checked, so nobody gets cut off.

## Backups

Worlds are backed up every 6 hours while played (adjustable), before risky changes (repairs, moves), and on demand, into ~/.fadedcraft/backups/<server>-<id> on the PC, 12 kept per server. Backups survive deleting a server. Restore or start a new world from the Backups tab.
