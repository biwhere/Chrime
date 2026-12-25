pub mod bookmarks;
pub mod downloads;
pub mod extensions;
pub mod history;
pub mod icons;
pub mod misc;
pub mod newtab;
pub mod passwords;
pub mod settings;
pub mod side_panel;

pub fn render_internal_page(route: &str, theme: &str, is_incognito: bool) -> String {
    match route {
        "" | "newtab" => {
            if is_incognito {
                misc::render_incognito_html()
            } else {
                newtab::render_html(theme)
            }
        }
        "sidepanel" => side_panel::render_html(theme, is_incognito),
        "history" => history::render_html(theme),
        "bookmarks" => bookmarks::render_html(theme),
        "downloads" => downloads::render_html(theme),
        "settings" => settings::render_html(theme),
        "extensions" => extensions::render_html(theme),
        "passwords" => passwords::render_html(theme),
        "flags" => misc::render_flags_html(theme),
        "version" => misc::render_version_html(theme),
        "help" => misc::render_help_html(theme),
        "reading" => misc::render_reading_html(theme),
        "tasks" => misc::render_tasks_html(theme),
        "incognito" => misc::render_incognito_html(),
        _ => newtab::render_html(theme),
    }
}

pub fn base_vars(theme: &str) -> &'static str {
    if theme == "light" {
        r#":root {
  --bg-deep: #ecebe8;
  --bg-page: #f7f6f3;
  --bg-card: #ffffff;
  --bg-raised: #f1f0ec;
  --bg-hover: #e8e6e1;
  --bg-active: #eceae4;
  --bg-input: #f1f0ec;
  --border: rgba(23, 23, 23, 0.08);
  --border-strong: rgba(23, 23, 23, 0.14);
  --text: #171717;
  --text-secondary: #525252;
  --text-muted: #6e6e73;
  --accent: #b45309;
  --accent-hover: #92400e;
  --accent-fg: #ffffff;
  --accent-soft: rgba(180, 83, 9, 0.10);
  --positive: #16a34a;
  --danger: #dc2626;
  --warning: #b45309;
  --shadow: 0 1px 2px rgba(0, 0, 0, 0.05);
  --shadow-pop: 0 8px 24px rgba(0, 0, 0, 0.08);
  --ease: cubic-bezier(0.22, 1, 0.36, 1);
  --font-sans: 'Inter', 'Segoe UI Variable Text', 'Segoe UI', system-ui, sans-serif;
  --font-mono: 'JetBrains Mono', 'Cascadia Mono', 'Consolas', monospace;
}"#
    } else {
        r#":root {
  --bg-deep: #0f0f10;
  --bg-page: #141415;
  --bg-card: #19191b;
  --bg-raised: #232325;
  --bg-hover: #2a2a2e;
  --bg-active: #232325;
  --bg-input: #1f1f22;
  --border: rgba(237, 237, 237, 0.08);
  --border-strong: rgba(237, 237, 237, 0.14);
  --text: #ededed;
  --text-secondary: #a1a1a6;
  --text-muted: #7c7c83;
  --accent: #e08b3e;
  --accent-hover: #ea9d56;
  --accent-fg: #111112;
  --accent-soft: rgba(224, 139, 62, 0.13);
  --positive: #4cc38a;
  --danger: #e5484d;
  --warning: #d9a043;
  --shadow: none;
  --shadow-pop: 0 8px 24px rgba(0, 0, 0, 0.45);
  --ease: cubic-bezier(0.22, 1, 0.36, 1);
  --font-sans: 'Inter', 'Segoe UI Variable Text', 'Segoe UI', system-ui, sans-serif;
  --font-mono: 'JetBrains Mono', 'Cascadia Mono', 'Consolas', monospace;
}"#
    }
}

pub fn shared_page_css(theme: &str) -> String {
    format!(
        r#"{vars}
* {{ box-sizing: border-box; margin: 0; padding: 0; }}
html, body {{
  font-family: var(--font-sans);
  background: var(--bg-page);
  color: var(--text);
  font-size: 14px;
  line-height: 1.5;
  -webkit-font-smoothing: antialiased;
}}
a {{ color: var(--accent); text-decoration: none; }}
a:hover {{ text-decoration: underline; }}
button, input, select, textarea {{ font-family: inherit; font-size: inherit; color: var(--text); }}
.ico {{
  width: 16px; height: 16px; fill: none; stroke: currentColor;
  stroke-width: 1.5; stroke-linecap: round; stroke-linejoin: round;
  flex-shrink: 0; display: block;
}}
.ico-brand {{ width: 20px; height: 20px; display: block; flex-shrink: 0; }}
.ico-box {{
  width: 20px; height: 20px;
  display: inline-flex; align-items: center; justify-content: center;
  color: var(--text-muted); flex-shrink: 0;
}}
.topbar {{
  position: sticky; top: 0; z-index: 20;
  background: var(--bg-page); border-bottom: 1px solid var(--border);
  height: 56px; display: flex; align-items: center; gap: 16px; padding: 0 24px;
}}
.topbar-title {{
  font-size: 15px; font-weight: 500; display: flex; align-items: center; gap: 10px;
  min-width: 180px; color: var(--text);
}}
.topbar-title .ico {{ color: var(--text-secondary); }}
.search-box {{
  flex: 1; max-width: 480px; display: flex; align-items: center; gap: 8px;
  background: var(--bg-input); border-radius: 8px; padding: 0 12px; height: 36px;
  border: 1px solid var(--border); transition: border-color 140ms var(--ease);
}}
.search-box .ico {{ color: var(--text-muted); }}
.search-box:focus-within {{ border-color: var(--accent); background: var(--bg-raised); }}
.search-box input {{ flex: 1; background: transparent; border: none; outline: none; font-size: 13px; color: var(--text); }}
.search-box input::placeholder {{ color: var(--text-muted); }}
.topbar-spacer {{ flex: 1; }}
.container {{ max-width: 1040px; margin: 0 auto; padding: 24px 24px 64px; }}
.card {{
  background: var(--bg-card); border: 1px solid var(--border); border-radius: 12px;
  overflow: hidden; box-shadow: var(--shadow); margin-bottom: 16px;
}}
.card-header {{
  padding: 12px 20px; border-bottom: 1px solid var(--border);
  font-weight: 500; font-size: 13px; color: var(--text-secondary);
  display: flex; align-items: center; justify-content: space-between;
}}
.btn {{
  display: inline-flex; align-items: center; gap: 6px;
  height: 32px; padding: 0 12px; border-radius: 8px;
  border: 1px solid var(--border); background: var(--bg-raised); color: var(--text);
  cursor: pointer; font-size: 13px; font-weight: 500; white-space: nowrap;
  transition: background-color 140ms var(--ease), border-color 140ms var(--ease);
}}
.btn:hover {{ background: var(--bg-hover); border-color: var(--border-strong); }}
.btn-primary {{ background: var(--text); color: var(--bg-page); border-color: transparent; }}
.btn-primary:hover {{ opacity: 0.9; background: var(--text); }}
.btn-accent {{ background: var(--accent); color: var(--accent-fg); border-color: transparent; }}
.btn-accent:hover {{ background: var(--accent-hover); }}
.btn-danger {{ color: var(--danger); border-color: transparent; background: transparent; }}
.btn-danger:hover {{ background: rgba(229, 72, 77, 0.10); }}
.btn-icon {{
  width: 28px; height: 28px; padding: 0; border-radius: 6px;
  display: inline-flex; align-items: center; justify-content: center;
  border: none; background: transparent; cursor: pointer; color: var(--text-muted);
}}
.btn-icon:hover {{ background: var(--bg-hover); color: var(--text); }}
.empty {{
  text-align: center; padding: 56px 24px; color: var(--text-muted);
  display: flex; flex-direction: column; align-items: center; gap: 12px; font-size: 13px;
}}
.empty .ico {{ width: 24px; height: 24px; opacity: 0.6; }}
.row {{
  display: flex; align-items: center; gap: 12px; min-height: 52px; padding: 12px 20px;
  border-bottom: 1px solid var(--border); transition: background-color 140ms var(--ease);
}}
.row:last-child {{ border-bottom: none; }}
.row:hover {{ background: var(--bg-raised); }}
.row-main {{ flex: 1; min-width: 0; }}
.row-title {{ font-size: 14px; font-weight: 500; color: var(--text); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }}
.row-sub {{ font-size: 12px; color: var(--text-muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; font-variant-numeric: tabular-nums; }}
.mono {{ font-family: var(--font-mono); font-variant-numeric: tabular-nums; }}
.badge {{
  font-family: var(--font-mono); font-variant-numeric: tabular-nums;
  font-size: 11px; padding: 2px 6px; border-radius: 4px;
  background: var(--bg-raised); border: 1px solid var(--border); color: var(--text-muted);
}}
kbd {{
  font-family: var(--font-mono); font-size: 11px; font-weight: 500; padding: 2px 6px; border-radius: 4px;
  background: var(--bg-raised); border: 1px solid var(--border-strong); color: var(--text-secondary); white-space: nowrap;
}}
.toggle {{
  position: relative; width: 36px; height: 20px; flex-shrink: 0;
  background: var(--bg-hover); border-radius: 10px; cursor: pointer;
  border: 1px solid var(--border-strong); transition: background-color 160ms var(--ease);
}}
.toggle::after {{
  content: ''; position: absolute; top: 2px; left: 2px; width: 14px; height: 14px;
  border-radius: 50%; background: var(--text-secondary); transition: transform 160ms var(--ease);
}}
.toggle.on {{ background: var(--accent); border-color: var(--accent); }}
.toggle.on::after {{ transform: translateX(16px); background: var(--accent-fg); }}
.field-input {{
  background: var(--bg-input); border: 1px solid var(--border);
  border-radius: 8px; padding: 8px 12px; outline: none; font-size: 13px; color: var(--text);
}}
.field-input:focus {{ border-color: var(--accent); }}
.modal-backdrop {{
  position: fixed; inset: 0; background: rgba(0, 0, 0, 0.55);
  display: none; align-items: center; justify-content: center; z-index: 100;
}}
.modal-backdrop.open {{ display: flex; }}
.modal {{
  width: 440px; max-width: 92vw; background: var(--bg-card); border: 1px solid var(--border-strong);
  border-radius: 14px; padding: 24px; box-shadow: var(--shadow-pop);
}}
.modal h3 {{ font-size: 16px; font-weight: 500; margin-bottom: 16px; color: var(--text); }}
.modal label {{ display: block; font-size: 12px; color: var(--text-secondary); margin: 12px 0 4px; }}
.modal input, .modal select, .modal textarea {{ width: 100%; }}
.modal-actions {{ display: flex; justify-content: flex-end; gap: 8px; margin-top: 20px; }}
.pill-nav {{ display: flex; gap: 4px; padding: 16px 24px 0; max-width: 1040px; margin: 0 auto; flex-wrap: wrap; }}
.pill {{
  height: 32px; padding: 0 12px; border-radius: 8px; cursor: pointer;
  background: transparent; border: 1px solid transparent;
  color: var(--text-muted); font-size: 13px; font-weight: 500;
}}
.pill:hover {{ background: var(--bg-raised); color: var(--text); }}
.pill.active {{ background: var(--accent-soft); color: var(--accent); border-color: rgba(224, 139, 62, 0.22); }}
"#,
        vars = base_vars(theme)
    )
}

pub fn shared_ipc_js() -> String {
    format!(
        r#"{icons}
function send(obj) {{
  try {{ window.chrome && window.chrome.webview && window.chrome.webview.postMessage(JSON.stringify(obj)); }} catch (e) {{ console.error(e); }}
}}
function esc(s) {{
  return String(s ?? '').replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;').replace(/"/g,'&quot;');
}}
function fmtTime(ts) {{
  if (!ts) return '';
  return new Date(ts * 1000).toLocaleTimeString([], {{ hour: '2-digit', minute: '2-digit' }});
}}
function fmtDate(ts) {{
  if (!ts) return '';
  const d = new Date(ts * 1000);
  if (d.toDateString() === new Date().toDateString()) return 'Today';
  return d.toLocaleDateString(undefined, {{ weekday: 'long', year: 'numeric', month: 'long', day: 'numeric' }});
}}
function fmtBytes(b) {{
  b = Number(b || 0);
  if (b < 1024) return b + ' B';
  if (b < 1048576) return (b/1024).toFixed(1) + ' KB';
  if (b < 1073741824) return (b/1048576).toFixed(1) + ' MB';
  return (b/1073741824).toFixed(2) + ' GB';
}}
function favHtml(url, fav) {{
  if (fav && fav.startsWith('http')) {{
    return `<img src="${{esc(fav)}}" style="width:16px;height:16px;border-radius:4px;object-fit:contain;display:block" onerror="this.outerHTML=ICONS.globe">`;
  }}
  return ICONS.globe;
}}
function extIcon(name) {{
  if (name === 'shield') return ICONS.shieldCheck;
  if (name === 'moon') return ICONS.moon;
  if (name === 'copy') return ICONS.copy;
  if (name === 'video') return ICONS.video;
  return ICONS.puzzle;
}}
window.__setTheme = (theme) => {{
  const r = document.documentElement.style;
  if (theme === 'light') {{
    r.setProperty('--bg-deep', '#ecebe8');
    r.setProperty('--bg-page', '#f7f6f3');
    r.setProperty('--bg-card', '#ffffff');
    r.setProperty('--bg-raised', '#f1f0ec');
    r.setProperty('--bg-hover', '#e8e6e1');
    r.setProperty('--bg-active', '#eceae4');
    r.setProperty('--bg-input', '#f1f0ec');
    r.setProperty('--border', 'rgba(23, 23, 23, 0.08)');
    r.setProperty('--border-strong', 'rgba(23, 23, 23, 0.14)');
    r.setProperty('--text', '#171717');
    r.setProperty('--text-secondary', '#525252');
    r.setProperty('--text-muted', '#6e6e73');
    r.setProperty('--accent', '#b45309');
    r.setProperty('--accent-hover', '#92400e');
    r.setProperty('--accent-fg', '#ffffff');
    r.setProperty('--accent-soft', 'rgba(180, 83, 9, 0.10)');
    r.setProperty('--positive', '#16a34a');
    r.setProperty('--danger', '#dc2626');
    r.setProperty('--warning', '#b45309');
    r.setProperty('--shadow', '0 1px 2px rgba(0, 0, 0, 0.05)');
    r.setProperty('--shadow-pop', '0 8px 24px rgba(0, 0, 0, 0.08)');
  }} else {{
    r.setProperty('--bg-deep', '#0f0f10');
    r.setProperty('--bg-page', '#141415');
    r.setProperty('--bg-card', '#19191b');
    r.setProperty('--bg-raised', '#232325');
    r.setProperty('--bg-hover', '#2a2a2e');
    r.setProperty('--bg-active', '#232325');
    r.setProperty('--bg-input', '#1f1f22');
    r.setProperty('--border', 'rgba(237, 237, 237, 0.08)');
    r.setProperty('--border-strong', 'rgba(237, 237, 237, 0.14)');
    r.setProperty('--text', '#ededed');
    r.setProperty('--text-secondary', '#a1a1a6');
    r.setProperty('--text-muted', '#7c7c83');
    r.setProperty('--accent', '#e08b3e');
    r.setProperty('--accent-hover', '#ea9d56');
    r.setProperty('--accent-fg', '#111112');
    r.setProperty('--accent-soft', 'rgba(224, 139, 62, 0.13)');
    r.setProperty('--positive', '#4cc38a');
    r.setProperty('--danger', '#e5484d');
    r.setProperty('--warning', '#d9a043');
    r.setProperty('--shadow', 'none');
    r.setProperty('--shadow-pop', '0 8px 24px rgba(0, 0, 0, 0.45)');
  }}
}};
"#,
        icons = icons::icons_js()
    )
}
