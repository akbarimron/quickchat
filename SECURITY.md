# Security & Privacy Policy

## Privacy Guarantees

- **100% Local Execution:** QuickChat runs strictly on your Windows machine. There are no QuickChat backend servers, proxies, analytics, telemetry, or crash-reporting endpoints.
- **Direct Connection:** All messaging traffic connects directly from Microsoft Edge WebView2 to the official `https://web.whatsapp.com/` over standard HTTPS/TLS with WhatsApp's native end-to-end encryption intact.
- **Local Session Storage:** Your WebView2 profile and QuickChat window preferences are stored locally in `%APPDATA%\QuickChat\` (`WebView2Cache` and `settings.json`).
- **Strict Navigation Allowlist:** In-app navigation is restricted to official WhatsApp domains (`web.whatsapp.com`, `*.whatsapp.com`, `*.whatsapp.net`, `*.fbcdn.net`); external links automatically open in your system's default browser.

## Reporting a Vulnerability

If you discover a security issue in QuickChat's Rust host code (for example, URL allowlist bypass, IPC validation, or Win32 memory safety), please open a private security advisory on GitHub or contact the maintainer directly instead of posting an exploit publicly.
