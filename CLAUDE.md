# CLAUDE.md — working rules for this fork

This repo is a **fork of [Picturesque](https://github.com/denyszorinets/picturesque)** (GPL-3.0-or-later), being turned into a **Photo Review & Print Station** for Windows 10/11. An operator reviews JPEGs arriving from a camera in a Review folder and acts on each one right away:

- **Print (P):** write N uniquely named copies into the Print folder, which external printer software watches, then move the original to Completed.
- **Reject (X):** move the original to Reject.

Everything runs offline. The external printer software owns printing and its own archive folder; this app never touches either.

## Sources of truth

1. **`SRD - Fork Picturesque.md`** is the product spec: behavior, keys, folders, defaults and acceptance criteria. `SRD - Novel Implementation.md` is background only; where the two disagree, the fork SRD wins.
2. **`docs/architecture/`** and its ADRs describe how upstream Picturesque is built (layers, ports, catalog, pipeline). Use them to understand the code. Where the fork SRD changes upstream behavior, write a new ADR rather than silently diverging.
3. **`TODO.md`** tracks progress. Tick items when they land, and add new findings to it in the same commit.
4. If the code, the docs and the SRD disagree in a way the SRD doesn't settle, stop and ask.

Guiding principle (SRD §15): **keep Picturesque's review capabilities, replace its photo-management workflow.** This must not grow back into a library manager.

## Layout

| Path | Role |
|---|---|
| `crates/core` | Domain and pure logic. No I/O, no framework. |
| `crates/app` | Use cases, `api::Api::call` command dispatch, port traits in `src/ports/`. Depends on `core` only. |
| `crates/infra` | Port implementations: SQLite catalog (+ `catalog/migrations/`), decoding (libvips/LibRaw), folder watcher (`watcher.rs`, `notify`). Native types stay here. |
| `crates/devserver`, `src-tauri` | Thin entry points: HTTP (dev only) and Tauri IPC. |
| `ui/` | Svelte 5 + TS + Vite. `src/lib/api` is the only backend access; `src/lib/api/generated` comes from ts-rs. |
| `spikes/` | Throwaway experiments, excluded from the workspace. |

Key upstream pieces this fork builds on:

- **Cull in Place / folder sessions** (ADR-0013): `crates/app/src/sessions.rs`, `pipeline.rs` (`in_place`). This is the foundation for the Review folder.
- **Folder watching:** `crates/infra/src/watcher.rs` triggers `Pipeline::folder_changed`, which calls `scan_source`.
- **Moving files safely with undo and repair:** `crates/app/src/routing/` (ADR-0020): journaled, all-or-nothing moves with rollback, used by Reject and Undo; Print builds on it.
- **Series grouping:** `crates/core/src/grouping.rs`, `series.rs`.

## Hard rules

1. **Never lose or overwrite a photo.** Before an original leaves Review, its destination copy must exist and be verified. No action ever overwrites an existing file; collisions get a new unique name. A failed Print leaves the original in Review.
2. **Never expose partial files to the printer.** Print copies are staged outside the Print folder, on the **same volume** as Print, then renamed in. Moves across volumes are copy, verify, delete.
3. **Hands off the printer.** Never delete, modify or move files in the Print folder once submitted. The two exceptions are Undo Print and Cancel print (of a print that stopped partway), which remove only our own copies that are still there, unchanged (checked by hash). Never touch the printer's archive folder.
4. **No duplicate prints after a crash.** Print and Reject are journaled operations in SQLite. On startup, reconcile the journal with the filesystem; when it's ambiguous, ask the operator rather than regenerate.
5. **Grouping is display only**, with one exception: Print may also reject the rest of the photo's series when the operator leaves "Reject the other photos of the series" ticked (ADR-0023). Otherwise an action on one photo never affects other photos in its series.
6. **Originals are not modified.** Don't rewrite JPEG data or metadata. XMP sidecars are off for this workflow; if any remain, they move with their photo.
7. **Offline, no telemetry.** No network access at all. AI (critic, ONNX, CLIP, faces, taste, insights) was removed per SRD §2.3; don't bring any of it back.
8. **Layers (ADR-0003).** `core` has no I/O. `app` uses port traits only; types from `rusqlite`, libvips, LibRaw, `notify` and Tauri never appear in `app` or `core` signatures. `src-tauri` and `devserver` hold no business logic.
9. **One command API.** Every UI call goes through `Api::call`, reached only via `ui/src/lib/api`.
10. **Generated code is never hand-edited.** `ui/src/lib/api/generated` is written by `cargo test` (ts-rs). Commit it and run `make bindings-check`.
11. **Schema changes only through a new numbered migration** in `crates/infra/src/catalog/migrations/`. Never edit a shipped one.
12. **No new dependency** without checking that its license is GPL-3.0-or-later compatible; note the reason in the commit message. Prefer removing dependencies to adding them.
13. **UI performance.** Grids stay virtualized; no `filter`, `backdrop-filter` or heavy shadows on repeated elements.

## Known gaps in upstream behavior

- **Removed files leave the catalog** (fixed): an in-place scan drops photos whose primary file is gone and forgets their import job, so a file moved back is catalogued again. Duplicate jobs of the removed photo are forgotten too. Folders the scan cannot read are left alone.
- **Re-added files can be ignored.** `offer_job` (`crates/infra/src/catalog/pipeline.rs`) dedupes on path and file details, so a file moved back into Review unchanged would be skipped by the scan. Reject forgets the photo's import job, and Undo runs a scan itself rather than relying on the watcher.
- **No library.** Upstream's library, import copy and path templates were removed (ADR-0018): the app reviews only the open folder, which is the pipeline's single source.
- **No reject move yet.** Upstream's deferred batch move into `_Rejected/` was removed with all culling decisions (ADR-0019), so nothing moves photos today. The fork needs an immediate move to an external folder that also works across volumes. Photos an old version left in `_Rejected/` show as awaiting review.

## Commands

The Makefile assumes a POSIX shell. On Windows, prefer running cargo and npm directly:

```
cargo test -p picturesque-core <filter>     # narrowest first; same for -app / -infra
cargo test --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo fmt --all -- --check
npm run check -w ui; npm run lint -w ui; npm run test -w ui
make bindings-check                          # after changing any type that crosses the API
npx tauri build --bundles msi,nsis           # Windows installer
```

Before declaring a change done, run fmt, clippy, the workspace tests and the UI checks.

## Conventions

- Rust: latest stable (`rust-toolchain.toml`), edition 2024. Follow the crate's existing error types; no `unwrap` outside tests. Table-driven tests. Keep files under ~400 lines.
- Tests first for `core` logic and use cases. File-routing code (Print, Reject, Undo, recovery) gets tests for collisions, partial failure and interrupted operations, using the in-memory filesystem in `crates/app/src/testing.rs`.
- Svelte 5 runes; shared state in `*.svelte.ts` modules with a sibling `*.test.ts`. Icons from `heroicons`. No CSS framework.
- When removing a feature, delete it outright: no feature flags or stubs left "for later". Remove the related settings, UI, docs and dependencies in the same change.
- Update `docs/` in the same change as the behavior when the page still applies; delete pages for removed features.

## Git

- Commit directly on `main`; no feature branches or PRs needed.
- **Never push, force-push or cut a release without the maintainer's explicit go-ahead** in the current conversation.
- Don't create GitHub issues, milestones or releases unless asked.

## Agents and skills

Subagents in `.claude/agents/`; spawn them only where they pay for their cold start:

- `architect` (Opus, read-only): plans for decisions under "Ask before" and file-routing safety, and one review of a finished non-trivial change.
- `tool-caller` (Haiku): noisy runs (tests, clippy, git, gh) reported compactly, and already-decided mechanical edits.
- `docs-writer` (Sonnet): Sphinx docs and ADRs from a settled decision.

Small or clear tasks: the main session just does them. Project skills `architecture`, `development` and `documentation` are read when relevant.

## Ask before

- Changing the catalog schema or the command API / event types.
- Anything that moves, writes or deletes user files beyond what the SRD specifies.
- Changing the print-file naming scheme or the staging location.
- Removing a crate or a large upstream feature not listed in SRD §2.3.

Otherwise, pick the simplest option consistent with the SRD and the architecture docs, and note the choice.
