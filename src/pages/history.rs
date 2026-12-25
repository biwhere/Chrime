use crate::pages::{icons, shared_ipc_js, shared_page_css};

pub fn render_html(theme: &str) -> String {
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>History</title>
<style>{css}</style>
</head>
<body>
<div class="topbar">
  <div class="topbar-title">{ico_hist}<span>History</span></div>
  <div class="search-box">
    {ico_search}
    <input id="search" placeholder="Search history">
  </div>
  <div class="topbar-spacer"></div>
  <button class="btn" onclick="openClear()">Delete browsing data</button>
</div>
<div class="container" id="list"></div>
<div class="modal-backdrop" id="clearModal">
  <div class="modal">
    <h3>Delete browsing data</h3>
    <label>Time range</label>
    <select id="clearRange" class="field-input">
      <option value="hour">Last hour</option>
      <option value="day">Last 24 hours</option>
      <option value="week">Last 7 days</option>
      <option value="month">Last 4 weeks</option>
      <option value="all" selected>All time</option>
    </select>
    <div style="margin-top:16px;display:flex;flex-direction:column;gap:8px;">
      <label style="display:flex;align-items:center;gap:8px;margin:0;color:var(--text);">
        <input type="checkbox" id="chkHist" checked style="width:auto"> Browsing history
      </label>
      <label style="display:flex;align-items:center;gap:8px;margin:0;color:var(--text);">
        <input type="checkbox" id="chkDl" style="width:auto"> Download history
      </label>
      <label style="display:flex;align-items:center;gap:8px;margin:0;color:var(--text);">
        <input type="checkbox" id="chkCookie" style="width:auto"> Cookies and cached site data
      </label>
    </div>
    <div class="modal-actions">
      <button class="btn" onclick="closeClear()">Cancel</button>
      <button class="btn btn-accent" onclick="doClear()">Delete data</button>
    </div>
  </div>
</div>
<script>
{ipc}
let allItems = [];
let recentlyClosed = [];
function openClear() {{ document.getElementById('clearModal').classList.add('open'); }}
function closeClear() {{ document.getElementById('clearModal').classList.remove('open'); }}
function doClear() {{
  send({{
    cmd: 'history_clear',
    range: document.getElementById('clearRange').value,
    clear_history: document.getElementById('chkHist').checked,
    clear_downloads: document.getElementById('chkDl').checked,
    clear_cookies: document.getElementById('chkCookie').checked
  }});
  closeClear();
}}
function render(q) {{
  const items = allItems.filter(h => (h.title + ' ' + h.url).toLowerCase().includes((q || '').toLowerCase()));
  let closedHtml = '';
  if (!q && recentlyClosed.length) {{
    closedHtml = `<div class="card">
      <div class="card-header"><span>Recently closed</span><span class="mono" style="font-size:12px;color:var(--text-muted)">${{recentlyClosed.length}}</span></div>
      ${{recentlyClosed.slice(0, 8).map(t => `
        <div class="row" style="cursor:pointer" onclick="send({{cmd:'tab_new',url:'${{esc(t.url)}}'}})">
          <span class="ico-box">${{ICONS.rotateCcw}}</span>
          <div class="row-main">
            <div class="row-title">${{esc(t.title || t.url)}}</div>
            <div class="row-sub">${{esc(t.url)}}</div>
          </div>
          <span class="badge">Restore</span>
        </div>
      `).join('')}}
    </div>`;
  }}
  if (!items.length) {{
    document.getElementById('list').innerHTML = closedHtml + `<div class="card"><div class="empty">${{ICONS.history}}<span>No browsing history yet</span></div></div>`;
    return;
  }}
  const groups = {{}};
  items.forEach(h => {{
    const g = fmtDate(h.visited_at);
    if (!groups[g]) groups[g] = [];
    groups[g].push(h);
  }});
  document.getElementById('list').innerHTML = closedHtml + Object.entries(groups).map(([date, arr]) => `
    <div class="card">
      <div class="card-header"><span>${{esc(date)}}</span><span class="mono" style="font-size:12px;color:var(--text-muted)">${{arr.length}}</span></div>
      ${{arr.map(h => `
        <div class="row">
          <span class="mono" style="font-size:12px;color:var(--text-muted);width:52px;flex-shrink:0">${{fmtTime(h.visited_at)}}</span>
          <span class="ico-box">${{favHtml(h.url, h.favicon)}}</span>
          <div class="row-main" style="cursor:pointer" onclick="send({{cmd:'navigate',url:'${{esc(h.url)}}'}})">
            <div class="row-title">${{esc(h.title || h.url)}}</div>
            <div class="row-sub">${{esc(h.url)}}</div>
          </div>
          <button class="btn-icon" title="Remove" onclick="send({{cmd:'history_delete',id:'${{esc(h.id)}}'}})">${{ICONS.x}}</button>
        </div>
      `).join('')}}
    </div>
  `).join('');
}}
document.getElementById('search').oninput = (e) => render(e.target.value);
window.__onPageData = (data) => {{
  allItems = data.history || [];
  recentlyClosed = data.recently_closed || [];
  render(document.getElementById('search').value);
}};
send({{ cmd: 'request_page_data', page: 'history' }});
</script>
</body>
</html>"#,
        css = shared_page_css(theme),
        ipc = shared_ipc_js(),
        ico_hist = icons::svg("history"),
        ico_search = icons::svg("search"),
    )
}
