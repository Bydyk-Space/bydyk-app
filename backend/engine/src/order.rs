//! Manual order as numbered positions: 0, 1, 2, ...

use serde_json::json;

use crate::changes::Writer;
use crate::error::Result;

/// A row's id and the position it currently holds.
pub(crate) type Placed = (String, i64);

/// Moves `id` to sit just before `before` (or to the end), then renumbers.
/// `rows` is the current order. Only rows whose number changes are written.
pub(crate) fn move_before(
    writer: &mut Writer<'_>,
    table: &str,
    rows: Vec<Placed>,
    id: &str,
    before: Option<&str>,
) -> Result<()> {
    let (mut moving, mut rest): (Vec<Placed>, Vec<Placed>) =
        rows.into_iter().partition(|(row_id, _)| row_id == id);
    let Some(moved) = moving.pop() else {
        return Ok(());
    };
    let index = before
        .and_then(|target| rest.iter().position(|(row_id, _)| row_id == target))
        .unwrap_or(rest.len());
    rest.insert(index, moved);
    renumber(writer, table, &rest)
}

/// Gives the rows the positions 0, 1, 2, ... in the order given.
pub(crate) fn renumber(writer: &mut Writer<'_>, table: &str, rows: &[Placed]) -> Result<()> {
    for (wanted, (id, current)) in (0_i64..).zip(rows) {
        if *current != wanted {
            writer.set(table, id, &[("position", json!(wanted))])?;
        }
    }
    Ok(())
}
