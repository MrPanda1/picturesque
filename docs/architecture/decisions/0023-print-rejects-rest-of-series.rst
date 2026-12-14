ADR-0023: Print can reject the rest of the Photo's Series
=========================================================

:Status: Accepted; amends ``SRD - Fork Picturesque.md`` §4.2, §5.2, §6.1 and §9.1, and rule 5 of ``CLAUDE.md``
:Date: 2026-12-13

Context
-------

Station testing (2026-12-13): the operator worked in the loupe with the
series ribbon and clicked Print on the best frame. She then rejected the
rest of the burst one photo at a time. Until now "grouping is display only":
an action on one photo never touched the others in its series (SRD §5.2).

Decision
--------

- **Print may also reject the other photos of the printed photo's
  series.** This supersedes "grouping is display only" for this one
  opt-in action; every other action still affects one photo.
- **UI.** When printing one photo that is in a series, the print dialog
  shows *Reject the other photos of the series* (**R** toggles it). Its
  default is the new setting ``reject_rest`` (on by default; Settings,
  **Printing**). With the copies dialog off (``confirm_copies``), the
  setting applies directly to any print of a single photo in a series.
  Printing several selected photos never rejects anything.
- **API.** ``print_photo`` takes an optional ``reject_rest`` (default
  false). After the print commits, each other member of the series, as
  catalogued at that moment, is rejected one by one as an ordinary
  journaled reject (:doc:`0020-journaled-file-routing`). A reject that
  fails stops the remaining ones; the print stands.
  ``PrintResult.rejected`` lists the names now in Reject and
  ``PrintResult.not_rejected`` says why the rest stopped. A photo that is
  gone (not found) is skipped silently. Photos that arrive after the
  print are not touched.
- **Schema.** Migration ``0024_operation_batch.sql`` adds a nullable
  ``operation.batch`` (``INTEGER REFERENCES operation(id)``). Each such
  reject records the id of the print as its ``batch``.
- **Undo.** One Undo reverts the whole batch: the rejects newest first,
  then the print, each as its own undo operation. If one fails partway,
  Undo stops; Undo again continues with the rest.
  ``UndoResult.batch_restored`` lists the series photos brought back.
  Undo never crosses into an operation outside the batch.
- **Recovery is unchanged.** Each reject and the print are ordinary
  journaled operations, recovered as before. A crash between the print
  and its rejects leaves the remaining photos in Review.

Alternatives considered
-----------------------

- **No schema change, step-by-step undo.** Rejects would be plain
  operations and the operator would press Undo once per photo. Rejected by
  the maintainer: one action should have one Undo.
- **Always reject the rest on any print, without an opt-out.** Rejected:
  it would discard photos the operator may want to print next (the ribbon
  often holds two good frames). The checkbox and setting keep it a choice.

Consequences
------------

- The rule "an action on one photo never affects other photos of its
  series" has one exception, this one. Grouping stays a display feature
  everywhere else, and the series is only read to choose the photos.
- Undo of such a print is several undo operations; the one that is
  ``last_undoable`` follows the batch, and Undo does not reach past it.
- Photos are rejected one at a time, so a failure part-way is possible and
  is reported rather than rolled back; the print is never undone because a
  reject failed.
- The loupe shows a *★ Best* badge next to the file name when the shown
  photo is its series' best, and the ribbon's best frame has an accent
  border and a star badge, so the operator can see which photo the batch
  keeps in view.

Finishing a print that stopped halfway (``resolve_operation`` with
``finish``) never rejects the rest of the series: the operator decides
again from Review.
