# Mael film source

`docs/media/mael-film.mp4` (2:00, 1280x720, 30 fps) is built from recreated UI mockups, not screenshots. All mail in it is invented demo data.

- `index.html`: every scene, driven by a deterministic `seek(t)` so any frame can be rendered.
- `render.mjs`: renders frames with Playwright and encodes with ffmpeg (`node render.mjs video out.mp4 bed.wav`; `node render.mjs stills dir 12 30` for single frames).
- `audio.py`: synthesises the ambient music bed with numpy (no samples, no licences): `python3 audio.py bed.wav`.
- `fonts/InstrumentSerif-Italic.ttf`: italic accent words (SIL Open Font License, from Google Fonts). Bricolage Grotesque and the logo come from `design/brand`.

Stats on the stats scene come from `docs/performance.md` (web JS 88.7 KB gzipped, server idle 22.7 MB, sync propagation p50 6 ms). Update them if the measurements change.
