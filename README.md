# Omini ORION

**Omini Omni-domain Runtime & Intelligent Orchestration Nexus** (also known as **Omini ORION**).

A cross-platform desktop app that gathers everyday tools into one **App Matrix** home
screen, backed by a Rust core engine. Built with Tauri 2, React + TypeScript (Fluent 2)
and Rust.

## Status

**First MVP complete.** Five apps work today:

- **File Transport** — share a folder over the local network with a QR link
- **Quick Pack** — pack files/folders into `.tar.gz`
- **Batch Unzip** — unlock `.zip` archives with a passcode pattern like `XXX{num}`
- **JSON / YAML** — view, edit, format, validate, convert
- **QR Code** — generate QR codes

Not yet built: the MCP server for AI clients, native file pickers, installable bundles.

## Run it

```
pnpm install
pnpm tauri dev
```

## Documentation

Full documentation lives in [`docs/`](docs/README.md) — start with the
[MVP summary](docs/mvp.md), then [architecture](docs/architecture.md) and
[development](docs/development.md).
