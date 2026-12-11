The Review Folder, Catalog and Cache
====================================

Picturesque keeps three kinds of data apart, so it is always clear what is
precious and what can be rebuilt:

The review folder
   The folder you opened (:doc:`/features/folders`). It is ordinary files:
   your photos, exactly where they were. Picturesque never copies, renames
   or deletes them; it only moves rejects into ``_Rejected`` when you ask.
   Existing XMP sidecars are read, never written.

The catalog
   A database in the application data folder with what Picturesque knows
   about each photo: capture details, files, decisions, analysis results,
   series. It makes browsing and filtering instant. Your decisions live
   here only.

The cache
   Thumbnails and previews, recreated whenever needed. Deleting the cache
   folder only costs time.

Where each lives, and what is safe to delete:
:doc:`/reference/data-locations`.

No folder open
--------------

With no folder open, Picturesque is idle and shows an empty view; nothing
is catalogued. Photos catalogued by an older version's library are not
shown.
