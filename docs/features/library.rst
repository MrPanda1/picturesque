Reviewing Photos
================

The **Library** tab shows the photos of the open folder
(:doc:`/features/folders`) as a timeline, oldest first, grouped by the day
it was taken. Each day starts with a header showing the date and how many
photos it has. Photos without a capture date come last, under *No date*.

The timeline stays fast with tens of thousands of photos: its full height
is known from the number of photos per day, only the rows on screen (and
a margin around them) are drawn, and photo details are loaded page by
page as you scroll. New photos appear as the folder's watcher finds them.

New arrivals never move you: the selected photo, the photo in the loupe
and its series ribbon stay on the same photo, whether the new photo lands
before it, after it or joins its series. Only the position number
changes. Oldest first (the default) puts photos straight from the camera at
the end, so the numbers ahead of you stay put too.

The app opens maximised. **F** switches to full screen, from the timeline,
the loupe or compare; **Esc** leaves it.

The bar above the timeline shows how many photos are awaiting review
(**48 in Review**; with a filter on, **12 shown · 48 in Review**), and the
selected photo's file name and position (**IMG_0042.JPG 7 / 48**).

There are no picks, rejects or star ratings: every photo stays in the
folder, awaiting review, until it is printed or rejected
(:doc:`/architecture/decisions/0019-no-culling-decisions`).

Tiles
-----

Each tile shows the whole photo (never cropped), with:

- **RAW** when the photo has a RAW file. For a RAW+JPEG pair the tile
  shows the camera's JPEG, or the RAW if
  :ref:`pair_view <reference-settings-pair-view>` says so. A RAW that
  cannot be rendered falls back to its JPEG.
- a green border and a star on the best photo of a series; the photos of a
  series are framed together (:ref:`features-series`).

Hover a tile for its file name, capture time and camera.

Selecting photos
----------------

.. list-table::
   :header-rows: 1

   * - Action
     - Selection
   * - Click
     - Only that photo.
   * - Shift+click
     - Every photo from the last clicked one to this one, across days.
   * - Ctrl+click
     - Adds or removes that photo; Shift+Ctrl+click adds a range.
   * - The round checkbox on a tile (shown on hover, and on every tile
       while several are selected)
     - Adds or removes that photo, without a modifier key.

With two or more photos selected, **Compare** (or **C**) shows them side
by side (:doc:`/features/compare`).

The number of selected photos is shown above the timeline.

.. _features-library-loupe:

Loupe
-----

Double-click a photo, or press **Enter** on the selected one, to view it
large. The photo is fitted to the window; zoom to 100% to check
focus. The bar at the bottom shows the file name and the position
(**IMG_0042.JPG 7 / 48**), and with a filter on, how many photos are in
Review.

.. list-table::
   :header-rows: 1

   * - Key
     - Action
   * - ← / →
     - Previous / next photo
   * - Z, or click the photo
     - Toggle 100% zoom. Clicking zooms in on the spot you clicked; drag to
       move around, click again to fit.
   * - I
     - Show or hide the information panel
   * - R
     - Switch between the RAW and the JPEG of a RAW+JPEG pair
   * - F
     - Full screen, or back to the window
   * - Esc
     - Leave full screen, then 100% zoom, then close the loupe

The information panel shows when and where the photo was taken (with the
UTC offset when known), camera, lens, exposure (aperture, shutter speed,
ISO, focal length), size and the photo's files with their
sizes. Closing the loupe leaves the last viewed photo selected in the
timeline.

For a photo in a :doc:`series </features/series>`, a **ribbon** along the
bottom shows every photo of the series in capture order, with the shown one
outlined, the best marked *Best*, and
"3 of 7" saying where you are. Click a frame to open that photo (frames of
photos hidden by a filter or by stacked series are greyed out and cannot be
opened from here). **Compare with best** (or **V**) shows the series' best
photo beside the shown one, so the two can be judged at once; when the shown
photo is the best, the runner-up is shown, labelled *Runner-up*. The switch
is kept while the app is open and is off at first. The second photo uses the
same RAW/JPEG choice and is hidden while the shown photo is at 100%.

The fitted view uses a 2048-pixel preview. 100% zoom uses a full-size
image, created the first time you zoom into a photo and then cached
(:doc:`/reference/data-locations`).

.. _features-library-raw-jpeg:

RAW+JPEG pairs
~~~~~~~~~~~~~~

For a RAW+JPEG pair, the bar at the bottom has a **JPEG · RAW** switch
(or press **R**). It starts on the file
:ref:`pair_view <reference-settings-pair-view>` chooses (the JPEG by
default), and your choice stays while you move through photos until the
loupe is closed. While zoomed to 100%, the same spot stays in view. A photo
with one file shows which one it is (**RAW**, **JPEG**, **HEIC** …). The RAW
is shown through the preview the camera stores inside it, so it often
looks much like the JPEG. If a file cannot be rendered, the loupe says so
and offers the other one.

Filters
-------

The **Filters** panel beside the timeline (toggle it with the
**Filters** button) narrows the timeline to matching photos:

.. list-table::
   :header-rows: 1

   * - Filter
     - Shows
   * - Camera
     - Photos taken with that camera: one button per camera, with its
       photo count, the most used first (the six most used, then **All N
       cameras**). Click the chosen camera again, or **Any**, to show
       every camera. Files that spell one camera differently (*Canon* /
       *EOS R5* and *Canon* / *Canon EOS R5*) are one camera.
   * - Lens
     - Photos taken with that lens
   * - Date
     - Photos taken from / until a day (both included)
   * - Quality
     - Photos whose sharpness, exposure and/or low-noise score is at least
       25, 50 or 75% (:doc:`/reference/quality-scores`). Photos not analyzed
       yet are hidden while a quality filter is on.
   * - Best of each series only
     - Hides photos that are in a series but are not its best photo
       (:ref:`features-series`); photos in no series stay.

Filters combine: a camera and a date range show that camera's photos
from those days. Every option shows how many photos
in the folder have it. Active filters appear as chips above the
timeline; remove one with its cross, or all with **Clear all**. Filters are
kept while the app is open.

The timeline, day headers and counts all reflect the filters.

Sorting
-------

The menu above the timeline orders it:

- **Oldest first** (default) and **Newest first** group photos by day.
- **Recently imported** lists the photos found most recently first.
- **Best quality first** orders by the combined score
  (:ref:`features-series-score`) and shows
  each photo's score on its tile; photos not analyzed yet come last.

The last two show one list without day headers. Sorting works with every
filter and with **Stack series**, and is kept while the app is open.

.. _features-library-analysis:

Background analysis
-------------------

Picturesque analyzes every photo in the background to
score its sharpness, exposure and noise
(:doc:`/reference/quality-scores`) and to hash its visual layout for
finding similar photos (:doc:`/reference/similarity`), which groups photos
into :doc:`series </features/series>`. The loupe shows the scores under
**Quality**. While it works, the progress ring at the top right shows
**Analyzing 120 / 300** (:ref:`features-library-progress`). Photos on screen are analyzed first, so scrolling
to a day gets its results within seconds. Analysis continues where it left
off after the app restarts.

.. _features-library-progress:

Progress ring
~~~~~~~~~~~~~

The ring at the top right of the window shows background work on every
tab, one thing at a time:

.. list-table::
   :header-rows: 1

   * - Shows
     - Meaning
   * - **Importing · 12 left**
     - New photos in the folder are being read and catalogued; the ring
       spins.
   * - **Looking for photos**
     - The folder is being scanned.
   * - **Analyzing 120 / 300**
     - Photos are being analyzed; the ring fills as they finish.
   * - **Import paused**, **Analysis paused**
     - Work waits, for example for disk space (amber).
   * - **Up to date**
     - Nothing is waiting.

Photos that could not be read are counted in red next to it. Click
the ring for details (what is being copied, why work is paused) and
**Open Activity**.

.. _features-library-reanalyze:

Analyzing photos again
~~~~~~~~~~~~~~~~~~~~~~

Each photo is analyzed once. To analyze photos again, for example after
an analysis failed:

- select photos in the timeline and click **Re-analyze** above it, or
- click **Re-analyze all photos** in **Settings → Analysis** (and confirm).

The photos go back into the queue, the selected ones first, and the
progress ring shows **Analyzing …** again. Until a photo's new results are
ready, its earlier ones stay in use, so scores, series and
quality filters keep working meanwhile; when the new results are stored,
series are updated. A best photo you chose is never changed.
