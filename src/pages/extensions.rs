use crate::pages::{icons, shared_ipc_js, shared_page_css};

pub fn render_html(theme: &str) -> String {
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Extensions</title>
<style>{css}
.topbar-right {{ display: flex; align-items: center; gap: 10px; font-size: 13px; color: var(--text-secondary); white-space: nowrap; }}
.dev-bar {{ background: var(--bg-card); border-bottom: 1px solid var(--border); padding: 10px 24px; display: flex; align-items: center; gap: 8px; }}
.dev-bar.hidden {{ display: none; }}
.ext-shell {{ display: flex; max-width: 1440px; margin: 0 auto; min-height: calc(100vh - 56px); }}
.ext-sidebar {{ width: 240px; flex-shrink: 0; padding: 16px 12px; border-right: 1px solid var(--border); display: flex; flex-direction: column; gap: 4px; }}
.s-item {{ display: flex; align-items: center; gap: 10px; height: 36px; padding: 0 12px; border-radius: 8px; cursor: pointer; color: var(--text-muted); font-size: 13px; font-weight: 500; }}
.s-item:hover {{ background: var(--bg-raised); color: var(--text); }}
.s-item.active {{ background: var(--accent-soft); color: var(--accent); }}
.store-box {{ margin-top: 20px; padding: 14px; border-radius: 10px; border: 1px solid var(--border); background: var(--bg-card); font-size: 12px; color: var(--text-muted); line-height: 1.5; }}
.store-link {{ display: inline-flex; align-items: center; gap: 6px; margin-top: 8px; color: var(--accent); font-weight: 500; cursor: pointer; font-size: 12px; }}
.store-link:hover {{ text-decoration: underline; }}
.ext-content {{ flex: 1; min-width: 0; padding: 24px; }}
.ext-hdr {{ display: flex; align-items: center; justify-content: space-between; margin-bottom: 16px; gap: 12px; flex-wrap: wrap; }}
.ext-hdr h2 {{ font-size: 15px; font-weight: 500; color: var(--text); }}
.pin-global {{ display: flex; align-items: center; gap: 10px; font-size: 13px; color: var(--text-secondary); }}
.notice {{ margin-bottom: 16px; padding: 10px 14px; border-radius: 8px; border: 1px solid var(--border); background: var(--bg-card); font-size: 13px; color: var(--text-secondary); display: none; align-items: center; justify-content: space-between; }}
.notice.show {{ display: flex; }}
.notice.err {{ border-color: rgba(229, 72, 77, 0.35); color: var(--danger); }}
.notice.ok {{ border-color: rgba(76, 195, 138, 0.35); color: var(--positive); }}
.grid {{ display: grid; grid-template-columns: repeat(auto-fill, minmax(312px, 1fr)); gap: 16px; }}
.ext-card {{ background: var(--bg-card); border: 1px solid var(--border); border-radius: 12px; padding: 20px; display: flex; flex-direction: column; gap: 14px; }}
.ext-card:hover {{ border-color: var(--border-strong); }}
.ext-top {{ display: flex; gap: 12px; align-items: flex-start; flex: 1; }}
.ext-ico {{ width: 36px; height: 36px; border-radius: 8px; background: var(--bg-raised); border: 1px solid var(--border); display: flex; align-items: center; justify-content: center; color: var(--text-secondary); flex-shrink: 0; overflow: hidden; }}
.ext-ico img {{ width: 26px; height: 26px; object-fit: contain; display: block; }}
.ext-meta {{ font-family: var(--font-mono); font-size: 11px; color: var(--text-muted); margin-top: 8px; word-break: break-all; }}
.ext-foot {{ display: flex; align-items: center; justify-content: space-between; gap: 8px; padding-top: 12px; border-top: 1px solid var(--border); }}
.ext-actions {{ display: flex; gap: 6px; align-items: center; }}
.ext-actions .btn {{ height: 28px; padding: 0 10px; font-size: 12px; }}
.ext-foot-right {{ display: flex; align-items: center; gap: 10px; }}
.btn-reload {{ width: 28px; height: 28px; border-radius: 6px; border: 1px solid var(--border); background: transparent; color: var(--text-secondary); display: inline-flex; align-items: center; justify-content: center; cursor: pointer; padding: 0; }}
.btn-reload:hover {{ background: var(--bg-raised); color: var(--text); border-color: var(--border-strong); }}
.detail-row {{ display: flex; justify-content: space-between; align-items: center; padding: 10px 0; border-bottom: 1px solid var(--border); font-size: 13px; gap: 16px; }}
.detail-row:last-child {{ border-bottom: none; }}
</style>
</head>
<body>
<div class="topbar">
  <div class="topbar-title">{ico_ext}<span>Extensions</span></div>
  <div class="search-box">
    {ico_search}
    <input id="search" placeholder="Search extensions">
  </div>
  <div class="topbar-spacer"></div>
  <div class="topbar-right">
    <span>Developer mode</span>
    <button class="toggle" id="devToggle" onclick="toggleDevMode()"></button>
  </div>
</div>
<div class="dev-bar hidden" id="devBar">
  <button class="btn" onclick="send({{cmd:'extension_load_unpacked'}})">{ico_folder}<span>Load unpacked</span></button>
  <button class="btn" onclick="send({{cmd:'extension_update_all'}})">{ico_reload}<span>Update</span></button>
  <button class="btn" onclick="openAdd()">{ico_plus}<span>New userscript</span></button>
</div>
<div class="ext-shell">
  <aside class="ext-sidebar">
    <div class="s-item active">{ico_ext}<span>My extensions</span></div>
    <div class="s-item" onclick="send({{cmd:'navigate',url:'chrime://help'}})">{ico_kbd}<span>Keyboard shortcuts</span></div>
    <div class="store-box">
      <div>Discover extensions and themes on the Chrome Web Store</div>
      <div class="store-link" onclick="send({{cmd:'tab_new',url:'https://chromewebstore.google.com/'}})">{ico_globe}<span>Chrome Web Store</span></div>
    </div>
  </aside>
  <main class="ext-content">
    <div class="notice" id="notice">
      <span id="noticeText"></span>
      <button class="btn-icon" onclick="document.getElementById('notice').classList.remove('show')">{ico_x}</button>
    </div>
    <div class="ext-hdr">
      <h2>All Extensions</h2>
      <div class="pin-global">
        <span>Pin new extensions to toolbar</span>
        <button class="toggle" id="pinNewToggle" onclick="togglePinNew()"></button>
      </div>
    </div>
    <div class="grid" id="grid"></div>
  </main>
</div>
<div class="modal-backdrop" id="addModal">
  <div class="modal" style="width:520px">
    <h3>New userscript or CSS</h3>
    <label>Name</label>
    <input id="exName" class="field-input" placeholder="Custom style">
    <label>Description</label>
    <input id="exDesc" class="field-input" placeholder="What this script does">
    <label>URL match pattern (* for all sites)</label>
    <input id="exMatch" class="field-input mono" value="*">
    <label>JavaScript</label>
    <textarea id="exJs" class="field-input mono" rows="4" placeholder="// JS code"></textarea>
    <label>CSS</label>
    <textarea id="exCss" class="field-input mono" rows="3" placeholder="/* CSS rules */"></textarea>
    <div class="modal-actions">
      <button class="btn" onclick="closeAdd()">Cancel</button>
      <button class="btn btn-accent" onclick="saveExt()">Save</button>
    </div>
  </div>
</div>
<div class="modal-backdrop" id="detailModal">
  <div class="modal" style="width:480px">
    <h3 id="dtName">Extension details</h3>
    <div id="dtBody"></div>
    <div class="modal-actions">
      <button class="btn" onclick="document.getElementById('detailModal').classList.remove('open')">Close</button>
    </div>
  </div>
</div>
<script>
{ipc}
let list = [];
let devMode = true;
let pinNew = false;
function renderExtIcon(icon) {{
  if (icon && (icon.startsWith('data:image/') || icon.startsWith('http'))) {{
    return `<img src="${{esc(icon)}}" onerror="this.outerHTML=ICONS.puzzle">`;
  }}
  return extIcon(icon);
}}
function toggleDevMode() {{
  devMode = !devMode;
  send({{ cmd: 'settings_update', patch: {{ developer_mode: devMode }} }});
  syncToggles();
}}
function togglePinNew() {{
  pinNew = !pinNew;
  send({{ cmd: 'settings_update', patch: {{ pin_new_extensions: pinNew }} }});
  syncToggles();
}}
function syncToggles() {{
  document.getElementById('devToggle').classList.toggle('on', devMode);
  document.getElementById('devBar').classList.toggle('hidden', !devMode);
  document.getElementById('pinNewToggle').classList.toggle('on', pinNew);
}}
function openAdd() {{ document.getElementById('addModal').classList.add('open'); }}
function closeAdd() {{ document.getElementById('addModal').classList.remove('open'); }}
function saveExt() {{
  const name = document.getElementById('exName').value.trim();
  if (!name) return;
  send({{
    cmd: 'extension_add', name,
    description: document.getElementById('exDesc').value.trim(),
    matches: document.getElementById('exMatch').value.trim() || '*',
    js_code: document.getElementById('exJs').value,
    css_code: document.getElementById('exCss').value
  }});
  document.getElementById('exName').value = '';
  document.getElementById('exDesc').value = '';
  document.getElementById('exJs').value = '';
  document.getElementById('exCss').value = '';
  closeAdd();
}}
function openDetails(id) {{
  const e = list.find(x => x.id === id);
  if (!e) return;
  document.getElementById('dtName').textContent = e.name;
  const kindLabel = e.kind === 'chrome' ? 'Chrome Extension' : e.builtin ? 'Built-in' : 'Userscript';
  document.getElementById('dtBody').innerHTML = `
    <div style="font-size:13px;color:var(--text-secondary);margin-bottom:14px">${{esc(e.description || 'No description')}}</div>
    <div class="detail-row"><span style="color:var(--text-muted)">Version</span><span class="mono">${{esc(e.version)}}</span></div>
    <div class="detail-row"><span style="color:var(--text-muted)">Type</span><span>${{kindLabel}}</span></div>
    <div class="detail-row"><span style="color:var(--text-muted)">ID</span><span class="mono" style="font-size:11px;word-break:break-all;text-align:right">${{esc(e.id)}}</span></div>
    ${{e.source_path ? `<div class="detail-row"><span style="color:var(--text-muted)">Folder</span><span class="mono" style="font-size:11px;word-break:break-all;text-align:right">${{esc(e.source_path)}}</span></div>` : ''}}
    ${{e.default_popup ? `<div class="detail-row"><span style="color:var(--text-muted)">Popup</span><span class="mono" style="font-size:11px">${{esc(e.default_popup)}}</span></div>` : ''}}
    <div class="detail-row"><span>Pin to toolbar</span><button class="toggle ${{e.pinned ? 'on' : ''}}" onclick="send({{cmd:'extension_pin',id:'${{esc(e.id)}}'}});e.pinned=!e.pinned;this.classList.toggle('on')"></button></div>
    <div class="detail-row"><span>Enabled</span><button class="toggle ${{e.enabled ? 'on' : ''}}" onclick="send({{cmd:'extension_toggle',id:'${{esc(e.id)}}'}});this.classList.toggle('on')"></button></div>
    ${{e.kind === 'chrome' && e.source_path ? `<div class="detail-row"><span>Reload unpacked files</span><button class="btn" onclick="send({{cmd:'extension_reload',id:'${{esc(e.id)}}'}});document.getElementById('detailModal').classList.remove('open')">{ico_reload}<span>Reload</span></button></div>` : ''}}
  `;
  document.getElementById('detailModal').classList.add('open');
}}
function render() {{
  const q = document.getElementById('search').value.toLowerCase();
  const items = list.filter(e => (e.name + ' ' + e.description + ' ' + e.id).toLowerCase().includes(q));
  if (items.length === 0) {{
    document.getElementById('grid').innerHTML = `<div class="ext-card" style="grid-column:1/-1;align-items:center;justify-content:center;padding:48px 24px;text-align:center;color:var(--text-muted)">
      <div style="font-size:14px;font-weight:500;color:var(--text-secondary)">${{q ? 'No matching extensions' : 'No extensions installed'}}</div>
      <div style="font-size:12.5px;margin-top:6px">${{q ? 'Try a different search term.' : 'Enable Developer mode to load an unpacked extension or add a userscript.'}}</div>
    </div>`;
    return;
  }}
  document.getElementById('grid').innerHTML = items.map(e => `
    <div class="ext-card">
      <div class="ext-top">
        <div class="ext-ico">${{renderExtIcon(e.icon)}}</div>
        <div style="flex:1;min-width:0">
          <div style="font-weight:500;font-size:14px;display:flex;align-items:center;gap:8px;flex-wrap:wrap">
            <span>${{esc(e.name)}}</span>
            <span class="mono" style="font-size:12px;color:var(--text-muted)">${{esc(e.version)}}</span>
          </div>
          <div style="font-size:12.5px;color:var(--text-muted);margin-top:4px;line-height:1.45">${{esc(e.description || 'Chrome Extension')}}</div>
          <div class="ext-meta">ID: ${{esc(e.id)}}</div>
        </div>
      </div>
      <div class="ext-foot">
        <div class="ext-actions">
          <button class="btn" onclick="openDetails('${{esc(e.id)}}')">Details</button>
          ${{!e.builtin ? `<button class="btn" onclick="send({{cmd:'extension_delete',id:'${{esc(e.id)}}'}})">Remove</button>` : ''}}
        </div>
        <div class="ext-foot-right">
          ${{e.kind === 'chrome' && e.source_path ? `<button class="btn-reload" title="Reload extension" onclick="send({{cmd:'extension_reload',id:'${{esc(e.id)}}'}})">{ico_reload}</button>` : ''}}
          <button class="toggle ${{e.enabled?'on':''}}" onclick="send({{cmd:'extension_toggle',id:'${{esc(e.id)}}'}})"></button>
        </div>
      </div>
    </div>
  `).join('');
}}
window.__onExtNotice = (n) => {{
  const box = document.getElementById('notice');
  document.getElementById('noticeText').textContent = n.message || '';
  box.className = 'notice show ' + (n.is_error ? 'err' : 'ok');
}};
document.getElementById('search').oninput = render;
window.__onPageData = (data) => {{
  list = data.extensions || [];
  if (typeof data.developer_mode === 'boolean') devMode = data.developer_mode;
  if (typeof data.pin_new_extensions === 'boolean') pinNew = data.pin_new_extensions;
  syncToggles();
  render();
}};
send({{ cmd: 'request_page_data', page: 'extensions' }});
</script>
</body>
</html>"#,
        css = shared_page_css(theme),
        ipc = shared_ipc_js(),
        ico_ext = icons::svg("puzzle"),
        ico_search = icons::svg("search"),
        ico_plus = icons::svg("plus"),
        ico_folder = icons::svg("folder"),
        ico_reload = icons::svg("rotateCw"),
        ico_kbd = icons::svg("sliders"),
        ico_globe = icons::svg("globe"),
        ico_x = icons::svg("x"),
    )
}
