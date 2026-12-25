use crate::config::{profile_data_dir, user_data_dir};
use crate::state::{AppMeta, Bookmark, ProfileData};
use std::path::PathBuf;

fn meta_path() -> PathBuf {
    user_data_dir().join("local_state.json")
}

fn profile_file(profile_id: &str) -> PathBuf {
    profile_data_dir(profile_id).join("browser_data.json")
}

fn write_json_atomic<T: serde::Serialize>(path: &PathBuf, data: &T) {
    if let Ok(json) = serde_json::to_string_pretty(data) {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, &json).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        } else {
            let _ = std::fs::write(path, &json);
        }
    }
}

pub fn load_meta() -> AppMeta {
    let p = meta_path();
    if let Ok(text) = std::fs::read_to_string(&p) {
        if let Ok(meta) = serde_json::from_str::<AppMeta>(&text) {
            return meta;
        }
    }
    let meta = AppMeta::default();
    save_meta(&meta);
    meta
}

pub fn save_meta(meta: &AppMeta) {
    write_json_atomic(&meta_path(), meta);
}

pub fn load_profile(profile_id: &str) -> ProfileData {
    let p = profile_file(profile_id);
    if let Ok(text) = std::fs::read_to_string(&p) {
        if let Ok(mut data) = serde_json::from_str::<ProfileData>(&text) {
            // Hydrate unpacked Chrome extensions from their manifest.json (icons, default_popup, default_title)
            for ext in &mut data.extensions {
                crate::engine::tab_host::hydrate_extension_from_manifest(ext);
            }
            return data;
        }
    }
    let data = ProfileData::default();
    save_profile(profile_id, &data);
    data
}

pub fn save_profile(profile_id: &str, data: &ProfileData) {
    write_json_atomic(&profile_file(profile_id), data);
}

pub fn export_bookmarks_html(bookmarks: &[Bookmark]) -> String {
    let mut out = String::from(
        "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n\
         <META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n\
         <TITLE>Chrime Bookmarks</TITLE>\n\
         <H1>Bookmarks</H1>\n\
         <DL><p>\n",
    );
    let mut folders: Vec<String> = Vec::new();
    for b in bookmarks {
        if !folders.contains(&b.folder) {
            folders.push(b.folder.clone());
        }
    }
    for folder in folders {
        out.push_str(&format!("    <DT><H3>{}</H3>\n    <DL><p>\n", html_esc(&folder)));
        for b in bookmarks.iter().filter(|x| x.folder == folder) {
            out.push_str(&format!(
                "        <DT><A HREF=\"{}\" ADD_DATE=\"{}\">{}</A>\n",
                html_esc(&b.url),
                b.created_at,
                html_esc(&b.title)
            ));
        }
        out.push_str("    </DL><p>\n");
    }
    out.push_str("</DL><p>\n");
    out
}

pub fn import_bookmarks_html(html: &str) -> Vec<Bookmark> {
    let mut out = Vec::new();
    let mut current_folder = "Bookmarks Bar".to_string();
    let now = chrono::Utc::now().timestamp();

    for line in html.lines() {
        let trimmed = line.trim();
        let lower = trimmed.to_lowercase();
        if let Some(h3_start) = lower.find("<h3") {
            if let Some(gt) = trimmed[h3_start..].find('>') {
                let rest = &trimmed[h3_start + gt + 1..];
                if let Some(end) = rest.to_lowercase().find("</h3>") {
                    let f = html_unesc(rest[..end].trim());
                    if !f.is_empty() {
                        current_folder = f;
                    }
                }
            }
        }
        if let Some(a_start) = lower.find("<a ") {
            let chunk = &trimmed[a_start..];
            let chunk_l = chunk.to_lowercase();
            if let Some(href_pos) = chunk_l.find("href=\"") {
                let after = &chunk[href_pos + 6..];
                if let Some(q_end) = after.find('"') {
                    let href = html_unesc(&after[..q_end]);
                    if href.starts_with("http://") || href.starts_with("https://") {
                        let title = if let Some(gt) = chunk.find('>') {
                            let inner = &chunk[gt + 1..];
                            let end = inner.to_lowercase().find("</a>").unwrap_or(inner.len());
                            html_unesc(inner[..end].trim())
                        } else {
                            href.clone()
                        };
                        out.push(Bookmark {
                            id: uuid::Uuid::new_v4().to_string(),
                            title: if title.is_empty() { href.clone() } else { title },
                            url: href,
                            folder: current_folder.clone(),
                            favicon: String::new(),
                            created_at: now,
                        });
                    }
                }
            }
        }
    }
    out
}

fn html_esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn html_unesc(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&gt;", ">")
        .replace("&lt;", "<")
        .replace("&amp;", "&")
}
