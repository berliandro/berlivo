//! Vocabulary CSV import/export (Hex Labs › Vocabulary files).

use crate::settings::VocabularyEntry;

/// Escape one CSV field.
fn csv_field(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

/// Export vocabulary as `term,sounds_like` rows. Spellings are joined with `|`.
pub fn export_csv(entries: &[VocabularyEntry]) -> String {
    let mut out = String::from("term,sounds_like\n");
    for entry in entries {
        out.push_str(&csv_field(&entry.term));
        out.push(',');
        out.push_str(&csv_field(&entry.sounds_like.join("|")));
        out.push('\n');
    }
    out
}

/// Parse CSV rows. Accepts `term[,sounds_like]`; sounds_like fields split on
/// `|`, `;` or `,`-inside-quotes variants (commas only when quoted, handled by
/// the CSV parser; otherwise `|` or `;` separate spellings). A `term` header
/// row is skipped.
pub fn parse_csv(text: &str) -> Vec<VocabularyEntry> {
    let mut entries = Vec::new();
    for record in parse_records(text) {
        let Some(term) = record.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
            continue;
        };
        if term.eq_ignore_ascii_case("term") || term.eq_ignore_ascii_case("word") {
            continue;
        }
        let sounds: Vec<String> = record
            .get(1)
            .map(|s| {
                s.split(['|', ';'])
                    .map(str::trim)
                    .filter(|p| !p.is_empty() && !p.eq_ignore_ascii_case(term))
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        entries.push(VocabularyEntry {
            term: term.to_owned(),
            sounds_like: sounds,
        });
    }
    entries
}

fn parse_records(text: &str) -> Vec<Vec<String>> {
    let mut records = Vec::new();
    let mut record = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(c);
            }
        } else {
            match c {
                '"' if field.is_empty() => in_quotes = true,
                ',' => {
                    record.push(std::mem::take(&mut field));
                }
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                }
                '\n' => {
                    record.push(std::mem::take(&mut field));
                    if record.iter().any(|f| !f.trim().is_empty()) {
                        records.push(std::mem::take(&mut record));
                    } else {
                        record.clear();
                    }
                }
                other => field.push(other),
            }
        }
    }
    if !field.is_empty() || !record.is_empty() {
        record.push(field);
        if record.iter().any(|f| !f.trim().is_empty()) {
            records.push(record);
        }
    }
    records
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_round_trip_with_quotes_and_spellings() {
        let entries = vec![
            VocabularyEntry {
                term: "OpenCode".into(),
                sounds_like: vec!["open code".into(), "opencoat".into()],
            },
            VocabularyEntry {
                term: "Muse, Ember".into(),
                sounds_like: vec![],
            },
        ];
        let text = export_csv(&entries);
        let parsed = parse_csv(&text);
        assert_eq!(parsed, entries);
    }

    #[test]
    fn import_merges_plain_rows_and_semicolon_lists() {
        let parsed = parse_csv("Jarimatika\nOpenCode,\"open code;opencoat\"\n\n");
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[1].sounds_like, vec!["open code", "opencoat"]);
    }
}
