"""Synthesises the score of the "three bars" film: 128 BPM, F minor, no samples and no licences.

The hook is the logo played as music: three stabs (the bars) and one high ping (the gold dot), on
beats 0, 0.75, 1.5 and 2.5 of every bar. film.js animates to the same grid, so keep both in step.
Usage: python3 audio.py out.wav
"""
import sys, wave
import numpy as np

SR, BPM, BEATS = 48000, 128, 152
BEAT = 60 / BPM
N = int(SR * BEAT * BEATS)
rng = np.random.default_rng(3)
AT = 0  # film beat minus scene beat: sections keep their own numbering, as in film.js


def hz(m): return 440.0 * 2 ** ((m - 69) / 12)
def tt(d): return np.arange(int(d * SR)) / SR


def band(x, lo=None, hi=None, order=4):
    """Smooth FFT band filter along the last axis."""
    n = x.shape[-1]; m = 1 << (n - 1).bit_length()
    f = np.fft.rfftfreq(m, 1 / SR); g = np.ones_like(f)
    if lo: g /= 1 + (lo / np.maximum(f, 1e-3)) ** order
    if hi: g /= 1 + (f / hi) ** order
    return np.fft.irfft(np.fft.rfft(x, m, axis=-1) * g, m, axis=-1)[..., :n]


def conv(a, b):
    n = len(a) + len(b) - 1; m = 1 << (n - 1).bit_length()
    return np.fft.irfft(np.fft.rfft(a, m) * np.fft.rfft(b, m), m)[:n]


class Bus:
    def __init__(self): self.d = np.zeros((2, N))

    def add(self, x, beat, gain=1.0, pan=0.0):
        o = int((beat + AT) * BEAT * SR)
        if o >= N: return
        x = np.atleast_2d(x); n = min(x.shape[1], N - o)
        l, r = np.cos((pan + 1) * np.pi / 4) * 1.414, np.sin((pan + 1) * np.pi / 4) * 1.414
        self.d[0, o:o + n] += x[0, :n] * gain * l
        self.d[1, o:o + n] += x[-1, :n] * gain * r


# ---------------------------------------------------------------- instruments
def kick(d=0.42, top=190, low=47):
    t = tt(d)
    ph = 2 * np.pi * (low * t + (top - low) / 34 * (1 - np.exp(-34 * t)))
    x = np.sin(ph) * np.exp(-t * 7.5) + 0.35 * np.exp(-t * 420) * rng.standard_normal(len(t))
    return np.tanh(2.6 * x) * np.minimum(1, (d - t) / 0.03)


def clap(d=0.3):
    t = tt(d); x = rng.standard_normal((2, len(t)))
    e = sum(np.where(t >= o, np.exp(-(t - o) * 160), 0) for o in (0, 0.011, 0.022)) + np.where(t > 0.03, 0.8 * np.exp(-(t - 0.03) * 17), 0)
    return np.tanh(1.8 * band(x, 900, 9000) * e) + 0.5 * np.sin(2 * np.pi * 190 * t) * np.exp(-t * 28)


def hat(d=0.06, decay=75):
    t = tt(d); return band(rng.standard_normal((2, len(t))), 7500) * np.exp(-t * decay)


def saw(m, d, bright=3.0, floor=0.0, det=(-0.07, 0.07), kmax=48):
    """Additive saw whose upper harmonics die first, like a closing filter."""
    t = tt(d); out = np.zeros((2, len(t)))
    for i, c in enumerate(det):
        f = hz(m + c); ph = 2 * np.pi * f * t + rng.uniform(0, 6.28)
        for k in range(1, min(kmax, int(15000 / f)) + 1):
            a = (np.exp(-t * k * bright) * (1 - floor) + floor) / k
            out[i % 2] += a * np.sin(k * ph)
            out[(i + 1) % 2] += 0.45 * a * np.sin(k * ph)
    return out / len(det)


def bass(m, d):
    t = tt(d); e = np.minimum(1, t / 0.004) * np.minimum(1, (d - t) / 0.02)
    x = saw(m, d, bright=0.34, floor=0.05) * 1.5 + 0.9 * np.sin(2 * np.pi * hz(m) * t)
    return np.tanh(2.4 * x) * e * 0.8


def stab(notes, d=0.5, bright=1.1):
    t = tt(d); x = sum(saw(m, d, bright, 0.0, (-0.11, 0.0, 0.11), 26) for m in notes)
    return np.tanh(1.3 * x) * np.exp(-t * 5.2) * np.minimum(1, t / 0.002)


def ping(m, d=1.6, idx=2.2):
    t = tt(d); f = hz(m)
    return (np.sin(2 * np.pi * f * t + idx * np.exp(-t * 9) * np.sin(2 * np.pi * f * 3.01 * t)) + 0.3 * np.sin(4 * np.pi * f * t) * np.exp(-t * 4)) * np.exp(-t * 4.2) * np.minimum(1, t / 0.001)


def pluck(m, d=0.22):
    t = tt(d); return saw(m, d, 2.2, 0, (0.0, 0.06), 20) * np.exp(-t * 13)


def pad(notes, d):
    t = tt(d); x = sum(saw(m, d, 0.0, 1.0, (-0.09, 0.08), 9) for m in notes)
    return band(x, 160, 1500, 2) * np.minimum(1, t / 0.5) * np.minimum(1, (d - t) / 0.4)


def noise_sweep(d, up=True):
    t = tt(d); x = rng.standard_normal((2, len(t))); q = t / d if up else 1 - t / d
    cs = [300, 700, 1500, 3000, 6000, 11000]; out = np.zeros_like(x)
    for i, c in enumerate(cs):
        out += band(x, c * 0.7, c * 1.4) * np.maximum(0, 1 - np.abs(q * (len(cs) - 1) - i))
    return out


def riser(beats):
    d = beats * BEAT; t = tt(d); u = t / d
    f = 160 * 2 ** (u * 3)
    tone = np.sign(np.sin(2 * np.pi * np.cumsum(f) / SR)) * 0.10
    return (noise_sweep(d) * 0.55 + band(tone, 200, 5000)) * u ** 2


def impact(d=3.2):
    t = tt(d); sub = np.sin(2 * np.pi * (32 * t + 80 / 9 * (1 - np.exp(-9 * t)))) * np.exp(-t * 1.9)
    crash = band(rng.standard_normal((2, len(t))), 2500, 14000) * np.exp(-t * 2.6)
    boom = band(rng.standard_normal((2, len(t))), 60, 900) * np.exp(-t * 7)
    return np.tanh(1.6 * sub) * 0.9 + crash * 0.28 + boom * 0.7


def clack():
    t = tt(0.12); x = band(rng.standard_normal((2, len(t))), 1400, 7000)
    return x * (np.exp(-t * 190) + 0.55 * np.where(t > .045, np.exp(-(t - .045) * 240), 0)) + 0.5 * np.sin(2 * np.pi * 240 * t) * np.exp(-t * 70)


# ---------------------------------------------------------------- score
drums, low, music, air, fx = Bus(), Bus(), Bus(), Bus(), Bus()
kicks = []
K, C, H, HO = kick(), clap(), hat(), hat(0.16, 22)

ROOT = {'F': 29, 'Db': 25, 'Eb': 27, 'Ab': 32, 'C': 24}
CH = {'F': (53, 60, 68), 'Db': (53, 61, 68), 'Eb': (55, 63, 70), 'Ab': (56, 60, 63), 'C': (55, 60, 64)}
HOOK = {'F': (72, 68, 75, 89), 'Db': (72, 68, 77, 89), 'Eb': (70, 67, 75, 91), 'Ab': (72, 68, 75, 92), 'C': (70, 67, 76, 91)}


def k(b, g=1.0, cond=True):
    if cond: drums.add(K, b, g * 0.95); kicks.append((b + AT, g))


def hook(b, c, g=1.0, chords=True, pans=(0, 0, 0, 0)):
    n = HOOK[c]
    for i, o in enumerate((0, 0.75, 1.5)):
        notes = [n[i], n[i] - 12] + (list(CH[c]) if chords else [])
        music.add(stab(notes), b + o, 0.17 * g, pans[i])
    air.add(ping(n[3]), b + 2.5, 0.20 * g, pans[3] or 0.15)


BL = [(0, 0, .22), (.75, 0, .2), (1.25, 12, .12), (1.5, 0, .22), (2.25, 0, .2), (2.5, 12, .12), (3.0, 7, .2), (3.5, 10, .2)]


def bassline(b, c, g=1.0, pat=BL):
    for o, iv, d in pat:
        low.add(bass(ROOT[c] + 12 + iv, d * 1.05), b + o, 0.40 * g)


def groove(b0, bars, prog, hats=1, arp=False, chords=True, g=1.0, **kw):
    for i in range(bars):
        b, c = b0 + 4 * i, prog[i % len(prog)]
        for q in range(4):
            k(b + q)
            fx_h = HO if hats else H
            drums.add(fx_h, b + q + .5, .17, .2)
            if q % 2: drums.add(C, b + q, .40)
        if hats > 1:
            for s in range(16): drums.add(H, b + s / 4, (.13 if s % 4 else .05) * (1 if s % 2 else .7), .35 if s % 2 else -.35)
        bassline(b, c, g); hook(b, c, g, chords, **kw)
        if arp:
            seq = [HOOK[c][0], HOOK[c][2], HOOK[c][0] + 12, HOOK[c][1] + 12]
            for s in range(16): air.add(pluck(seq[s % 4]), b + s / 4, .075, -.6 if s % 2 else .6)


# 0-16  noise: the ping multiplies until it is unbearable, then stops dead
for b, g in ((0, .34), (1, .16), (2, .30), (3, .16)): air.add(ping(89), b, g)
for b in range(0, 14): fx.add(np.sin(2 * np.pi * 43.65 * tt(.35)) * np.exp(-tt(.35) * 9), b, .38)
for i, (b, n) in enumerate(((4, 48), (6, 44), (8, 51))):
    k(b, 1.0); fx.add(impact(1.6), b, .38); music.add(stab([n, n + 12, n + 24], .8), b, .34, (-.5, 0, .5)[i])
rate = 4.0
b = 4.5
while b < 14:
    air.add(ping(int(rng.choice([77, 80, 84, 87, 89, 92, 96])), .5), b, .05 + .09 * (b - 4) / 10, rng.uniform(-.9, .9))
    b += max(.125, .75 * (1 - (b - 4) / 9.5))
for s in range(16): drums.add(hat(.05, 90), 10 + s / 4, .05 + .007 * s)
for s in range(8): drums.add(C, 10 + s / 2, .07 + .02 * s)
for s in range(12): drums.add(C, 12 + s / 6, .10 + .016 * s) if s % 2 == 0 or s > 5 else None
fx.add(riser(6), 8, .30)
fall = tt(1.6 * BEAT); u = fall / fall[-1]
fx.add(np.sin(2 * np.pi * np.cumsum(1500 * 2 ** (-u * 2.2)) / SR) * np.sin(np.pi * u) ** .5, 14.35, .07)

# 16-32  the drop
fx.add(impact(), 16, .62); groove(16, 2, ['F', 'F'], hats=1)
fx.add(noise_sweep(BEAT, True) * np.linspace(0, 1, int(BEAT * SR)) ** 2, 23, .22)
fx.add(impact(1.8), 24, .30); groove(24, 2, ['Db', 'Eb'], hats=2, arp=True)
# 32-40  sorting: pinball plucks
groove(32, 2, ['F', 'Ab'], hats=2, chords=True)
for s in range(16):
    fx.add(ping([77, 80, 84, 87, 89, 87, 84, 80][s % 8] + (0 if s < 8 else 3), .3, 1), 32 + s / 2, .09, (-.8, -.3, .3, .8)[s % 4])
# 40-48  newsletter cleanup: paper lands in sixteenths, then a downward sweep clears it
fx.add(impact(1.6), 40, .30); groove(40, 2, ['Db', 'C'], hats=1)
def paper(d=.07):
    t = tt(d); return band(rng.standard_normal((2, len(t))), 1800, 8000) * np.exp(-t * 70) * np.minimum(1, t / .002)
for i, o in enumerate((0, .75, 1.5)):
    for s in range(7): fx.add(paper(), 40 + o + s * .09, .30, (-.1, .3, .7)[i])
for i, o in enumerate((2, 2.5, 3)): air.add(ping((77, 80, 84)[i], .5, 1), 40 + o, .17, (0, .3, .6)[i])
fx.add(clack(), 44, 1.0); fx.add(impact(2.2), 44, .42); fx.add(noise_sweep(3 * BEAT, False) * np.linspace(1, 0, len(tt(3 * BEAT))), 44, .26)
for s in range(26): fx.add(paper(.09), 44.1 + s * .1 + rng.uniform(0, .05), .26 * (1 - s / 34), rng.uniform(-.8, .8))
fx.add(noise_sweep(BEAT) * np.linspace(0, 1, len(tt(BEAT))) ** 2, 47, .20)
# 48-56  one-time code: reels tick, and stop on the hook
fx.add(clack(), 48, .7); low.add(bass(41, .3), 48, .5); k(48); music.add(stab([53, 60, 68], .6), 48, .26)
fx.add(noise_sweep(1.0 * BEAT) * np.linspace(0, 1, len(tt(BEAT))) ** 2, 49, .30)
for b in (50, 51, 52, 53, 54): k(b, .9)
for b in range(50, 54): drums.add(C, b + .0, .30) if b % 2 else None; drums.add(HO, b + .5, .15)
for s in range(18):
    b = 50 + s / 4
    for i, stop in enumerate((52, 52.75, 53.5)):
        if b < stop: fx.add(ping((72, 77, 80)[(s + i) % 3] + 12, .07, .6), b + i / 12, .055, (-.6, 0, .6)[i])
    if b < 53.5: low.add(bass(41 if s % 8 < 5 else 44, .09), b, .34 if s % 4 else .1)
for i, b in enumerate((52, 52.75, 53.5)):
    fx.add(clack(), b, 1.0, (-.5, 0, .5)[i]); music.add(stab([HOOK['F'][i], HOOK['F'][i] - 12, *CH['F']], .5), b, .26, (-.5, 0, .5)[i]); low.add(bass(41, .2), b, .46)
air.add(ping(89, 2.4), 54.5, .34); fx.add(clack(), 54.5, .8); fx.add(impact(1.6), 54.5, .34); k(54.5)
for s in range(6): drums.add(C, 55 + s / 6, .07 + .03 * s)
AT = 16
# 40-48  keyboard: one key per beat, everything else gets out of the way
for i in range(8):
    b = 40 + i; k(b); drums.add(C, b + .5, .22) if i % 2 else None
    fx.add(clack(), b, .75); drums.add(H, b + .25, .12); drums.add(H, b + .75, .12); drums.add(HO, b + .5, .15)
    r = [41, 41, 44, 41, 37, 37, 39, 40][i]
    low.add(bass(r, .16), b, .42); low.add(bass(r + 12, .1), b + .5, .32); low.add(bass(r, .1), b + .75, .36)
    music.add(stab([r + 24, r + 31, r + 36], .3, 1.8), b, .22)
for s in range(8): drums.add(C, 47 + s / 8, .08 + .03 * s)
# 48-56  breathing out: dusk to dawn
fx.add(impact(2.4), 48, .26)
music.add(pad((49, 56, 60, 65), 4.2 * BEAT), 48, .13); music.add(pad((51, 58, 63, 67), 4.1 * BEAT), 52, .14)
for i in range(16): fx.add(clack() * .5, 48 + i / 2, .10 if i % 2 else .18, .4 if i % 2 else -.4)
for b, c in ((48, 'Db'), (52, 'Eb')):
    for i, o in enumerate((0, .75, 1.5)): air.add(ping(HOOK[c][i], 1.4, 1), b + o, .15, (-.4, 0, .4)[i])
    air.add(ping(HOOK[c][3], 2), b + 2.5, .16)
low.add(np.sin(2 * np.pi * hz(37) * tt(3.9 * BEAT)) * .5, 48, .42); low.add(np.sin(2 * np.pi * hz(39) * tt(3.9 * BEAT)) * .5, 52, .42)
fx.add(riser(4), 52, .34)
for s in range(8): drums.add(C, 54 + s / 4, .05 + .022 * s)
# 56-64  invitation
fx.add(impact(2.), 56, .42); groove(56, 2, ['F', 'Db'], hats=1, chords=True)
fx.add(clack(), 60, .9)
for i, m in enumerate((77, 80, 84, 89, 92, 96)): air.add(ping(m, .9), 60 + i / 8, .13, -.5 + .2 * i)
# 80-88  free slots: events on the stabs, gaps on the pings
AT = 0
fx.add(impact(1.8), 80, .30); groove(80, 2, ['Ab', 'Eb'], hats=2, arp=True)
for i, o in enumerate((2, 2.5, 3)): air.add(ping((80, 84, 87)[i], 1.2), 80 + o, .20, (-.5, 0, .5)[i]); fx.add(clack(), 80 + o, .35)
for i, o in enumerate((4, 4.75, 5.5)): fx.add(clack(), 80 + o, .8); air.add(ping((84, 87, 92)[i], .8), 80 + o, .15, .3)
fx.add(clack(), 86.5, 1.0); fx.add(noise_sweep(1.5 * BEAT) * np.linspace(0, 1, len(tt(1.5 * BEAT))) ** 2, 86.5, .30)
# 88-96  the forgotten attachment: full speed, then the tape stops (the stop itself is in the mix, below)
fx.add(impact(1.6), 88, .30); groove(88, 1, ['F'], hats=2, arp=True)
LATE = Bus()  # what is heard after the tape stop
def late(x, b, g, pan=0.0): LATE.add(x, b, g, pan)
t_ = tt(3.4 * BEAT); drone = np.sin(2 * np.pi * hz(36) * t_) * np.minimum(1, t_ / .2) * np.minimum(1, (t_[-1] - t_) / .1)
late(impact(1.5), 90, .55); late(drone, 90.5, .20)
for i in range(6): late(clack() * .5, 91 + i / 2, .34 if i % 2 == 0 else .16, .5 if i % 2 else -.5)
late(ping(77, 1.2), 91, .22); late(ping(76, 1.4), 91.5, .22)
late(clack(), 92.5, .9); late(noise_sweep(.55 * BEAT), 92.55, .14)
late(clack(), 93.5, 1.2); late(ping(89, 1.0), 93.5, .30); late(noise_sweep(BEAT) * np.linspace(0, 1, len(tt(BEAT))) ** 2, 93, .34)
fx.add(impact(2.2), 94, .55)
for b in (94, 95): k(b); drums.add(HO, b + .5, .17); drums.add(H, b + .25, .1); drums.add(H, b + .75, .1)
drums.add(C, 95, .40); music.add(stab([68, 56, *CH['C']], .9), 94, .30); low.add(bass(36, .4), 94, .5); low.add(bass(36, .2), 95, .42); low.add(bass(40, .2), 95.5, .42)
air.add(ping(91, 1.8), 94.75, .30); fx.add(noise_sweep(1.2 * BEAT, False) * np.exp(-tt(1.2 * BEAT) * 3), 94, .4)
for s in range(4): drums.add(C, 95 + s / 4, .10 + .05 * s)
AT = 32
# 64-72  night and day (the whole mix is filtered by the switch, below)
groove(64, 2, ['Eb', 'C'], hats=2, arp=True)
FLIPS = [64, 66, 68, 69, 70, 71, 72]
for b in FLIPS[:-1]: fx.add(clack(), b, .9)
# 72-80  three devices: the hook walks left, centre, right
fx.add(impact(1.8), 72, .34); groove(72, 2, ['F', 'Ab'], hats=2, arp=True, pans=(-.85, 0, .85, 0))
# 112-120  widgets: lighter, then three rows swept off the home screen
AT = 0
fx.add(impact(1.6), 112, .26); groove(112, 2, ['Db', 'Eb'], hats=1, arp=True)
for i, o in enumerate((0, .75, 1.5)): fx.add(clack(), 112 + o, .7, (0, -.5, .5)[i])
fx.add(noise_sweep(BEAT) * np.linspace(0, 1, len(tt(BEAT))) ** 2, 115, .24); fx.add(impact(1.6), 116, .34)
for i, o in enumerate((4.75, 5.5, 6.5)): fx.add(noise_sweep(.5 * BEAT) * np.exp(-tt(.5 * BEAT) * 8), 112 + o, .5); air.add(ping((84, 87, 92)[i], 1.2), 112 + o, .22)
fx.add(impact(1.4), 118.5, .30)
for s in range(6): drums.add(C, 119 + s / 6, .08 + .03 * s)
AT = 40
# 80-88  your server: half time, three blades
for i, b in enumerate((80, 81, 82)):
    k(b, 1.); fx.add(impact(2.), b, .52 if i == 0 else .40); low.add(bass((41, 41, 37)[i], .4), b, .5)
    music.add(stab([(48, 44, 51)[i] + o for o in (0, 12, 24)], .7), b, .30, (-.4, 0, .4)[i])
air.add(ping(89, 2), 83, .30)
for b in (84, 85, 86): k(b)
for b, r in ((84, 37), (85, 39), (86, 40)): low.add(bass(r, .36), b, .46); low.add(bass(r + 12, .1), b + .75, .3)
for s in range(8): drums.add(C, 83 + s / 4, .06 + .015 * s)
for s in range(16): drums.add(C, 85 + s / 8, .12 + .014 * s)
fx.add(riser(4), 83, .38)
# 88-104  final drop
fx.add(impact(), 88, .70); groove(88, 2, ['F', 'Db'], hats=2, arp=True, g=1.08)
fx.add(impact(), 96, .62); groove(96, 2, ['Eb', 'C'], hats=2, arp=True, g=1.08)
for s in range(8): air.add(pluck([84, 87, 89, 92, 89, 87, 84, 80][s] , .4), 88 + s, .16)
for s in range(8): drums.add(C, 102 + s / 4, .08 + .03 * s)
# 104-112  sonic logo
fx.add(impact(3.6), 104, .55); k(104)
for i, o in enumerate((0, .75, 1.5)):
    music.add(stab([HOOK['F'][i], HOOK['F'][i] - 12, HOOK['F'][i] - 24, *CH['F']], 1.4, .8), 104 + o, .22); low.add(bass(41, .3), 104 + o, .4)
air.add(ping(89, 3), 106.5, .36)
music.add(pad((41, 53, 60, 68), 4 * BEAT), 104, .10)

AT = 0

# ---------------------------------------------------------------- mix
t = np.arange(N) / SR
duck = np.ones(N)
for b, g in kicks:
    o = int(b * BEAT * SR); n = min(int(.36 * SR), N - o)
    duck[o:o + n] = np.minimum(duck[o:o + n], 1 - .78 * g * np.exp(-np.arange(n) / SR * 11))
L = int(1.9 * SR)
ir = band(rng.standard_normal((2, L)) * np.exp(-np.arange(L) / SR * 3.4), 260, 7500)
ir /= np.sqrt((ir ** 2).sum(1, keepdims=True))
send = music.d * .30 + air.d * .60 + fx.d * .10 + band(drums.d, 1200) * .10
wet = np.stack([conv(send[c], ir[c])[:N] for c in range(2)])
# dotted-eighth ping-pong echo on the hook
e = int(.75 * BEAT * SR); src = band(air.d * .5 + music.d * .16, 500, 6000); echo = np.zeros_like(src)
for i in range(1, 4): echo[:, i * e:] += (src[::-1] if i % 2 else src)[:, :-i * e] * .5 ** i
mix = (music.d * 2.3 + air.d * 1.35 + wet * 1.35 + echo * 1.5) * duck + band(low.d, 45, None, 2) * .62 * (duck * .9 + .1) + band(low.d, 350, 4500, 2) * .75 * duck + fx.d * (.4 + .6 * duck)
top = band(drums.d, 1500)
full = mix + drums.d * .80 + top * .75


def gate(x, a, z, fade=.012):
    """Hard silence between beats a and z."""
    g = np.ones(N); i, j, f = int(a * BEAT * SR), int(z * BEAT * SR), int(fade * SR)
    g[i:j] = 0; g[i - f:i] = np.linspace(1, 0, f); return x * g


night = band(full, None, 420); mask = np.zeros(N)
for i, b in enumerate(FLIPS[:-1]):
    if i % 2 == 0: mask[int((b + 32) * BEAT * SR):int((FLIPS[i + 1] + 32) * BEAT * SR)] = 1
s = int(.006 * SR); mask = np.convolve(mask, np.ones(s) / s, 'same')
full = full * (1 - mask) + night * 1.35 * mask
quiet = full.copy()
full = gate(full, 14, 16)
i, j = int(14 * BEAT * SR), int(16 * BEAT * SR); full[:, i:j] += fx.d[:, i:j] * (tt(2 * BEAT)[:j - i] > .3 * BEAT) + wet[:, i:j] * .35
# the tape stop: beats 90-91 replay the running groove, slower and slower, then only LATE is left until 94
i, j, z = int(90 * BEAT * SR), int(91.2 * BEAT * SR), int(94 * BEAT * SR); u = np.linspace(0, 1, j - i)
pos = i - .75 * BEAT * SR + np.cumsum((1 - u) ** 1.6); brake = np.stack([np.interp(pos, np.arange(i - SR, i + SR), c[i - SR:i + SR]) for c in quiet]) * (1 - u) ** .4
full[:, i:z] = 0; full[:, i:j] += brake * .9; full += LATE.d * 1.15
full = gate(full, 127, 128); i, j = int(127 * BEAT * SR), int(128 * BEAT * SR); full[:, i:j] += wet[:, i:j] * .3
full = band(full, 28)
full *= .92 / np.quantile(np.abs(full), .999)
full = np.tanh(full * 1.25) / np.tanh(1.25)
full *= np.minimum(1, (N / SR - t) / 1.2) * .68
pcm = (np.clip(full, -1, 1).T * 32767).astype('<i2')
with wave.open(sys.argv[1], 'wb') as w:
    w.setnchannels(2); w.setsampwidth(2); w.setframerate(SR); w.writeframes(pcm.tobytes())
