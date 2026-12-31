# Conventions

## Documentation

- `AGENTS.md` and `CLAUDE.md` are **indexes** — table-of-contents files that link into
  `docs/`. Keep them short; put the detail in a document under `docs/`.
- Every new document in `docs/` must be listed in [`docs/README.md`](README.md).
- Use **Omini ORION** in prose; use the full name once on first mention per document.

## Repository

- Do not commit secrets, credentials, `.env` files, or build artifacts.
- Commit messages: imperative mood, short subject line (≤ 50 chars — enforced by a local
  commit hook), body when useful. No `Co-Authored-By` trailers (also rejected by the hook).

## UI style

- **Components:** always use `@fluentui/react-components` (v9) and `@fluentui/react-icons`
  (Fluent 2). Do **not** import `@fluentui/react` (v8) or use legacy v8 APIs.
- Wrap the app in `<FluentProvider theme={webLightTheme}>`; use Fluent components
  (`Button`, `Card`, `Field`, `Input`, `Textarea`, `Select`, `Table`, `Text`, …) and
  Fluent `tokens` for spacing/colour — no separate custom stylesheet.
- Fluent 2 works out of the box for a Microsoft-style, restrained look; no custom UI
  effects are needed.
- Icons are Fluent system icons from `@fluentui/react-icons` (e.g. `ArrowUpload24Regular`),
  mapped per app in `src/apps/AppIcon.tsx`.
- Colour is reserved for status only: Fluent danger/success status tokens.

## Coding

Stack and layout are described in [architecture.md](architecture.md); commands in
[development.md](development.md). Add language-specific conventions here when decided.
