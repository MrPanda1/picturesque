ADR-0020: Journaled File Routing
================================

:Status: Accepted; builds on
   :doc:`ADR-0019 <0019-no-culling-decisions>`
:Date: 2026-12-11

Context
-------

Print and Reject move the operator's original photos out of the Review
folder, and Print writes copies that external printer software picks up
(``SRD - Fork Picturesque.md`` §6, §7, §9). The hard rules
(``CLAUDE.md``) say a photo is never lost or overwritten, the printer never
sees a partial file, and a crash never causes a duplicate print. Folders
may be on different drives, files may be locked by another program, disks
fill up, and the app may stop at any moment.

Upstream's deferred reject move (``rejects.rs``, removed in
:doc:`ADR-0019 <0019-no-culling-decisions>`) renamed a photo's files all or
nothing inside one folder and repaired an interrupted move by looking for
files at the other location. That does not cover copies across drives or
print copies, and it cannot tell an interrupted operation from a file
someone else moved.

Decision
--------

**Every Print, Reject and Undo is an operation in a journal**, the
``operation`` and ``operation_file`` tables (migration 0021) in the home
catalog (``catalog.sqlite``), so it survives switching the Review folder
and is seen at startup whichever folder opens. Each file step is recorded
before it happens, and its state is written after it succeeded, so the
files are never behind the journal.

The operation:

.. mermaid::

   stateDiagram-v2
     [*] --> running: begin (operation and all files planned, one write)
     running --> committed: every file done, photo row removed
     running --> failed: stopped before anything changed, or rolled back
     running --> attention: stopped halfway, roll-back failed
     committed --> undone: a later undo committed
     running --> running: interrupted (recovery decides at startup)

A file step:

.. mermaid::

   stateDiagram-v2
     [*] --> planned
     planned --> staged: copy at temp, hash checked (copies across drives)
     staged --> placed: temp renamed to dst
     planned --> placed: renamed to dst (same drive)
     placed --> done: for a move, the source is removed
     planned --> skipped: rolled back
     placed --> skipped: moved back

Moving a file:

- **Same drive:** rename to the destination without replacing anything
  (``rename_no_replace``). On Windows this is ``MoveFileExW`` with only
  ``MOVEFILE_WRITE_THROUGH``: without ``MOVEFILE_REPLACE_EXISTING`` it
  fails atomically if the name is taken (even by a file the camera wrote
  a moment before), and without ``MOVEFILE_COPY_ALLOWED`` another drive is
  an error (``CrossDevice``), not a copy. ``std::fs::rename`` is never
  used: on Windows it replaces. Elsewhere (development only) it is a hard
  link then unlink, with no replacing fallback. The file is at the source
  or at the destination, never both and never neither.
- **Another drive** (the rename reports ``CrossDevice``; that is the
  same-drive check): copy to ``<dst>.picturesque-partial`` while hashing,
  compare with the hash recorded when planned (a mismatch means the file
  changed since it was catalogued: fail), hash the copy again, rename it
  to the destination without replacing, mark ``placed``, delete the
  source, mark ``done``. A source is never deleted before its destination
  is checked. The scanner ignores ``*.picturesque-partial``: it is not a
  photo format.
- **Collisions** are resolved before anything moves: a photo's files get
  one free stem (``unique_stem``) across all of them, so a RAW+JPEG pair
  and its sidecars keep matching names. A name used by another journaled
  step (``dst_used``) counts as taken.

An operation is **all or nothing per photo**. Before the first file moves,
the destination folder is checked again (exists, writable). If file *k*
fails, files 0 to *k*-1 are moved back and the operation is ``failed``,
with the photo still in Review; if moving back fails too, the operation
needs ``attention`` and its error names where each file is. Temporary
copies are removed.

A **roll-back is not journaled** step by step: putting a file back is a
move the other way (``dst`` to ``src``, through ``partial(src)`` across
drives), and a crash during it can leave a file journaled ``done`` that
is back at its source, or a copy at ``partial(src)``. The journal states
only say how far the forward move got; recovery does not trust them for
where a file is (see Consequences).

**Commit** marks the operation ``committed`` as soon as every file is
``done`` (the files are the truth), then forgets the photo's import jobs
and removes its catalog row. If that catalog update fails, the operation
stays committed and undoable, the operator is told, and the next scan of
Review drops the stale row (its file is gone). An undo's commit also
marks the operation it reverses ``undone``. The photo leaves the grid through the
usual ``series_changed`` refresh.

**Undo** reverses the latest committed Print or Reject that is not undone
yet; pressing it again steps further back. Undoing a Reject moves its
files back to the paths they had (even when another Review folder is open
now; a folder that no longer exists, or that is now the Print, Reject,
Completed or Staging folder or overlaps one, is an error), with a new stem on
collision, then scans the photo's folder at once so it is catalogued
again: the scan dedupes on path and file details (``offer_job``) and the
commit forgot the photo's jobs, so it is found as new. It is not left to
the watcher.

Decided by the maintainer (2026-12-11):

- Prints are byte-identical copies, staged in a **Staging folder** on the
  Print folder's drive, outside the other folders, then renamed into
  Print. Print names are ``<stem>_NNN<ext>``, numbered after names in
  Print, in staging and in the journal; the extension keeps its case.
- A print that stops after some copies reached Print leaves the original
  in Review; the operator chooses to send the remaining copies or to
  cancel (which removes only our copies still in Print).
- Rejects go flat into Reject, with a ``unique_stem`` suffix on collision.
- Undo restores to the photo's original place, even if another Review
  folder is open, and keeps stepping back through earlier actions.
- Recovery at startup checks files against the journaled hashes and asks
  the operator when the state is ambiguous; prints are never generated
  again silently.

Consequences
------------

- Startup recovery (to be built) reads ``running`` and ``attention``
  operations and, for each file, finds it by hash at ``src``, ``dst``,
  ``partial(src)`` and ``partial(dst)`` (``temp``), whatever its journaled
  state says, and sweeps leftover ``*.picturesque-partial`` files at those
  names.
- The journal grows with every action; it is small (one row per file) and
  kept as history.
- Commands: ``reject_photo`` and ``undo_last``, failing with
  ``routing_failed`` and an operator message
  (:doc:`/reference/api`).
