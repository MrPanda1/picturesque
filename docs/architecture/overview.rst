Overview
========

Picturesque is a desktop application that reviews the photos of one folder
where they are and helps the user review them: it groups shots into series, scores
each photo, and highlights the best ones. Everything runs locally; no photo
or metadata leaves the machine.

System context
--------------

.. mermaid::

   flowchart LR
     user([Photographer])
     subgraph machine[User's computer]
       app[Picturesque]
       folder[(Review folder<br/>photos)]
       catalog[(Catalog<br/>SQLite + caches)]
     end

     user --> app
     app -- reads --> folder
     app <--> catalog

- **Review folder** holds the photos. Picturesque catalogs them where they
  are and never copies, renames, moves or deletes them. XMP sidecars are
  neither read nor written
  (:doc:`ADR-0018 </architecture/decisions/0018-review-folder-only>`,
  :doc:`ADR-0019 </architecture/decisions/0019-no-culling-decisions>`).
- **Catalog** is the application's own state: photo records, metadata,
  scores, series, thumbnails and perceptual hashes
  (:doc:`ADR-0004 </architecture/decisions/0004-sqlite-catalog>`).

Main workflows
--------------

Scan
   Watch the open folder; for each photo found, read metadata and record it
   in the catalog, one photo at a time
   (:doc:`ADR-0012 </architecture/decisions/0012-continuous-import-pipeline>`).

Analyze
   In the background: generate thumbnails and previews, compute technical
   scores (sharpness, exposure, noise) and perceptual hashes, group photos into series, and rank the best photo in each.

Review
   Browse the timeline, where each series is drawn inside a frame and the
   best photo has a green border; compare photos and filter by metadata and
   scores. Every photo stays in the folder, awaiting review, until it is
   printed or rejected (planned; :doc:`ADR-0019 </architecture/decisions/0019-no-culling-decisions>`).

Technology
----------

.. list-table::
   :header-rows: 1

   * - Concern
     - Choice
     - Decision
   * - Desktop shell and UI
     - Tauri 2, Svelte 5, TypeScript
     - :doc:`ADR-0002 </architecture/decisions/0002-tauri-2-and-svelte-5>`
   * - Code structure
     - Cargo workspace with layered crates
     - :doc:`ADR-0003 </architecture/decisions/0003-layered-cargo-workspace>`
   * - Catalog
     - SQLite via ``rusqlite``
     - :doc:`ADR-0004 </architecture/decisions/0004-sqlite-catalog>`
   * - Image decoding
     - libvips + LibRaw (proposed)
     - :doc:`ADR-0005 </architecture/decisions/0005-image-decoding-stack>`
   * - UI transport
     - Tauri IPC, plus an HTTP transport for development
     - :doc:`ADR-0010 </architecture/decisions/0010-dual-transport-tauri-ipc-and-dev-http>`

Quality priorities
------------------

1. **Never lose a photo.** Photos are never deleted or overwritten.
2. **Fast review.** The grid and loupe stay responsive while analysis runs
   in the background.
3. **Private and offline.** No network access is needed.

See :doc:`components` for the code structure and :doc:`data` for the data
model.
