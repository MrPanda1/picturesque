# Picturesque

Free, open-source photo culling for Linux, Windows and macOS.

Picturesque groups your bursts, finds the sharpest frame and suggests the
keepers. It runs on your own computer. No subscription, no account, no
uploads.

**[Website](https://denyszorinets.github.io/picturesque/)** ·
**[Download](https://github.com/denyszorinets/picturesque/releases/latest)** ·
**[Documentation](https://denyszorinets.github.io/picturesque/docs/)**

![The Picturesque library: bursts framed as series, the best frame of each marked, picks and rejects](site/assets/library-light.webp)

## Features

- **Import:** copies photos from watched folders into a clean library built
  from a template (date, place, camera, …), skipping duplicates and
  verifying every copy. Originals are never modified unless you choose to
  delete them after a verified copy, as you go or when the import is done.
  A tray icon shows the progress of long jobs.
- **Series and best shots:** bursts grouped into series, each photo scored for
  sharpness, exposure and noise, the best frame marked and suggested as a keeper.
- **Culling:** pick, reject and rate from the keyboard, in the grid, the
  photo view or side by side in Compare; a ribbon shows the whole series
  and a switch puts the best frame beside the current one; every decision can
  be undone.
- **Filters:** by flag, rating, camera, lens, place, date and
  scores.
- **Statistics:** which cameras and lenses give you keepers, and the focal
  lengths you use.
- **Interoperability:** decisions written to XMP sidecars for darktable,
  digiKam and Lightroom; export picks as originals or resized JPEGs.

## Development

Built with Rust, Tauri 2 and Svelte 5. The devcontainer in `.devcontainer/`
has every dependency installed.

```bash
make check       # format check, clippy, tests, build
make docs-serve  # documentation preview
```

See `docs/development/building.rst` for details and
`docs/architecture/` for the architecture and decision records.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
