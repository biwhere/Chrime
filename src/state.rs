use crate::config::{default_download_dir, extract_internal_route, is_internal_url};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoogleAccount {
    pub name: String,
    pub email: String,
    #[serde(default)]
    pub avatar_url: String,
    pub signed_in_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileInfo {
    pub id: String,
    pub name: String,
    pub avatar_color: String,
    pub initial: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppMeta {
    pub active_profile_id: String,
    pub profiles: Vec<ProfileInfo>,
    #[serde(default)]
    pub google_account: Option<GoogleAccount>,
}

impl Default for AppMeta {
    fn default() -> Self {
        Self {
            active_profile_id: "default".into(),
            profiles: vec![ProfileInfo {
                id: "default".into(),
                name: "Default".into(),
                avatar_color: "#e08b3e".into(),
                initial: "C".into(),
            }],
            google_account: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bookmark {
    pub id: String,
    pub title: String,
    pub url: String,
    pub folder: String,
    #[serde(default)]
    pub favicon: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: String,
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub favicon: String,
    pub visited_at: i64,
    pub visit_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadEntry {
    pub id: String,
    pub filename: String,
    pub url: String,
    pub file_path: String,
    pub total_bytes: u64,
    pub received_bytes: u64,
    pub state: String, // "in_progress" | "paused" | "completed" | "interrupted" | "cancelled"
    pub started_at: i64,
    #[serde(default)]
    pub mime_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtensionItem {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub enabled: bool,
    pub icon: String,
    pub builtin: bool,
    #[serde(default)]
    pub js_code: String,
    #[serde(default)]
    pub css_code: String,
    #[serde(default)]
    pub matches: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default = "default_ext_kind")]
    pub kind: String, // "builtin" | "userscript" | "chrome"
    #[serde(default)]
    pub source_path: String,
    #[serde(default)]
    pub default_popup: String,
    #[serde(default)]
    pub default_title: String,
    #[serde(default)]
    pub options_page: String,
    /// Raw PNG/ICO bytes for toolbar action icon (decoded via WIC -> ID2D1Bitmap)
    #[serde(skip)]
    pub action_icon_png: Option<Vec<u8>>,
    /// Live badge text from chrome.action.setBadgeText (e.g. "ON", "OFF", "3")
    #[serde(skip)]
    pub badge_text: String,
    /// Live badge RGBA color from chrome.action.setBadgeBackgroundColor
    #[serde(skip)]
    pub badge_bg: Option<[u8; 4]>,
}

fn default_ext_kind() -> String {
    "userscript".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedPassword {
    pub id: String,
    pub site: String,
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub note: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReadingListItem {
    pub id: String,
    pub title: String,
    pub url: String,
    pub added_at: i64,
    pub read: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewTabShortcut {
    pub id: String,
    pub title: String,
    pub url: String,
    pub color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TabSnapshot {
    pub url: String,
    pub title: String,
    pub pinned: bool,
    #[serde(default)]
    pub group_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TabGroup {
    pub id: String,
    pub title: String,
    pub color: String,
    pub collapsed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserSettings {
    pub theme: String, // "dark" | "light"
    pub ntp_wallpaper: String,
    pub search_engine: String,
    pub show_bookmarks_bar: bool,
    pub show_home_button: bool,
    pub home_url: String,
    pub startup_mode: String, // "newtab" | "continue" | "specific"
    pub startup_url: String,
    pub download_dir: String,
    pub ask_download_location: bool,
    pub adblock_enabled: bool,
    pub do_not_track: bool,
    pub https_only: bool,
    pub default_zoom: f64,
    pub font_size: String,
    #[serde(default)]
    pub user_agent_override: String,
    #[serde(default = "default_true")]
    pub developer_mode: bool,
    #[serde(default)]
    pub pin_new_extensions: bool,
    pub language: String,
    #[serde(default)]
    pub flags: HashMap<String, bool>,
}

fn default_true() -> bool {
    true
}

impl Default for BrowserSettings {
    fn default() -> Self {
        let mut flags = HashMap::new();
        flags.insert("gpu-rasterization".into(), true);
        flags.insert("tab-groups".into(), true);
        flags.insert("https-upgrades".into(), true);
        flags.insert("smooth-scroll".into(), true);
        flags.insert("memory-saver".into(), false);
        flags.insert("quic-protocol".into(), true);
        flags.insert("adblock-cosmetic".into(), true);
        flags.insert("force-dark-web".into(), false);

        Self {
            theme: "dark".into(),
            ntp_wallpaper: "graphite".into(),
            search_engine: "google".into(),
            show_bookmarks_bar: false,
            show_home_button: false,
            home_url: "chrime://newtab".into(),
            startup_mode: "newtab".into(),
            startup_url: "https://www.google.com".into(),
            download_dir: default_download_dir().to_string_lossy().to_string(),
            ask_download_location: false,
            adblock_enabled: true,
            do_not_track: true,
            https_only: false,
            default_zoom: 1.0,
            font_size: "medium".into(),
            user_agent_override: String::new(),
            developer_mode: true,
            pin_new_extensions: false,
            language: "en".into(),
            flags,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileData {
    #[serde(default)]
    pub settings: BrowserSettings,
    #[serde(default)]
    pub bookmarks: Vec<Bookmark>,
    #[serde(default)]
    pub history: Vec<HistoryEntry>,
    #[serde(default)]
    pub downloads: Vec<DownloadEntry>,
    #[serde(default)]
    pub extensions: Vec<ExtensionItem>,
    #[serde(default)]
    pub passwords: Vec<SavedPassword>,
    #[serde(default)]
    pub reading_list: Vec<ReadingListItem>,
    #[serde(default)]
    pub shortcuts: Vec<NewTabShortcut>,
    #[serde(default)]
    pub last_session: Vec<TabSnapshot>,
    #[serde(default)]
    pub recently_closed: Vec<TabSnapshot>,
    /// Keyed by "origin|kind" -> true (allow) / false (block)
    #[serde(default)]
    pub site_permissions: HashMap<String, bool>,
}

impl Default for ProfileData {
    fn default() -> Self {
        Self {
            settings: BrowserSettings::default(),
            bookmarks: Vec::new(),
            history: Vec::new(),
            downloads: Vec::new(),
            extensions: default_extensions(),
            passwords: Vec::new(),
            reading_list: Vec::new(),
            shortcuts: Vec::new(),
            last_session: Vec::new(),
            recently_closed: Vec::new(),
            site_permissions: HashMap::new(),
        }
    }
}

pub fn default_extensions() -> Vec<ExtensionItem> {
    Vec::new()
}

#[derive(Debug, Clone)]
pub struct TabMeta {
    pub id: String,
    pub url: String,
    pub title: String,
    pub favicon_uri: String,
    pub favicon_png: Option<Vec<u8>>,
    pub is_loading: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub is_pinned: bool,
    pub is_muted: bool,
    pub is_audible: bool,
    pub zoom_factor: f64,
    pub group_id: Option<String>,
    pub is_secure: bool,
    pub blocked_count: u32,
    pub is_internal: bool,
    pub status_text: String,
}

impl TabMeta {
    pub fn new(id: String, url: String) -> Self {
        let is_internal = is_internal_url(&url);
        let is_secure = url.starts_with("https://") || is_internal;
        let title = if is_internal {
            internal_tab_title(&url)
        } else {
            url.clone()
        };
        Self {
            id,
            url,
            title,
            favicon_uri: String::new(),
            favicon_png: None,
            is_loading: !is_internal,
            can_go_back: false,
            can_go_forward: false,
            is_pinned: false,
            is_muted: false,
            is_audible: false,
            zoom_factor: 1.0,
            group_id: None,
            is_secure,
            blocked_count: 0,
            is_internal,
            status_text: String::new(),
        }
    }
}

pub fn internal_tab_title(url: &str) -> String {
    match extract_internal_route(url).as_deref() {
        Some("newtab") | Some("") => "New Tab".into(),
        Some("history") => "History".into(),
        Some("bookmarks") => "Bookmarks".into(),
        Some("downloads") => "Downloads".into(),
        Some("settings") => "Settings".into(),
        Some("extensions") => "Extensions".into(),
        Some("passwords") => "Password Manager".into(),
        Some("flags") => "Experiments".into(),
        Some("version") => "About Chrime".into(),
        Some("help") => "Keyboard Shortcuts".into(),
        Some("reading") => "Reading List".into(),
        Some("tasks") => "Task Manager".into(),
        Some("incognito") => "New Incognito Tab".into(),
        _ => "Chrime".into(),
    }
}
