Data
====

Picturesque keeps three kinds of data:

.. list-table::
   :header-rows: 1

   * - Data
     - Location
     - Source of truth for
   * - Photos and XMP sidecars
     - The review folder (user-chosen)
     - The photo files
   * - Catalog
     - ``catalog.sqlite`` in the app data directory
     - Settings, and any older library catalog (not shown)
   * - Session catalogs
     - ``sessions/<hash>.sqlite`` in the app data directory, one per folder
       reviewed in place
     - The same as the catalog, for that folder; settings stay in
       ``catalog.sqlite``
       (:doc:`ADR-0013 </architecture/decisions/0013-folder-sessions>`)
   * - Caches
     - App cache directory, shared by folder sessions
     - Thumbnails and previews, by content hash (always rebuildable)

Sidecars are neither written nor read; they are listed as files of their
photo. There are no culling decisions: every photo is awaiting review until
it is printed or rejected (:doc:`ADR-0019 </architecture/decisions/0019-no-culling-decisions>`).

Catalog entities
----------------

Entities marked *planned* do not have tables yet; they are added by the
task that introduces them. The rest is in the schema today
(:ref:`architecture-data-schema`).

.. mermaid::

   erDiagram
     PHOTO ||--|{ ASSET : "has files"
     PHOTO ||--o{ ANALYSIS : has
     PHOTO ||--o| SCORES : has
     PHOTO ||--o| EMBEDDING : has
     PHOTO ||--o| SERIES_MEMBER : "member of"
     PHOTO ||--o| SERIES_EDIT : "corrected by"
     IMPORT_SOURCE ||--o{ IMPORT_JOB : "photos found"
     IMPORT_JOB }o--o| PHOTO : "becomes"
     OPERATION ||--o{ OPERATION_FILE : "file steps"
     OPERATION |o--o| OPERATION : "undoes"

``photo``
   One captured image. Capture time (with UTC offset when known), camera,
   lens, exposure, GPS, resolved place, orientation.

``asset``
   One file belonging to a photo: the RAW, the JPEG, an XMP sidecar. Stores
   the path inside the Clean library, size and BLAKE3 content hash. RAW+JPEG
   pairs are two assets of one photo.

``analysis``
   One analyzer's result for a photo: analyzer name, version and a JSON
   result (or ``{"error": ...}``). A photo is analyzed again when an
   analyzer's version changes
   (:doc:`ADR-0011 </architecture/decisions/0011-resumable-background-analysis>`).
   The ``stale`` column is no longer set (re-analysis was removed).

``scores`` (planned)
   Technical scores are stored as the ``technical`` analysis result
   (:doc:`/reference/quality-scores`). The combined score will join them; values needed for
   filtering and sorting may be copied into columns (:issue:`38`).

``similarity`` analysis result
   Series similarity uses a perceptual hash stored as the ``similarity``
   analysis result (:doc:`/reference/similarity`).

``series_member`` / ``series_edit``
   Series are derived: ``series_member`` maps each photo in a series to the
   series (identified by its first photo) and its position, and is
   rewritten whenever series are recomputed. ``series_edit`` holds the
   user's corrections (split or join before a photo), which are kept and
   applied on every run (:doc:`/features/series`). Members also carry
   their rank, score and whether they are the best photo (ranked or chosen);
   ``best_choice`` keeps the user's choices in order.

``decision``, ``reject_move``
   Left from upstream culling and no longer read or written (:doc:`ADR-0019 </architecture/decisions/0019-no-culling-decisions>`).
   Shipped migrations are never edited, so the tables stay.

``import_source`` / ``import_job`` / ``pipeline_log``
   The continuous import pipeline
   (:doc:`ADR-0012 </architecture/decisions/0012-continuous-import-pipeline>`):
   the watched folder (when last scanned and why the scan
   failed), one job per photo (its files with size and modification
   time as JSON, stage, error, and the catalog photo once catalogued or
   found as a duplicate, and where a failed photo stopped; the
   ``delete_originals`` and ``source_removed_at`` columns are unused since
   :doc:`ADR-0018 </architecture/decisions/0018-review-folder-only>`) and the pipeline log
   (newest 20,000 entries).

``operation`` / ``operation_file``
   The operation journal
   (:doc:`ADR-0020 </architecture/decisions/0020-journaled-file-routing>`):
   one row per Print, Reject and Undo (kind, state ``running``,
   ``committed``, ``failed``, ``attention`` or ``undone``, the operation an
   undo reverses, the photo's id and file name, copies, error, times) and
   one per file step (``move``, ``copy`` or ``remove``; absolute source,
   temporary and destination paths, BLAKE3 hash and size when planned, and
   ``planned``, ``staged``, ``placed``, ``done`` or ``skipped``). Rows are
   written before the step they describe. ``photo_id`` has no foreign key:
   the photo row is removed when the operation commits.

.. _architecture-data-schema:

Schema and migrations
---------------------

The schema lives in numbered SQL migrations in
:repo:`crates/infra/src/catalog/migrations/`, embedded in the binary and
applied in order when the catalog opens. ``PRAGMA user_version`` records
how many have run. Each migration runs in its own transaction.

- Migrations are **append-only**: once merged, a migration is never edited;
  changes go in a new migration.
- A catalog whose ``user_version`` is newer than the running build is
  refused rather than modified, so downgrading the app cannot damage it.
- The catalog uses WAL journaling and enforces foreign keys.

.. list-table::
   :header-rows: 1

   * - Version
     - Migration
     - Adds
   * - 1
     - ``0001_photos.sql``
     - ``photo`` (capture metadata, place, orientation, dimensions) and
       ``asset`` (role, format, library path, size, BLAKE3 hash)
   * - 2
     - ``0002_settings.sql``
     - ``setting``: JSON documents by key; the settings document lives
       under ``settings`` (:doc:`/reference/settings`)
   * - 3
     - ``0003_imports.sql``
     - ``import_run``, ``import_photo``, ``import_file`` (import runs;
       dropped in 13)
   * - 4
     - ``0004_decisions.sql``
     - ``decision`` (flag, rating, when the sidecar was last written; no
       longer used); indexes for browsing by date, camera, lens and place
   * - 5
     - ``0005_sidecars.sql``
     - ``decision.revision`` / ``sidecar_revision`` (a sidecar is up to
       date when it reflects the latest revision); ``import_photo.decision``
       (decisions read from existing sidecars; no longer used)
   * - 6
     - ``0006_analysis.sql``
     - ``analysis`` (result per photo and analyzer, with version)
   * - 7
     - ``0007_series.sql``
     - ``series_member`` (derived series membership) and ``series_edit``
       (user corrections)
   * - 8
     - ``0008_series_ranking.sql``
     - ``series_member.rank`` / ``score`` / ``best``; ``best_choice``
       (the user's best-photo choices)
   * - 9
     - ``0009_photo_score.sql``
     - ``photo_score`` (each photo's combined quality score, derived)
   * - 10
     - ``0010_photo_signals.sql``
     - ``photo_score.aesthetic`` / ``eyes_closed`` / ``faces`` (for
       filters and badges)
   * - 11
     - ``0011_reject_moves.sql``
     - ``reject_move`` (photos moved to ``_Rejected``, by batch, for undo;
       no longer used)
   * - 12
     - ``0012_import_pipeline.sql``
     - ``import_source``, ``import_job``, ``pipeline_log``
       (:doc:`ADR-0012 </architecture/decisions/0012-continuous-import-pipeline>`)
   * - 13
     - ``0013_pipeline_only.sql``
     - ``import_job.failed_stage``; drops the import run tables, replaced
       by the pipeline
   * - 14
     - ``0014_auto_pick.sql``
     - ``photo_score.keeper`` (suggested keepers; auto-pick was removed and
       the column is no longer written)
   * - 15
     - ``0015_analysis_stale.sql``
     - ``analysis.stale`` (results to analyze again; unused since
       re-analysis was removed)
   * - 18
     - ``0018_photo_critique_score.sql``
     - ``photo_score.critique`` (critique score, nullable; written with the
       other scores, NULL without a critique or while critiques are off)
   * - 19
     - ``0019_delete_originals.sql``
     - ``import_source.delete_originals`` (NULL follows the setting, 0
       never, 1 ask) and ``import_job.source_removed_at`` (originals
       deleted; :doc:`ADR-0017 </architecture/decisions/0017-delete-originals-after-import>`)
   * - 20
     - ``0020_delete_originals_mode.sql``
     - ``import_source.delete_originals`` becomes TEXT (NULL follows the
       setting, ``never``, ``ask``, ``immediately``; old 0 became
       ``never``, 1 ``ask``)
   * - 21
     - ``0021_operations.sql``
     - ``operation``, ``operation_file`` (the operation journal,
       :doc:`ADR-0020 </architecture/decisions/0020-journaled-file-routing>`)

Conventions:

- Capture time is stored as local ISO 8601 text (``captured_local``),
  which sorts chronologically, plus the UTC offset in seconds when known.
- Asset paths are relative to the Clean library root and always use
  ``/``, so a library on an external drive reads the same on every
  operating system.
- Browsing queries page with keyset cursors on
  ``(captured_local, id)``; over 10,000 photos a filtered page takes well
  under 50 ms (tested).
- A unique partial index on ``asset.hash`` (excluding sidecars) enforces
  that each RAW or image content is catalogued once.

Identity and duplicates
-----------------------

A file's identity is its BLAKE3 hash. A file whose hash already
exists in the catalog is recorded as an exact duplicate.
Near-duplicates (the same scene shot twice) are not deduplicated; they are
grouped into series instead.

Data flow
---------

.. mermaid::

   flowchart LR
     scan[Scan folder] --> meta[Read metadata] --> rec[Record in catalog]
     rec --> thumbs[Thumbnails] --> analyze[Scores + hashes]
     analyze --> series[Group series] --> rank[Rank best]
     rank --> ui[Timeline UI]
