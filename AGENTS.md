# AGENTS.md

Index for AI agents working in this repository. This file is a table of contents, not a
full document — details live in [`docs/`](docs/README.md).

## Project

**Omini ORION** — *Omini Omni-domain Runtime & Intelligent Orchestration Nexus*.

## Read these first

| Document | What it covers |
| --- | --- |
| [docs/overview.md](docs/overview.md) | Project identity, names, current status |
| [docs/mvp.md](docs/mvp.md) | What the first MVP includes and what comes next |
| [docs/conventions.md](docs/conventions.md) | Writing, repo, and commit conventions |
| [docs/architecture.md](docs/architecture.md) | Stack (Tauri + React + Rust), planned layout, boundaries |
| [docs/features/app-matrix.md](docs/features/app-matrix.md) | App Matrix home screen and app catalog |
| [docs/features/chat-network.md](docs/features/chat-network.md) | Omini Chat Net hub: storage, pairing, views, web console, MCP governance |
| [docs/development.md](docs/development.md) | Prerequisites, commands, how to add an app |

## Repository layout

```
.
├── README.md          # Short project intro
├── AGENTS.md          # This index (for agents)
├── CLAUDE.md          # Claude Code entry point, points here
├── package.json       # Frontend deps/scripts (pnpm)
├── scripts/           # generate-licenses.mjs → src/assets/licenses.json
├── src/               # React + TypeScript UI (App Matrix home screen)
├── src-tauri/         # Tauri shell: commands, capabilities, config
├── crates/orion-core/ # Rust core engine (UI-agnostic modules)
└── docs/              # All detailed project documentation
    ├── README.md      # Documentation index
    ├── overview.md
    ├── architecture.md
    ├── conventions.md
    ├── development.md
    └── features/
        └── app-matrix.md
```

## Status

First MVP complete **with the MCP Streamable HTTP server** (`127.0.0.1:19317/mcp`, 23
tools), the **Download Assistant** (external `aria2c` sidecar over localhost JSON-RPC
2.0), and **Omini Chat Net** (`chat-network`: SQLCipher hub, web console on
`127.0.0.1:19420`, diff child window, `DeleteAuthBanner`, 5 MCP tools) — see
[docs/mvp.md](docs/mvp.md). Not yet built: installable bundles.

## Rules of thumb

- **UI components:** Always use `@fluentui/react-components` (v9) and `@fluentui/react-icons`;
  do not import `@fluentui/react` (v8) or use legacy APIs from v8.
- Keep `AGENTS.md` and `CLAUDE.md` as **indexes**; put new details in `docs/` and link them here.
- The project is greenfield and not installable yet — see [docs/overview.md](docs/overview.md).
- Commands: `pnpm tauri dev`, `pnpm build`, `cargo test -p orion-core` — see
  [docs/development.md](docs/development.md).
- Before adding tooling (language, package manager, tests), document the decision in `docs/`.
