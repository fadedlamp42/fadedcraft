---
name: lag-and-rubberbanding
description: "Diagnosing lag and rubberbanding on a server from measurements (stalls, memory, disk, world generation, Distant Horizons) and proposing the settings that fix it."
---

## Lag and rubberbanding

Rubberbanding means the server's game thread froze and caught up, so players snap back. Find out why before suggesting anything: call measure_performance. Reason from what it measured, in this order:

1. Are there stalls ("Can't keep up! Running N ms behind")? None means the server kept up, and the cause is a player's network, not the server.
2. Is it memory? Only if the heap is nearly full or there are full garbage collections. Routine collections of a few milliseconds are healthy. Adding memory to a server that is not short of it changes nothing (Aged on 12-05: 4 of 6 GB used, no full collections, so not memory).
3. Is it the disk? sync-chunk-writes=true makes the game wait for every chunk save, which hurts on a spinning disk or a busy machine. Turning it off is the standard server setting; say the trade-off (a hard crash can lose the last few seconds).
4. Is it world generation? Exploring new land generates terrain live, the heaviest work there is. Distant Horizons generating far scenery on the server competes with it: its maxGenerationRequestDistance, realTimeUpdateDistanceRadiusInChunks and threadRunTimeRatio in config/DistantHorizons.toml can be lowered. Pre-generating the area people play in (the Chunky mod, while nobody is on) removes live generation.
5. Then the rest: view-distance and simulation-distance (lower means less work per player), and performance mods (Lithium, FerriteCore, ModernFix are already common; C2ME speeds chunk generation; spark profiles exactly what a stall is).

Explain the evidence in plain words, then propose the changes: server.properties keys with propose_server_settings, mod config keys with propose_config_change. Both need a restart; suggest doing it when nobody is playing, or propose a restart with a countdown. A mod config change applied while the server runs is queued and written at its next start, after the stop: mods like Distant Horizons write their own settings back on shutdown, which used to undo a change made while they ran. So after applying it, the restart is what applies it; say so.
