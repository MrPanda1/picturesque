Station Setup
=============

Do this once, on the station. Day-to-day work is in :doc:`daily-use`.

Install
-------

Run the installer from the releases page
(:doc:`/getting-started/install`). It works on Windows 10 and 11 and needs
no network.

Choose the folders
------------------

Open the **Settings** tab and, under **Folders**, set five folders
(:doc:`/features/station-folders`):

.. list-table::
   :header-rows: 1
   :widths: 20 80

   * - Folder
     - What it is
   * - Review
     - Where the camera puts its photos. **Change…** opens it.
   * - Print
     - Where print copies go. The printer software picks them up here.
   * - Completed
     - Originals that were sent to print.
   * - Reject
     - Originals you rejected.
   * - Staging
     - A work area. Copies are written and checked here, then moved into
       Print.

Settings refuses a choice that breaks one of these rules, and says what
to change:

- Every folder must already exist, and the app must be able to write to
  it.
- All five folders must be different.
- No folder may be inside another one.
- Staging must be on the same drive as Print. Review, Completed and
  Reject may be elsewhere.

Until the folders are set, the Review screen says which ones are missing.
Printing needs Print, Completed and Staging. Rejecting needs Reject.

Point the printer software at Print
-----------------------------------

In the printer software, watch the **Print** folder. Never point it at
Staging. Staging holds copies that are not finished yet.

The app never changes or deletes what is in Print once a copy is there,
and never touches the printer software's own archive folder.

Printing options
----------------

Under **Printing** in Settings (:doc:`/reference/settings`):

- **Default number of copies**, and the **Maximum number of copies**
  (1 to 99).
- **Move to the next photo after printing or rejecting**: on by default.
- **Ask before rejecting a photo**: off by default. Turn it on to get a
  question before every reject.
- **Ask how many copies before printing**: on by default. **Print** then
  shows the number of copies to confirm or change, and :kbd:`Enter`
  prints. Turn it off to print at once.

Under **Display and start**, all on by default: **Turn photos upright from
their camera orientation**, **Reopen the Review folder at start** (off
starts with no folder open; pick it from the folder menu) and **Start with
the window maximised**.

One copy of the app
-------------------

Run only one copy of the app on the station. If you start a second one, it
says *Picturesque is already running* and closes.

Closing the window while the app is working hides it in the tray. Click
the tray icon to bring it back.

Check it works
--------------

Put one test photo in Review, click it, click **Print 1 copy** at the
bottom and press :kbd:`Enter`. See the copy appear in Print and the
original in Completed. Click **Undo** to take it back. The keys
:kbd:`P` and :kbd:`U` do the same.
