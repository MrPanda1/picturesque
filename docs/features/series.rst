.. _features-series:

Series
======

A **series** is a run of photos taken close together that show the same
scene: a burst, or several attempts at the same shot. Picturesque finds
series automatically, so you can compare their photos and keep the best.

How series are found
--------------------

Photos are taken in capture order. A photo joins the current series when
both are true:

- it was taken at most **10 seconds** after the previous photo, and
- it **looks like** one of the series' last three photos: their
  perceptual hashes differ by at most **16 bits**
  (:doc:`/reference/similarity`).

Otherwise it starts a new series. A single odd frame (someone walking
through the shot) stays in the series when the next photo looks like the
series again. A series has at least two photos; photos without a capture
date are never in a series.

Until a photo has been analyzed, it is grouped by time alone. Series are
updated in the background as analysis progresses and after new photos arrive
(:ref:`features-library-analysis`).

Adjusting the thresholds
------------------------

In **Settings → Series**, set the longest pause between shots and
the similarity limit (:ref:`reference-settings-series`). Series are
regrouped as soon as you save.

The best photo
--------------

Each series has a **best photo**, ranked from the technical scores
(:doc:`/reference/quality-scores`):

.. code-block:: text

   score = (wₛ · sharpness + wₑ · exposure + wₙ · low noise)
           / (wₛ + wₑ + wₙ)

- **Sharpness** is relative to the sharpest photo of the series: 1 for the
  sharpest, 0.25 less for each halving of detail. In a burst every frame
  may be "sharp"; the crispest one still wins.
- The weights default to 0.6 (sharpness), 0.3 (exposure), 0.1 (noise) and can be changed in **Settings → Series**
  (:ref:`reference-settings-ranking`). Only their ratios matter.
- Photos not analyzed yet rank last.
- Ties go to the earlier photo, so the ranking never changes by itself.

Whether this matches your own choices can be measured on a shoot of yours
with :repo:`spikes/ranking/README.md`.

You can **choose the best photo** yourself. Your choice wins over the
ranking and is kept when series are recomputed; if a series contains
several photos you chose (after joining series), the latest choice wins.
Withdrawing a choice returns the series to the ranking. The best photo is
recomputed when scores arrive and when the weights change.

.. _features-series-score:

Combined score
--------------

Every photo also gets a combined **score** (0–1) for comparing photos
across the library: the technical overall score. The loupe shows it as
**Score**, and **Best quality first** sorts by it.

Correcting series
-----------------

When the automatic grouping is wrong, mark a photo:

- **Split:** the photo starts a new series.
- **Join:** the photo belongs to the series of the photo before it, even
  if it was taken later or looks different.

Corrections are saved per photo and applied every time series are
recomputed, so they survive new photos and threshold
changes. Removing a correction returns that photo to automatic grouping.

In the timeline, select a photo and press **S** to split before it or
**J** to join it to the photo taken before it; pressing the same key again
removes the correction (:doc:`/reference/keyboard-shortcuts`).

Series in the grid
------------------

In the Review timeline:

- The photos of a series sit inside a **frame**. When a series continues
  on the next row, the frame's edge there is dashed and open.
- The best photo has a **green border** and a star badge.
- The loupe shows a ribbon of the whole series and can show the best photo
  beside the current one (**V**, :ref:`features-library-loupe`). In the
  ribbon the best frame has an accent border and a star badge, and the
  loupe shows **★ Best** next to the file name when the photo shown is
  its series' best.
- Printing one photo of a series can also reject the others
  (:ref:`features-print-reject-rest`). Nothing else you do to a photo
  affects the rest of its series.
- Press **C** to compare the photos of the selected photo's series side by
  side, best first (:ref:`features-compare`).
- Press **B** to make the selected photo (or the photo in the loupe) the
  best of its series; press it again on that photo to withdraw the choice
  (:doc:`/reference/keyboard-shortcuts`).
- **Stack series** (above the timeline) shows each series as its best
  photo, with a stack button giving the series' size. Click it to show
  all photos of that series; click the stack button (now without a
  number) on its best photo to stack it again. Stacking works with filters: a stacked series shows its
  best-placed photo among those matching the filters. Whether series are
  stacked is kept for the session.

The grid updates by itself whenever series or their best photos change:
during analysis (at least every five seconds while photos are being
analyzed), after new photos and corrections.
