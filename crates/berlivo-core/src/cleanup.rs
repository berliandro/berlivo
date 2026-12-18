//! Deterministic dictation cleanup.
//!
//! Several rules are behaviour-compatible ports of Hex's MIT-licensed Labs
//! transforms (filler words, spoken formatting, spoken symbols, signature,
//! clipboard phrase, dictation style); see THIRD_PARTY_NOTICES.md. Everything
//! here runs locally, without a model or network.

use regex::RegexBuilder;

use crate::settings::{DictationStyle, VocabularyEntry};

/// Primary language subtag lowercased; `None` for auto/empty/multi.
pub fn primary_language(language: &str) -> Option<String> {
    let language = language.trim();
    if language.is_empty()
        || language.eq_ignore_ascii_case("auto")
        || language.eq_ignore_ascii_case("multi")
    {
        return None;
    }
    let code = language
        .split(['-', '_', ','])
        .next()
        .unwrap_or(language)
        .to_ascii_lowercase();
    (!code.is_empty()).then_some(code)
}

/// Whether English-only rules apply.
pub fn is_english(language: &str) -> bool {
    primary_language(language).as_deref() == Some("en")
}

// ---------------------------------------------------------------------------
// Filler words (Hex Labs › Remove filler words)

const FILLERS: &[&str] = &["um", "umm", "uh", "uhh", "erm", "er", "ah"];

/// Remove English hesitation fillers, their commas/ellipses and close up
/// spaces, handing a sentence-initial capital to the next word.
pub fn strip_fillers(transcript: &str) -> String {
    let chars: Vec<char> = transcript.chars().collect();
    let mut out = String::with_capacity(transcript.len());
    let mut removed = false;
    let mut capitalize = false;
    let mut index = 0;
    while index < chars.len() {
        if let Some(end) = filler_at(&chars, index) {
            trim_end_ws(&mut out, &[]);
            if !removed {
                capitalize = chars[index].is_uppercase() && sentence_start(&out);
            }
            index = after_filler(&chars, end);
            removed = true;
            continue;
        }
        let c = chars[index];
        index += 1;
        if removed {
            if is_space(c) {
                continue;
            }
            if c == '\n' {
                removed = false;
                capitalize = false;
                out.push(c);
                continue;
            }
            if matches!(c, '.' | '!' | '?' | ',') && sentence_start(&out) {
                continue;
            }
            removed = false;
            let closing = matches!(
                c,
                '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '}' | '”' | '’' | '…'
            ) || (c == '"'
                && chars.get(index).is_none_or(|next| !next.is_alphanumeric()));
            if closing {
                trim_end_ws(&mut out, &[',']);
                capitalize = false;
            } else {
                if needs_space(&out) {
                    out.push(' ');
                }
                if std::mem::take(&mut capitalize) {
                    out.extend(c.to_uppercase());
                    continue;
                }
            }
        }
        out.push(c);
    }
    if removed {
        trim_end_ws(&mut out, &[',']);
    }
    out
}

fn joins_word(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '-' | '\'' | '’')
}

fn is_filler(word: &[char]) -> bool {
    FILLERS.iter().any(|filler| {
        word.len() == filler.len()
            && word
                .iter()
                .zip(filler.chars())
                .enumerate()
                .all(|(number, (&c, expected))| {
                    c == expected || (number == 0 && c == expected.to_ascii_uppercase())
                })
    })
}

fn filler_at(chars: &[char], start: usize) -> Option<usize> {
    if start > 0 && joins_word(chars[start - 1]) {
        return None;
    }
    let length = chars[start..]
        .iter()
        .take_while(|&&c| joins_word(c))
        .count();
    let end = start + length;
    (length > 0 && is_filler(&chars[start..end])).then_some(end)
}

fn after_filler(chars: &[char], end: usize) -> usize {
    let mut index = skip_spaces(chars, end);
    match chars.get(index) {
        Some(',' | '…') => index += 1,
        Some('.') if chars.get(index + 1) == Some(&'.') && chars.get(index + 2) == Some(&'.') => {
            index += 3
        }
        _ => {}
    }
    skip_spaces(chars, index)
}

fn is_space(c: char) -> bool {
    c.is_whitespace() && c != '\n'
}

fn skip_spaces(chars: &[char], mut index: usize) -> usize {
    while chars.get(index).is_some_and(|&c| is_space(c)) {
        index += 1;
    }
    index
}

fn trim_end_ws(out: &mut String, also: &[char]) {
    while let Some(last) = out.chars().next_back() {
        if is_space(last) || also.contains(&last) {
            out.pop();
        } else {
            break;
        }
    }
}

fn sentence_start(out: &str) -> bool {
    out.chars()
        .next_back()
        .is_none_or(|last| matches!(last, '.' | '!' | '?' | '\n'))
}

fn needs_space(out: &str) -> bool {
    let mut reversed = out.chars().rev();
    match reversed.next() {
        None | Some('\n' | '(' | '[' | '{' | '“' | '‘') => false,
        Some('"') => reversed
            .next()
            .is_some_and(|before| !before.is_whitespace()),
        Some(_) => true,
    }
}

// ---------------------------------------------------------------------------
// Spoken formatting and spoken symbols

#[derive(Clone, Copy)]
enum FormatCommand {
    Break(&'static str),
    OpenQuote,
    CloseQuote,
}

const FORMAT_COMMANDS: &[(&[&str], FormatCommand)] = &[
    (&["new", "paragraph"], FormatCommand::Break("\n\n")),
    (&["new", "line"], FormatCommand::Break("\n")),
    (&["line", "break"], FormatCommand::Break("\n")),
    (&["open", "quote"], FormatCommand::OpenQuote),
    (&["close", "quote"], FormatCommand::CloseQuote),
    (&["nuevo", "parrafo"], FormatCommand::Break("\n\n")),
    (&["nueva", "linea"], FormatCommand::Break("\n")),
    (&["salto", "de", "linea"], FormatCommand::Break("\n")),
    (&["abrir", "comillas"], FormatCommand::OpenQuote),
    (&["abre", "comillas"], FormatCommand::OpenQuote),
    (&["cerrar", "comillas"], FormatCommand::CloseQuote),
    (&["cierra", "comillas"], FormatCommand::CloseQuote),
];

const FORMAT_ITALIAN: &[(&[&str], FormatCommand)] = &[
    (&["nuovo", "paragrafo"], FormatCommand::Break("\n\n")),
    (&["nuova", "riga"], FormatCommand::Break("\n")),
    (&["nuova", "linea"], FormatCommand::Break("\n")),
    (&["vai", "a", "capo"], FormatCommand::Break("\n")),
    (&["a", "capo"], FormatCommand::Break("\n")),
    (&["apri", "virgolette"], FormatCommand::OpenQuote),
    (&["aperte", "virgolette"], FormatCommand::OpenQuote),
    (&["chiudi", "virgolette"], FormatCommand::CloseQuote),
    (&["chiuse", "virgolette"], FormatCommand::CloseQuote),
];

fn fold(c: char) -> char {
    let mut lower = c.to_lowercase();
    let lower = match (lower.next(), lower.next()) {
        (Some(single), None) => single,
        _ => c,
    };
    match lower {
        'á' | 'à' => 'a',
        'é' | 'è' => 'e',
        'í' | 'ì' => 'i',
        'ó' | 'ò' => 'o',
        'ú' | 'ù' | 'ü' => 'u',
        other => other,
    }
}

fn reads_language(language: &str, code: &str) -> bool {
    let language = language.trim();
    let primary = language.split(['-', '_']).next().unwrap_or_default();
    language.is_empty() || language == "auto" || primary.eq_ignore_ascii_case(code)
}

fn word_at(chars: &[char], start: usize, word: &str) -> Option<usize> {
    let mut position = start;
    for expected in word.chars() {
        match chars.get(position) {
            Some(&c) if fold(c) == expected => position += 1,
            _ => return None,
        }
    }
    chars
        .get(position)
        .is_none_or(|next| !next.is_alphanumeric())
        .then_some(position)
}

/// Turn "new line", "new paragraph", "open/close quote" and paired
/// "quote … unquote" into punctuation (English, Spanish, Italian).
pub fn apply_spoken_formatting(transcript: &str, language: &str) -> String {
    let italian = reads_language(language, "it");
    let chars: Vec<char> = transcript.chars().collect();
    let mut out = String::with_capacity(transcript.len());
    let mut index = 0;
    let mut pending_unquote: Option<(usize, usize)> = None;
    while index < chars.len() {
        let word_start = index == 0
            || !(chars[index - 1].is_alphanumeric()
                || matches!(chars[index - 1], '-' | '\'' | '’'));
        if let Some((start, end)) = pending_unquote {
            if start == index {
                pending_unquote = None;
                let end = if chars.get(end).is_some_and(|c| {
                    matches!(c, '.' | '?' | '!') && out.trim_end().ends_with(['.', '?', '!'])
                }) {
                    end + 1
                } else {
                    end
                };
                index = emit_format(&mut out, FormatCommand::CloseQuote, &chars, end);
                continue;
            }
        }
        if word_start {
            if let Some((command, end)) = format_command_at(&chars, index, italian) {
                index = emit_format(&mut out, command, &chars, end);
                continue;
            }
            if pending_unquote.is_none() {
                if let Some(end) = word_at(&chars, index, "quote") {
                    if let Some(close) = unquote_after(&chars, end) {
                        pending_unquote = Some(close);
                        index = emit_format(&mut out, FormatCommand::OpenQuote, &chars, end);
                        continue;
                    }
                }
            }
        }
        out.push(chars[index]);
        index += 1;
    }
    out
}

fn format_command_at(
    chars: &[char],
    start: usize,
    italian: bool,
) -> Option<(FormatCommand, usize)> {
    let italian_list = if italian { FORMAT_ITALIAN } else { &[] };
    FORMAT_COMMANDS
        .iter()
        .chain(italian_list)
        .find_map(|(words, command)| {
            let mut position = start;
            for (number, word) in words.iter().enumerate() {
                if number > 0 {
                    let spaces = chars[position..]
                        .iter()
                        .take_while(|c| c.is_whitespace())
                        .count();
                    if spaces == 0 {
                        return None;
                    }
                    position += spaces;
                }
                for expected in word.chars() {
                    match chars.get(position) {
                        Some(&c) if fold(c) == expected => position += 1,
                        _ => return None,
                    }
                }
            }
            let word_end = chars
                .get(position)
                .is_none_or(|next| !next.is_alphanumeric());
            let head_of = words.ends_with(&["a", "capo"]) && {
                let head_start = skip_inline_space(chars, position);
                let word: String = chars[head_start..]
                    .iter()
                    .take_while(|c| c.is_alphanumeric())
                    .map(|&c| fold(c))
                    .collect();
                [
                    "di", "del", "della", "dello", "dell", "dei", "degli", "delle", "d",
                ]
                .contains(&word.as_str())
            };
            (word_end && !head_of).then_some((*command, position))
        })
}

fn unquote_after(chars: &[char], from: usize) -> Option<(usize, usize)> {
    let mut words = 0;
    let mut index = from;
    while index < chars.len() {
        if matches!(chars[index], '\n' | '\r') {
            return None;
        }
        if matches!(chars[index], '.' | '?' | '!') {
            let close = skip_inline_space(chars, index + 1);
            return (words > 0)
                .then(|| close_at(chars, close).map(|end| (close, end)))
                .flatten();
        }
        if !chars[index].is_alphanumeric() {
            index += 1;
            continue;
        }
        if word_at(chars, index, "end").is_some()
            && chars[from..index]
                .iter()
                .collect::<String>()
                .split_whitespace()
                .next_back()
                .is_some_and(|word| word.eq_ignore_ascii_case("the"))
        {
            return None;
        }
        if let Some(end) = close_at(chars, index) {
            return (1..=12).contains(&words).then_some((index, end));
        }
        if word_at(chars, index, "quote").is_some() || words == 12 {
            return None;
        }
        words += 1;
        while index < chars.len()
            && (chars[index].is_alphanumeric() || matches!(chars[index], '\'' | '’' | '-'))
        {
            index += 1;
        }
    }
    None
}

fn close_at(chars: &[char], index: usize) -> Option<usize> {
    word_at(chars, index, "unquote").or_else(|| {
        let end = word_at(chars, index, "end")?;
        let quote = skip_inline_space(chars, end);
        (quote > end)
            .then(|| word_at(chars, quote, "quote"))
            .flatten()
    })
}

fn skip_inline_space(chars: &[char], mut index: usize) -> usize {
    while chars.get(index).is_some_and(|&c| is_space(c)) {
        index += 1;
    }
    index
}

fn format_trim_end(out: &mut String, also: &[char]) {
    while let Some(last) = out.chars().next_back() {
        if is_space(last) || also.contains(&last) {
            out.pop();
        } else {
            break;
        }
    }
}

fn skip_format_punct(chars: &[char], mut index: usize, also: &[char]) -> usize {
    while chars
        .get(index)
        .is_some_and(|&c| is_space(c) || also.contains(&c))
    {
        index += 1;
    }
    index
}

fn emit_format(out: &mut String, command: FormatCommand, chars: &[char], end: usize) -> usize {
    match command {
        FormatCommand::Break(breaks) => {
            format_trim_end(out, &[',', ';']);
            out.push_str(breaks);
            skip_format_punct(chars, end, &[',', '.', ';', ':'])
        }
        FormatCommand::OpenQuote => {
            format_trim_end(out, &[]);
            if out
                .chars()
                .next_back()
                .is_some_and(|last| !matches!(last, '\n' | '(' | '[' | '"'))
            {
                out.push(' ');
            }
            out.push('"');
            skip_format_punct(chars, end, &[',', '.', ':'])
        }
        FormatCommand::CloseQuote => {
            format_trim_end(out, &[',']);
            out.push('"');
            let next = skip_format_punct(chars, end, &[]);
            if chars.get(next).is_some_and(|c| c.is_alphanumeric()) {
                out.push(' ');
            }
            next
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Join {
    Next,
    Both,
    Previous,
}

const SYMBOLS: &[(&[&str], char, Join)] = &[
    (&["hashtag"], '#', Join::Next),
    (&["hash", "sign"], '#', Join::Next),
    (&["at", "sign"], '@', Join::Next),
    (&["underscore"], '_', Join::Both),
    (&["hyphen"], '-', Join::Both),
    (&["slash"], '/', Join::Both),
    (&["comma"], ',', Join::Previous),
    (&["semicolon"], ';', Join::Previous),
    (&["colon"], ':', Join::Previous),
    (&["arroba"], '@', Join::Next),
];

const SYMBOLS_SPANISH: &[(&[&str], char, Join)] = &[
    (&["guion", "bajo"], '_', Join::Both),
    (&["guion"], '-', Join::Both),
    (&["punto", "y", "coma"], ';', Join::Previous),
    (&["coma"], ',', Join::Previous),
    (&["dos", "puntos"], ':', Join::Previous),
];

const SYMBOLS_ITALIAN: &[(&[&str], char, Join)] = &[
    (&["trattino", "basso"], '_', Join::Both),
    (&["punto", "e", "virgola"], ';', Join::Previous),
    (&["virgola"], ',', Join::Previous),
    (&["due", "punti"], ':', Join::Previous),
    (&["chiocciola"], '@', Join::Next),
    (&["cancelletto"], '#', Join::Next),
];

/// Turn whole spoken symbol words into punctuation joined to neighbors.
pub fn apply_spoken_symbols(transcript: &str, language: &str) -> String {
    let spanish = reads_language(language, "es");
    let italian = reads_language(language, "it");
    let chars: Vec<char> = transcript.chars().collect();
    let mut out = String::with_capacity(transcript.len());
    let mut floor = 0;
    let mut index = 0;
    while index < chars.len() {
        let word_start = index == 0 || !chars[index - 1].is_alphanumeric();
        if word_start {
            if let Some((symbol, join, end)) = symbol_at(&chars, index, spanish, italian) {
                index = emit_symbol(&mut out, &mut floor, symbol, join, &chars, end);
                continue;
            }
        }
        out.push(chars[index]);
        index += 1;
    }
    out
}

fn symbol_at(
    chars: &[char],
    start: usize,
    spanish: bool,
    italian: bool,
) -> Option<(char, Join, usize)> {
    let spanish_list = if spanish { SYMBOLS_SPANISH } else { &[] };
    let italian_list = if italian { SYMBOLS_ITALIAN } else { &[] };
    SYMBOLS
        .iter()
        .chain(spanish_list)
        .chain(italian_list)
        .find_map(|(words, symbol, join)| {
            let mut position = start;
            for (number, word) in words.iter().enumerate() {
                if number > 0 {
                    let spaces = chars[position..]
                        .iter()
                        .take_while(|c| c.is_whitespace())
                        .count();
                    if spaces == 0 {
                        return None;
                    }
                    position += spaces;
                }
                for expected in word.chars() {
                    match chars.get(position) {
                        Some(&c) if fold(c) == expected => position += 1,
                        _ => return None,
                    }
                }
            }
            let word_end = chars
                .get(position)
                .is_none_or(|next| !next.is_alphanumeric());
            word_end.then_some((*symbol, *join, position))
        })
}

fn symbol_trim_end(out: &mut String, floor: usize) {
    while out.len() > floor {
        let Some(last) = out.chars().next_back() else {
            break;
        };
        if is_space(last) || last == ',' {
            out.pop();
        } else {
            break;
        }
    }
}

fn skip_symbols(chars: &[char], mut index: usize) -> usize {
    while chars
        .get(index)
        .is_some_and(|&c| is_space(c) || matches!(c, ',' | '.'))
    {
        index += 1;
    }
    index
}

fn emit_symbol(
    out: &mut String,
    floor: &mut usize,
    symbol: char,
    join: Join,
    chars: &[char],
    end: usize,
) -> usize {
    if join != Join::Next {
        symbol_trim_end(out, *floor);
    }
    out.push(symbol);
    *floor = out.len();
    let next = skip_symbols(chars, end);
    if join == Join::Previous
        && chars.get(next).is_some_and(|&c| {
            !matches!(
                c,
                '\n' | ',' | '.' | ';' | ':' | '!' | '?' | ')' | ']' | '"'
            )
        })
    {
        out.push(' ');
    }
    next
}

// ---------------------------------------------------------------------------
// Tech words (Hex Labs › Tech terms, simplified compatible subset)

struct TechTerm {
    written: &'static str,
    recase: bool,
    plural: bool,
    letters: &'static str,
}

const TECH_TERMS: &[TechTerm] = &[
    TechTerm {
        written: "API",
        recase: true,
        plural: true,
        letters: "api",
    },
    TechTerm {
        written: "AWS",
        recase: true,
        plural: false,
        letters: "aws",
    },
    TechTerm {
        written: "CI",
        recase: true,
        plural: false,
        letters: "ci",
    },
    TechTerm {
        written: "CI/CD",
        recase: true,
        plural: false,
        letters: "cicd",
    },
    TechTerm {
        written: "CLI",
        recase: true,
        plural: true,
        letters: "cli",
    },
    TechTerm {
        written: "CPU",
        recase: true,
        plural: true,
        letters: "cpu",
    },
    TechTerm {
        written: "CSS",
        recase: true,
        plural: false,
        letters: "css",
    },
    TechTerm {
        written: "DNS",
        recase: true,
        plural: false,
        letters: "dns",
    },
    TechTerm {
        written: "GIF",
        recase: true,
        plural: true,
        letters: "gif",
    },
    TechTerm {
        written: "GPU",
        recase: true,
        plural: true,
        letters: "gpu",
    },
    TechTerm {
        written: "GitHub",
        recase: true,
        plural: false,
        letters: "github",
    },
    TechTerm {
        written: "GitLab",
        recase: true,
        plural: false,
        letters: "gitlab",
    },
    TechTerm {
        written: "HTML",
        recase: true,
        plural: false,
        letters: "html",
    },
    TechTerm {
        written: "HTTP",
        recase: true,
        plural: false,
        letters: "http",
    },
    TechTerm {
        written: "HTTPS",
        recase: true,
        plural: false,
        letters: "https",
    },
    TechTerm {
        written: "IDE",
        recase: true,
        plural: false,
        letters: "ide",
    },
    TechTerm {
        written: "IP",
        recase: true,
        plural: true,
        letters: "ip",
    },
    TechTerm {
        written: "JSON",
        recase: true,
        plural: false,
        letters: "json",
    },
    TechTerm {
        written: "JWT",
        recase: true,
        plural: true,
        letters: "jwt",
    },
    TechTerm {
        written: "JavaScript",
        recase: true,
        plural: false,
        letters: "javascript",
    },
    TechTerm {
        written: "LLM",
        recase: true,
        plural: true,
        letters: "llm",
    },
    TechTerm {
        written: "MCP",
        recase: true,
        plural: false,
        letters: "mcp",
    },
    TechTerm {
        written: "PDF",
        recase: true,
        plural: true,
        letters: "pdf",
    },
    TechTerm {
        written: "PR",
        recase: true,
        plural: true,
        letters: "pr",
    },
    TechTerm {
        written: "QA",
        recase: true,
        plural: false,
        letters: "qa",
    },
    TechTerm {
        written: "SDK",
        recase: true,
        plural: true,
        letters: "sdk",
    },
    TechTerm {
        written: "SQL",
        recase: true,
        plural: false,
        letters: "sql",
    },
    TechTerm {
        written: "SSH",
        recase: true,
        plural: false,
        letters: "ssh",
    },
    TechTerm {
        written: "SSL",
        recase: true,
        plural: false,
        letters: "ssl",
    },
    TechTerm {
        written: "TCP",
        recase: true,
        plural: false,
        letters: "tcp",
    },
    TechTerm {
        written: "TLS",
        recase: true,
        plural: false,
        letters: "tls",
    },
    TechTerm {
        written: "TOML",
        recase: true,
        plural: false,
        letters: "toml",
    },
    TechTerm {
        written: "TUI",
        recase: true,
        plural: true,
        letters: "tui",
    },
    TechTerm {
        written: "TypeScript",
        recase: true,
        plural: false,
        letters: "typescript",
    },
    TechTerm {
        written: "UDP",
        recase: true,
        plural: false,
        letters: "udp",
    },
    TechTerm {
        written: "UI",
        recase: true,
        plural: true,
        letters: "ui",
    },
    TechTerm {
        written: "URL",
        recase: true,
        plural: true,
        letters: "url",
    },
    TechTerm {
        written: "UUID",
        recase: true,
        plural: true,
        letters: "uuid",
    },
    TechTerm {
        written: "UX",
        recase: true,
        plural: false,
        letters: "ux",
    },
    TechTerm {
        written: "VPN",
        recase: true,
        plural: true,
        letters: "vpn",
    },
    TechTerm {
        written: "YAML",
        recase: true,
        plural: false,
        letters: "yaml",
    },
    TechTerm {
        written: "iOS",
        recase: true,
        plural: false,
        letters: "ios",
    },
    TechTerm {
        written: "macOS",
        recase: true,
        plural: false,
        letters: "macos",
    },
    TechTerm {
        written: "npm",
        recase: true,
        plural: false,
        letters: "npm",
    },
];

const TECH_PAIRS: &[(&str, &str, &str)] = &[
    ("ci", "cd", "CI/CD"),
    ("git", "hub", "GitHub"),
    ("mac", "os", "macOS"),
];

/// Recase common tech terms and join spelled-out letters ("a p i" -> "API",
/// "p r s" -> "PRs") in English dictations. Code spans and URLs are skipped.
pub fn apply_tech_words(text: &str, saved_terms: &[String]) -> String {
    if text.trim().is_empty() {
        return text.to_owned();
    }
    let recased = tech_recase(text, saved_terms);
    tech_join_letters(&recased, saved_terms)
}

fn tech_recase(text: &str, saved_terms: &[String]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    let chars: Vec<char> = text.chars().collect();
    let mut in_code = false;
    while index < chars.len() {
        let c = chars[index];
        if c == '`' {
            in_code = !in_code;
            out.push(c);
            index += 1;
            continue;
        }
        let slash_starts_word = c == '/'
            && chars
                .get(index + 1)
                .is_some_and(|next| next.is_alphabetic())
            && index == 0;
        if in_code || !(c.is_alphabetic() || slash_starts_word) {
            out.push(c);
            index += 1;
            continue;
        }
        // A token of letters (optionally a slash-separated pair) plus optional 's.
        let start = index;
        let mut end = index;
        while end < chars.len()
            && (chars[end].is_alphabetic()
                || (chars[end] == '/' && end + 1 < chars.len() && chars[end + 1].is_alphabetic()))
        {
            end += 1;
        }
        if end == start {
            out.push(c);
            index += 1;
            continue;
        }
        let token: String = chars[start..end].iter().collect();
        let boundary_before = start == 0
            || !(chars[start - 1].is_alphanumeric()
                || chars[start - 1] == '_'
                || chars[start - 1] == '/');
        let boundary_after = end == chars.len()
            || !(chars[end].is_alphanumeric() || chars[end] == '_' || chars[end] == '/');
        if boundary_before && boundary_after {
            let lower = token.to_ascii_lowercase();
            let replacement = saved_terms
                .iter()
                .find(|t| t.eq_ignore_ascii_case(&token))
                .cloned()
                .or_else(|| {
                    TECH_TERMS.iter().find_map(|term| {
                        if !term.recase {
                            return None;
                        }
                        if lower == term.letters {
                            return Some(term.written.to_owned());
                        }
                        if term.plural && lower == format!("{}s", term.letters) {
                            return Some(format!("{}s", term.written));
                        }
                        None
                    })
                });
            if let Some(replacement) = replacement {
                out.push_str(&replacement);
                index = end;
                continue;
            }
        }
        out.extend(chars[start..end].iter());
        index = end;
    }
    // Pairs like "CI CD" -> "CI/CD".
    let mut result = out;
    for (a, b, written) in TECH_PAIRS {
        result = replace_whole_phrase(&result, &format!("{a} {b}"), written);
    }
    result
}

fn tech_join_letters(text: &str, saved_terms: &[String]) -> String {
    let tokens: Vec<&str> = text.split_inclusive(char::is_whitespace).collect();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while index < tokens.len() {
        // Find run length of single-letter spoken tokens ("a", "p", "i", "p.r.s.").
        let mut run = 0;
        let mut letters = String::new();
        while index + run < tokens.len() && run < 5 {
            let raw = tokens[index + run];
            let trimmed = raw.trim();
            let word: String = trimmed
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '.')
                .collect();
            let core = word.trim_matches('.');
            let letters_only: String = core.chars().filter(|c| c.is_ascii_alphabetic()).collect();
            let is_single = !letters_only.is_empty()
                && letters_only.len() == 1
                && core.chars().all(|c| c.is_ascii_alphabetic() || c == '.');
            if is_single {
                letters.push(
                    letters_only
                        .to_ascii_lowercase()
                        .chars()
                        .next()
                        .unwrap_or(' '),
                );
                run += 1;
            } else {
                break;
            }
        }
        if run == 0 {
            out.push_str(tokens[index]);
            index += 1;
            continue;
        }
        let mut matched: Option<(usize, String)> = None;
        for len in (2..=run).rev() {
            let candidate = &letters[..len];
            // A run made only of the words "a" and "I" never joins.
            if candidate.chars().all(|c| c == 'a' || c == 'i') {
                continue;
            }
            let spelling = saved_terms
                .iter()
                .find(|t| {
                    let clean: String = t
                        .chars()
                        .filter(|c| c.is_ascii_alphanumeric())
                        .collect::<String>()
                        .to_ascii_lowercase();
                    clean == candidate
                })
                .cloned()
                .or_else(|| {
                    TECH_TERMS.iter().find_map(|t| {
                        if t.letters == candidate {
                            return Some(t.written.to_owned());
                        }
                        if t.plural
                            && candidate.len() == t.letters.len() + 1
                            && candidate.ends_with('s')
                            && &candidate[..t.letters.len()] == t.letters
                        {
                            return Some(format!("{}s", t.written));
                        }
                        None
                    })
                });
            if let Some(written) = spelling {
                matched = Some((len, written));
                break;
            }
        }
        if let Some((len, written)) = matched {
            // Check trailing punctuation and plural "s" attached to the last token.
            let last = tokens[index + len - 1];
            // Keep punctuation and the trailing whitespace from the last token.
            let trailing: String = last
                .chars()
                .skip_while(|c| c.is_ascii_alphabetic() || *c == '.')
                .collect();
            out.push_str(&written);
            out.push_str(&trailing);
            index += len;
            let _ = saved_terms;
        } else {
            out.push_str(tokens[index]);
            index += 1;
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Italian cleanup, style, signature, clipboard phrase

/// Remove Italian fillers and fix common accent/apostrophe slips.
pub fn italian_cleanup(text: &str) -> String {
    let mut out = text.to_owned();
    for filler in [" ehm", " ehmm", " mmm", " mh", " boh"] {
        let re = RegexBuilder::new(&format!(r"(?i)\b{}\b[,.]?", regex::escape(filler.trim())))
            .build()
            .ok();
        if let Some(re) = re {
            out = re.replace_all(&out, "").into_owned();
        }
    }
    for (wrong, right) in [
        ("perchè", "perché"),
        ("Perchè", "Perché"),
        ("pò", "po'"),
        ("qual'è", "qual è"),
        ("Qual'è", "Qual è"),
        ("un pò", "un po'"),
        ("ne pò", "ne può"),
    ] {
        out = out.replace(wrong, right);
    }
    collapse_horizontal_spaces(out.trim())
}

fn collapse_horizontal_spaces(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last_space = false;
    for c in text.chars() {
        if c == ' ' || c == '\t' {
            if !last_space {
                out.push(' ');
            }
            last_space = true;
        } else {
            out.push(c);
            last_space = c == '\n';
        }
    }
    out.trim().to_owned()
}

fn fix_spacing_before_punctuation(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == ' '
            && chars
                .peek()
                .is_some_and(|n| matches!(n, '.' | ',' | ';' | ':' | '!' | '?'))
        {
            continue;
        }
        out.push(c);
    }
    out
}

fn capitalize_sentence_starts(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut start = true;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if start && c.is_alphabetic() {
            out.extend(c.to_uppercase());
            start = false;
            continue;
        }
        out.push(c);
        match c {
            '\n' => start = true,
            '.' | '!' | '?' => {
                // A dot inside a word or email ("example.com") does not start a
                // new sentence; punctuation followed by whitespace or end does.
                let next = chars.peek().copied();
                if next.is_none_or(|n| n.is_whitespace() || matches!(n, '"' | '\'' | '(')) {
                    start = true;
                }
            }
            c if c.is_whitespace() || matches!(c, '"' | '\'' | '(' | ')' | '[' | '\u{201c}') => {}
            _ => start = false,
        }
    }
    out
}

/// Local "Clean up what I say" for already-punctuated cloud transcripts:
/// whitespace, punctuation spacing, spoken emails/URLs, and light English
/// capitalization. It never removes words except adjacent accidental repeats.
pub fn clean_up_english(text: &str, english: bool) -> String {
    let mut out = collapse_horizontal_spaces(text.trim());
    if out.is_empty() {
        return out;
    }
    out = fix_spacing_before_punctuation(&out);
    if english {
        out = spoken_links_and_emails(&out);
        out = collapse_duplicate_words(&out);
        out = recase_pronoun_i(&out);
        out = capitalize_sentence_starts(&out);
    }
    out.trim().to_owned()
}

/// "name at domain dot com" -> "name@domain.com", "www dot example dot com".
fn spoken_links_and_emails(text: &str) -> String {
    let Ok(email) = RegexBuilder::new(
        r"(?i)\b([a-z0-9][a-z0-9._-]*)\s+at\s+([a-z0-9][a-z0-9-]*)\s+dot\s+([a-z]{2,}(?:\s+dot\s+[a-z]{2,})*)\b",
    )
    .build()
    else {
        return text.to_owned();
    };
    let replaced = email
        .replace_all(text, |caps: &regex::Captures| {
            let domain = caps[3].replace(" dot ", ".");
            format!("{}@{}.{}", &caps[1], &caps[2], domain.replace(' ', ""))
        })
        .into_owned();
    let Ok(web) =
        RegexBuilder::new(r"(?i)\bwww\s+dot\s+([a-z0-9-]+(?:\s+dot\s+[a-z0-9-]+)+)\b").build()
    else {
        return replaced;
    };
    web.replace_all(&replaced, |caps: &regex::Captures| {
        format!("www.{}", caps[1].replace(" dot ", "."))
    })
    .into_owned()
}

fn collapse_duplicate_words(text: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for token in text.split(' ') {
        if let Some(last) = out.last() {
            let clean = |s: &str| {
                s.trim_matches(|c: char| !c.is_alphanumeric())
                    .to_ascii_lowercase()
            };
            if !clean(token).is_empty() && clean(last) == clean(token) && clean(token).len() > 1 {
                continue;
            }
        }
        out.push(token);
    }
    out.join(" ")
}

fn recase_pronoun_i(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == 'i'
            && (i == 0 || !(chars[i - 1].is_alphanumeric() || matches!(chars[i - 1], '\'' | '’')))
            && chars
                .get(i + 1)
                .is_none_or(|c| !(c.is_alphanumeric() || matches!(c, '\'' | '’')))
        {
            out.push('I');
        } else {
            out.push(chars[i]);
        }
        i += 1;
    }
    out
}

/// Hex Labs › Dictation style (Polished, Casual, Notes, Verbatim).
pub fn format_style(raw: &str, style: DictationStyle, language: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let english = is_english(language);
    match style {
        DictationStyle::Verbatim => collapse_horizontal_spaces(trimmed),
        DictationStyle::Polished => {
            let mut text = fix_spacing_before_punctuation(&collapse_horizontal_spaces(trimmed));
            if english {
                text = expand_contractions(&text);
                text = recase_pronoun_i(&text);
            }
            text = capitalize_sentence_starts(&text);
            text.split('\n')
                .map(|line| {
                    let line = line.trim_end();
                    if line.is_empty() || line.ends_with(['.', '!', '?', ':', '。']) {
                        line.to_owned()
                    } else {
                        format!("{line}.")
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
        }
        DictationStyle::Casual => {
            let mut text = fix_spacing_before_punctuation(&collapse_horizontal_spaces(trimmed));
            if english {
                // Drop comma after sentence-opening interjections.
                let interjections = [
                    "yeah", "yes", "yep", "yup", "no", "nope", "nah", "ok", "okay", "oh", "hey",
                    "hi", "hello", "so", "well", "sure", "alright", "cool", "thanks",
                ];
                let words: Vec<String> = text
                    .split(' ')
                    .map(|w| {
                        let lower = w.trim_end_matches(',').to_ascii_lowercase();
                        if w.ends_with(',') && interjections.contains(&lower.as_str()) {
                            w.trim_end_matches(',').to_owned()
                        } else {
                            w.to_owned()
                        }
                    })
                    .collect();
                text = words.join(" ");
            }
            // Lowercase sentence starts except I/questions.
            let mut out = String::with_capacity(text.len());
            let mut start = true;
            for c in text.chars() {
                if start && c.is_alphabetic() {
                    out.extend(c.to_lowercase());
                    start = false;
                } else {
                    out.push(c);
                    if matches!(c, '.' | '!' | '?' | '\n') {
                        start = true;
                    }
                }
            }
            let periods = out.matches('.').count();
            if !out.contains('\n') && periods <= 3 {
                if let Some(stripped) = out.strip_suffix('.') {
                    out = stripped.to_owned();
                }
            }
            out.trim().to_owned()
        }
        DictationStyle::Notes => {
            let mut text = fix_spacing_before_punctuation(&collapse_horizontal_spaces(trimmed));
            text = capitalize_sentence_starts(&text);
            // One item per sentence for short notes.
            let mut items: Vec<String> = Vec::new();
            for line in text.split('\n') {
                for sentence in line.split_inclusive(['.', '!', '?']) {
                    let sentence = sentence.trim().trim_end_matches('.');
                    if !sentence.is_empty() {
                        items.push(format!("- {}", sentence.trim()));
                    }
                }
            }
            items.join("\n")
        }
    }
}

fn expand_contractions(text: &str) -> String {
    const PAIRS: &[(&str, &str)] = &[
        ("gonna", "going to"),
        ("wanna", "want to"),
        ("gotta", "got to"),
        ("kinda", "kind of"),
        ("lemme", "let me"),
    ];
    let mut out = Vec::new();
    for token in text.split(' ') {
        let lower = token.to_ascii_lowercase();
        if let Some((_, expansion)) = PAIRS.iter().find(|(word, _)| *word == lower) {
            out.push((*expansion).to_owned());
        } else if let Some((_, expansion)) = PAIRS.iter().find(|(word, _)| {
            let mut chars = word.chars();
            let first = chars
                .next()
                .map(|c| c.to_ascii_uppercase())
                .unwrap_or_default();
            format!("{first}{}", chars.as_str()) == token
        }) {
            let mut chars = expansion.chars();
            let first = chars
                .next()
                .map(|c| c.to_ascii_uppercase())
                .unwrap_or_default();
            out.push(format!("{first}{}", chars.as_str()));
        } else {
            out.push(token.to_owned());
        }
    }
    out.join(" ")
}

/// Append a one-line signature unless already present (Hex Labs › Signature).
pub fn append_signature(
    text: &str,
    signature: &str,
    enabled: bool,
    same_line: bool,
) -> Option<String> {
    if !enabled || text.trim().is_empty() {
        return None;
    }
    let signature = signature.trim();
    if signature.is_empty() || already_signed(text.trim(), signature, same_line) {
        return None;
    }
    Some(if same_line {
        format!("{text} {signature}")
    } else {
        format!("{text}\n{signature}")
    })
}

fn already_signed(text: &str, signature: &str, same_line: bool) -> bool {
    if text == signature {
        return true;
    }
    let Some(before) = text.strip_suffix(signature) else {
        return false;
    };
    if same_line {
        before.ends_with([' ', '\t'])
            || before.trim_end_matches([' ', '\t']).ends_with(['\n', '\r'])
    } else {
        before.trim_end_matches([' ', '\t']).ends_with(['\n', '\r'])
    }
}

/// Replace whole-word occurrences of `phrase` with the clipboard in quotes
/// (Hex Labs › Clipboard phrase).
pub fn replace_clipboard_phrase(
    text: &str,
    phrase: &str,
    clipboard: impl FnOnce() -> Option<String>,
) -> Option<String> {
    let phrase_words = word_keys(phrase);
    if phrase_words.is_empty() {
        return None;
    }
    let spans = word_spans(text);
    let keys: Vec<String> = spans
        .iter()
        .zip(word_tokens(text))
        .map(|(_, token)| token)
        .collect();
    let mut positions = Vec::new();
    let mut start = 0;
    while start + phrase_words.len() <= spans.len() {
        if spans[start..start + phrase_words.len()]
            .iter()
            .zip(&phrase_words)
            .all(|(span, key)| &span.key == key)
        {
            positions.push((
                spans[start].start,
                spans[start + phrase_words.len() - 1].end,
            ));
            start += phrase_words.len();
        } else {
            start += 1;
        }
    }
    let _ = keys;
    if positions.is_empty() {
        return None;
    }
    let copied = clipboard()?;
    let copied = copied.trim();
    if copied.is_empty() {
        return None;
    }
    let quoted = format!("\"{copied}\"");
    let mut replaced = String::with_capacity(text.len() + positions.len() * quoted.len());
    let mut rest = 0;
    for (start, end) in positions {
        replaced.push_str(&text[rest..start]);
        replaced.push_str(&quoted);
        rest = end;
    }
    replaced.push_str(&text[rest..]);
    Some(replaced)
}

fn word_tokens(text: &str) -> Vec<String> {
    word_spans(text).into_iter().map(|s| s.key).collect()
}

fn word_keys(phrase: &str) -> Vec<String> {
    word_spans(phrase).into_iter().map(|s| s.key).collect()
}

struct WordSpan {
    start: usize,
    end: usize,
    key: String,
}

fn word_spans(text: &str) -> Vec<WordSpan> {
    let mut spans = Vec::new();
    let mut start: Option<usize> = None;
    for (index, c) in text.char_indices() {
        if c.is_alphanumeric() {
            if start.is_none() {
                start = Some(index);
            }
        } else if let Some(s) = start.take() {
            spans.push(WordSpan {
                start: s,
                end: index,
                key: text[s..index].to_lowercase(),
            });
        }
    }
    if let Some(s) = start {
        spans.push(WordSpan {
            start: s,
            end: text.len(),
            key: text[s..].to_lowercase(),
        });
    }
    spans
}

// ---------------------------------------------------------------------------
// Whole-phrase replacement helpers used by Vocabulary and modes

/// Replace whole-phrase, case-insensitive matches of `from` with `to`.
/// Longer phrases win; replacements never overlap. `from` may be empty (no-op).
pub fn replace_whole_phrase(text: &str, from: &str, to: &str) -> String {
    replace_all_pairs(text, &[(from.to_owned(), to.to_owned())])
}

/// Apply several phrase replacements at once with longest-match priority.
pub fn replace_all_pairs(text: &str, pairs: &[(String, String)]) -> String {
    #[derive(Clone)]
    struct Rule {
        from: String,
        to: String,
        index: usize,
    }
    let rules: Vec<Rule> = pairs
        .iter()
        .enumerate()
        .filter_map(|(index, (from, to))| {
            let from = from.trim();
            if from.is_empty() {
                None
            } else {
                Some(Rule {
                    from: from.to_owned(),
                    to: to.clone(),
                    index,
                })
            }
        })
        .collect();
    if rules.is_empty() {
        return text.to_owned();
    }
    // Candidate spans: (start, end, rule_index)
    let mut candidates: Vec<(usize, usize, usize)> = Vec::new();
    for (ri, rule) in rules.iter().enumerate() {
        let Ok(re) = RegexBuilder::new(&regex::escape(&rule.from))
            .case_insensitive(true)
            .unicode(true)
            .build()
        else {
            continue;
        };
        for m in re.find_iter(text) {
            let before_ok = text[..m.start()]
                .chars()
                .next_back()
                .is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
            let after_ok = text[m.end()..]
                .chars()
                .next()
                .is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
            if before_ok && after_ok {
                candidates.push((m.start(), m.end(), ri));
            }
        }
    }
    if candidates.is_empty() {
        return text.to_owned();
    }
    candidates.sort_by(|a, b| {
        (b.1 - b.0)
            .cmp(&(a.1 - a.0))
            .then_with(|| a.0.cmp(&b.0))
            .then_with(|| rules[a.2].index.cmp(&rules[b.2].index))
    });
    let mut selected: Vec<(usize, usize, usize)> = Vec::new();
    for cand in candidates {
        if selected.iter().any(|s| cand.0 < s.1 && s.0 < cand.1) {
            continue;
        }
        selected.push(cand);
    }
    selected.sort_by_key(|c| c.0);
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    for (start, end, ri) in selected {
        out.push_str(&text[cursor..start]);
        out.push_str(&rules[ri].to);
        cursor = end;
    }
    out.push_str(&text[cursor..]);
    out
}

/// Deterministic vocabulary correction: "misheard as" spellings become the
/// term, longest spelling first (Hex's `vocabulary_boost`; Off disables it).
pub fn apply_vocabulary(
    text: &str,
    vocabulary: &[VocabularyEntry],
    boost: crate::settings::VocabularyBoost,
    sound_alike_lab: bool,
) -> String {
    if boost == crate::settings::VocabularyBoost::Off || vocabulary.is_empty() {
        return text.to_owned();
    }
    let mut pairs: Vec<(String, String)> = Vec::new();
    for entry in vocabulary {
        let term = entry.term.trim();
        if term.is_empty() {
            continue;
        }
        for spelling in &entry.sounds_like {
            if !spelling.trim().is_empty() && !spelling.eq_ignore_ascii_case(term) {
                pairs.push((spelling.clone(), term.to_owned()));
            }
        }
        if sound_alike_lab && term.contains(' ') {
            // Merge a split compound ("open code") into its saved spelling.
            pairs.push((term.to_owned(), term.to_owned()));
        }
    }
    // Strong boost also recases bare, case-insensitive mentions of multi-word
    // terms (e.g. "muse ember" -> "Muse Ember").
    if boost == crate::settings::VocabularyBoost::Strong {
        for entry in vocabulary {
            let term = entry.term.trim();
            if !term.is_empty()
                && !pairs
                    .iter()
                    .any(|(from, _)| from.eq_ignore_ascii_case(term))
            {
                pairs.push((term.to_owned(), term.to_owned()));
            }
        }
    }
    replace_all_pairs(text, &pairs)
}

/// Build the list of vocabulary terms to send to a speech provider.
pub fn prompt_vocabulary(
    vocabulary: &[VocabularyEntry],
    boost: crate::settings::VocabularyBoost,
    limit: usize,
) -> Vec<String> {
    if boost == crate::settings::VocabularyBoost::Off {
        return Vec::new();
    }
    let max = match boost {
        crate::settings::VocabularyBoost::Off => 0,
        crate::settings::VocabularyBoost::Light => limit.min(60),
        crate::settings::VocabularyBoost::Normal => limit.min(200),
        crate::settings::VocabularyBoost::Strong => limit,
    };
    let mut seen = std::collections::BTreeSet::new();
    vocabulary
        .iter()
        .map(|v| v.term.trim().to_owned())
        .filter(|t| !t.is_empty() && seen.insert(t.to_lowercase()))
        .take(max)
        .collect()
}

/// Apply CJK spacing between Han/Kana characters and Latin/digits.
pub fn apply_cjk_spacing(text: &str, enabled: bool) -> String {
    if !enabled {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut prev: Option<char> = None;
    for c in text.chars() {
        if let Some(p) = prev {
            if (is_cjk(p) && (c.is_ascii_alphanumeric()))
                || (p.is_ascii_alphanumeric() && is_cjk(c))
            {
                out.push(' ');
            }
        }
        out.push(c);
        prev = Some(c);
    }
    out
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0x3040..=0x30FF | 0xAC00..=0xD7AF)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::VocabularyBoost;

    #[test]
    fn fillers_follow_hex_rules() {
        assert_eq!(
            strip_fillers("Um, please send the draft."),
            "Please send the draft."
        );
        assert_eq!(strip_fillers("So, um, we should go."), "So, we should go.");
        assert_eq!(
            strip_fillers("I think uh we should go."),
            "I think we should go."
        );
        assert_eq!(strip_fillers("Well umm... maybe"), "Well maybe");
        assert_eq!(
            strip_fillers("Hello. Uh, we left. Ah. Then"),
            "Hello. We left. Then"
        );
        assert_eq!(
            strip_fillers("First line.\nUm, second"),
            "First line.\nSecond"
        );
        let keep = "The umbrella is ahead of the error. Uhura said uh-huh. Take him to the ER. UM is a university.";
        assert_eq!(strip_fillers(keep), keep);
    }

    #[test]
    fn spoken_formatting_follows_hex_rules() {
        let apply = |t| apply_spoken_formatting(t, "en");
        assert_eq!(apply("Hello. New line. Next"), "Hello.\nNext");
        assert_eq!(apply("One. New paragraph. Two."), "One.\n\nTwo.");
        assert_eq!(
            apply("He said open quote hi close quote."),
            "He said \"hi\"."
        );
        assert_eq!(apply("He said quote hello unquote."), "He said \"hello\".");
        assert_eq!(
            apply("Quote, something, unquote, and more"),
            "\"something\", and more"
        );
        assert_eq!(
            apply("Can I get a quote for this"),
            "Can I get a quote for this"
        );
        assert_eq!(
            apply_spoken_formatting("uno a capo due", "en"),
            "uno a capo due"
        );
        assert_eq!(
            apply_spoken_formatting("Ciao. A capo. Come stai?", "it"),
            "Ciao.\nCome stai?"
        );
        assert_eq!(
            apply_spoken_formatting("È a capo del team", "it"),
            "È a capo del team"
        );
        assert_eq!(
            apply_spoken_formatting("Hola. Nuevo párrafo. Adiós.", "es"),
            "Hola.\n\nAdiós."
        );
    }

    #[test]
    fn spoken_symbols_follow_hex_rules() {
        let apply = |t| apply_spoken_symbols(t, "auto");
        assert_eq!(apply("hashtag release"), "#release");
        assert_eq!(apply("my underscore variable"), "my_variable");
        assert_eq!(apply("done comma thanks"), "done, thanks");
        assert_eq!(apply("mail me at sign home"), "mail me @home");
        assert_eq!(apply("well hyphen known"), "well-known");
        assert_eq!(apply("and slash or"), "and/or");
        assert_eq!(apply("the list COLON."), "the list:");
        assert_eq!(apply("comas and hashtags"), "comas and hashtags");
        assert_eq!(
            apply_spoken_symbols("hola coma gracias", "en"),
            "hola coma gracias"
        );
        assert_eq!(
            apply_spoken_symbols("hola coma gracias", "es"),
            "hola, gracias"
        );
        assert_eq!(
            apply_spoken_symbols("ciao virgola come stai", "it"),
            "ciao, come stai"
        );
    }

    #[test]
    fn tech_words_recase_and_join_letters() {
        let out = apply_tech_words(
            "we pushed the api to github and opened a pr for the css",
            &[],
        );
        assert!(out.contains("API"));
        assert!(out.contains("GitHub"));
        assert!(out.contains("PR"));
        assert!(out.contains("CSS"));
        let out = apply_tech_words("check a p i and p r s before the call", &[]);
        assert_eq!(out, "check API and PRs before the call", "got {out:?}");
        let code = "run `api` and visit https://github.com/api";
        assert!(apply_tech_words(code, &[]).contains("`api`"));
    }

    #[test]
    fn signature_matches_hex_behavior() {
        assert_eq!(
            append_signature("we ship friday", "Sent from Berlivo", true, false).as_deref(),
            Some("we ship friday\nSent from Berlivo")
        );
        assert_eq!(
            append_signature(
                "we ship friday\nSent from Berlivo",
                "Sent from Berlivo",
                true,
                false
            ),
            None
        );
        assert_eq!(
            append_signature("I love Berlivo", "Berlivo", true, false).as_deref(),
            Some("I love Berlivo\nBerlivo")
        );
        assert_eq!(
            append_signature("see you soon", "x", true, true).as_deref(),
            Some("see you soon x")
        );
        assert_eq!(append_signature("", "x", true, true), None);
    }

    #[test]
    fn clipboard_phrase_uses_whole_words() {
        assert_eq!(
            replace_clipboard_phrase(
                "fix the error in my clipboard please",
                "my clipboard",
                || Some("index out of range".into())
            )
            .as_deref(),
            Some("fix the error in \"index out of range\" please")
        );
        assert_eq!(
            replace_clipboard_phrase("My clipboard. Is that right?", "my clipboard", || Some(
                "42".into()
            ))
            .as_deref(),
            Some("\"42\". Is that right?")
        );
        assert_eq!(
            replace_clipboard_phrase("my clipboards are full", "my clipboard", || Some(
                "x".into()
            )),
            None
        );
        assert_eq!(
            replace_clipboard_phrase("see my clipboard", "my clipboard", || Some("  ".into())),
            None
        );
    }

    #[test]
    fn vocabulary_replacements_prefer_longest_whole_phrase() {
        let vocab = vec![
            VocabularyEntry {
                term: "OpenCode".into(),
                sounds_like: vec!["open coat".into(), "open code".into()],
            },
            VocabularyEntry {
                term: "Muse Ember".into(),
                sounds_like: vec!["news ember".into()],
            },
        ];
        let out = apply_vocabulary(
            "open coat is opencoated, news ember too",
            &vocab,
            VocabularyBoost::Normal,
            false,
        );
        assert_eq!(out, "OpenCode is opencoated, Muse Ember too");
        let off = apply_vocabulary("open coat", &vocab, VocabularyBoost::Off, false);
        assert_eq!(off, "open coat");
    }

    #[test]
    fn style_rules_basic() {
        assert_eq!(
            format_style("i am gonna call you", DictationStyle::Polished, "en"),
            "I am going to call you."
        );
        assert_eq!(
            format_style("Hello. New line. Next", DictationStyle::Verbatim, "en"),
            "Hello. New line. Next"
        );
        assert_eq!(
            format_style("First item. Second item.", DictationStyle::Notes, "en"),
            "- First item\n- Second item"
        );
        assert!(
            format_style("Yeah, sounds good", DictationStyle::Casual, "en").starts_with("yeah")
        );
    }

    #[test]
    fn english_cleanup_formats_spoken_email_and_pronoun() {
        let out = clean_up_english(
            "um, email me at patrick at example dot com because i think it's fine",
            true,
        );
        assert!(out.contains("patrick@example.com"), "got {out:?}");
        assert!(out.contains(" I think"), "got {out:?}");
    }

    #[test]
    fn cjk_spacing_adds_space_between_han_and_latin() {
        assert_eq!(
            apply_cjk_spacing("你好world测试123", true),
            "你好 world 测试 123"
        );
    }
}
