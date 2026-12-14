.. _features-print:

Print
=====

Click **Print** in the action bar at the bottom of the review screen, or
press **P**: the number of copies shown go to the Print folder, where the
printer software picks them up, and the photo moves to the Completed
folder (:doc:`station-folders`).

The action bar
--------------

The review screen, the loupe and compare share one bar along the bottom
(ADR-0021):

- **−** **Copies: 2** **+**: the copy count;
- **Print 2 copies** (green; *Print 1 copy* for one, *… each (3 photos)*
  with several selected);
- **Reject** (red; see :ref:`features-reject`);
- **Undo**.

Each button shows its key (**P**, **X**, **U**) and acts on the same
photos as the key. A button that cannot be used is greyed out, and its
tooltip says why: no photo is selected, or a folder it needs is not set
in Settings. All three are off while an action runs. Undo stays on; when
there is nothing to undo, the message says so.

Copies
------

The count starts at **Default number of copies** (Settings, **Printing**)
and stays as you set it while you review, until you change it:

- **+** or **=** adds one, **-** takes one away;
- **1** to **9** set it directly;
- the **−** and **+** buttons do the same.

It never goes below 1 or above **Maximum number of copies**.

How many copies?
----------------

With **Ask how many copies before printing** on (the default; Settings,
**Printing**, ``confirm_copies``), Print first opens a small dialog:
*Print IMG_1234.JPG* (or *Print 3 photos*), with the copy count in a large
field, selected so that typing replaces it.

- **↑** and **↓**, or the **−** and **+** buttons, change it by one,
  within 1 and the maximum.
- Digits are typed directly. A number above the maximum becomes the
  maximum; anything else that is not 1 to the maximum is shown as wrong
  under the field and cannot be printed.
- **Enter** or **Print** prints that many copies of each photo; **Esc**
  or **Cancel** prints nothing.

The count chosen is for this print only: the copy count in the action bar
does not change. While the dialog is open, the review keys (P, X, U, +,
−, digits, arrows, Space) do nothing else. With the setting off, Print
prints the count shown at once.

.. _features-print-reject-rest:

Rejecting the rest of the series
--------------------------------

When you print **one** photo that is in a series (a burst), the dialog
also shows a tick box, **Reject the other photos of the series**.
**R** switches it on or off. If it is ticked, once the print is done every
other photo of the series that is still in Review is moved to the Reject
folder, one by one, like **Reject**. The best-photo badge helps you pick
the frame to print (:doc:`series`).

- The box starts as set in Settings, **Printing**, **Printing a photo
  rejects the other photos of its series** (``reject_rest``, on by
  default). With **Ask how many copies before printing** off, there is no
  dialog and that setting applies directly to any print of a single photo
  in a series.
- Printing several selected photos never rejects anything.
- If a reject fails, the remaining photos stay in Review and the message
  says why. The print is not affected. Photos that arrive after the print
  are left alone.
- **One Undo** takes it all back: the rejected photos return to Review,
  then the print is undone. If something stops it partway, press Undo
  again to continue. Undo never goes past this print.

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

Paper count
-----------

The printer does 150 prints per pack of paper and ink. The button **N
prints left** in the action bar and on the **Printed** tab shows how many
are left. It turns amber at 10 or fewer and red (**Out of paper**) at 0 or
fewer. Press it to open **Paper and ink**: type the prints left and press
**Enter**, or press **New paper (150)** after changing the pack.

The count is worked out from what was sent to Print, so it stays right
after a crash. Copies sent after you set it are taken off; copies an Undo
removes from Print are given back, but not copies the printer already
took. A print that stopped halfway counts the copies that reached Print.
It can go below zero.

The print dialog warns *Only N prints left before the printer needs new
paper and ink. It still prints; change the paper if it stops.* It never
blocks a print. The pack size is set in Settings, **Printing**, *Prints
per pack of paper and ink* (:doc:`/reference/settings`). The prints per
day are on the :doc:`statistics` tab and in the Printed tab's day
headings (*N photos · M copies*). ADR-0024.

.. _features-reprint:

Reprint
-------

The **Printed** tab, next to **Review**, lists what was printed today,
newest first, grouped by day; **Show more** adds the day of the newest
earlier print. Each row shows the photo, its name, the
time, the number of copies and, for a reprint, a **Reprint** badge. Each
reprint is its own row.

.. image:: /_static/printed-tab.png
   :alt: The Printed tab: today's prints with a green Reprint button on each row.

**Reprint** sends more copies of the photo from the Completed folder; the
photo stays there and nothing else moves. It asks how many copies like
Print does (**Ask how many copies before printing**), starting at the
action bar's count, or uses that count at once when the question is off.
Copies are staged, checked and renamed into Print exactly like a print's,
and their numbers continue after the earlier copies: printing 2 copies of
``IMG_0001.JPG`` and then reprinting 3 gives ``IMG_0001_003.JPG`` to
``IMG_0001_005.JPG``. Only the Print and Staging folders need to be set.

Reprint is refused, with nothing sent, when the photo is no longer in
Completed or was changed there (the button is grey, *No longer in
Completed*, when it is gone), or when its print was undone. A reprint that
stops after some copies reached Print opens the same dialog as a print:
**Send the remaining** (refused if the photo in Completed changed
meanwhile) or **Cancel reprint**. After an unexpected stop it is settled
like a print, and a copy is never sent twice.

**U** works on the Printed tab too. Undoing a reprint removes its copies
still in Print; the photo stays in Completed. Undo steps back through
reprints, prints and rejects in the order they were made.
