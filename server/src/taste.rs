//! what a player thinks of mods, stored as she said it (12-18).
//!
//! - **words**: cozy, useful, pretty... plus any word she adds ("kitschy").
//!   a word is never deleted, only hidden from the picker. `liking` is built in
//!   and means plain liking: 1 is "don't ever show me this again", 5 neutral,
//!   10 "amazing".
//! - **ratings**: a word and a strength 1-10 for a mod, by one player, about
//!   the mod in general or only in one pack. a changed rating closes the old
//!   row (`valid_to`) and opens a new one, so history stays.
//! - **keep marks**: a mod she never wants removed from one pack.
//! - **non-negotiable categories**: Modrinth categories (decoration for
//!   furniture, food for farming) she wants in any pack; every mod in one is
//!   protected like a kept mod.
//!
//! who is a name the device chose once (Settings); there are no accounts yet
//! (PRI-1512). nothing Fade does writes here: his `propose_rating` and
//! `propose_keep` are cards she taps.

use std::collections::HashMap;

use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::db::Database;
use crate::error::{AppError, AppResult};
use crate::model::now;
use crate::state::AppState;

pub const TABLES: &str = "
CREATE TABLE IF NOT EXISTS taste_words (
    word TEXT PRIMARY KEY COLLATE NOCASE,
    starter INTEGER NOT NULL DEFAULT 0,
    created_by TEXT,
    created_at TEXT NOT NULL,
    hidden_at TEXT
);
CREATE TABLE IF NOT EXISTS mod_ratings (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id TEXT NOT NULL,
    title TEXT NOT NULL DEFAULT '',
    word TEXT NOT NULL COLLATE NOCASE,
    strength INTEGER NOT NULL CHECK (strength BETWEEN 1 AND 10),
    who TEXT NOT NULL,
    pack_id TEXT,
    valid_from TEXT NOT NULL,
    valid_to TEXT
);
CREATE TABLE IF NOT EXISTS protected_mods (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    pack_id TEXT NOT NULL,
    project_id TEXT NOT NULL,
    title TEXT NOT NULL DEFAULT '',
    who TEXT NOT NULL,
    created_at TEXT NOT NULL,
    retired_at TEXT
);
CREATE TABLE IF NOT EXISTS protected_categories (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    category TEXT NOT NULL,
    who TEXT NOT NULL,
    created_at TEXT NOT NULL,
    retired_at TEXT
);
";

/// the built-in word for plain liking; low on it keeps a mod out of Fade's suggestions
pub const LIKING: &str = "liking";
/// liking at or below this is "don't suggest this to me again"
pub const DISLIKED_AT_MOST: i64 = 3;
/// a rating at or above this makes Fade ask before removing the mod
pub const LOVED_AT_LEAST: i64 = 8;
/// the words in the picker before she adds her own (her list, 12-18)
pub const STARTER_WORDS: &[&str] = &[LIKING, "cozy", "useful", "pretty", "replayable", "convenient", "a pain"];
const MAX_WORD_CHARACTERS: usize = 30;

/// her starter words, written once; a word she hid stays hidden
pub fn seed(connection: &rusqlite::Connection) -> rusqlite::Result<()> {
    for word in STARTER_WORDS {
        connection.execute("INSERT OR IGNORE INTO taste_words (word, starter, created_at) VALUES (?1, 1, ?2)", params![word, now()])?;
    }
    Ok(())
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Word {
    pub word: String,
    pub starter: bool,
    pub hidden: bool,
    /// current ratings that use it, so the words she uses come first
    pub uses: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Rating {
    pub project_id: String,
    #[serde(default)]
    pub title: String,
    pub word: String,
    pub strength: i64,
    pub who: String,
    /// None: the mod in general; Some: only in this pack
    #[serde(default)]
    pub pack_id: Option<String>,
    #[serde(default)]
    pub valid_from: String,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Kept {
    pub project_id: String,
    pub title: String,
    pub who: String,
    pub since: String,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ProtectedCategory {
    pub category: String,
    pub who: String,
    pub since: String,
}

/// why one mod may not be removed
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Protection {
    pub project_id: String,
    pub title: String,
    pub reason: String,
}

/// a word as it is stored: trimmed, lower case, one space between parts
pub fn normalized_word(word: &str) -> AppResult<String> {
    let word = word.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    if word.is_empty() || word.chars().count() > MAX_WORD_CHARACTERS {
        return Err(AppError::BadRequest(format!("a word needs 1 to {MAX_WORD_CHARACTERS} characters")));
    }
    Ok(word)
}

fn normalized_who(who: &str) -> AppResult<String> {
    let who = who.trim();
    if who.is_empty() || who.chars().count() > 40 {
        return Err(AppError::BadRequest("say who is playing on this device first (Settings)".into()));
    }
    Ok(who.to_string())
}

pub fn words(database: &Database) -> AppResult<Vec<Word>> {
    Ok(database.with(|c| {
        let mut statement = c.prepare(
            "SELECT w.word, w.starter, w.hidden_at IS NOT NULL,
                    (SELECT COUNT(*) FROM mod_ratings r WHERE r.word = w.word AND r.valid_to IS NULL) AS uses
             FROM taste_words w ORDER BY w.word = ?1 DESC, uses DESC, w.starter DESC, w.created_at",
        )?;
        let rows = statement.query_map(params![LIKING], |row| Ok(Word { word: row.get(0)?, starter: row.get(1)?, hidden: row.get(2)?, uses: row.get(3)? }))?;
        rows.collect()
    })?)
}

pub fn add_word(database: &Database, word: &str, who: &str) -> AppResult<String> {
    let word = normalized_word(word)?;
    database.with(|c| {
        c.execute("INSERT OR IGNORE INTO taste_words (word, created_by, created_at) VALUES (?1, ?2, ?3)", params![word, who.trim(), now()])?;
        // adding a hidden word again brings it back
        c.execute("UPDATE taste_words SET hidden_at = NULL WHERE word = ?1", params![word])
    })?;
    Ok(word)
}

/// hide a word from the picker or bring it back; its ratings stay
pub fn hide_word(database: &Database, word: &str, hidden: bool) -> AppResult<()> {
    let word = normalized_word(word)?;
    if word == LIKING && hidden {
        return Err(AppError::BadRequest("liking is built in: it is how Fade knows what not to suggest".into()));
    }
    let changed = database.with(|c| {
        c.execute("UPDATE taste_words SET hidden_at = CASE WHEN ?2 THEN COALESCE(hidden_at, ?3) ELSE NULL END WHERE word = ?1", params![word, hidden, now()])
    })?;
    if changed == 0 {
        return Err(AppError::NotFound(format!("no word {word}")));
    }
    Ok(())
}

/// set (or, with `strength` None, clear) one rating; the row it replaces is closed, never changed
pub fn rate(database: &Database, rating: &Rating, strength: Option<i64>) -> AppResult<()> {
    let word = normalized_word(&rating.word)?;
    let who = normalized_who(&rating.who)?;
    if let Some(strength) = strength.filter(|strength| !(1..=10).contains(strength)) {
        return Err(AppError::BadRequest(format!("a strength is 1 to 10, not {strength}")));
    }
    let stamp = now();
    database.with(|c| {
        c.execute("INSERT OR IGNORE INTO taste_words (word, created_by, created_at) VALUES (?1, ?2, ?3)", params![word, who, stamp])?;
        c.execute(
            "UPDATE mod_ratings SET valid_to = ?5 WHERE project_id = ?1 AND word = ?2 AND who = ?3 AND pack_id IS ?4 AND valid_to IS NULL",
            params![rating.project_id, word, who, rating.pack_id, stamp],
        )?;
        if let Some(strength) = strength {
            c.execute(
                "INSERT INTO mod_ratings (project_id, title, word, strength, who, pack_id, valid_from) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![rating.project_id, rating.title, word, strength, who, rating.pack_id, stamp],
            )?;
        }
        Ok(())
    })?;
    Ok(())
}

/// the ratings in force: for these mods (or all), as seen from one pack (its own ratings and the general ones)
pub fn current_ratings(database: &Database, project_ids: Option<&[String]>, pack_id: Option<&str>) -> AppResult<Vec<Rating>> {
    let all: Vec<Rating> = database.with(|c| {
        let mut statement = c.prepare(
            "SELECT project_id, title, word, strength, who, pack_id, valid_from FROM mod_ratings
             WHERE valid_to IS NULL AND (pack_id IS NULL OR pack_id IS ?1) ORDER BY project_id, word, who",
        )?;
        let rows = statement.query_map(params![pack_id], |row| {
            Ok(Rating { project_id: row.get(0)?, title: row.get(1)?, word: row.get(2)?, strength: row.get(3)?, who: row.get(4)?, pack_id: row.get(5)?, valid_from: row.get(6)? })
        })?;
        rows.collect()
    })?;
    Ok(match project_ids {
        Some(ids) => all.into_iter().filter(|rating| ids.contains(&rating.project_id)).collect(),
        None => all,
    })
}

/// a mod's liking by anyone as seen from a pack: a pack-only rating wins over a general one by the same person
pub fn liking_of(ratings: &[Rating], project_id: &str) -> Vec<(String, i64)> {
    let mut by_who: HashMap<String, (bool, i64)> = HashMap::new();
    for rating in ratings.iter().filter(|rating| rating.project_id == project_id && rating.word == LIKING) {
        let pack_only = rating.pack_id.is_some();
        let entry = by_who.entry(rating.who.clone()).or_insert((pack_only, rating.strength));
        if pack_only || !entry.0 {
            *entry = (pack_only, rating.strength);
        }
    }
    let mut likings: Vec<(String, i64)> = by_who.into_iter().map(|(who, (_, strength))| (who, strength)).collect();
    likings.sort();
    likings
}

pub fn keep(database: &Database, pack_id: &str, project_id: &str, title: &str, who: &str, on: bool) -> AppResult<()> {
    let stamp = now();
    if on {
        let who = normalized_who(who)?;
        database.with(|c| {
            let already: Option<i64> = c
                .query_row("SELECT id FROM protected_mods WHERE pack_id = ?1 AND project_id = ?2 AND retired_at IS NULL", params![pack_id, project_id], |row| row.get(0))
                .optional()?;
            if already.is_none() {
                c.execute("INSERT INTO protected_mods (pack_id, project_id, title, who, created_at) VALUES (?1, ?2, ?3, ?4, ?5)", params![pack_id, project_id, title, who, stamp])?;
            }
            Ok(())
        })?;
        return Ok(());
    }
    database.with(|c| c.execute("UPDATE protected_mods SET retired_at = ?3 WHERE pack_id = ?1 AND project_id = ?2 AND retired_at IS NULL", params![pack_id, project_id, stamp]))?;
    Ok(())
}

pub fn kept(database: &Database, pack_id: &str) -> AppResult<Vec<Kept>> {
    Ok(database.with(|c| {
        let mut statement = c.prepare("SELECT project_id, title, who, created_at FROM protected_mods WHERE pack_id = ?1 AND retired_at IS NULL ORDER BY title")?;
        let rows = statement.query_map(params![pack_id], |row| Ok(Kept { project_id: row.get(0)?, title: row.get(1)?, who: row.get(2)?, since: row.get(3)? }))?;
        rows.collect()
    })?)
}

pub fn protect_category(database: &Database, category: &str, who: &str, on: bool) -> AppResult<()> {
    let category = category.trim().to_lowercase();
    if category.is_empty() || category.len() > 40 {
        return Err(AppError::BadRequest("name a Modrinth category, like decoration or food".into()));
    }
    let stamp = now();
    if on {
        let who = normalized_who(who)?;
        database.with(|c| {
            let already: Option<i64> = c.query_row("SELECT id FROM protected_categories WHERE category = ?1 AND retired_at IS NULL", params![category], |row| row.get(0)).optional()?;
            if already.is_none() {
                c.execute("INSERT INTO protected_categories (category, who, created_at) VALUES (?1, ?2, ?3)", params![category, who, stamp])?;
            }
            Ok(())
        })?;
        return Ok(());
    }
    database.with(|c| c.execute("UPDATE protected_categories SET retired_at = ?2 WHERE category = ?1 AND retired_at IS NULL", params![category, stamp]))?;
    Ok(())
}

pub fn protected_categories(database: &Database) -> AppResult<Vec<ProtectedCategory>> {
    Ok(database.with(|c| {
        let mut statement = c.prepare("SELECT category, who, created_at FROM protected_categories WHERE retired_at IS NULL ORDER BY category")?;
        let rows = statement.query_map([], |row| Ok(ProtectedCategory { category: row.get(0)?, who: row.get(1)?, since: row.get(2)? }))?;
        rows.collect()
    })?)
}

/// everyone who has rated or kept anything, for the "who is playing" picker
pub fn players(database: &Database) -> AppResult<Vec<String>> {
    Ok(database.with(|c| {
        let mut statement = c.prepare("SELECT who FROM mod_ratings UNION SELECT who FROM protected_mods UNION SELECT who FROM protected_categories ORDER BY 1")?;
        let rows = statement.query_map([], |row| row.get(0))?;
        rows.collect()
    })?)
}

/// which of these mods may not leave this pack, and why: a keep mark, or a non-negotiable category.
/// `categories` is each mod's Modrinth categories. pure, so the rule is tested without a database
pub fn protections(mods: &[(String, String)], kept: &[Kept], categories: &HashMap<String, Vec<String>>, protected: &[ProtectedCategory]) -> Vec<Protection> {
    mods.iter()
        .filter_map(|(project_id, title)| {
            if let Some(mark) = kept.iter().find(|mark| &mark.project_id == project_id) {
                return Some(Protection { project_id: project_id.clone(), title: title.clone(), reason: format!("{} marked {title} keep in this pack", mark.who) });
            }
            let mod_categories = categories.get(project_id)?;
            let category = protected.iter().find(|category| mod_categories.contains(&category.category))?;
            Some(Protection { project_id: project_id.clone(), title: title.clone(), reason: format!("{title} is {}, a category {} calls non-negotiable", category.category, category.who) })
        })
        .collect()
}

/// the protections among mods about to leave a pack, reading the marks, the categories and Modrinth
pub async fn protections_for(state: &AppState, pack_id: &str, leaving: &[(String, String)]) -> AppResult<Vec<Protection>> {
    if leaving.is_empty() {
        return Ok(vec![]);
    }
    let kept = kept(&state.database, pack_id)?;
    let protected = protected_categories(&state.database)?;
    let categories: HashMap<String, Vec<String>> = if protected.is_empty() {
        HashMap::new()
    } else {
        let ids: Vec<String> = leaving.iter().map(|(id, _)| id.clone()).collect();
        state.modrinth.projects(&ids).await?.into_iter().map(|project| (project.id, project.categories)).collect()
    };
    Ok(protections(leaving, &kept, &categories, &protected))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept_mark(project_id: &str, who: &str) -> Kept {
        Kept { project_id: project_id.into(), title: String::new(), who: who.into(), since: String::new() }
    }

    #[test]
    fn a_kept_mod_or_a_non_negotiable_category_protects_and_says_why() {
        let leaving = vec![("furni".to_string(), "Furniture Mod".to_string()), ("ez".to_string(), "EnvironmentZ".to_string()), ("farm".to_string(), "Farm & Charm".to_string())];
        let categories = HashMap::from([("furni".to_string(), vec!["decoration".to_string()]), ("farm".to_string(), vec!["food".to_string(), "decoration".to_string()]), ("ez".to_string(), vec!["game-mechanics".to_string()])]);
        let protected = vec![ProtectedCategory { category: "decoration".into(), who: "Bri".into(), since: String::new() }];
        let found = protections(&leaving, &[kept_mark("farm", "Bri")], &categories, &protected);
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0].reason, "Furniture Mod is decoration, a category Bri calls non-negotiable");
        assert_eq!(found[1].reason, "Bri marked Farm & Charm keep in this pack", "a keep mark is named before a category");
        assert!(protections(&leaving, &[], &categories, &[]).is_empty(), "nothing marked, nothing protected");
    }

    #[test]
    fn a_pack_only_liking_wins_over_the_general_one_by_the_same_person() {
        let rating = |who: &str, strength: i64, pack: Option<&str>| Rating { project_id: "m".into(), title: String::new(), word: LIKING.into(), strength, who: who.into(), pack_id: pack.map(String::from), valid_from: String::new() };
        let ratings = vec![rating("Bri", 9, None), rating("Bri", 2, Some("aged")), rating("Peter", 7, None)];
        assert_eq!(liking_of(&ratings, "m"), vec![("Bri".to_string(), 2), ("Peter".to_string(), 7)]);
        assert_eq!(liking_of(&[rating("Bri", 2, Some("aged")), rating("Bri", 9, None)], "m"), vec![("Bri".to_string(), 2)], "order does not matter");
    }

    #[test]
    fn a_changed_rating_closes_the_old_row_and_history_stays() {
        let database = Database::in_memory();
        let rating = Rating { project_id: "sa".into(), title: "Spawn Animations".into(), word: "Cozy".into(), strength: 0, who: "Bri".into(), pack_id: None, valid_from: String::new() };
        rate(&database, &rating, Some(4)).unwrap();
        rate(&database, &rating, Some(9)).unwrap();
        let now_in_force = current_ratings(&database, None, None).unwrap();
        assert_eq!(now_in_force.iter().map(|r| (r.word.as_str(), r.strength)).collect::<Vec<_>>(), [("cozy", 9)]);
        let rows: i64 = database.with(|c| c.query_row("SELECT COUNT(*) FROM mod_ratings", [], |row| row.get(0))).unwrap();
        assert_eq!(rows, 2, "the 4 is closed, not overwritten");
        rate(&database, &rating, None).unwrap();
        assert!(current_ratings(&database, None, None).unwrap().is_empty(), "clearing closes it");
        // a pack-only rating is seen from that pack, not from another
        rate(&database, &Rating { pack_id: Some("aged".into()), ..rating.clone() }, Some(2)).unwrap();
        assert_eq!(current_ratings(&database, None, Some("aged")).unwrap().len(), 1);
        assert!(current_ratings(&database, None, Some("other")).unwrap().is_empty());
        assert!(rate(&database, &rating, Some(11)).is_err());
        assert!(rate(&database, &Rating { who: " ".into(), ..rating }, Some(5)).is_err(), "a rating needs a name");
    }

    #[test]
    fn words_are_hidden_never_deleted_and_liking_cannot_be_hidden() {
        let database = Database::in_memory();
        assert_eq!(words(&database).unwrap()[0].word, LIKING, "liking comes first");
        add_word(&database, "Kitschy", "Bri").unwrap();
        hide_word(&database, "kitschy", true).unwrap();
        assert!(words(&database).unwrap().iter().any(|word| word.word == "kitschy" && word.hidden));
        add_word(&database, "kitschy", "Bri").unwrap();
        assert!(words(&database).unwrap().iter().any(|word| word.word == "kitschy" && !word.hidden), "adding it again brings it back");
        assert!(hide_word(&database, LIKING, true).is_err());
        keep(&database, "aged", "farm", "Farm & Charm", "Bri", true).unwrap();
        keep(&database, "aged", "farm", "Farm & Charm", "Bri", true).unwrap();
        assert_eq!(kept(&database, "aged").unwrap().len(), 1, "keeping twice is one mark");
        keep(&database, "aged", "farm", "", "", false).unwrap();
        assert!(kept(&database, "aged").unwrap().is_empty());
        protect_category(&database, "Decoration", "Bri", true).unwrap();
        assert_eq!(protected_categories(&database).unwrap()[0].category, "decoration");
        assert_eq!(players(&database).unwrap(), ["Bri"]);
    }

    #[test]
    fn words_are_stored_plain() {
        assert_eq!(normalized_word("  Kitschy  ").unwrap(), "kitschy");
        assert_eq!(normalized_word("A   pain").unwrap(), "a pain");
        assert!(normalized_word("   ").is_err());
        assert!(normalized_word(&"x".repeat(31)).is_err());
    }
}
