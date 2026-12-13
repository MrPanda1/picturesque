ADR-0022: Reprint from Completed without a Schema Change
========================================================

:Status: Accepted; adds ``SRD - Fork Picturesque.md`` §6.6
:Date: 2026-12-12

Context
-------

Station testing (2026-12-12, note 5) asked for a way to find photos
printed recently and print them again: a customer wants another copy, or
the printer jammed. A printed photo has left Review: its JPEG is in the
Completed folder, and only the operation journal
(:doc:`0020-journaled-file-routing`) remembers it. The journal's schema
(migration 0021) has kinds ``reject``, ``print`` and ``undo`` and no
column linking one print to another.

Decision
--------

- **A reprint is a ``print`` operation with copy steps only.** Its
  ``photo_id`` is ``null``, ``photo_name`` is the original print's (the
  JPEG's name in Review), ``copies`` is N, ``undoes`` is ``null``. Each
  of its N steps is a ``copy`` from the JPEG in Completed through Staging
  into Print, with the hash the original print journaled. No migration.
- **Invariant: a normal print always moves its JPEG** (to Completed). So
  ``Operation::is_reprint`` is *kind is print, no photo and no step is a
  move*.
  ``Operation::print_source`` finds the JPEG either way: the first copy's
  source for a reprint, the destination of the move whose source is the
  copies' source for a print. A reprint of a reprint resolves the same
  way.
- **Everything else is the print's.** ``reprint`` checks the JPEG is
  still in Completed with that hash, names the copies with
  ``print_names_for`` on the original name (numbering continues through
  the journal, ``dst_used``), begins and calls ``send``. ``move_all``
  with no move steps does nothing, so staging, publishing, the
  ``attention`` dialog (Finish, Cancel), recovery and the crash
  guarantees are those of a print. Finish also checks the JPEG in
  Completed is unchanged.
- **Undo of a reprint** is an ``undo`` with only ``remove`` steps: our
  copies still in Print are removed, the JPEG stays in Completed and
  nothing is catalogued again. Undo order is unchanged (``last_undoable``).
- **The Printed tab lists from the journal**, through a new port method
  ``committed_prints(since, before_id, limit)``: committed prints and
  reprints newest first, each its own row; undone prints are ``undone``,
  not ``committed``, so they are not listed. The query walks the primary
  key backwards and stops at the first operation older than ``since``
  (ids grow with time), then loads the listed operations' files in one
  query; no index is added. Show more offers the day of the newest
  earlier print (``older``, one ``limit`` 1 call), whether or not its
  file is still in Completed; a row whose file is gone shows Reprint
  disabled. Thumbnails are
  rendered from Completed (``printed/{size}/{operation}``) only while the
  file still holds the journaled hash, cached by that hash like any image.

Consequences
------------

- No schema change, no data migration; older journals list their prints
  at once.
- The predicate rests on the invariant above. A future print that moves
  nothing would be taken for a reprint; such a change must add a kind
  (with a migration) instead.
- There is no link from a reprint to the print it came from; only the
  name and the hash tie them. Undo, recovery and the listing do not need
  one.
- Statistics or history that count ``print`` operations count reprints as
  prints.
- A photo whose JPEG was moved or edited in Completed cannot be
  reprinted; the button says *No longer in Completed* (by size; Reprint
  checks the contents).
