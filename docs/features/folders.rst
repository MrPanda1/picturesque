.. _features-folders:

Reviewing a Folder in Place
===========================

Picturesque reviews **one folder, where it is**: the folder your camera
or card reader fills, a dump of last weekend, a memory card. Nothing is
copied, and Picturesque does not write XMP sidecars
(:doc:`ADR-0013 </architecture/decisions/0013-folder-sessions>`,
:doc:`ADR-0018 </architecture/decisions/0018-review-folder-only>`).

Opening a folder
----------------

Click the **folder menu** at the top left of the window (it shows the open
folder's name) and choose **Open folder…**. With no folder open, the empty
view offers **Open folder…** too, and the app stays idle.

Picturesque then finds every photo in the folder and its subfolders,
reads its date and camera, and analyzes it. The progress
ring at the top right shows how far it got
(:ref:`features-library-progress`); you can start reviewing right away.

The timeline, filters, the loupe, compare, series and
statistics all work on this folder. The **Activity** tab shows the
folder's photos and log.

The folder is watched: photos that arrive (from a camera, say) appear
without reopening it, and photos that leave it are forgotten. A photo
appears once it is complete: its size and modification time must stay
the same for two seconds, so a file the camera or a network copy is still
writing is never shown half written. Each photo waits only for its own
file: during a long transfer, photos appear one by one, about three
seconds after each has been copied. A file another program still has
open for writing (Explorer or a network copy that paused) keeps waiting,
and so, for a few more seconds, does a JPEG whose end is missing. A JPEG
still missing its end after that is incomplete: **Activity** lists it as
failed ("the JPEG is incomplete"); copy it into the folder again. A photo
that stays the same but cannot be read is a damaged file: **Activity**
lists it as failed with the reason. A photo edited after it appeared is
shown again as it is now. While a print, reject or undo is moving a photo's files, the
folder scan leaves them alone until it has finished. When the app
starts, it reopens the folder that was open when it was closed.

What changes in the folder
--------------------------

- **Nothing is copied, renamed, moved or written.** Picturesque reads the
  photos where they are; series and the best photo of each live in the
  catalog.
- **Sidecars are not read.** An XMP sidecar next to a photo is listed
  among the photo's files, but ratings or rejects in it are ignored.
- Photos left in a ``_Rejected`` folder by earlier versions are shown again
  as awaiting review.

A folder that cannot be written to (a read-only card, a network share)
can still be opened and reviewed.

The open folder is the station's **Review** folder; it cannot be, hold or
lie inside the Print, Reject or Completed folder
(:doc:`station-folders`).

Switching folders
-----------------

The folder menu lists the open folder and the **recent folders**.
Choosing one closes the current folder and opens the other. Reopening a
folder is quick: its photos, analysis and series are kept.

Folders not opened for 30 days are forgotten: their entry in the recent
list and their catalog are deleted. The folder itself is not touched.

Limitations
-----------

- One folder at a time; to review two folders together, open the folder
  that holds both.
