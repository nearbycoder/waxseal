---
title: Privacy policy
description: How Waxseal handles information. The free, open-source app keeps your recordings on your computer and sends no telemetry; this website counts visits without cookies.
lede: The short version is that your meetings never leave your computer, and the app collects nothing from you. The long version follows.
updated: 2026-12-30
---

## In brief

- **Your meetings stay on your computer.** Waxseal records, transcribes and summarizes on your own computer. Audio, transcripts and notes are never sent to us or to anyone else.
- **No account, no telemetry, no payments.** Waxseal is free, open-source software under the MIT License. It connects to the internet for two things only: to download its models, and to check for updates, which you can switch off.
- **This website counts visits anonymously, sets no cookies and loads no third-party scripts.** Every font, stylesheet and image is served directly from this static site.
- **You can verify every claim.** The complete source code is public at [github.com/nearbycoder/waxseal]({{repoUrl}}).

## Scope

This policy covers the Waxseal desktop application (v1.0.0 and later) and the static project website at {{siteUrl}}. Waxseal is maintained as an open-source project on GitHub and does not operate user accounts, backend servers for the app, cloud storage or payment processors.

## The Waxseal app

### What stays on your computer

Everything you record, import or create in Waxseal stays on your computer:

- Audio recordings (unless you turn on automatic deletion after transcription)
- Transcripts and speaker labels
- Notes, summaries and edits
- The full-text search index
- Templates, custom vocabulary and preferences

Your library is encrypted at rest with **XChaCha20-Poly1305**. The encryption key is stored in your operating system's keychain (macOS Keychain, Windows Credential Manager, or Linux Secret Service) or, if you set a passcode, wrapped with a key derived from that passcode using **Argon2id**. Where no keychain is available on Linux, the key is stored in a user-readable-only (`0600`) file in your data directory.

We never receive a copy of any of this. We have no way to read, recover or restore your library, and no way to reset a passcode you set.

### What the app sends over the network

Waxseal makes **zero background telemetry, analytics or crash-report requests**. It connects to the internet for these two purposes and no others:

1. **Model downloads.** During first-run setup, and only when you explicitly add or switch a model in Settings, Waxseal downloads speech-recognition (`whisper.cpp`) and language-model (`llama.cpp`) GGUF weights from Hugging Face (`huggingface.co`, which redirects to its CDN download hosts) at fixed addresses, and verifies each downloaded file against a hard-coded SHA-256 checksum before using it. Hugging Face receives the request as any web server would, including your IP address and user agent, under Hugging Face's own privacy policy. Nothing about you or your meetings is included.
2. **Optional update checks.** Shortly after launch, and roughly once a day while running, Waxseal requests a small static JSON manifest from `{{siteUrl}}/updates/latest.json` and verifies its Ed25519 signature against a public key compiled into the app. Only standard HTTP request headers (your IP address and user agent naming the app version) are sent to GitHub Pages. You can turn update checks off at any time in **Settings → Updates**.

Optional links inside the app (such as **Recording-consent guide** or **Third-party notices**) open pages of this website in your default web browser when you click them. Optional meeting detection looks only at local running processes and audio state on your own machine; nothing is sent over the network.

After models are downloaded (or pre-placed offline), Waxseal works 100% offline.

### Recording other people

Waxseal records conversations that you take part in on your own computer. Because we never receive those recordings, you alone hold and control them, along with any personal information they contain about other participants. Recording laws differ by jurisdiction, and you are responsible for obtaining any consent the law requires. Waxseal reminds you before each recording, and our [recording-consent guide](/consent/) explains the common rules in plain language.

## This website

- **Visit counts, no third-party scripts.** This website counts page views and downloads with our own server. It sets no cookies and stores nothing in your browser for this. There are no tracking pixels, advertising tags, social widgets or third-party CDNs on this website. Fonts, styles and images are self-hosted.
- **Hosting.** This static website is hosted on GitHub Pages, and release binaries are hosted on GitHub Releases, both operated by GitHub, Inc. GitHub may log standard technical information (such as IP addresses) to operate and secure its infrastructure. See the [GitHub General Privacy Statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement).
- **Cookies and local storage.** This website sets no cookies. Your browser's `localStorage` remembers only your light or dark theme preference (`waxseal-theme`) on your own device; it is never sent over the network.

## Children

Waxseal is not directed at children under 16, and neither the app nor this website knowingly collects personal information from anyone.

## Changes to this policy

If a future version of Waxseal changes what it sends over the network, this policy and the repository's `PRIVACY.md` and `CHANGELOG.md` will document the change before release.

## Contact and security reports

Questions about privacy or the source code can be opened as an issue on [GitHub]({{repoUrl}}/issues). Security vulnerabilities can be reported privately through [GitHub Security Advisories]({{repoUrl}}/security/advisories/new).
