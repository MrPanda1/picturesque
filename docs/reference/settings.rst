Settings
========

Settings are stored in the catalog database and apply immediately; no
restart is needed. Invalid values are rejected with a message explaining
what to change, and nothing is saved when any value in a change is
invalid.

.. _reference-settings-pair-view:

``pair_view``
-------------

Which file of a RAW+JPEG pair the grid, loupe and compare show
(:ref:`features-library-raw-jpeg`). In the Settings tab: **RAW+JPEG pairs**.

:Type: ``image`` or ``raw``
:Default: ``image``
:Values: ``image`` shows the camera's JPEG (or other rendered image, such as
   HEIC); ``raw`` shows the RAW through its embedded preview. Photos with
   only one of the two show that one either way. The loupe can switch to the
   other file at any time (**R**). Analysis always uses the JPEG of a pair,
   so scores do not change with this setting. Applies right away; grid
   images of the newly chosen files are made as they come into view.

.. _reference-settings-series:

``series``
----------

When photos form a series (:doc:`/features/series`).

:Type: object with ``max_gap_seconds`` and ``max_distance``
:Default: ``{ "max_gap_seconds": 10, "max_distance": 16 }``
:Values: ``max_gap_seconds``: the longest pause between consecutive shots
   of a series, 1–3600. ``max_distance``: the most perceptual-hash bits a
   photo may differ from the series' latest photos, 0–32; lower is
   stricter (:doc:`similarity`).

Changing it regroups series immediately.

.. _reference-settings-ranking:

``ranking``
-----------

How much each score counts when choosing the best photo of a series
(:doc:`/features/series`).

:Type: object with ``sharpness``, ``exposure`` and ``noise``
:Default: ``{ "sharpness": 0.6, "exposure": 0.3, "noise": 0.1 }``
:Values: numbers, zero or more, at least one of the technical weights above
   zero. Only the ratios matter: ``{1, 0, 0}`` ranks by sharpness alone.

Changing it re-ranks series immediately.

.. _reference-settings-auto-pick:

``auto_pick``
-------------

Which photos the app marks as keepers
(:ref:`features-library-auto-pick`).

:Type: object with ``enabled`` and ``min_quality``
:Default: ``{ "enabled": true, "min_quality": 0.5 }``
:Values: ``min_quality``: the combined quality score a photo needs,
   0–1 (shown as a percentage in Settings).

Changing it updates the suggestions immediately.

.. _reference-settings-import:

``import``
----------

How often the open folder is scanned again, as a safety net next to the
folder watcher.

:Type: object with ``rescan_minutes``
:Default: ``{ "rescan_minutes": 5 }``
:Values: ``rescan_minutes``: how often the folder is scanned again,
   0–1440 minutes. ``0`` scans only when a folder reports a change and when
   the app starts.

Settings that were removed with the library (``library_root``,
``path_template``, ``sidecar_naming``, ``labels``, ``delete_after_copy``,
``delete_after_import``) are ignored when an old settings file still holds
them.

.. _reference-settings-folders:

``open_folder``, ``recent_folders``
-----------------------------------

The folder being reviewed, and the folders opened recently
(:doc:`/features/folders`). They are changed with the ``open_folder``
command (:doc:`api`), not with ``update_settings``.

:Type: ``open_folder``: absolute path, or ``null`` when no folder is open.
   ``recent_folders``: list of ``{ "path", "opened_at" }``, most recent
   first, ``opened_at`` in seconds since 1970.
:Default: ``null`` and ``[]``
:Behaviour: the open folder is reopened at startup and is the one
   watched source. Folders not opened for 30 days are removed from the
   list at startup.

Where settings are stored
-------------------------

In the catalog database; see :doc:`data-locations`.

API
---

``get_settings``
   No arguments. Returns all settings:

   .. code-block:: json

      { "series": { "max_gap_seconds": 10, "max_distance": 16 },
        "ranking": { "sharpness": 0.6, "exposure": 0.3, "noise": 0.1 },
        "import": { "rescan_minutes": 5 },
        "auto_pick": { "enabled": true, "min_quality": 0.5 },
        "onboarding": { "tour_done": false },
        "open_folder": null, "recent_folders": [],
        "pair_view": "image" }

``update_settings``
   Arguments: any subset of the settings. Unknown fields are rejected.
   Returns all settings after the change.

   .. code-block:: console

      $ curl -s -X POST http://127.0.0.1:5174/api/commands/update_settings \
          -d '{"import": {"rescan_minutes": 5000}}'
      {"code":"invalid_arguments","message":"Watched folders must be rescanned at least once a day (0–1440 minutes), got 5000."}
