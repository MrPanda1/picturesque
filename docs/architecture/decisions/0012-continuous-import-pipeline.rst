ADR-0012: Continuous Import Pipeline
====================================

:Status: Accepted; amended by :doc:`ADR-0018 <0018-review-folder-only>`
   (the library and import copy are gone: the pipeline only catalogs the
   open folder in place, and its single watched source is that folder)
:Date: 2026-10-14

Context
-------

The first import design
(:doc:`ADR-0008 <0008-non-destructive-verified-import>`) was a run: plan
every photo in the chosen folders, review the plan, then copy. With a large
RAW folder this has three problems users ran into:

- Nothing reaches the library until planning has read every file, so
  photos cannot be culled while an import is running.
- If the app stops during planning, the run is interrupted and nothing has
  been imported; the folders have to be chosen again.
- Sources are not remembered, so new photos in the same folders need a new
  import each time.

Users also want to set a folder once and have new photos imported
automatically (:issue:`106`), and to see what happens to each photo
(:issue:`107`).

Decision
--------

Replace runs with a **persistent, per-photo import pipeline** in the
application layer.

- **Sources** are stored folders. Adding one starts importing it; a
  *watched* source is scanned again when it changes and periodically.
- A **scan** groups a source's files into photos and offers each to the
  queue, keyed by its primary file. A photo is queued when it is new, or
  when it finished before and its files' sizes or modification times have
  changed. Unchanged photos are not read again. In-place (ADR-0018), a
  photo is offered only once its files have kept the same sizes and
  modification times for two seconds (``SETTLE``), so files still being
  written are not shown; a scan leaves alone the files of open journaled
  operations (ADR-0020).
- One **job** per photo moves through stages: ``queued`` →
  ``reading`` (metadata, duplicate check) → ``copying`` (copy, verify,
  catalogue) → ``imported``, ``duplicate`` or ``failed``. Jobs live in the
  catalog (``import_job``), so the queue survives restarts: jobs left in
  ``reading`` or ``copying`` are queued again on start.
- A single worker processes jobs oldest first and **commits each photo to
  the catalog as soon as it is copied**, then emits progress, so the
  library grows while the import runs. The imported photo is handed to
  thumbnails, analysis and series right away.
- Copying keeps the guarantees of ADR-0008: temporary file, read-back
  verification by hash, rename, all-or-nothing per photo, never overwrite,
  never modify sources.
- Duplicates are found per photo against the catalog by content hash, so
  the same photo in two sources is imported once.
- Without a library folder the worker pauses, and continues when one is
  set.
- Each step that matters to a user is written to a **pipeline log**
  (``pipeline_log``), kept to the newest 20,000 entries.

Alternatives Considered
-----------------------

Keep runs, commit photos as they are copied
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~

Advantages:

- Smaller change; the review step stays.

Disadvantages:

- Planning a large folder still has to finish before anything is
  imported, and watched folders would create a run per change.

Derive pending work from the file system (no job table)
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~

Advantages:

- Like analysis (:doc:`ADR-0011 <0011-resumable-background-analysis>`),
  nothing to keep in sync.

Disadvantages:

- Every check would rescan and rehash sources; failures and per-photo
  history could not be shown.

Decision Criteria
-----------------

Photos visible as soon as they are imported, survives restarts at any
point, imports new photos without user action, keeps the safety
guarantees of ADR-0008, explainable per photo.

Rationale
---------

A per-photo job is the smallest unit that can be committed, resumed,
retried and shown. Storing the files' size and modification time with the
job makes rescans cheap and detects changed photos without hashing.

Consequences
------------

Positive
~~~~~~~~

- The library fills while importing; stopping the app loses at most the
  photo being copied, which is queued again.
- Sources and history persist.

Negative
~~~~~~~~

- There is no review before copying; duplicates and problems are reported
  per photo in the activity view instead.
- Photos with the same capture time and name in two sources import to the
  first free target name, as before.

Risks
~~~~~

- One worker copies one photo at a time; enough for a USB card or disk,
  which is the bottleneck, but it may be parallelized later.

Follow-up
~~~~~~~~~

- Watching sources with file-system notifications and periodic rescans
  (:issue:`106`).
- The activity view with per-photo stages and the log (:issue:`107`);
  the run-based import screen and API are removed there.

Validation
----------

Unit tests cover photo-by-photo import, rescans, duplicates, pausing
without a library folder, resuming after a stop, failures and retries,
and source validation; an integration test runs the pipeline with the real
adapters across a catalog reopen.

Amendment: ready, not only settled
----------------------------------

:Date: 2026-12-12

Explorer, robocopy over SMB and tethering software set a file's full size
first and may stall for longer than ``SETTLE``, so equal sizes and times
at two looks do not prove a file is complete (SRD §9.2). Before a settled
photo is offered, the scan also checks that:

- no file is still open for writing by another program. On Windows the
  file system adapter opens it sharing only reading, which fails while a
  writer holds it (``FileSystem::in_use``); elsewhere it cannot tell. A
  file in use starts settling again.
- each JPEG starts with the start-of-image marker and ends with the
  end-of-image marker within its last 64 KiB (``read_range``). A settled
  JPEG without its end is looked at three more times, then offered anyway
  and fails as damaged ("the JPEG is incomplete"), so the Activity view
  shows it. RAW files are taken as they are.

Print checks the markers again before staging and refuses an incomplete
JPEG, so a cut-short file is never printed.

Two related changes:

- A photo rewritten after it was catalogued is offered again; its
  catalogued paths are taken, so the stale photo is removed and the file
  catalogued as it is now, instead of failing for good.
- Sizes and modification times come from the directory listing, and a
  photo is dropped when its file is not in the listing, so a scan opens
  no file per photo (costly over SMB). The settle delay is a pipeline
  dependency (``PipelineDeps::settle``; none in unit tests). Paths compare
  without case on Windows.

Amendment: each photo settles on its own
----------------------------------------

:Date: 2026-12-12

On the station, photos showed up only once a whole camera transfer had
stopped: every change pushed the folder's next scan two seconds back, so
during a continuous transfer nothing was scanned at all, and the first
photo of a 20-photo transfer appeared 14 s after it was written. Settling
was already per photo (``settle.rs``); only the folder's scan waited for
quiet.

- A change schedules a look at the folder ``LOOK`` (0.5 s) later and never
  postpones one already due, so a burst of events gives one scan per
  0.5 s. Each photo is offered once its own files have kept their sizes
  and times for ``SETTLE`` and are ready, as before; a photo still
  settling schedules the next look itself.
- A slow scan spaces the looks out: the next look at a folder starts at
  least ``max(LOOK, 2 × the last scan's duration)`` after the last one
  started (``Schedule::scanned``, measured in ``scan_source``). Each look
  lists the whole folder and checks every photo against the catalog, so a
  large folder over SMB is left alone, and the catalog free for the
  review, at least half the time; small local scans still look every
  0.5 s.
- A JPEG without its end is probed again only once it has kept its size
  and time for another ``SETTLE`` (as a file in use is), so its three
  looks stay ``SETTLE`` apart however often the folder is scanned, and a
  stalled transfer is not failed as incomplete after a second.
- When the worker runs out of photos it sends progress at once, since
  progress is throttled to four a second while it imports and the last
  photo of a batch was otherwise announced only at the next event. The
  grid refreshes at most every 0.5 s while photos arrive (was 1.5 s).

Measured with 20 photos of 21 MB, each written over 0.5 s back to back
(``infra/tests/arrival_latency.rs``, ignored, run by hand in release):
from a photo's write to its thumbnail, 7–14 s before and 2.4–2.9 s
after. A fake-clock test (``pipeline/tests/burst.rs``) checks that every
photo is offered within ``SETTLE + LOOK`` of its own write.

