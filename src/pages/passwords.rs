use crate::pages::{icons, shared_ipc_js, shared_page_css};

pub fn render_html(theme: &str) -> String {
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Password manager</title>
<style>{css}</style>
</head>
<body>
<div class="topbar">
  <div class="topbar-title">{ico_key}<span>Password manager</span></div>
  <div class="search-box">
    {ico_search}
    <input id="search" placeholder="Search site or username">
  </div>
  <div class="topbar-spacer"></div>
  <button class="btn btn-primary" onclick="openAdd()">{ico_plus}<span>Add</span></button>
</div>
<div class="container">
  <div class="card" style="padding:12px 20px;font-size:12px;color:var(--text-muted);display:flex;align-items:center;gap:10px">
    {ico_lock}<span>Credentials are stored locally inside your Chrime V2 profile directory</span>
  </div>
  <div id="list"></div>
</div>
<div class="modal-backdrop" id="pwModal">
  <div class="modal">
    <h3>Add password</h3>
    <label>Site</label>
    <input id="pwSite" class="field-input" placeholder="https://example.com">
    <label>Username or email</label>
    <input id="pwUser" class="field-input" placeholder="name@domain.com">
    <label>Password</label>
    <input id="pwPass" class="field-input" type="password">
    <label>Note</label>
    <input id="pwNote" class="field-input">
    <div class="modal-actions">
      <button class="btn" onclick="closeAdd()">Cancel</button>
      <button class="btn btn-accent" onclick="savePw()">Save</button>
    </div>
  </div>
</div>
<script>
{ipc}
let items = [];
let revealed = {{}};
function openAdd() {{ document.getElementById('pwModal').classList.add('open'); }}
function closeAdd() {{ document.getElementById('pwModal').classList.remove('open'); }}
function savePw() {{
  const site = document.getElementById('pwSite').value.trim();
  const username = document.getElementById('pwUser').value.trim();
  const password = document.getElementById('pwPass').value;
  if (!site || !password) return;
  send({{ cmd: 'password_add', site, username, password, note: document.getElementById('pwNote').value.trim() }});
  document.getElementById('pwSite').value = '';
  document.getElementById('pwUser').value = '';
  document.getElementById('pwPass').value = '';
  document.getElementById('pwNote').value = '';
  closeAdd();
}}
function copyText(t) {{ navigator.clipboard?.writeText(t); }}
function render() {{
  const q = document.getElementById('search').value.toLowerCase();
  const f = items.filter(p => (p.site + ' ' + p.username).toLowerCase().includes(q));
  if (!f.length) {{
    document.getElementById('list').innerHTML = `<div class="card"><div class="empty">${{ICONS.key}}<span>No saved passwords yet</span></div></div>`;
    return;
  }}
  document.getElementById('list').innerHTML = `<div class="card">` + f.map(p => `
    <div class="row">
      <span class="ico-box">${{ICONS.globe}}</span>
      <div class="row-main">
        <div class="row-title">${{esc(p.site)}}</div>
        <div class="row-sub mono">${{esc(p.username)}} · ${{revealed[p.id] ? esc(p.password) : '••••••••••••'}}</div>
      </div>
      <button class="btn-icon" title="${{revealed[p.id] ? 'Hide' : 'Show'}}" onclick="revealed['${{esc(p.id)}}']=!revealed['${{esc(p.id)}}'];render()">${{revealed[p.id] ? ICONS.eyeOff : ICONS.eye}}</button>
      <button class="btn-icon" title="Copy" onclick="copyText('${{esc(p.password)}}')">${{ICONS.copy}}</button>
      <button class="btn-icon" title="Delete" onclick="send({{cmd:'password_delete',id:'${{esc(p.id)}}'}})">${{ICONS.x}}</button>
    </div>
  `).join('') + `</div>`;
}}
document.getElementById('search').oninput = render;
window.__onPageData = (data) => {{
  items = data.passwords || [];
  render();
}};
send({{ cmd: 'request_page_data', page: 'passwords' }});
</script>
</body>
</html>"#,
        css = shared_page_css(theme),
        ipc = shared_ipc_js(),
        ico_key = icons::svg("key"),
        ico_search = icons::svg("search"),
        ico_plus = icons::svg("plus"),
        ico_lock = icons::svg("lock"),
    )
}
