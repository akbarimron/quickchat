# QuickChat

> **Disclaimer:** QuickChat is an independent, unofficial open-source desktop wrapper for **WhatsApp Web** built in Rust for Windows. It is **not** affiliated with, endorsed by, or officially connected with WhatsApp LLC or Meta Platforms, Inc. See [NOTICE.md](NOTICE.md) for full trademark and legal details.

**QuickChat** is a fast, lightweight native Windows desktop wrapper written in **pure Rust** (`winit` + `wry` + `Win32` + `WebView2`). Instead of shipping a heavy Electron or .NET/WinUI runtime, QuickChat compiles to a **1.22 MB standalone native Rust binary** (~3–4 MB private host RAM) that hosts the official `https://web.whatsapp.com/` client inside Microsoft Edge WebView2 with instant close-to-tray reopen and low-RAM idle management.

---

## Why QuickChat?

- **Official Web Client — Zero Protocol Tampering:** Loads the official `https://web.whatsapp.com/` directly in WebView2. No unofficial reverse-engineered protocols, no automation/bots, and full end-to-end encryption preserved.
- **Tiny Native Rust Host:** **1.22 MB** (`1,252.5 KB`) stripped standalone release `.exe` — **252× smaller** than the 307 MB Microsoft Store desktop install, with zero Electron/.NET/OpenGL runtime bloat (~3–4 MB host private memory).
- **Instant Close-to-Tray Reopen & Smart RAM Control:**
  - Closing the window (`X`) hides QuickChat to the system tray, pauses WebView2 rendering, switches to `MemoryUsageLevel::Low`, and trims unused working-set pages — reopening QuickChat wakes the same process instantaneously without reloading.
  - One-click **"Free RAM Now"** (`Ctrl+Shift+M`) in the system tray menu with live RAM readout; press `Ctrl+Q` or click **Quit QuickChat** in the tray to exit completely.
- **Seamless Windows 11 Integration:**
  - Dynamic DWM titlebar color matching (`#FCF5EB` login screen, `#F0F2F5` Light mode, `#161717` Dark mode).
  - Crisp original QuickChat icon embedded in the `.exe`, titlebar, taskbar, and system tray (with unread badge dot & taskbar flash).
  - Persistent login session (`%APPDATA%\QuickChat\WebView2Cache`), saved window position/size (`min 800×600`), single-instance lock, clean context menu, and deduplicated downloads to `Downloads/`.
- **Crystal-Clear QR Login:** High-contrast pixel-crisp QR canvas rendering with a white quiet zone for instant phone scanning, plus standard phone-number pairing.

---

## Measured Footprint Comparison (Windows 11 x64)

### Disk Size (Official Desktop vs QuickChat)

Measured on the same Windows 11 x64 machine with an active signed-in session:

| Metric | Official WhatsApp Desktop (Microsoft Store) | QuickChat (Rust) | Comparison |
|---|---:|---:|---|
| **Installed App / Binary Size** | `307.53 MB` | **`1.22 MB`** (`1,252.5 KB`) | **252× smaller** |
| **User Data & WebView2 Cache** | `4,356.93 MB` (~4.25 GB) | **`466.88 MB`** (`%APPDATA%\QuickChat`) | **9.3× smaller** |
| **Total Disk Footprint** | `4,664.46 MB` (~4.55 GB) | **`468.10 MB`** (~0.46 GB) | **~10× smaller** (~4.1 GB saved) |

*(QuickChat runs as a single portable `1.22 MB` `.exe` with no installer required. Actual user data/cache grows over time with chat history and media.)*

### Memory Footprint (Live Signed-In Session)

| Component | Official WhatsApp Desktop | QuickChat (Rust) |
|---|---:|---:|
| **Desktop Host Process** | `~288 MB` WS (`~177 MB` Priv) | **`2.3–4.2 MB`** WS (`~3.7 MB` Priv) |
| **Total Working Set (Tray / Idle)** | `~1,094 MB` | **`~61–356 MB`** (auto-trimmed in tray) |
| **Release Binary Size** | `307.53 MB` | **`1.22 MB`** |

*(Actual WebView2 renderer RAM depends on chat history size and active media playback inside WhatsApp Web.)*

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
