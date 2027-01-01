# "Three bars and a dot": film source

`docs/media/mael-three-bars.mp4` (71 s, 1920x1080, 60 fps) has one cast: the logo. The three bars play the accounts, mail rows, code reels, RSVP buttons, calendar events, devices, widgets and server blades; the gold dot plays the ping, full stop, cursor, sun, light switch and status light. The interface is redrawn from the design tokens, never captured, and all mail is invented.

- `film.js`: the scenes, one function each, counted in beats (128 BPM, 152 beats). `CUTS` places each scene in the film; beats inside a scene are its own clock. `draw(beat)` is deterministic, so any frame can be rendered alone.
- `features.js`: the scenes added for version 1.1 (newsletter cleanup, one-time codes, free slots, the "attached" check, Android widgets) and their mockups.
- `ui.js`: mockups of the web, Windows and Android clients, drawn from `design/tokens.json`, the app's own icons and the logo paths.
- `lib.js`: easing, springs, kinetic type, extruded slabs and textured quads in 3D (canvas 2D plus WebGL2, no libraries).
- `synth.py` and `audio.py`: the instruments and the score, synthesised with numpy (no samples, no licences). Its hook is the logo: three stabs and a ping. `AT` shifts a section, as `CUTS` does for a scene; both must stay in step.
- `render.mjs`: renders with Playwright's Chromium and encodes with ffmpeg.

```sh
python3 audio.py score.wav
node render.mjs stills out 0.5 17 46 54.6 92.4                # single frames, by beat
node render.mjs video draft.mp4 0.5 30 2 score.wav             # quick draft, under a minute
CRF=17 node render.mjs video master.mp4 1 60 8 score.wav       # full quality, 8 exposures of motion blur
```
