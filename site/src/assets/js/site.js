// Waxseal site behaviour: theme toggle, mobile menu, template tabs, subtle reading
// progress hairline and gentle reveal-on-scroll. Zero dependencies, zero tracking.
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

  // Reading progress hairline (passive, skipped when reduced motion is on) ---
  const progress = document.querySelector('.read-progress');
  if (progress && !reduceMotion.matches) {
    let raf = 0;
    const syncProgress = () => {
      raf = 0;
      const max = d.scrollHeight - innerHeight;
      const pct = max > 0 ? Math.min(1, Math.max(0, scrollY / max)) : 0;
      progress.style.transform = `scaleX(${pct.toFixed(4)})`;
    };
    const onScroll = () => {
      if (!raf) raf = requestAnimationFrame(syncProgress);
    };
    addEventListener('scroll', onScroll, { passive: true });
    addEventListener('resize', onScroll, { passive: true });
    syncProgress();
  }

  // Reveal on scroll (opacity and gentle rise; skipped for reduced motion) ---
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
