//! Scopes: the top-level areas tasks, events and calendar feeds belong to.

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::ids::INBOX_SCOPE_ID;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Scope {
    pub id: String,
    pub name: String,
    /// The built-in scope that receives tasks created without one.
    pub is_inbox: bool,
}

/// Live scopes, Inbox first, then oldest to newest.
pub fn list(conn: &Connection) -> Result<Vec<Scope>> {
    let mut statement = conn.prepare(
        "SELECT id, name FROM scopes
         WHERE deleted_at IS NULL
         ORDER BY id = ?1 DESC, created_at, id",
    )?;
    let scopes = statement
        .query_map([INBOX_SCOPE_ID], |row| {
            let id: String = row.get(0)?;
            Ok(Scope {
                is_inbox: id == INBOX_SCOPE_ID,
                id,
                name: row.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(scopes)
}
