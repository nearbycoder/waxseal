// Waxseal site behaviour: theme toggle, mobile menu, template tabs, the hero demo
// video and gentle reveal-on-scroll. No dependencies, no tracking.
(() => {
  const d = document.documentElement;
  const THEME_KEY = 'waxseal-theme';
  const darkQuery = matchMedia('(prefers-color-scheme: dark)');
  const reduceMotion = matchMedia('(prefers-reduced-motion: reduce)');
  const isDark = () => (d.dataset.theme ? d.dataset.theme === 'dark' : darkQuery.matches);

  // Theme ------------------------------------------------------------------
  const themeButton = document.querySelector('.theme-toggle');
  function syncTheme() {
    const dark = isDark();
    if (themeButton) themeButton.setAttribute('aria-pressed', String(dark));
    // Theme-specific screenshots: follow an explicit choice over the system setting.
    for (const source of document.querySelectorAll('source[data-dark-source]')) {
      const media = d.dataset.theme ? (dark ? 'all' : 'not all') : '(prefers-color-scheme: dark)';
      if (source.media !== media) source.media = media;
    }
    if (d.dataset.theme) {
      for (const meta of document.querySelectorAll('meta[name="theme-color"]')) meta.content = dark ? '#14110E' : '#F6F1E7';
    }
    document.dispatchEvent(new CustomEvent('waxseal:theme', { detail: { dark } }));
  }
  if (themeButton) {
    themeButton.addEventListener('click', () => {
      const next = isDark() ? 'light' : 'dark';
      d.dataset.theme = next;
      try {
        localStorage.setItem(THEME_KEY, next);
      } catch {
        /* storage unavailable: the choice lasts for this page only */
      }
      syncTheme();
    });
  }
  darkQuery.addEventListener('change', () => {
    if (!d.dataset.theme) syncTheme();
  });
  syncTheme();

  // Mobile menu --------------------------------------------------------------
  const nav = document.querySelector('.site-nav');
  const navToggle = nav && nav.querySelector('.nav-toggle');
  if (nav && navToggle) {
    const setOpen = (open) => {
      navToggle.setAttribute('aria-expanded', String(open));
      nav.toggleAttribute('data-open', open);
    };
    navToggle.addEventListener('click', () => setOpen(navToggle.getAttribute('aria-expanded') !== 'true'));
    nav.addEventListener('click', (e) => {
      if (e.target.closest('a')) setOpen(false);
    });
    document.addEventListener('keydown', (e) => {
      if (e.key === 'Escape' && navToggle.getAttribute('aria-expanded') === 'true') {
        setOpen(false);
        navToggle.focus();
      }
    });
    document.addEventListener('click', (e) => {
      if (!nav.contains(e.target)) setOpen(false);
    });
  }

  // Tabs (ARIA tabs pattern with arrow keys, Home and End) -----------------
  for (const root of document.querySelectorAll('[data-tabs]')) {
    const tabs = [...root.querySelectorAll('[role="tab"]')];
    const select = (tab, focus) => {
      for (const t of tabs) {
        const on = t === tab;
        t.setAttribute('aria-selected', String(on));
        t.tabIndex = on ? 0 : -1;
        const panel = document.getElementById(t.getAttribute('aria-controls'));
        if (panel) {
          panel.classList.toggle('is-active', on);
          panel.hidden = !on;
        }
      }
      if (focus) tab.focus();
    };
    root.addEventListener('click', (e) => {
      const tab = e.target.closest('[role="tab"]');
      if (tab) select(tab, false);
    });
    root.addEventListener('keydown', (e) => {
      const i = tabs.indexOf(document.activeElement);
      if (i < 0) return;
      const keys = { ArrowDown: i + 1, ArrowRight: i + 1, ArrowUp: i - 1, ArrowLeft: i - 1, Home: 0, End: tabs.length - 1 };
      if (!(e.key in keys)) return;
      e.preventDefault();
      select(tabs[(keys[e.key] + tabs.length) % tabs.length], true);
    });
    select(tabs.find((t) => t.getAttribute('aria-selected') === 'true') || tabs[0], false);
  }

  // Hero demo video ----------------------------------------------------------
  // Muted, looping, starts after the page has loaded; never autoplays when the
  // visitor prefers reduced motion or has asked to save data. Pause control always shown.
  const media = document.querySelector('[data-hero-video]');
  const video = media && media.querySelector('video');
  const videoToggle = media && media.querySelector('.video-toggle');
  if (video && videoToggle) {
    const saveData = !!(navigator.connection && navigator.connection.saveData);
    const autoplay = !reduceMotion.matches && !saveData;
    let started = false;
    let userPaused = false;
    let currentDark = null;

    // <source> children (WebM, then MP4) let the browser fall back if one won't decode.
    const setSources = () => {
      const dark = isDark();
      const webm = (dark && video.dataset.webmDark) || video.dataset.webm;
      const mp4 = (dark && video.dataset.mp4Dark) || video.dataset.mp4;
      currentDark = dark && !!(video.dataset.webmDark || video.dataset.mp4Dark);
      video.textContent = '';
      for (const [src, type] of [[webm, 'video/webm'], [mp4, 'video/mp4']]) {
        if (!src) continue;
        const source = document.createElement('source');
        source.src = src;
        source.type = type;
        video.append(source);
      }
      video.load();
      return !!(webm || mp4);
    };
    const setState = (playing) => {
      videoToggle.dataset.state = playing ? 'playing' : 'paused';
    };
    const play = () => {
      if (!started) {
        if (!setSources()) return;
        started = true;
      }
      const p = video.play();
      if (p && p.then) p.then(() => setState(true)).catch(() => setState(false));
    };

    video.addEventListener('playing', () => {
      media.classList.add('has-frame');
      setState(true);
    });
    video.addEventListener('pause', () => setState(false));
    videoToggle.hidden = false;
    setState(false);
    videoToggle.addEventListener('click', () => {
      if (video.paused) {
        userPaused = false;
        play();
      } else {
        userPaused = true;
        video.pause();
      }
    });

    // Autoplay only once the page has loaded, and only while the demo is on screen:
    // the video is not even downloaded until it scrolls into view.
    let loaded = document.readyState === 'complete';
    let visible = !('IntersectionObserver' in window);
    const update = () => {
      if (!autoplay || userPaused || !loaded) return;
      if (visible) play();
      else if (started && !video.paused) video.pause();
    };
    if (!loaded) {
      addEventListener(
        'load',
        () => {
          loaded = true;
          update();
        },
        { once: true },
      );
    }
    if ('IntersectionObserver' in window) {
      new IntersectionObserver(
        ([entry]) => {
          visible = entry.isIntersecting && entry.intersectionRatio >= 0.1;
          update();
        },
        { threshold: [0, 0.1, 0.25] },
      ).observe(media);
    }
    update();

    document.addEventListener('waxseal:theme', (e) => {
      const hasDark = !!(video.dataset.webmDark || video.dataset.mp4Dark);
      if (!started || !hasDark || currentDark === (e.detail.dark && hasDark)) return;
      const t = video.currentTime;
      const wasPlaying = !video.paused;
      setSources();
      video.addEventListener('loadedmetadata', () => { video.currentTime = t; }, { once: true });
      if (wasPlaying) video.play().catch(() => {});
    });
  }

  // Reveal on scroll (opacity and a small rise; skipped for reduced motion) --
  const reveal = document.querySelectorAll('.reveal');
  if (reveal.length && !reduceMotion.matches && 'IntersectionObserver' in window) {
    const vh = innerHeight;
    for (const el of reveal) {
      const r = el.getBoundingClientRect();
      if (r.top < vh && r.bottom > 0) el.classList.add('is-in');
    }
    d.classList.add('reveal-ready');
    const io = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) {
            entry.target.classList.add('is-in');
            io.unobserve(entry.target);
          }
        }
      },
      { rootMargin: '0px 0px -6% 0px' },
    );
    for (const el of reveal) if (!el.classList.contains('is-in')) io.observe(el);
  }
})();
