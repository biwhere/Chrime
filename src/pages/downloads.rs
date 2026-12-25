use crate::pages::{icons, shared_ipc_js, shared_page_css};

pub fn render_html(theme: &str) -> String {
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Downloads</title>
<style>{css}
.prog {{ height: 4px; background: var(--bg-raised); border-radius: 2px; overflow: hidden; margin-top: 8px; }}
.prog > div {{ height: 100%; background: var(--accent); }}
</style>
</head>
<body>
<div class="topbar">
  <div class="topbar-title">{ico_dl}<span>Downloads</span></div>
  <div class="search-box">
    {ico_search}
    <input id="search" placeholder="Search downloads">
  </div>
  <div class="topbar-spacer"></div>
  <button class="btn" onclick="send({{cmd:'download_open_dir'}})">Open folder</button>
  <button class="btn" onclick="send({{cmd:'download_clear_all'}})">Clear all</button>
</div>
<div class="container" id="list"></div>
<script>
{ipc}
let allDl = [];
function render() {{
  const q = document.getElementById('search').value.toLowerCase();
  const items = allDl.filter(d => (d.filename + ' ' + d.url).toLowerCase().includes(q));
  if (!items.length) {{
    document.getElementById('list').innerHTML = `<div class="card"><div class="empty">${{ICONS.download}}<span>Files you download appear here</span></div></div>`;
    return;
  }}
  document.getElementById('list').innerHTML = `<div class="card">` + items.map(d => {{
    const pct = d.total_bytes > 0 ? Math.min(100, Math.round(d.received_bytes / d.total_bytes * 100)) : (d.state === 'completed' ? 100 : 0);
    const active = d.state === 'in_progress' || d.state === 'paused';
    return `<div class="row" style="align-items:flex-start;padding:16px 20px;">
      <span class="ico-box" style="margin-top:2px">${{ICONS.file}}</span>
      <div class="row-main">
        <div class="row-title" style="cursor:pointer;color:var(--accent)" onclick="send({{cmd:'download_open',id:'${{esc(d.id)}}'}})">${{esc(d.filename)}}</div>
        <div class="row-sub">${{esc(d.url)}}</div>
        <div class="row-sub mono" style="margin-top:4px;">
          ${{d.state === 'completed' ? 'Done · ' + fmtBytes(d.received_bytes || d.total_bytes) :
            active ? pct + '% · ' + fmtBytes(d.received_bytes) + (d.total_bytes ? ' / ' + fmtBytes(d.total_bytes) : '') :
            d.state}}
        </div>
        ${{active ? `<div class="prog"><div style="width:${{pct}}%"></div></div>` : ''}}
        <div style="margin-top:12px;display:flex;gap:8px;flex-wrap:wrap;">
          ${{active ? `
            <button class="btn" onclick="send({{cmd:'download_pause',id:'${{esc(d.id)}}'}})">Pause</button>
            <button class="btn" onclick="send({{cmd:'download_resume',id:'${{esc(d.id)}}'}})">Resume</button>
            <button class="btn btn-danger" onclick="send({{cmd:'download_cancel',id:'${{esc(d.id)}}'}})">Cancel</button>
          ` : `
            <button class="btn" onclick="send({{cmd:'download_open',id:'${{esc(d.id)}}'}})">Open file</button>
            <button class="btn" onclick="send({{cmd:'download_show_folder',id:'${{esc(d.id)}}'}})">Show in folder</button>
          `}}
        </div>
      </div>
      <button class="btn-icon" title="Remove" onclick="send({{cmd:'download_remove',id:'${{esc(d.id)}}'}})">${{ICONS.x}}</button>
    </div>`;
  }}).join('') + `</div>`;
}}
document.getElementById('search').oninput = render;
window.__onPageData = (data) => {{
  allDl = data.downloads || [];
  render();
}};
send({{ cmd: 'request_page_data', page: 'downloads' }});
</script>
</body>
</html>"#,
        css = shared_page_css(theme),
        ipc = shared_ipc_js(),
        ico_dl = icons::svg("download"),
        ico_search = icons::svg("search"),
    )
}
