use crate::pages::icons;

pub fn render_html(theme: &str, is_incognito: bool) -> String {
    let vars = if theme == "light" && !is_incognito {
        r#"--bg: #f7f6f3; --card: #ffffff; --raised: #efede8; --hover: #e8e5df; --border: rgba(23,23,23,0.08); --text: #171717; --muted: #6e6e73; --accent: #b45309; --positive: #16a34a;"#
    } else if is_incognito {
        r#"--bg: #151517; --card: #1b1b1f; --raised: #222226; --hover: #28282d; --border: rgba(237,237,237,0.08); --text: #ededed; --muted: #7f838d; --accent: #b4b8c2; --positive: #4cc38a;"#
    } else {
        r#"--bg: #19191b; --card: #141415; --raised: #232325; --hover: #2a2a2e; --border: rgba(237,237,237,0.08); --text: #ededed; --muted: #7c7c83; --accent: #e08b3e; --positive: #4cc38a;"#
    };

    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Side Panel</title>
<style>
:root {{
  {vars}
  --font-sans: 'Inter', 'Segoe UI Variable Text', 'Segoe UI', system-ui, sans-serif;
}}
* {{ box-sizing: border-box; margin: 0; padding: 0; }}
html, body {{
  width: 100%; height: 100%; overflow: hidden; background: var(--bg); color: var(--text);
  font-family: var(--font-sans); font-size: 13px; border-left: 1px solid var(--border);
  display: flex; flex-direction: column;
}}
.ico {{ width: 16px; height: 16px; fill: none; stroke: currentColor; stroke-width: 1.6; stroke-linecap: round; stroke-linejoin: round; flex-shrink: 0; display: block; }}
.hdr {{ height: 44px; padding: 0 10px 0 12px; border-bottom: 1px solid var(--border); display: flex; align-items: center; gap: 6px; }}
.hdr select {{ flex: 1; height: 28px; background: var(--raised); border: 1px solid var(--border); border-radius: 6px; padding: 0 8px; color: var(--text); font-size: 12.5px; font-weight: 500; outline: none; cursor: pointer; }}
.btn-ico {{ width: 28px; height: 28px; border-radius: 6px; border: none; background: transparent; color: var(--muted); cursor: pointer; display: flex; align-items: center; justify-content: center; }}
.btn-ico:hover {{ background: var(--hover); color: var(--text); }}
.search-wrap {{ padding: 10px 12px; border-bottom: 1px solid var(--border); }}
.search-wrap input {{ width: 100%; height: 32px; background: var(--card); border: 1px solid var(--border); border-radius: 8px; padding: 0 10px; color: var(--text); font-size: 12.5px; outline: none; }}
.search-wrap input:focus {{ border-color: var(--accent); }}
.list {{ flex: 1; overflow-y: auto; padding: 8px; }}
.item {{ display: flex; align-items: center; gap: 10px; padding: 8px; border-radius: 8px; cursor: pointer; }}
.item:hover {{ background: var(--hover); }}
.icow {{ width: 18px; height: 18px; display: flex; align-items: center; justify-content: center; color: var(--muted); flex-shrink: 0; }}
.icow img {{ width: 15px; height: 15px; border-radius: 3px; object-fit: contain; }}
.main {{ flex: 1; min-width: 0; }}
.title {{ font-size: 13px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }}
.sub {{ font-size: 11px; color: var(--muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }}
.foot {{ padding: 10px 12px; border-top: 1px solid var(--border); display: flex; gap: 8px; }}
.btn {{ flex: 1; height: 30px; border-radius: 6px; border: 1px solid var(--border); background: var(--raised); color: var(--text); cursor: pointer; font-size: 12px; font-weight: 500; }}
.btn:hover {{ background: var(--hover); }}
.empty {{ padding: 40px 16px; text-align: center; color: var(--muted); font-size: 12.5px; }}
</style>
</head>
<body>
<div class="hdr">
  <select id="modeSel" onchange="switchMode(this.value)">
    <option value="bookmarks">Bookmarks</option>
    <option value="reading">Reading list</option>
    <option value="history">History</option>
  </select>
  <button class="btn-ico" title="Close side panel" onclick="send({{cmd:'side_panel_toggle',mode:'none'}})">{ico_x}</button>
</div>
<div class="search-wrap"><input id="q" placeholder="Filter items" oninput="render()"></div>
<div class="list" id="list"></div>
<div class="foot" id="foot"></div>
<script>
{icons_js}
const send = (obj) => {{ try {{ window.chrome && window.chrome.webview && window.chrome.webview.postMessage(JSON.stringify(obj)); }} catch (_) {{}} }};
const esc = (s) => String(s ?? '').replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;').replace(/"/g,'&quot;');
let mode = 'bookmarks';
let state = {{ bookmarks: [], reading_list: [], history: [] }};
function switchMode(m) {{ mode = m; send({{ cmd: 'side_panel_toggle', mode: m }}); render(); }}
function render() {{
  document.getElementById('modeSel').value = mode;
  const q = document.getElementById('q').value.toLowerCase();
  const listEl = document.getElementById('list');
  const footEl = document.getElementById('foot');
  if (mode === 'bookmarks') {{
    const items = (state.bookmarks || []).filter(b => (b.title + ' ' + b.url).toLowerCase().includes(q));
    listEl.innerHTML = items.length ? items.map(b => `
      <div class="item" onclick="send({{cmd:'navigate',url:'${{esc(b.url)}}'}})">
        <span class="icow">${{ICONS.globe}}</span>
        <div class="main"><div class="title">${{esc(b.title)}}</div><div class="sub">${{esc(b.url)}}</div></div>
      </div>`).join('') : `<div class="empty">No bookmarks yet</div>`;
    footEl.innerHTML = `<button class="btn" onclick="send({{cmd:'tab_new',url:'chrime://bookmarks'}})">Manage bookmarks</button>`;
  }} else if (mode === 'reading') {{
    const items = (state.reading_list || []).filter(r => (r.title + ' ' + r.url).toLowerCase().includes(q));
    listEl.innerHTML = items.length ? items.map(r => `
      <div class="item" onclick="send({{cmd:'navigate',url:'${{esc(r.url)}}'}})">
        <span class="icow" style="color:${{r.read ? 'var(--positive)' : 'var(--muted)'}}">${{r.read ? ICONS.check : ICONS.bookOpen}}</span>
        <div class="main"><div class="title">${{esc(r.title)}}</div><div class="sub">${{esc(r.url)}}</div></div>
        <button class="btn-ico" title="Remove" onclick="event.stopPropagation();send({{cmd:'reading_list_delete',id:'${{esc(r.id)}}'}})">${{ICONS.x}}</button>
      </div>`).join('') : `<div class="empty">Reading list is empty</div>`;
    footEl.innerHTML = `<button class="btn" onclick="send({{cmd:'reading_list_add_current'}})">Add current tab</button>`;
  }} else {{
    const items = (state.history || []).slice(0, 60).filter(h => (h.title + ' ' + h.url).toLowerCase().includes(q));
    listEl.innerHTML = items.length ? items.map(h => `
      <div class="item" onclick="send({{cmd:'navigate',url:'${{esc(h.url)}}'}})">
        <span class="icow">${{ICONS.history}}</span>
        <div class="main"><div class="title">${{esc(h.title || h.url)}}</div><div class="sub">${{esc(h.url)}}</div></div>
      </div>`).join('') : `<div class="empty">No history yet</div>`;
    footEl.innerHTML = `<button class="btn" onclick="send({{cmd:'tab_new',url:'chrime://history'}})">Open full history</button>`;
  }}
}}
window.__setTheme = (theme, isIncog) => {{
  const r = document.documentElement.style;
  if (isIncog) {{
    r.setProperty('--bg', '#151517'); r.setProperty('--card', '#1b1b1f'); r.setProperty('--raised', '#222226');
    r.setProperty('--hover', '#28282d'); r.setProperty('--border', 'rgba(237,237,237,0.08)');
    r.setProperty('--text', '#ededed'); r.setProperty('--muted', '#7f838d'); r.setProperty('--accent', '#b4b8c2');
  }} else if (theme === 'light') {{
    r.setProperty('--bg', '#f7f6f3'); r.setProperty('--card', '#ffffff'); r.setProperty('--raised', '#efede8');
    r.setProperty('--hover', '#e8e5df'); r.setProperty('--border', 'rgba(23,23,23,0.08)');
    r.setProperty('--text', '#171717'); r.setProperty('--muted', '#6e6e73'); r.setProperty('--accent', '#b45309');
  }} else {{
    r.setProperty('--bg', '#19191b'); r.setProperty('--card', '#141415'); r.setProperty('--raised', '#232325');
    r.setProperty('--hover', '#2a2a2e'); r.setProperty('--border', 'rgba(237,237,237,0.08)');
    r.setProperty('--text', '#ededed'); r.setProperty('--muted', '#7c7c83'); r.setProperty('--accent', '#e08b3e');
  }}
}};
window.__applySidePanel = (data) => {{ state = data; if (data.mode && data.mode !== 'none') mode = data.mode; render(); }};
send({{ cmd: 'request_page_data', page: 'sidepanel' }});
</script>
</body>
</html>"#,
        vars = vars,
        ico_x = icons::svg("x"),
        icons_js = icons::icons_js(),
    )
}
