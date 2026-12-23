//! Load marked Rust examples from published guides for integration and scenario tests.

use std::collections::BTreeMap;

/// Return the same Rust bodies rustdoc executes under the live test target.
///
/// # Parameters
///
/// - `document` is the complete Markdown source of the published guide.
///
/// # Returns
///
/// A map from identifiers borrowed from `document` to owned Rust source strings.
///
/// # Errors
///
/// Reject missing, empty or duplicate markers and incomplete or unsupported fences.
pub fn examples(document: &str) -> Result<BTreeMap<&str, String>, String> {
    let mut results = BTreeMap::new();
    let mut lines = document.lines().enumerate();
    while let Some((index, raw_line)) = lines.next() {
        let number = index + 1;
        let line = raw_line.trim();
        if line.starts_with("```") || line.starts_with("~~~") {
            return Err(format!("unmarked fence on line {number}"));
        }
        let Some(marker) = line.strip_prefix("<!-- tested-example:") else {
            continue;
        };
        let id = marker
            .strip_suffix(" -->")
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .ok_or_else(|| format!("missing identifier on line {number}"))?;
        let body = read_body(&mut lines, id)?;
        if results.insert(id, body).is_some() {
            return Err(format!("duplicate identifier {id}"));
        }
    }
    Ok(results)
}

/// Consume one complete fenced example, leaving the next marker unread.
fn read_body<'a>(
    lines: &mut impl Iterator<Item = (usize, &'a str)>,
    id: &str,
) -> Result<String, String> {
    if lines.next().map(|(_, text)| text) != Some("```rust,ignore,standalone_crate") {
        return Err(format!("missing live Rust fence for {id}"));
    }
    let mut body = Vec::new();
    loop {
        let (_, text) = lines
            .next()
            .ok_or_else(|| format!("unterminated example {id}"))?;
        let fence = text.trim_start_matches(' ');
        if text.len() - fence.len() <= 3 && fence.trim_end_matches([' ', '\t']) == "```" {
            break;
        }
        if text.trim_start().starts_with("```") {
            return Err(format!("unterminated example {id}"));
        }
        body.push(text);
    }
    if body.iter().all(|text| text.trim().is_empty()) {
        return Err(format!("empty example {id}"));
    }
    Ok(body.join("\n"))
}
