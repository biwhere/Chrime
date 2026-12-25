use crate::config::{find_search_engine, resolve_omnibox_input};
use crate::state::ProfileData;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuggestionKind {
    Search,
    Url,
    History,
    Bookmark,
    Calc,
    InternalPage,
}

#[derive(Debug, Clone)]
pub struct OmniboxSuggestion {
    pub kind: SuggestionKind,
    pub title: String,
    pub subtitle: String,
    pub url: String,
    /// Optional history entry ID so user can click × to delete a suggestion just like Chrome
    pub history_id: Option<String>,
    /// What goes into the omnibox input when arrow-selecting this row
    pub fill_text: String,
}

#[derive(Debug, Clone, Default)]
pub struct OmniboxResult {
    pub suggestions: Vec<OmniboxSuggestion>,
    /// Inline autocomplete suffix (e.g. user typed `"gi"` -> inline_suffix = `"thub.com"`)
    pub inline_suffix: String,
    /// Full URL corresponding to inline completion if user hits Enter immediately
    pub inline_url: Option<String>,
}

const INTERNAL_PAGES: &[(&str, &str)] = &[
    ("chrime://bookmarks", "Bookmarks"),
    ("chrime://history", "History"),
    ("chrime://downloads", "Downloads"),
    ("chrime://extensions", "Extensions"),
    ("chrime://settings", "Settings"),
    ("chrime://passwords", "Password Manager"),
    ("chrime://reading", "Reading List"),
    ("chrime://tasks", "Task Manager"),
    ("chrime://flags", "Experiments"),
    ("chrime://help", "Keyboard Shortcuts"),
    ("chrime://version", "About Chrime"),
];

/// Strip `https://`, `http://`, and optional leading `www.` for clean Chrome-style host matching
pub fn clean_host_path(raw_url: &str) -> String {
    let s = raw_url
        .strip_prefix("https://")
        .or_else(|| raw_url.strip_prefix("http://"))
        .unwrap_or(raw_url);
    let s = s.strip_prefix("www.").unwrap_or(s);
    s.trim_end_matches('/').to_string()
}

pub fn build_suggestions(query: &str, profile: &ProfileData, allow_inline: bool) -> OmniboxResult {
    let q = query.trim();
    if q.is_empty() {
        return OmniboxResult::default();
    }
    let ql = q.to_lowercase();
    let engine = find_search_engine(&profile.settings.search_engine);
    let resolved = resolve_omnibox_input(q, &profile.settings.search_engine);

    let mut result = OmniboxResult::default();
    let mut seen_urls: Vec<String> = Vec::new();
    let mut push_unique = |s: OmniboxSuggestion, list: &mut Vec<OmniboxSuggestion>| {
        let norm = s.url.trim_end_matches('/').to_lowercase();
        if seen_urls.iter().any(|u| u == &norm) {
            return;
        }
        seen_urls.push(norm);
        list.push(s);
    };

    // 1. Check inline domain/URL prefix autocomplete (just like Chrome: `gi` -> `gi[thub.com]`)
    let mut best_inline: Option<(u32, String, String, String, Option<String>)> = None; // (score, clean_display, title, url, hist_id)
    if allow_inline && !ql.contains(' ') && ql.len() >= 1 && !ql.starts_with("chrime:") && !ql.starts_with("chrome:") {
        // Check bookmarks first (higher priority)
        for bm in &profile.bookmarks {
            let clean = clean_host_path(&bm.url);
            let clean_l = clean.to_lowercase();
            if clean_l.starts_with(&ql) && clean.len() > q.len() {
                // Prefer root host completion first if typing host
                let host_only = clean.split('/').next().unwrap_or(&clean);
                let completion = if host_only.to_lowercase().starts_with(&ql) && host_only.len() >= q.len() {
                    host_only.to_string()
                } else {
                    clean.clone()
                };
                let target_url = if completion == host_only {
                    format!("https://{}", host_only)
                } else {
                    bm.url.clone()
                };
                let score = 5000;
                if best_inline.as_ref().map(|b| score > b.0).unwrap_or(true) {
                    best_inline = Some((score, completion, bm.title.clone(), target_url, None));
                }
            }
        }
        // Check history entries sorted by visit_count & recency
        for h in &profile.history {
            let ul = h.url.to_lowercase();
            if ul.contains("accounts.google.com") || ul.contains("/gsi/") || ul.contains("/oauth") {
                continue;
            }
            let clean = clean_host_path(&h.url);
            let clean_l = clean.to_lowercase();
            if clean_l.starts_with(&ql) && clean.len() > q.len() {
                let host_only = clean.split('/').next().unwrap_or(&clean);
                let (completion, target_url) =
                    if host_only.to_lowercase().starts_with(&ql) && host_only.len() > q.len() {
                        (host_only.to_string(), format!("https://{}", host_only))
                    } else {
                        (clean.clone(), h.url.clone())
                    };
                let score = h.visit_count.saturating_mul(10) + if clean == host_only { 50 } else { 0 };
                if best_inline.as_ref().map(|b| score > b.0).unwrap_or(true) {
                    best_inline = Some((score, completion, h.title.clone(), target_url, Some(h.id.clone())));
                }
            }
        }
    }

    if let Some((_score, completion, title, url, hist_id)) = best_inline {
        if completion.len() > q.len() && completion.is_char_boundary(q.len()) {
            let suffix = completion[q.len()..].to_string();
            result.inline_suffix = suffix;
            result.inline_url = Some(url.clone());
            push_unique(
                OmniboxSuggestion {
                    kind: SuggestionKind::Url,
                    title: if title.is_empty() { completion.clone() } else { title },
                    subtitle: completion.clone(),
                    url,
                    history_id: hist_id,
                    fill_text: completion,
                },
                &mut result.suggestions,
            );
        }
    }

    // 2. Instant Calculator (e.g. `12 * 34` -> `= 408`)
    if let Some(val) = eval_simple_math(q) {
        let formatted = if val.fract().abs() < 1e-9 {
            format!("{}", val as i64)
        } else {
            format!("{:.6}", val)
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_string()
        };
        push_unique(
            OmniboxSuggestion {
                kind: SuggestionKind::Calc,
                title: format!("= {}", formatted),
                subtitle: q.to_string(),
                url: resolved.clone(),
                history_id: None,
                fill_text: formatted,
            },
            &mut result.suggestions,
        );
    }

    // 3. Direct chrime:// pages ONLY when typing chrime: or chrome:
    if ql.starts_with("chrime:") || ql.starts_with("chrome:") {
        let normalized_q = ql.replacen("chrome:", "chrime:", 1);
        for (route, label) in INTERNAL_PAGES {
            if route.contains(&normalized_q) || label.to_lowercase().contains(&normalized_q) {
                push_unique(
                    OmniboxSuggestion {
                        kind: SuggestionKind::InternalPage,
                        title: (*label).to_string(),
                        subtitle: (*route).to_string(),
                        url: (*route).to_string(),
                        history_id: None,
                        fill_text: (*route).to_string(),
                    },
                    &mut result.suggestions,
                );
            }
        }
    }

    // 4. Primary Search / Direct URL row (always present like Chrome)
    let is_direct_url = !q.contains(' ')
        && (q.contains('.')
            || ql.starts_with("http://")
            || ql.starts_with("https://")
            || ql.starts_with("localhost"));
    push_unique(
        OmniboxSuggestion {
            kind: if is_direct_url {
                SuggestionKind::Url
            } else {
                SuggestionKind::Search
            },
            title: q.to_string(),
            subtitle: if is_direct_url {
                clean_host_path(&resolved)
            } else {
                format!("{} Search", engine.name)
            },
            url: resolved,
            history_id: None,
            fill_text: q.to_string(),
        },
        &mut result.suggestions,
    );

    // 5. Matching Bookmarks (top 3)
    for bm in profile
        .bookmarks
        .iter()
        .filter(|b| b.title.to_lowercase().contains(&ql) || b.url.to_lowercase().contains(&ql))
        .take(3)
    {
        push_unique(
            OmniboxSuggestion {
                kind: SuggestionKind::Bookmark,
                title: bm.title.clone(),
                subtitle: clean_host_path(&bm.url),
                url: bm.url.clone(),
                history_id: None,
                fill_text: clean_host_path(&bm.url),
            },
            &mut result.suggestions,
        );
    }

    // 6. Matching History (skip OAuth clutter, top 6)
    for h in profile
        .history
        .iter()
        .filter(|h| {
            let ul = h.url.to_lowercase();
            if ul.contains("accounts.google.com") || ul.contains("/gsi/") || ul.contains("/oauth") {
                return false;
            }
            h.title.to_lowercase().contains(&ql) || ul.contains(&ql)
        })
        .take(6)
    {
        push_unique(
            OmniboxSuggestion {
                kind: SuggestionKind::History,
                title: h.title.clone(),
                subtitle: clean_host_path(&h.url),
                url: h.url.clone(),
                history_id: Some(h.id.clone()),
                fill_text: clean_host_path(&h.url),
            },
            &mut result.suggestions,
        );
    }

    result.suggestions.truncate(8);
    result
}

pub fn eval_simple_math(expr: &str) -> Option<f64> {
    let s: String = expr.chars().filter(|c| !c.is_whitespace()).collect();
    if s.is_empty() || !s.chars().any(|c| "+-*/".contains(c)) {
        return None;
    }
    if !s.chars().all(|c| c.is_ascii_digit() || "+-*/.()".contains(c)) {
        return None;
    }
    let bytes = s.as_bytes();
    let mut pos = 0usize;

    fn parse_expr(b: &[u8], pos: &mut usize) -> Option<f64> {
        let mut lhs = parse_term(b, pos)?;
        while *pos < b.len() {
            match b[*pos] {
                b'+' => {
                    *pos += 1;
                    lhs += parse_term(b, pos)?;
                }
                b'-' => {
                    *pos += 1;
                    lhs -= parse_term(b, pos)?;
                }
                _ => break,
            }
        }
        Some(lhs)
    }
    fn parse_term(b: &[u8], pos: &mut usize) -> Option<f64> {
        let mut lhs = parse_factor(b, pos)?;
        while *pos < b.len() {
            match b[*pos] {
                b'*' => {
                    *pos += 1;
                    lhs *= parse_factor(b, pos)?;
                }
                b'/' => {
                    *pos += 1;
                    let r = parse_factor(b, pos)?;
                    if r.abs() < 1e-12 {
                        return None;
                    }
                    lhs /= r;
                }
                _ => break,
            }
        }
        Some(lhs)
    }
    fn parse_factor(b: &[u8], pos: &mut usize) -> Option<f64> {
        if *pos >= b.len() {
            return None;
        }
        if b[*pos] == b'(' {
            *pos += 1;
            let v = parse_expr(b, pos)?;
            if *pos >= b.len() || b[*pos] != b')' {
                return None;
            }
            *pos += 1;
            return Some(v);
        }
        let start = *pos;
        if b[*pos] == b'-' || b[*pos] == b'+' {
            *pos += 1;
        }
        let mut has_digit = false;
        while *pos < b.len() && (b[*pos].is_ascii_digit() || b[*pos] == b'.') {
            if b[*pos].is_ascii_digit() {
                has_digit = true;
            }
            *pos += 1;
        }
        if !has_digit {
            return None;
        }
        std::str::from_utf8(&b[start..*pos]).ok()?.parse::<f64>().ok()
    }

    let val = parse_expr(bytes, &mut pos)?;
    if pos == bytes.len() && val.is_finite() {
        Some(val)
    } else {
        None
    }
}
