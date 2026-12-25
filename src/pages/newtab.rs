use crate::pages::{base_vars, icons, shared_ipc_js};

pub fn render_html(theme: &str) -> String {
    format!(
        r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>New Tab</title>
<style>
{vars}
* {{ box-sizing: border-box; margin: 0; padding: 0; }}
html, body {{
  width: 100%; min-height: 100vh;
  font-family: var(--font-sans); color: var(--text); background: var(--bg-page);
  display: flex; flex-direction: column; -webkit-font-smoothing: antialiased;
}}
body.wp-graphite {{ background: var(--bg-page); }}
body.wp-deep {{ background: var(--bg-deep); }}
body.wp-warm {{ background: var(--bg-card); }}
body.wp-slate {{ background: var(--bg-page); }}
.ico {{
  width: 16px; height: 16px; fill: none; stroke: currentColor;
  stroke-width: 1.6; stroke-linecap: round; stroke-linejoin: round;
  flex-shrink: 0; display: block;
}}
.top-nav {{ display: flex; justify-content: flex-end; align-items: center; gap: 16px; padding: 16px 24px; }}
.top-nav a {{ color: var(--text-secondary); font-size: 13px; text-decoration: none; cursor: pointer; }}
.top-nav a:hover {{ color: var(--text); text-decoration: underline; }}
.apps-btn {{
  width: 32px; height: 32px; border-radius: 50%; border: none; background: transparent;
  color: var(--text-secondary); display: inline-flex; align-items: center; justify-content: center; cursor: pointer;
}}
.apps-btn:hover {{ background: var(--bg-raised); color: var(--text); }}
.main {{ flex: 1; display: flex; flex-direction: column; align-items: center; padding: 14vh 24px 80px; }}
.brand-row {{ display: flex; align-items: center; gap: 14px; margin-bottom: 32px; user-select: none; }}
.brand-mark {{ width: 48px; height: 48px; color: var(--text); }}
.brand-name {{ font-size: 48px; font-weight: 500; letter-spacing: -0.03em; color: var(--text); line-height: 1; }}
.search-wrap {{
  width: 600px; max-width: 100%; height: 48px; background: var(--bg-card);
  border: 1px solid var(--border-strong); border-radius: 24px;
  display: flex; align-items: center; gap: 12px; padding: 0 14px 0 20px;
  margin-bottom: 32px; box-shadow: var(--shadow);
}}
.search-wrap .ico {{ color: var(--text-muted); }}
.search-wrap:focus-within {{ border-color: var(--accent); background: var(--bg-raised); }}
.search-wrap input {{ flex: 1; background: transparent; border: none; outline: none; color: var(--text); font-size: 14px; }}
.search-wrap input::placeholder {{ color: var(--text-muted); }}
.search-go {{
  width: 30px; height: 30px; border-radius: 50%; border: none; background: transparent;
  color: var(--text-muted); display: flex; align-items: center; justify-content: center; cursor: pointer;
}}
.search-go:hover {{ background: var(--bg-hover); color: var(--text); }}
.shortcuts {{ display: flex; flex-wrap: wrap; justify-content: center; gap: 8px; width: 600px; max-width: 100%; }}
.sc {{
  position: relative; width: 104px; display: flex; flex-direction: column; align-items: center; gap: 10px;
  padding: 12px 8px; border-radius: 12px; cursor: pointer;
}}
.sc:hover {{ background: var(--bg-raised); }}
.sc-tile {{
  width: 48px; height: 48px; border-radius: 50%; background: var(--bg-card);
  border: 1px solid var(--border); display: flex; align-items: center; justify-content: center;
  font-family: var(--font-mono); font-size: 16px; font-weight: 500; color: var(--text); overflow: hidden;
}}
.sc-tile img {{ width: 22px; height: 22px; object-fit: contain; display: block; }}
.sc-title {{ font-size: 12px; color: var(--text-secondary); max-width: 92px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }}
.sc-del {{
  position: absolute; top: 4px; right: 4px; width: 20px; height: 20px; border-radius: 50%;
  border: 1px solid var(--border); background: var(--bg-card); color: var(--text-muted);
  cursor: pointer; display: none; align-items: center; justify-content: center;
}}
.sc-del .ico {{ width: 12px; height: 12px; }}
.sc:hover .sc-del {{ display: flex; }}
.sc-del:hover {{ color: var(--text); background: var(--bg-hover); }}
.shield-status {{
  position: fixed; left: 20px; bottom: 20px; display: inline-flex; align-items: center; gap: 8px;
  font-size: 12px; color: var(--text-muted); font-variant-numeric: tabular-nums;
}}
.shield-status .dot {{ width: 6px; height: 6px; border-radius: 50%; background: var(--positive); }}
.shield-status .dot.off {{ background: var(--text-muted); }}
.cust-btn {{
  position: fixed; right: 20px; bottom: 16px; height: 32px; padding: 0 14px; border-radius: 16px;
  border: 1px solid var(--border-strong); background: var(--bg-card); color: var(--text-secondary);
  display: inline-flex; align-items: center; gap: 7px; cursor: pointer; font-size: 12px; font-weight: 500;
}}
.cust-btn .ico {{ width: 14px; height: 14px; }}
.cust-btn:hover {{ background: var(--bg-raised); color: var(--text); }}
.drawer {{
  position: fixed; right: 20px; bottom: 56px; width: 260px; background: var(--bg-card);
  border: 1px solid var(--border-strong); border-radius: 12px; padding: 16px;
  box-shadow: var(--shadow-pop); display: none;
}}
.drawer.open {{ display: block; }}
.drawer h4 {{ font-size: 12px; font-weight: 500; color: var(--text-muted); margin-bottom: 8px; }}
.wp-grid {{ display: grid; grid-template-columns: repeat(4, 1fr); gap: 8px; margin-bottom: 16px; }}
.wp-swatch {{ height: 30px; border-radius: 6px; cursor: pointer; border: 1px solid var(--border-strong); }}
.wp-swatch.active {{ border: 2px solid var(--accent); }}
.row-btns {{ display: flex; gap: 8px; }}
.btn {{
  flex: 1; height: 32px; padding: 0 12px; border-radius: 8px; border: 1px solid var(--border);
  background: var(--bg-raised); color: var(--text); cursor: pointer; font-size: 12px; font-weight: 500;
}}
.btn:hover {{ background: var(--bg-hover); }}
.btn-p {{ background: var(--text); color: var(--bg-page); border-color: transparent; }}
.modal-bg {{ position: fixed; inset: 0; background: rgba(0, 0, 0, 0.55); display: none; align-items: center; justify-content: center; }}
.modal-bg.open {{ display: flex; }}
.modal {{ width: 380px; background: var(--bg-card); border: 1px solid var(--border-strong); border-radius: 14px; padding: 24px; box-shadow: var(--shadow-pop); }}
.modal h3 {{ margin-bottom: 16px; font-size: 15px; font-weight: 500; }}
.modal label {{ display: block; font-size: 12px; color: var(--text-secondary); margin: 12px 0 4px; }}
.modal input {{ width: 100%; height: 36px; background: var(--bg-input); border: 1px solid var(--border); border-radius: 8px; padding: 0 12px; color: var(--text); outline: none; font-size: 13px; }}
.modal input:focus {{ border-color: var(--accent); }}
.modal-actions {{ display: flex; justify-content: flex-end; gap: 8px; margin-top: 20px; }}
</style>
</head>
<body class="wp-graphite">

<nav class="top-nav">
  <a onclick="send({{cmd:'navigate',url:'chrime://bookmarks'}})">Bookmarks</a>
  <a onclick="send({{cmd:'navigate',url:'chrime://history'}})">History</a>
  <a onclick="send({{cmd:'navigate',url:'chrime://downloads'}})">Downloads</a>
  <button class="apps-btn" title="Extensions" onclick="send({{cmd:'navigate',url:'chrime://extensions'}})">{ico_ext}</button>
</nav>

<main class="main">
  <div class="brand-row">
    <svg class="brand-mark" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round">
      <path d="M21 12a9 9 0 1 1-3.1-6.8"/>
      <circle cx="12" cy="12" r="3.4" fill="var(--accent)" stroke="none"/>
    </svg>
    <span class="brand-name">Chrime</span>
  </div>

  <div class="search-wrap">
    {ico_search}
    <input id="q" type="text" placeholder="Search Google or type a URL" autofocus>
    <button class="search-go" title="Search" onclick="submitSearch()">{ico_go}</button>
  </div>

  <div class="shortcuts" id="shortcuts"></div>
</main>

<div class="shield-status" id="stats"></div>
<button class="cust-btn" id="btnCust">{ico_sliders}<span>Customize Chrime</span></button>

<div class="drawer" id="drawer">
  <h4>Surface</h4>
  <div class="wp-grid">
    <div class="wp-swatch" style="background:var(--bg-page)" data-wp="graphite" title="Default"></div>
    <div class="wp-swatch" style="background:var(--bg-deep)" data-wp="deep" title="Deep"></div>
    <div class="wp-swatch" style="background:var(--bg-card)" data-wp="warm" title="Raised"></div>
    <div class="wp-swatch" style="background:var(--bg-page)" data-wp="slate" title="Clean"></div>
  </div>
  <h4>Theme</h4>
  <div class="row-btns">
    <button class="btn" onclick="send({{cmd:'settings_update',patch:{{theme:'dark'}}}})">Dark</button>
    <button class="btn" onclick="send({{cmd:'settings_update',patch:{{theme:'light'}}}})">Light</button>
  </div>
</div>

<div class="modal-bg" id="addModal">
  <div class="modal">
    <h3>Add shortcut</h3>
    <label>Name</label>
    <input id="scTitle" placeholder="Rust Docs">
    <label>URL</label>
    <input id="scUrl" placeholder="https://doc.rust-lang.org">
    <div class="modal-actions">
      <button class="btn" style="flex:0" onclick="closeAdd()">Cancel</button>
      <button class="btn btn-p" style="flex:0" onclick="saveAdd()">Save</button>
    </div>
  </div>
</div>

<script>
{ipc}
function submitSearch() {{
  const v = document.getElementById('q').value.trim();
  if (v) send({{ cmd: 'navigate', url: v }});
}}
document.getElementById('q').addEventListener('keydown', (e) => {{
  if (e.key === 'Enter') submitSearch();
}});
document.getElementById('btnCust').onclick = () => document.getElementById('drawer').classList.toggle('open');
document.querySelectorAll('.wp-swatch').forEach(sw => {{
  sw.onclick = () => {{
    send({{ cmd: 'settings_update', patch: {{ ntp_wallpaper: sw.dataset.wp }} }});
    applyWp(sw.dataset.wp);
  }};
}});
function applyWp(wp) {{
  const ok = ['graphite','deep','warm','slate'].includes(wp) ? wp : 'graphite';
  document.body.className = 'wp-' + ok;
  document.querySelectorAll('.wp-swatch').forEach(s => s.classList.toggle('active', s.dataset.wp === ok));
}}
function openAdd() {{ document.getElementById('addModal').classList.add('open'); document.getElementById('scTitle').focus(); }}
function closeAdd() {{ document.getElementById('addModal').classList.remove('open'); }}
function saveAdd() {{
  const title = document.getElementById('scTitle').value.trim();
  let url = document.getElementById('scUrl').value.trim();
  if (!url) return;
  if (!url.startsWith('http://') && !url.startsWith('https://')) url = 'https://' + url;
  send({{ cmd: 'shortcut_add', title: title || url, url, color: '#2a2a2e' }});
  document.getElementById('scTitle').value = '';
  document.getElementById('scUrl').value = '';
  closeAdd();
}}
window.__onPageData = (data) => {{
  applyWp(data.ntp_wallpaper || 'graphite');
  document.getElementById('q').placeholder = 'Search ' + (data.search_engine_name || 'Google') + ' or type a URL';
  const manual = data.shortcuts || [];
  const autoList = data.most_visited || [];
  let html = manual.map(sc => `
    <div class="sc" onclick="send({{cmd:'navigate',url:'${{esc(sc.url)}}'}})">
      <button class="sc-del" title="Remove" onclick="event.stopPropagation();send({{cmd:'shortcut_delete',id:'${{esc(sc.id)}}'}})">${{ICONS.x}}</button>
      <div class="sc-tile">${{esc((sc.title || '?').slice(0, 1).toUpperCase())}}</div>
      <div class="sc-title">${{esc(sc.title)}}</div>
    </div>
  `).join('');
  html += autoList.map(mv => `
    <div class="sc" title="${{esc(mv.url)}}" onclick="send({{cmd:'navigate',url:'${{esc(mv.url)}}'}})">
      <div class="sc-tile">${{mv.favicon && mv.favicon.startsWith('http') ? `<img src="${{esc(mv.favicon)}}" onerror="this.outerHTML='${{esc((mv.title || '?').slice(0, 1).toUpperCase())}}'">` : esc((mv.title || '?').slice(0, 1).toUpperCase())}}</div>
      <div class="sc-title">${{esc(mv.title)}}</div>
    </div>
  `).join('');
  html += `<div class="sc" onclick="openAdd()">
    <div class="sc-tile">${{ICONS.plus}}</div>
    <div class="sc-title">Add shortcut</div>
  </div>`;
  document.getElementById('shortcuts').innerHTML = html;
  const shieldOn = !!data.adblock_enabled;
  document.getElementById('stats').innerHTML = `<span class="dot ${{shieldOn ? '' : 'off'}}"></span><span>Shield ${{shieldOn ? 'on' : 'off'}}</span>`;
}};
send({{ cmd: 'request_page_data', page: 'newtab' }});
</script>
</body>
</html>"##,
        vars = base_vars(theme),
        ipc = shared_ipc_js(),
        ico_ext = icons::svg("puzzle"),
        ico_search = icons::svg("search"),
        ico_go = icons::svg("arrowRight"),
        ico_sliders = icons::svg("sliders"),
    )
}
