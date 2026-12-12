.. _features-print:

Print
=====

Press **P** to print a photo: the number of copies shown at the bottom left
of the review screen go to the Print folder, where the printer software
picks them up, and the photo moves to the Completed folder
(:doc:`station-folders`). There is no confirmation.

Copies
------

The count starts at **Default number of copies** (Settings, **Printing**)
and stays as you set it while you review, until you change it:

- **+** or **=** adds one, **-** takes one away;
- **1** to **9** set it directly;
- the buttons beside the count do the same.

It never goes below 1 or above **Maximum number of copies**.

Which photo
-----------

As for Reject (:ref:`features-reject`): the selected photos in the timeline,
each printed in turn (the first that cannot be printed stops the rest), the
photo shown in the loupe, or the active photo in compare. With **Move to
the next photo after printing or rejecting** on, the loupe shows the next
photo.

Only JPEGs are printed. For a RAW+JPEG pair the JPEG is copied; a photo
that is only a RAW (or another format) cannot be printed. A JPEG whose end is missing
(a copy that stopped halfway) is never printed: the message says it looks
incomplete; wait for it or copy it into Review again.

What happens
------------

1. Each copy is written to the Staging folder, which is on the Print
   folder's drive, and checked against the original byte for byte.
2. Only when every copy is checked are they moved into Print, one rename
   each, so the printer never sees a half-written file.
3. Then the photo's files (JPEG, RAW, sidecars) move to Completed, renamed
   like Reject on a collision (``IMG_0001 (2).JPG``).

Copies are named after the original with a number:
``IMG_0001_001.JPG``, ``IMG_0001_002.JPG``, … The extension keeps its
case. Numbering continues after names already in Print or in Staging, and
after names any earlier print used, so a later print of a photo with the
same name gets ``IMG_0001_004.JPG`` and on. Nothing in Print is ever
replaced.

When it cannot
--------------

If something fails before any copy reached Print (a folder is missing or
read-only, the disk is full, the photo changed, Staging is on another
drive), nothing changes: the photo stays in Review and a message says why.
Print checks free space first: when the drive of Staging (and Print) has
no room for the copies, or the drive of Completed has no room for the
photo on another drive, it refuses before writing anything.

If it stops after some copies reached Print, or the photo cannot be moved
to Completed, the photo stays in Review and a dialog asks what to do:

- **Send the remaining** sends only the copies not in Print yet, then
  moves the photo to Completed. Copies are never sent twice. It needs
  every file of the photo in Review, unchanged.
- **Cancel print** removes our copies that are still in Print and our
  staged copies. It never moves the photo: it stays in Review, and if a
  file of it is no longer there the message says where it is. Copies the
  printer already took cannot be taken back; the message lists them.

Until you choose, Print, Reject and Undo wait. The dialog comes back when
the app starts again. If the app stopped while sending the remaining
copies, it settles the print when it starts, like any interrupted print;
if it stopped while cancelling, only **Cancel print** is offered again, so
a copy we removed is never counted as printed.

After an unexpected stop
------------------------

If the app or the computer stopped during a print, the app sorts it out
when it starts, before showing Review, and the banner says what it did. A
copy is never sent again without asking:

- If no copy had reached Print, the print is undone: the photo is in
  Review and nothing is in Print.
- If every copy reached Print and the photo had reached Completed, the
  print is finished.
- Otherwise the photo is put back in Review and the dialog above asks,
  saying how many copies reached Print before the stop. Copies the printer
  took meanwhile count as sent.

An interrupted undo of a print is finished when the photo was already
back in Review, otherwise undone, leaving the print as it was.

Undo
----

**U** after a print moves the photo back from Completed to where it was in
Review, then removes its copies that are still in Print. Copies the
printer already took (or is reading at that moment) are left alone, and
the message says how many could not be removed.
