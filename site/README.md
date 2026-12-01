# Waxseal website

The marketing site for Waxseal: home, checkout, success, license recovery, changelog,
recording-consent guide, privacy policy, terms and EULA, refund policy, and a 404 page. A
static site, built by a dependency-free Node script (`build.mjs`, Node 22 or later) from `src/`
into `dist/`, and published to GitHub Pages as a project site at
<https://nearbycoder.github.io/waxseal-site/>.

No analytics, no cookies, no third-party fonts or CDNs. The only third-party script is Stripe.js,
loaded on `/buy/` only, and only after the license service answers.

## Commands

| Command | What it does |
| --- | --- |
| `npm run build` | Build `dist/` for production. |
| `npm run dev` | Build with the local license service (`http://localhost:4201`) as the API, serve on <http://localhost:4200/waxseal-site/>, rebuild and reload the browser on every change (including `../CHANGELOG.md` and `../docs/legal/consent-guide.md`). |
| `npm run preview` | Serve the existing `dist/` the way GitHub Pages does (gzip, `404.html`, 10-minute cache). |
| `npm run check` | Check `dist/`: meta tags, canonical URLs, OG images, JSON-LD, internal links and anchors, no third-party resources, sitemap. Add `-- --validate` to run html-validate too. |
| `npm run lighthouse` | Lighthouse (performance, accessibility, best practices, SEO), mobile and desktop, on `/`, `/buy/`, `/success/` and `/privacy/`. Reports go to `review/lighthouse/`. |
| `npm run screenshots` | Full-page screenshots of the home page, light and dark, desktop (1440 px) and phone (375 px), into `review/`. Pass paths for other pages: `npm run screenshots -- / /buy/`. |
| `npm run og` | Re-render the Open Graph images (`src/assets/og/*.png`, 1200×630) and the apple-touch icon. |
| `npm run placeholders` | Render placeholder demo assets for any that are missing (see below). |
| `scripts/publish.sh <checkout>` | Rebuild, check, and copy the site into a checkout of the public repository (see below). |

The scripts that drive a browser (`og`, `placeholders`, `screenshots`, `lighthouse`) need Chrome
or Chromium; set `CHROME_PATH` if it is not in the usual place. `lighthouse` and
`check -- --validate` download Lighthouse and html-validate with `npx`.

## Configuration

`src/data/config.json`:

| Key | Meaning |
| --- | --- |
| `siteUrl` | Public URL of the site root, including the base path. Used for canonical URLs, Open Graph, sitemap and JSON-LD. |
| `basePath` | Path prefix for every internal link (`/waxseal-site` for the project site; `""` for a custom domain). |
| `apiBase` | Origin of the license service. Empty means payments are not configured: the buy page shows the test-mode bar and "Checkout isn't live yet", and recovery is disabled. |
| `devApiBase` | API base used by `npm run dev`. |
| `releasesRepo` | `owner/repo` that hosts the release downloads. |

Environment variables override the file in any mode: `WAXSEAL_API_BASE`, `WAXSEAL_SITE_URL`,
`WAXSEAL_BASE_PATH`, and `PORT` for the servers. For example, to build for a live service:
`WAXSEAL_API_BASE=https://license.example.com npm run build`. The service must list the site's
origin in its `ALLOWED_ORIGINS`.

`src/data/product.json` holds the price (launch and regular, in cents), trial and refund days,
and the number of computers. Every page, the legal drafts and the JSON-LD read from it. The buy
page also updates the shown price from the service's `/api/config` at runtime.

`src/data/release.json` drives the download section: `version`, `prerelease`, the download URL
pattern (`https://github.com/{repo}/releases/download/v{version}/`), and per-platform files. Set
`size` (in bytes) on a file to show its size. To ship a new version, change `version` and rebuild.

## Content

| Page | Source |
| --- | --- |
| Home, buy, success, recover, 404 | `src/pages/*.mjs` (template literals; shared parts in `src/templates/`) |
| Changelog | `../CHANGELOG.md` at build time (a placeholder entry if missing). `## 1.0.0 — 2026-12-01` headings become entries. |
| Recording-consent guide | `../docs/legal/consent-guide.md` at build time (a placeholder if missing), with a "Draft, not legal advice, pending review" banner. |
| Privacy, terms, refund | `src/legal/*.md`, drafts with front matter (`title`, `description`, `lede`, `updated`). `{{price}}`, `{{refundDays}}`, `{{computersWord}}` and similar are filled from `product.json`. Bracketed text such as `[contact email]` is a placeholder for the owner and is highlighted on the page. Each page shows a "Draft, pending review by the owner" banner. |

Markdown is rendered by `lib/markdown.mjs` (CommonMark-style blocks, GFM tables, footnotes,
typographic quotes). Links that start with `/` get the base path.

## Demo assets

The hero and the feature plates use captures from the app, in `src/assets/demo/`, at 2560×1600
(16:10):

`hero.mp4`, `hero.webm`, `hero-poster-light.png`, `hero-poster-dark.png`,
`screen-notes-light.png`, `screen-notes-dark.png`, `screen-recording-light.png`,
`screen-transcript-light.png`, `screen-search-light.png`, `screen-templates-light.png`.

Optional: `hero-dark.mp4` and `hero-dark.webm` are used in the dark theme when present.

Until the real captures land, `npm run placeholders` renders labelled placeholders. It records
each file's hash in `src/assets/demo/.placeholders.json` and never overwrites a file whose hash
no longer matches, so dropping in a real capture is safe. The build warns while any placeholder
is still in use. A missing file never breaks the build: a missing video leaves the poster, a
missing image becomes a labelled box.

The build turns each PNG into responsive WebP files (480–2560 px) with `cwebp`, or `ffmpeg` if
`cwebp` is not installed, cached in `.cache/media/` by content hash. Without either tool the
original PNG is published. The hero video loads only once it is on screen, never autoplays for
visitors who prefer reduced motion or have asked to save data, and always has a pause control.

## Checkout

`/buy/` follows `docs/spec/license-and-payments.md` and `PAYMENTS.md`: `GET {apiBase}/api/config`,
then Stripe's Payment Element (`stripe.elements({ mode: 'payment', amount, currency, appearance })`,
styled from the site's colour tokens and updated when the theme changes), then on submit
`elements.submit()`, `POST {apiBase}/api/checkout` and
`stripe.confirmPayment({ clientSecret, confirmParams: { return_url: <site>/success/ } })`.
A test-mode bar is shown whenever the service reports `testMode: true`, or the API is not
configured or not reachable (the form is then disabled). `/success/` polls `/api/license` every
2 seconds, moves the client secret out of the address bar into session storage, and shows the key,
**Copy** and **Open in Waxseal** (`waxseal://activate?key=…`).

Every page has a Content Security Policy. Pages other than checkout allow scripts, styles, fonts
and images from this site only, and connections to the site and `apiBase`. The checkout page
restricts scripts to this site and Stripe and leaves frames and connections to Stripe's needs.

## Publishing

The public repository (`nearbycoder/waxseal-site`) holds the built site and the release
downloads. To publish:

```sh
git clone git@github.com:nearbycoder/waxseal-site.git ../waxseal-site   # once
site/scripts/publish.sh ../waxseal-site
```

`publish.sh` builds, runs the checks, replaces everything in the checkout except `.git` with
`dist/` and the files in `public-repo/` (the Pages workflow, a README, `.nojekyll`), and stops,
printing `git status`. It refuses a directory that is not a git checkout or whose `origin` is not
`waxseal-site` (override with `WAXSEAL_PUBLISH_ANY=1`). Review, then commit and push yourself.
In the public repository's settings, set Pages to deploy from GitHub Actions.

## Notes

- `robots.txt` is generated, but crawlers only read it at a domain's root, so on a project site
  it has no effect. Submit `sitemap.xml` in Search Console instead.
- GitHub Pages serves every file with a 10-minute cache. CSS and JS URLs carry a content hash
  (`?v=…`) and Subresource Integrity, so a new deploy is picked up at once.
- Fonts (Newsreader, Inter, IBM Plex Mono; SIL OFL 1.1, licenses in `src/assets/fonts/`) are
  Latin subsets with metric-matched local fallbacks, so text does not shift as they load.
