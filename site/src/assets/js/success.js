// After checkout: poll the license service until the key is ready, then show it.
// The client secret is moved out of the address bar into this tab's session storage.
(() => {
  const root = document.querySelector('[data-success]');
  if (!root) return;
  const apiBase = (document.body.dataset.apiBase || '').replace(/\/+$/, '');
  const STORE = 'waxseal-pi';
  const params = new URLSearchParams(location.search);
  let pi = params.get('payment_intent');
  let secret = params.get('payment_intent_client_secret');
  let redirectStatus = params.get('redirect_status');

  if (pi && secret) {
    try {
      sessionStorage.setItem(STORE, JSON.stringify({ pi, secret, redirectStatus }));
    } catch {
      /* private mode: keep going without persistence */
    }
    history.replaceState(null, '', location.pathname);
  } else {
    try {
      const saved = JSON.parse(sessionStorage.getItem(STORE) || 'null');
      if (saved) ({ pi, secret, redirectStatus } = saved);
    } catch {
      /* ignore */
    }
  }

  root.dataset.js = '1';
  const show = (state) => {
    for (const el of root.querySelectorAll('[data-state]')) el.hidden = el.dataset.state !== state;
  };

  if (!pi || !secret) return show('empty');
  if (!apiBase) return show('offline');
  if (redirectStatus === 'requires_payment_method' || redirectStatus === 'failed' || redirectStatus === 'canceled') {
    try {
      sessionStorage.removeItem(STORE);
    } catch {
      /* ignore */
    }
    return show('failed');
  }

  const keyEl = root.querySelector('[data-license-key]');
  const emailEl = root.querySelector('[data-license-email]');
  const openApp = root.querySelector('[data-open-app]');
  const copyBtn = root.querySelector('[data-copy]');
  const copyLabel = root.querySelector('[data-copy-label]');
  const copyStatus = root.querySelector('[data-copy-status]');
  const slow = root.querySelector('[data-slow]');
  const retry = root.querySelector('[data-retry]');
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  let polling = false;

  function ready(data) {
    keyEl.textContent = data.licenseKey;
    openApp.href = data.activationUrl || 'waxseal://activate?key=' + encodeURIComponent(data.licenseKey);
    if (data.email) emailEl.textContent = data.email;
    show('ready');
    const title = root.querySelector('[data-ready-title]');
    if (title) title.focus();
  }

  async function poll() {
    if (polling) return;
    polling = true;
    show('pending');
    slow.hidden = true;
    const started = Date.now();
    const url =
      apiBase + '/api/license?payment_intent=' + encodeURIComponent(pi) + '&client_secret=' + encodeURIComponent(secret);
    for (let attempt = 0; Date.now() - started < 120000; attempt++) {
      try {
        const res = await fetch(url, { headers: { accept: 'application/json' }, cache: 'no-store' });
        if (res.status === 403 || res.status === 404) {
          polling = false;
          return show('mismatch');
        }
        if (res.status === 422) {
          polling = false;
          const ref = root.querySelector('[data-order-ref]');
          if (ref) ref.textContent = pi;
          return show('unmatched');
        }
        if (res.ok) {
          const data = await res.json();
          if (data && data.status === 'ready' && data.licenseKey) {
            polling = false;
            return ready(data);
          }
        }
      } catch {
        /* network hiccup: try again */
      }
      if (Date.now() - started > 20000) slow.hidden = false;
      await sleep(2000);
    }
    polling = false;
    show('timeout');
  }

  copyBtn.addEventListener('click', async () => {
    const key = keyEl.textContent;
    let ok = false;
    try {
      await navigator.clipboard.writeText(key);
      ok = true;
    } catch {
      const range = document.createRange();
      range.selectNodeContents(keyEl);
      const sel = getSelection();
      sel.removeAllRanges();
      sel.addRange(range);
    }
    copyLabel.textContent = ok ? 'Copied' : 'Press Ctrl+C or ⌘C';
    copyStatus.textContent = ok ? 'License key copied to the clipboard.' : 'The key is selected. Copy it with your keyboard.';
    setTimeout(() => {
      copyLabel.textContent = 'Copy key';
    }, 2500);
  });

  if (retry) retry.addEventListener('click', poll);
  poll();
})();
