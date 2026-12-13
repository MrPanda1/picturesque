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

**Print** is one operation: ``copies`` ``copy`` steps (``src`` the JPEG in
Review, ``temp`` its name in Staging, ``dst`` its name in Print), then a
``move`` step for each of the photo's files to Completed, named as for
Reject. Before anything is journaled it checks the copy count, that the
photo has a JPEG, that Print, Completed and Staging are set, usable and
(Staging and Print) on one drive, and that every file is unchanged. Print
names continue past names in Print, in Staging (complete or
``.picturesque-partial``) and in any journaled step.

1. **Stage:** each copy is written with ``copy_hashing``; the hash it
   returns and a second hash of the copy must both match the journaled
   hash; the step becomes ``staged``. A failure removes our staged copies
   and the operation is ``failed``: nothing reached Print.
2. **Publish:** each staged copy is renamed into Print without replacing
   (``done``). If none reached Print, as above. If some did, the rest
   stay staged and the operation needs ``attention``; the command fails
   with ``print_incomplete``.
3. **Complete:** ``move_all`` moves the photo's files to Completed (it
   only touches ``move`` steps). A roll-back leaves the operation in
   ``attention`` too: every copy is in Print, the original in Review.
4. **Commit** as for Reject.

**A copy that may have been published is never staged again.** The
rename into Print is atomic and only a staged copy is renamed, so a copy
step that is ``staged`` (or later) whose staged copy is gone may be in
Print, or already taken by the printer, even if the journal could not
record ``done`` (a database error or a crash right after the rename).
Only a ``planned`` step is ever copied from the original. A ``planned``
step whose staged copy exists with our hash counts as staged (it is
journaled ``staged`` before the rename); one with another file there is
in the way (an error). ``open_operations`` counts copies delivered by the
same rule.

An ``attention`` print waits for the operator (``resolve_operation``):
**finish** first checks every original in Review against its hash (a
rename to Completed on the same drive checks nothing, so this runs even
when every copy is in Print; a changed original is refused and the print
stays waiting). A copy that may have been published counts as delivered:
``done`` if Print still holds our hash, otherwise reported as consumed,
never copied again. Finish then stages the ``planned`` copies, publishes,
completes and commits, so Print never holds more than the copies asked
for. **Cancel** removes every copy that may have been published when it
still holds the hash we wrote (the only time the app deletes in Print),
lists the rest as consumed, removes staged copies and ends ``failed``.
While any operation is open, Print, Reject and Undo are refused.

**Undo of a print** moves the originals back from Completed (as for a
Reject), and only then journals ``remove`` steps for the copies: a copy
still in Print with the journaled hash is removed (``done``); one that is
missing, changed, or cannot be removed (the printer software is reading
it) is ``skipped`` and reported as consumed.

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

- **Startup recovery** (``routing/recover.rs``) runs once when the app
  starts, before the first scan of Review, under the routing lock. For
  every open operation, ``running`` or ``attention`` (a crash may have
  stopped finishing or cancelling a print, or a drive was missing at an
  earlier start), it finds every ``move`` file by its hash at
  ``src`` and ``dst``, whatever its journaled state says. A file with
  another hash at one of those names is not ours and is never touched.

  - **Reject, undo of a reject:** every file complete at ``dst``: roll
    forward (a copy still at ``src`` after a placed move across drives is
    removed, ``dst`` being verified), commit, and for a reject forget the
    photo when the open session holds it. Otherwise, every file complete
    at ``src`` or ``dst``: put the ``dst`` ones back with ``put_back``
    (no replace; a taken ``src`` is ``attention``, never a rename) and end
    ``failed``. A file found nowhere: ``attention``, the error naming where
    each file is.
  - **Print:** never sent again on its own. A copy step counts as
    published by the rule above, or when Print holds our hash. None
    published: originals back in Review, our staged copies removed (each
    step reset to ``planned`` first, so a later recovery does not count
    it published), ``failed``. A ``planned`` step's Staging name is
    reserved by the journal in our own Staging folder, so whatever is
    there (a torn copy may be full size) is removed whatever its hash. Some published, and every original
    complete in Completed: published copies still in Print become
    ``done``, missing ones are named in the error as taken by the
    printer, commit. Otherwise: originals back in Review, checked staged
    copies kept (a step whose staged copy is swept is reset to
    ``planned`` first), ``attention`` with "k of N copies reached the
    Print folder"; finish and cancel then apply, and finish never
    re-copies a published step. A print already in ``attention`` with its
    originals in Review stays so, untouched, with a fresh message and no
    report line. A copy step ``skipped`` means a cancel was started: the
    print is never committed and only cancel is offered.
  - **Undo of a print:** every original back in Review: remove our copies
    still in Print (the rest listed as taken), commit (which marks the
    print ``undone``). Otherwise the originals go back to Completed and
    the undo ends ``failed``; the copies are untouched, since removes
    run only after every move.

  **Partial copies** are swept only at the names an operation journaled
  (``partial(src)``, ``partial(dst)`` and a copy's ``temp``), never by
  listing a folder, only once every file of the operation is complete at
  ``src`` or ``dst``, and only when the partial is ours: our hash, or
  shorter than our file (a copy cut short). A stale partial therefore no
  longer blocks its name after a restart. Each recovery step is one of
  the checked, no-replace primitives and is journaled after it happens,
  so a crash during recovery is recovered the same way at the next start.
  A recovery step that fails (a locked file) leaves the operation in
  ``attention``.

  A recovered commit keeps its report sentence as the operation's
  error text, so history shows it was recovered.

  What recovery did, one sentence per operation ("Finished rejecting
  IMG_0001.JPG after an unexpected stop."), is kept in memory and read
  once by ``recovery_report``; the review screen shows it in its banner.
  An event was not used: recovery runs before the UI is listening.

- An ``attention`` reject or undo still blocks every action. After the
  operator puts its files back together by hand, ``resolve_operation``
  with ``dismiss`` re-runs recovery on it under the lock: all back at
  their sources closes it (``failed``), all at their destinations commits
  it (so an undo's target is ``undone`` and a reject stays undoable);
  still not in one place, it is refused with where each file is. A print
  cannot be dismissed: only finish or cancel.
- **Finish** requires every original in Review, unchanged, and refuses
  once a cancel was started (any copy step ``skipped``). **Cancel** never
  touches originals, so it is allowed when one is gone (its history line
  says where they are); it journals each copy step ``skipped`` before
  removing its files, and checks steps already skipped again
  (``remove_ours`` is idempotent), so an interrupted cancel is repeated,
  and a copy we removed is not reported as taken by the printer.
- Removing our copy from Print (cancel, undo) hashes the file, then
  deletes it. Accepted: on Windows the hash read can briefly block
  printer software that opens the file exclusively at that moment (it
  retries or reports a busy file), and since the printer may open files
  with ``FILE_SHARE_DELETE``, a delete can succeed while the printer is
  reading the file, so a copy reported removed may still print.
- Names in the journal are compared without case on Windows
  (``dst_used``; ``COLLATE NOCASE``), as the file system does, so a
  consumed ``IMG_1_001.JPG`` keeps ``img_1_001.jpg`` from being picked
  again. Migration 0023 indexes ``dst`` and ``temp`` both ways, so each
  name checked is an index lookup, not a scan of the whole journal.
- One instance per data folder: two processes would share the journal,
  and the in-process lock does not cover that. Each entry point takes an
  exclusive lock (std ``File::try_lock``) on ``picturesque.lock`` next
  to the catalog for its lifetime (``picturesque_infra::instance``); a second desktop app
  shows "Picturesque is already running." and exits, a second dev server
  fails to start.
- The journal grows with every action; it is small (one row per file) and
  kept as history.
- Commands: ``print_photo``, ``reject_photo``, ``undo_last``,
  ``open_operations``, ``resolve_operation`` and ``recovery_report``, failing with
  ``routing_failed`` or ``print_incomplete`` and an operator message
  (:doc:`/reference/api`). ``resolve_operation`` accepts only
  ``attention`` operations: finish or cancel for a print, dismiss for a
  reject or undo; recovery leaves no operation ``running``.
- Reprint (:doc:`0022-reprint-from-completed`) is a ``print`` operation
  with copy steps only, from the JPEG in Completed; it reuses this
  journal, its recovery and Undo without a schema change.
