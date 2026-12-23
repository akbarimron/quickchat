# Legal, Trademark, and Third-Party Notices

## Independent Project & Non-Affiliation

**QuickChat** is an independent, unofficial open-source desktop wrapper written in Rust.

- QuickChat is **not** affiliated with, associated with, authorized by, endorsed by, sponsored by, or in any way officially connected with **WhatsApp LLC** or **Meta Platforms, Inc.**, or any of their subsidiaries or affiliates.
- "WhatsApp" and the WhatsApp logo are registered trademarks of **WhatsApp LLC**. Any reference to "WhatsApp Web" in this repository is strictly descriptive (nominative fair use) to identify compatibility with the publicly accessible web application at `https://web.whatsapp.com/`.
- This repository contains **zero** proprietary source code, binaries, images, sounds, icons, or copyrighted assets belonging to WhatsApp LLC or Meta Platforms, Inc. All code and icons in this repository are original works created from scratch.

## Official Web Client & Account Safety

- QuickChat does **not** reverse-engineer, re-implement, intercept, or modify WhatsApp's private messaging protocol or encryption.
- QuickChat does **not** include automation, bots, scraping, bulk messaging, or anti-ban workarounds.
- QuickChat simply embeds the official `https://web.whatsapp.com/` web client inside Windows' standard **Microsoft Edge WebView2** runtime, comparable to opening WhatsApp Web in a dedicated browser window.
- Users remain solely responsible for complying with the official [WhatsApp Terms of Service](https://www.whatsapp.com/legal/terms-of-service).

## Open-Source Dependencies

QuickChat is built with open-source Rust crates (each licensed under its respective MIT / Apache-2.0 license), including:

- `winit` (Apache-2.0)
- `wry` & `webview2-com` (MIT / Apache-2.0)
- `windows` & `windows-core` (MIT / Apache-2.0)
- `serde` & `serde_json` (MIT / Apache-2.0)
- `image` (MIT / Apache-2.0)
- `dirs` (MIT / Apache-2.0)
- `dpi` & `raw-window-handle` (MIT / Apache-2.0)
