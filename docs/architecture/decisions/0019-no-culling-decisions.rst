ADR-0019: No Culling Decisions: Photos Are Printed or Rejected
==============================================================

:Status: Accepted; supersedes
   :doc:`ADR-0009 <0009-xmp-sidecars-for-culling-decisions>` and amends
   :doc:`ADR-0018 <0018-review-folder-only>`; file routing in
   :doc:`ADR-0020 <0020-journaled-file-routing>`
:Date: 2026-12-11

Context
-------

Upstream Picturesque is a culling tool: the user marks photos as picks or
rejects and gives them star ratings, decisions are stored in the catalog
(and were once written to XMP sidecars), existing sidecars seed a photo's
decision on import, and **Move rejects…** later moves the rejected photos
into ``_Rejected`` inside the folder, as one undoable batch.

The fork is a Photo Review & Print Station (``SRD - Fork Picturesque.md``).
An operator acts on each photo right away: **Print** writes copies for the
printer software and moves the original to Completed, **Reject** moves it
to an external Reject folder. A photo's state is where its file is, not a
flag in the catalog. A deferred reject batch, stars and picks have no place
in that workflow, and their keys (P, X, U, 0–9) are needed for Print,
Reject, Undo and the number of copies.

Decision
--------

- **No decisions.** Picks, rejects, unflagged, star ratings, auto-advance
  and decision undo/redo are removed from the UI, the command API
  (``set_decisions``; ``flag``/``rating`` on photos; ``flags``/``min_rating``
  filters; ``flags``/``ratings`` facets) and the code. Every photo in the
  folder is awaiting review.
- **No deferred rejects.** ``plan_reject_move``, ``move_rejects`` and
  ``undo_reject_move`` and **Move rejects…** are removed. Photos an older
  version moved into ``_Rejected`` show again as awaiting review.
- **Sidecars are not read.** Decisions in existing XMP sidecars are
  ignored, so the XMP reader and its ``quick-xml`` dependency are gone.
  Sidecars are still grouped with their photo and listed as its files.
- **Keys freed.** P, X, U and 0–9 do nothing until Print, Reject, Undo and
  the copy count use them. Space, C, B, S, J, the quality score and its
  sort stay.
- **Statistics** count photos in Review per camera and lens, most used
  first; keepers and keeper rates are gone.
- **Ranking** no longer puts rejected photos last; photos not analyzed yet
  still rank last.
- **Schema unchanged.** The ``decision`` and ``reject_move`` tables stay,
  unread and unwritten, since shipped migrations are never edited.

Consequences
------------

- The removed commands return ``unknown_command``.
- Print and Reject (to be built) must route files with the same care the
  removed ``rejects.rs`` took: plan, move each photo's files all or
  nothing, roll back on failure, and repair a move interrupted halfway.
  Its code is in the git history.
- A decision stored by an earlier version is lost to the user; the files
  are untouched.
- This amends the *Rejects* line of
  :doc:`ADR-0018 <0018-review-folder-only>`: rejects no longer move into
  ``_Rejected``.
