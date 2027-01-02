"""Scores of the Shorts, on the instruments of ../three-bars-src/synth.py (no samples, no licences).

Each score is a function that counts beats like its scene file does, so keep the two in step.
Usage: python3 score.py <short> out.wav
"""
import sys, wave
from pathlib import Path
import numpy as np
sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).parent.parent / 'three-bars-src'))
from synth import *

ROOT = {'F': 29, 'Db': 25, 'Eb': 27, 'Ab': 32, 'C': 24}
CH = {'F': (53, 60, 68), 'Db': (53, 61, 68), 'Eb': (55, 63, 70), 'Ab': (56, 60, 63), 'C': (55, 60, 64)}
HOOK = {'F': (72, 68, 75, 89), 'Db': (72, 68, 77, 89), 'Eb': (70, 67, 75, 91), 'Ab': (72, 68, 75, 92), 'C': (70, 67, 76, 91)}
BL = [(0, 0, .22), (.75, 0, .2), (1.25, 12, .12), (1.5, 0, .22), (2.25, 0, .2), (2.5, 12, .12), (3.0, 7, .2), (3.5, 10, .2)]
K, C, H, HO = kick(), clap(), hat(), hat(0.16, 22)


def blip(m, d=.16, duty=.25):
    """Square-wave blip of an old tennis game."""
    t = tt(d); x = sum(np.sin(np.pi * n * duty) / n * np.cos(2 * np.pi * n * hz(m) * t) for n in range(1, min(24, int(15000 / hz(m)))))
    return x * np.exp(-t * 16) * np.minimum(1, t / .001)


class Score:
    def __init__(s, bpm, beats):
        s.beat = 60 / bpm; s.n = int(round(SR * s.beat * beats)); s.kicks = []
        s.drums, s.low, s.music, s.air, s.fx = (np.zeros((2, s.n)) for _ in range(5))

    def add(s, bus, x, b, g=1.0, pan=0.0):
        o = int(b * s.beat * SR)
        if o >= s.n or o < 0: return
        x = np.atleast_2d(x); n = min(x.shape[1], s.n - o)
        bus[0, o:o + n] += x[0, :n] * g * np.cos((pan + 1) * np.pi / 4) * 1.414
        bus[1, o:o + n] += x[-1, :n] * g * np.sin((pan + 1) * np.pi / 4) * 1.414

    def k(s, b, g=1.0): s.add(s.drums, K, b, g * .95); s.kicks.append((b, g))

    def stabs(s, b, c, g=1.0, chords=True):
        n = HOOK[c]
        for i, o in enumerate((0, .75, 1.5)): s.add(s.music, stab([n[i], n[i] - 12] + (list(CH[c]) if chords else [])), b + o, .17 * g)
        s.add(s.air, ping(n[3]), b + 2.5, .20 * g, .15)

    def groove(s, b0, prog, hats=1, arp=False, g=1.0, hook=True):
        for i, c in enumerate(prog):
            b = b0 + 4 * i
            for q in range(4):
                s.k(b + q); s.add(s.drums, HO, b + q + .5, .17, .2)
                if q % 2: s.add(s.drums, C, b + q, .40)
            if hats > 1:
                for x in range(16): s.add(s.drums, H, b + x / 4, (.13 if x % 4 else .05) * (1 if x % 2 else .7), .35 if x % 2 else -.35)
            for o, iv, d in BL: s.add(s.low, bass(ROOT[c] + 12 + iv, d * 1.05), b + o, .40 * g)
            if hook: s.stabs(b, c, g)
            if arp:
                seq = [HOOK[c][0], HOOK[c][2], HOOK[c][0] + 12, HOOK[c][1] + 12]
                for x in range(16): s.add(s.air, pluck(seq[x % 4]), b + x / 4, .075, -.6 if x % 2 else .6)

    def sweep(s, b, beats, g=.3, up=True):
        u = np.linspace(0, 1, len(tt(beats * s.beat))); s.add(s.fx, noise_sweep(beats * s.beat, up) * (u if up else 1 - u) ** 2, b, g)

    def roll(s, a, z, step, g0, g1):
        for b in np.arange(a, z - 1e-6, step): s.add(s.drums, C, b, g0 + (g1 - g0) * (b - a) / (z - a))

    def write(s, path, silent=(), loop=False, tape=None):
        """Mix: side-chain from the kicks, hall, echo, soft clip. `silent` lists (from, to) where only fx and the hall sound."""
        N, t = s.n, np.arange(s.n) / SR; duck = np.ones(N)
        for b, g in s.kicks:
            o = int(b * s.beat * SR); n = min(int(.36 * SR), N - o); duck[o:o + n] = np.minimum(duck[o:o + n], 1 - .78 * g * np.exp(-np.arange(n) / SR * 11))
        L = int(1.9 * SR); ir = band(rng.standard_normal((2, L)) * np.exp(-np.arange(L) / SR * 3.4), 260, 7500); ir /= np.sqrt((ir ** 2).sum(1, keepdims=True))
        send = s.music * .30 + s.air * .60 + s.fx * .10 + band(s.drums, 1200) * .10; wet = np.stack([conv(send[c], ir[c]) for c in range(2)])
        if loop: wet[:, :wet.shape[1] - N] += wet[:, N:]  # the hall of the last beat rings into the first
        wet = wet[:, :N]; e = int(.75 * s.beat * SR); src = band(s.air * .5 + s.music * .16, 500, 6000); echo = np.zeros_like(src)
        for i in range(1, 4): echo[:, i * e:] += (src[::-1] if i % 2 else src)[:, :-i * e] * .5 ** i
        full = (s.music * 2.3 + s.air * 1.35 + wet * 1.35 + echo * 1.5) * duck + band(s.low, 45, None, 2) * .62 * (duck * .9 + .1) + band(s.low, 350, 4500, 2) * .75 * duck + s.drums * .80 + band(s.drums, 1500) * .75
        g = np.ones(N); f = int(.012 * SR)
        for a, z in silent: i, j = int(a * s.beat * SR), int(z * s.beat * SR); g[i:j] = 0; g[i - f:i] = np.linspace(1, 0, f)
        full = full * g + wet * .4 * (1 - g) + s.fx * np.where(g < 1, 1, .4 + .6 * duck)
        if tape:  # beats (a, z) play (u, v) backwards, fastest in the middle, as a tape does when it rewinds
            i, j = (int(x * s.beat * SR) for x in tape[:2]); q = np.linspace(0, 1, j - i); q = np.where(q < .5, 4 * q ** 3, 1 - (2 - 2 * q) ** 3 / 2); p = (tape[3] + (tape[2] - tape[3]) * q) * s.beat * SR
            full[:, i:j] = np.stack([np.interp(p, np.arange(N), c) for c in full]) * .8 + s.fx[:, i:j]
        full = band(full, 28); full *= .92 / np.quantile(np.abs(full), .999); full = np.tanh(full * 1.25) / np.tanh(1.25) * .64
        edge = np.minimum(1, np.minimum(t, N / SR - t) / .004); pcm = (np.clip(full * edge, -1, 1).T * 32767).astype('<i2')
        with wave.open(path, 'wb') as w: w.setnchannels(2); w.setsampwidth(2); w.setframerate(SR); w.writeframes(pcm.tobytes())


def tennis(path):
    s = Score(140, 48); a = s.add
    # 0-16 the rally: every hit is a kick and a blip (you low, Sam high); the gaps halve, the filter opens
    hits = [0, 2, 4, 6, 7, 8, 9, 10, 11, 12, 12.5, 13, 13.5, 14, 14.5, 15, 15.25, 15.5, 15.75]
    mel = [77, 84, 77, 84, 80, 87, 80, 87, 82, 89, 77, 84, 79, 86, 80, 87, 82, 89, 91]
    a(s.fx, impact(1.6), 0, .34)
    for i, b in enumerate(hits):
        pan = -.25 if i % 2 == 0 else .25; s.k(b, 1.0 if b < 12 or b % 1 == 0 else .7); a(s.air, blip(mel[i]), b, .34, pan); a(s.air, blip(mel[i] + 12, .09), b + .06, .12, -pan); a(s.fx, clack(), b, .7, pan)
        a(s.music, stab([mel[i] - 24, *CH['F' if i % 4 < 2 else 'Db']], .35, 2.2 - .07 * i), b, .15 + .004 * i, pan)
    for b in range(16):
        r = [41, 41, 37, 37, 39, 39, 36, 36][b // 2]
        for q in range(4):
            if (b + q / 4) not in hits: a(s.low, bass(r + (12 if q == 2 and b > 5 else 0), .1), b + q / 4, .20 + .016 * b)
        a(s.drums, HO, b + .5, .10 + .006 * b)
        if b % 2 and b > 1: a(s.drums, C, b, .30)
        if b > 5:
            for q in range(4): a(s.drums, H, b + q / 4, .05 + .006 * b, .3 if q % 2 else -.3)
    s.roll(14, 16, .25, .08, .3); a(s.fx, riser(6, s.beat), 10, .34)
    # 16-20 silence: a boom, a bouncing ball, a sigh
    a(s.fx, impact(2.6), 16, .62)
    for b, g, m in ((17, .42, 72), (17.62, .28, 73), (18.06, .18, 74), (18.36, .12, 75), (18.56, .06, 76)): a(s.fx, blip(m, .2), b, g); a(s.fx, clack(), b, g)
    t = tt(1.1); a(s.fx, np.sin(2 * np.pi * np.cumsum(420 * 2 ** (-t * .9)) / SR) * np.sin(np.pi * t / 1.1) ** .6, 17.5, .05)
    s.sweep(19, 1, .55); a(s.fx, blip(84, .12), 19.3, .2)
    # 20-28 the day, then the gaps
    a(s.fx, impact(), 20, .6); s.groove(20, ['F', 'Db'], 2, True)
    for o in (0, .75, 1.5): a(s.fx, clack(), 20 + o, .7)
    for i, b in enumerate((22.5, 23, 23.5)): a(s.air, ping((80, 84, 87)[i], 1.2), b, .22, (-.5, 0, .5)[i]); a(s.fx, clack(), b, .4)
    for i, b in enumerate((24.75, 25.5, 26.5)): s.sweep(b - .6, .6, .22); a(s.fx, clack(), b, .9); a(s.air, ping((84, 87, 92)[i], .9), b, .20, .2)
    # 28-34 send, toss, smash
    a(s.fx, clack(), 28, 1.1); a(s.fx, impact(1.4), 28, .36); a(s.air, ping(89, 1.4), 28, .3); s.k(28)
    t = tt(1.0 * s.beat); u = t / t[-1]; a(s.fx, np.sin(2 * np.pi * np.cumsum(500 * 2 ** (np.sin(np.pi * u) * 1.3)) / SR) * np.sin(np.pi * u), 28.95, .09); s.sweep(29, 1, .5)
    a(s.fx, impact(3), 30, .75); a(s.fx, clack(), 30, 1.3); a(s.air, blip(65, .3), 30, .4); s.sweep(30, .8, .5, False); s.groove(30, ['F'], 2, True, hook=False)
    for i in range(3): a(s.air, blip(84 + 5 * i, .2), 31 + i / 6, .26, .3)
    # 34-38 game, set, meeting
    a(s.fx, impact(2), 34, .5); s.groove(34, ['Eb'], 2, True, 1.15)
    for i, o in enumerate((0, .75, 1.5)): a(s.fx, clack(), 34 + o, 1.0); a(s.fx, impact(1.2), 34 + o, .3)
    s.roll(37, 38, .25, .1, .28)
    # 38-48 closing card, and a pick-up into the first serve
    a(s.fx, impact(3), 38, .62); s.groove(38, ['F', 'Db', 'Eb'], 1, True)
    for i in range(3): a(s.fx, clack(), 38 + (0, .75, 1.5)[i], .6)
    a(s.air, ping(89, 2.4), 40.5, .3); s.sweep(46.9, 1.1, .5); s.roll(47, 48, .25, .1, .28)
    s.write(path, silent=[(16, 20), (28.9, 30)], loop=True)


def ending(s, b, prog=('F', 'Db', 'Eb')):
    """Ten beats under the closing card: groove, the bars landing, the ping, and a breath back into the first frame."""
    s.add(s.fx, impact(3), b, .62); s.groove(b, prog[:2], 1, True); s.add(s.air, ping(89, 2.4), b + 2.5, .3)
    for o in (0, .75, 1.5): s.add(s.fx, clack(), b + o, .6)
    for q in (8, 9): s.k(b + q); s.add(s.drums, HO, b + q + .5, .17); s.add(s.low, bass(ROOT[prog[2]] + 12, .3), b + q, .4); s.add(s.low, bass(ROOT[prog[2]] + 24, .12), b + q + .5, .25)
    s.sweep(b + 8.9, 1.1, .5); s.roll(b + 9, b + 10, .25, .1, .28)


def find(path):
    s = Score(120, 38); a = s.add
    # 0-13 a quiz clock: ticks, plucks that climb a step every second, a pulse that tightens
    a(s.fx, impact(1.6), 0, .34)
    for b in range(13):
        s.k(b, .9 if b >= 3 else .7); a(s.fx, clack(), b, .55 if b % 2 else .85, -.2 if b % 2 else .2); a(s.low, bass(41 + (b >= 7) + (b >= 9) + (b >= 11), .16), b, .36); a(s.low, bass(41 + (b >= 7) + (b >= 9) + (b >= 11), .1), b + .5, .28)
        for q in range(4):
            a(s.air, pluck([65, 68, 72, 75, 77, 75, 72, 68][(b * 4 + q) % 8] + max(0, (b - 3) // 2)), b + q / 4, .10 + .007 * b, .5 if q % 2 else -.5)
            if b >= 5: a(s.drums, H, b + q / 4, .03 + .008 * b, .3 if q % 2 else -.3)
        if b >= 3 and b % 2: a(s.air, blip(77 + (b - 3) // 2, .1), b, .28)
        if b % 2 and b > 3: a(s.drums, C, b + 0, .26)
    s.roll(11, 13, .25, .06, .26); a(s.fx, riser(5, s.beat), 8, .30)
    # 13-18 the buzzer, the tape back to Lena, the answer
    for m in (41, 42, 47): a(s.fx, blip(m, .8, .5) * 1.0, 13, .30)
    t = tt(.7); a(s.fx, np.sign(np.sin(2 * np.pi * 116 * t)) * .22 * np.minimum(1, (.7 - t) / .05), 13, .5); a(s.fx, impact(2), 13, .5)
    for i in range(14): a(s.fx, blip(70 + i, .05), 15 + i * .05, .14, rng.uniform(-.5, .5))
    a(s.fx, ping(84, 1.2), 15.7, .26); a(s.fx, ping(89, 1.8), 15.95, .30); a(s.fx, clack(), 15.7, .8); s.sweep(17, 1, .55)
    # 18-28 one inbox
    a(s.fx, impact(), 18, .62); s.groove(18, ['F', 'Db'], 2, True)
    for i in range(9): a(s.fx, clack(), 18.3 + i * .16, .38, (-.6, 0, .6)[i % 3])
    s.sweep(20.6, .5, .3); a(s.fx, impact(1.4), 21, .3)
    for i in range(3): a(s.air, ping((80, 84, 87)[i], 1), 21.5 + i * .12, .2); a(s.fx, clack(), 21.5 + i * .12, .5)
    a(s.air, ping(92, 2), 24, .34); a(s.fx, clack(), 24, 1)
    for b in (26, 27): s.k(b); a(s.drums, HO, b + .5, .17); a(s.low, bass(39, .3), b, .4); a(s.low, bass(51, .12), b + .5, .25)
    a(s.drums, C, 27, .4); s.sweep(27, 1, .4); ending(s, 28); s.write(path, silent=[(13, 18)], loop=True)


def tower(path):
    s = Score(132, 42); a = s.add
    # 0-16 the climb: the same four bars, each a step higher, papers landing in sixteenths
    a(s.fx, impact(1.6), 0, .36); s.groove(0, ['F', 'Ab', 'Db', 'Eb'], 2, False, hook=False)
    scale = [65, 68, 70, 72, 75, 77, 80, 82, 84, 87, 89, 92, 94, 96]; paper = lambda: band(rng.standard_normal((2, len(tt(.07)))), 1800, 8000) * np.exp(-tt(.07) * 70)
    for i in range(64): b = i / 4; a(s.air, pluck(scale[min(13, i // 8 + [0, 2, 4, 5, 4, 2, 3, 1][i % 8])]), b, .11, -.5 if i % 2 else .5); a(s.fx, paper(), b, .16 + .003 * i, .4)
    for i, b in enumerate((.9, 4.6, 7.4, 10.2, 12.6)): a(s.air, ping((77, 80, 84, 87, 92)[i], 1.4), b, .2, -.4)
    a(s.fx, riser(8, s.beat), 8, .36); s.roll(14, 16, .25, .08, .3)
    # 16-20 the top: thin air, and the punchline
    a(s.fx, impact(3), 16, .5); t = tt(4 * s.beat); a(s.fx, pad((65, 72, 77, 80), 4 * s.beat), 16, .07); a(s.fx, band(rng.standard_normal((2, len(t))), 500, 1400) * np.sin(np.pi * t / t[-1]), 16, .05)
    a(s.fx, blip(77, .2), 16.7, .2); a(s.fx, blip(72, .2), 17.1, .2); a(s.fx, blip(60, .4), 17.5, .36); a(s.fx, clack(), 17.5, .8)
    # 20-22 three ticks and the button
    for i, b in enumerate((20, 20.5, 21)): a(s.fx, ping((80, 84, 87)[i], .8), b, .26); a(s.fx, clack(), b, .8)
    s.sweep(21, 1, .5)
    # 22-28 everything comes down: the scale runs backwards
    a(s.fx, clack(), 22, 1.2); a(s.fx, impact(3), 22, .8); s.groove(22, ['F'], 2, True); s.sweep(22, 5, .4, False)
    for b in (26, 27): s.k(b); a(s.drums, HO, b + .5, .17); a(s.low, bass(37, .3), b, .4); a(s.low, bass(49, .12), b + .5, .25)
    for i in range(22): a(s.air, pluck(scale[max(0, 13 - i * 13 // 21)]), 22 + i / 4, .14, .5 if i % 2 else -.5)
    for i in range(50): a(s.fx, paper(), 22 + 5.4 * rng.uniform() ** 1.4, .22, rng.uniform(-.8, .8))
    # 27.5-32 the street at dusk
    a(s.fx, impact(1.6), 27.5, .36); a(s.fx, pad((61, 65, 68, 72), 3.6 * s.beat), 28, .10); a(s.fx, ping(84, 2.4), 29, .28); a(s.fx, ping(77, 2.4), 30, .12); s.sweep(31, 1, .5)
    ending(s, 32, ('Db', 'Eb', 'F')); s.write(path, silent=[(16, 22), (28, 32)], loop=True)


def race(path):
    s = Score(136, 38); a = s.add; steps = [3, 4.5, 6, 7.5, 8.5, 9.5, 10.5, 12, 13.25, 15, 16.25, 17.5]
    # 0-3 on your marks
    a(s.fx, impact(1.4), 0, .36)
    for b in range(3): a(s.air, blip(65, .25), b, .4); s.k(b, .8); a(s.drums, C, b + .5, .12)
    a(s.air, blip(77, .5), 3, .44); a(s.fx, impact(2), 3, .5)
    # 3-19.5 the old way stumbles over the beat, Mael answers in tune
    s.groove(3, ['F', 'F', 'Db', 'C'], 2, False, .95, hook=False)
    for i, b in enumerate(steps): a(s.fx, clack(), b, .9, -.3); a(s.music, stab([48 + [0, 1, 0, 3, 4, 5, 1, 7, 3, 1, 0, 0][i] + o for o in (0, 6, 12)], .4, 2), b, .22, -.3)
    a(s.air, ping(84), 5, .3, .4); a(s.fx, clack(), 5, .8); a(s.air, ping(87), 6, .3, .4)
    for i in range(6): a(s.air, blip(77 + 2 * i, .08), 6 + i * .058, .2, .4)
    for i, m in enumerate((84, 89, 92)): a(s.air, ping(m, 1.2), 7 + i / 6, .26, .4)
    for b0 in (9, 13, 17):
        for i, m in enumerate((77, 80, 84, 80, 87, 84)): a(s.air, pluck(m, .4), b0 + i / 2, .14, .5)
    for i in range(6): a(s.fx, clack(), 17.6 + i * .2, .5, -.3)
    # 19.5-21.5 wrong
    t = tt(.6); a(s.fx, np.sign(np.sin(2 * np.pi * 104 * t)) * .2 * np.minimum(1, (.6 - t) / .05), 19.5, .6); a(s.fx, impact(2), 19.5, .6); s.sweep(20.5, 1, .55)
    # 21.5-28 the code on the mail
    a(s.fx, impact(3), 21.5, .6); s.groove(21.5, ['F'], 2, True)
    for b in (25.5, 26.5): s.k(b); a(s.drums, HO, b + .5, .17); a(s.drums, C, b + 1, .3); a(s.low, bass(37 if b < 26 else 39, .3), b, .4); a(s.low, bass(49, .12), b + .5, .25)
    a(s.fx, clack(), 25, 1.2); a(s.fx, impact(1.6), 25, .45); a(s.air, ping(89, 1.6), 25, .34); a(s.air, ping(92, 1.6), 26, .26); s.sweep(27.2, .8, .4)
    ending(s, 28); s.write(path, silent=[(19.5, 21.5)], loop=True)


def attached(path):
    s = Score(124, 36.5); a = s.add
    # 0-6 a cheerful morning
    a(s.fx, impact(1.4), 0, .3); s.groove(0, ['Ab'], 1, True)
    for i in range(10): a(s.fx, clack(), .3 + i * .16, .30, rng.uniform(-.3, .3))
    a(s.fx, clack(), 4, 1.1); a(s.air, ping(87, 1.4), 4, .3); s.sweep(4, 1, .45, False); s.k(4); s.k(5); a(s.music, stab([56, 63, 68, 72], .8), 4.7, .28); a(s.low, bass(44, .5), 4, .45)
    # 6-12 the thread turns sour: one low string, a heart, and every reply a semitone worse
    t = tt(6.2 * s.beat); a(s.fx, (np.sin(2 * np.pi * hz(29) * t) + .5 * np.sin(2 * np.pi * hz(30) * t)) * np.minimum(1, t / 2), 5.8, .20)
    for b in range(6, 12): s.k(b, .8); s.k(b + .25, .45)
    for i, b in enumerate((6, 7.5, 9, 10, 11)): a(s.air, blip((80, 77, 79, 76, 73)[i], .22), b, .34, -.3 if i % 2 == 0 else .3); a(s.music, stab([53 - i, 59 - i, 65 - i, 66 - i], .9, 1.4), b, .18 + .03 * i); a(s.fx, impact(1.2), b, .22 + .05 * i)
    a(s.fx, riser(4, s.beat), 8, .34)
    # 12-14.5 rewind (the tape itself is in the mix)
    for i in range(20): a(s.fx, blip(66 + (i * 7) % 24, .05), 12 + i * .12, .08, rng.uniform(-.7, .7))
    s.sweep(12, 2.5, .22)
    # 14.5-20.75 wait
    a(s.fx, impact(3), 14.5, .8); a(s.fx, clack(), 15.6, 1.0); a(s.fx, impact(1.4), 15.6, .4)
    for i in range(7): a(s.fx, clack() * .5, 16 + i / 2, .4 if i % 2 == 0 else .2, .4 if i % 2 else -.4)
    a(s.fx, ping(77, 1.2), 15.6, .22); a(s.fx, ping(76, 1.4), 16.1, .22); a(s.fx, clack(), 19, 1.1); a(s.fx, ping(84, 1), 19, .28); s.sweep(19.4, 1.35, .55)
    # 20.75-26.5 fixed, and gone
    a(s.fx, clack(), 20.75, 1.3); a(s.air, ping(89, 1.4), 20.75, .32); a(s.fx, impact(2), 20.75, .5)
    for b in (21,): s.k(b); a(s.low, bass(36, .3), b, .5); a(s.low, bass(40, .3), b + .5, .5)
    s.roll(21, 22, .25, .1, .3); a(s.fx, impact(3), 22, .7); a(s.fx, clack(), 22, 1); s.groove(22, ['F'], 2, True)
    a(s.air, ping(92, 1.6), 23.8, .28); a(s.air, blip(84, .15), 24.2, .24); a(s.air, blip(89, .2), 24.4, .24)
    s.k(26); a(s.low, bass(39, .3), 26, .4); s.sweep(25.5, 1, .4); ending(s, 26.5)
    s.write(path, silent=[(14.5, 20.75)], loop=True, tape=(12, 14.5, 3.9, 12))


if __name__ == '__main__': globals()[sys.argv[1]](sys.argv[2])
