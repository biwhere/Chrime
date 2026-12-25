use directories::UserDirs;
use std::path::PathBuf;

pub const APP_NAME: &str = "Chrime";
pub const APP_VERSION: &str = "2.0.0";
pub const INTERNAL_SCHEME: &str = "chrime";

// Layout metrics in logical DIPs (strict 4px grid matching Chrome Refresh)
pub const TAB_STRIP_HEIGHT: f32 = 38.0;
pub const TOOLBAR_HEIGHT: f32 = 40.0;
pub const BOOKMARKS_BAR_HEIGHT: f32 = 28.0;
pub const SIDE_PANEL_WIDTH: f32 = 320.0;
pub const POPUP_BROWSER_TITLE_HEIGHT: f32 = 32.0;
pub const POPUP_BROWSER_URL_HEIGHT: f32 = 28.0;

pub fn chrome_bar_height(show_bookmarks_bar: bool) -> f32 {
    if show_bookmarks_bar {
        TAB_STRIP_HEIGHT + TOOLBAR_HEIGHT + BOOKMARKS_BAR_HEIGHT
    } else {
        TAB_STRIP_HEIGHT + TOOLBAR_HEIGHT
    }
}

pub struct SearchEngine {
    pub id: &'static str,
    pub name: &'static str,
    pub keyword: &'static str,
    pub template: &'static str,
}

pub const SEARCH_ENGINES: &[SearchEngine] = &[
    SearchEngine {
        id: "google",
        name: "Google",
        keyword: "@google",
        template: "https://www.google.com/search?q={q}",
    },
    SearchEngine {
        id: "duckduckgo",
        name: "DuckDuckGo",
        keyword: "@ddg",
        template: "https://duckduckgo.com/?q={q}",
    },
    SearchEngine {
        id: "bing",
        name: "Bing",
        keyword: "@bing",
        template: "https://www.bing.com/search?q={q}",
    },
    SearchEngine {
        id: "brave",
        name: "Brave Search",
        keyword: "@brave",
        template: "https://search.brave.com/search?q={q}",
    },
    SearchEngine {
        id: "youtube",
        name: "YouTube",
        keyword: "@yt",
        template: "https://www.youtube.com/results?search_query={q}",
    },
];

pub fn find_search_engine(id: &str) -> &'static SearchEngine {
    SEARCH_ENGINES
        .iter()
        .find(|e| e.id == id)
        .unwrap_or(&SEARCH_ENGINES[0])
}

/// Mirror Google Chrome's `%LOCALAPPDATA%\Chrime V2\User Data` layout
pub fn user_data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| UserDirs::new().map(|u| u.home_dir().join("AppData").join("Local")))
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("Chrime V2").join("User Data");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn profile_data_dir(profile_id: &str) -> PathBuf {
    let dir = user_data_dir().join("Profiles").join(profile_id);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn default_download_dir() -> PathBuf {
    UserDirs::new()
        .and_then(|u| u.download_dir().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| user_data_dir().join("Downloads"))
}

pub fn internal_url(route: &str) -> String {
    let clean = route.trim_matches('/');
    format!("{}://{}/", INTERNAL_SCHEME, if clean.is_empty() { "newtab" } else { clean })
}

pub fn is_internal_url(url: &str) -> bool {
    let lower = url.to_lowercase();
    lower.starts_with("chrime://") || lower.starts_with("chrome://")
}

pub fn extract_internal_route(url: &str) -> Option<String> {
    let lower = url.to_lowercase();
    let rest = lower
        .strip_prefix("chrime://")
        .or_else(|| lower.strip_prefix("chrome://"))?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or("newtab");
    Some(if host.is_empty() {
        "newtab".to_string()
    } else {
        host.to_string()
    })
}

pub fn display_url(url: &str) -> String {
    if let Some(route) = extract_internal_route(url) {
        return format!("chrime://{}", route);
    }
    url.to_string()
}

pub fn url_encode_query(q: &str) -> String {
    url::form_urlencoded::byte_serialize(q.as_bytes()).collect()
}

pub fn resolve_omnibox_input(raw: &str, default_engine_id: &str) -> String {
    let input = raw.trim();
    if input.is_empty() {
        return internal_url("newtab");
    }

    // Internal chrime:// or chrome:// shortcuts
    let lower = input.to_lowercase();
    if lower.starts_with("chrime://") || lower.starts_with("chrome://") {
        let route = extract_internal_route(&lower).unwrap_or_else(|| "newtab".into());
        return internal_url(&route);
    }

    // Direct protocols
    if lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("file://")
        || lower.starts_with("data:")
        || lower.starts_with("about:")
        || lower.starts_with("view-source:")
    {
        return input.to_string();
    }

    // Search engine prefix keyword (@google, @ddg, @bing, @brave, @yt)
    if let Some((kw, rest)) = input.split_once(' ') {
        let kwl = kw.to_lowercase();
        if let Some(eng) = SEARCH_ENGINES.iter().find(|e| e.keyword == kwl) {
            return eng.template.replace("{q}", &url_encode_query(rest.trim()));
        }
    }

    // Localhost / IPv4 / bare domain detection
    let no_spaces = !input.contains(' ');
    if no_spaces {
        if lower == "localhost"
            || lower.starts_with("localhost:")
            || lower.starts_with("localhost/")
            || lower.starts_with("127.0.0.1")
            || lower.starts_with("192.168.")
            || lower.starts_with("10.")
            || lower.starts_with("[::1]")
        {
            return format!("http://{}", input);
        }
        if input.contains('.') && !input.starts_with('.') && !input.ends_with('.') {
            let host_part = input.split(['/', '?', '#']).next().unwrap_or("");
            let tld = host_part.rsplit('.').next().unwrap_or("");
            if tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphanumeric()) {
                return format!("https://{}", input);
            }
        }
    }

    let engine = find_search_engine(default_engine_id);
    engine.template.replace("{q}", &url_encode_query(input))
}
