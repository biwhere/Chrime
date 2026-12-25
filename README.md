# Chrime V2

A native Windows desktop web browser written in **Rust**, modeled after **Google Chrome**, combining a **100% native Win32 + Direct2D / DirectWrite / WIC browser chrome** with direct **Chromium WebView2 COM** (`webview2-com`) integration.

## Why V2?

- **Zero WebView overhead in Browser Chrome & Popups**: Tab strip, toolbar, omnibox, bookmarks bar, context menus, find bar, tab search, site info, downloads bubble, extensions bubble, and hover status bubble are all rendered natively in Rust with GPU-accelerated Direct2D + DirectWrite.
- **True Chrome Omnibox**: Native text editing, domain emphasis, instant calculator, history/bookmark ranking, hover-to-delete history rows, and **inline autocomplete** (`gi[thub.com]`) with `WS_EX_NOACTIVATE` + `MA_NOACTIVATE` dropdowns that never steal focus.
- **Native OAuth & Popup Windows**: Uses `ICoreWebView2::add_NewWindowRequested` with `GetDeferral()` and `SetNewWindow()` to spawn dedicated Chrome-style popup windows (titlebar + read-only HTTPS origin bar) sharing the exact same `ICoreWebView2Environment` and `window.opener` for seamless Google Sign-In, Discord OAuth, PayPal, and payment flows.
- **Real Chromium Capabilities**:
  - Custom secure `chrime://` scheme (`chrime://newtab`, `history`, `bookmarks`, `downloads`, `extensions`, `settings`, `passwords`, `reading`, `tasks`, `flags`, `help`, `version`, `incognito`).
  - Real Chromium InPrivate incognito windows (`ICoreWebView2ControllerOptions::SetIsInPrivateModeEnabled`).
  - Real Chromium OS Process & RAM Task Manager (`ICoreWebView2Environment8::GetProcessInfos` + `Shift+Esc`).
  - Real unpacked Chrome MV2/MV3 extensions (`ICoreWebView2Profile7`) with full-color manifest toolbar icons, live `chrome.action` badges, auto-sizing floating extension popups, tooltips, right-click context menus, and one-click unpacked reload.
  - Native Windows 11 DWM rounded corners, drop shadow, resize borders, Aero Snap, and Per-Monitor DPI v2.
  - Live Dark & Light theme switching synced across DWM, Direct2D UI, internal `chrime://` pages, and websites (`SetPreferredColorScheme`).

## Build & Run (Windows)

Requires Rust (MSVC toolchain) and the Microsoft Edge WebView2 Runtime (pre-installed on Windows 11 / 10).

```powershell
cargo run
```

Build optimized release binary (`target\release\chrime.exe`):

```powershell
cargo build --release
```
