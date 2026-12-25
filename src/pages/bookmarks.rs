use crate::pages::{icons, shared_ipc_js, shared_page_css};

pub fn render_html(theme: &str) -> String {
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Bookmarks</title>
<style>{css}</style>
</head>
<body>
<div class="topbar">
  <div class="topbar-title">{ico_bm}<span>Bookmarks</span></div>
  <div class="search-box">
    {ico_search}
    <input id="search" placeholder="Search bookmarks">
  </div>
  <div class="topbar-spacer"></div>
  <button class="btn" onclick="openModal()">{ico_plus}<span>Add</span></button>
  <button class="btn" onclick="send({{cmd:'bookmark_import'}})">Import HTML</button>
  <button class="btn" onclick="send({{cmd:'bookmark_export'}})">Export HTML</button>
</div>
<div class="pill-nav" id="folders"></div>
<div class="container" id="list"></div>
<div class="modal-backdrop" id="bmModal">
  <div class="modal">
    <h3 id="modalTitle">Add bookmark</h3>
    <input type="hidden" id="bmId">
    <label>Title</label>
    <input id="bmTitle" class="field-input" placeholder="Page name">
    <label>URL</label>
    <input id="bmUrl" class="field-input" placeholder="https://">
    <label>Folder</label>
    <input id="bmFolder" class="field-input" value="Bookmarks Bar">
    <div class="modal-actions">
      <button class="btn" onclick="closeModal()">Cancel</button>
      <button class="btn btn-accent" onclick="saveBm()">Save</button>
    </div>
  </div>
</div>
<script>
{ipc}
let allBm = [];
let activeFolder = 'ALL';
function openModal(bm) {{
  document.getElementById('modalTitle').textContent = bm ? 'Edit bookmark' : 'Add bookmark';
  document.getElementById('bmId').value = bm?.id || '';
  document.getElementById('bmTitle').value = bm?.title || '';
  document.getElementById('bmUrl').value = bm?.url || '';
  document.getElementById('bmFolder').value = bm?.folder || (activeFolder === 'ALL' ? 'Bookmarks Bar' : activeFolder);
  document.getElementById('bmModal').classList.add('open');
}}
function closeModal() {{ document.getElementById('bmModal').classList.remove('open'); }}
function saveBm() {{
  const id = document.getElementById('bmId').value;
  const title = document.getElementById('bmTitle').value.trim();
  let url = document.getElementById('bmUrl').value.trim();
  const folder = document.getElementById('bmFolder').value.trim() || 'Bookmarks Bar';
  if (!url) return;
  if (!url.startsWith('http://') && !url.startsWith('https://')) url = 'https://' + url;
  if (id) send({{ cmd: 'bookmark_update', id, title: title || url, url, folder }});
  else send({{ cmd: 'bookmark_add', title: title || url, url, folder }});
  closeModal();
}}
function renderFolders() {{
  const folders = ['ALL', ...new Set(allBm.map(b => b.folder || 'Bookmarks Bar'))];
  document.getElementById('folders').innerHTML = folders.map(f =>
    `<button class="pill ${{activeFolder === f ? 'active' : ''}}" onclick="activeFolder='${{esc(f)}}';renderFolders();renderList()">${{f === 'ALL' ? 'All' : esc(f)}}</button>`
  ).join('') + (activeFolder !== 'ALL' ? `<button class="btn" style="margin-left:auto" onclick="send({{cmd:'bookmarks_open_all',folder:'${{esc(activeFolder)}}'}})">Open all</button>` : '');
}}
function renderList() {{
  const q = document.getElementById('search').value.toLowerCase();
  const items = allBm.filter(b =>
    (activeFolder === 'ALL' || b.folder === activeFolder) &&
    (b.title + ' ' + b.url + ' ' + b.folder).toLowerCase().includes(q)
  );
  if (!items.length) {{
    document.getElementById('list').innerHTML = `<div class="card"><div class="empty">${{ICONS.bookmark}}<span>No bookmarks in this folder</span></div></div>`;
    return;
  }}
  document.getElementById('list').innerHTML = `<div class="card">` + items.map(b => `
    <div class="row">
      <span class="ico-box">${{favHtml(b.url, b.favicon)}}</span>
      <div class="row-main" style="cursor:pointer" onclick="send({{cmd:'navigate',url:'${{esc(b.url)}}'}})">
        <div class="row-title">${{esc(b.title)}}</div>
        <div class="row-sub">${{esc(b.url)}}</div>
      </div>
      <span class="badge">${{esc(b.folder)}}</span>
      <button class="btn-icon" title="Edit" onclick='openModal(${{JSON.stringify(b).replace(/'/g,"&#39;")}})'>${{ICONS.edit}}</button>
      <button class="btn-icon" title="Delete" onclick="send({{cmd:'bookmark_delete',id:'${{esc(b.id)}}'}})">${{ICONS.x}}</button>
    </div>
  `).join('') + `</div>`;
}}
document.getElementById('search').oninput = renderList;
window.__onPageData = (data) => {{
  allBm = data.bookmarks || [];
  renderFolders();
  renderList();
}};
send({{ cmd: 'request_page_data', page: 'bookmarks' }});
</script>
</body>
</html>"#,
        css = shared_page_css(theme),
        ipc = shared_ipc_js(),
        ico_bm = icons::svg("bookmark"),
        ico_search = icons::svg("search"),
        ico_plus = icons::svg("plus"),
    )
}
