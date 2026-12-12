Packaging
=========

The Windows installers are built with ``make dist`` (``npx tauri build
--bundles msi,nsis``; in PowerShell quote it: ``--bundles 'msi,nsis'``) on Windows, after ``scripts/setup-windows-libvips.sh``
(:doc:`building`). The release workflow builds them too
(:doc:`releasing`). They land in ``target/release/bundle/<format>/``.

.. list-table::
   :header-rows: 1
   :widths: 18 22 60

   * - Format
     - Build on
     - Notes
   * - ``.msi``, setup ``.exe``
     - Windows 10 or later, 64-bit
     - Self-contained: the libvips, LibRaw and libheif DLLs from
       ``target/windows-runtime`` are installed next to the executable
       (:repo:`src-tauri/tauri.windows.conf.json`). The setup ``.exe``
       installs for the current user without administrator rights; the
       ``.msi`` installs for all users. The WebView2 runtime, part of
       Windows 11 and current Windows 10, is installed if missing. The
       libvips build has no HEVC decoder, so HEIC photos are not decoded
       (AVIF is; :issue:`135`).

.. _development-packaging-check:

Checking an installer
---------------------

Install the setup ``.exe`` (silently with ``/S``, or with the wizard) and
start the app: it must open its window and create its catalog in the data
folder (:doc:`/reference/data-locations`). The release workflow does the
same on every build.

Signing
-------

The installers are not signed yet. SmartScreen warns about unsigned
installers; an Authenticode certificate
(``bundle.windows.certificateThumbprint``) or a signing service removes
the warning.
