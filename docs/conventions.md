# Conventions

## Documentation

- **Language:** all repository documentation, code comments, and agent task prompts are in
  **English**; the user-facing app UI copy is in **Simplified Chinese (简体中文)**.
- **Layout:** the app uses a native desktop-app responsive layout — a sticky top bar and
  grid/flex panels that adapt through CSS breakpoints (see `src/components/TopNavBar.tsx`,
  which progressively collapses nav icons, dividers, and the brand title as the window
  narrows).
- **Brand lockup:** the custom Omini SVG wordmark lives at `src/assets/logo.svg` and is
  paired with the ORION title in the top bar.
- `AGENTS.md` and `CLAUDE.md` are **indexes** — table-of-contents files that link into
  `docs/`. Keep them short; put the detail in a document under `docs/`.
- Every new document in `docs/` must be listed in [`docs/README.md`](README.md).
- Use **Omini ORION** in prose; use the full name once on first mention per document.
- **Brand registry:** proper nouns (`Omini`, `Omini ORION`, standalone brand
  `Omini Net`) and URLs (`repoUrl`, `poweredByUrl`) come from the single-source
  `brand.json` at the repo root — consumed by `crates/orion-core/src/brand.rs`
  (compile-time embed) and `src/lib/brand.ts`. Do not hard-code these strings elsewhere;
  add new brand facts to `brand.json` instead.

## Repository

- Do not commit secrets, credentials, `.env` files, or build artifacts.
- Commit messages: imperative mood, short subject line (≤ 50 chars — enforced by a local
  commit hook), body when useful. No `Co-Authored-By` trailers (also rejected by the hook).

## UI style

- **Components:** always use `@fluentui/react-components` (v9) and `@fluentui/react-icons`
  (Fluent 2). Do **not** import `@fluentui/react` (v8) or use legacy v8 APIs.
- **Theme & Brand Colour:** wrap the app in `<FluentProvider theme={webLightTheme}>` using
  Microsoft Blue brand tokens (`tokens.colorBrandBackground`, `tokens.colorBrandForeground1`,
  `tokens.colorBrandBackground2`, etc.) and Fluent neutral/status tokens. No external custom
  CSS frameworks.
- **Motion:** every major surface and interactive component (top bar mega menus, page/panel
  transitions, cards, drop zones, alerts, result tables) uses Fluent 2 motion primitives
  (`createPresenceComponent`, `createMotionComponent`, and `motionTokens`) from
  `@fluentui/react-components` — see `src/components/Motion.tsx`.
- **File / Folder Inputs:** prefer the shared `DropZone` component (`src/components/DropZone.tsx`)
  supporting drag-and-drop, click-to-select, and manual path fallback for **source**
  files/folders. For **output / destination** paths (archive output, extraction directory,
  receive directory) use `PathPickerField` (`src/components/PathPickerField.tsx`) — an
  input plus a native browse button (`save` / `folder` / `file` modes) instead of a bare
  text input.
- **Icons:** use Fluent system icons from `@fluentui/react-icons` (e.g. `ArrowUpload24Regular`),
  mapped per app in `src/apps/AppIcon.tsx`.
- **Status Colours:** use Fluent semantic status tokens (`colorStatusSuccess*`,
  `colorStatusDanger*`, `colorStatusWarning*`) for verification, errors, and live service states.

## Coding

Stack and layout are described in [architecture.md](architecture.md); commands in
[development.md](development.md). Add language-specific conventions here when decided.
