"""Synthesises the film's soft ambient bed (no samples, no licensing). Usage: python3 audio.py out.wav"""
import sys, wave
import numpy as np

def fftconvolve(a, b):
    n = len(a) + len(b) - 1; m = 1 << (n - 1).bit_length()
    return np.fft.irfft(np.fft.rfft(a, m) * np.fft.rfft(b, m), m)[:n]

def band(x, lo=None, hi=None):
    """Smooth FFT band filter along the last axis (lo: high-pass Hz, hi: low-pass Hz)."""
    n = x.shape[-1]; f = np.fft.rfftfreq(n, 1 / SR); mask = np.ones_like(f)
    if lo: mask *= 1 / (1 + (lo / np.maximum(f, 1e-3)) ** 4)
    if hi: mask *= 1 / (1 + (f / hi) ** 4)
    return np.fft.irfft(np.fft.rfft(x, axis=-1) * mask, n, axis=-1)

SR, DUR = 44100, 120.0
N = int(SR * DUR)
rng = np.random.default_rng(7)
t = np.arange(N) / SR

def midi(m): return 440.0 * 2 ** ((m - 69) / 12)

def env(n, a, r):
    e = np.ones(n); na, nr = int(a * SR), int(r * SR)
    e[:na] = np.linspace(0, 1, na) ** 2
    e[-nr:] = np.linspace(1, 0, nr) ** 2
    return e

# chord loop: Fmaj7, Am7, Dm9, Bbmaj7 (8 s each)
chords = [[53, 57, 60, 64], [57, 60, 64, 67], [50, 57, 60, 65], [58, 62, 65, 69]]
pad = np.zeros((2, N))
for i in range(int(DUR // 8) + 1):
    s = i * 8; ch = chords[i % 4]
    n = min(int(10 * SR), N - int(s * SR))
    if n <= 0: break
    seg = np.zeros(n); tt = np.arange(n) / SR
    for m in ch:
        for det in (-0.07, 0.0, 0.07):
            seg += np.sin(2 * np.pi * midi(m) * (1 + det / 100) * tt + rng.uniform(0, 6.28))
        seg += 0.3 * np.sin(2 * np.pi * midi(m + 12) * tt)
    seg *= env(n, 3.0, 4.0) * 0.035
    o = int(s * SR)
    for c in range(2):
        pad[c, o:o + n] += seg * (0.9 if c == 0 else 1.0)

# pluck melody, F pentatonic, sparse, on a 0.5 s grid with gaps
scale = [65, 67, 69, 72, 74, 77, 79, 81]
mel = np.zeros((2, N))
step = 0.75
tt_ = np.arange(int(2.2 * SR)) / SR
for k in range(int(DUR / step)):
    s = k * step
    if s < 6 or s > 116: continue
    if rng.random() < 0.45: continue
    m = scale[int(rng.integers(0, len(scale)))]
    f = midi(m)
    v = (np.sin(2 * np.pi * f * tt_) + 0.25 * np.sin(2 * np.pi * 2 * f * tt_) + 0.08 * np.sin(2 * np.pi * 3 * f * tt_)) * np.exp(-tt_ * 2.6)
    v *= 0.05 * (1 - np.exp(-tt_ * 300))
    o = int(s * SR); n = min(len(v), N - o)
    pan = rng.uniform(0.35, 0.65)
    mel[0, o:o + n] += v[:n] * (1 - pan); mel[1, o:o + n] += v[:n] * pan

# soft UI ticks for key presses in the keyboard scene (38.5 + local time)
ticks = np.zeros((2, N))
for tm in (38.5 + 2.0, 38.5 + 3.4, 38.5 + 5.2, 38.5 + 7.2, 38.5 + 9.2, 50.5 + 7.0, 64 + 4.0):
    n = int(0.06 * SR); x = rng.standard_normal(n) * np.exp(-np.arange(n) / SR * 90)
    x = band(band(x, lo=1500), hi=4500) * 0.08
    o = int(tm * SR); ticks[:, o:o + n] += x

# reverb: decaying noise impulse response
ir_n = int(2.6 * SR)
ir = rng.standard_normal((2, ir_n)) * np.exp(-np.arange(ir_n) / SR * 2.2)
ir = band(ir, hi=5000)
ir /= np.sqrt((ir ** 2).sum(axis=1, keepdims=True))
dry = pad + mel
wet = np.stack([fftconvolve(dry[c], ir[c])[:N] for c in range(2)]) * 0.5
mix = dry + wet + ticks
mix = band(mix, lo=120)
fade = np.minimum(1, np.minimum(t / 2.0, (DUR - t) / 3.0)) ** 1.5
mix *= fade
mix *= 0.70 / np.abs(mix).max()
pcm = (mix.T * 32767).astype('<i2')
with wave.open(sys.argv[1], 'wb') as w:
    w.setnchannels(2); w.setsampwidth(2); w.setframerate(SR); w.writeframes(pcm.tobytes())
