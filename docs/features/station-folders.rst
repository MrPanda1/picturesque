.. _features-station-folders:

Station Folders
===============

The station works with four folders (SRD §3), plus a Staging folder for
print copies. Set them in the **Settings** tab, under **Folders**; they are
kept between launches.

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
   * - **Staging**
     - Print copies while they are written and checked, before they are
       moved into Print complete. The printer software never sees it.

Until they are all set, the Review screen says which are missing and what
they block, for example *Set the Staging folder in Settings before
printing.* Printing needs Print, Completed and Staging; rejecting needs
Reject.

Rules
-----

Settings refuses a choice, with a message saying what to change, unless:

- each of Print, Reject, Completed and Staging is a full path to an
  existing folder you can write to;
- all five folders are different;
- no folder is inside another (Print inside Review, Review inside
  Completed, Staging inside Print, and so on), so the app never watches its
  own output and the Review folder never holds an output folder;
- Staging is on the same drive as Print, so a copy is moved into Print in
  one step and never appears there half-written.

Folders are compared after tidying the path (trailing ``\``, ``.`` and
``..``) and, on Windows, without regard to case. Links are not followed.
Print may be on another drive than Review.

The same drive means the same drive letter, or the same ``\\server\share``
for network folders, after following links. A folder mounted into another
drive's folders, or a mapped drive and its network path, count as different
drives; if Settings accepts a pair the system still cannot move between in
one step, printing reports it instead of exposing a partial copy.

The same rules apply when the Review folder changes: opening a folder that
is, holds or lies inside Print, Reject or Completed is refused.

A folder can be cleared again (**Clear**, then **Save**); the rules then
apply to the remaining ones.
