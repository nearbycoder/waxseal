---
title: Privacy policy
description: How Waxseal handles information. The app keeps your recordings on your computer and sends no telemetry; this website runs no analytics. Draft pending review.
lede: The short version is that your meetings never leave your computer. The long version follows.
updated: 2026-11-30
---

## In brief

- **Your meetings stay on your computer.** Waxseal records, transcribes and summarizes on your own computer. Audio, transcripts and notes are never sent to us or to anyone else.
- **The app has no account and no telemetry.** It connects to the internet for two things only: to download its models, and to check for updates, which you can switch off.
- **This website runs no analytics** and sets no cookies of its own. The checkout page loads Stripe's script to take payment.
- **When you buy a license,** we keep your email address, your name if you give it, your license ID and the payment ID, so that we can deliver your license and send it again if you lose it.

## Who we are

This policy covers the Waxseal app and the website at {{siteUrl}}. "We" and "us" mean [Seller's legal name], [postal address]. You can reach us at [contact email].

## The Waxseal app

### What stays on your computer

Everything you record or create in Waxseal stays on your computer: recordings, transcripts, notes and summaries, the search index, your templates and custom vocabulary, and your license key.

Your library (recordings, transcripts, notes and templates) is encrypted at rest with XChaCha20-Poly1305. The encryption key is kept in your operating system's keychain or, if you set a passcode, locked with a key derived from that passcode using Argon2id. Where no keychain is available (some Linux desktops), the key is kept in a file in your account that only you can read. You can have Waxseal delete the audio of each recording or imported file as soon as it has been transcribed.

Your settings, including your license key, are kept unencrypted in Waxseal's settings file, so the app can check your license before the library is unlocked. The license key contains the email address and name it was issued to.

We never receive a copy of any of this. We have no way to read, recover or restore your library, and no way to reset a passcode you set.

### What the app sends over the network

Waxseal connects to the internet for these purposes and no others:

1. **Model downloads.** When you first set Waxseal up, and if you later add a model, it downloads speech-recognition and language-model files from Hugging Face (huggingface.co, which may redirect to its download servers) at fixed addresses, and checks each file against a SHA-256 checksum before using it. Hugging Face receives the request as any web server would, including your IP address and the app's user agent, and its own privacy policy applies to that request. Nothing about you or your meetings is included.
2. **Update checks.** Soon after it starts, and then once a day while it keeps running, Waxseal requests a small public file from this website to learn whether a newer version exists. The request contains nothing about you or your meetings beyond what any web request carries (your IP address, and a user agent naming the app and its version). You can switch update checks off in the app's settings.

Buttons such as **Buy**, **Help** and **Third-party notices** open pages of this website in your web browser, which then works as any website visit does (see below). Meeting detection, when you turn it on, looks only at which apps are running and whether the microphone is in use, on your computer; nothing is sent anywhere.

There is no telemetry, analytics, crash reporting or advertising identifier in the app.

License activation happens offline. Your license key is a signed certificate that Waxseal checks on your computer against a public key built into the app; no server is contacted.

### Recording other people

Waxseal records conversations that you take part in, on your computer. Because we never receive those recordings, you alone hold and control them, along with any information they contain about other people. Recording laws differ from place to place, and you are responsible for obtaining any consent the law requires. Waxseal reminds you before each recording, and our [recording-consent guide](/consent/) explains the common rules.

## This website

- **No analytics or tracking.** There are no analytics, tracking pixels, advertising or fingerprinting scripts on this website. Fonts and other files are served from the site itself.
- **Hosting.** The website is hosted on GitHub Pages, and app downloads are served from GitHub Releases, both operated by GitHub, Inc. GitHub may log technical information, such as IP addresses, to operate and secure its services. See the [GitHub General Privacy Statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement).
- **Cookies and local storage.** We set no cookies. Your browser's local storage remembers your light or dark theme choice on your device; it is never sent to us. After checkout, the success page keeps your payment reference in session storage until you close the tab, so that your license can be shown again if you reload the page.
- **Checkout.** The checkout page loads Stripe.js from Stripe, Inc. to take payment. Stripe may set cookies and collect information about your device to process the payment and prevent fraud. See [Stripe's privacy policy](https://stripe.com/privacy).

## Purchases and licenses

When you buy a license:

- **Stripe processes your payment.** Your card or other payment details go directly to Stripe. We never see or store your full card number.
- **Our license service stores four things:** your email address, your name (if you give one), your license ID and the Stripe payment ID. We use them to deliver your license key, to send it again when you ask through the [recovery page](/recover/), to handle refunds, and to keep the records that tax and accounting rules require.
- **Email.** Your license key is sent to you by email through an email delivery provider, [Owner: name the provider], which processes your address only to deliver the message.

Your license key itself contains the email address and name it was issued to, so treat it as you would any other personal document.

We don't sell your information, and we share it only with the service providers named here, to do the things described here, or when the law requires it.

### How long we keep it

We keep license records for as long as you might need your key re-sent, and payment records for as long as tax and accounting law requires. [Owner: confirm retention periods.]

### Your choices

You can ask us for a copy of the information we hold about you, or ask us to correct or delete it, by writing to [contact email]. If we delete your license record, we can no longer re-send your key, so keep a copy first. Depending on where you live, you may also have the right to complain to a data protection authority.

## Children

Waxseal is not directed at children under 16, and we don't knowingly collect information from them.

## Changes to this policy

If we change this policy, we will update this page and the date at the top. If a new version of the app changes what it sends over the network, the release notes will say so.

## Contact

[Seller's legal name] · [contact email] · [postal address]
