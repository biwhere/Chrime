use crate::config;
use crate::pages::{icons, shared_ipc_js, shared_page_css};

pub fn render_flags_html(theme: &str) -> String {
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Flags</title>
<style>{css}</style>
</head>
<body>
<div class="topbar">
  <div class="topbar-title">{ico_flask}<span>Flags</span></div>
  <div class="search-box">{ico_search}<input id="search" placeholder="Search experiments"></div>
</div>
<div class="container">
  <div class="card" style="padding:12px 20px;border-left:2px solid var(--accent);font-size:13px;color:var(--text-secondary)">
    Experimental features may change without notice
  </div>
  <div class="card" id="flagsList"></div>
</div>
<script>
{ipc}
const META = {{
  'tab-groups': ['Tab Groups', 'Organize open tabs into colored groups'],
  'adblock-cosmetic': ['AdBlock Cosmetic Filter', 'Hide empty containers left by blocked ads'],
  'force-dark-web': ['Auto Dark Mode', 'Apply a dark filter on bright websites'],
  'smooth-scroll': ['Smooth Scrolling', 'Enable smoother page scrolling'],
  'https-upgrades': ['HTTPS Upgrades', 'Upgrade HTTP requests to HTTPS when supported'],
  'quic-protocol': ['QUIC / HTTP3', 'Enable next-generation transport protocol'],
  'gpu-rasterization': ['GPU Rasterization', 'Use hardware Direct2D + WebView2 GPU compositing'],
  'memory-saver': ['Memory Saver', 'Mark inactive tabs to conserve memory']
}};
let flags = {{}};
function render() {{
  const q = document.getElementById('search').value.toLowerCase();
  const keys = Object.keys(flags).filter(k => (k + ' ' + (META[k]?.[0] || '')).toLowerCase().includes(q));
  document.getElementById('flagsList').innerHTML = keys.map(k => `
    <div class="row">
      <div class="row-main">
        <div class="row-title">${{esc(META[k]?.[0] || k)}} <span class="badge">#${{esc(k)}}</span></div>
        <div class="row-sub">${{esc(META[k]?.[1] || 'Experimental Chrime flag')}}</div>
      </div>
      <button class="toggle ${{flags[k]?'on':''}}" onclick="send({{cmd:'settings_flag_toggle',key:'${{esc(k)}}',value:${{!flags[k]}}}} )"></button>
    </div>
  `).join('');
}}
document.getElementById('search').oninput = render;
window.__onPageData = (data) => {{ flags = data.flags || {{}}; render(); }};
send({{ cmd: 'request_page_data', page: 'flags' }});
</script>
</body>
</html>"#,
        css = shared_page_css(theme),
        ipc = shared_ipc_js(),
        ico_flask = icons::svg("flask"),
        ico_search = icons::svg("search"),
    )
}

pub fn render_version_html(theme: &str) -> String {
    let data_dir = config::user_data_dir().to_string_lossy().to_string();
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>About Chrime</title>
<style>{css}</style>
</head>
<body>
<div class="topbar"><div class="topbar-title">{ico_info}<span>About Chrime</span></div></div>
<div class="container">
  <div class="card">
    <div class="row"><div class="row-main"><div class="row-title">Chrime V2</div><div class="row-sub mono" id="verStr">{ver}</div></div></div>
    <div class="row"><div class="row-main"><div class="row-title">Chromium Runtime</div><div class="row-sub mono" id="engVer">Loading...</div></div></div>
    <div class="row"><div class="row-main"><div class="row-title">Browser Chrome UI</div><div class="row-sub">Native Rust Win32 + Direct2D / DirectWrite / WIC (zero WebView UI overhead)</div></div></div>
    <div class="row"><div class="row-main"><div class="row-title">Design Direction</div><div class="row-sub">Graphite &amp; Forged Copper</div></div></div>
    <div class="row"><div class="row-main"><div class="row-title">User Data Directory</div><div class="row-sub mono">{data_dir}</div></div></div>
    <div class="row"><div class="row-main"><div class="row-title">Internal URLs</div><div class="row-sub mono">chrime://newtab  chrime://history  chrime://bookmarks  chrime://reading  chrime://downloads  chrime://settings  chrime://extensions  chrime://passwords  chrime://tasks  chrime://flags  chrime://help  chrime://version</div></div></div>
  </div>
</div>
<script>
{ipc}
window.__onPageData = (data) => {{
  if (data.engine_version) document.getElementById('engVer').textContent = 'WebView2 Chromium ' + data.engine_version;
}};
send({{ cmd: 'request_page_data', page: 'version' }});
</script>
</body>
</html>"#,
        css = shared_page_css(theme),
        ipc = shared_ipc_js(),
        ico_info = icons::svg("info"),
        ver = format!("{} v{}", config::APP_NAME, config::APP_VERSION),
        data_dir = data_dir.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;"),
    )
}

pub fn render_help_html(theme: &str) -> String {
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Keyboard shortcuts</title>
<style>{css}</style>
</head>
<body>
<div class="topbar"><div class="topbar-title">{ico_help}<span>Keyboard shortcuts</span></div></div>
<div class="container">
  <div class="card">
    <div class="card-header"><span>Navigation and tabs</span></div>
    <div class="row"><div class="row-main">New tab</div><kbd>Ctrl+T</kbd></div>
    <div class="row"><div class="row-main">Close tab</div><kbd>Ctrl+W</kbd></div>
    <div class="row"><div class="row-main">Reopen closed tab</div><kbd>Ctrl+Shift+T</kbd></div>
    <div class="row"><div class="row-main">New window</div><kbd>Ctrl+N</kbd></div>
    <div class="row"><div class="row-main">New Incognito window</div><kbd>Ctrl+Shift+N</kbd></div>
    <div class="row"><div class="row-main">Search open tabs</div><kbd>Ctrl+Shift+A</kbd></div>
    <div class="row"><div class="row-main">Focus omnibox</div><kbd>Ctrl+L</kbd></div>
    <div class="row"><div class="row-main">Next / previous tab</div><kbd>Ctrl+Tab / Ctrl+Shift+Tab</kbd></div>
    <div class="row"><div class="row-main">Switch to tab 1–9</div><kbd>Ctrl+1..9</kbd></div>
    <div class="row"><div class="row-main">Back / forward</div><kbd>Alt+Left / Alt+Right</kbd></div>
    <div class="row"><div class="row-main">Reload / hard reload</div><kbd>Ctrl+R / Ctrl+Shift+R</kbd></div>
  </div>
  <div class="card">
    <div class="card-header"><span>Browser tools</span></div>
    <div class="row"><div class="row-main">Bookmark this tab</div><kbd>Ctrl+D</kbd></div>
    <div class="row"><div class="row-main">Toggle bookmarks bar</div><kbd>Ctrl+Shift+B</kbd></div>
    <div class="row"><div class="row-main">History</div><kbd>Ctrl+H</kbd></div>
    <div class="row"><div class="row-main">Downloads</div><kbd>Ctrl+J</kbd></div>
    <div class="row"><div class="row-main">Bookmarks manager</div><kbd>Ctrl+Shift+O</kbd></div>
    <div class="row"><div class="row-main">Find in page</div><kbd>Ctrl+F</kbd></div>
    <div class="row"><div class="row-main">Task manager</div><kbd>Shift+Esc</kbd></div>
    <div class="row"><div class="row-main">Zoom</div><kbd>Ctrl++ / Ctrl+- / Ctrl+0</kbd></div>
    <div class="row"><div class="row-main">Print</div><kbd>Ctrl+P</kbd></div>
    <div class="row"><div class="row-main">Fullscreen</div><kbd>F11</kbd></div>
    <div class="row"><div class="row-main">DevTools</div><kbd>F12</kbd></div>
    <div class="row"><div class="row-main">View page source</div><kbd>Ctrl+U</kbd></div>
  </div>
</div>
</body>
</html>"#,
        css = shared_page_css(theme),
        ico_help = icons::svg("help"),
    )
}

pub fn render_incognito_html() -> String {
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>New Incognito Tab</title>
<style>
* {{ box-sizing: border-box; margin: 0; padding: 0; }}
body {{
  background: #101012; color: #ededed; min-height: 100vh;
  font-family: 'Inter', 'Segoe UI Variable Text', 'Segoe UI', system-ui, sans-serif;
  display: flex; flex-direction: column; align-items: center; justify-content: center;
  padding: 48px 24px; -webkit-font-smoothing: antialiased;
}}
.ico {{ width: 28px; height: 28px; fill: none; stroke: #b4b8c2; stroke-width: 1.5; stroke-linecap: round; stroke-linejoin: round; }}
.mark {{ width: 56px; height: 56px; border-radius: 14px; background: #18181b; border: 1px solid rgba(237,237,237,0.10); display: flex; align-items: center; justify-content: center; margin-bottom: 24px; }}
.wrap {{ max-width: 600px; text-align: center; display: flex; flex-direction: column; align-items: center; }}
h1 {{ font-size: 24px; font-weight: 500; margin-bottom: 12px; letter-spacing: -0.01em; }}
p {{ color: #a1a1a6; line-height: 1.6; font-size: 14px; margin-bottom: 32px; max-width: 500px; }}
.cols {{ width: 100%; display: grid; grid-template-columns: 1fr 1fr; gap: 16px; text-align: left; }}
.box {{ background: #18181b; border: 1px solid rgba(237,237,237,0.08); border-radius: 12px; padding: 20px; }}
.box h3 {{ color: #ededed; font-size: 13px; font-weight: 500; margin-bottom: 10px; }}
.box ul {{ padding-left: 16px; line-height: 1.9; font-size: 13px; color: #a1a1a6; }}
</style>
</head>
<body>
<div class="wrap">
  <div class="mark">{ico_incog}</div>
  <h1>Incognito mode</h1>
  <p>This window runs inside a native Chromium InPrivate profile. Once all Incognito windows close, history, cookies, and site data from this session are discarded.</p>
  <div class="cols">
    <div class="box">
      <h3>Chrime won't save</h3>
      <ul>
        <li>Your browsing history</li>
        <li>Cookies and site data</li>
        <li>Information entered in forms</li>
      </ul>
    </div>
    <div class="box">
      <h3>Activity might still be visible to</h3>
      <ul>
        <li>Websites you visit</li>
        <li>Your internet service provider</li>
        <li>Your network administrator</li>
      </ul>
    </div>
  </div>
</div>
</body>
</html>"#,
        ico_incog = icons::svg("incognito")
    )
}

pub fn render_reading_html(theme: &str) -> String {
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Reading list</title>
<style>{css}</style>
</head>
<body>
<div class="topbar">
  <div class="topbar-title">{ico_book}<span>Reading list</span></div>
  <div class="search-box">{ico_search}<input id="search" placeholder="Search reading list"></div>
</div>
<div class="container" id="list"></div>
<script>
{ipc}
let items = [];
function render() {{
  const q = document.getElementById('search').value.toLowerCase();
  const f = items.filter(r => (r.title + ' ' + r.url).toLowerCase().includes(q));
  if (!f.length) {{
    document.getElementById('list').innerHTML = `<div class="card"><div class="empty">${{ICONS.bookOpen}}<span>No saved pages yet</span></div></div>`;
    return;
  }}
  document.getElementById('list').innerHTML = `<div class="card">` + f.map(r => `
    <div class="row">
      <span class="ico-box" style="color:${{r.read ? 'var(--positive)' : 'var(--text-muted)'}}">${{r.read ? ICONS.check : ICONS.bookOpen}}</span>
      <div class="row-main" style="cursor:pointer" onclick="send({{cmd:'navigate',url:'${{esc(r.url)}}'}})">
        <div class="row-title">${{esc(r.title || r.url)}}</div>
        <div class="row-sub">${{esc(r.url)}}</div>
      </div>
      <button class="btn" onclick="send({{cmd:'reading_list_toggle_read',id:'${{esc(r.id)}}'}})">${{r.read ? 'Mark unread' : 'Mark read'}}</button>
      <button class="btn-icon" title="Remove" onclick="send({{cmd:'reading_list_delete',id:'${{esc(r.id)}}'}})">${{ICONS.x}}</button>
    </div>
  `).join('') + `</div>`;
}}
document.getElementById('search').oninput = render;
window.__onPageData = (data) => {{ items = data.reading_list || []; render(); }};
send({{ cmd: 'request_page_data', page: 'reading' }});
</script>
</body>
</html>"#,
        css = shared_page_css(theme),
        ipc = shared_ipc_js(),
        ico_book = icons::svg("bookOpen"),
        ico_search = icons::svg("search"),
    )
}

pub fn render_tasks_html(theme: &str) -> String {
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Task Manager</title>
<style>{css}
table {{ width: 100%; border-collapse: collapse; font-size: 13px; }}
th, td {{ text-align: left; padding: 10px 16px; border-bottom: 1px solid var(--border); }}
th {{ font-weight: 500; color: var(--text-muted); font-size: 12px; }}
tr:last-child td {{ border-bottom: none; }}
tr:hover td {{ background: var(--bg-raised); }}
.num {{ font-family: var(--font-mono); font-variant-numeric: tabular-nums; text-align: right; }}
</style>
</head>
<body>
<div class="topbar">
  <div class="topbar-title">{ico_term}<span>Task Manager</span></div>
  <div class="topbar-spacer"></div>
  <button class="btn" onclick="send({{cmd:'request_page_data',page:'tasks'}})">Refresh</button>
</div>
<div class="container">
  <div class="card">
    <div class="card-header"><span>Open Tabs</span><span class="mono" id="tabCount">0</span></div>
    <table>
      <thead>
        <tr>
          <th>Tab</th>
          <th>Status</th>
          <th class="num">Blocked</th>
          <th class="num">Zoom</th>
          <th class="num">Action</th>
        </tr>
      </thead>
      <tbody id="rows"></tbody>
    </table>
  </div>

  <div class="card">
    <div class="card-header"><span>Chromium &amp; Browser OS Processes</span><span class="mono" id="procTotal">0 MB</span></div>
    <table>
      <thead>
        <tr>
          <th>Process</th>
          <th class="num">PID</th>
          <th class="num">Memory</th>
        </tr>
      </thead>
      <tbody id="procs"></tbody>
    </table>
  </div>
</div>
<script>
{ipc}
window.__onPageData = (data) => {{
  const tabs = data.tabs || [];
  document.getElementById('tabCount').textContent = tabs.length;
  document.getElementById('rows').innerHTML = tabs.map(t => `
    <tr>
      <td style="max-width:380px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap">
        <div style="font-weight:500">${{esc(t.title || 'Tab')}}</div>
        <div style="font-size:11px;color:var(--text-muted)">${{esc(t.display_url || t.url)}}</div>
      </td>
      <td class="mono" style="font-size:12px;color:var(--text-secondary)">${{t.is_loading ? 'Loading' : t.is_audible ? (t.is_muted ? 'Muted' : 'Audio') : t.is_pinned ? 'Pinned' : 'Active'}}</td>
      <td class="num">${{t.blocked_count || 0}}</td>
      <td class="num">${{Math.round((t.zoom_factor || 1) * 100)}}%</td>
      <td class="num">
        <button class="btn" style="height:26px;padding:0 10px;font-size:12px" onclick="send({{cmd:'tab_activate',id:'${{esc(t.id)}}'}})">Focus</button>
        <button class="btn btn-danger" style="height:26px;padding:0 10px;font-size:12px" onclick="send({{cmd:'tab_close',id:'${{esc(t.id)}}'}});setTimeout(()=>send({{cmd:'request_page_data',page:'tasks'}}),150)">End</button>
      </td>
    </tr>
  `).join('');

  const procs = data.processes || [];
  let sumKb = 0;
  procs.forEach(p => sumKb += (p.memory_kb || 0));
  document.getElementById('procTotal').textContent = (sumKb / 1024).toFixed(1) + ' MB';
  document.getElementById('procs').innerHTML = procs.map(p => `
    <tr>
      <td style="font-weight:500">${{esc(p.kind)}}</td>
      <td class="num">${{p.pid}}</td>
      <td class="num">${{((p.memory_kb || 0) / 1024).toFixed(1)}} MB</td>
    </tr>
  `).join('');
}};
send({{ cmd: 'request_page_data', page: 'tasks' }});
</script>
</body>
</html>"#,
        css = shared_page_css(theme),
        ipc = shared_ipc_js(),
        ico_term = icons::svg("sliders"),
    )
}
