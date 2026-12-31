# AGENTS.md

Index for AI agents working in this repository. This file is a table of contents, not a
full document — details live in [`docs/`](docs/README.md).

## Project

**Omini ORION** — *Omini Omni-domain Runtime & Intelligent Orchestration Nexus*.

## Read these first

| Document | What it covers |
| --- | --- |
| [docs/overview.md](docs/overview.md) | Project identity, names, current status |
| [docs/conventions.md](docs/conventions.md) | Writing, repo, and commit conventions |

## Repository layout

```
.
├── README.md          # Short project intro
├── AGENTS.md          # This index (for agents)
├── CLAUDE.md          # Claude Code entry point, points here
└── docs/              # All detailed project documentation
    ├── README.md      # Documentation index
    ├── overview.md
    └── conventions.md
```

## Rules of thumb

- Keep `AGENTS.md` and `CLAUDE.md` as **indexes**; put new details in `docs/` and link them here.
- The project is greenfield and not installable yet — see [docs/overview.md](docs/overview.md).
- Before adding tooling (language, package manager, tests), document the decision in `docs/`.
