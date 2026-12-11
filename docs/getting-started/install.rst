Installing
==========

Picturesque runs on Windows 10 and 11 (64-bit).

Installers are attached to each
`release <https://github.com/denyszorinets/picturesque/releases>`_:

- ``Picturesque_*_x64-setup.exe``
  (installs for you, no administrator rights needed) or
  ``Picturesque_*_x64_en-US.msi`` (for all users). The installers are not
  signed yet: if SmartScreen warns, choose **More info → Run anyway**.
  HEIC photos (from iPhones) are catalogued but cannot be shown or
  analyzed on Windows yet (:issue:`135`).

You can also build the app from source (:doc:`/development/building`,
:doc:`/development/packaging`).

What you need
-------------

- Everything works offline.
- A 64-bit CPU.

Where Picturesque keeps its data
--------------------------------

Picturesque reads your photos where they are and never copies them. The
catalog and thumbnails live in the application's data and cache
folders (:doc:`/reference/data-locations`). Removing the app does not
touch your photos.

Next: :doc:`first-cull`.
