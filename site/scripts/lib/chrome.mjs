// Minimal headless-Chrome driver over the DevTools protocol.
// No dependencies: uses Node's built-in WebSocket (Node 22+).
// Used by the placeholder, OG-image, media and screenshot scripts.

import { spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const CANDIDATES = [
  process.env.CHROME_PATH,
  '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  '/Applications/Chromium.app/Contents/MacOS/Chromium',
  '/Applications/Google Chrome Canary.app/Contents/MacOS/Google Chrome Canary',
  '/usr/bin/google-chrome',
  '/usr/bin/google-chrome-stable',
  '/usr/bin/chromium',
  '/usr/bin/chromium-browser',
  'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
  'C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe',
].filter(Boolean);

export function findChrome() {
  return CANDIDATES.find((p) => existsSync(p)) ?? null;
}

export async function launch({ args = [] } = {}) {
  const bin = findChrome();
  if (!bin) throw new Error('Chrome not found. Set CHROME_PATH to a Chrome or Chromium binary.');
  const profile = await mkdtemp(join(tmpdir(), 'waxseal-chrome-'));
  const proc = spawn(
    bin,
    [
      '--headless=new',
      '--remote-debugging-port=0',
      `--user-data-dir=${profile}`,
      '--no-first-run',
      '--no-default-browser-check',
      '--hide-scrollbars',
      '--mute-audio',
      '--force-color-profile=srgb',
      '--font-render-hinting=none',
      '--autoplay-policy=no-user-gesture-required',
      ...args,
      'about:blank',
    ],
    { stdio: ['ignore', 'ignore', 'pipe'] },
  );

  const wsUrl = await new Promise((resolve, reject) => {
    let buf = '';
    const timer = setTimeout(() => reject(new Error('Chrome did not start within 20 s')), 20000);
    proc.stderr.on('data', (d) => {
      buf += d;
      const m = buf.match(/DevTools listening on (ws:\/\/\S+)/);
      if (m) {
        clearTimeout(timer);
        resolve(m[1]);
      }
    });
    proc.on('exit', (code) => {
      clearTimeout(timer);
      reject(new Error(`Chrome exited early (${code})`));
    });
  });

  const ws = new WebSocket(wsUrl);
  await new Promise((resolve, reject) => {
    ws.addEventListener('open', resolve, { once: true });
    ws.addEventListener('error', reject, { once: true });
  });

  let nextId = 1;
  const pending = new Map();
  const listeners = new Set();
  ws.addEventListener('message', (ev) => {
    const msg = JSON.parse(typeof ev.data === 'string' ? ev.data : ev.data.toString());
    if (msg.id && pending.has(msg.id)) {
      const { resolve, reject, method } = pending.get(msg.id);
      pending.delete(msg.id);
      if (msg.error) reject(new Error(`${method}: ${msg.error.message}`));
      else resolve(msg.result);
    } else if (msg.method) {
      for (const fn of listeners) fn(msg);
    }
  });

  function send(method, params = {}, sessionId) {
    const id = nextId++;
    const payload = { id, method, params };
    if (sessionId) payload.sessionId = sessionId;
    return new Promise((resolve, reject) => {
      pending.set(id, { resolve, reject, method });
      ws.send(JSON.stringify(payload));
    });
  }

  function waitFor(sessionId, method, timeout = 30000) {
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        listeners.delete(fn);
        reject(new Error(`Timed out waiting for ${method}`));
      }, timeout);
      const fn = (msg) => {
        if (msg.method === method && msg.sessionId === sessionId) {
          clearTimeout(timer);
          listeners.delete(fn);
          resolve(msg.params);
        }
      };
      listeners.add(fn);
    });
  }

  async function newPage({ width = 1280, height = 800, deviceScaleFactor = 1, mobile = false } = {}) {
    const { targetId } = await send('Target.createTarget', { url: 'about:blank' });
    const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true });
    const s = (method, params) => send(method, params, sessionId);
    await s('Page.enable');
    await s('Runtime.enable');
    const consoleMessages = [];
    listeners.add((msg) => {
      if (msg.sessionId !== sessionId) return;
      if (msg.method === 'Runtime.consoleAPICalled') {
        consoleMessages.push({ type: msg.params.type, text: msg.params.args.map((a) => a.value ?? a.description ?? '').join(' ') });
      } else if (msg.method === 'Runtime.exceptionThrown') {
        consoleMessages.push({ type: 'exception', text: msg.params.exceptionDetails?.exception?.description ?? msg.params.exceptionDetails?.text });
      } else if (msg.method === 'Log.entryAdded') {
        consoleMessages.push({ type: msg.params.entry.level, text: `${msg.params.entry.text} ${msg.params.entry.url ?? ''}`.trim() });
      }
    });
    await s('Log.enable');

    const page = {
      sessionId,
      send: s,
      console: consoleMessages,
      /** Subscribe to a DevTools event for this page; returns an unsubscribe function. */
      on(method, fn) {
        const l = (msg) => {
          if (msg.sessionId === sessionId && msg.method === method) fn(msg.params);
        };
        listeners.add(l);
        return () => listeners.delete(l);
      },
      waitFor(method, timeout) {
        return waitFor(sessionId, method, timeout);
      },
      async setViewport(v) {
        await s('Emulation.setDeviceMetricsOverride', {
          width: v.width,
          height: v.height,
          deviceScaleFactor: v.deviceScaleFactor ?? 1,
          mobile: v.mobile ?? false,
        });
        if (v.mobile !== undefined) await s('Emulation.setTouchEmulationEnabled', { enabled: !!v.mobile });
      },
      async emulateMedia(features) {
        await s('Emulation.setEmulatedMedia', {
          features: Object.entries(features).map(([name, value]) => ({ name, value })),
        });
      },
      async goto(url, { timeout = 30000 } = {}) {
        const loaded = waitFor(sessionId, 'Page.loadEventFired', timeout);
        const res = await s('Page.navigate', { url });
        if (res.errorText) throw new Error(`Navigation to ${url} failed: ${res.errorText}`);
        await loaded;
        await page.evaluate('document.fonts ? document.fonts.ready.then(() => true) : true');
      },
      async setContent(html) {
        const { frameTree } = await s('Page.getFrameTree');
        await s('Page.setDocumentContent', { frameId: frameTree.frame.id, html });
        await page.evaluate(
          'Promise.all([document.fonts.ready, ...Array.from(document.images).map(i => i.decode().catch(() => null))]).then(() => true)',
        );
      },
      async evaluate(expression) {
        const r = await s('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
        if (r.exceptionDetails) {
          throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
        }
        return r.result.value;
      },
      async screenshot({ fullPage = false, clip, format = 'png', quality } = {}) {
        const params = { format, captureBeyondViewport: fullPage, fromSurface: true };
        if (quality !== undefined) params.quality = quality;
        if (clip) params.clip = { scale: 1, ...clip };
        else if (fullPage) {
          const m = await s('Page.getLayoutMetrics');
          const size = m.cssContentSize ?? m.contentSize;
          params.clip = { x: 0, y: 0, width: Math.ceil(size.width), height: Math.ceil(size.height), scale: 1 };
        }
        const { data } = await s('Page.captureScreenshot', params);
        return Buffer.from(data, 'base64');
      },
      async close() {
        await send('Target.closeTarget', { targetId }).catch(() => {});
      },
    };
    await page.setViewport({ width, height, deviceScaleFactor, mobile });
    return page;
  }

  async function close() {
    try {
      await send('Browser.close');
    } catch {
      /* already gone */
    }
    ws.close();
    await new Promise((r) => {
      if (proc.exitCode !== null) return r();
      const t = setTimeout(() => {
        proc.kill('SIGKILL');
        r();
      }, 3000);
      proc.on('exit', () => {
        clearTimeout(t);
        r();
      });
    });
    await rm(profile, { recursive: true, force: true }).catch(() => {});
  }

  return { newPage, close, send };
}
