# TODO — Photo Review & Print Station

Progress tracker for the fork. The spec is `SRD - Fork Picturesque.md` (section numbers below refer to it). Tick items as they land; add new findings under the phase they belong to.

## Phase 1 — Fork and simplification

- [x] Fork Picturesque
- [x] Windows build runs
- [x] Check Cull in Place picks up new files while open (works)
- [x] Adapt CLAUDE.md, agents and Claude config for the fork
- [x] Fix: photos moved out of Review stay in the UI (`scan_source` only adds; reconcile catalog rows against the folder, never delete files)
- [x] Remove AI (§2.3), deleting rather than stubbing:
  - [x] Critic: `crates/critic`, `app/critic*`, `core/critic_protocol.rs`, `core/critique.rs`, Makefile `critic-libs`
  - [x] ONNX runtime: `ort` dependency, `crates/ort-dylib`, model downloads and model-management UI (`app/models*`)
  - [x] CLIP, text search, embeddings, similarity (`core/clip*`, `app/search.rs`, `app/embeddings.rs`)
  - [x] Faces and eyes (`core/faces.rs`)
  - [x] Taste, insights; ranking now uses technical scores only
  - [x] Auto-pick removed (settings, `keeper` in the API, filter, badges, stats); old settings with `auto_pick` still load. Note: `photo_score.keeper` stays in shipped migration 0014, unwritten.
  - [x] AI settings and screens (Settings, setup wizard, loupe, filters, search box, Insights tab)
  - [x] AI docs pages and ADR notes (ADR-0006, 0015, 0016 superseded)
  - [x] Keep non-AI perceptual hashing for series (`core/hash.rs`)
  - Note: the AI columns of `photo_score` (`aesthetic`, `eyes_closed`, `faces`, `critique`) stay in shipped migrations and are no longer written.
- [x] Decide what else from upstream goes: library mode, import copy, path templates, originals clean-up, Clean folder, export and the reverse geocoder are removed; Statistics stays
  - Note: the app reviews only the open folder; with none open it is idle on an empty in-memory catalog. Old settings files still load.
  - Note: `drop_missing` also forgets duplicate jobs of a removed photo, so a duplicate is catalogued once its original leaves.
  - Note: the place columns stay in shipped migrations, unused.
- [x] Disable XMP sidecar writing (§10): the writer and Finish folder are removed; existing sidecars are still read on import and move with their photo
- [x] Remove culling decisions (ADR-0019): picks, rejects, star ratings, auto-advance, decision undo/redo, upstream's deferred reject move (`_Rejected/`) and reading decisions from XMP sidecars; `quick-xml` dropped. P, X, U and 0–9 are unbound until Print, Reject, Undo and the copy count. Statistics rank gear by photos in Review.
  - Note: photos an older version moved into `_Rejected/` now show as awaiting review, since the scan walks subfolders.
  - Note: the `decision` and `reject_move` tables stay in shipped migrations 0004/0005/0011, unused.
  - Note: sidecars are still grouped with their photo and listed as files; `.xmp` and `.XMP` next to one photo are now one file on Windows (case-insensitive dedupe in `sidecars_next_to`).
- [x] Windows only: Makefile, CI (one Windows job plus docs) and release (NSIS and MSI); Linux/macOS bundles, the Xvfb smoke test, screenshot generator and upstream website removed
- [x] Docs for the removals: ADR-0018 (review folder only), deleted pages for removed features, README rewritten
  - Note: the docs build (`make docs-check`) has not run; no Sphinx here. Links were checked with a script.
- [x] Run the infra and devserver tests on Windows (all pass; they caught a column-index bug left by the geocoder removal)
- [x] Run the e2e suite on Windows (31 pass)
- [x] Try `npx tauri dev` on Windows by hand
- [x] Windows setup guide (`docs/development/windows-setup.rst`)
- [x] Split `crates/app/src/pipeline.rs` and its tests under the ~400-line guideline

## Phase 2 — Review interface

- [x] Strip AI scores and panels and library-management controls from the review screen (§4.1)
  - [x] Pick/reject/rating controls, flag and rating filters, **Move rejects…** (ADR-0019)
  - Kept: technical quality scores and filters, Activity's Watch / Check now, Statistics and the **Recently imported** sort. The main tab is now **Review**; Re-analyze (toolbar, Settings, `reanalyze_photos`) was removed.
- [x] Maximise preview space; open maximised by default, plus full-screen mode (F / Esc)
- [x] Keep thumbnail strip, series navigation and comparison (grid, loupe series ribbon, compare on C)
- [x] Show filename, position and the count of photos awaiting review
- [x] Inline copy-count selector: default 1, range 1–99, kept between photos (§6.2)
  - Bottom left of the review screen, with − and + buttons; `copies.svelte.ts`. It starts at the default from Settings and resets only when that default changes; it clamps to the maximum.
- [x] Shortcuts (§8): arrows, P, X, + / =, -, 1–9, U, F, Esc; audit conflicts with upstream keys
  - P, + / =, - and 1–9 had been freed by ADR-0019; the copy keys also work in compare and the loupe. Shortcuts are not configurable (§8 "where practical"); not planned.
  - Note: Space toggles the focused photo in the selection (grid), so arrows and Space build a selection for C; keep it when P/X change meaning.
- [x] Series grouping default threshold of 10 seconds (§5.1)
- [x] Check new arrivals don't jump the current position or break series (§4.3)
  - Found: the timeline sorted newest first and tracked the selection, focus and loupe by list index, so every arrival from the camera shifted them onto another photo; a refresh also loaded only as many photos as before, dropping the last loaded ones. Photo ids stay stable across rescans (pipeline test). Now: oldest first by default (a sort saved in the session still loads), and a refresh remaps selection, focus and loupe by photo id; the loupe reloads its series ribbon when the series grows.

## Phase 3 — Immediate file routing

- [x] Settings: Review, Print, Reject and Completed folders, with validation (no overlap, no watching our own output) (§3)
  - Review is `open_folder` (Open folder… and Settings → Change… are the same); `print_folder`, `reject_folder`, `completed_folder` are `null` until chosen, and `null` in `update_settings` clears one. Each must be an existing writable folder; the four must differ and none may be inside another (lexical, case-insensitive on Windows, `core::paths`; links are not resolved). `open_folder` is refused when it overlaps an output folder. The Review screen shows a notice until all three are set.
  - Print and Reject must re-check, when they run, that their folders still exist and are writable (settings check them only when saved).
- [x] Settings table from §11 (defaults, persisted)
  - Done: the four folders, default/maximum copy count (`copies`, 1/99), auto-advance (`auto_advance`, on) and confirm before rejecting (`confirm_reject`, off) are stored and editable; Reject uses auto-advance and the confirmation, Print uses the copy count and auto-advance. Series threshold already existed (10 s).
  - Decided (maintainer): switches for the rest, each on by default. `apply_orientation`: off renders previews from the stored pixels (`ImageDecoder::render`'s `upright`); the cached images carry it in their name (`<hash>-stored.jpg`), so both kinds are kept and a change shows at once (the UI adds `?stored` to image URLs). Analysis always uses the upright preview. `reopen_last_folder`: off clears `open_folder` at startup (the folder stays first in the recent list); recovery runs either way. `start_maximized`: the window is created hidden and `src-tauri` maximises it, if on, before showing it; it applies at the next start. No migration: settings are JSON with serde defaults.
- [x] Operation journal in SQLite (new migration; ask before schema change) (§9.3)
  - Decided (maintainer, 2026-12-11): migration `0021_operations.sql` with `operation` (kind reject/print/undo; state running/committed/failed/attention/undone; photo name, copies, error, times) and `operation_file` (move/copy/remove; src, temp, dst, content hash (BLAKE3, as the catalog uses), size; planned/staged/placed/done/skipped). Every step is journaled before it happens; files are checked against the hash on recovery.
  - Staging: a separate **Staging folder** setting, validated to be on the Print folder's drive and not inside (or containing) any of the four folders.
  - Print names: `<stem>_NNN<ext>`, continuing the numbering past names already in Print, in staging or in the journal (`IMG_1234_003.JPG` after `_001`/`_002`); the extension keeps the original's case.
  - Prints are byte-identical copies of the original (§6.3).
  - A print that stops after some copies reached Print: the original stays in Review and the operator chooses "send the remaining" or "cancel" (cancel removes only our copies still in Print).
  - Rejects go flat into Reject, `unique_stem` suffix on collision; Undo restores to the photo's original place, even if another Review folder is open.
  - Undo (U) keeps stepping back through earlier actions that can still be undone.
- [x] Print (P): stage N copies on the same volume as Print, verify, rename in, then move the original to Completed (§6)
  - `routing/print.rs`, `resolve.rs`; commands `print_photo`, `open_operations`, `resolve_operation`; error code `print_incomplete`. Only JPEGs (`.jpg`/`.jpeg`) print; a RAW-only photo is refused. Staging and Print on one drive is checked again when printing.
  - A print stopped after a copy reached Print, or whose original could not reach Completed, stays `attention`: the dialog offers Send the remaining (no copy is sent twice) or Cancel print (removes our copies still in Print, by hash; lists consumed ones). Print, Reject and Undo are refused while any operation is open. A copy step past `planned` whose staged copy is gone counts as published (the rename is atomic) and is never staged again; Finish checks the originals first, even when every copy is in Print. Journal names compare without case on Windows. One instance per data folder (`picturesque.lock`, std `File::try_lock`).
  - Each selected photo is its own print, in turn; the first failure stops the rest (as Reject).
- [x] Unique print filenames (`IMG_1234_001.jpg`…, with a fallback on collision) (§6.3)
- [x] Reject (X): immediate move to Reject, with collision-safe naming (§7)
  - Each selected photo is its own operation, one after another; the first failure stops the rest. One routing operation runs at a time (a global lock).
- [x] Moves across volumes: copy, verify, delete
- [x] Remove the catalog row in the same operation as the move; update the UI and series
- [x] Auto-advance after an action (Print and Reject)
- [x] Optional reject confirmation (off by default)

## Phase 4 — Recovery and reliability

- [x] Undo (U) for Reject: move the photo back and restore its catalog row directly (`offer_job` dedupe would skip it)
  - Undo forgets the photo's import job when rejecting and runs a scan of the open folder itself, synchronously, so the photo is catalogued again with a new id.
  - A stale `.picturesque-partial` left by a crash no longer blocks its name: startup recovery removes it (at journaled names only).
- [x] Undo for Print: remove copies still in Print, restore the original; explain when copies were already consumed (§9.1)
  - The originals move back first; copies are removed only after, and only when they hold the journaled hash. A copy missing, changed or locked (the printer reading it) is reported as consumed, not an error.
  - A scan reads the journal first and leaves every src/temp/dst of an open (`running`/`attention`) operation alone: a photo being moved is neither dropped nor catalogued again as a leftover JPEG halfway through.
- [x] Startup recovery: reconcile the journal with the filesystem; ask the operator when it's ambiguous, never regenerate prints silently
  - `routing/recover.rs`, run by `Host::start` (`Api::recover`) before the first scan, under the routing lock. Files are found by hash at src/dst; a file with another hash is never touched.
  - Reject / undo of a reject: all at dst → roll forward and commit (reject forgets the photo); all at src or dst → put back, `failed`; a file missing or src taken → `attention` with where each file is.
  - Print: no copy published → originals back, our staged copies removed, `failed`. Some published and every original in Completed → commit, taken copies listed. Otherwise originals back in Review, checked staged copies kept, `attention` ("k of N copies reached the Print folder before the app stopped"); finish/cancel apply and finish never re-copies a published step.
  - Undo of a print: originals all in Review → remove our copies still in Print, commit (print `undone`); else originals back to Completed, `failed`.
  - Partials swept only at journaled names, only when ours (hash, or shorter than our file) and only once every file is complete elsewhere. Recovery is idempotent: tested with a crash at every write, then at every write of recovery.
  - `resolve_operation` `dismiss` re-runs recovery on an `attention` reject/undo: closed (`failed`) when its files are back, committed when all moved forward, else refused with where each file is; refused for a print. The UI shows a dialog with "I've fixed it".
  - Recovery settles every open op (`running` and `attention`) at startup: a crash inside Finish is committed or put back; a reject waiting for an unplugged drive closes when it is back. A waiting print stays `attention` with a fresh message and no report line. A recovered commit keeps its report line as history.
  - Finish refuses once a cancel was started (a copy step `skipped`); Cancel journals each step `skipped` before removing its copies, re-checks skipped steps, never touches the originals and says where they are. Finish alone requires the originals in Review.
  - A `planned` copy step's Staging temp (journal-reserved, app-owned folder) is removed whatever its hash: a torn full-size copy no longer blocks Finish.
  - `recovery_report` returns what recovery did once; the review screen shows it in the banner.
  - Open: recovery runs only at app start, not when another folder is opened (a crash cannot happen between). A recovery step that fails (a locked file) leaves the op `attention` rather than retrying; the operator fixes and dismisses (or, for a print, finish/cancel).
- [x] Wait for incoming JPEGs to be stable and readable before showing them (§9.2)
  - `pipeline/settle.rs`: a scan offers a photo only once its files' sizes and modification times are unchanged at two looks `SETTLE` (2 s, `pipeline/schedule.rs`, also the watcher's quiet time) apart; a photo still settling schedules its own rescan, so no further watcher event is needed. Undo's restored photo is trusted (complete) and catalogued at once; `run_imports` (tests/tools) scans as settled; unit tests use no delay.
  - A read that fails while the file is still changing reports "changed since it was found" and is retried by the next scan; a settled file that cannot be read fails once with its reason (the corrupt-JPEG error the Activity view shows).
  - Settled is not enough: a file still open for writing (`FileSystem::in_use`, a share-read open on Windows) settles again, and a JPEG must have SOI and EOI (last 64 KiB, `ports::fs::jpeg_complete`). A settled JPEG without EOI is looked at 3 more times, then fails as "the JPEG is incomplete"; Print refuses a JPEG without EOI. RAW untouched.
  - A photo rewritten after it was catalogued replaces its stale catalog row (it used to fail "in the catalog but cannot be found" and block Print/Reject forever).
  - `drop_missing` re-reads the journal before removing anything, so a Reject/Print starting mid-scan keeps its photo; it checks against the listed paths (no `exists()` per photo) and mtimes come from the listing. Paths compare case-insensitively on Windows. Settle delay is `PipelineDeps::settle` (no `cfg!(test)`); `resolve_operation` requests a scan.
  - Open: `in_use` is always false off Windows (no sharing modes); a camera that leaves an embedded thumbnail's EOI in the last 64 KiB of a cut file passes the check (`ponytail:` in `core::media::jpeg_complete`).
- [x] Error handling: locked files, disk full, permissions, missing folders, corrupt JPEGs
  - Audited per action in `docs/development/error-handling.rst` (failure × Print / Reject / Undo / Finish-Cancel / scan / recovery, with the test for each cell).
  - Print refuses up front when the drive of Staging (and Print) lacks room for N copies, or the drive of Completed lacks room for the photo when it is copied there (`routing/checks.rs`, `available_space`); a drive whose free space cannot be read is left to the copy, which still fails safely.
  - A file or the whole Review folder gone (moved, drive unplugged) is refused with "… Nothing was moved." instead of "no longer in Review … It is still in Review.". Undo's folder checks now say where the photo is ("It is still in the Reject/Completed folder"); a copy that cannot enter Print names the file; Cancel blocked by a staged copy says what to do.
  - A Review folder unplugged or unreadable shows *Importing paused: the Review folder … cannot be read …* on the review screen (`import-paused`), even with nothing queued; once it is back the notice clears, the watch is renewed and the folder is scanned.
  - Open: real Windows error texts other than sharing violation, disk full and permission denied show the OS text; check on a clean install (Phase 5).
- [x] Tests: collisions, partial failure, interrupted operations, cross-volume moves, simulated printer consumption
  - Gaps filled in `routing/tests/errors.rs` and `pipeline/tests/sources.rs` (up-front space, read-only Staging/Print/Review, unplugged Review, undo disk full and undeletable across volumes, undo print locked/moved/read-only/full, Finish with a full disk, Cancel blocked, Completed and Review collisions on print and its undo). `MemFs::set_space_unknown` and `set_readable` added.

## Phase 5 — Packaging and deployment

- [x] Windows installer (`npx tauri build --bundles 'msi,nsis'`)
  - Built 2026-12-12: `target/release/bundle/msi/Picturesque_0.2.0_x64_en-US.msi` (23 MiB) and `target/release/bundle/nsis/Picturesque_0.2.0_x64-setup.exe` (17 MiB). In PowerShell quote the bundles value (`'msi,nsis'`), or it is split into two arguments.
- [ ] Test on a clean Windows install
- [ ] Verify with the actual printer software
- [x] Docs: setup and routine use; remove upstream pages that no longer apply
  - `docs/guide/` (station setup, daily use) leads the index; no page described a removed feature, so none were deleted. Error-handling matrix: `docs/development/error-handling.rst`. Still upstream-worded until the rebrand: page titles, `conf.py`, install and troubleshooting pages. Sphinx has not been run here (not installed).
- [x] Rebrand app name, icon and README (keep GPL notices and upstream credit): LionsLens, see Station testing (2026-12-13)

## Station testing (2026-12-12)

From `TestingNotes.md`, v0.3.0 on the station.

- [x] 3 Thumbnails showed photos already rejected, while the loupe showed the real one. Cause: `photo.id` is a plain rowid, so SQLite gave the next arrival the id of the photo just rejected or printed; image URLs are by id, and the grid key (index and id) kept the old `<img>` and its cached image. Fixed: migration 0022 (`photo_id_mark`, ids never reused, also across restarts), `PhotoSummary.version` (first 12 hex digits of the shown file's hash) carried by image URLs as `?v=`, and in the grid key. Tests: `infra/tests/catalog.rs::photo_ids_are_never_reused`, `migrations::the_id_mark_starts_at_the_highest_photo`, `routing/tests::a_photo_arriving_after_a_reject_never_takes_its_id`, `transport.test.ts`, `pair-view.test.ts`, `Tile.test.ts`, `e2e/arrival-after-reject.spec.ts`.
- [x] 4 Images appeared more slowly than they were copied. Cause: each change pushed the folder's scan 2 s back, so nothing was scanned until the whole transfer stopped (photo 1 of 20 showed 14 s after its write). Fixed: a change schedules a look 0.5 s later without postponing it (`schedule::LOOK`), each photo still settles on its own (`SETTLE` and the readiness checks unchanged); the worker sends progress as soon as it runs out of photos; the grid refreshes every 0.5 s while photos arrive (was 1.5 s). Measured write → thumbnail 7–14 s before, 2.4–2.9 s after (`infra/tests/arrival_latency.rs`, ignored). Regression: `pipeline/tests/burst.rs` on a fake clock.
- [x] 1 Buttons for people who do not use keyboard shortcuts, and clearer copies. Done: an action bar fixed along the bottom of the review screen, the loupe and compare (`ActionBar.svelte`): − / **Copies: N** / +, **Print N copies** (green, singular for 1, "each (3 photos)" with a selection), **Reject** (red), **Undo**, each at least 44 px high with its key in small text. Same targets as the keys; off with a tooltip reason when nothing is selected or a folder is missing (`session.ts::actionBlocked`), and while an action runs. Undo stays on (nothing cheap says whether there is anything to undo); the message says *Nothing to undo.* The toolbar copy control moved into the bar. Tour step added. ADR-0021. Tests: `ActionBar.test.ts`, `session.test.ts`, `e2e/reject.spec.ts` (buttons), `e2e/print.spec.ts`.
- [x] 2 Confirm copies before printing. Done: setting `confirm_copies` (on by default; Settings, **Printing**). P or Print opens a dialog (`PrintDialog.svelte`, state in `print-prompt.svelte.ts`) prefilled with the bar's count, selected so typing replaces it; ↑ ↓ and − + change it, digits are typed (above the maximum becomes the maximum, other invalid input shown inline and not printable), Enter prints, Esc cancels; review keys are suppressed while it is open. The count chosen is for that print only: the bar's count does not change. SRD §6.1 updated. Tests: `print-prompt.test.ts`, `ActionBar.test.ts` (dialog), `SettingsPanel.test.ts`, `settings/tests/folders.rs`, `e2e/print.spec.ts`. Screenshots: `docs/_static/action-bar.png`, `docs/_static/print-dialog.png`.
- [x] 5 Filter for recently printed photos. Done as a **Printed** tab next to Review (`ui/src/lib/printed/`): today's prints and reprints newest first, grouped by day, **Show more** for the day of the newest earlier print (one `limit` 1 query); the list reloads when the local date changes while it is shown; thumbnail from Completed (`printed/{size}/{operation}`, rendered only while the file holds the journaled hash), name, local time, copies, a Reprint badge, and a green **Reprint** button (off, *No longer in Completed*, when the JPEG is gone). Reprint (`reprint_photo`) writes N more copies from Completed, which keeps the photo; it is a `print` operation with copy steps only (no schema change; `Operation::is_reprint` is a print with no photo and no move, relying on "a normal print always moves its JPEG"), so staging, the unfinished-print dialog, recovery and Undo are the print's. Listing: `printed_photos` (`since` must be `%Y-%m-%dT%H:%M:%SZ`) over the new journal port method `committed_prints`, which stops at the first operation older than `since` and loads all listed files in one query; `printed/...` images only for committed prints. Also fixed: Undo of a reprint had no file to restore and stopped before commit. U works on the Printed tab. SRD §6.6 and §9.1, ADR-0022. Tests: `routing/tests/reprint.rs`, `routing/tests/printed.rs`, `routing/tests/reprint_crash.rs`, `infra/tests/journal.rs::committed_prints_*`, `printed.test.ts`, `print-prompt.test.ts`, `routing.test.ts`, `session.test.ts`, `transport.test.ts`, `e2e/reprint.spec.ts`. Screenshot: `docs/_static/printed-tab.png`. Known: statistics count reprints as prints; a reprint has no link to its print beyond name and hash.
- [x] Journal name checks are indexed: migration `0023_operation_file_names.sql` (maintainer-approved 2026-12-12) adds NOCASE indexes on `operation_file.dst` and `temp`, and a plain one on `temp`, so `dst_used` never scans the journal. Test: `migrations::journaled_name_checks_use_an_index` (EXPLAIN QUERY PLAN; fails with `SCAN operation_file` without it).

## Station testing (2026-12-13)

- [x] Renamed to LionsLens (name, identifier, icon); crates keep their names.
- [x] Loupe shows the best of the series (★ Best next to the name, accent frame in the ribbon).
- [x] Print can reject the rest of the series (checkbox in the print dialog, setting `reject_rest`, one Undo; migration 0024, ADR-0023).
- [x] Prints left in the paper pack (action bar and Printed tab, editable, warns in the print dialog) and prints per day (Statistics, Printed day headings); counted from the journal, no schema change. ADR-0024.

## Acceptance (§13)

To be ticked by the maintainer on the station. Automated evidence so far (2026-12-12): 1 installers build; 3 `pipeline/tests/arrivals.rs`, `e2e/arrivals.spec.ts`; 4–5 `e2e/series.spec.ts`, `e2e/compare.spec.ts`; 6–7 `routing/tests/print.rs::prints_copies_and_moves_the_original_to_completed`, `e2e/print.spec.ts`; 8 `e2e/reject.spec.ts`; 9 `routing/tests/errors.rs::print_and_its_undo_never_overwrite_a_name_in_completed_or_review` and the no-replace rename tests in `infra/src/fs.rs`; 10–11, 13 `routing/tests/print_crash.rs`, `recover.rs`, `recover_resolve.rs`; 12 `routing/tests/print_undo.rs`; 14 no AI crates in the dependency tree; 15 the shipped app has no HTTP client (the CSP allows only `self` and the image protocol; axum is in the dev-only devserver). See `docs/development/error-handling.rst`.

- [ ] 1 Builds and runs on Windows 10/11
- [ ] 2 Opens a folder with Cull in Place
- [ ] 3 New JPEGs appear without a restart
- [ ] 4 Browse individually and in series
- [ ] 5 Compare within a series
- [ ] 6 P with 1 copy: one JPEG in Print, original in Completed
- [ ] 7 P with 3 copies: three JPEGs in Print, original in Completed
- [ ] 8 X moves the original to Reject
- [ ] 9 Nothing is ever overwritten
- [ ] 10 No partial files are exposed to the printer
- [ ] 11 A failed print leaves the original in Review
- [ ] 12 Undo works while the files are still available
- [ ] 13 Graceful recovery from an unexpected shutdown
- [ ] 14 No AI models or dependencies are required
- [ ] 15 Works offline
