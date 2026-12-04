//! sqlite persistence for a pack's override files (configs, scripts, menu art)
//! and for the warnings someone has marked as seen.
//!
//! overrides belong to revisions, like the lockfile: a row holds the zip a
//! revision and every later one export, until a later row takes over. so
//! adding files as r7 leaves what r1 to r6 export exactly as it was. packs
//! from before this kept one zip per pack (`pack_overrides`); it is carried
//! over once as "from r1", and the old table is left in place, unread.

use std::collections::HashSet;

use rusqlite::{params, OptionalExtension};

use crate::db::Database;
use crate::model::now;

pub const TABLES: &str = "
CREATE TABLE IF NOT EXISTS revision_overrides (
    pack_id TEXT NOT NULL REFERENCES packs(id) ON DELETE CASCADE,
    from_revision INTEGER NOT NULL,
    zip BLOB NOT NULL,
    PRIMARY KEY (pack_id, from_revision)
);
INSERT OR IGNORE INTO revision_overrides (pack_id, from_revision, zip) SELECT pack_id, 1, zip FROM pack_overrides;
CREATE TABLE IF NOT EXISTS seen_warnings (
    pack_id TEXT NOT NULL REFERENCES packs(id) ON DELETE CASCADE,
    key TEXT NOT NULL,
    seen_at TEXT NOT NULL,
    PRIMARY KEY (pack_id, key)
);
";

impl Database {
    /// the override files revision `from_revision` and later revisions export (until a later row)
    pub fn set_overrides(&self, pack_id: &str, from_revision: i64, zip: &[u8]) -> rusqlite::Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT INTO revision_overrides (pack_id, from_revision, zip) VALUES (?1, ?2, ?3) ON CONFLICT(pack_id, from_revision) DO UPDATE SET zip = ?3",
                params![pack_id, from_revision, zip],
            )
            .map(|_| ())
        })
    }

    /// the override files one revision exports, or None when it has none
    pub fn overrides(&self, pack_id: &str, revision: i64) -> rusqlite::Result<Option<Vec<u8>>> {
        self.with(|c| {
            c.query_row(
                "SELECT zip FROM revision_overrides WHERE pack_id = ?1 AND from_revision <= ?2 ORDER BY from_revision DESC LIMIT 1",
                params![pack_id, revision],
                |row| row.get(0),
            )
            .optional()
        })
    }

    pub fn seen_warnings(&self, pack_id: &str) -> rusqlite::Result<HashSet<String>> {
        self.with(|c| {
            let mut statement = c.prepare("SELECT key FROM seen_warnings WHERE pack_id = ?1")?;
            let keys = statement.query_map(params![pack_id], |row| row.get(0))?.collect::<rusqlite::Result<HashSet<String>>>();
            keys
        })
    }

    pub fn mark_warning_seen(&self, pack_id: &str, key: &str, seen: bool) -> rusqlite::Result<()> {
        self.with(|c| {
            if seen {
                c.execute("INSERT OR IGNORE INTO seen_warnings (pack_id, key, seen_at) VALUES (?1, ?2, ?3)", params![pack_id, key, now()])?;
            } else {
                c.execute("DELETE FROM seen_warnings WHERE pack_id = ?1 AND key = ?2", params![pack_id, key])?;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::db::Database;

    #[test]
    fn each_revision_exports_the_overrides_it_was_made_with() {
        let database = Database::in_memory();
        database.create_pack("p", "Aged", "").unwrap();
        database.set_overrides("p", 1, b"as imported").unwrap();
        assert_eq!(database.overrides("p", 1).unwrap().as_deref(), Some(&b"as imported"[..]));
        assert_eq!(database.overrides("p", 6).unwrap().as_deref(), Some(&b"as imported"[..]), "later revisions inherit");
        database.set_overrides("p", 7, b"with the menu art").unwrap();
        assert_eq!(database.overrides("p", 6).unwrap().as_deref(), Some(&b"as imported"[..]), "r6 is untouched by r7");
        assert_eq!(database.overrides("p", 7).unwrap().as_deref(), Some(&b"with the menu art"[..]));
        assert_eq!(database.overrides("p", 9).unwrap().as_deref(), Some(&b"with the menu art"[..]));
        assert_eq!(database.overrides("other", 1).unwrap(), None);
    }

    #[test]
    fn a_warning_is_seen_per_pack_until_unmarked() {
        let database = Database::in_memory();
        database.create_pack("p", "Aged", "").unwrap();
        database.mark_warning_seen("p", "mixin_skipped:abc", true).unwrap();
        database.mark_warning_seen("p", "mixin_skipped:abc", true).unwrap();
        assert!(database.seen_warnings("p").unwrap().contains("mixin_skipped:abc"));
        database.mark_warning_seen("p", "mixin_skipped:abc", false).unwrap();
        assert!(database.seen_warnings("p").unwrap().is_empty());
    }
}
