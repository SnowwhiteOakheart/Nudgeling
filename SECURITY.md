# Security Policy

## Supported Versions

Security fixes are provided for the latest release branch only.

| Version | Supported |
| --- | --- |
| `0.11.x` | :white_check_mark: |
| `< 0.11.0` | :x: |

## Reporting a Vulnerability

Please **do not** report security vulnerabilities through public GitHub issues,
pull requests, or comments.

Instead, report them privately using GitHub Private Vulnerability Reporting:

**[Submit a private security advisory](https://github.com/SnowwhiteOakheart/Nudgeling/security/advisories/new)**

To help us investigate quickly, please include:

- The affected version and component (for example `nudgeling-daemon`, `nudgeling-stage`, or `nudgeling-setup`)
- Your operating system and architecture
- Clear reproduction steps or a minimal proof of concept
- The potential security or privacy impact (and any suggested fix, if you have one)

### What to expect

- We aim to acknowledge reports within **7 days** on a best-effort basis.
- We will investigate, work on a fix, and keep you updated through the private advisory thread.
- Please allow reasonable time for a fix and release before disclosing the vulnerability publicly (coordinated disclosure).

## Security Boundaries and Scope

Nudgeling follows the principle that **the language model never gets ambient
authority**. Key protections (documented in detail in
[ARCHITECTURE.md](ARCHITECTURE.md) §9) include:

- **IPC hardening:** loopback-only WebSocket bind, per-run random session token,
  rejection of browser `Origin` headers, and strict protocol/version checks.
- **Local models stay local:** requests to model servers on the same computer
  ignore proxy settings of the environment.
- **Deleting means deleting:** what the user deletes is wiped from the database
  file, and the backups that could still hold it are deleted as well.
- **Typed tool registry:** tools are categorized as `safe`, `confirm`, or
  `forbidden`. Tools in the `confirm` tier require a GUI click in the speech
  bubble (a spoken or typed "yes" never approves them).
- **Prompt-injection containment:** untrusted external inputs (window/screen
  images, webcam captures, web search results, plugin outputs) prevent further
  tool calls in the same turn and never grant arbitrary shell or file access.
- **Local-first capture:** screen, window, and webcam snapshots are processed
  locally and discarded; images are never sent to a remote model.
- **Restricted app launching:** only entries from the user's allowlist or
  Windows Start menu may be launched, with rate limiting and no model-supplied
  command-line arguments.
- **Verified downloads:** updates for Nudgeling itself, `llama.cpp` and
  `CrispASR` are loaded only after the user agrees, only from their own
  repositories on GitHub, and checked against SHA-256 checksums before use.

### Out of scope / expected trust boundaries

- **User-installed plugins:** as noted in [docs/GUIDE.md](docs/GUIDE.md#plugins),
  plugins execute with the user's own operating system permissions and are not
  sandboxed. Only install plugins you trust.
- **Optional remote providers:** remote LLM providers are off by default; when
  enabled by the user, conversations and remembered details may be sent to the
  configured provider.
- **Unsigned Windows installer warnings:** the installer is currently unsigned
  (tracked as an open item on [ROADMAP.md](ROADMAP.md)).
