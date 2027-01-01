"""The instruments of the Mael films, synthesised with numpy: no samples, no licences."""
import numpy as np

SR = 48000
rng = np.random.default_rng(3)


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


def riser(beats, beat=60 / 128):
    d = beats * beat; t = tt(d); u = t / d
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
