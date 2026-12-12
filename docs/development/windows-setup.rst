Setting Up a Windows Machine
============================

Step by step, from a fresh Windows 10 or 11 machine to a running
development build, the tests and an installer. :doc:`building` lists
the prerequisites and the Make targets in more detail.

1. Install the tools
--------------------

Install these once, from a terminal or the vendors' installers:

- **Git for Windows** (includes Git Bash): ``winget install Git.Git``
- **Node.js 22 or newer**: ``winget install OpenJS.NodeJS.LTS``
- **Visual Studio 2022 Build Tools** with the *Desktop development with
  C++* workload: ``winget install Microsoft.VisualStudio.2022.BuildTools``,
  then pick the workload in the Visual Studio Installer.
- **Rust**: ``winget install Rustlang.Rustup``. The repository's
  :repo:`rust-toolchain.toml` makes ``rustup`` install the right version
  on the first build.
- **WebView2** is part of Windows 11 and of most Windows 10 machines; if
  the app's window stays blank, install the Evergreen runtime from
  Microsoft.

Close and reopen every terminal afterwards, so they see the new ``PATH``.
Cmder and other terminals that host several tabs only see it after the
whole program is restarted, not a new tab.

2. Get the code and the image libraries
---------------------------------------

From **Git Bash**:

.. code-block:: bash

   git clone <repository URL> picturesque
   cd picturesque
   scripts/setup-windows-libvips.sh
   npm ci

The script downloads the official libvips build (with LibRaw and
libheif), checks its checksum and unpacks it into ``target/``. Run it
again after ``cargo clean`` or deleting ``target/``. It ends by printing
two ``export`` lines; the build finds the libraries without them, but the
DLL folder must be on ``PATH`` (next step).

3. Put the DLL folder on PATH
-----------------------------

The app and the tests load the libvips DLLs from
``target\windows-runtime`` when they start. Add that folder to your user
``PATH`` once, in PowerShell (adjust the path to where you cloned):

.. code-block:: powershell

   $dir = "$HOME\Documents\picturesque\target\windows-runtime"
   [Environment]::SetEnvironmentVariable('Path',
     [Environment]::GetEnvironmentVariable('Path','User') + ";$dir", 'User')

Restart the terminal. Without this, the app exits at start or Windows
reports a missing DLL. For a single terminal session instead, in
``cmd``/Cmder::

   set PATH=%USERPROFILE%\.cargo\bin;%USERPROFILE%\Documents\picturesque\target\windows-runtime;%PATH%

4. Run the app
--------------

.. code-block:: bash

   npx tauri dev

The first build compiles the whole workspace and takes several minutes;
later ones are quick and reload on changes. Choose **Open folder…** and
pick a folder of JPEGs.

5. Run the checks
-----------------

From the repository root, in any terminal:

.. code-block:: bash

   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets --all-features -- -D warnings
   cargo test --workspace --all-targets
   npm run check -w ui
   npm run lint -w ui
   npm run test -w ui
   npm exec -w ui -- playwright install chromium   # once
   npm run e2e -w ui

The end-to-end tests start the development server themselves and need
``cargo`` on ``PATH``; ``'cargo' is not recognized`` means the terminal
was started before Rust was installed.

6. Build an installer
---------------------

.. code-block:: powershell

   npx tauri build --bundles 'msi,nsis'

Quote the list in PowerShell, which otherwise splits ``msi,nsis`` into two
arguments.

This writes ``target/release/bundle/nsis/*-setup.exe`` and
``target/release/bundle/msi/*.msi``, with the libvips DLLs included.
Copy the setup ``.exe`` to the station and run it; it installs for the
current user without administrator rights. The installer is not signed,
so SmartScreen warns on first run: choose **More info**, then **Run
anyway**. See :doc:`packaging`.

Troubleshooting
---------------

``unzip: command not found``
   Old copy of the setup script; it now falls back to Windows' own
   ``tar.exe``. Update the repository.

``LNK1181: cannot open input file 'raw_r.lib'``
   ``target/libvips-windows`` is missing: run
   ``scripts/setup-windows-libvips.sh`` again.

``program not found`` / ``'cargo' is not recognized``
   The terminal predates the Rust install. Restart it (all of Cmder).
