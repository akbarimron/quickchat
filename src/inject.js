(function () {
  if (window.__quickchatInit) return;
  window.__quickchatInit = true;

  function sendIpc(payload) {
    try {
      if (window.ipc && typeof window.ipc.postMessage === 'function') {
        window.ipc.postMessage(JSON.stringify(payload));
      }
    } catch (_) {}
  }

  // 1. Minimal desktop polish stylesheet:
  //    - Pixel-accurate high-contrast QR canvas with white quiet zone for instant phone scan.
  //    - Pure CSS hiding of browser-only download promo links (zero JS DOM scanning needed!).
  //    - Lightweight floating toast pill for Zoom & RAM status.
  function injectStyle() {
    if (document.getElementById('qc-desktop-style')) return;
    var style = document.createElement('style');
    style.id = 'qc-desktop-style';
    style.textContent = [
      '[data-ref] canvas, canvas[aria-label*="Scan" i], canvas[aria-label*="QR" i], canvas[aria-label*="Pindai" i] {',
      '  image-rendering: -webkit-optimize-contrast !important;',
      '  image-rendering: crisp-edges !important;',
      '  image-rendering: pixelated !important;',
      '  background: #FFFFFF !important;',
      '}',
      '[data-ref] {',
      '  background-color: #FFFFFF !important;',
      '  padding: 14px !important;',
      '  border-radius: 14px !important;',
      '  box-shadow: 0 2px 14px rgba(0, 0, 0, 0.08) !important;',
      '}',
      '.qc-hide-promo,',
      'a[href*="whatsapp.com/download"],',
      'a[href*="apps.microsoft.com"] {',
      '  display: none !important;',
      '}',
      '#qc-pill {',
      '  position: fixed;',
      '  top: 14px;',
      '  left: 50%;',
      '  transform: translateX(-50%) translateY(-8px);',
      '  z-index: 2147483647;',
      '  display: flex;',
      '  align-items: center;',
      '  gap: 8px;',
      '  height: 40px;',
      '  padding: 0 12px 0 16px;',
      '  border-radius: 10px;',
      '  background: rgba(255, 255, 255, 0.96);',
      '  color: #0A0A0A;',
      '  border: 1px solid rgba(0, 0, 0, 0.12);',
      '  box-shadow: 0 6px 24px rgba(0, 0, 0, 0.14);',
      '  font-family: "Segoe UI", system-ui, sans-serif;',
      '  font-size: 13px;',
      '  font-weight: 600;',
      '  opacity: 0;',
      '  pointer-events: none;',
      '  transition: opacity 0.18s ease, transform 0.18s ease;',
      '}',
      'body.dark #qc-pill {',
      '  background: rgba(36, 38, 38, 0.96);',
      '  color: #FAFAFA;',
      '  border-color: rgba(255, 255, 255, 0.12);',
      '  box-shadow: 0 6px 24px rgba(0, 0, 0, 0.45);',
      '}',
      '#qc-pill.visible {',
      '  opacity: 1;',
      '  transform: translateX(-50%) translateY(0);',
      '  pointer-events: auto;',
      '}',
      '#qc-pill button {',
      '  appearance: none;',
      '  border: none;',
      '  background: transparent;',
      '  color: inherit;',
      '  min-width: 26px;',
      '  height: 26px;',
      '  padding: 0 6px;',
      '  border-radius: 6px;',
      '  font-size: 13.5px;',
      '  font-weight: 600;',
      '  cursor: pointer;',
      '}',
      '#qc-pill button:hover {',
      '  background: rgba(29, 170, 97, 0.15);',
      '  color: #1DAA61;',
      '}',
      'body.dark #qc-pill button:hover {',
      '  background: rgba(33, 192, 99, 0.18);',
      '  color: #21C063;',
      '}'
    ].join('\n');
    (document.head || document.documentElement).appendChild(style);
  }

  var pillTimer = null;
  function ensurePill() {
    injectStyle();
    var pill = document.getElementById('qc-pill');
    if (!pill && document.body) {
      pill = document.createElement('div');
      pill.id = 'qc-pill';
      document.body.appendChild(pill);
    }
    return pill;
  }

  window.__qcShowZoom = function (pct) {
    try {
      var pill = ensurePill();
      if (!pill) return;
      pill.innerHTML =
        '<span>Zoom ' + pct + '%</span>' +
        '<button type="button" data-z="out" title="Zoom out (Ctrl -)">&#x2212;</button>' +
        '<button type="button" data-z="in" title="Zoom in (Ctrl +)">+</button>' +
        '<button type="button" data-z="reset" title="Reset zoom (Ctrl 0)">Reset</button>';
      pill.onclick = function (ev) {
        var btn = ev.target && ev.target.closest ? ev.target.closest('button') : null;
        if (btn) sendIpc({ type: 'zoom', action: btn.getAttribute('data-z') });
      };
      pill.classList.add('visible');
      clearTimeout(pillTimer);
      pillTimer = setTimeout(function () {
        pill.classList.remove('visible');
      }, 1800);
    } catch (_) {}
  };

  window.__qcToast = function (text) {
    try {
      var pill = ensurePill();
      if (!pill) return;
      pill.onclick = null;
      pill.textContent = String(text);
      pill.classList.add('visible');
      clearTimeout(pillTimer);
      pillTimer = setTimeout(function () {
        pill.classList.remove('visible');
      }, 2200);
    } catch (_) {}
  };

  // 2. Login-only lightweight cleanup (NEVER runs after login -> 0% CPU, 0 heap churn).
  function containsProtected(el) {
    return !el || !el.querySelector || !!(
      el.querySelector('canvas') ||
      el.querySelector('[data-ref]') ||
      el.querySelector('#pane-side') ||
      el.querySelector('#main') ||
      el.querySelector('input[type="checkbox"]')
    );
  }

  var PROMO_RE = /download whatsapp for windows|get whatsapp for windows|unduh whatsapp untuk windows|dapatkan whatsapp untuk windows/i;

  function cleanLoginScreenOnce() {
    var root = document.body;
    if (!root || document.getElementById('pane-side')) return;

    // Targeted heading/button lookup only (typically < 15 nodes on login page)
    var headings = root.querySelectorAll('h1, h2, h3, h4, a, button');
    for (var i = 0; i < headings.length; i++) {
      var el = headings[i];
      if (el.closest('.qc-hide-promo')) continue;
      var txt = el.textContent || '';
      if (txt.length > 220 || !PROMO_RE.test(txt)) continue;
      var target = el;
      for (var up = 0; up < 5; up++) {
        var par = target.parentElement;
        if (!par || par === root || containsProtected(par)) break;
        if ((par.textContent || '').length > 320) break;
        target = par;
      }
      if (!containsProtected(target)) {
        target.classList.add('qc-hide-promo');
      }
    }

    // Rename "Stay logged in on this browser" -> "Stay logged in on QuickChat"
    var labels = root.querySelectorAll('label, span');
    for (var j = 0; j < labels.length; j++) {
      var lbl = labels[j];
      if (lbl.childElementCount !== 0) continue;
      var t = lbl.textContent;
      if (!t || t.length > 80) continue;
      if (/Stay logged in on this browser/i.test(t)) {
        lbl.textContent = t.replace(/Stay logged in on this browser/i, 'Stay logged in on QuickChat');
      } else if (/Tetap masuk di browser ini/i.test(t)) {
        lbl.textContent = t.replace(/Tetap masuk di browser ini/i, 'Tetap masuk di QuickChat');
      }
    }
  }

  // 3. Zero-reflow titlebar theme sync:
  //    - Login page is warm cream (#FCF5EB).
  //    - Logged-in app uses light (#F0F2F5) or dark (#161717) via body.dark class.
  var lastSurfaceKey = '';
  function reportSurface(loggedIn) {
    var body = document.body;
    if (!body) return;
    var r, g, b, dark;
    if (loggedIn) {
      dark = body.classList.contains('dark');
      if (dark) {
        r = 0x16; g = 0x17; b = 0x17;
      } else {
        r = 0xF0; g = 0xF2; b = 0xF5;
      }
    } else {
      dark = false;
      r = 0xFC; g = 0xF5; b = 0xEB;
    }
    var key = r + ',' + g + ',' + b + ',' + (dark ? '1' : '0') + ',' + (loggedIn ? '1' : '0');
    if (key !== lastSurfaceKey) {
      lastSurfaceKey = key;
      sendIpc({ type: 'surface', r: r, g: g, b: b, dark: dark, logged_in: loggedIn });
    }
  }

  // 4. Lifecycle state machine:
  //    Phase A (Boot / Login): light 500ms poll ONLY until QR renders or chat list mounts.
  //    Phase B (Logged In): DISCONNECT all polling/subtree observers! Keep ONLY a zero-cost
  //    body class attribute observer for Light/Dark theme changes.
  var readyReported = false;
  var enteredAppMode = false;
  var bootPoll = null;
  var themeObserver = null;

  function enterAppMode() {
    if (enteredAppMode) return;
    enteredAppMode = true;

    if (bootPoll) {
      clearInterval(bootPoll);
      bootPoll = null;
    }

    reportSurface(true);

    // One-shot hide of sidebar "Download Windows app" promo button if present
    var dl = document.querySelectorAll('button[aria-label*="Download" i][aria-label*="Windows" i]');
    for (var i = 0; i < dl.length; i++) {
      dl[i].classList.add('qc-hide-promo');
    }

    if (!readyReported) {
      readyReported = true;
      setTimeout(function () {
        sendIpc({ type: 'ready' });
      }, 300);
    }

    // Zero-cost observer: watches ONLY `class` attribute on `<body>` (subtree: false!).
    if (!themeObserver && document.body) {
      themeObserver = new MutationObserver(function () {
        reportSurface(true);
      });
      themeObserver.observe(document.body, {
        attributes: true,
        attributeFilter: ['class'],
        subtree: false
      });
    }
  }

  function bootCheck() {
    injectStyle();
    if (document.getElementById('pane-side') || document.querySelector('[data-testid="chat-list"]')) {
      enterAppMode();
      return;
    }
    cleanLoginScreenOnce();
    reportSurface(false);

    if (!readyReported) {
      var refEl = document.querySelector('[data-ref]');
      var refVal = refEl ? (refEl.getAttribute('data-ref') || '') : '';
      var qrCanvas = document.querySelector('[data-ref] canvas, canvas[aria-label*="Scan" i], canvas[aria-label*="QR" i], canvas[aria-label*="Pindai" i]');
      if (qrCanvas && qrCanvas.width >= 150 && qrCanvas.height >= 150 && refVal.length > 15) {
        readyReported = true;
        setTimeout(function () {
          sendIpc({ type: 'ready' });
        }, 350);
      }
    }
  }

  // 5. Desktop keyboard shortcuts (passive listener, zero DOM work)
  window.addEventListener('keydown', function (e) {
    if (e.key === 'F5' || ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'r')) {
      e.preventDefault();
      sendIpc({ type: 'reload' });
    } else if (e.key === 'F11') {
      e.preventDefault();
      sendIpc({ type: 'fullscreen' });
    } else if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'q') {
      e.preventDefault();
      sendIpc({ type: 'quit' });
    } else if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === 'm') {
      e.preventDefault();
      sendIpc({ type: 'trim_memory' });
    } else if ((e.ctrlKey || e.metaKey) && (e.key === '=' || e.key === '+')) {
      e.preventDefault();
      sendIpc({ type: 'zoom', action: 'in' });
    } else if ((e.ctrlKey || e.metaKey) && e.key === '-') {
      e.preventDefault();
      sendIpc({ type: 'zoom', action: 'out' });
    } else if ((e.ctrlKey || e.metaKey) && e.key === '0') {
      e.preventDefault();
      sendIpc({ type: 'zoom', action: 'reset' });
    }
  }, true);

  function start() {
    bootCheck();
    if (!enteredAppMode) {
      var ticks = 0;
      bootPoll = setInterval(function () {
        bootCheck();
        ticks++;
        // Stop polling after 2 minutes even on login screen; a slow 5s heartbeat checks for post-scan login.
        if (ticks === 240 && !enteredAppMode && bootPoll) {
          clearInterval(bootPoll);
          bootPoll = setInterval(bootCheck, 3000);
        }
      }, 500);
    }
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', start, { once: true });
  } else {
    start();
  }
})();
