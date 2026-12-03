# Nothing Browser

A minimalist web browser for Linux, built with Rust, GTK 4, and WebKitGTK. This project is vibe-coded with AI assistance.

- A retractable bottom toolbar and draggable tabs with site icons
- Built-in ad blocking with EasyList, per-site exceptions, and an element picker
- Support for a subset of Chrome Manifest V3 extensions, with installation from the Chrome Web Store or a local CRX package
- Configurable default search engine and startup page
- Find in page and per-site zoom
- HTTPS-only mode
- Choice of DNS provider, with DNS over HTTPS

Extension compatibility varies, and some Chrome APIs are still missing.

## Build and run

Install a current stable Rust toolchain, a C compiler, `pkg-config`, and the development packages for GTK 4 (4.10 or later), WebKitGTK 6.0 (including `webkitgtk-web-process-extension-6.0`, which the regular development package provides), and GStreamer 1.0. On a Wayland compositor that supports the background effect protocol, GTK 4.24 or later enables system blur.

```sh
git clone https://github.com/pdlayer/nothing.git
cd nothing
cargo run --locked
```

Open Settings with **Ctrl+,** or the gear in the bottom toolbar. Settings are grouped into General, Privacy & security, Network, and Keyboard shortcuts. Use **Ctrl+L** to focus the address field, **Ctrl+T** to open a tab, and **Ctrl+W** to close it.

In a normal window the toolbar is a dock outside the browser: the page is a rounded card, and the dock floats below it, always visible and never covering the page. Clicks beside the dock pass through to whatever is behind the window. Maximized or full screen, the toolbar returns to an auto-hiding bar along the bottom of the page. **Ctrl+Shift+B** keeps that bar visible.

Nothing remembers the zoom level for each site. Ctrl and the scroll wheel also zoom.

Downloads show as a line along the dock or the bottom of the page. Click it or drag it up to pull out the downloads panel, or press **Ctrl+J**. The panel lists only what was downloaded since the browser opened; there is no saved download history.

## Keyboard shortcuts

Every shortcut can be changed in **Settings → Keyboard shortcuts**: click it and press the new keys. Backspace turns a shortcut off and Esc cancels. Changes are saved immediately.

| Action | Default |
| --- | --- |
| Back / Forward | Alt+Left / Alt+Right |
| Reload | Ctrl+R, F5 |
| Reload without cache | Ctrl+Shift+R, Ctrl+F5 |
| Focus address bar | Ctrl+L, Alt+D, F6 |
| New tab / Close tab | Ctrl+T / Ctrl+W, Ctrl+F4 |
| Reopen closed tab | Ctrl+Shift+T |
| Next / previous tab | Ctrl+Tab, Ctrl+Page Down / Ctrl+Shift+Tab, Ctrl+Page Up |
| Go to tab 1-8 / last tab | Ctrl+1...8 / Ctrl+9 |
| Find in page | Ctrl+F |
| Next / previous match | Ctrl+G, F3 / Ctrl+Shift+G, Shift+F3 |
| Zoom in / out / actual size | Ctrl+Plus / Ctrl+Minus / Ctrl+0 |
| Print | Ctrl+P |
| Web inspector | Ctrl+Shift+I, F12 |
| Downloads | Ctrl+J |
| Full screen | F11 |
| Keep toolbar visible | Ctrl+Shift+B |
| Settings | Ctrl+, |

## Privacy and network

**HTTPS-only mode** upgrades every plain HTTP request, including frames and subresources, to HTTPS. If a site has no working secure version, Nothing shows a warning page instead of falling back silently. You can choose to continue over HTTP for that site until the browser is closed. Local addresses such as `localhost`, `*.local`, and private IP ranges are never upgraded.

**Global Privacy Control** is on by default. It sends `Sec-GPC: 1` with every request and sets `navigator.globalPrivacyControl` for page scripts. Sites decide whether to honour it; in some places it is a legally binding opt-out of the sale of personal data.

**Do Not Track** is a separate switch that sends `DNT: 1` and sets `navigator.doNotTrack`. It is off by default: sites almost never honour it, and because few browsers still send it, it makes the browser easier to fingerprint.

WebKitGTK only allows request headers to be changed from inside the web process, so Nothing ships a small web process extension (`src/web_extension.c`) for these headers.

**Cookies and tracking** has three levels: allow all, block trackers (the default: third-party cookies are blocked and WebKit's Intelligent Tracking Prevention is on), and block all cookies.

**Site permissions.** When a page asks for the camera, microphone, location, notifications, clipboard, pointer lock, protected content or cross-site cookies, Nothing shows a prompt over the page. The answer can be remembered for the site and forgotten later in **Settings → Privacy & security**. Screen sharing is always asked for again.

**DNS** can use the system resolver, Cloudflare, Google, Quad9, AdGuard, or custom servers. With **DNS over HTTPS**, page lookups are encrypted. A custom DNS over HTTPS server is entered as a URL such as `https://dns.example/dns-query`. A plain DNS server is entered as one or more IP addresses.

WebKitGTK has no API for replacing its resolver. When a provider other than the system resolver is selected, Nothing runs a SOCKS5 proxy on the loopback interface that only it can use, and sends page connections through it. The proxy resolves host names with [Hickory DNS](https://github.com/hickory-dns/hickory-dns) and connects to sites directly. Local addresses bypass it. Chrome Web Store downloads still use the system resolver because they go through `curl`.

## Extensions

Open a public Chrome Web Store listing in Nothing, select **Add to Nothing**, and confirm the installation. The store flow requires `curl`. The puzzle menu in the toolbar opens extension popups.

To load a local extension for the current session:

```sh
cargo run --locked -- --extension /path/to/extension.crx
```

Store downloads use HTTPS. CRX signatures are currently unverified, so install packages from publishers you trust.

## Ad blocking

The shield in the bottom toolbar controls blocking on the current site, custom filter lists, and element hiding. EasyList comes bundled with the browser. You can also load a local list at launch:

```sh
cargo run --locked -- --filter-list /path/to/filters.txt
```

The filter engine supports a subset of ABP and uBlock Origin syntax. Scriptlets and procedural cosmetic filters are currently unsupported.

## Development

Appearance (System, Light or Dark) is under Settings > General; System follows the desktop's colour scheme through the settings portal. The light colours live in `src/light.css`, generated from `src/chrome.css` and `src/glass.css` by `tools/gen_light_css.py` plus the hand-written `src/light-extra.css`; rerun the script after changing colours.

```sh
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

Asset and filter attributions are listed in [Material Symbols](assets/material/NOTICE) and [EasyList](assets/filters/NOTICE). The interface uses [Geist and Geist Mono](assets/fonts/OFL-Geist.txt) and [Old Standard TT](assets/fonts/OFL-OldStandardTT.txt) for headings, both under the SIL Open Font License; they are bundled and registered at startup, so nothing is installed system-wide.
