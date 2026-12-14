# LionsLens

LionsLens is a Photo Review & Print Station.

A Windows 10/11 app for reviewing JPEGs as a camera drops them into a
folder and acting on each one right away. It runs offline: no account, no
uploads.

LionsLens is based on [Picturesque](https://github.com/denyszorinets/picturesque)
by Denys Zorinets (GPL-3.0-or-later). It keeps Picturesque's review
capabilities and replaces its photo-management workflow; the product spec is
`SRD - Fork Picturesque.md`.

## Features

- **Review folder:** the app reviews one folder where the photos are, with
  no copying, and reopens it at startup. New photos appear as they arrive.
- **Series and best shots:** bursts grouped into series, each photo scored for
  sharpness, exposure and noise, and the best frame marked.
- **Review:** the grid, the photo view and side-by-side Compare, all from
  the keyboard. Every photo stays in Review until it is printed or rejected;
  there are no picks, flags or star ratings.
- **Filters:** by camera, lens, date and scores.
- **Statistics:** which cameras and lenses took the photos in Review, and
  the focal lengths you use.
- **Reject and Undo:** X moves a photo with its RAW and sidecars straight to
  the Reject folder, on any drive, without ever replacing a file; U brings it
  back.
- **Planned:** Print (write N uniquely named copies into a Print folder for
  the printer software, then move the original to Completed). Not
  implemented yet.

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
