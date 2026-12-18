//! Pure helpers for editing the current user's `PATH` value.
//!
//! The registry layer reads the raw value (which may be `REG_EXPAND_SZ` with
//! `%VAR%` entries) and writes back exactly what these helpers return, so
//! unrelated entries and their spelling are preserved. Matching expands
//! environment variables best-effort and ignores case, quotes, slash direction
//! and a trailing separator, because Windows compares paths that way.

use std::path::Path;

/// Expands `%NAME%` using a caller supplied lookup (tests pass a fake one).
pub fn expand_vars(text: &str, lookup: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) => {
                let name = &after[..end];
                match lookup(name) {
                    Some(value) => out.push_str(&value),
                    None => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                return out;
            }
        }
    }
    out.push_str(rest);
    out
}

fn environment_lookup(name: &str) -> Option<String> {
    std::env::var_os(name).map(|value| value.to_string_lossy().into_owned())
}

fn expand_environment(text: &str) -> Option<String> {
    Some(expand_vars(text, &environment_lookup))
}

fn normalize_entry(entry: &str) -> String {
    entry
        .trim()
        .trim_matches('"')
        .trim_end_matches(['\\', '/'])
        .replace('/', "\\")
        .to_lowercase()
}

/// Whether one raw `PATH` entry refers to `dir`.
pub fn path_entry_matches(
    entry: &str,
    dir: &Path,
    expand: &dyn Fn(&str) -> Option<String>,
) -> bool {
    let target = normalize_entry(&dir.to_string_lossy());
    if target.is_empty() || entry.trim().is_empty() {
        return false;
    }
    if normalize_entry(entry) == target {
        return true;
    }
    expand(entry.trim())
        .map(|expanded| normalize_entry(&expanded) == target)
        .unwrap_or(false)
}

pub fn path_list_contains_with(
    value: &str,
    dir: &Path,
    expand: &dyn Fn(&str) -> Option<String>,
) -> bool {
    value
        .split(';')
        .any(|entry| path_entry_matches(entry, dir, expand))
}

pub fn path_list_contains(value: &str, dir: &Path) -> bool {
    path_list_contains_with(value, dir, &expand_environment)
}

/// Returns the new value, or `None` when `dir` is already listed.
pub fn append_path_entry_with(
    value: &str,
    dir: &Path,
    expand: &dyn Fn(&str) -> Option<String>,
) -> Option<String> {
    if path_list_contains_with(value, dir, expand) {
        return None;
    }
    let dir = dir.to_string_lossy();
    let has_entries = value.split(';').any(|entry| !entry.trim().is_empty());
    if !has_entries {
        return Some(dir.into_owned());
    }
    let existing = value.trim_end_matches([';', ' ']);
    Some(format!("{existing};{dir}"))
}

pub fn append_path_entry(value: &str, dir: &Path) -> Option<String> {
    append_path_entry_with(value, dir, &expand_environment)
}

/// Returns the new value, or `None` when `dir` was not listed.
pub fn remove_path_entry_with(
    value: &str,
    dir: &Path,
    expand: &dyn Fn(&str) -> Option<String>,
) -> Option<String> {
    let mut removed = false;
    let kept: Vec<&str> = value
        .split(';')
        .filter(|entry| {
            if !removed && path_entry_matches(entry, dir, expand) {
                removed = true;
                false
            } else {
                true
            }
        })
        .collect();
    if !removed {
        return None;
    }
    Some(kept.join(";").trim_matches(';').to_owned())
}

pub fn remove_path_entry(value: &str, dir: &Path) -> Option<String> {
    remove_path_entry_with(value, dir, &expand_environment)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_expansion(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn expands_known_variables_and_keeps_unknown_ones() {
        let lookup = |name: &str| match name {
            "LOCALAPPDATA" => Some(r"C:\Users\me\AppData\Local".to_owned()),
            _ => None,
        };
        assert_eq!(
            expand_vars(r"%LOCALAPPDATA%\Programs\Berlivo", &lookup),
            r"C:\Users\me\AppData\Local\Programs\Berlivo"
        );
        assert_eq!(expand_vars(r"%NOPE%\bin", &lookup), r"%NOPE%\bin");
        assert_eq!(expand_vars("plain", &lookup), "plain");
        assert_eq!(expand_vars("50% done", &lookup), "50% done");
    }

    #[test]
    fn appends_to_an_empty_path() {
        let dir = Path::new(r"C:\Users\me\AppData\Local\Programs\Berlivo");
        assert_eq!(
            append_path_entry("", dir).as_deref(),
            Some(dir.to_str().unwrap())
        );
        assert_eq!(
            append_path_entry("  ;; ", dir).as_deref(),
            Some(dir.to_str().unwrap())
        );
    }

    #[test]
    fn append_preserves_existing_entries() {
        let dir = Path::new(r"C:\Tools\Berlivo");
        let existing = r"C:\Windows;C:\Program Files\Git\cmd";
        assert_eq!(
            append_path_entry(existing, dir).as_deref(),
            Some(r"C:\Windows;C:\Program Files\Git\cmd;C:\Tools\Berlivo")
        );
        // A trailing separator is tidied instead of becoming an empty entry.
        assert_eq!(
            append_path_entry(&format!("{existing};"), dir).as_deref(),
            Some(r"C:\Windows;C:\Program Files\Git\cmd;C:\Tools\Berlivo")
        );
        assert_eq!(
            append_path_entry(r"C:\Windows; ", dir).as_deref(),
            Some(r"C:\Windows;C:\Tools\Berlivo")
        );
    }

    #[test]
    fn append_skips_duplicates_ignoring_case_quotes_and_separators() {
        let dir = Path::new(r"C:\Tools\Berlivo");
        for existing in [
            r"C:\Tools\Berlivo",
            r"c:\tools\berlivo\",
            r#""C:\Tools\Berlivo""#,
            r"C:\Other;C:/Tools/Berlivo/",
        ] {
            assert_eq!(
                append_path_entry(existing, dir),
                None,
                "existing: {existing}"
            );
        }
    }

    #[test]
    fn append_expands_variables_when_comparing() {
        let dir = Path::new(r"C:\Users\me\AppData\Local\Programs\Berlivo");
        let existing = r"%LOCALAPPDATA%\Programs\Berlivo";
        assert_eq!(
            append_path_entry_with(existing, dir, &no_expansion),
            Some(format!("{existing};{}", dir.display()))
        );
        let expand = |entry: &str| {
            Some(expand_vars(entry, &|name: &str| {
                (name == "LOCALAPPDATA").then(|| r"C:\Users\me\AppData\Local".to_owned())
            }))
        };
        assert_eq!(append_path_entry_with(existing, dir, &expand), None);
    }

    #[test]
    fn removes_only_the_matching_entry() {
        let dir = Path::new(r"C:\Tools\Berlivo");
        assert_eq!(
            remove_path_entry(r"C:\Windows;C:\Tools\Berlivo;C:\Git", dir).as_deref(),
            Some(r"C:\Windows;C:\Git")
        );
        assert_eq!(
            remove_path_entry(r"C:\Windows;c:\tools\BERLIVO\;C:\Git", dir).as_deref(),
            Some(r"C:\Windows;C:\Git")
        );
    }

    #[test]
    fn remove_returns_none_when_absent() {
        let dir = Path::new(r"C:\Tools\Berlivo");
        assert_eq!(remove_path_entry(r"C:\Windows;C:\Git", dir), None);
        assert_eq!(remove_path_entry("", dir), None);
    }

    #[test]
    fn path_entry_matching_ignores_empty_and_unrelated_entries() {
        let dir = Path::new(r"C:\Tools\Berlivo");
        assert!(!path_entry_matches("", dir, &no_expansion));
        assert!(!path_entry_matches(r"C:\Windows", dir, &no_expansion));
        assert!(path_entry_matches(r"C:\Tools\Berlivo", dir, &no_expansion));
    }
}
