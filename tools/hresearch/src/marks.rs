//! The two marks a person puts on a card beside it in its sources directory: its tags,
//! and a retraction that hides a wrong card from every search.

use std::path::Path;

use crate::Error;
use crate::layout::card_paths;

fn is_tag(t: &str) -> bool {
    !t.is_empty()
        && t.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// A card's tags, sorted and deduplicated; malformed entries are skipped.
pub fn read_tags(dir: &Path) -> Vec<String> {
    let raw: Vec<serde_json::Value> = std::fs::read_to_string(dir.join("tags.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let set: std::collections::BTreeSet<String> = raw
        .iter()
        .filter_map(|v| v.as_str())
        .filter(|t| is_tag(t))
        .map(String::from)
        .collect();
    set.into_iter().collect()
}

/// Adds or removes tags on the card named by its rendered file or its sources
/// directory, and returns its tags after the change. A tag is `[a-z0-9-]+`; a malformed
/// one is [`Error::Invalid`] and nothing is written.
pub fn set_tags(card: &Path, tags: &[String], remove: bool) -> Result<Vec<String>, Error> {
    let (dir, _) = card_paths(card);
    if !dir.join("card.json").exists() {
        return Err(Error::NotFound(format!(
            "tag: no card at {}",
            card.display()
        )));
    }
    let bad: Vec<&str> = tags
        .iter()
        .map(String::as_str)
        .filter(|t| !is_tag(t))
        .collect();
    if !bad.is_empty() {
        return Err(Error::Invalid(format!(
            "tag: not a tag (lowercase letters, digits, '-'): {}",
            bad.join(" ")
        )));
    }
    let mut current: std::collections::BTreeSet<String> = read_tags(&dir).into_iter().collect();
    for t in tags {
        if remove {
            current.remove(t);
        } else {
            current.insert(t.clone());
        }
    }
    let now: Vec<String> = current.into_iter().collect();
    let quoted: Vec<String> = now.iter().map(|t| format!("\"{t}\"")).collect();
    std::fs::write(dir.join("tags.json"), format!("[{}]\n", quoted.join(", ")))?;
    Ok(now)
}

/// Hides a wrong card from search and `space S`, keeping `reason` beside it; deleting
/// `retracted.json` undoes it. An empty reason is [`Error::Invalid`].
pub fn retract(card: &Path, reason: &str, when: &str) -> Result<(), Error> {
    let (dir, _) = card_paths(card);
    if !dir.join("card.json").exists() {
        return Err(Error::NotFound(format!(
            "retract: no card at {}",
            card.display()
        )));
    }
    if reason.trim().is_empty() {
        return Err(Error::Invalid("retract: a reason is required".into()));
    }
    let body = serde_json::json!({ "reason": reason, "retracted": when });
    let json = serde_json::to_string_pretty(&body).map_err(|e| Error::Failed(e.to_string()))?;
    std::fs::write(dir.join("retracted.json"), json + "\n")?;
    Ok(())
}
