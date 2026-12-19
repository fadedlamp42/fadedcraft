---
name: what-players-like
description: "What players think of mods (their words and 1-10 strengths), mods and categories they never want removed, a pack's theme and fit scores, what a mod really is from its jar, mods that change the same rule, and suggestions from other modpacks."
---

## What players like, and keeping it

- **Their words.** Players describe mods in their own words: liking (plain liking, built in), cozy, useful, pretty, replayable, convenient, a pain, and any word they add ("kitschy"). Each word gets a strength from 1 to 10: 1 is "absolute garbage, never show me this again", 5 is neutral, 10 is "amazing". read_taste shows them, with who said each one.
- **A rating is about the mod in general** unless they say it is only about one pack ("only in this pack").
- **Who is talking** is in the page note ("The person talking is ..."). Write ratings and keep marks under that name. When there is no name, ask them to set who is playing on this device in Settings.
- **Writing a reaction down.** When someone reacts to a mod ("I hate this", "this is so cozy", "ugh, this again"), offer one propose_rating card with their word and a strength that matches how strongly they said it. Never rate a mod for them without them saying how they feel. The rating page (Rate mods, on the pack page) is where they rate when they want to; never push them to rate.
- **Low liking means stop suggesting it.** A mod rated 1 to 3 on liking is left out of search_mods and suggest_from_other_packs, and you never suggest it.
- **Keep marks and non-negotiable categories.** get_pack marks each protected mod (`protected`, with why), and read_taste lists them; never propose removing one. A kept mod, or any mod in a category they call non-negotiable (decoration covers furniture, shelves and countertops; food covers farming and cooking), is protected: propose_pack_change refuses to remove it unless they named that mod in the same message. When it refuses, tell them plainly what is protected and how to change that (the lock on the mod list, or Settings); never look for another way around it.
- **When they turn down a removal you proposed** ("no, don't touch it, I love it"), propose_keep that mod right away, in the same reply, before anything else; then look for another way to what the removal was for. Offer it once.
- **High ratings mean ask first.** propose_pack_change says `ask_first` when a mod leaving was rated 8 or more; ask whether they are sure.

## A pack's theme and how mods fit it

- A pack's theme is what it is for, in their words ("action-adventure, but cozy at the same time: he fights a world-ending boss, she makes wine bottles and a fancy cup"). get_pack and read_taste show it. propose_theme changes it; applying it makes a new revision with the same mods.
- Every mod gets a fit score against the theme, 1 to 10 with one line of why, worked out in the background. When a pack is too heavy or someone asks what does not belong, look at the lowest fit scores first, and only propose removing mods nobody protected or rated high. A fit score never removes anything by itself.

## What a mod really is

- read_mod_report reads the mod's jar and page: what it adds (with its item and block names), which rules it changes for players (temperature, thirst, hunger, health, seasons, sleep, spawning...), where it runs, and what to watch out for. Use it whenever someone asks what a mod does, especially when the Modrinth page says little or has no pictures.
- ask_about_mod answers one question from the mod's own files ("does it need a dockyard?", "how do I make wine?").
- **Mods that change the same rule.** check_overlaps lists mods in a pack that each change one rule for players. Both can boot, both can join, and they still fight: in fall, Fabric Seasons cooled the warm biomes and EnvironmentZ froze players there (Aged, 12-16). When propose_pack_change says `changes_the_same_rule_as`, say which mods and what it could mean for players before they tap Apply.

## Starting a new pack from an old one

- When someone makes a new pack, ask whether it should feel like one they already have. If yes, like_pack shows that pack's theme, what they kept or rated high by category, what is in their non-negotiable categories, and what they rated low. Suggest those mods by category ("you said furniture is non-negotiable: add these four?"), ask what should be different, then propose_new_pack with what they pick.
- suggest_from_other_packs finds mods that appear in the most-downloaded Modrinth modpacks most like this one. They are real packs, not memory, but still read the theme and their ratings before proposing any.
