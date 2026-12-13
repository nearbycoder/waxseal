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
  const darkSources = [...document.querySelectorAll('source[data-dark-source]')];
  const themeMetas = [...document.querySelectorAll('meta[name="theme-color"]')];
  function syncTheme() {
    const dark = isDark();
    if (themeButton) themeButton.setAttribute('aria-pressed', String(dark));
    // Theme-specific screenshots: follow an explicit choice over the system setting.
    const media = d.dataset.theme ? (dark ? 'all' : 'not all') : '(prefers-color-scheme: dark)';
    for (const source of darkSources) {
      if (source.media !== media) source.media = media;
    }
    if (d.dataset.theme) {
      const color = dark ? '#14110E' : '#F6F1E7';
      for (const meta of themeMetas) meta.content = color;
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
    let menuOpen = false;
    const onDocKey = (e) => {
      if (e.key === 'Escape') {
        setOpen(false);
        navToggle.focus();
      }
    };
    const onDocClick = (e) => {
      if (!nav.contains(e.target)) setOpen(false);
    };
    const setOpen = (open) => {
      if (open === menuOpen) return;
      menuOpen = open;
      navToggle.setAttribute('aria-expanded', String(open));
      nav.toggleAttribute('data-open', open);
      if (open) {
        document.addEventListener('keydown', onDocKey);
        document.addEventListener('click', onDocClick);
      } else {
        document.removeEventListener('keydown', onDocKey);
        document.removeEventListener('click', onDocClick);
      }
    };
    navToggle.addEventListener('click', () => setOpen(!menuOpen));
    nav.addEventListener('click', (e) => {
      if (menuOpen && e.target.closest('a')) setOpen(false);
    });
  }

  // Tabs (ARIA tabs pattern with arrow keys, Home and End) -----------------
  for (const root of document.querySelectorAll('[data-tabs]')) {
    const tabs = [...root.querySelectorAll('[role="tab"]')];
    const panels = tabs.map((t) => document.getElementById(t.getAttribute('aria-controls')));
    const select = (tab, focus) => {
      for (let i = 0; i < tabs.length; i++) {
        const t = tabs[i];
        const on = t === tab;
        t.setAttribute('aria-selected', String(on));
        t.tabIndex = on ? 0 : -1;
        const panel = panels[i];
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
    let maxScroll = Math.max(0, d.scrollHeight - innerHeight);
    const syncProgress = () => {
      raf = 0;
      const pct = maxScroll > 0 ? Math.min(1, Math.max(0, scrollY / maxScroll)) : 0;
      progress.style.transform = `scaleX(${pct.toFixed(4)})`;
    };
    const onScroll = () => {
      if (!raf) raf = requestAnimationFrame(syncProgress);
    };
    const onMeasure = () => {
      maxScroll = Math.max(0, d.scrollHeight - innerHeight);
      onScroll();
    };
    addEventListener('scroll', onScroll, { passive: true });
    addEventListener('resize', onMeasure, { passive: true });
    if ('ResizeObserver' in window && document.body) {
      new ResizeObserver(onMeasure).observe(document.body);
    }
    syncProgress();
  }

  // Reveal on scroll (opacity and gentle rise; skipped for reduced motion) ---
  const reveal = [...document.querySelectorAll('.reveal')];
  if (reveal.length && !reduceMotion.matches && 'IntersectionObserver' in window) {
    const vh = innerHeight;
    // Batch all layout reads before mutating classList to avoid forced reflows.
    const visible = reveal.map((el) => {
      const r = el.getBoundingClientRect();
      return r.top < vh && r.bottom > 0;
    });
    let remaining = 0;
    for (let i = 0; i < reveal.length; i++) {
      if (visible[i]) reveal[i].classList.add('is-in');
      else remaining++;
    }
    d.classList.add('reveal-ready');
    if (remaining > 0) {
      const io = new IntersectionObserver(
        (entries) => {
          for (const entry of entries) {
            if (entry.isIntersecting) {
              entry.target.classList.add('is-in');
              io.unobserve(entry.target);
              if (--remaining === 0) io.disconnect();
            }
          }
        },
        { rootMargin: '0px 0px -6% 0px' },
      );
      for (let i = 0; i < reveal.length; i++) if (!visible[i]) io.observe(reveal[i]);
    }
  }
})();
