/*
 * Short 4, "The race": a login code, the old way above and with Mael below, on one clock. Mael is done in two taps (the
 * code chip, CodeChip.svelte) and finds a hobby while the other half suffers. 38 beats at 136 BPM.
 */
const BPM = 136, BEATS = 38, DURATION = (BEATS * 60) / BPM;
const GO = 3, COPY = 5, PASTE = 6, INN = 7, FAIL = 19.5, WIN = 21.5, CLICK = 25, OUT = 28;
const STEPS = [[3, 'Open your mail'], [4.5, 'Wrong|account'], [6, 'Other|account'], [7.5, 'Refresh'], [8.5, 'Refresh'], [9.5, 'REFRESH'], [10.5, 'Check spam'], [12, 'Found it!'], [13.25, '48… 29…|what was it?'], [15, 'Back to|the mail'], [16.25, 'Back to|the login'], [17.5, '']].map(([t, s]) => ({ t, s: s.split('|') }));
const IDLE = [[9, 'Made a coffee', 'cup'], [13, 'Grew a plant', 'plant'], [17, 'Took a nap', 'nap']];
/** Six boxes of a login form; n filled, k shakes. */
function slots(code, n, y, c, ink, k = 0) { for (let i = 0; i < 6; i++) { const p = P(n, i, 1, E.back), x = CX + (i - 2.5) * 142 + k; solid({ x, y, w: 122, h: 158, r: 30, fill: '#fff' }, 12); if (n > i) { ctx.save(); ctx.translate(x, y); ctx.scale(p, p); ctx.textAlign = 'center'; setFont(ctx, 112, 800); ctx.fillStyle = ink; ctx.fillText(code[i], -2, 39); ctx.restore(); } } }
const noteTex = () => tex('note', 920, 300, (g, w, h) => { const k = T.light; face(g, w, h, 44); avatar(g, 'Harbor', 82, 84, 42, AV[0]); txt(g, 'Harbor Bank', 148, 74, 45, k.ink, 680); txt(g, 'Your sign-in code', 148, 122, 37, k['ink-muted']); txt(g, 'now', w - 44, 74, 34, k['ink-subtle'], 430, { align: 'right' }); g.fillStyle = k['accent-soft']; rr(g, 148, 162, 500, 100, 50); g.fill(); icon(g, 'copy', 184, 190, 44, k['accent-ink'], 2); txt(g, 'Copy 482913', 248, 228, 49, k['accent-ink'], 660); }, 1.6, 90);
const clock = (t, c, y, right) => { ctx.save(); const s = t.toFixed(1) + ' s', w = 250; solid({ x: 60 + w / 2, y, w, h: 88, fill: c }, 10); ctx.textAlign = 'center'; setFont(ctx, 54, 780); ctx.fillStyle = C.ink; ctx.fillText(s, 60 + w / 2, y + 19); ctx.textAlign = 'left'; setFont(ctx, 54, 740); ctx.fillStyle = C.white; ctx.fillText(right, 340, y + 19); ctx.restore(); };
function hobby(kind, b, y) {
  const p = spring(b, 0, 1, 5), o = P(b, 3.6, 0.4, E.in3); ctx.save(); ctx.translate(CX, y + 90); ctx.scale(p * (1 - o), p * (1 - o)); const B3 = [0, 1, 2];
  if (kind === 'cup') { ctx.strokeStyle = C.white; ctx.lineWidth = 34; ctx.beginPath(); ctx.arc(150, 50, 62, 0, TAU); ctx.stroke(); bar({ x: 0, y: 50, w: 290, h: 230, r: 60 }); bar({ x: 0, y: 190, w: 420, h: 34 }); B3.forEach((i) => bar({ x: (i - 1) * 80 + Math.sin(b * 3 + i) * 12, y: -130 - 12 * Math.sin(b * 4 + i * 2), w: 34, h: 90 + 34 * Math.sin(b * 3 + i * 1.7), a: 0.55 + 0.15 * i })); }
  else if (kind === 'plant') { bar({ x: 0, y: 130, w: 250, h: 160, r: 44, fill: RUST }); bar({ x: 0, y: 56, w: 300, h: 56, r: 26, fill: '#E98358' }); B3.forEach((i) => { const g = P(b, 0.4 + i * 0.5, 0.9, E.back), a = (i - 1) * 0.62 + Math.sin(b * 2 + i) * 0.05; ctx.save(); ctx.translate((i - 1) * 24, 36); ctx.rotate(a); bar({ x: 0, y: -130 * g, w: 70, h: 260 * g, fill: ['#8FE0B4', '#FFFFFF', '#5DCB93'][i] }); ctx.restore(); }); }
  else { bar({ x: 0, y: 150, w: 640, h: 70, r: 35 }); bar({ x: -300, y: 90, w: 60, h: 250, r: 30 }); bar({ x: 60, y: 84 - 6 * Math.sin(b * 3), w: 500, h: 110 + 12 * Math.sin(b * 3), r: 50, fill: C.lilac }); B3.forEach((i) => { const u = frac(b * 0.45 + i / 3); ctx.globalAlpha = Math.sin(u * Math.PI); setFont(ctx, 70 + 60 * u, 800); ctx.fillStyle = C.white; ctx.fillText('z', -170 + u * 240, -10 - u * 170); }); }
  ctx.restore(); return { p, o };
}
function topHalf(b) {
  const i = STEPS.findLastIndex((s) => b >= s.t), s = STEPS[Math.max(0, i)], u = b - s.t, cols = [RUST, '#B23A48', '#8E2F6B']; ctx.save(); ctx.beginPath(); ctx.rect(0, 0, W, 960); ctx.clip();
  const base = b >= FAIL ? '#A3182D' : cols[Math.max(0, i) % 3]; fillBg(i > 0 && b < FAIL ? cols[(i - 1) % 3] : i < 0 ? RUST : base); if (i >= 0) { const p = P(b, b >= FAIL ? FAIL : s.t, 0.3, E.out3); if (p < 1 && i > 0) { ctx.fillStyle = base; ctx.fillRect(0, 0, W * p, 960); } else if (i) fillBg(base); }
  if (b < GO) type('Need that', { b, in: -2, out: 2.5, size: 200, x: CX, y: 700 }); else {
    clock(Math.min(b, FAIL) * 2.4 - GO * 2.4, C.white, 300, 'The old way'); const [sx, sy] = shake(b, STEPS.map((q) => q.t).concat(FAIL), 16); ctx.translate(sx, sy);
    if (s.s[0]) { const z = fit(s.s, 900, s.s.length > 1 ? 190 : 230), k = lerp(1.7, 1, P(u, 0, 0.3, E.outX)), spin = /refresh/i.test(s.s[0]); ctx.save(); ctx.translate(CX, spin ? 560 : 650); ctx.scale(k, k); ctx.rotate((rand(i) - 0.5) * 0.09); ctx.textAlign = 'center'; setFont(ctx, z, 800); ctx.fillStyle = C.white; ctx.globalAlpha = clamp(u / 0.08); s.s.forEach((l, n) => ctx.fillText(l, 0, (n - (s.s.length - 1) / 2) * z * 0.98 + z * 0.34)); ctx.restore(); if (spin) { ctx.strokeStyle = C.white; ctx.lineWidth = 26; ctx.lineCap = 'round'; ctx.beginPath(); const a = E.io3(clamp(u)) * TAU + b; ctx.arc(CX, 790, 66, a, a + 4.6); ctx.stroke(); } }
    else { const bad = b >= FAIL; slots('482931', clamp((b - 17.6) / 1.2) * 6.01, bad ? 560 : 630, C.white, bad ? '#A3182D' : C.ink, bad ? Math.sin(b * 40) * 30 * Math.exp(-(b - FAIL) * 2.5) : 0); type('Wrong code', { b, in: FAIL, out: 30, size: 170, x: CX, y: 830, mode: 'slam' }); }
  } ctx.restore();
}
function lowHalf(b) {
  ctx.save(); ctx.beginPath(); ctx.rect(0, 960, W, H); ctx.clip(); fillBg(TEAL); glow(CX, 1400, 900, '#7FE0EE', 0.3); if (b >= INN) flood(b, INN, CX, 1400, () => { fillBg(GREEN); pulse(b, C.white, 0.1); }, 0.5);
  if (b < GO) type('login code?', { b, in: -2, out: 2.6, size: 200, x: CX, y: 1260, color: C.gold }); else clock(Math.min(b, INN) * 0.8 - GO * 0.8, C.gold, 1070, 'With Mael');
  const inn = spring(b, 3.2, 1.1, 5), up = P(b, COPY + 0.35, 0.4, E.in3); if (b > 3.2 && up < 1) { const pr = hit(b, [COPY], 8); ctx.save(); ctx.translate(CX + (1 - inn) * 1100, 1340 - 0 * up); ctx.scale((1 - 0.05 * pr) * (1 - up), (1 - 0.05 * pr) * (1 - up)); blit(noteTex(), -460, -150); ctx.restore(); }
  if (b > COPY + 0.5 && b < 9) { const p = spring(b, COPY + 0.5, 1.2, 5), o = P(b, 8.6, 0.35, E.in3); ctx.save(); ctx.translate(0, (1 - p) * 700 + o * 900); slots('482913', clamp((b - PASTE) / 0.35) * 6.01, 1280, C.white, C.indigo); type('Signed in', { b, in: INN, size: 190, x: CX, y: 1540, mode: 'slam' }); ctx.restore(); }
  IDLE.forEach(([t, s, k], i) => { const e = IDLE[i + 1]?.[0] ?? WIN + 2; if (b < t || b >= e) return; hobby(k, e - t > 4.2 ? Math.min(b - t, 3.5) + (b - t) * 0.0001 : b - t, 1390); type(s, { b, in: t + 0.1, out: e - 0.45, size: 130, x: CX, y: 1245, stag: 0.015 }); });
  const chip = { x: 650, y: 1400, r: 34 }, sl = { x: 860, y: 1290, r: 34 }; if (b > 4.1 && b < 8) { const d = b < COPY ? hop(b, { x: 1150, y: 1100, r: 34 }, chip, 4.1, 0.9, 60) : b < PASTE ? hop(b, chip, sl, COPY, 1, 90) : sl; ball(d.x, d.y, d.r * (1 - P(b, 7, 0.4)), C.gold, land(b, b < PASTE ? COPY : PASTE)); [COPY, PASTE].forEach((t) => { const u = (b - t) / 0.7, q = t === COPY ? chip : sl; if (u > 0 && u < 1) ring(q.x, q.y, 30 + 360 * E.out3(u), 22 * (1 - u), C.gold, 1 - u); }); }
  ctx.restore();
}
function sWin(b) {
  fillBg(TEAL); glow(CX, 900, 1300, '#7FE0EE', 0.3 + 0.2 * hit(b, [CLICK], 3)); if (b >= CLICK) flood(b, CLICK, 640, 1010, () => { fillBg(C.indigo); pulse(b); }, 0.5); const off = P(b, 27.5, 0.45, E.in3);
  ['The code is', 'on the email'].forEach((s, i) => type(s, { b, in: WIN + 0.3 + i * 0.3, out: CLICK - 0.3, size: 158, x: CX, y: 420 + i * 155, stag: 0.018 })); type('Copied', { b, in: CLICK, out: 27.4, size: 300, x: CX - 20, y: 570, mode: 'slam' });
  const p = spring(b, WIN + 0.2, 1, 5), pr = hit(b, [CLICK], 7); ctx.save(); ctx.translate(CX + Math.sin(b * 1.4) * 8, 960 + (1 - p) * 1400 + off * 1400); ctx.rotate(0.02 * Math.sin(b * 1.9)); ctx.scale(1.07 - 0.06 * pr, 1.07 - 0.06 * pr); blit(noteTex(), -460, -150); ctx.restore();
  const c = { x: 800, y: 1050, r: 40 }, e = stopAt('Copied', 300, CX - 20, 570); if (b > 24) { const d = b < CLICK ? hop(b, { x: 1160, y: 700, r: 40 }, c, 24, 1, 120) : hop(b, c, e, CLICK + 0.1, 0.9, 260); ball(d.x, d.y, d.r * (1 - P(b, 27.3, 0.3)), C.gold, land(b, b < 25.9 ? CLICK : 26)); const u = (b - CLICK) / 0.9; if (u > 0 && u < 1) ring(c.x, c.y, 30 + 620 * E.out3(u), 26 * (1 - u), C.gold, 1 - u); }
}
function split(b) { topHalf(b); lowHalf(b); ctx.fillStyle = C.ink; ctx.fillRect(0, 952, W, 16);
  // starting lights: three, and go
  const o = P(b, GO + 0.2, 0.4, E.in3); if (b < GO + 0.6) { ctx.save(); ctx.translate(CX, 960); ctx.scale(1 - o, 1 - o); bar({ x: 0, y: 0, w: 520, h: 168, fill: C.ink }); [0, 1, 2].forEach((i) => { const on = b >= i, k = hit(b, [i, GO], 5); if (on) glow((i - 1) * 156, 0, 150, b >= GO ? C.green : C.gold, 0.6 * k); dot((i - 1) * 156, 0, 56 * (1 + 0.14 * k), b >= GO ? '#5DCB93' : on ? C.gold : '#3A3B44'); }); ctx.restore(); } }
function draw(b) {
  if (b >= OUT) { closing(b, OUT, () => split(0)); return; } const w = P(b, WIN, 0.45, E.ioX); if (w < 1) split(b);
  if (w > 0) { ctx.save(); ctx.beginPath(); ctx.rect(0, 960 * (1 - w), W, lerp(0, H, w)); ctx.clip(); sWin(b); ctx.restore(); }
}
