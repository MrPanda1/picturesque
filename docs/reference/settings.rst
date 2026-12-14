Settings
========

Settings are stored in the catalog database and apply immediately; no
restart is needed. Invalid values are rejected with a message explaining
what to change, and nothing is saved when any value in a change is
invalid.

.. _reference-settings-station-folders:

``print_folder``, ``reject_folder``, ``completed_folder``, ``staging_folder``
-----------------------------------------------------------------------------

The station's output folders and the staging folder for print copies
(:doc:`/features/station-folders`); the Review folder is ``open_folder``.
In the Settings tab: **Folders**.

:Type: absolute path, or ``null`` while not set
:Default: ``null``
:Values: an existing folder you can write to. The five folders (with the
   open folder) must all differ and none may be inside another, compared
   after normalising the path and, on Windows, ignoring case. Print may be
   on another drive; Staging must be on Print's drive. In
   ``update_settings``, a folder left out is unchanged and ``null`` clears
   it.

.. _reference-settings-copies:

``copies``
----------

How many copies a print makes. In the Settings tab: **Printing**.

:Type: object with ``default`` and ``max``
:Default: ``{ "default": 1, "max": 99 }``
:Values: ``max``: 1–99. ``default``: 1 to ``max``.

``auto_advance``, ``confirm_reject``, ``confirm_copies``
--------------------------------------------------------

Whether the next photo is shown after printing or rejecting, whether
rejecting asks first, and whether printing asks how many copies first
(starting from the copy count shown; the number chosen is for that print
only, :ref:`features-print`). In the Settings tab: **Printing**.

:Type: booleans
:Default: ``auto_advance``: ``true``; ``confirm_reject``: ``false``;
   ``confirm_copies``: ``true``

``reject_rest``
---------------

Whether printing a single photo of a series also rejects the series' other
photos (ADR-0023). It sets the starting state of the print dialog's
**Reject the other photos of the series** box; with ``confirm_copies``
off it applies directly. Printing several photos never rejects. In the
Settings tab: **Printing**, *Printing a photo rejects the other photos of
its series* (:ref:`features-print-reject-rest`).

:Type: boolean
:Default: ``true``

``paper``
---------

The paper and ink in the printer (ADR-0024). ``per_pack`` is the prints in
a full pack, shown as *Prints per pack of paper and ink* in the Settings
tab, **Printing**. ``left`` and ``used_then`` are the prints left when the
operator last set it and the paper the journal had counted as used then; prints
left now is counted from the journal (:doc:`/features/print`). Set
``per_pack`` with ``update_settings`` as ``paper_per_pack``; ``left`` and
``used_then`` change only through ``set_paper_left`` (:doc:`api`).

:Type: object ``{ "per_pack", "left", "used_then" }``
:Range: ``per_pack`` 1–9999
:Default: ``per_pack``: ``150``

.. _reference-settings-display:

``apply_orientation``, ``reopen_last_folder``, ``start_maximized``
------------------------------------------------------------------

In the Settings tab: **Display and start**.

:Type: booleans
:Default: ``true`` for all three
:Values: ``apply_orientation``: photos are shown upright from their EXIF
   orientation; ``false`` shows the pixels as the camera stored them.
   Applies right away; images are made anew as they come into view, and
   both kinds stay cached. The photo files are never changed, and analysis
   always uses the upright image. ``reopen_last_folder``: the Review folder
   is reopened at startup; ``false`` starts with no folder open, the last
   one first in the folder menu. Interrupted operations are recovered at
   startup either way. ``start_maximized``: the desktop window opens
   maximised; takes effect at the next start (the development server
   ignores it).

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
command (:doc:`api`), not with ``update_settings``. Opening a folder that
overlaps an output folder is refused (:doc:`/features/station-folders`).

:Type: ``open_folder``: absolute path, or ``null`` when no folder is open.
   ``recent_folders``: list of ``{ "path", "opened_at" }``, most recent
   first, ``opened_at`` in seconds since 1970.
:Default: ``null`` and ``[]``
:Behaviour: the open folder is reopened at startup (unless
   ``reopen_last_folder`` is off) and is the one watched source. Folders not opened for 30 days are removed from the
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
        "onboarding": { "tour_done": false },
        "open_folder": null, "recent_folders": [],
        "pair_view": "image",
        "print_folder": null, "reject_folder": null, "completed_folder": null,
        "copies": { "default": 1, "max": 99 },
        "paper": { "per_pack": 150, "left": 150, "used_then": 0 },
        "auto_advance": true, "confirm_reject": false, "confirm_copies": true,
        "reject_rest": true, "apply_orientation": true, "reopen_last_folder": true,
        "start_maximized": true }

``update_settings``
   Arguments: any subset of the settings. Unknown fields are rejected.
   Returns all settings after the change.

   .. code-block:: json

      { "print_folder": "D:\\Print", "reject_folder": null,
        "copies": { "default": 2, "max": 10 } }

   .. code-block:: console

      $ curl -s -X POST http://127.0.0.1:5174/api/commands/update_settings \
          -d '{"import": {"rescan_minutes": 5000}}'
      {"code":"invalid_arguments","message":"Watched folders must be rescanned at least once a day (0–1440 minutes), got 5000."}
