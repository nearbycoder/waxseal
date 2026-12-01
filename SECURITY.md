# Security Policy

Waxseal handles confidential conversations and is encrypted at rest. We take security issues seriously and appreciate responsible disclosure.

## Supported versions

Security fixes are released on the latest `1.x` version of Waxseal.

| Version | Supported |
| --- | --- |
| `1.x` (latest) | Yes |
| `< 1.0.0` (pre-releases) | No — upgrade to `1.x` |

## Reporting a vulnerability

**Please do not report security vulnerabilities in public GitHub issues, pull requests, or discussions.**

Use GitHub's private vulnerability reporting instead:

1. Open [Security Advisories for nearbycoder/waxseal](https://github.com/nearbycoder/waxseal/security/advisories/new).
2. Describe the issue, affected version and operating system, steps to reproduce (or proof of concept), and potential impact.

We will acknowledge reports within 7 days, investigate, and coordinate a fix and disclosure timeline with you.

## Scope

We are especially interested in reports affecting:

- Encryption at rest (`XChaCha20-Poly1305` vault records, `STREAM` sealed audio files, Argon2id passcode key derivation, key zeroization, or keychain storage).
- Unintended network requests or data exfiltration from the app or helper engines.
- Model download integrity (`SHA-256` verification) or update manifest signature verification (`Ed25519`).
- Memory safety or parser issues in audio import, Markdown/PDF/DOCX export, or IPC between `waxseal` and `waxseal-stt` / `waxseal-llm`.
- Bypass of the recording-consent gate or unintended background recording.

## Non-issues

- Local access by a process running as the same OS user while the library is unlocked (or when using key-file fallback without a passcode). See [PRIVACY.md](PRIVACY.md#encryption-at-rest) for Waxseal's threat model.
- Unsigned binary warnings from macOS Gatekeeper or Windows SmartScreen on unsigned open-source builds.
