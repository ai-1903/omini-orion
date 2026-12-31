# Omini ORION

**Omini Omni-domain Runtime & Intelligent Orchestration Nexus** (also known as **Omini ORION**).

A cross-platform desktop app that gathers everyday tools into one **App Matrix** home
screen, backed by a Rust core engine. Built with Tauri 2, React + TypeScript (Fluent 2)
and Rust.

## Status

**First MVP complete, including the local MCP server, the Download Assistant, and
Omini Chat Net.** Nine apps work today:

- **File Transport** — Omini Net peer-to-peer transfer plus HTTP folder share with a QR link
- **Quick Pack** — pack files/folders into `.tar.gz`
- **Batch Unzip** — unlock `.zip` archives with a passcode pattern like `XXX{num}`
- **File Checksum** — compute and compare MD5 / SHA-256
- **JSON / YAML** — view, edit, format, validate, convert
- **QR Code** — styled QR Studio (text / URL / WiFi) with SVG and PNG export
- **Download Assistant** — Motrix-style downloads over an external `aria2c` sidecar (HTTP/HTTPS, Magnet, `.torrent`)
- **MCP Server** — Streamable HTTP on `127.0.0.1:19317/mcp`, 23 tools for AI clients
- **Chat Network** — Omini Chat Net: SQLCipher hub with a web console on `127.0.0.1:19420`, conflict diff windows, and authorized-delete banners

Not yet built: installable bundles.

## Run it

```
pnpm install
pnpm tauri dev
```

## Documentation

Full documentation lives in [`docs/`](docs/README.md) — start with the
[MVP summary](docs/mvp.md), then [architecture](docs/architecture.md) and
[development](docs/development.md).
