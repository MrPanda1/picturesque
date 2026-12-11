ADR-0018: Review Folder Only: No Library, No Import Copy
=========================================================

:Status: Accepted; supersedes
   :doc:`ADR-0008 <0008-non-destructive-verified-import>`,
   :doc:`ADR-0014 <0014-optional-source-deletion>` and
   :doc:`ADR-0017 <0017-delete-originals-after-import>`, and amends
   :doc:`ADR-0012 <0012-continuous-import-pipeline>` and
   :doc:`ADR-0013 <0013-folder-sessions>`; amended by
   :doc:`ADR-0019 <0019-no-culling-decisions>`
:Date: 2026-12-11

Context
-------

Upstream Picturesque is a library manager: photos are imported by copy
into a Clean library laid out by a path template, decisions are written to
XMP sidecars, and originals can be deleted after a verified import. The
fork is a Photo Review & Print Station: an operator reviews JPEGs that a
camera drops into one folder and acts on each at once
(``SRD - Fork Picturesque.md``, §15: keep the review capabilities, replace
the photo-management workflow). The fork does not copy photos to a library
and must not grow back into a library manager.

Decision
--------

- **One folder, in place.** The app reviews only the open folder, culled in
  place as :doc:`ADR-0013 <0013-folder-sessions>` describes. It is reopened
  at startup and is the pipeline's single watched source
  (:doc:`ADR-0012 <0012-continuous-import-pipeline>`).
- **No folder open is idle.** The app runs on an empty in-memory catalog,
  so photos an older library left in ``catalog.sqlite`` never show. The
  empty view offers **Open folder…**.
- **Removed:** the library and its folder setting, import copy and
  verification, path templates, additional import folders, offers to
  delete originals, **Clear folder…** and **Copy keepers…**, export, the
  setup wizard and the Library entry of the folder menu. Settings files
  that still hold removed keys keep loading.
- **Related removals** recorded here: XMP sidecar writing and the Finish
  folder step (commit a7ae12f; existing sidecars are still read and move
  with their photo, which amends
  :doc:`ADR-0009 <0009-xmp-sidecars-for-culling-decisions>`), and the
  reverse geocoder, places and the place filter (commit 708e8f6, which
  supersedes :doc:`ADR-0007 <0007-offline-reverse-geocoding>`). Linux and
  macOS are no longer supported (commit bb6b1fc).
- **A removed file leaves the catalog.** ``drop_missing`` forgets the
  import jobs of a removed photo, duplicate jobs included, so a duplicate
  file is catalogued once its twin leaves the folder, and a file moved
  back is catalogued again.
- **Rejects** still move into ``_Rejected`` inside the folder, as before.
  The SRD's immediate move to an external Reject folder, and Print, are
  separate, upcoming decisions. *Amended by*
  :doc:`ADR-0019 <0019-no-culling-decisions>`: the deferred reject move was
  removed with all culling decisions.

Consequences
------------

- The copy-and-verify guarantees of ADR-0008 no longer apply to any
  feature. The hard rules of the fork (never lose or overwrite a photo;
  verify the destination before an original leaves Review) take over for
  Print and Reject routing, and need their own ADR.
- The catalog tables for import sources and jobs stay, as the pipeline
  still uses them for the one watched folder.
