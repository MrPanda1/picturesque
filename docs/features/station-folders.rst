.. _features-station-folders:

Station Folders
===============

The station works with four folders (SRD §3). Set them in the **Settings**
tab, under **Folders**; they are kept between launches.

.. list-table::
   :header-rows: 1

   * - Folder
     - Holds
   * - **Review**
     - Originals from the camera, awaiting review. This is the open folder
       (:doc:`folders`): **Change…** in Settings is the same as **Open
       folder…** in the folder menu.
   * - **Print**
     - Print copies, picked up by the printer software.
   * - **Reject**
     - Rejected originals.
   * - **Completed**
     - Originals that were sent to print.

Until Print, Reject and Completed are all set, the Review screen says so:
*Set the Print, Reject and Completed folders in Settings before printing or
rejecting.*

Rules
-----

Settings refuses a choice, with a message saying what to change, unless:

- each of Print, Reject and Completed is a full path to an existing folder
  you can write to;
- all four folders are different;
- no folder is inside another (Print inside Review, Review inside
  Completed, Reject inside Print, and so on), so the app never watches its
  own output and the Review folder never holds an output folder.

Folders are compared after tidying the path (trailing ``\``, ``.`` and
``..``) and, on Windows, without regard to case. Links are not followed.
Print may be on another drive than Review.

The same rules apply when the Review folder changes: opening a folder that
is, holds or lies inside Print, Reject or Completed is refused.

A folder can be cleared again (**Clear**, then **Save**); the rules then
apply to the remaining ones.
