API
===

The UI talks to the backend through named commands with JSON arguments
(:ref:`architecture-components-command-api`). In the desktop app they go
through the ``api`` Tauri command; in development, through
``POST /api/commands/{name}`` (:doc:`/development/ui-in-browser`). Types
are generated into ``ui/src/lib/api/generated/``.

Errors are ``{ "code": ..., "message": ... }`` with ``code`` one of
``invalid_arguments``, ``unknown_command``, ``not_found``,
``routing_failed`` (a print, reject or undo could not be done; the photo's
files are where they were), ``print_incomplete`` (a print stopped after
some copies reached the Print folder, or before the photo reached
Completed; it waits for ``resolve_operation``) and ``internal``. The
development server answers both routing codes with HTTP 409. Messages are
written to be shown to users.

Commands
--------

``app_info``
   No arguments. ``{ "name": "LionsLens", "version": "0.1.0" }``.

``get_settings``, ``update_settings``
   See :doc:`settings`.

``open_folder``
   ``{ "path": "C:\\Photos\\Review" }``. Closes the folder open now and
   reviews this folder in place (:doc:`/features/folders`). Returns the
   settings as the folder sees them. A relative path, a folder that cannot
   be read, a whole disk and a folder that is, holds or lies inside an
   output folder (:doc:`/features/station-folders`) are
   ``invalid_arguments``.

``query_photos``
   A ``PhotoQuery``; every field is optional and filters combine:

   .. code-block:: json

      { "from": "2026-10-01", "to": "2026-10-31", "camera": { "make": "Canon", "model": "Canon EOS R5" },
        "lens": "RF50mm F1.2 L USM", "best_only": true,
        "sort": "captured_desc", "limit": 200, "cursor": null }

   ``sort`` is ``captured_desc`` (default), ``captured_asc``,
   ``imported_desc`` or ``quality_desc`` (combined score, best first;
   photos not analyzed last). With the capture-date sorts, photos
   without a capture date come last.
   Returns ``{ "photos": [PhotoSummary], "next_cursor": "...", "total": 1234 }``.
   Pass ``next_cursor`` back as ``cursor`` for the next page; it is
   ``null`` on the last page. Paging is keyset-based, so later pages are as
   fast as the first. ``limit`` is 1–1000.

   ``camera`` matches every spelling of the camera with the same display
   name (``Canon``/``EOS R5`` and ``Canon``/``Canon EOS R5``).

   ``min_sharpness``, ``min_exposure`` and ``min_noise`` (0–1) keep photos
   whose technical score is at least that (:doc:`quality-scores`); photos
   not analyzed yet never match. ``best_only: true`` hides photos that are
   in a series but not its best photo. ``photo_ids`` (at most 1000) limits
   the result to those photos.
   ``collapse_series: true`` lists one photo per series: the user's chosen
   best photo if it matches the other filters, else the best-ranked
   matching one. Series listed in ``expanded_series`` (by ``series_id``)
   are shown whole. Facets (``photo_facets``) take the same fields, so day
   counts match the list.

   A ``PhotoSummary`` has ``id``, ``captured_at``, ``day``
   (``YYYY-MM-DD``, for grouping), ``camera``, ``lens``, ``city``,
   ``country``, displayed ``width``/``height``,
   ``has_raw``, ``has_image`` (both are ``true`` for a RAW+JPEG pair),
   ``file_name``, ``series_id`` (the first photo of its
   series, or ``null``), ``best_in_series``, ``series_size`` (0 when
   in no series), ``quality`` (the combined score,
   :ref:`features-series-score`; ``null`` until analyzed) and ``version``
   (the first 12 hex digits of the shown file's content hash; image URLs
   carry it, see `Images`_).

``get_photo``
   ``{ "photo_id": 7 }``. A ``PhotoDetail``: capture time and UTC offset,
   camera, lens, ``iso``, ``aperture`` (``f/2.8``), ``shutter``
   (``1/250 s``), ``focal_length`` (``35 mm``), displayed
   size, ``files`` (path, format, size) and
   ``quality`` (``sharpness``, ``exposure``, ``noise``, ``overall``,
   ``highlights_clipped``, ``shadows_clipped``; ``null`` until analyzed,
   see :doc:`quality-scores`), and ``score``, the combined quality 0–1
   (:ref:`features-series-score`). Unknown photos are ``not_found``.

``photo_facets``
   Optional ``{ "filter": PhotoQuery }``. With a filter, ``total``,
   ``first_day``, ``last_day`` and ``days`` count only matching photos
   (they drive the timeline layout); the option lists below always cover
   the whole folder. The values present in the folder with photo counts:
   ``days`` (newest first), ``cameras`` (with display labels; spellings
   of one camera are one entry, keyed by the most used), ``lenses``, plus
   ``total``, ``first_day`` and ``last_day``.

``library_stats``
   No arguments. Photos per camera and lens and focal lengths per camera
   (:doc:`/features/statistics`):

   .. code-block:: json

      { "photos": 812,
        "cameras": [{ "label": "Canon EOS R6", "camera": { "make": "Canon", "model": "Canon EOS R6" },
                      "lens": null, "photos": 500,
                      "focal_lengths": [{ "value": 35, "count": 210 }, { "value": 85, "count": 120 }] }],
        "lenses": [{ "label": "RF35mm F1.8", "camera": null, "lens": "RF35mm F1.8", "...": "..." }] }

   ``photos`` counts every photo in the folder, all awaiting review.
   ``cameras`` and ``lenses`` come most used first, then by label.
   ``focal_lengths`` (cameras only) counts photos per focal length in whole
   millimetres, most used first.

The upstream culling commands ``set_decisions``, ``plan_reject_move``,
``move_rejects`` and ``undo_reject_move``, and ``reanalyze_photos``, were removed
(:doc:`/architecture/decisions/0019-no-culling-decisions`); calling them is
``unknown_command``.

``reject_photo``
   ``{ "photo_id": 7 }``. Moves the photo's files (image, RAW, sidecars)
   into the Reject folder at once and removes it from Review. Returns
   ``{ "operation": 12, "file_name": "IMG_0001 (2).JPG" }``: the journaled
   operation and the image's name in the Reject folder, renamed when the
   name was taken. Unknown photos are ``not_found``; anything that stops
   the reject is ``routing_failed``
   (:doc:`/features/reject`, :doc:`/architecture/decisions/0020-journaled-file-routing`).

``print_photo``
   ``{ "photo_id": 7, "copies": 3 }``. Writes ``copies`` byte-identical
   copies of the photo's JPEG into the Staging folder, checks them, renames
   them into the Print folder, then moves the photo's files (JPEG, RAW,
   sidecars) to Completed and removes it from Review. Returns
   ``{ "operation": 14, "file_names": ["IMG_0001_001.JPG", "IMG_0001_002.JPG",
   "IMG_0001_003.JPG"], "completed_name": "IMG_0001.JPG" }``. ``copies``
   outside 1 to the maximum in Settings is ``invalid_arguments``; a photo
   without a JPEG, a folder not set or not usable, or a failure before any
   copy reached Print is ``routing_failed`` (nothing changed);
   ``print_incomplete`` when it stopped later (:doc:`/features/print`).
   While any operation is unfinished, ``print_photo``, ``reject_photo``
   and ``undo_last`` are ``routing_failed``.

   Optional ``"reject_rest": true`` (default false): after the print
   commits, the other photos of the series are rejected one by one, each a
   journaled reject whose ``batch`` is the print's operation
   (:doc:`/architecture/decisions/0023-print-rejects-rest-of-series`).
   The result then also has ``rejected`` (names now in Reject) and
   ``not_rejected`` (why the rejects stopped, else ``null``); the print
   stands either way.

``reprint_photo``
   ``{ "operation": 14, "copies": 2 }``. Sends ``copies`` more copies of
   the JPEG a committed print (or reprint) ``operation`` copied, from where
   it is in Completed, which stays there; nothing moves. Names continue the
   print's numbering. Returns a ``PrintResult`` (``completed_name`` is the
   photo's name in Completed). ``copies`` outside 1 to the maximum is
   ``invalid_arguments``; an unknown operation or one that is not a print
   is ``not_found``; a print not committed (undone, failed, unfinished), a
   JPEG gone from Completed or changed there, or an unusable Print or
   Staging folder is ``routing_failed``; ``print_incomplete`` when it
   stopped after some copies reached Print, as for ``print_photo``
   (:doc:`/features/print`, :doc:`/architecture/decisions/0022-reprint-from-completed`).

``printed_photos``
   ``{ "since": "2026-12-11T23:00:00Z" }`` (UTC; the UI sends the local
   midnight of the first day it shows). Committed prints and reprints
   made since then, newest first, each its own row; undone prints are
   not listed:

   .. code-block:: json

      { "photos": [{ "operation": 15, "photo_name": "IMG_0001.JPG",
                     "printed_at": "2026-12-12T10:04:00Z", "copies": 2,
                     "reprint": true, "in_completed": true,
                     "version": "3f9a0c21b7de" }],
        "older": "2026-12-10T16:30:00Z" }

   ``in_completed`` says whether the JPEG is still in Completed with its
   printed size (``reprint_photo`` checks its contents). ``older`` is when
   the newest earlier print was made, for Show more; ``null`` when there
   is none. ``since`` must be in exactly that form
   (``2026-12-12T23:00:00Z``); anything else is ``invalid_arguments``.

``paper_status``
   No arguments. ``{ "left": 120, "per_pack": 150 }``: prints left in the
   pack, counted from the journal (can be negative), and the pack size
   (:doc:`/architecture/decisions/0024-paper-count-and-prints-per-day`).

``set_paper_left``
   ``{ "left": 150 }`` (0 to 9999). Sets the prints left and counts from
   the newest journal operation. Returns the new ``paper_status``.

``print_history``
   ``{ "since": "2026-11-15T00:00:00Z", "utc_offset_minutes": 60 }``
   (``since`` in the form ``printed_photos`` takes). Prints per local day,
   newest first, days without prints left out; committed prints and
   reprints, not undone ones:
   ``[{ "day": "2026-12-14", "photos": 12, "copies": 30 }]``.

``open_operations``
   No arguments. Unfinished operations, oldest first:
   ``[{ "operation": 14, "kind": "print", "state": "attention",
   "photo_name": "IMG_0001.JPG", "reprint": false, "copies": 3, "delivered": 1,
   "error": "1 of 3 copies … Choose Send the remaining or Cancel print." }]``.
   ``delivered`` counts the copies that reached (or may have reached)
   Print; ``reprint`` marks a reprint, whose original is in Completed.
   Startup recovery leaves none ``running``.

``resolve_operation``
   ``{ "operation": 14, "action": "finish" }``, ``"cancel"`` or
   ``"dismiss"``, for an operation in ``attention``. A print is finished or
   cancelled; a reject or undo whose files the operator put back together
   by hand is dismissed, which a print refuses. Dismiss checks the files
   again as startup recovery does: all back at their sources closes it
   (``failed``), all at their destinations commits it, otherwise it stays
   ``attention`` and the error says where each file is. Finish refuses
   after a cancel was started (cancel again), or unless the originals in
   Review (for a reprint, the JPEG in Completed) are unchanged, then sends the copies that never reached Print (keeping
   checked staged copies, else copying the original) and moves the photo
   to Completed; a copy that may already have reached Print is never sent
   again. Cancel removes our copies still in Print (only when they hold
   the bytes we wrote) and our staged copies; it never touches the
   originals, and its history line says where they are when one is not in
   Review. An interrupted cancel can be repeated. Returns ``{ "operation": 14, "file_names": [...],
   "completed_name": "IMG_0001.JPG", "consumed": [] }``; ``consumed`` lists
   our copies already taken by the printer.
   Dismiss returns empty lists. Other operations and actions are
   ``routing_failed``; unknown ones ``not_found``.

``recovery_report``
   No arguments. What startup recovery did with actions an unexpected stop
   interrupted, one sentence each, such as ``["Finished rejecting
   IMG_0001.JPG after an unexpected stop."]``. Each is returned once; then
   ``[]``.

``undo_last``
   No arguments. Undoes the latest print, reprint or reject not yet undone, moving
   its files back to where they were; for a print, it then removes the
   copies still in the Print folder. Returns ``{ "operation": 13, "kind":
   "print", "reprint": false, "restored": "D:/Review/IMG_0001.JPG", "photo_id": 31,
   "consumed": ["IMG_0001_001.JPG"] }``: the undo operation, what it undid,
   the image's path now, the photo's new id (``null`` when it is not in
   the open folder) and the print copies the printer had already taken or
   was reading (always empty for a reject). Undoing a reprint only removes
   its copies: ``reprint`` is ``true``, ``restored`` is the JPEG's path in
   Completed, where it stays, and ``photo_id`` is ``null``. For a print
   that rejected the rest of its series, one call undoes the latest
   operation of the batch (rejects newest first, then the print) and
   ``batch_restored`` lists the series photos brought back; repeat to
   continue after a failure. ``null`` when there is nothing
   to undo; ``routing_failed`` when it cannot be done.

``analysis_status``
   No arguments. ``{ "analyzed": 120, "total": 300, "running": true,
   "paused": null }``: photos with every analysis done, all
   photos, whether workers are busy, why analysis waits (a full disk), if
   it does (:doc:`/architecture/decisions/0011-resumable-background-analysis`).

``prioritize_analysis``
   ``{ "photo_ids": [7, 8, 9] }``. Analyzes these photos next; the UI
   sends the photos on screen. Unknown or finished photos are ignored.
   Returns the ``analysis_status``.

``photo_series``
   ``{ "photo_id": 7 }``. The photo's series:

   .. code-block:: json

      { "photo_id": 7, "series_id": 5, "photo_ids": [5, 6, 7], "edit": null,
        "best_photo_id": 6, "best_chosen": false,
        "ranking": [{ "photo_id": 6, "score": 0.97 }, { "photo_id": 5, "score": 0.81 },
                    { "photo_id": 7, "score": null }] }

   ``series_id`` is the first photo's id (``null``, with empty lists,
   when the photo is in no series); ``edit`` is the user's correction before
   this photo; ``ranking`` lists members best first with scores
   (``null`` until analyzed); ``best_chosen`` says whether the user chose
   the best photo. Unknown photos are ``not_found``.

``edit_series``
   ``{ "photo_id": 7, "edit": "split" }``. Sets the correction before a
   photo: ``split`` (it starts a new series), ``join`` (it joins the series
   of the photo before it) or ``null`` (automatic). Series are recomputed
   immediately; returns the photo's ``photo_series``
   (:doc:`/features/series`).

``choose_best``
   ``{ "photo_id": 6, "best": true }``. Makes the photo the best of its
   series (the latest choice wins); ``"best": false`` withdraws the choice.
   Returns the photo's ``photo_series``.

``list_import_sources``
   No arguments. The watched sources, as ``ImportSource``: ``id``,
   ``path``, ``watch``, ``scanned_at`` and ``scan_error``. Now only the
   open folder (:doc:`/features/folders`), or none.

``set_import_source_watch``
   ``{ "id": 1, "watch": false }``. Returns the ``ImportSource``.

``scan_import_sources``
   ``{ "id": 1 }`` scans one source; without ``id``, all of them.
   Returns the ``PipelineStatus`` at once; the scan runs in the background.

``pipeline_status``
   No arguments. The ``PipelineStatus``: number of photos ``queued``,
   ``imported``, ``duplicates`` and ``failed``; the ``active`` photo
   (``job_id``, ``file_name``, ``stage``) or ``null``; whether a scan is
   running; and ``paused`` (why importing waits, for example a full disk) or ``null``.

``pipeline_jobs``
   ``{ "filter": "all", "limit": 200, "before": 1234 }`` (all optional).
   Photos in the pipeline, newest first, as ``JobView``: ``id``,
   ``file_name``, ``source_path``, ``files``, ``stage`` (``queued``,
   ``reading``, ``copying``, ``imported``, ``duplicate``, ``failed``),
   ``error``, ``failed_stage`` (``reading`` or ``copying``, for failed
   photos), ``photo_id``, ``updated_at``, and for imported photos
   whether the ``thumbnail`` is ready and ``analysis`` progress as
   ``[done, total]``. ``filter`` is ``all``, ``active``, ``imported``,
   ``duplicate`` or ``failed``; page with ``before`` (the last ``id``).

``pipeline_log``
   ``{ "min_level": "info", "limit": 200, "before": 5678 }`` (all
   optional). Log entries newest first: ``id``, ``at``, ``level``
   (``info``, ``warn``, ``error``), ``job_id``, ``photo_id`` and
   ``message``.

``retry_failed_imports``
   ``{ "ids": [3, 4] }`` queues those failed photos again; without
   ``ids``, all failed photos. Returns the ``PipelineStatus``.

Images
------

Photo images are served as JPEG files, not JSON, so they can be used
directly as ``<img src>``:

.. list-table::
   :header-rows: 1

   * - Where
     - URL
   * - Desktop app
     - ``picturesque://localhost/{size}%2F{photo_id}[%2F{view}]`` (``http://picturesque.localhost/...``
       on Windows); built with ``convertFileSrc`` by ``imageUrl()`` in
       ``ui/src/lib/api``
   * - Development server
     - ``GET /api/images/{size}/{photo_id}[/{view}]``

A printed photo on the Printed tab is ``printed/{size}/{operation}``
instead (``printedImageUrl()``): the JPEG the print copied, from
Completed. It is rendered only while that file still holds the printed
contents; a cached image is served as it is. A print that is unknown, or
whose JPEG is gone or changed with no cached image, is ``404``.

``size`` is ``grid`` (longest edge 512 px), ``preview`` (2048 px) or
``full`` (native size, for 100% zoom). The optional ``view`` is ``image``
or ``raw``: the file of a RAW+JPEG pair to show. Without it, the
:ref:`pair_view <reference-settings-pair-view>` setting decides; photos
with one file ignore it.
Images are generated on first request and cached
(:doc:`data-locations`). Responses carry an ``ETag``; a request with a
matching ``If-None-Match`` gets ``304 Not Modified``. An unknown photo is
``404``, a malformed path ``400``.

The UI adds a query that both servers ignore: ``?v={version}`` (the
photo's ``PhotoSummary.version``), so a web view never shows an image it
already holds for other contents under the same URL, and ``stored`` when
photos are shown as stored (``?v=…&stored``). Photo ids are never reused
(catalog migration 0022), so a new photo never gets a rejected or printed
photo's URL either.

Events
------

Events are JSON objects with a ``type`` field. In the desktop app they
arrive as the Tauri event ``app-event``; in development, as server-sent
events from ``GET /api/events``.

``pipeline_progress``
   A ``PipelineStatus`` (see ``pipeline_status``), sent at most four
   times a second while the pipeline works, and whenever a photo finishes
   or a scan starts or ends.

``analysis_progress``
   The ``analysis_status``, sent after each analyzed photo.

``series_changed``
   ``{ "series": 12, "photos": 57 }``: series membership changed (after
   analysis, new photos, an edit or a settings change).

Example:

.. code-block:: json

   { "type": "pipeline_progress", "queued": 280, "imported": 120,
     "duplicates": 3, "failed": 1, "scanning": false, "paused": null,
     "active": { "job_id": 124, "file_name": "IMG_0124.CR3", "stage": "copying" } }
