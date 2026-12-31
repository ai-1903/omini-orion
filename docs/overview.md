# Overview

## Names

- **Full name:** Omini Omni-domain Runtime & Intelligent Orchestration Nexus
- **Short name:** Omini ORION
- Use **Omini ORION** in user-facing prose; use the full expansion once on first mention
  per document.

## What it is

Omini ORION is an omni-domain runtime and intelligent orchestration nexus — a
cross-platform desktop app that gathers the tools the user needs into one **App Matrix**
home screen, backed by a Rust core engine, and (planned) an MCP server through which AI
clients can drive the same capabilities.

## Status

**First MVP complete (2026-12-31).** Working desktop app: App Matrix UI (Tauri 2 + React +
Fluent 2) with five apps — File Transport, Quick Pack, Batch Unzip, JSON / YAML, QR Code —
backed by the unit-tested `orion-core` Rust engine. Not yet built: the MCP server, native
file pickers, installable bundles. See [mvp.md](mvp.md).

## Decisions log

Record notable decisions (language, package manager, test runner, directory layout, CI) here
with a short rationale so agents and contributors can see why things are the way they are.

| Date | Decision | Rationale |
| --- | --- | --- |
| 2026-12-31 | Cross-platform desktop app: Tauri 2 shell + React/TS UI + Rust core engine in its own crate | Runs on Windows, macOS, Linux; engine kept UI-agnostic — see [architecture.md](architecture.md) |
| 2026-12-31 | ORION is a general "run everything I need" runtime and hosts an MCP server for AI clients | AI connects to ORION via MCP; the MCP server is the programmatic surface |
| 2026-12-31 | pnpm for the frontend; no separate CLI or headless mode | Desktop app + MCP server cover the need |
| 2026-12-31 | UI built with Fluent 2: `@fluentui/react-components` v9 + `@fluentui/react-icons` only; no v8 | Restrained, Microsoft-style out of the box; rule recorded in AGENTS.md |
| 2026-12-31 | App-like chrome: no web-style header, brand name or clock in the UI | It is a desktop app, not a website; the matrix is the first screen |
