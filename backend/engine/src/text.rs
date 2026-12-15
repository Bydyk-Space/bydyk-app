//! Checks on the text a user types.

use crate::error::{Error, Result};

/// A required one-line text such as a title: trimmed, not empty, not too long.
/// `owner` and `what` word the message: "a task" and "title" give "a task needs a title".
pub(crate) fn required(text: &str, owner: &str, what: &str, max_chars: usize) -> Result<String> {
    let text = text.trim();
    if text.is_empty() {
        return Err(Error::Invalid(format!("{owner} needs a {what}")));
    }
    if text.chars().count() > max_chars {
        return Err(Error::Invalid(format!(
            "{owner} {what} can be at most {max_chars} characters"
        )));
    }
    Ok(text.to_string())
}

/// Refuses optional text that is longer than `max_chars`, with `too_long` as the message.
pub(crate) fn limit(text: &str, max_chars: usize, too_long: &str) -> Result<()> {
    if text.chars().count() > max_chars {
        return Err(Error::Invalid(too_long.to_string()));
    }
    Ok(())
}
