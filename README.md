# Photo Review & Print Station

A Windows 10/11 app for reviewing JPEGs as a camera drops them into a
folder and acting on each one right away. It runs offline: no account, no
uploads.

This is a fork of [Picturesque](https://github.com/denyszorinets/picturesque)
by Denys Zorinets (GPL-3.0-or-later). It keeps Picturesque's review
capabilities and replaces its photo-management workflow; the product spec is
`SRD - Fork Picturesque.md`.

## Features

- **Review folder:** the app reviews one folder where the photos are, with
  no copying, and reopens it at startup. New photos appear as they arrive.
- **Series and best shots:** bursts grouped into series, each photo scored for
  sharpness, exposure and noise, the best frame marked and suggested as a keeper.
- **Culling:** pick, reject and rate from the keyboard, in the grid, the
  photo view or side by side in Compare; every decision can be undone.
  Rejects can be moved aside into `_Rejected`.
- **Filters:** by flag, rating, camera, lens, date and scores.
- **Statistics:** which cameras and lenses give you keepers, and the focal
  lengths you use.
- **Planned:** Print (write N uniquely named copies into a Print folder for
  the printer software, then move the original to Completed) and an external
  Reject folder. Not implemented yet.

## Development

Built with Rust, Tauri 2 and Svelte 5, for Windows.

```bash
make check       # format check, clippy, tests, build
make docs-serve  # documentation preview
```

See `docs/development/building.rst` for details and
`docs/architecture/` for the architecture and decision records.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
