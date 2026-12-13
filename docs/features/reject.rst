.. _features-reject:

Reject and Undo
===============

Click **Reject** in the action bar at the bottom of the review screen, or
press **X**, to reject a photo: its original moves straight to the Reject
folder (:doc:`station-folders`) and leaves Review. Click **Undo** (or press
**U**) to undo the latest reject; again steps further back.

Which photo
-----------

- In the timeline, the selected photos, or the focused one. Each photo is
  its own reject, done one after another; the first that cannot be done
  stops the rest, and the message says how many were left.
- In the loupe, the photo shown. With **Move to the next photo after
  printing or rejecting** on (Settings, **Printing**), the next photo is
  shown; otherwise the loupe closes.
- In compare, the active photo. Compare closes afterwards.

In the timeline the focus stays where it was, on the photo that takes the
rejected one's place. Series are only a display: rejecting one photo of a
series leaves the others in Review.

With **Ask before rejecting a photo** on, the app asks first; Esc or Cancel
keeps the photo.

What moves
----------

Every file of the photo moves together: the JPEG, a RAW paired with it, and
any XMP sidecars. They go into the Reject folder itself, not a subfolder.
If a file of that name is already there, all of the photo's files get the
same new name, such as ``IMG_0001 (2).JPG`` and ``IMG_0001 (2).CR3``.
Nothing in the Reject folder is ever replaced.

When the Reject folder is on another drive, each file is copied, the copy
is checked against the original, and only then is the original removed.

When it cannot
--------------

The photo stays in Review and a message says why, for example:

- the Reject folder is not set, missing or read-only;
- a file is open in another program;
- the disk is full;
- the photo changed since it was shown (it is shown again once read).

If part of a photo had already moved, those files are put back first.
Should even that fail, the message names where each file is, so they can be
moved back together by hand.

After an unexpected stop
------------------------

If the app or the computer stopped during a reject (or an undo), the app
sorts it out when it starts, before showing Review, and the banner says
what it did: the reject is finished when every file had reached the
Reject folder, otherwise the photo is put back in Review. Leftover
``.picturesque-partial`` copies of the photo are removed; other files
are never touched.

If a file cannot be found or put back (it was moved meanwhile, another
file took its name, or its drive was unplugged), a dialog says where each
file is. Move them back together by hand and choose **I've fixed it**; the
app checks the files again and closes it, or keeps the dialog open with
where each file still is. When every file is back in Review the photo is
still to review; when every file is in Reject the reject counts as done
and can be undone. Until then Print, Reject and Undo wait. A drive that is
back by the next start is settled then without asking.

Undo
----

Undo moves the photo's files back to the folder they came from, even when
another folder is open now, and the photo is shown in Review again. If a
file with the same name arrived in the meantime, the photo comes back
under a new name. Each reject and undo is recorded in the catalog
(:doc:`/architecture/decisions/0020-journaled-file-routing`), so undo
still works after a restart.
