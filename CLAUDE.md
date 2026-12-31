# CLAUDE.md

Claude Code entry point for this repository. This file is an index only — the full
documentation lives in [`docs/`](docs/README.md). Shared agent guidance is in
[`AGENTS.md`](AGENTS.md).

## Project

**Omini ORION** — *Omini Omni-domain Runtime & Intelligent Orchestration Nexus*.

## Start here

| Document | What it covers |
| --- | --- |
| [AGENTS.md](AGENTS.md) | Agent index, layout, rules of thumb |
| [docs/overview.md](docs/overview.md) | Project identity, names, current status |
| [docs/mvp.md](docs/mvp.md) | What the first MVP includes and what comes next |
| [docs/conventions.md](docs/conventions.md) | Writing, repo, and commit conventions |
| [docs/architecture.md](docs/architecture.md) | Stack (Tauri + React + Rust), planned layout, boundaries |
| [docs/features/app-matrix.md](docs/features/app-matrix.md) | App Matrix home screen and app catalog |
| [docs/development.md](docs/development.md) | Prerequisites, commands, how to add an app |

## Reminder

- Do not grow this file into a full document. Add detail to `docs/` and link it from the
  table above.
- Build and test commands exist (`pnpm tauri dev`, `pnpm build`, `cargo test -p orion-core`);
  see [`docs/development.md`](docs/development.md).
