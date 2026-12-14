ADR-0024: Paper count and prints per day
========================================

:Status: Accepted; extends ``SRD - Fork Picturesque.md`` §6, §11
:Date: 2026-12-14

Context
-------

The printer does 150 prints per pack of paper and ink. Operators ran out
mid-event without warning. They also wanted to know how many prints a day
produced.

Decision
--------

- **Prints left is counted from the journal, not stored.** The setting
  ``paper`` holds ``per_pack`` (default 150, 1 to 9999), ``left`` and
  ``used_then``. The journal's *paper used* is the print copy steps that
  are done or placed, minus the copies an Undo removed from Print (remove
  steps done), counted with one aggregate query. Prints left = ``left``
  minus (paper used now − ``used_then``). A copy the printer already took
  is therefore not given back by Undo; a print that stopped halfway counts
  what reached Print; a cancelled print keeps the copies the printer took
  as used. The count can go below zero.
- **Commands.** ``paper_status`` returns ``{ left, per_pack }``.
  ``set_paper_left`` (0 to 9999) sets ``left`` and ``used_then`` to the
  paper used at that moment, under the routing lock. ``print_history`` takes
  ``since`` and ``utc_offset_minutes`` and returns, newest first, one
  ``{ day, photos, copies }`` per local day with prints (committed prints
  and reprints; undone ones excluded). Days are cut with the offset at
  the time of the call, so on a daylight-saving change day a print near
  midnight may land on the neighbouring day.
- **UI.** An *N prints left* button in the action bar and on the Printed
  tab opens the *Paper and ink* editor. It is amber at 10 or fewer and
  red, *Out of paper*, at 0 or fewer. The print dialog warns when fewer
  prints are left than requested but never blocks. Operator-facing text
  says *paper* or *paper and ink*, never *ribbon*.
- **Prints per day.** The Statistics tab shows the last 30 local days;
  the Printed tab's day headings show photos and copies.
- **No schema change.**

Alternatives considered
-----------------------

- **A stored counter decremented per print.** Rejected: it drifts after a
  crash, a partial print or an Undo, because the counter and the files are
  changed separately. Counting from the journal cannot disagree with it.
- **Blocking Print at zero.** Rejected by the maintainer: the count is
  only the operator's estimate, and a stopped print is better than a
  refused one.

Consequences
------------

- The count is an estimate. It does not know about test prints or paper
  changed without pressing *New paper*.
- The count depends on the journal keeping its operations; pruning the
  journal would need ``used_then`` adjusted by what was pruned.
