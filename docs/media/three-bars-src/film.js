/*
 * Mael film: three bars and a dot.
 * The logo is the only actor. Its bars are accounts, rows, buttons, devices and server blades; its dot is
 * the ping, the full stop, the cursor, the sun, the switch and the status light. Time is counted in beats
 * (128 BPM) and lines up with audio.py. The beats inside a scene are the scene's own clock: CUTS, at the end,
 * places every scene in the film. The scenes of version 1.1 are in features.js.
 */
const BPM = 128, BEATS = 152, DURATION = (BEATS * 60) / BPM;
const GOLD_D = '#F0A800';
const shake = (b, list, amp) => { const k = hit(b, list, 6) * amp; return [Math.sin(b * 61) * k, Math.cos(b * 47) * k]; };
const fmt = (n) => Math.round(n).toLocaleString('en-US');
function flood(b, at, x, y, paint, d = 0.55) { const p = P(b, at, d, E.out3); if (p >= 1) paint(); else withClipCircle(x, y, p * 2300, paint); }
/** Text whose full stop is the gold dot. Returns the dot position. */
function stopAt(s, size, x, y, align = 'center', wt = 800) { const w = measure(s, size, wt); const l = x - w * { left: 0, center: 0.5, right: 1 }[align]; return { x: l + w + size * 0.12, y: y - size * 0.075, r: size * 0.085 }; }
/** Dot travelling from p to q as a hop that lands exactly at beat a + d. */
function hop(b, p, q, a, d, height) { const u = clamp((b - a) / d); return { x: lerp(p.x, q.x, u), y: lerp(p.y, q.y, u) - 4 * height * u * (1 - u), r: lerp(p.r, q.r, u) }; }
const land = (b, at) => { const k = hit(b, [at], 9); return [1 + 0.5 * k, 1 - 0.4 * k]; };

// ---------------------------------------------------------------- 0-16: the noise
const SLAM = [4, 6, 8], TOWER = [{ n: 'Work', c: C.work, v: 1204, x: -390 }, { n: 'Personal', c: C.personal, v: 862, x: 0 }, { n: 'That old one', c: C.old, v: 3310, x: 390 }];
const CARDS = [...Array(120)].map((_, i) => { const u = i / 120; return { at: 4.4 + 9.2 * u ** 0.55, life: lerp(2.6, 1.1, u), x: (rand(i) - 0.5) * 3000, y: (rand(i + 90) - 0.5) * 1700, rz: (rand(i + 40) - 0.5) * 0.9, ry: (rand(i + 60) - 0.5) * 0.9, m: i % MAILS.length }; });
function sNoise(b) {
  fillBg(C.ink);
  if (b >= 14) {
    const w = 'Breathe', y = 590, s = 150, d = stopAt(w, s, CX, y, 'center', 600);
    type(w, { b, in: 14.02, out: 15.25, size: s, x: CX, y, wt: 600, color: T.dark.ink, stag: 0.03 });
    const f = P(b, 15.2, 0.8, E.in3), a = P(b, 14.2, 0.4, E.back);
    dot(d.x + (CX - d.x) * P(b, 15.0, 0.9, E.io3), lerp(d.y, H + 30, f) - Math.sin(clamp((b - 14.95) / 0.35) * Math.PI) * 46, d.r * a * lerp(1, 1.5, f), C.gold, 1 - 0.35 * f, 1 + 1.3 * f * (f < 1)); return;
  }
  const build = P(b, 8, 6, E.in3), [sx, sy] = shake(b, SLAM, 26), j = build * 12;
  const M = xf({ x: sx + Math.sin(b * 43) * j, y: 60 + sy + Math.cos(b * 37) * j, z: lerp(40, -520, P(b, 8, 6, E.io3)), rx: -0.2 - 0.12 * build, ry: lerp(-0.62, 0.5, P(b, 3, 11, E.io3)), rz: 0.05 * Math.sin(b * 0.9) * (1 + build) });
  glow(CX, H * 0.9, 1100, C.violet, 0.10 + 0.25 * build);
  const live = CARDS.filter((c) => b > c.at && b < c.at + c.life).map((c) => ({ ...c, z: lerp(-3600, 1750, (b - c.at) / c.life) })).sort((p, q) => p.z - q.z);
  const draw = (c) => { const G = xf({ x: c.x, y: c.y, z: c.z, rz: c.rz, ry: c.ry }); GL.quad(rowTex(c.m, c.m % 3 ? 'light' : 'dark', { card: 1, w: 640 }), G, -320, -28, 0, clamp((c.z + 3600) / 900)); };
  live.filter((c) => c.z < 0).forEach(draw); GL.flush();
  TOWER.map((t, i) => ({ ...t, i, d: M(t.x, 0, 0)[2] })).sort((p, q) => p.d - q.d).forEach((t) => {
    const at = SLAM[t.i]; if (b < at - 0.3) return;
    const fall = P(b, at - 0.3, 0.3, E.in3), sq = hit(b, [at], 7) * 0.22, grow = b < 8 ? 0 : (b - 8) ** 2 * (30 + 9 * t.i) + hit(b, [8.5, 9, 9.5, 10, 10.5, 11, 11.5, 12, 12.5, 13, 13.5], 9) * 40;
    const h = ([330, 270, 420][t.i] + grow) * (1 - sq), w = 200 * (1 + sq * 0.7), base = 350, y = base - h / 2 - (1 - fall) * 1700;
    slab(M, t.x, y, w, h, 70, 170, t.c, mix(t.c, C.ink, 0.82), mix(t.c, C.ink, 0.38));
    const num = project(M(t.x, base - 90 - (1 - fall) * 1700, 0)), k = 1 / num[2];
    ctx.save(); ctx.textAlign = 'center'; setFont(ctx, 62 * k, 800); ctx.fillStyle = C.ink; const v = t.v * P(b, at, 1.2) + (b > 8 ? (b - 8) ** 3 * 41 * (t.i + 1) : 0); ctx.fillText(fmt(v), num[0], num[1]);
    ctx.globalAlpha = 0.62; setFont(ctx, 23 * k, 600, F.u); ctx.fillText('unread', num[0], num[1] + 34 * k); ctx.restore();
    const lb = project(M(t.x, base + 86, 0)); type(t.n, { b, in: at + 0.05, size: 54 / lb[2], x: lb[0], y: lb[1], color: t.c, wt: 700 });
  });
  live.filter((c) => c.z >= 0).forEach(draw); GL.flush();
  // the first ping, alone; it is thrown aside by the first tower
  const o = P(b, 3.7, 0.3, E.in3), pr = hit(b, [0, 1, 2, 3], 4);
  [0, 1, 2, 3].forEach((q) => { const u = clamp((b - q) / 1.6); if (b >= q && b < 4) ring(CX, CY, 20 + E.out3(u) * (q % 2 ? 190 : 330), 5 * (1 - u), C.gold, 0.8 * (1 - u)); });
  if (b < 4.1) dot(CX, CY - o * 760, (17 + 15 * pr) * P(b, 0, 0.25, E.back), C.gold, 1 - 0.3 * o, 1 + 0.8 * o);
  type('1 new email', { b, in: 2.05, out: 3.5, size: 38, x: CX, y: CY + 120, wt: 500, fam: F.u, color: T.dark['ink-muted'], stag: 0.02 });
}

// ---------------------------------------------------------------- 16-24: the logo is an instrument
function sLogo(b) {
  fillBg(C.ink); flood(b, 16, CX, H, () => fillBg(C.gold), 0.5); flood(b, 16.12, CX, H, brandBg, 0.6);
  const flip = b >= 22, home = P(b, 23.3, 0.62, E.ioX);
  if (flip) fillBg(C.paper);
  const eq = P(b, 19.85, 0.5, E.ioX), lk = P(b, 18.7, 0.55, E.ioX) * (1 - eq), [qx, qy] = shake(b, [16], 22);
  ctx.save(); ctx.translate(qx, qy);
  const s0 = lerp(17, 15.6, lk), ox0 = lerp(CX - 20.9 * 17, CX - 41 * 15.6, lk), oy0 = CY - 15 * s0;
  for (let i = 0; i < 3; i++) { const u = (b - 16 - i * 0.04) / 1.6; if (u > 0 && u < 1) ring(CX, H, 200 + E.out3(u) * 1500, 26 * (1 - u), C.white, 0.35 * (1 - u)); }
  // each stab throws an outline of its bar at the camera
  [16.75, 17.5, 18.5, 17, 18].forEach((at, n) => { const u = (b - at) / 1.3; if (u <= 0 || u >= 1 || b > 19) return; const m = markBars(ox0, oy0, s0)[n % 3], k = 1 + E.out3(u) * 2.6; ctx.save(); ctx.globalAlpha = 0.5 * (1 - u); ctx.strokeStyle = C.white; ctx.lineWidth = 9 * (1 - u) + 1; rr(ctx, m.x - (m.w * k) / 2, m.y - (m.h * k) / 2, m.w * k, m.h * k, 1e4); ctx.stroke(); ctx.restore(); });
  // bars: mark -> full-width equaliser
  const N0 = 17, step = W / N0;
  for (let i = 0; i < N0; i++) {
    const c = i - 7, core = c >= 0 && c < 3, r = rand(i * 3.7), lvl = 0.26 + 0.34 * r + 0.42 * hookEnv(i % 3, b, 3) + 0.24 * kickEnv(b, 4) * (0.5 + r);
    const E1 = { x: (i + 0.5) * step, w: step * 0.62, h: H * lvl * (flip ? 0.6 : 0.56) * (1 - (core ? 0 : home)), a: flip ? (core ? 1 : 0.16) : (core ? 0.55 : 0.2), fill: flip ? C.indigo : C.white }; E1.y = H + 40 - E1.h / 2;
    if (core) {
      const m = markBars(ox0, oy0, s0)[c], up = spring(b, 16.04 + c * 0.09, 1.1, 3.6); let o = dance(m, 0.34 * hookEnv(c, b, 3.4) * clamp((b - 16.8) * 3)); o.y = lerp(H + 420, o.y, up);
      bar(home > 0 ? mixBar(E1, markBars(CX - 20.9 * 15, CY - 17 * 15, 15, C.indigo, true)[c], home) : mixBar(o, E1, eq));
    } else if (eq > 0) { E1.x += Math.sign(c - 1) * (1 - eq) * 1300; bar(E1); }
  }
  // "ael" rises on the baseline
  if (lk > 0 || (b > 19 && b < 20.4)) {
    ctx.save(); ctx.beginPath(); ctx.rect(ox0, oy0 - 12 * s0, 90 * s0, 42.8 * s0); ctx.clip(); ctx.translate(ox0, oy0 + (1 - P(b, 18.85, 0.55)) * 34 * s0 + P(b, 19.75, 0.3, E.in3) * 36 * s0); ctx.scale(s0, s0); ctx.fillStyle = C.white; ctx.fill(LOGO); ctx.restore();
  }
  const A = 'Every inbox', B = 'One place', y = 480, sz = 250, da = stopAt(A, sz, CX - 14, y), db = stopAt(B, sz, CX - 14, y);
  type(A, { b, in: 20.05, out: 21.6, size: sz, x: CX - 14, y }); type(B, { b, in: 22, size: sz, x: CX - 14, y, color: T.light.ink, mode: 'slam', out: 23.45 });
  // the dot: thrown up by the impact, lands on the ping
  const md = markDot(ox0, oy0, s0); let d;
  if (b < 18.5) d = hop(b, { x: CX, y: H, r: 60 }, md, 16.02, 2.48, 1080);
  else if (b < 19.75) d = md; else if (b < 20.75) d = hop(b, markDot(CX - 41 * 15.6, oy0, 15.6), da, 19.75, 1, 200); else if (b < 21.75) d = da;
  else if (b < 22.5) d = hop(b, da, db, 21.75, 0.75, 180); else d = db;
  const [kx, ky] = b < 19 ? land(b, 18.5) : b < 21.5 ? land(b, 20.75) : land(b, 22.5); dot(d.x, d.y, d.r * (1 - P(b, 23.5, 0.3, E.in3)), flip ? GOLD_D : C.gold, kx, ky);
  ctx.restore();
}

// ---------------------------------------------------------------- the app window, exploded in space
const WX = (x) => x - WIN_W / 2, WY = (y) => y - WIN_H / 2, ROW0 = 214;
/** o: {th, app: 0-1 chrome arrival, z(i) row lift, row(i) -> {dx, dy, dz, a} | null, gap: rows removed from the top (0-1)} */
const chipTex = (acc) => tex('chip' + acc, ROW_W + 12, 42, (g, w, h) => { g.fillStyle = T.dark['account-' + acc]; rr(g, 0, 0, w, h, 11); g.fill(); }, 1, 3);
function appWindow(M, o) {
  const k = o.app ?? 1, th = o.th, L = o.layers ?? 0;
  GL.quad(sideTex(th), M, WX(0), WY(0), (1 - k) * -900, k); GL.quad(panelTex(th), M, WX(PANEL.x), WY(PANEL.y), (1 - k) * -500 + 16 * L, k);
  for (let i = 1; i < 4; i++) { const q = o.cat ? o.cat(i) : 1; GL.quad(catTex(i, th), M, WX(PANEL.x + 16) + (1 - q) * 500, WY(76 + (i - 1) * 44), 30 * L + (1 - q) * 500, q); }
  for (let i = 0; i < (o.count ?? 12); i++) {
    const r = o.row ? o.row(i) : {}; if (!r) continue; const y = WY(ROW0 + (i - (i > 0 ? o.gap || 0 : 0)) * 44); if (r.hot > 0.02) GL.quad(chipTex(MAILS[i].acc), M, WX(PANEL.x + 10), y + (r.dy || 0) + 1, 28 * L + (r.dz || 0), r.hot);
    GL.quad(rowTex(i, th), M, WX(PANEL.x + 16) + (r.dx || 0), y + (r.dy || 0), 30 * L + (r.dz || 0), r.a ?? 1, 1, r.tint, r.ta);
  }
}

// ---------------------------------------------------------------- 24-32: bars fall over and become mail
const LAB = [{ s: 'Gmail', at: 28, acc: 1 }, { s: 'Microsoft 365', at: 28.75, acc: 2 }, { s: 'Any IMAP', at: 29.5, acc: 3 }];
function sWindow(b) {
  fillBg(C.paper); glow(200, 100, 1300, C.lilac, 0.42); glow(W - 100, H, 1200, '#C3A4F0', 0.4);
  const cam = P(b, 25.4, 1.6, E.ioX), drift = (b - 26) * 0.034, dive = P(b, 31.1, 0.95, E.in3);
  const M = xf({ x: lerp(0, 60, cam) + 440 * P(b, 27.2, 0.8, E.ioX) - dive * 500, y: lerp(0, 10, cam) + dive * 160, z: lerp(560, -40 + (b - 27) * 58 + 26 * kickEnv(b, 4), cam) + dive * 1600, ry: lerp(0, -0.52, cam) + drift + dive * 0.42, rx: lerp(0, 0.17, cam) - drift * 0.4, rz: lerp(0, 0.045, cam) - dive * 0.2 });
  const lay = P(b, 25.8, 1, E.outX) * (1 - 0.75 * P(b, 30, 1, E.io3));
  if (b < 25.9) {
    // domino: three verticals tip into three rows
    const row = (i) => { const p = project(M(WX(PANEL.x + 16 + ROW_W / 2) - 131, (i - 1) * 150, 0)), k = 1 / p[2]; return { x: CX, y: p[1], w: 1470, h: 62 * k * 1.2, a: 1, fill: C.white, r: 26 }; };
    markBars(CX - 20.9 * 15, CY - 17 * 15, 15, C.indigo, true).forEach((m, i) => {
      const tip = b < 24 ? 0 : spring(b, 24 + i * 0.2, 1.1, 5), w = P(b, 24.7 + i * 0.12, 0.6, E.ioX), a = 1 - P(b, 25.35 + i * 0.05, 0.3, E.lin);
      const lying = { ...m, x: lerp(m.x, CX, clamp(tip, 0, 1.2)), y: lerp(m.y, CY + (i - 1) * 190, clamp(tip, 0, 1.1)), rot: (tip * Math.PI) / 2 }; const R = row(i);
      ctx.save(); ctx.globalAlpha = a; if (w <= 0) bar(lying); else { ctx.shadowColor = `rgba(20,24,80,${0.22 * w})`; ctx.shadowBlur = 50 * SCALE; ctx.shadowOffsetY = 18 * SCALE; bar(mixBar({ x: CX, y: CY + (i - 1) * 190, w: m.h, h: m.w, fill: C.indigo }, { ...R, y: CY + (i - 1) * 190, h: 92 }, w)); } ctx.restore();
    });
  }
  const rowsIn = (i) => {
    const pop = i < 12 ? hit(b, LAB.filter((l) => l.acc === MAILS[i].acc).map((l) => l.at), 2.2) : 0;
    if (i < 3) { const q = P(b, 25.45 + i * 0.05, 0.6, E.ioX), a = P(b, 25.25 + i * 0.05, 0.35, E.lin), y0 = (i - 1) * 134; return { dx: (1 - q) * -131, dy: (1 - q) * (y0 - 22 - WY(ROW0 + i * 44)), dz: pop * 60, hot: pop, a }; }
    const at = 26 + (i - 3) * 0.14, q = P(b, at, 0.8, E.outX); return b < at ? null : { dx: (1 - q) * 900, dz: (1 - q) * 1100 + pop * 60, hot: pop, a: clamp((b - at) * 5) };
  };
  appWindow(M, { th: 'light', app: P(b, 25.6, 1), layers: lay, cat: (i) => P(b, 26 + i * 0.16, 0.8), row: rowsIn }); GL.flush(1 - P(b, 31.8, 0.2, E.lin));
  const y0 = 440, sz = 118;
  LAB.forEach((l, i) => { type(l.s, { b, in: l.at, out: 31 + i * 0.06, size: sz, x: 104, y: y0 + i * 150, align: 'left', color: T.light.ink }); });
  // the dot rolls along the falling bars, leaves, and comes back as the full stop
  const e = stopAt(LAB[2].s, sz, 104, y0 + 300, 'left'); let d = null;
  if (b < 26.5) { const hopAt = [23.6, 24.4, 25.2]; const n = b < 24.4 ? 0 : b < 25.2 ? 1 : 2; const X = [-60, 520, 1080, 1700], Y = [120, 250, 330, 1300]; d = hop(b, { x: X[n], y: Y[n], r: 34 }, { x: X[n + 1], y: Y[n + 1], r: 34 }, hopAt[n], n === 2 ? 1.1 : 0.8, 200); }
  else if (b >= 29.9) d = b < 30.5 ? hop(b, { x: -40, y: 400, r: 10 }, e, 29.9, 0.6, 180) : e;
  if (d) dot(d.x, d.y, d.r * (1 - P(b, 31.1, 0.3, E.in3)), GOLD_D, ...land(b, 30.5));
}

// ---------------------------------------------------------------- 32-40: sorted, as a pinball table
const BAND = ['#5163C4', '#1B8A5E', '#8E44BD', '#D4592A'], SEQ = [0, 2, 1, 3, 0, 2, 3, 1, 0, 3, 2, 1].map((c, i) => ({ c, at: 32 + i / 2 }));
function bandsAt(b) { const w = BAND.map((_, i) => 0.62 + 2.5 * hit(b, SEQ.filter((s) => s.c === i && s.at > 32 - 1e-6).map((s) => s.at - 0.1), 2.3)), sum = w.reduce((p, q) => p + q); let y = 0; return w.map((v) => { const h = (v / sum) * H, r = { y, h }; y += h; return r; }); }
function sSort(b) {
  const fold = P(b, 37.75, 0.45, E.ioX), bs = bandsAt(b); if (b > 32.6) fillBg(C.ink);
  bs.forEach((r, i) => {
    const inn = P(b, 31.35 + i * 0.09, 0.6, E.outX), y = lerp(r.y, i < 2 ? i * 26 : H - 52 + (i - 2) * 26, fold), h = lerp(r.h, 26, fold), n = SEQ.filter((s) => s.c === i && b >= s.at).length;
    ctx.save(); ctx.translate((1 - inn) * (i % 2 ? -W : W) * 1.05, 0); ctx.fillStyle = BAND[i]; ctx.fillRect(0, y, W, h + 1.5);
    if (fold < 0.9) {
      ctx.beginPath(); ctx.rect(0, y, W, h); ctx.clip(); ctx.globalAlpha *= 1 - fold; const s = Math.min(clamp(h * 0.62, 64, 270), (W - 168) / (1.8 + measure(CATS[i].name, 100, 780) / 100)), my = y + h / 2;
      icon(ctx, CATS[i].ic, 84, my - s * 0.36, s * 0.72, C.white, 1.9); ctx.fillStyle = C.white; setFont(ctx, s, 780); ctx.fillText(CATS[i].name, 84 + s * 0.96, my + s * 0.33);
      ctx.textAlign = 'right'; const k = hit(b, SEQ.filter((q) => q.c === i).map((q) => q.at), 6); setFont(ctx, s * (1 + 0.25 * k), 780); ctx.globalAlpha *= 0.5 + 0.5 * k; ctx.fillText(String(n), W - 84, my + s * 0.33);
    } ctx.restore();
  });
  // each mail flies in from the right, lands on the beat and is swallowed by the counter
  SEQ.forEach((s, j) => { const u = b - s.at; if (u < -0.3 || u > 0.46 || b < 31.7) return; const r = bs[s.c], fly = P(b, s.at - 0.3, 0.3, E.out3), eat = P(b, s.at + 0.12, 0.32, E.in3), k = lerp(1.3, 0.12, eat); blit(rowTex(j, 'light', { card: 1, w: 860 }), lerp(lerp(W + 80, 640, fly), W - 190, eat), lerp(r.y + r.h - 98, r.y + r.h / 2, eat), k, 1 - P(b, s.at + 0.36, 0.1, E.lin)); });
  type('Sorted', { b, in: 37.95, out: 39.6, size: 270, x: CX, y: 500, mode: 'slam' }); const l2 = 'before you look'; type(l2, { b, in: 38.6, out: 39.62, size: 170, x: CX - 10, y: 700, color: C.lilac }); const e = stopAt(l2, 170, CX - 10, 700);
  // the dot is the ball
  const pos = (j) => { const s = SEQ[j]; const r = bandsAt(s.at)[s.c]; return { x: 860 + ((j * 397) % 620), y: r.y + 78, r: 32 }; };
  let d; const j = Math.floor((b - 32) * 2); if (b < 32) d = hop(b, { x: 1500, y: -60, r: 32 }, pos(0), 31.5, 0.5, 40); else if (j < 11) d = hop(b, pos(j), pos(j + 1), 32 + j / 2, 0.5, 210); else d = b < 38.5 ? hop(b, pos(11), { ...e }, 37.5, 1, 420) : e;
  if (b >= 32 && j < 12) { const u = frac((b - 32) * 2), p = pos(Math.min(11, j)); ring(p.x, p.y, 30 + 150 * E.out3(u), 12 * (1 - u), C.gold, 1 - u); }
  if (b > 31.5) dot(d.x, d.y, d.r * (1 - P(b, 39.6, 0.3, E.in3)), C.gold, ...(j < 11 ? land(b, 32 + Math.floor((b - 32) * 2) / 2) : land(b, 38.5)));
}

// ---------------------------------------------------------------- 40-48: hands on the keys
const KEYS = [['E', 'Done', '#1B8A5E'], ['S', 'Snooze', '#D4592A'], ['P', 'Pin', '#C9407A'], ['Z', 'Undo', '#5163C4'], ['R', 'Reply', '#2A8DA0'], ['/', 'Search', '#8E44BD']];
const legendTex = (s, wide) => tex('leg' + s, wide ? 420 : 250, 250, (g, w) => txt(g, s, w / 2, wide ? 160 : 182, wide ? 96 : 168, C.ink, 720, { fam: wide ? F.u : F.d, align: 'center' }), 1.6, 3);
function keycap(M, x, y, w, s, press, c) {
  slab(M, x, y, w + 56, 306, 60, 40, mix(c, C.ink, 0.62), mix(c, C.ink, 0.85), mix(c, C.ink, 0.7));
  const z = lerp(104, 26, press), K = (px, py, pz = 0) => M(px, py, pz + z); slab(K, x, y, w, 250, 54, z * 0.94, '#FBFBFD', '#8E92B4', '#CDD0E4'); GL.quad(legendTex(s, w > 260), K, x - w / 2, y - 125, 1); GL.flush();
}
const pressAt = (b, at) => clamp(P(b, at - 0.14, 0.14, E.in3) - (b > at ? spring(b, at + 0.1, 1.5, 6) : 0), -0.25, 1);
function sKeys(b) {
  const i = Math.floor(b - 40), u = b - 40 - i;
  if (i < 6) {
    const [k, w, c] = KEYS[Math.max(0, i)]; fillBg(c); const nx = KEYS[i + 1] || ['', '', C.ink];
    // stripes of the next colour chase the beat
    for (let q = 0; q < 3; q++) { const p = P(u, 0.72 + q * 0.07, 0.24, E.in3); if (p > 0) { ctx.fillStyle = nx[2]; ctx.fillRect(0, (q * H) / 3, W * p, H / 3 + 1); } }
    const wx = CX + (0.5 - u) * 90 * (i % 2 ? 1 : -1), sz = w.length > 5 ? 400 : 470; type(w, { b: u, in: 0, out: 0.8, size: sz, x: wx, y: 460, mode: 'slam' });
    const M = xf({ x: CX * 0 + (i % 2 ? 230 : -230), y: 262 + P(u, 0.75, 0.25, E.in3) * 700 + (1 - P(u, -0.02, 0.2, E.outX)) * 120, z: 40, s: 1.28, rx: 0.82, rz: (i % 2 ? 0.34 : -0.34) + u * 0.06 * (i % 2 ? -1 : 1), ry: 0 });
    keycap(M, 0, 0, 250, k, u < 0.02 ? 1 : pressAt(u, 0), c);
    const e = stopAt(w, sz, wx, 460); dot(e.x, e.y - Math.abs(Math.sin(clamp(u / 0.75) * Math.PI)) * 260, e.r * (1 - P(u, 0.78, 0.2, E.in3)), C.gold, ...land(u, 0.75));
    return;
  }
  // Ctrl K: the palette
  brandBg(); type('Everything else: Ctrl K', { b, in: 46, out: 47.5, size: 104, x: CX, y: 190, stag: 0.012 }); const t = b - 46, out = P(b, 47.6, 0.4, E.in3), inn = spring(b, 46, 1.2, 5);
  const M = xf({ x: 0, y: lerp(600, 60, inn), z: lerp(-400, 480, inn) - out * 1500, rx: lerp(-0.9, 0.12, inn), ry: 0.14 * Math.cos(t * 1.4), rz: out * 0.5 });
  GL.quad(paletteTex(), M, -430, -210, 0, 1 - out);
  const q = 'snooze'.slice(0, Math.floor(clamp((t - 0.25) / 0.7) * 6)); GL.quad(tex('pq' + q, 600, 60, (g) => { txt(g, q || 'Type a command', 0, 42, 30, q ? T.dark.ink : T.dark['ink-subtle'], 480); }, 1.6, 3), M, -352, -193, 4, 1 - out);
  const sel = Math.min(2, Math.floor(clamp(t - 0.9, 0, 9) / 0.25)); [['clock', 'Snooze until tomorrow, 8:00', 'S'], ['clock', 'Snooze until Monday', ''], ['inbox', 'Open Snoozed', '']].forEach(([ic, s, key], n) => { const p = P(b, 46.3 + n * 0.1, 0.5); GL.quad(palRowTex(ic, s, key, n === (t < 0.9 ? 0 : [1, 2, 0][sel])), M, -410, -96 + n * 78, 14 + (1 - p) * 300, p * (1 - out)); });
  GL.flush(); dot(CX, CY, 60 * P(b, 47.7, 0.3, E.outX), C.gold);
}

// ---------------------------------------------------------------- 48-56: not now
const SKY = [[48, '#3A3C8F', '#F2836B'], [49.4, '#23265F', '#B4507E'], [50.4, '#0C0E2A', '#252A63'], [52, '#0F1233', '#323878'], [53, '#3C418F', '#F28C78'], [54.4, '#7F9BFF', '#FFDDA6'], [57, '#7F9BFF', '#FFDDA6']];
function sky(b) { let i = 0; while (i < SKY.length - 2 && b > SKY[i + 1][0]) i++; const u = E.io3(clamp((b - SKY[i][0]) / (SKY[i + 1][0] - SKY[i][0]))); return [mix(SKY[i][1], SKY[i + 1][1], u), mix(SKY[i][2], SKY[i + 1][2], u)]; }
function sSnooze(b) {
  const [t0, t1] = sky(b); fillBg(grad(0, 0, 0, H, t0, mix(t0, t1, 0.5), t1)); const night = clamp(P(b, 49.4, 1, E.lin) - P(b, 52.2, 0.9, E.lin));
  for (let i = 0; i < 90; i++) { ctx.fillStyle = rgba(C.white, night * (0.25 + 0.6 * Math.abs(Math.sin(b * 1.3 + i)))); const r = 1.4 + 2.2 * rand(i + 5); ctx.beginPath(); ctx.arc((rand(i) * 2100 - b * 26 + 1500) % 2000, rand(i + 300) * 620, r, 0, TAU); ctx.fill(); }
  // the dot is the sun: sets on the right, rises on the left
  const set = P(b, 48.3, 2, E.io3), rise = P(b, 52, 2.2, E.io3); let sx, sy, sr = 105 * P(b, 47.9, 0.7, E.back);
  if (b < 51) { const a = lerp(-Math.PI / 2, 0.42, set); sx = CX + Math.cos(a) * 760; sy = 860 + Math.sin(a) * 560; } else { const a = lerp(Math.PI + 0.42, Math.PI * 1.29, rise); sx = CX + Math.cos(a) * 1180; sy = 860 + Math.sin(a) * 690; }
  if (b < 48.4) sy = lerp(CY, sy, P(b, 48, 0.4, E.out3)); glow(sx, sy, 760, C.gold, 0.55 * (1 - night * 0.7)); dot(sx, sy, sr);
  // the clock
  const mor = P(b, 53.3, 0.5, E.io3), fg = mix(C.white, '#20244F', mor); const hrs = lerp(18, 32, P(b, 49.9, 4, E.io3)), hh = Math.floor(hrs) % 24, mm = Math.floor(frac(hrs) * 60), ca = P(b, 49.7, 0.4, E.out3) * (1 - P(b, 55.5, 0.3, E.in3));
  ctx.save(); ctx.globalAlpha = ca; const cs = 330 * (1 + 0.05 * hit(b, [54], 4)), cy = 520; setFont(ctx, cs, 760); ctx.fillStyle = fg; const digs = `${String(hh).padStart(2, '0')}:${String(b >= 53.9 ? 0 : Math.floor(mm / 5) * 5).padStart(2, '0')}`; [...digs].forEach((ch, i) => { ctx.textAlign = 'center'; ctx.fillText(ch, CX + [-1.03, -0.44, 0, 0.44, 1.03][i] * cs, cy); }); ctx.restore();
  type('Tomorrow', { b, in: 53.6, out: 55.5, size: 80, x: CX, y: 220, wt: 700, color: fg });
  // skyline of bars, two depths
  [[34, 0.5, 90, 0.35, 46], [22, 1, 150, 0.7, 92]].forEach(([n, sp, w, dk, stepY], L) => { for (let i = 0; i < n; i++) { const x = ((i * (w * 0.86) - (b - 48) * 42 * sp) % (n * w * 0.86) + n * w * 0.86) % (n * w * 0.86) - w, hB = 150 + 260 * rand(i + L * 50) * (L ? 1 : 1.35) + (L ? 0 : 130), up = spring(b, 48 + (i % 9) * 0.05, 0.9, 5), col = mix(mix(t0, t1, 0.4), '#0B0D24', dk * lerp(1, 0.72, mor)); bar({ x, y: H + 60 - (hB * up) / 2, w: w * 0.72, h: hB * up, fill: col }); if (night > 0) for (let k = 0; k < 3; k++) if (rand(i * 7 + k + L) > 0.45) dot(x, H + 60 - hB * up + 70 + k * stepY * 0.7, 6 + 3 * L, rgba(C.gold, night * 0.9)); } });
  // the mail goes down with the sun and comes back with it
  const down = P(b, 48.9, 1.1, E.in3), upm = spring(b, 53.9, 1.0, 4.6), y = b < 52 ? lerp(770, 1300, down) : lerp(1300, 770, upm), inn = spring(b, 48.05, 1.3, 5), s = 1.5 * (b < 52 ? inn : 1);
  if (b < 50.1 || b > 53.85) { ctx.save(); ctx.translate(CX, y); ctx.rotate(b < 52 ? down * 0.16 : (1 - upm) * -0.2); blit(rowTex(0, 'light', { card: 1, w: 900 }), -450 * s, -28 * s, s, clamp(s)); ctx.restore(); }
  type('Not now', { b, in: 48.2, out: 49.3, size: 230, x: CX, y: 610 }); type('Snooze it, or send it later.', { b, in: 54.3, out: 55.5, size: 54, x: CX, y: 646, wt: 650, stag: 0.012, color: fg });
}

// ---------------------------------------------------------------- 56-64: three bars, three answers
const GREEN = '#137A50', BTN = [{ s: 'Accept', x: CX - 480 }, { s: 'Maybe', x: CX }, { s: 'Decline', x: CX + 480 }];
const CONF = [...Array(110)].map((_, i) => { const a = rand(i) * TAU, v = 700 + 1900 * rand(i + 200); return { vx: Math.cos(a) * v * 1.25, vy: Math.sin(a) * v - 700, w: 16 + 16 * rand(i + 9), h: 70 + 130 * rand(i + 70), s: (rand(i + 33) - 0.5) * 9, c: [C.white, C.gold, C.personal, C.work, C.old, '#F0A0C8'][i % 6], a }; });
function sInvite(b) {
  if (b < 60.0) {
    fillBg(GREEN); if (b < 56.6) { fillBg(C.gold); flood(b, 56, 240, 320, () => fillBg(GREEN), 0.5); }
    const [sx, sy] = shake(b, [56], 18); ctx.save(); ctx.translate(sx, sy); type('You in?', { b, in: 56, out: 57, size: 420, x: CX, y: 660, mode: 'slam' }); ctx.restore();
    const inn = spring(b, 57, 0.9, 3.6), M = xf({ y: lerp(-1200, -150, inn), z: 330, rx: (1 - inn) * 1.3 + 0.06 * Math.sin(b * 2.1), ry: -0.22 + (b - 57) * 0.13, rz: 0.03 * Math.sin(b * 3) }); if (b > 56.95) { GL.quad(inviteTex(), M, -450, -165, 0, 1, 1); GL.flush(); }
    const cur = cursor(b);
    BTN.forEach((o, i) => { const at = 57 + i * 0.5, up = spring(b, at, 1.2, 5); if (b < at) return; const near = clamp(1 - Math.hypot(cur.x - o.x, cur.y - 850) / 260), no = i === 2 ? near * Math.sin(b * 34) * 16 : 0, press = i === 0 ? P(b, 59.86, 0.14, E.in3) : 0; const k = 1 + near * 0.07 - press * 0.16, hh = lerp(620, 150, clamp(up, 0, 1.1)), y = lerp(H + 420, 850, up);
      ctx.save(); ctx.translate(o.x + no, y); ctx.scale(k, k); ctx.rotate(i === 2 ? near * 0.05 : 0); ctx.shadowColor = 'rgba(0,30,20,.35)'; ctx.shadowBlur = 40 * SCALE; ctx.shadowOffsetY = 16 * SCALE; bar({ x: 0, y: 0, w: lerp(110, 420, clamp(up, 0, 1.1)), h: hh, fill: i ? C.white : C.indigo }); ctx.shadowColor = 'transparent'; ctx.globalAlpha = clamp((b - at - 0.15) * 5); ctx.textAlign = 'center'; setFont(ctx, 60, 700); ctx.fillStyle = i ? T.light.ink : C.white; ctx.fillText(o.s, 0, 20); ctx.restore(); });
    if (b > 57.4) dot(cur.x, cur.y, 34 * (1 - 0.3 * P(b, 59.8, 0.2, E.in3)), C.gold); return;
  }
  fillBg(GREEN); flood(b, 60, BTN[0].x, 850, brandBg, 0.5); const t = b - 60, suck = P(b, 63.1, 0.85, E.in3);
  const conf = (front) => CONF.forEach((c, i) => { if ((i % 3 === 0) !== front) return; const d = 1 - Math.exp(-t * 1.5); const o0 = E.out3(clamp(t / 0.5)); let x = lerp(BTN[0].x, CX, o0) + (c.vx * d) / 1.35, y = lerp(850, 560, o0) + (c.vy * d) / 1.35 + 95 * t * t; x = lerp(x, CX, suck); y = lerp(y, CY, suck); bar({ x, y, w: c.w * (front ? 1.7 : 1) * (1 - suck * 0.7), h: c.h * (front ? 1.7 : 1) * P(b, 60, 0.3) * Math.max(0.15, Math.abs(Math.cos(t * c.s * 0.8 + i))) * (1 - suck * 0.7), rot: c.a + t * c.s, fill: c.c }); });
  conf(false);
  // a tick made of two bars, underlined by the third
  const a1 = spring(b, 60.05, 1.3, 4.5), a2 = spring(b, 60.3, 1.3, 4.5), sc = 1 - suck, ty = 400, mv = Math.PI / 4; ctx.save(); ctx.translate(CX, ty); ctx.scale(sc, sc); ctx.rotate(0.06 * Math.sin(b * 2));
  bar({ x: -92, y: 42, w: 62, h: 210 * a1, rot: -mv }); bar({ x: 66, y: -14, w: 62, h: 370 * a2, rot: mv }); ctx.restore();
  type("You're in", { b, in: 60.75, out: 63, size: 270, x: CX - 12, y: 850 }); const e = stopAt("You're in", 270, CX - 12, 850); const d = b < 62.5 ? hop(b, { x: BTN[0].x + 150, y: 850, r: 24 }, e, 60, 1.5, 700) : e;
  conf(true); if (b < 63.2) dot(d.x, d.y, d.r, C.gold, ...land(b, 61.5)); else dot(lerp(e.x, CX, suck), lerp(e.y, CY, suck), lerp(e.r, 50, suck));
}
function cursor(b) { const K = [[57.3, 2000, 300], [58.45, BTN[2].x + 170, 800], [58.9, BTN[2].x + 150, 860], [59.25, BTN[1].x + 160, 800], [59.45, BTN[1].x + 140, 850], [59.85, BTN[0].x + 170, 760], [60, BTN[0].x + 150, 850]]; let i = 0; while (i < K.length - 2 && b > K[i + 1][0]) i++; const u = E.io3(clamp((b - K[i][0]) / (K[i + 1][0] - K[i][0]))); return { x: lerp(K[i][1], K[i + 1][1], u), y: lerp(K[i][2], K[i + 1][2], u) }; }

// ---------------------------------------------------------------- 64-72: the dot is a light switch
const FLIPS = [64, 66, 68, 69, 70, 71];
function sSwitch(b) {
  const TX = 330, TY = 800, TW = 340, TH = 160, n = Math.max(0, FLIPS.filter((f) => b >= f).length - 1), at = FLIPS[n], dark = n % 2 === 0, knob = (d) => TX + (d ? -1 : 1) * (TW / 2 - TH / 2);
  const kx = lerp(knob(!dark), knob(dark), P(b, at - 0.12, 0.3, E.ioX)), out = P(b, 71.72, 0.3, E.in3), inn = spring(b, 64, 0.8, 4);
  const M = xf({ x: 400 + out * 1700, y: 30, z: lerp(-1500, 40, inn), ry: -0.4 + 0.24 * Math.sin((b - 64) * 0.95) + (1 - inn) * 0.9, rx: 0.1 + 0.07 * Math.sin(b * 1.3), rz: 0.02 + 0.02 * Math.sin(b * 0.9) });
  const paint = (d) => {
    const th = d ? 'dark' : 'light'; fillBg(d ? '#0D0E16' : C.paper); glow(W * 0.72, H * 0.45, 1300, d ? C.indigo : '#B9C4FF', d ? 0.55 : 0.75); glow(W, H, 900, '#C3A4F0', d ? 0.25 : 0.4);
    GL.quad(readerTex(th), M, WX(0), WY(0), 0, 1, 1); GL.flush();
    ctx.save(); ctx.translate(-out * 1200, 0); type(d ? 'Night' : 'Day', { b, in: b < 64.5 ? 64 : -9, size: 270, x: 96, y: 400, align: 'left', color: d ? C.white : T.light.ink }); setFont(ctx, 52, 620); ctx.fillStyle = d ? T.dark['ink-muted'] : T.light['ink-muted']; ctx.globalAlpha *= P(b, 66, 0.4, E.lin); ctx.fillText('Even the newsletters.', 104, 520); ctx.restore();
    ctx.save(); ctx.translate(-out * 1200, 0); bar({ x: TX - 60, y: TY - 80, w: TW * P(b, 64, 0.4, E.back), h: TH, fill: d ? '#2B3052' : C.indigo }); ctx.restore();
  };
  const p = P(b, at, 0.42, E.out3); if (p < 1 && b >= 64) { if (at > 64) paint(!dark); else brandBg(); withClipCircle(kx - 60, TY - 80, p * 2200, () => paint(dark)); if (at > 64 || b > 64.1) ring(kx - 60, TY - 80, p * 2200, 24 * (1 - p), C.gold); } else paint(dark);
  const jx = kx - 60, k0 = P(b, 64, 0.35, E.outX); dot(lerp(CX, jx, k0) - out * 1200, lerp(CY, TY - 80, k0), 58 + 10 * hit(b, FLIPS, 6), C.gold);
}

// ---------------------------------------------------------------- 72-80: three bars, three devices
const DEV = [{ s: 'Windows', x: -560, y: -60, z: -120, w: WIN_W, h: WIN_H, k: 0.6, th: 'dark' }, { s: 'Web', x: 190, y: -95, z: -330, w: WIN_W, h: WIN_H + 60, k: 0.6, th: 'light' }, { s: 'Android', x: 640, y: -60, z: 90, w: PH_W + 22, h: PH_H + 22, k: 0.84, th: 'light' }];
function sDevices(b) {
  brandBg(); const back = P(b, 79.15, 0.75, E.ioX), M = xf({ rx: 0.05, ry: 0.2 - 0.066 * (b - 72) + back * 0.24, y: 20 + lerp(40, 0, P(b, 72, 1)), z: lerp(200, 0, P(b, 72, 3)) });
  const fin = 76, row0 = (at) => (i) => (i ? {} : { dx: P(b, at, 0.35, E.in3) * 900, a: 1 - P(b, at + 0.12, 0.25, E.lin) }), gap = (at) => P(b, at + 0.3, 0.4, E.ioX);
  [1, 0, 2].forEach((i) => {
    const d = DEV[i], at = 72 + HOOK[i], g = clamp(spring(b, at, 0.9, 4.6), 0, 1.12) * (1 - back), up = P(b, 71.95 + i * 0.05, 0.35, E.back);
    const col = [-190, 0, 190][i], v = { x: lerp(col, d.x, g), y: lerp([10, -15, 25][i], d.y, g), z: lerp(0, d.z, g), w: lerp(100, d.w * d.k, g), h: lerp([460, 400, 520][i] * up, d.h * d.k, g), r: lerp(50, i === 2 ? 52 : 11, g) };
    const L = xf({ x: v.x, y: v.y - 22 * kickEnv(b - i * 0.25, 4) * g, z: v.z, ry: [0.1, -0.12, -0.2][i] * g, rz: [0, 0, 0.03][i] * g }, M), s = xf({ s: d.k }, L), a = P(b, at + 0.22, 0.3, E.lin) * (1 - P(b, 79.1, 0.2, E.lin));
    if (a < 1) poly(L, rrPoly(0, 0, v.w, v.h, v.r), 0, rgba(C.white, i === 0 ? 0.9 : 1));
    if (a > 0) {
      const doneAt = [76.5, 76.85, 76][i];
      if (i < 2) { appWindow(s, { th: d.th, layers: 0.15, app: 1, row: row0(doneAt), gap: gap(doneAt), count: 13 > MAILS.length ? MAILS.length : 13 }); GL.quad(i ? browserTex(d.th) : winbarTex(d.th), s, WX(0), WY(i ? -58 : -40), 2); }
      else { GL.quad(phoneTex('light'), s, -PH_W / 2, -PH_H / 2, 0); const gp = gap(doneAt); for (let r = 0; r < 8; r++) { const q = row0(doneAt)(r), y = -PH_H / 2 + 146 + (r - (r ? gp : 0)) * 78; if (y < PH_H / 2 - 84) GL.quad(phoneRowTex(r, 'light'), s, -PH_W / 2 + 8 + (q.dx ? q.dx * 0.42 : 0), y, 2, q.a ?? 1); } GL.quad(fabTex('light'), s, PH_W / 2 - 150, PH_H / 2 - 82, 10); }
      GL.flush(a);
      if (i === 2 && b > 75.6 && b < 77.4) { const t = P(b, 75.98, 0.4, E.in3), p = project(s(-120 + t * 260, -PH_H / 2 + 184, 12)); dot(p[0], p[1], 26 * P(b, 75.6, 0.3, E.back) * (1 - P(b, 76.5, 0.2, E.lin)), C.gold); }
      const u = (b - doneAt - 0.02) / 0.9; if (u > 0 && u < 1) { const p = project(s(i === 2 ? 0 : 120, i === 2 ? -200 : -170, 10)); ring(p[0], p[1], 40 + 420 * E.out3(u), 18 * (1 - u), C.gold, 1 - u); }
    }
  });
  const xs = [400, 1080, 1590]; DEV.forEach((d, i) => type(d.s, { b, in: 72 + HOOK[i], out: 75.4 + i * 0.07, size: 112, x: xs[i], y: 1004 }));
  type('Done here.', { b, in: 76, out: 78.9, size: 118, x: 760, y: 1004, align: 'right' }); type('Done everywhere.', { b, in: 77, out: 78.9, size: 118, x: 800, y: 1004, align: 'left', color: C.gold });
}

// ---------------------------------------------------------------- 80-88: your server
function sServer(b) {
  fillBg('#0E0F17'); const [sx, sy] = shake(b, [80, 81, 82], 24), zoom = P(b, 85.9, 1.1, E.in3); glow(1350, 560, 1100, C.violet, 0.28 + 0.12 * hit(b, [80, 81, 82, 84, 85, 86], 4));
  if (b >= 87) { fillBg('#000000'); dot(CX, CY, 20 + 6 * Math.sin((b - 87) * TAU), C.gold); return; }
  const M = xf({ x: lerp(420, 0, zoom) + sx, y: lerp(70, 0, zoom) + sy, z: -100 + zoom * 1720, rx: -0.34, ry: -0.66 + (b - 80) * 0.115, rz: 0 });
  const G = (x, y, z) => M(x + zoom * 395, y - zoom * 200, z);
  glowFloor(G);
  [80, 81, 82].forEach((at, i) => {
    const fall = P(b, at - 0.28, 0.28, E.in3); if (b < at - 0.28) return; const sq = hit(b, [at], 8) * 0.2 + (i < 2 ? hit(b, [81, 82].slice(i), 9) * 0.08 : 0), y = 200 - i * 196 - (1 - fall) * 1300, c = [C.lilac, '#A9B6FF', '#C6CFFF'][i], h = 170 * (1 - sq);
    slabN(G, 0, y + (170 - h) / 2, 960, h, 52, 560, c, '#23264D', mix(c, '#3A3F86', 0.55), 46);
    for (let v = 0; v < 9; v++) poly(G, rrPoly(60 + v * 42, y, 16, 84, 8), 1, rgba('#23264D', 0.55));
    const on = b > at + 0.4 ? 0.55 + 0.45 * Math.abs(Math.sin(b * 6 + i * 2)) : 0.2; poly(G, rrPoly(-395, y, 46, 46, 23), 2, b > 83 ? mix('#4A4F86', C.gold, i === 0 ? 1 : on) : '#4A4F86'); poly(G, rrPoly(-320, y, 26, 26, 13), 2, rgba('#23264D', 0.6)); poly(G, rrPoly(-276, y, 26, 26, 13), 2, rgba('#23264D', 0.6));
  });
  const led = project(G(-395, 200, 2)); if (b > 83) { glow(led[0], led[1], 260 / led[2], C.gold, 0.7 * hit(b, [83, 84, 85, 86], 1.2)); const u = clamp((b - 83) / 1); ring(led[0], led[1], (30 + 260 * E.out3(u)) / led[2], 14 * (1 - u), C.gold, 1 - u); }
  const x = 104; [['Your server.', 80], ['Your rules.', 81], ['Your mail.', 82]].forEach(([s, at], i) => type(s, { b, in: at, out: 85.75 + i * 0.05, size: 138, x, y: 380 + i * 158, align: 'left', color: i === 2 ? C.gold : C.white, stag: 0.02 }));
  const cmd = 'docker compose up -d', nCh = Math.floor(clamp((b - 83.6) / 1.5) * cmd.length); if (b > 83.4) { ctx.save(); ctx.globalAlpha = P(b, 83.4, 0.2, E.lin) * (1 - P(b, 85.8, 0.25, E.lin)); setFont(ctx, 40, 500, F.m, 0); ctx.fillStyle = C.lilac; ctx.fillText('$', x + 6, 850); ctx.fillStyle = C.white; ctx.fillText(cmd.slice(0, nCh), x + 54, 850); ctx.fillStyle = C.gold; ctx.fillRect(x + 58 + ctx.measureText(cmd.slice(0, nCh)).width, 818, 20, 40); ctx.restore(); }
}
function slabN(M, x, y, w, h, r, depth, face, s0, s1, n) { const pts = rrPoly(x, y, w, h, r); for (let i = 0; i < n; i++) poly(M, pts, (-depth * (n - i)) / n, mix(s0, s1, i / n)); poly(M, pts, 0, face); }
function glowFloor(G) { for (let i = 0; i < 5; i++) poly((x, y, z) => G(x, 300, y - 280), rrPoly(0, 0, 1040 + i * 130, 640 + i * 130, 90 + i * 40), 0, 'rgba(0,0,0,.22)'); }

// ---------------------------------------------------------------- 88-104: everything the bars can be
const B3 = (f) => [0, 1, 2].map(f);
const POSE = [
  { bg: 'brand', word: 'mael', bars: markBars(CX - 20.9 * 17, CY - 17 * 17, 17, C.white, true), dot: markDot(CX - 20.9 * 17, CY - 17 * 17, 17) },
  { bg: '#1F7D8F', word: '482913', bars: B3((i) => ({ x: CX + (i - 1) * 380, y: CY, w: 320, h: 520, r: 140, fill: C.ink })), dot: { x: CX + 380, y: CY - 310, r: 32 }, tx: ['48', '29', '13'], big: 1 },
  { bg: '#1B8A5E', word: "You're in", bars: B3((i) => ({ x: CX + (i - 1) * 480, y: CY, w: 420, h: 150, fill: C.white })), dot: { x: CX - 480, y: CY, r: 40 }, tx: ['', 'Maybe', 'Decline'] },
  { bg: C.ink, word: 'Night, day', bars: B3((i) => ({ x: CX + (i - 1) * 420, y: CY, w: 330, h: 150, fill: [C.lilac, C.indigo, '#2B3052'][i] })), dot: { x: CX - 420 + 90, y: CY, r: 58 } },
  { bg: '#D4592A', word: 'Everywhere', bars: [{ x: CX - 430, y: CY, w: 760, h: 480, r: 26 }, { x: CX + 230, y: CY - 30, w: 440, h: 540, r: 26, fill: '#FFE3D4' }, { x: CX + 660, y: CY + 10, w: 270, h: 560, r: 54 }], dot: { x: CX + 660, y: CY + 230, r: 24 } },
  { bg: C.paper, word: 'Free at 13:00', bars: [{ x: CX - 560, y: CY, w: 300, h: 480, r: 34, fill: C.work }, { x: CX - 120, y: CY, w: 300, h: 480, r: 34, fill: C.personal }, { x: CX + 560, y: CY, w: 300, h: 480, r: 34, fill: C.old }], dot: { x: CX + 220, y: CY, r: 90 } },
  { bg: '#0E0F17', word: 'Your server', bars: B3((i) => ({ x: CX, y: CY + (i - 1) * 180, w: 980, h: 150, r: 40, fill: [C.lilac, '#A9B6FF', '#C6CFFF'][i] })), dot: { x: CX - 410, y: CY + 180, r: 26 } },
  { bg: 'brand', word: 'mael', bars: markBars(CX - 41 * 15.6, CY - 15 * 15.6, 15.6, C.white, true).map((m) => ({ ...m, rot: Math.PI })), dot: markDot(CX - 41 * 15.6, CY - 15 * 15.6, 15.6) },
];
const bgOf = (p) => (p.bg === 'brand' ? brandBg() : fillBg(p.bg));
function sMontage(b) {
  const i = clamp(Math.floor(b - 88), 0, 7), u = b - 88 - i, p = POSE[i], prev = POSE[Math.max(0, i - 1)], x0 = i ? prev.dot.x : CX, y0 = i ? prev.dot.y : CY;
  if (i) bgOf(prev); else fillBg('#000000'); flood(u, 0, x0, y0, () => bgOf(p), 0.4);
  const inkBg = p.bg === C.gold || p.bg === C.paper; ctx.save(); ctx.translate(CX, CY); ctx.rotate(-0.1); ctx.translate(-CX, -CY); setFont(ctx, 300, 800); ctx.fillStyle = rgba(inkBg ? C.ink : C.white, 0.09); const ww = measure(p.word + '  ', 300, 800); for (let r = -1; r < 5; r++) for (let k = -2; k < 7; k++) ctx.fillText(p.word, k * ww + ((b * 420 * (r % 2 ? 1 : -1)) % ww), 160 + r * 280); ctx.restore();
  const [sx, sy] = shake(u, [0], 14), z = 1 + 0.05 * hit(u, [0], 5); ctx.save(); ctx.translate(CX + sx, CY + sy); ctx.scale(z, z); ctx.translate(-CX, -CY);
  p.bars.forEach((t, n) => {
    const q = spring(u, n * 0.05, 1.15, 6.5), from = i ? { ...prev.bars[n], fill: prev.bars[n].fill || C.white } : { x: CX, y: CY, w: 30, h: 30, fill: C.gold }, to = { fill: C.white, ...t }; const o = mixBar(from, to, clamp(q, 0, 1.15)); o.w = Math.max(8, o.w); o.h = Math.max(8, o.h); bar(i === 0 || i === 7 ? dance(o, 0.16 * hookEnv(n, b)) : o);
    if (p.tx?.[n]) { ctx.save(); ctx.globalAlpha = P(u, 0.12, 0.15, E.lin) * (1 - P(u, 0.88, 0.1, E.lin)); ctx.textAlign = 'center'; setFont(ctx, p.big ? 170 : 60, 740); ctx.fillStyle = p.big ? C.white : T.light.ink; ctx.fillText(p.tx[n], t.x, t.y + (p.big ? 58 : 20)); ctx.restore(); }
  });
  const d = hop(u, i ? prev.dot : { x: CX, y: CY, r: 24 }, p.dot, 0, 0.3, 160); dot(d.x, d.y, d.r, p.dc || (inkBg && p.bg === C.paper ? GOLD_D : C.gold), ...land(u, 0.3)); ctx.restore();
}
function sFinale(b) {
  const look = b < 98 ? 0 : b < 100 ? 1 : b < 102 ? 2 : 3; [brandBg, () => fillBg(C.ink), () => fillBg(C.paper), brandBg][look](); const inkFg = look === 2, fg = inkFg ? T.light.ink : C.white;
  const N0 = 24, step = W / N0, suck = P(b, 103.2, 0.75, E.in3); for (let i = 0; i < N0; i++) { const r = rand(i * 5.1), lv = (0.2 + 0.3 * r + 0.42 * hookEnv(i % 3, b, 3) + 0.22 * kickEnv(b, 4) * (0.4 + r)) * P(b, 96 + Math.abs(i - 11.5) * 0.025, 0.4, E.back) * (1 - suck), h = H * 0.86 * lv; const c = [[C.white, 0.16], [C.indigo, 0.75], [C.indigo, 0.2], [C.white, 0.16]][look]; bar({ x: (i + 0.5) * step, y: H + 30 - h / 2, w: step * 0.62, h, fill: c[0], a: c[1] }); bar({ x: (i + 0.5) * step, y: -30 + h * 0.28, w: step * 0.62, h: h * 0.56, fill: c[0], a: c[1] * 0.6 }); }
  const s = 15.6 * (1 + 0.045 * kickEnv(b, 5)) * (1 - suck), ox = CX - 41 * s, oy = CY - 15 * s;
  markBars(ox, oy, s, fg).forEach((m, i) => bar(dance(m, 0.24 * hookEnv(i, b, 3.4))));
  ctx.save(); ctx.beginPath(); ctx.rect(ox, oy - 12 * s, 90 * s, 43 * s); ctx.clip(); ctx.translate(ox, oy + (1 - P(b, 96, 0.5)) * 34 * s); ctx.scale(s, s); ctx.fillStyle = fg; ctx.fill(LOGO); ctx.restore();
  const d = markDot(ox, oy, s), j = hookEnv(3, b, 3.4), pop = b % 4 > 2.1 && b % 4 < 2.5 ? Math.sin(((b % 4) - 2.1) / 0.4 * Math.PI) : 0; if (j > 0.05 && b % 4 >= 2.5) ring(d.x, d.y, d.r + (1 - j) * 330, 16 * j, inkFg ? GOLD_D : C.gold, j); dot(d.x, d.y - pop * 130, Math.max(d.r * (1 + 0.35 * j), 22 * suck), inkFg ? GOLD_D : C.gold);
}

// ---------------------------------------------------------------- 104-112: sonic logo
function sEnd(b) {
  fillBg(C.ink); const s = 11.5, ox = CX - 41 * s, oy = 300, [sx, sy] = shake(b, [104, 104.75, 105.5], 14); glow(CX, 470, 1000, C.indigo, 0.42 * P(b, 104, 1) + 0.12 * hit(b, [104, 104.75, 105.5, 106.5], 3)); const push = 1 + 0.045 * P(b, 104, 8, E.lin); ctx.save(); ctx.translate(CX + sx, CY + sy); ctx.scale(push, push); ctx.translate(-CX, -CY);
  // until the text arrives the mark stands alone in the centre
  const mv = P(b, 106.45, 0.6, E.ioX), dx = (1 - mv) * (41 - 20.9) * s, dy = (1 - mv) * 90;
  markBars(ox + dx, oy + dy, s).forEach((m, i) => { const at = 104 + HOOK[i], f = P(b, at - 0.22, 0.22, E.in3); if (b < at - 0.22) return; const k = hit(b, [at], 6); m.y -= (1 - f) * 900; bar({ ...dance(m, -0.16 * k + (b > 107 ? 0.05 * Math.sin((b - 107) * 2.4 + i * 1.3) * P(b, 107, 1) : 0)), w: m.w * (1 + 0.3 * k) }); });
  ctx.save(); ctx.beginPath(); ctx.rect(ox, oy - 12 * s, 90 * s, 42.8 * s); ctx.clip(); ctx.translate(ox, oy + (1 - P(b, 106.55, 0.6)) * 34 * s); ctx.scale(s, s); ctx.fillStyle = C.white; ctx.fill(LOGO); ctx.restore();
  const md = markDot(ox + dx, oy + dy, s), pr = hit(b, [106.5, 110], 3); if (b > 105.7) { const d = b < 106.5 ? hop(b, { x: CX + 700, y: -40, r: md.r }, md, 105.7, 0.8, 90) : md; dot(d.x, d.y, d.r * (1 + 0.18 * pr), C.gold, ...land(b, 106.5)); [106.5, 110].forEach((q) => { const u = (b - q) / 1.5; if (u > 0 && u < 1) ring(md.x, md.y, md.r + 300 * E.out3(u), 10 * (1 - u), C.gold, 1 - u); }); }
  type('Every inbox. One place. Your server.', { b, in: 107, size: 58, x: CX, y: 800, wt: 650, stag: 0.012 });
  type('Free and open source for Windows, Android and the web', { b, in: 107.6, size: 34, x: CX, y: 868, wt: 450, fam: F.u, color: T.dark['ink-muted'], stag: 0.006 });
  type('github.com/fmgoliveira/mael', { b, in: 108.1, size: 34, x: CX, y: 956, wt: 600, fam: F.u, color: C.lilac, stag: 0.008 }); ctx.restore();
}

// ---------------------------------------------------------------- timeline
// [film beat, scene, the scene's own first beat]
const CUTS = [[0, sNoise, 0], [16, sLogo, 16], [24, (b) => { sWindow(b); if (b > 31.35) sSort(b); }, 24], [32, sSort, 32], [40, sCleanup, 0], [48, sCode, 0], [56, sKeys, 40], [64, sSnooze, 48], [72, sInvite, 56], [80, sFree, 0],
  [88, sWait, 0], [96, sSwitch, 64], [104, sDevices, 72], [112, sWidgets, 0], [120, sServer, 80], [128, sMontage, 88], [136, sFinale, 96], [144, sEnd, 104]];
const PUMP = [[16, 64], [72, 90], [94, 127], [128, 144]];
function draw(b) {
  const pump = PUMP.some(([p, q]) => b >= p && b < q) ? 1 + 0.009 * kickEnv(b, 6) : 1; ctx.translate(CX, CY); ctx.scale(pump, pump); ctx.translate(-CX, -CY);
  const [at, scene, from] = CUTS.findLast((c) => b >= c[0]); scene(b - at + from);
}
/** Renders beat b into the output canvas, averaging `sub` exposures over `shutter` of a frame. */
let out, octx, work;
function setup(scale) { SCALE = scale; out = document.getElementById('out'); work = document.createElement('canvas'); for (const c of [out, work]) { c.width = W * scale; c.height = H * scale; } octx = out.getContext('2d', { alpha: false }); ctx = work.getContext('2d', { alpha: false }); }
const probe = document.createElement('canvas'); probe.width = 192; probe.height = 108; const pctx = probe.getContext('2d', { willReadFrequently: true });
const thumb = () => { pctx.drawImage(work, 0, 0, 192, 108); return pctx.getImageData(0, 0, 192, 108).data; };
function expose(t) { ctx.setTransform(SCALE, 0, 0, SCALE, 0, 0); ctx.globalAlpha = 1; ctx.textAlign = 'left'; ctx.shadowColor = 'transparent'; draw((Math.min(t, DURATION - 1e-4) * BPM) / 60); }
function render(t, fps = 60, sub = 1, shutter = 0.6) {
  const at = (i) => t + (i / sub) * (shutter / fps), put = (i) => { octx.globalAlpha = 1 / (i + 1); octx.drawImage(work, 0, 0); };
  expose(t); put(0); if (sub < 2) return;
  // near-still frames need no blur: compare the first and last exposure before paying for the rest
  const p = thumb(); expose(at(sub - 1)); const q = thumb(); let peak = 0; for (let i = 0; i < p.length; i++) peak = Math.max(peak, Math.abs(p[i] - q[i])); put(1);
  if (peak > 5) for (let i = 1; i < sub - 1; i++) { expose(at(i)); put(i + 1); }
}
window.READY = (async () => { await Promise.all([400, 600, 800].flatMap((w) => [document.fonts.load(`${w} 40px Bricolage`), document.fonts.load(`${w} 40px Inter`)])); return true; })();
