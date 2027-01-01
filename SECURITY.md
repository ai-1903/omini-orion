# Security Policy

This document serves two purposes: it is the **GitHub Security Policy** for Omini
ORION (Omini Omni-domain Runtime & Intelligent Orchestration Nexus) and the
**security review guide** for automated and human code reviewers (including Codex).

## Supported Versions

Only the latest code on `main` and the current `0.1.x` pre-release line receive
security fixes.

| Version / branch | Supported          |
| ---------------- | ------------------ |
| `main`           | :white_check_mark: |
| `0.1.x` (pre)    | :white_check_mark: |
| Older releases   | :x:                |

## Reporting a Vulnerability

**Do not open a public GitHub issue for security vulnerabilities.**

Report them through **GitHub Private Vulnerability Reporting**:

1. Open the repository on GitHub.
2. Go to the **Security** tab → **Report a vulnerability**.
3. Fill in the private advisory form with:
   - **Steps to reproduce** — a minimal, concrete reproduction path.
   - **Impact** — what an attacker could achieve and under which conditions
     (local access, network reachability, user interaction required, etc.).
   - Affected version(s) / commit, platform, and any relevant logs or proof of
     concept (redact real secrets).

We make a **best-effort response within 72 hours**. Please allow time for triage,
a fix, and coordinated disclosure before any public discussion.

## Security Boundaries

Omini ORION is a local-first desktop application. Its trust boundaries are:

- **Loopback-only local services.** The MCP Streamable HTTP server
  (`127.0.0.1:19317/mcp`), Omini Chat Net's integrated chat server
  (`127.0.0.1:9500`) and web console (`127.0.0.1:9501`), and the `aria2c`
  JSON-RPC endpoint bind to the loopback interface only by default. Never bind
  these services to public interfaces without an explicit, documented opt-in.
- **Encrypted storage.** Omini Chat Net stores its data in a SQLCipher database
  encrypted with AES-256. Encryption keys must never be written to logs,
  committed to the repository, or exposed through API responses.
- **Explicit user authorization for destructive operations.** Destructive MCP
  operations (for example deletes) require explicit authorization from the
  desktop user via the `DeleteAuthBanner` confirmation flow. Do not bypass or
  weaken this gate.
- **Isolated sidecar processes.** `aria2c` runs as an external sidecar process,
  never linked into the application binary, and is driven over localhost
  JSON-RPC 2.0 only.

## Code Review Security Guidelines

These rules apply to every change, whether the reviewer is an automated tool or a
human. A change that violates them should be rejected or fixed before merge.

### Path traversal

- Archive extraction (zip/tar unpack, Batch Unzip), attachment and avatar
  serving, and LAN folder sharing must never write or read outside their
  designated roots.
- Always **canonicalize** resolved paths and verify they remain inside the
  intended base directory, or strictly **validate entry basenames** (reject
  `..`, absolute paths, and drive-prefixed entries) before touching the
  filesystem.

### Secrets and keys

- Never **hardcode** API keys, encryption keys, pairing secrets, tokens, or
  passwords in source, tests, fixtures, or configuration committed to the
  repository.
- Never **log** secret material. Redact or mask values before writing them to
  any log or error message.
- Always **mask keys in API responses** (e.g. show only a prefix or suffix) so
  that MCP tools, web consoles, and IPC surfaces cannot exfiltrate full secrets.

### XSS in the frontend

- Markdown and any HTML rendered in the React UI must be sanitized before
  injection; never insert unsanitized HTML (no raw `innerHTML` /
  `dangerouslySetInnerHTML` with untrusted content).
- Never render `javascript:` (or other script-capable) URLs as clickable
  links or redirect targets from untrusted input.

### Command injection

- When spawning sidecars (`aria2c`, helpers) or opening external URLs, never
  build a shell command string from untrusted input. Pass argument vectors
  directly (no `sh -c` concatenation), and allowlist or strictly validate
  URLs, file names, and flags.
- Treat every path, filename, or option that crosses from UI / MCP / network
  input into a process invocation as untrusted.

When in doubt, prefer the stricter option and document the residual risk in the
pull request.
