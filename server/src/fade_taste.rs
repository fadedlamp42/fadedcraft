//! Fade reads and proposes what a player thinks of mods (pieces 2, 3, 4 and 6
//! of the 12-18 plan). like every other tool he only reads, or returns a
//! card she taps:
//!
//! - `read_taste`: her words, her ratings of a pack's mods, keep marks and
//!   non-negotiable categories, and the pack's theme
//! - `propose_rating`: when she reacts to a mod in chat ("I hate this"), a
//!   card that writes it down, word and strength
//! - `propose_keep`: a keep mark on a mod, or a category she calls
//!   non-negotiable (or taking one off)
//! - `propose_theme`: the pack's theme, which makes a revision
//! - `like_pack`: what made a pack hers, for "make this feel like Aged"
//!
//! the protection itself is enforced in `propose_pack_change`, not here: a
//! refusal in the tool holds whatever the model says.

use std::collections::{BTreeMap, HashMap};

use serde::Deserialize;
use serde_json::{json, Value};

use crate::fade_tools::Outcome;
use crate::state::AppState;
use crate::taste::{self, Rating, LIKING};

fn refused(reason: impl Into<String>) -> Outcome {
    Outcome { for_model: json!({ "error": reason.into() }).to_string(), card: None }
}

fn said(value: Value) -> Outcome {
    Outcome { for_model: value.to_string(), card: None }
}

fn carded(for_model: Value, card: Value) -> Outcome {
    Outcome { for_model: for_model.to_string(), card: Some(card) }
}

pub fn definitions() -> Vec<Value> {
    let text = |what: &str| json!({ "type": "string", "description": what });
    let tool = |name: &str, description: &str, properties: Value, required: &[&str]| {
        json!({ "type": "function", "function": { "name": name, "description": description,
            "parameters": { "type": "object", "properties": properties, "required": required } } })
    };
    vec![
        tool("read_taste", "What the players think of a pack's mods: their words (cozy, useful, a pain, their own), each mod's ratings 1-10 per word and who gave them, the mods kept in this pack (never removed), the categories they call non-negotiable, and the pack's theme. liking is plain liking: 1-3 means do not suggest it again, 8+ means ask before removing it. Read it before suggesting or removing mods, and before proposing a rating.",
            json!({ "pack_id": text("pack id"), "projects": { "type": "array", "items": { "type": "string" }, "description": "optional: only these mods (ids, slugs or names in the pack)" } }), &["pack_id"]),
        tool("propose_rating", "When the person says how they feel about a mod (\"I hate this\", \"this is so cozy\"), offer to write it down: a card with one or more of their words and a strength 1-10 each (liking 1 = never show me this again, 5 neutral, 10 amazing). Use their own words when they gave one. Nothing is written until they tap it. Never rate for them without them saying it.",
            json!({ "project": text("the mod: id, slug, or its name in the pack"), "pack_id": text("pack id, to find the mod by name"),
                "ratings": { "type": "object", "additionalProperties": { "type": "integer" }, "description": "word -> strength 1-10, e.g. {\"liking\": 2, \"a pain\": 9}" },
                "only_this_pack": { "type": "boolean", "description": "true when they said it is only about this pack; a rating is about the mod in general otherwise" },
                "who": text("who said it: the name the page note gives"), "reason": text("one short sentence the person will read") }), &["project", "ratings", "who", "reason"]),
        tool("propose_keep", "Offer to protect what they never want removed: a keep mark on one mod in a pack, or a Modrinth category they call non-negotiable in any pack (decoration covers furniture and shelves; food covers farming and cooking). keep false takes a mark off. A protected mod is one propose_pack_change refuses to remove. Offer it once when they turn down a removal you proposed.",
            json!({ "pack_id": text("pack id"), "project": text("one mod (id, slug or name in the pack); leave out for a category"), "category": text("a Modrinth category, e.g. decoration or food; leave out for one mod"),
                "keep": { "type": "boolean", "description": "true to protect, false to take the protection off" }, "who": text("whose mark: the name the page note gives"), "reason": text("one short sentence") }), &["pack_id", "keep", "who", "reason"]),
        tool("propose_theme", "Propose a pack's theme: what it is for, in the players' words (\"action-adventure but cozy: he fights bosses, she makes wine and furniture\"). It is part of the revision, so applying it makes a new one with the same mods; every mod's fit score is worked out against it.",
            json!({ "pack_id": text("pack id"), "theme": text("the theme, a sentence or two in their words"), "reason": text("one short sentence") }), &["pack_id", "theme", "reason"]),
        tool("like_pack", "What made one pack theirs, to start another that feels like it: its theme, the mods they kept or rated high, by category, the mods in their non-negotiable categories, and the ones they rated low (leave those out). Use it when someone makes a new pack: ask whether it should feel like one they have, then propose_new_pack with the mods they pick.",
            json!({ "pack_id": text("the pack it should feel like"), "who": text("optional: only this person's ratings") }), &["pack_id"]),
    ]
}

pub fn handles(name: &str) -> bool {
    matches!(name, "read_taste" | "propose_rating" | "propose_keep" | "propose_theme" | "like_pack")
}

#[derive(Deserialize)]
struct ReadArgs {
    pack_id: String,
    #[serde(default)]
    projects: Vec<String>,
}

#[derive(Deserialize)]
struct RatingArgs {
    project: String,
    pack_id: Option<String>,
    ratings: BTreeMap<String, i64>,
    #[serde(default)]
    only_this_pack: bool,
    who: String,
    reason: String,
}

#[derive(Deserialize)]
struct KeepArgs {
    pack_id: String,
    project: Option<String>,
    category: Option<String>,
    keep: bool,
    who: String,
    reason: String,
}

#[derive(Deserialize)]
struct ThemeArgs {
    pack_id: String,
    theme: String,
    reason: String,
}

#[derive(Deserialize)]
struct LikeArgs {
    pack_id: String,
    who: Option<String>,
}

fn parse<T: for<'a> Deserialize<'a>>(arguments: &str) -> Result<T, Outcome> {
    serde_json::from_str(arguments).map_err(|error| refused(format!("bad arguments: {error}")))
}

fn latest(state: &AppState, pack_id: &str) -> Result<crate::model::Revision, Outcome> {
    state.database.latest_revision(pack_id).ok().flatten().ok_or_else(|| refused(format!("no pack {pack_id}; call list_packs")))
}

/// a mod in a pack by id, slug or name
fn in_pack<'a>(lockfile: &'a crate::model::Lockfile, named: &str) -> Option<&'a crate::model::PackMod> {
    lockfile.mods.iter().find(|entry| entry.project_id == named).or_else(|| crate::diagnose::find_mod(Some(lockfile), named))
}

/// "liking 2 (Bri), cozy 8 (Bri)"
fn ratings_line(ratings: &[&Rating]) -> Vec<String> {
    ratings.iter().map(|rating| format!("{} {} ({}{})", rating.word, rating.strength, rating.who, if rating.pack_id.is_some() { ", this pack only" } else { "" })).collect()
}

pub async fn run(state: &AppState, name: &str, arguments: &str) -> Outcome {
    let result = match name {
        "read_taste" => match parse::<ReadArgs>(arguments) {
            Ok(args) => read_taste(state, args).await,
            Err(outcome) => Err(outcome),
        },
        "propose_rating" => match parse::<RatingArgs>(arguments) {
            Ok(args) => propose_rating(state, args).await,
            Err(outcome) => Err(outcome),
        },
        "propose_keep" => match parse::<KeepArgs>(arguments) {
            Ok(args) => propose_keep(state, args),
            Err(outcome) => Err(outcome),
        },
        "propose_theme" => match parse::<ThemeArgs>(arguments) {
            Ok(args) => propose_theme(state, args),
            Err(outcome) => Err(outcome),
        },
        "like_pack" => match parse::<LikeArgs>(arguments) {
            Ok(args) => like_pack(state, args).await,
            Err(outcome) => Err(outcome),
        },
        other => Err(refused(format!("{other} is not a taste tool"))),
    };
    result.unwrap_or_else(|outcome| outcome)
}

async fn read_taste(state: &AppState, args: ReadArgs) -> Result<Outcome, Outcome> {
    let revision = latest(state, &args.pack_id)?;
    let lockfile = &revision.lockfile;
    let wanted: Vec<String> = args.projects.iter().filter_map(|named| in_pack(lockfile, named).map(|entry| entry.project_id.clone())).collect();
    let ratings = taste::current_ratings(&state.database, None, Some(&args.pack_id)).map_err(|error| refused(error.to_string()))?;
    let fits = crate::mod_fit::for_revision(state, &args.pack_id, &revision);
    let rated: Vec<Value> = lockfile
        .mods
        .iter()
        .filter(|entry| wanted.is_empty() || wanted.contains(&entry.project_id))
        .filter_map(|entry| {
            let own: Vec<&Rating> = ratings.iter().filter(|rating| rating.project_id == entry.project_id).collect();
            let fit = fits.get(&entry.project_id).cloned().flatten();
            // with no mods named, only the mods someone has an opinion about, so a 268-mod pack stays readable
            let worth_listing = !own.is_empty() || !wanted.is_empty();
            worth_listing.then(|| json!({ "id": entry.project_id, "title": entry.title, "ratings": ratings_line(&own), "fit": fit.map(|fit| format!("{} ({})", fit.score, fit.reason)) }))
        })
        .collect();
    let everyone: Vec<(String, String)> = lockfile.mods.iter().map(|entry| (entry.project_id.clone(), entry.title.clone())).collect();
    let protected = taste::protections_for(state, &args.pack_id, &everyone).await.unwrap_or_default();
    let words: Vec<String> = taste::words(&state.database).unwrap_or_default().into_iter().filter(|word| !word.hidden).map(|word| word.word).collect();
    Ok(said(json!({
        "theme": revision.theme, "words": words, "mods_with_ratings": rated,
        "protected_never_propose_removing": protected.iter().map(|protection| format!("{} ({}): {}", protection.title, protection.project_id, protection.reason)).collect::<Vec<_>>(),
        "non_negotiable_categories": taste::protected_categories(&state.database).unwrap_or_default().iter().map(|category| format!("{} ({})", category.category, category.who)).collect::<Vec<_>>(),
        "players": taste::players(&state.database).unwrap_or_default(),
        "unrated": lockfile.mods.len() - lockfile.mods.iter().filter(|entry| ratings.iter().any(|rating| rating.project_id == entry.project_id)).count(),
    })))
}

async fn propose_rating(state: &AppState, args: RatingArgs) -> Result<Outcome, Outcome> {
    if args.who.trim().is_empty() {
        return Err(refused("say whose rating it is: the page note names who is talking; if it does not, ask them to set who is playing in Settings"));
    }
    if args.ratings.is_empty() || args.ratings.len() > 6 {
        return Err(refused("give between 1 and 6 words with a strength each"));
    }
    let mut ratings: Vec<(String, i64)> = Vec::new();
    for (word, strength) in &args.ratings {
        let word = taste::normalized_word(word).map_err(|error| refused(error.to_string()))?;
        if !(1..=10).contains(strength) {
            return Err(refused(format!("{word}: a strength is 1 to 10, not {strength}")));
        }
        ratings.push((word, *strength));
    }
    let lockfile = args.pack_id.as_deref().and_then(|pack_id| state.database.latest_revision(pack_id).ok().flatten()).map(|revision| revision.lockfile);
    let (project_id, title) = match lockfile.as_ref().and_then(|lockfile| in_pack(lockfile, &args.project)) {
        Some(entry) => (entry.project_id.clone(), entry.title.clone()),
        None => {
            let project = state.modrinth.project(args.project.trim()).await.map_err(|_| refused(format!("{} is neither in that pack nor on Modrinth", args.project)))?;
            (project.id, project.title)
        }
    };
    if args.only_this_pack && args.pack_id.is_none() {
        return Err(refused("only_this_pack needs the pack_id"));
    }
    let card = json!({
        "kind": "rating", "project_id": project_id, "title": title, "who": args.who.trim(), "reason": args.reason,
        "pack_id": args.pack_id.as_ref().filter(|_| args.only_this_pack), "ratings": ratings,
    });
    Ok(carded(
        json!({ "proposed": format!("{title}: {}", ratings.iter().map(|(word, strength)| format!("{word} {strength}")).collect::<Vec<_>>().join(", ")),
            "waiting_for": "the person to tap Apply; nothing is saved before that, so say the card is ready to save, not that it is written down" }),
        card,
    ))
}

fn propose_keep(state: &AppState, args: KeepArgs) -> Result<Outcome, Outcome> {
    if args.who.trim().is_empty() {
        return Err(refused("say whose mark it is: the page note names who is talking"));
    }
    let pack = state.database.get_pack(&args.pack_id).ok().flatten().ok_or_else(|| refused(format!("no pack {}; call list_packs", args.pack_id)))?;
    let revision = latest(state, &args.pack_id)?;
    let (project, category) = (args.project.as_deref().filter(|named| !named.trim().is_empty()), args.category.as_deref().map(str::trim).filter(|named| !named.is_empty()));
    if project.is_some() == category.is_some() {
        return Err(refused("give either one mod (project) or one category, not both"));
    }
    let mut card = json!({ "kind": "keep", "pack_id": pack.id, "pack_name": pack.name, "keep": args.keep, "who": args.who.trim(), "reason": args.reason, "project_id": null, "title": null, "category": null });
    if let Some(named) = project {
        let entry = in_pack(&revision.lockfile, named).ok_or_else(|| refused(format!("{named} is not in this pack; use the ids from get_pack")))?;
        card["project_id"] = json!(entry.project_id);
        card["title"] = json!(entry.title);
    }
    if let Some(category) = category {
        card["category"] = json!(category.to_lowercase());
    }
    let what = card["title"].as_str().map(String::from).or_else(|| card["category"].as_str().map(|category| format!("the {category} category"))).unwrap_or_default();
    Ok(carded(json!({ "proposed": format!("{} {what}", if args.keep { "keep" } else { "stop keeping" }), "waiting_for": "the person to tap Apply" }), card))
}

fn propose_theme(state: &AppState, args: ThemeArgs) -> Result<Outcome, Outcome> {
    let theme = args.theme.split_whitespace().collect::<Vec<_>>().join(" ");
    if theme.is_empty() || theme.chars().count() > crate::api_insights::MAX_THEME_CHARACTERS {
        return Err(refused(format!("a theme is 1 to {} characters", crate::api_insights::MAX_THEME_CHARACTERS)));
    }
    let pack = state.database.get_pack(&args.pack_id).ok().flatten().ok_or_else(|| refused(format!("no pack {}; call list_packs", args.pack_id)))?;
    let revision = latest(state, &args.pack_id)?;
    if revision.theme.as_deref() == Some(theme.as_str()) {
        return Err(refused("that is already the pack's theme"));
    }
    let card = json!({ "kind": "theme", "pack_id": pack.id, "pack_name": pack.name, "theme": theme, "before": revision.theme, "reason": args.reason });
    Ok(carded(json!({ "proposed": theme, "makes": format!("r{} with the same mods", revision.number + 1), "waiting_for": "the person to tap Apply" }), card))
}

async fn like_pack(state: &AppState, args: LikeArgs) -> Result<Outcome, Outcome> {
    let revision = latest(state, &args.pack_id)?;
    let lockfile = &revision.lockfile;
    let ratings: Vec<Rating> = taste::current_ratings(&state.database, None, Some(&args.pack_id))
        .map_err(|error| refused(error.to_string()))?
        .into_iter()
        .filter(|rating| args.who.as_deref().is_none_or(|who| rating.who.eq_ignore_ascii_case(who)))
        .collect();
    let kept = taste::kept(&state.database, &args.pack_id).unwrap_or_default();
    let protected = taste::protected_categories(&state.database).unwrap_or_default();
    let ids: Vec<String> = lockfile.mods.iter().map(|entry| entry.project_id.clone()).collect();
    let categories: HashMap<String, Vec<String>> = state.modrinth.projects(&ids).await.unwrap_or_default().into_iter().map(|project| (project.id, project.categories)).collect();
    let category_of = |id: &str| categories.get(id).and_then(|found| found.iter().find(|category| *category != "fabric" && *category != "forge").cloned()).unwrap_or_else(|| "other".into());
    let loved = |id: &str| ratings.iter().any(|rating| rating.project_id == id && rating.strength >= 7 && rating.word != "a pain");
    let disliked = |id: &str| taste::liking_of(&ratings, id).iter().any(|(_, strength)| *strength <= taste::DISLIKED_AT_MOST);
    let mut favourites: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut in_protected: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for entry in lockfile.mods.iter().filter(|entry| entry.required_by.is_none()) {
        let mod_categories = categories.get(&entry.project_id).cloned().unwrap_or_default();
        if kept.iter().any(|mark| mark.project_id == entry.project_id) || loved(&entry.project_id) {
            favourites.entry(category_of(&entry.project_id)).or_default().push(format!("{} ({})", entry.title, entry.project_id));
        }
        if let Some(category) = protected.iter().find(|category| mod_categories.contains(&category.category)) {
            in_protected.entry(category.category.clone()).or_default().push(format!("{} ({})", entry.title, entry.project_id));
        }
    }
    let leave_out: Vec<String> = lockfile.mods.iter().filter(|entry| disliked(&entry.project_id)).map(|entry| entry.title.clone()).collect();
    Ok(said(json!({
        "pack": args.pack_id, "theme": revision.theme, "minecraft": lockfile.game_version, "loader": lockfile.loader,
        "kept_or_rated_high_by_category": favourites, "in_non_negotiable_categories": in_protected,
        "rated_low_leave_out": leave_out, "liking_word": LIKING,
        "next": "ask what should be different this time, then propose_new_pack with the mods they pick (ids above)",
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratings_say_who_and_whether_they_are_only_for_this_pack() {
        let rating = Rating { project_id: "x".into(), title: String::new(), word: "liking".into(), strength: 2, who: "Bri".into(), pack_id: Some("aged".into()), valid_from: String::new() };
        assert_eq!(ratings_line(&[&rating]), ["liking 2 (Bri, this pack only)"]);
    }

    #[test]
    fn every_taste_tool_is_described() {
        let names: Vec<String> = definitions().iter().map(|tool| tool["function"]["name"].as_str().unwrap().to_string()).collect();
        assert!(names.iter().all(|name| handles(name)));
        assert_eq!(names.len(), 5);
    }
}
