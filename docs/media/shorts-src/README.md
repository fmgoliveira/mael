# Shorts: vertical films of about 20 s

Five YouTube Shorts (1080x1920, 60 fps) with the cast of ["Three bars and a dot"](../three-bars-src/README.md). Each has its own scene file and score; they share the closing card in `kit.js` (`END` holds its words). The interface is redrawn from the design tokens, never captured, and all mail is invented.

- `tennis.js`: finding a time by mail is a rally; the free slots from the calendar end it.
- `find.js`: a game, find Lena's mail in five seconds; she really is there. The unified inbox answers it.
- `tower.js`: one camera climb up a tower of unread newsletters, and one tap that takes it down.
- `race.js`: a split screen, looking for a sign-in code against copying it from the mail.
- `attached.js`: "as attached" without the file, then the tape rewinds to the check before sending.
- `score.py`: one function per Short, on the instruments of `../three-bars-src/synth.py`.

Words stay clear of the areas that the Shorts interface covers (see `kit.js`). The last frame runs into the first, so the loop has no seam.

```sh
cd ../three-bars-src && export FILM='../shorts-src/index.html?tennis'
python3 ../shorts-src/score.py tennis /tmp/tennis.wav
node render.mjs stills out 0.3 0.5 16.5 27 37                   # single frames, by beat
node render.mjs video draft.mp4 0.4 30 1 /tmp/tennis.wav        # quick draft, seconds
CRF=17 node render.mjs video short.mp4 1 60 8 /tmp/tennis.wav   # full quality, about 90 s
```
