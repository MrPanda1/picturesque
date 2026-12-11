Troubleshooting
===============

Starting the app
----------------

The AppImage closes right away
   Start it from a terminal to see why, for example
   ``./Picturesque_0.1.2_amd64.AppImage``, and include that output when
   you report it.

   - If it says *No suitable fusermount binary found* or mentions
     ``/dev/fuse``, install FUSE (the ``fuse3`` package on most
     distributions), or run it without mounting:
     ``./Picturesque_0.1.2_amd64.AppImage --appimage-extract-and-run``.
   - If the window stays blank or WebKit or EGL errors appear (seen with
     some graphics drivers), start it with
     ``WEBKIT_DISABLE_DMABUF_RENDERER=1``, and if that does not help, also
     with ``WEBKIT_DISABLE_COMPOSITING_MODE=1``.
   - On Debian, Ubuntu and Fedora, prefer the ``.deb`` or ``.rpm``: they use
     the system's WebKitGTK and graphics libraries
     (:doc:`/getting-started/install`).

Closed the window and cannot find the app
   While a job runs, closing the window hides it to the tray. Click the
   tray icon, or choose **Show Picturesque**; **Quit** ends the app
   (:doc:`/features/import`). On GNOME the tray icon needs the *AppIndicator
   and KStatusNotifierItem Support* extension; without it, end the
   Picturesque process and start it again. Jobs resume from where they
   stopped.

Importing
---------

HEIC photos are skipped as unreadable
   The HEVC decoder for libheif is missing; many Linux distributions leave
   it out for patent reasons. Install ``libde265`` support (on Fedora,
   ``libheif-freeworld`` from RPM Fusion; see :doc:`/development/building`),
   then click **Retry failed** in **Activity**.

A RAW file cannot be read
   Very new cameras may not be supported by LibRaw yet. **Activity** lists
   the photo as failed with the reason; if the camera also wrote a JPEG,
   the photo is imported using the JPEG's metadata.

Photos are reported as duplicates
   A photo whose image file is byte-for-byte identical to one already in
   the library is not imported twice, even under another name
   (:doc:`/features/import`).

Importing stopped
   Photos already copied stay in the library. When the app starts again,
   importing continues with the photos that were waiting; the one being
   copied when it stopped starts over. If **Activity** says importing is
   paused, it explains why (for example, no library folder is set).

Importing or analysis is paused because a disk is full
   Free space on the disk named in **Activity** (the library disk, or the
   disk holding the catalog and thumbnail cache, see
   :doc:`/reference/data-locations`); work continues on its own within a
   few seconds (:ref:`features-import-disk-full`). Deleting the thumbnail
   cache is safe and frees space on the system disk.

New photos in a watched folder are imported late
   The pipeline log says *Cannot watch … for new photos* when the system
   refuses to watch a folder, usually because a large folder tree exceeds
   Linux's limit on watches. The folder is still scanned every few minutes
   (:ref:`reference-settings-import`). To raise the limit:
   ``sudo sysctl fs.inotify.max_user_watches=524288`` (add it to
   ``/etc/sysctl.d/`` to keep it). Network shares often report no changes
   at all and rely on the periodic scan.

"Choosing a different library folder is not supported yet"
   The catalog stores paths relative to the library folder, so it cannot
   point at another folder once it has photos. Keep the library where it
   is for now; moving a library is planned.

The library
-----------

Dates or places are missing
   Photos without capture time in their metadata appear under **No date**;
   photos without GPS have no place. Places come from GPS coordinates via
   an offline database (:doc:`/reference/third-party-data`).

Thumbnails take a while
   Thumbnails are made in the background after an import; RAW files
   without an embedded preview must be fully decoded, which is slower.

Ratings do not show up in another program
   Picturesque writes decisions to XMP sidecars next to the photos.
   Choose the sidecar naming your other program expects (Lightroom reads
   ``IMG_0042.xmp``, darktable and digiKam ``IMG_0042.CR3.xmp``) under
   **Settings** (:ref:`reference-settings-sidecar-naming`).

Series look wrong
   Adjust the longest pause and similarity limit under **Settings →
   Series**, or correct single photos with **S** (split before)
   and **J** (join) (:doc:`/features/series`).

Exporting and moving rejects
----------------------------

"changed since it was imported"
   An original in the library no longer matches the copy that was
   imported (edited in place, or damaged). It is not exported, so a
   damaged file is never passed on silently. Check the file.

A photo could not be moved to ``_Rejected``
   Usually a file of the same name is already there. The photo stays in
   place untouched; rename or remove the other file and move again
   (:doc:`/features/rejects`).

Still stuck?
------------

Open an issue on
`GitHub <https://github.com/denyszorinets/picturesque/issues>`_ with what
you did, what happened and your operating system.
