use crate::pages::{icons, shared_ipc_js, shared_page_css};

pub fn render_html(theme: &str) -> String {
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Settings</title>
<style>{css}
.layout {{ display: flex; max-width: 1120px; margin: 0 auto; padding: 24px; gap: 32px; }}
.sidebar {{
  width: 240px; flex-shrink: 0; position: sticky; top: 80px; align-self: flex-start;
  display: flex; flex-direction: column; gap: 2px;
}}
.s-item {{
  display: flex; align-items: center; gap: 10px; height: 36px; padding: 0 12px;
  border-radius: 8px; cursor: pointer; color: var(--text-muted); font-size: 13px; font-weight: 500;
}}
.s-item:hover {{ background: var(--bg-raised); color: var(--text); }}
.s-item.active {{ background: var(--accent-soft); color: var(--accent); }}
.content {{ flex: 1; min-width: 0; }}
.section-title {{ font-size: 13px; font-weight: 500; color: var(--text-secondary); margin: 24px 0 8px; }}
.section-title:first-child {{ margin-top: 0; }}
</style>
</head>
<body>
<div class="topbar">
  <div class="topbar-title">{ico_set}<span>Settings</span></div>
  <div class="search-box">
    {ico_search}
    <input id="search" placeholder="Search settings">
  </div>
</div>
<div class="layout">
  <div class="sidebar">
    <div class="s-item active" onclick="scrollSec('appearance',this)">{ico_sun}<span>Appearance</span></div>
    <div class="s-item" onclick="scrollSec('search-sec',this)">{ico_search}<span>Search engine</span></div>
    <div class="s-item" onclick="scrollSec('startup',this)">{ico_home}<span>On startup</span></div>
    <div class="s-item" onclick="scrollSec('privacy',this)">{ico_shield}<span>Privacy and security</span></div>
    <div class="s-item" onclick="scrollSec('downloads',this)">{ico_dl}<span>Downloads</span></div>
    <div class="s-item" onclick="scrollSec('system',this)">{ico_flask}<span>System and reset</span></div>
    <div class="s-item" onclick="scrollSec('about',this)">{ico_info}<span>About Chrime</span></div>
  </div>
  <div class="content" id="content"></div>
</div>
<script>
{ipc}
let S = {{}};
let Perms = {{}};
function scrollSec(id, el) {{
  document.querySelectorAll('.s-item').forEach(x => x.classList.remove('active'));
  el.classList.add('active');
  document.getElementById(id)?.scrollIntoView({{ behavior: 'smooth', block: 'start' }});
}}
function upd(patch) {{ send({{ cmd: 'settings_update', patch }}); }}
function render() {{
  const permRows = Object.entries(Perms).map(([k, allow]) => {{
    const [origin, kind] = k.split('|');
    return `<div class="row">
      <div class="row-main">
        <div class="row-title">${{esc(origin)}}</div>
        <div class="row-sub">${{esc(kind)}} · ${{allow ? 'Allowed' : 'Blocked'}}</div>
      </div>
      <button class="btn" onclick="send({{cmd:'permission_revoke',key:'${{esc(k)}}'}})">Reset</button>
    </div>`;
  }}).join('');

  document.getElementById('content').innerHTML = `
    <div class="section-title" id="appearance">Appearance</div>
    <div class="card">
      <div class="row">
        <div class="row-main">
          <div class="row-title">Theme</div>
          <div class="row-sub">Applies live to chrome, internal pages, and prefers-color-scheme on websites</div>
        </div>
        <select class="field-input" onchange="upd({{theme:this.value}})">
          <option value="dark" ${{S.theme==='dark'?'selected':''}}>Dark</option>
          <option value="light" ${{S.theme==='light'?'selected':''}}>Light</option>
        </select>
      </div>
      <div class="row">
        <div class="row-main">
          <div class="row-title">Show bookmarks bar</div>
          <div class="row-sub">Auto-hidden while empty; toggle with Ctrl+Shift+B</div>
        </div>
        <button class="toggle ${{S.show_bookmarks_bar?'on':''}}" onclick="upd({{show_bookmarks_bar:${{!S.show_bookmarks_bar}}}})"></button>
      </div>
      <div class="row">
        <div class="row-main">
          <div class="row-title">Show home button</div>
          <div class="row-sub">Display the home icon in the navigation toolbar</div>
        </div>
        <button class="toggle ${{S.show_home_button?'on':''}}" onclick="upd({{show_home_button:${{!S.show_home_button}}}})"></button>
      </div>
      <div class="row">
        <div class="row-main">
          <div class="row-title">Home URL</div>
          <div class="row-sub">Page opened when clicking the home button</div>
        </div>
        <input class="field-input mono" style="width:240px" value="${{esc(S.home_url||'chrime://newtab')}}" onchange="upd({{home_url:this.value}})">
      </div>
      <div class="row">
        <div class="row-main">
          <div class="row-title">Default zoom</div>
          <div class="row-sub">Initial page zoom for new tabs</div>
        </div>
        <select class="field-input mono" onchange="upd({{default_zoom:parseFloat(this.value)}})">
          ${{[0.75,0.9,1.0,1.1,1.25,1.5].map(z => `<option value="${{z}}" ${{Math.abs((S.default_zoom||1)-z)<0.01?'selected':''}}>${{Math.round(z*100)}}%</option>`).join('')}}
        </select>
      </div>
    </div>

    <div class="section-title" id="search-sec">Search engine</div>
    <div class="card">
      <div class="row">
        <div class="row-main">
          <div class="row-title">Default omnibox search engine</div>
          <div class="row-sub">Quick keywords: @google, @ddg, @bing, @brave, @yt</div>
        </div>
        <select class="field-input" onchange="upd({{search_engine:this.value}})">
          <option value="google" ${{S.search_engine==='google'?'selected':''}}>Google</option>
          <option value="duckduckgo" ${{S.search_engine==='duckduckgo'?'selected':''}}>DuckDuckGo</option>
          <option value="bing" ${{S.search_engine==='bing'?'selected':''}}>Bing</option>
          <option value="brave" ${{S.search_engine==='brave'?'selected':''}}>Brave Search</option>
          <option value="youtube" ${{S.search_engine==='youtube'?'selected':''}}>YouTube</option>
        </select>
      </div>
    </div>

    <div class="section-title" id="startup">On startup</div>
    <div class="card">
      <div class="row">
        <div class="row-main">
          <div class="row-title">When Chrime opens</div>
          <div class="row-sub">Choose what tabs to open on launch</div>
        </div>
        <select class="field-input" onchange="upd({{startup_mode:this.value}})">
          <option value="newtab" ${{S.startup_mode==='newtab'?'selected':''}}>Open the New Tab page</option>
          <option value="continue" ${{S.startup_mode==='continue'?'selected':''}}>Continue where you left off</option>
          <option value="specific" ${{S.startup_mode==='specific'?'selected':''}}>Open a specific page</option>
        </select>
      </div>
      <div class="row">
        <div class="row-main">
          <div class="row-title">Startup URL</div>
          <div class="row-sub">Used when open a specific page is selected</div>
        </div>
        <input class="field-input mono" style="width:240px" value="${{esc(S.startup_url||'https://www.google.com')}}" onchange="upd({{startup_url:this.value}})">
      </div>
    </div>

    <div class="section-title" id="privacy">Privacy and security</div>
    <div class="card">
      <div class="row">
        <div class="row-main">
          <div class="row-title">Chrime Shield</div>
          <div class="row-sub">Block third-party ads and tracker domains</div>
        </div>
        <button class="toggle ${{S.adblock_enabled?'on':''}}" onclick="upd({{adblock_enabled:${{!S.adblock_enabled}}}})"></button>
      </div>
      <div class="row">
        <div class="row-main">
          <div class="row-title">Do Not Track</div>
          <div class="row-sub">Send a DNT: 1 header with network requests</div>
        </div>
        <button class="toggle ${{S.do_not_track?'on':''}}" onclick="upd({{do_not_track:${{!S.do_not_track}}}})"></button>
      </div>
      <div class="row">
        <div class="row-main">
          <div class="row-title">Delete browsing data</div>
          <div class="row-sub">History, download history, cookies, and cache</div>
        </div>
        <button class="btn" onclick="send({{cmd:'navigate',url:'chrime://history'}})">Open history</button>
      </div>
      <div class="row">
        <div class="row-main">
          <div class="row-title">Password manager</div>
          <div class="row-sub">Manage locally stored credentials</div>
        </div>
        <button class="btn" onclick="send({{cmd:'navigate',url:'chrime://passwords'}})">Manage</button>
      </div>
      ${{permRows}}
    </div>

    <div class="section-title" id="downloads">Downloads</div>
    <div class="card">
      <div class="row">
        <div class="row-main">
          <div class="row-title">Download location</div>
          <div class="row-sub mono">${{esc(S.download_dir || '')}}</div>
        </div>
        <button class="btn" onclick="send({{cmd:'download_choose_dir'}})">Change</button>
        <button class="btn" onclick="send({{cmd:'download_open_dir'}})">Open</button>
      </div>
      <div class="row">
        <div class="row-main">
          <div class="row-title">Ask where to save each file</div>
          <div class="row-sub">Prompt for destination before saving downloads</div>
        </div>
        <button class="toggle ${{S.ask_download_location?'on':''}}" onclick="upd({{ask_download_location:${{!S.ask_download_location}}}})"></button>
      </div>
    </div>

    <div class="section-title" id="system">System and reset</div>
    <div class="card">
      <div class="row">
        <div class="row-main">
          <div class="row-title">Custom User-Agent</div>
          <div class="row-sub">Leave empty to use default Chromium WebView2 User-Agent</div>
        </div>
        <input class="field-input mono" style="width:240px" placeholder="Default" value="${{esc(S.user_agent_override||'')}}" onchange="upd({{user_agent_override:this.value}})">
      </div>
      <div class="row">
        <div class="row-main">
          <div class="row-title">Task manager</div>
          <div class="row-sub">Inspect real Chromium OS processes, RAM, and open tabs (Shift+Esc)</div>
        </div>
        <button class="btn" onclick="send({{cmd:'navigate',url:'chrime://tasks'}})">Open</button>
      </div>
      <div class="row">
        <div class="row-main">
          <div class="row-title">Flags</div>
          <div class="row-sub">Experimental browser options</div>
        </div>
        <button class="btn" onclick="send({{cmd:'navigate',url:'chrime://flags'}})">Open flags</button>
      </div>
      <div class="row">
        <div class="row-main">
          <div class="row-title">Reset settings</div>
          <div class="row-sub">Keeps bookmarks, history, and saved passwords</div>
        </div>
        <button class="btn btn-danger" onclick="if(confirm('Reset all settings to defaults?')) send({{cmd:'settings_reset'}})">Reset</button>
      </div>
    </div>

    <div class="section-title" id="about">About Chrime</div>
    <div class="card">
      <div class="row">
        <div class="row-main">
          <div class="row-title">Chrime V2</div>
          <div class="row-sub mono">v2.0.0 · Native Rust Win32 + Direct2D/DirectWrite + Direct WebView2 COM</div>
        </div>
        <button class="btn" onclick="send({{cmd:'navigate',url:'chrime://version'}})">Details</button>
      </div>
    </div>
  `;
}}
document.getElementById('search').oninput = (e) => {{
  const q = e.target.value.toLowerCase();
  document.querySelectorAll('.content .row').forEach(r => {{
    r.style.display = r.textContent.toLowerCase().includes(q) ? 'flex' : 'none';
  }});
}};
window.__onPageData = (data) => {{
  S = data.settings || {{}};
  Perms = data.site_permissions || {{}};
  render();
}};
send({{ cmd: 'request_page_data', page: 'settings' }});
</script>
</body>
</html>"#,
        css = shared_page_css(theme),
        ipc = shared_ipc_js(),
        ico_set = icons::svg("settings"),
        ico_search = icons::svg("search"),
        ico_sun = icons::svg("sun"),
        ico_home = icons::svg("home"),
        ico_shield = icons::svg("shield"),
        ico_dl = icons::svg("download"),
        ico_flask = icons::svg("flask"),
        ico_info = icons::svg("info"),
    )
}
