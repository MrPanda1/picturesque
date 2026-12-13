ADR-0021: Action Bar and Copies Confirmation
============================================

:Status: Accepted; amends ``SRD - Fork Picturesque.md`` §6.1
:Date: 2026-12-12

Context
-------

Version 0.3.0 put Print, Reject and Undo on the keys P, X and U, with the
copy count as a small control in the toolbar. Testing on the real station
(2026-12-12) showed that the operators are mostly people who are not
comfortable with computers: they look for something to click, not for a
key, and they wanted to see how many copies a print makes before it goes
to the printer. The SRD said Print must not ask for confirmation, to keep
review fast.

Decision
--------

- **Action bar.** One bar fixed along the bottom of the review screen,
  shared by the loupe and compare (they end above it), with large
  labelled buttons at least 44 px high: **−** / **Copies: N** / **+**,
  **Print N copies** (green, singular for one), **Reject** (red) and
  **Undo**. Each shows its key in small text. The buttons call the same
  functions as the keys and act on the same photos (the active photo in
  compare, the loupe photo, else the selection, else the focused photo).
  The toolbar's copy control moved into the bar, so the count is shown in
  one place.
- **Disabled with a reason.** Print and Reject are off when there is no
  photo to act on or a folder they need is not set; the tooltip says
  which. All three are off while an action runs. Whether there is
  anything to undo is not known without asking the backend, so Undo
  stays on and the message says *Nothing to undo.*
- **Copies confirmation.** A new setting ``confirm_copies``, on by
  default, added like ``confirm_reject``. When on, Print opens a small
  dialog with the count in a large field (selected, so typing replaces
  it), − and +, Up/Down, Enter to print and Esc to cancel, clamped to
  1 … ``copies.max``; invalid input is shown inline and cannot be printed.
  The state lives in ``print-prompt.svelte.ts``; the dialog follows the
  reject confirmation (a modal that stops key events from reaching the
  views behind, plus a capture handler for keys while focus is outside
  it).
- **This print only.** The count chosen in the dialog is not written back
  to the toolbar count. The bar's count is what the operator set for the
  session (SRD §6.2); a one-off change for one photo should not carry over
  to the next one unnoticed.
- The SRD §6.1 sentence forbidding a confirmation is replaced by the
  optional confirmation.

Consequences
------------

- Keys keep working, so experienced operators lose nothing, and can turn
  the confirmation off.
- With the confirmation on, a print takes one more key (Enter).
- The review screen loses 4.5 rem of height to the bar.
- e2e specs that press P turn ``confirm_copies`` off in their setup, and
  separate specs cover the dialog and the buttons.
