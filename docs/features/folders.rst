.. _features-folders:

Reviewing a Folder in Place
===========================

Picturesque reviews **one folder, where it is**: the folder your camera
or card reader fills, a dump of last weekend, a memory card. Nothing is
copied. Decisions are kept in the catalog only; Picturesque does not write
XMP sidecars
(:doc:`ADR-0013 </architecture/decisions/0013-folder-sessions>`,
:doc:`ADR-0018 </architecture/decisions/0018-review-folder-only>`).

Opening a folder
----------------

Click the **folder menu** at the top left of the window (it shows the open
folder's name) and choose **Open folder…**. With no folder open, the empty
view offers **Open folder…** too, and the app stays idle.

Picturesque then finds every photo in the folder and its subfolders,
reads its date, camera and any decision already in its sidecar (ratings
from darktable or Lightroom, for example), and analyzes it. The progress
ring at the top right shows how far it got
(:ref:`features-library-progress`); you can start culling right away.

The timeline, filters, the loupe, compare, series, auto-pick and
statistics all work on this folder. The **Activity** tab shows the
folder's photos and log.

The folder is watched: photos that arrive (from a camera, say) appear
without reopening it, and photos that leave it are forgotten. When the app
starts, it reopens the folder that was open when it was closed.

What changes in the folder
--------------------------

- **Nothing is copied, renamed or written.** Picturesque reads the photos
  where they are; decisions (picks, rejects, ratings) live in the catalog.
- **Existing sidecars are read, never rewritten.** A rating or reject in
  an XMP sidecar next to a photo is the photo's starting decision. A
  sidecar that stays next to its photo moves with it.
- **Move rejects…** moves rejected photos into ``_Rejected`` inside the
  folder, if you ask for it (:doc:`rejects`).

A folder that cannot be written to (a read-only card, a network share)
can still be opened and culled.

Switching folders
-----------------

The folder menu lists the open folder and the **recent folders**.
Choosing one closes the current folder and opens the other. Reopening a
folder is quick: its photos, analysis and decisions are kept.

Folders not opened for 30 days are forgotten: their entry in the recent
list and their catalog are deleted. The folder itself is not touched.

Limitations
-----------

- One folder at a time; to review two folders together, open the folder
  that holds both.
