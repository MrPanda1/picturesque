Troubleshooting
===============

Starting the app
----------------

Closed the window and cannot find the app
   While a job runs, closing the window hides it to the tray. Click the
   tray icon, or choose **Show Picturesque**; **Quit** ends the app.
   Jobs resume from where they stopped.

Reading photos
---------------

HEIC photos are skipped as unreadable
   The Windows image libraries have no HEVC decoder, so HEIC photos
   cannot be decoded yet (:issue:`135`). Then click **Retry failed** in
   **Activity**.

A RAW file cannot be read
   Very new cameras may not be supported by LibRaw yet. **Activity** lists
   the photo as failed with the reason; if the camera also wrote a JPEG,
   the photo is catalogued using the JPEG's metadata.

Photos are reported as duplicates
   A photo whose image file is byte-for-byte identical to one already
   catalogued is not catalogued twice, even under another name. When the
   first one leaves the folder, the other is catalogued on the next scan.

Reading stopped
   When the app starts again, the folder is scanned and the photos that
   were waiting continue. If **Activity** says work is paused, it
   explains why.

Reading or analysis is paused because a disk is full
   Free space on the disk named in **Activity** (the disk holding the
   catalog and thumbnail cache, see :doc:`/reference/data-locations`);
   work continues on its own within a few seconds. Deleting the thumbnail
   cache is safe and frees space on the system disk.

The review screen says *Importing paused: the Review folder … cannot be read*
   Its drive was unplugged, or its permissions changed. The photos already
   shown stay, but Print and Reject refuse until it is back. Reconnect the
   drive; within a few seconds the notice goes and new photos are picked up.

New photos in the folder show up late
   The pipeline log says *Cannot watch … for new photos* when the system
   refuses to watch the folder. The folder is still scanned every few
   minutes (:ref:`reference-settings-import`). Network shares often
   report no changes at all and rely on the periodic scan.

The photos
----------

Dates are missing
   Photos without capture time in their metadata appear under **No date**.

Thumbnails take a while
   Thumbnails are made in the background as photos arrive; RAW files
   without an embedded preview must be fully decoded, which is slower.

Series look wrong
   Adjust the longest pause and similarity limit under **Settings →
   Series**, or correct single photos with **S** (split before)
   and **J** (join) (:doc:`/features/series`).

Still stuck?
------------

Open an issue on
`GitHub <https://github.com/denyszorinets/picturesque/issues>`_ with what
you did, what happened and your operating system.
