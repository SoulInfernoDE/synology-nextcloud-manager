//! Managed blocks in files that also hold settings of others.
//!
//! The manager owns only the lines between its markers; everything else in
//! the file stays as it is.

pub const BEGIN: &str = "BEGIN Manager for Nextcloud (managed block, changes are overwritten)";
pub const END: &str = "END Manager for Nextcloud";

/// The block with markers, for a file with `comment` as comment prefix.
pub fn block(comment: &str, body: &str) -> String {
    let body = body.trim_end_matches('\n');
    format!("{comment} {BEGIN}\n{body}\n{comment} {END}\n")
}

/// `text` with the managed block replaced by `body`, or appended if there is
/// none yet. An empty `body` removes the block.
pub fn replace(text: &str, comment: &str, body: &str) -> String {
    let begin = format!("{comment} {BEGIN}");
    let end = format!("{comment} {END}");
    let mut out = String::new();
    let mut inside = false;
    let mut replaced = false;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_end();
        if !inside && trimmed == begin {
            inside = true;
            if !replaced && !body.is_empty() {
                out.push_str(&block(comment, body));
            }
            replaced = true;
            continue;
        }
        if inside {
            if trimmed == end {
                inside = false;
            }
            continue;
        }
        out.push_str(line);
    }
    if inside {
        // An unterminated block: everything after the marker was ours.
    }
    if !replaced && !body.is_empty() {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(&block(comment, body));
    }
    out
}

/// The body of the managed block, if present.
pub fn extract(text: &str, comment: &str) -> Option<String> {
    let begin = format!("{comment} {BEGIN}");
    let end = format!("{comment} {END}");
    let start = text.lines().position(|l| l.trim_end() == begin)?;
    let lines: Vec<&str> = text.lines().skip(start + 1).take_while(|l| l.trim_end() != end).collect();
    Some(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appends_replaces_and_removes() {
        let original = "own line\nTimeOut 60\n";
        let a = replace(original, "#", "TimeOut 3600");
        assert!(a.starts_with(original));
        assert_eq!(extract(&a, "#").as_deref(), Some("TimeOut 3600"));
        let b = replace(&a, "#", "TimeOut 1800");
        assert_eq!(extract(&b, "#").as_deref(), Some("TimeOut 1800"));
        assert_eq!(b.matches(BEGIN).count(), 1);
        let c = replace(&b, "#", "");
        assert_eq!(c, original);
    }

    #[test]
    fn keeps_text_after_the_block() {
        let a = replace("a\n", "#", "x");
        let a = format!("{a}after\n");
        let b = replace(&a, "#", "y");
        assert!(b.ends_with("after\n"));
        assert_eq!(extract(&b, "#").as_deref(), Some("y"));
    }

    #[test]
    fn idempotent() {
        let a = replace("", "#", "x\ny");
        assert_eq!(replace(&a, "#", "x\ny"), a);
    }
}
