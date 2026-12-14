Installing
==========

LionsLens runs on Windows 10 and 11 (64-bit).

Installers are attached to each
`release <https://github.com/denyszorinets/picturesque/releases>`_:

- ``LionsLens_*_x64-setup.exe``
  (installs for you, no administrator rights needed) or
  ``LionsLens_*_x64_en-US.msi`` (for all users). The installers are not
  signed yet: if SmartScreen warns, choose **More info → Run anyway**.
  HEIC photos (from iPhones) are catalogued but cannot be shown or
  analyzed on Windows yet (:issue:`135`).

You can also build the app from source (:doc:`/development/building`,
:doc:`/development/packaging`).

What you need
-------------

- Everything works offline.
- A 64-bit CPU.

Where LionsLens keeps its data
--------------------------------

LionsLens reads your photos where they are and never copies them. The
catalog and thumbnails live in the application's data and cache
folders (:doc:`/reference/data-locations`). Removing the app does not
touch your photos.

Versions before the rename to LionsLens installed as *Picturesque*. LionsLens
installs as a separate app with its own data folder, so it starts with
default settings and no print history; uninstall Picturesque once nothing
is left unfinished in it.

Next: :doc:`first-cull`.
