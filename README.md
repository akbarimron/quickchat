# QuickChat

> **Disclaimer:** QuickChat is an independent, unofficial open-source desktop wrapper for **WhatsApp Web** built in Rust for Windows. It is **not** affiliated with, endorsed by, or officially connected with WhatsApp LLC or Meta Platforms, Inc. See [NOTICE.md](NOTICE.md) for full trademark and legal details.

**QuickChat** is a fast, lightweight native Windows desktop wrapper written in **pure Rust** (`winit` + `wry` + `Win32` + `WebView2`). Instead of shipping a heavy Electron or .NET/WinUI runtime, QuickChat uses a **~1.25 MB native Rust binary** (~3–4 MB private host RAM) that hosts the official `https://web.whatsapp.com/` client inside Microsoft Edge WebView2 with aggressive V8/GPU memory caps and automatic idle memory trimming.

---

## Why QuickChat?

- **Official Web Client — Zero Protocol Tampering:** Loads the official `https://web.whatsapp.com/` directly in WebView2. No unofficial reverse-engineered protocols, no automation/bots, and full end-to-end encryption preserved.
- **Tiny Native Rust Host:** ~1.25 MB stripped release binary with zero OpenGL/Electron/.NET runtime bloat (~3–4 MB host private memory; window opens in ~230 ms).
- **Aggressive Low-RAM Optimization:**
  - Bounded V8 young/old-space heap, capped disk/media/GPU shader caches, and disabled browser background telemetry.
  - Automatically enters WebView2 `MemoryUsageLevel::Low` and trims unused working-set pages when minimized, hidden to tray, or unfocused for 10+ seconds — then instantly returns to `Normal` on focus with zero typing/scrolling lag.
  - One-click **"Free RAM Now"** (`Ctrl+Shift+M`) in the system tray menu with live RAM display.
- **Seamless Windows 11 Integration:**
  - Dynamic DWM titlebar color matching (`#FCF5EB` login screen, `#F0F2F5` Light mode, `#161717` Dark mode).
  - Crisp original QuickChat icon embedded in the `.exe`, titlebar, taskbar, and system tray (with unread badge dot & taskbar flash).
  - Persistent login session (`%APPDATA%\QuickChat\WebView2Cache`), saved window position/size (`min 800×600`), single-instance lock, clean context menu, and deduplicated downloads to `Downloads/`.
- **Crystal-Clear QR Login:** High-contrast pixel-crisp QR canvas rendering with a white quiet zone for instant phone scanning, plus standard phone-number pairing.

---

## Measured Memory Footprint (Windows 11 x64)

Measured on a live signed-in session (release build, `quickchat.exe` + all child `msedgewebview2.exe` processes):

| Component | Active (`T+25s`) | Idle / Auto-Trimmed (`T+40s`) |
|---|---:|---:|
| **QuickChat Rust Host (`quickchat.exe`)** | `2.3 MB` WS (`3.8 MB` Priv) | `2.9 MB` WS (`3.7 MB` Priv, `0%` CPU) |
| **Total Working Set (Host + WebView2)** | `~268 MB` | `~61 MB` |
| **Release Binary Size** | `1.25 MB` | — |

*(Actual memory usage depends on your chat history size and active media playback inside WhatsApp Web.)*

---

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl` + `+` / `Ctrl` + `-` / `Ctrl` + `0` | Zoom In / Zoom Out / Reset to 100% |
| `Ctrl` + `Shift` + `M` | Free RAM Now (trigger GC + working-set trim) |
| `Ctrl` + `Q` | Quit QuickChat completely (closing `X` hides to tray for instant reopen) |
| `F5` or `Ctrl` + `R` | Reload WhatsApp Web |
| `F11` | Toggle Borderless Fullscreen |

Right-click the **System Tray icon** to open QuickChat, free RAM manually, adjust zoom, toggle **Minimize to tray on close**, or quit.

---

## Requirements

- **OS:** Windows 10 / Windows 11 (x64)
- **Runtime:** [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/en-us/microsoft-edge/webview2/) (pre-installed on Windows 11 and most Windows 10 systems)
- **To build from source:** [Rust toolchain](https://rustup.rs/) (`rustc` / `cargo`, MSVC target) and Windows SDK (`rc.exe` optional, used to embed the `.ico` resource)

---

## Building from Source

```powershell
git clone https://github.com/akbarimron/quickchat.git
cd quickchat
cargo build --release
```

The optimized binary is generated at:

```text
target\release\quickchat.exe
```

### Run Checks & Tests

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

---

## Project Structure

```text
├── build.rs              # Generates & embeds multi-resolution QuickChat .ico resource
├── Cargo.toml            # Lean Rust + Win32 + WebView2 dependencies
└── src/
    ├── main.rs           # Event loop, WebView2 setup, shortcuts, idle memory lifecycle & unit tests
    ├── win_native.rs     # Win32 DWM titlebar sync, system tray, single-instance lock, RAM trimmer
    ├── config.rs         # Persistent window geometry, zoom & preferences (%APPDATA%\QuickChat)
    ├── icon.rs           # Procedural high-DPI QuickChat icon + unread dot badge
    ├── inject.js         # Zero-reflow theme sync, crisp QR styling, zoom/RAM toast pill
    └── offline.html      # Native-styled offline reconnect screen
```

---

## Legal & License

- Licensed under the **MIT License** — see [LICENSE](LICENSE).
- Trademark, non-affiliation, and third-party dependency notices — see [NOTICE.md](NOTICE.md).
- Security & privacy details — see [SECURITY.md](SECURITY.md).
