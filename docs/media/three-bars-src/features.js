/*
 * The 1.1 scenes: newsletter cleanup, one-time codes, free slots, pre-send checks and home-screen widgets.
 * Each scene counts its own beats from 0 to 8; the timeline in film.js places it. The mockups follow
 * Cleanup.svelte, CodeChip.svelte, AvailabilityPopover.svelte, PreSendDialog.svelte and Widgets.kt.
 */
const PLUM = '#C9407A', TEAL = '#1F7D8F', RUST = '#D4592A';
/** Three stripes of the next field chase the last beat before a cut. */
function stripes(b, at, paint) { for (let q = 0; q < 3; q++) { const p = P(b, at + q * 0.07, 0.26, E.in3); if (p > 0) { ctx.save(); ctx.beginPath(); ctx.rect(0, (q * H) / 3, W * p, H / 3 + 1); ctx.clip(); paint(); ctx.restore(); } } }
/** A raised card, the base of every floating mockup here. */
function sheet(g, w, h, r = 24, c = '#fff') { g.shadowColor = 'rgba(8,10,40,.34)'; g.shadowBlur = 70; g.shadowOffsetY = 30; g.fillStyle = c; rr(g, 0, 0, w, h, r); g.fill(); g.shadowColor = 'transparent'; }
/** A button; returns nothing, draws its label centred. */
function btn(g, s, x, y, w, h, kind, ic) {
  const k = T.light; if (kind === 'primary') { g.fillStyle = k.accent; rr(g, x, y, w, h, 10); g.fill(); } else if (kind === 'plain') { g.fillStyle = rgba(k.ink, 0.07); rr(g, x, y, w, h, 10); g.fill(); }
  if (ic) icon(g, ic, x + 16, y + h / 2 - 10, 20, k.ink); txt(g, s, x + w / 2 + (ic ? 13 : 0), y + h / 2 + 7, 20, kind === 'primary' ? k['on-accent'] : k.ink, 560, { align: 'center' });
}

/** A printed issue lying flat: a thin box w wide, h high and d deep, with a masthead on its upper face. */
function issue(G, w, h, d, face, edge) {
  const X = w / 2, Y = h / 2, c = [[-X, -Y, 0], [X, -Y, 0], [X, -Y, -d], [-X, -Y, -d], [-X, Y, 0], [X, Y, 0], [X, Y, -d], [-X, Y, -d]].map((p) => project(G(...p))); if (c.some((p) => p[2] < 0.08)) return;
  const quad = (i, fill) => { const q = i.map((n) => c[n]); let a = 0; q.forEach((p, n) => { const t = q[(n + 1) % 4]; a += p[0] * t[1] - t[0] * p[1]; }); if (a <= 0) return false; ctx.beginPath(); q.forEach((p, n) => (n ? ctx.lineTo(p[0], p[1]) : ctx.moveTo(p[0], p[1]))); ctx.closePath(); ctx.fillStyle = fill; ctx.fill(); return true; };
  quad([0, 1, 5, 4], edge); quad([1, 2, 6, 5], mix(edge, C.ink, 0.14)); quad([3, 0, 4, 7], mix(edge, C.ink, 0.14)); quad([2, 3, 7, 6], mix(edge, C.ink, 0.2));
  const print = (y, z0, z1, x0, x1, col) => { const q = [[x0, y, z0], [x1, y, z0], [x1, y, z1], [x0, y, z1]].map((p) => project(G(...p))); ctx.beginPath(); q.forEach((p, n) => (n ? ctx.lineTo(p[0], p[1]) : ctx.moveTo(p[0], p[1]))); ctx.closePath(); ctx.fillStyle = col; ctx.fill(); };
  for (const [ids, y] of [[[3, 2, 1, 0], -Y], [[4, 5, 6, 7], Y]]) if (quad(ids, face)) { print(y, -d + 16, -d + 70, -X + 18, X - 18, RUST); print(y, -d + 92, -d + 102, -X + 18, X - 60, rgba(C.ink, 0.35)); print(y, -d + 118, -d + 128, -X + 18, X - 34, rgba(C.ink, 0.22)); print(y, -d + 144, -d + 154, -X + 18, X - 90, rgba(C.ink, 0.22)); }
}

// ---------------------------------------------------------------- newsletter cleanup: three towers of unread paper
const PILES = [{ s: 'The Weekly Fold', st: '2% opened', n: 27, x: -345 }, { s: 'Daily Deals', st: '0% opened', n: 19, x: 0 }, { s: 'Gadget Hour', st: '2% opened', n: 13, x: 345 }];
const PRESS = 4, TICKS = [2, 2.5, 3];
const cleanBarTex = () => tex('cleanbar', 960, 72, (g, w, h) => {
  sheet(g, w, h, 18); txt(g, '3 selected', 26, 43, 21, T.light.ink, 600);
  btn(g, 'Unsubscribe', 430, 12, 160, 48, 'plain'); btn(g, 'Move to Trash', 602, 12, 212, 48, 'plain', 'trash'); btn(g, 'Both', 826, 12, 114, 48, 'primary');
}, 1.8, 90);
function sCleanup(b) {
  fillBg(RUST); const both = { x: CX + 403, y: 988 }; if (b >= PRESS) flood(b, PRESS, both.x, both.y, () => fillBg(C.paper), 0.5);
  const [sx, sy] = shake(b, [0, 0.75, 1.5, 4], 20), M = xf({ x: 385 + sx, y: 20 + sy, z: -90 + 14 * b, rx: -0.3, ry: 0.42 - 0.1 * b });
  const base = 330, SH = 21;
  PILES.map((p, i) => ({ ...p, i, d: M(p.x, 0, 0)[2] })).sort((p, q) => p.d - q.d).forEach((p) => {
    const at = HOOK[p.i], tick = hit(b, [TICKS[p.i]], 5), on = b >= TICKS[p.i];
    for (let n = 0; n < p.n; n++) {
      const land0 = at - 0.16 + (n / p.n) * 0.62, f = P(b, land0 - 0.3, 0.3, E.in3); if (b < land0 - 0.3) continue;
      const key = p.i * 40 + n, go = PRESS + 0.02 + (1 - n / p.n) * 1.9 + rand(key + 7) * 0.25, u = Math.max(0, b - go), x = p.x + (rand(key) - 0.5) * 34, y = base - n * SH - (1 - f) * 1500 - tick * 16 * (n / p.n);
      if (u > 3.4) continue; const v = rand(key + 3), G = u > 0 ? xf({ x: x + u * (v - 0.62) * 1500 + 260 * u * u, y: y - u * (820 + 520 * rand(key + 1)) + 640 * u * u, z: u * (rand(key + 4) - 0.3) * 900, rx: -u * (0.6 + 2.6 * v), ry: u * (v - 0.5) * 3, rz: u * (rand(key + 9) - 0.5) * 3 }, M) : xf({ x, y, ry: (rand(key + 5) - 0.5) * 0.16 }, M);
      const face = on ? mix(C.white, C.gold, 0.15 + 0.85 * tick) : ['#FFFFFF', '#FFF1E6', '#FFE3D0'][n % 3]; issue(G, 262, SH - 3, 210, face, mix(face, RUST, 0.16 + 0.2 * (n % 2)));
    }
    if (b < 4) { const l = project(M(p.x, base + 62, 0)); type(p.s, { b, in: at + 0.1, out: 3.4, size: 36, x: l[0], y: l[1], wt: 720, stag: 0.012 }); type(p.st, { b, in: at + 0.2, out: 3.4, size: 28, x: l[0], y: l[1] + 34, wt: 480, fam: F.u, color: '#FFE3D0', stag: 0.006 }); }
  });
  if (b >= PRESS) { type('Unsubscribed', { b, in: 4, out: 7.25, size: 250, x: CX - 14, y: 520, mode: 'slam', color: T.light.ink }); type('and swept into Trash', { b, in: 5.5, out: 7.25, size: 120, x: CX, y: 690, color: T.light.ink, stag: 0.02 }); }
  const cnt = Math.round(142 * P(b, 0, 0.6) + 96 * P(b, 0.75, 0.6) + 61 * P(b, 1.5, 0.6)); if (b < 4) { ctx.save(); ctx.globalAlpha = 1 - P(b, 3.6, 0.35, E.lin); setFont(ctx, 300, 800); ctx.fillStyle = C.white; ctx.fillText(String(cnt), 92, 430); ctx.restore(); }
  type('newsletters', { b, in: 0.1, out: 3.5, size: 108, x: 104, y: 560, align: 'left' }); type('4 opened', { b, in: 1.6, out: 3.5, size: 108, x: 104, y: 680, align: 'left', color: C.gold });
  const up = spring(b, 1.9, 1.2, 5) * (1 - P(b, 4.25, 0.35, E.in3)), pr = P(b, 3.88, 0.12, E.in3) * (1 - P(b, 4.05, 0.2)); if (b > 1.9 && b < 4.7) blit(cleanBarTex(), CX - 480, lerp(H + 60, 952, up) + pr * 8);
  // the dot ticks each tower, presses Both, and ends as the full stop
  const top = (i) => { const q = project(M(PILES[i].x, base - PILES[i].n * SH - 34, -90)); return { x: q[0], y: q[1], r: 30 }; }, e = stopAt('Unsubscribed', 250, CX - 14, 520); let d;
  if (b < 2) d = hop(b, { x: -60, y: 200, r: 30 }, top(0), 1.2, 0.8, 120); else if (b < 2.5) d = hop(b, top(0), top(1), 2, 0.5, 170); else if (b < 3) d = hop(b, top(1), top(2), 2.5, 0.5, 170); else if (b < 4) d = hop(b, top(2), { ...both, r: 24 }, 3, 1, 330); else d = b < 5 ? hop(b, { ...both, r: 24 }, e, 4.05, 0.95, 420) : e;
  if (b >= 1.2) dot(d.x, d.y, d.r * (1 - P(b, 7.25, 0.3, E.in3)), b < 4 ? C.gold : GOLD_D, ...land(b, b < 2.5 ? 2 : b < 3 ? 2.5 : b < 4 ? 3 : 5));
  stripes(b, 7.55, () => fillBg(TEAL));
}

// ---------------------------------------------------------------- one-time code: the bars are the reels
const PAIRS = ['48', '29', '13'], REEL = [4, 4.75, 5.5], CHIP = { x: 575, y: 13, w: 142, h: 30 };
const codeRowTex = () => tex('coderow', 840, 56, (g, w, h) => {
  const k = T.light; g.shadowColor = 'rgba(4,30,40,.4)'; g.shadowBlur = 50; g.shadowOffsetY = 18; g.fillStyle = k['bg-raised']; rr(g, 0, 0, w, h, 14); g.fill(); g.shadowColor = 'transparent';
  g.fillStyle = k.accent; g.beginPath(); g.arc(20, 28, 4.5, 0, TAU); g.fill(); g.fillStyle = k['account-1']; rr(g, 32, 24, 8, 8, 2.5); g.fill(); txt(g, 'Harbor Bank', 52, 33, 15, k.ink, 650); txt(g, 'Your sign-in code', 210, 33, 15, k.ink, 550); txt(g, '— It expires in ten minutes.', 344, 33, 15, k['ink-subtle']);
  g.fillStyle = k['accent-soft']; rr(g, CHIP.x, CHIP.y, CHIP.w, CHIP.h, 15); g.fill(); icon(g, 'copy', CHIP.x + 14, 20.5, 15, k['accent-ink'], 2); txt(g, 'Copy 482913', CHIP.x + 37, 33, 14.5, k['accent-ink'], 560); txt(g, 'now', w - 18, 33, 13, k['ink-subtle'], 420, { align: 'right' });
}, 5, 60);
function sCode(b) {
  fillBg(TEAL); const click = 6.5; glow(CX, CY, 1100, '#7FE0EE', 0.28 + 0.2 * hit(b, REEL, 4)); if (b >= click) flood(b, click, CX, 600, () => fillBg(C.indigo), 0.42);
  // the row lands, then the camera falls into its chip
  const inn = spring(b, 0, 1.3, 5), z = P(b, 1.2, 0.8, E.in3), s = lerp(1.95 * lerp(1.5, 1, inn), 11, z), cx = CHIP.x + CHIP.w / 2, fx = lerp(420, cx, P(b, 1.0, 0.7, E.io3));
  if (b < 2.1) { ctx.save(); ctx.translate(CX, lerp(CY + 60, 600, z)); ctx.rotate((1 - inn) * -0.12 + z * 0.05); blit(codeRowTex(), -fx * s, -28 * s, s, 1 - P(b, 1.92, 0.16, E.lin)); ctx.restore(); }
  type('Need that code?', { b, in: 0.05, out: 1.35, size: 170, x: CX, y: 330, stag: 0.015 });
  const mrg = P(b, click, 0.36, E.outX), pill = { x: CX, y: 330, w: 820, h: 180, r: 90, fill: C.white };
  if (b >= 1.85) PAIRS.forEach((pair, i) => {
    const up = spring(b, 1.88 + i * 0.07, 1.1, 5), hb = lerp(180, 580, clamp(up, 0, 1.15)), k = hit(b, [REEL[i]], 6), R = mixBar({ x: CX + (i - 1) * lerp(120, 400, clamp(up, 0, 1.1)), y: 610 - (hookEnv(i, b, 5) * 14) * (b < 4), w: 340 * (1 + 0.05 * k), h: hb * (1 - 0.06 * k), r: 150, fill: C.white }, pill, mrg);
    ctx.save(); ctx.globalAlpha = clamp((b - 1.85) * 7); ctx.shadowColor = 'rgba(0,30,40,.35)'; ctx.shadowBlur = 50 * SCALE; ctx.shadowOffsetY = 20 * SCALE; bar(R); ctx.restore();
    if (mrg > 0.25) return; ctx.save(); rr(ctx, R.x - R.w / 2, R.y - R.h / 2, R.w, R.h, 150); ctx.clip(); ctx.globalAlpha = clamp((b - 2.0) * 5) * (1 - mrg * 4);
    const left = REEL[i] - b, o = left > 0 ? left * 5.5 : -0.1 * Math.exp(left * 6) * Math.sin(-left * 14), GAP = 300; ctx.textAlign = 'center'; setFont(ctx, 236, 800);
    for (let n = Math.floor(o) - 1; n <= Math.floor(o) + 2; n++) { ctx.fillStyle = n === 0 && left <= 0 ? mix(C.ink, C.indigo, 0.35 + 0.65 * k) : rgba(C.ink, 0.42); const v = n === 0 ? pair : String(Math.floor(rand(n * 3.1 + i * 50) * 90 + 10)); ctx.fillText(v, R.x - 5, R.y + 82 + (o - n) * GAP); }
    const q = grad(0, R.y - R.h / 2, 0, R.y + R.h / 2, C.white, rgba(C.white, 0), rgba(C.white, 0), rgba(C.white, 0), C.white); ctx.globalAlpha = 1; ctx.fillStyle = q; ctx.fillRect(R.x - R.w / 2, R.y - R.h / 2, R.w, R.h); ctx.restore();
  });
  type('Here it is', { b, in: 2.05, out: 6.15, size: 130, x: CX, y: 165, stag: 0.02 });
  if (b >= click) { ctx.save(); ctx.globalAlpha = P(b, click + 0.12, 0.15, E.lin); icon(ctx, 'copy', CX - 330, 275, 110, C.indigo, 2); ctx.textAlign = 'left'; setFont(ctx, 122, 760); ctx.fillStyle = C.ink; ctx.fillText('482913', CX - 170, 374); ctx.restore(); type('Copied', { b, in: click, size: 400, x: CX - 20, y: 800, mode: 'slam' }); }
  // the dot rides the reels as they stop, then clicks
  const on = (i) => ({ x: CX + (i - 1) * 400, y: 286, r: 34 }), e = stopAt('Copied', 400, CX - 20, 800), c = { x: CX, y: 600, r: 34 }; let d = null, l = 4;
  if (b >= 3 && b < 4) d = hop(b, { x: -60, y: 200, r: 34 }, on(0), 3, 1, 40); else if (b >= 4 && b < 4.75) d = hop(b, on(0), on(1), 4, 0.75, 75); else if (b >= 4.75 && b < 5.5) { d = hop(b, on(1), on(2), 4.75, 0.75, 75); l = 4.75; } else if (b >= 5.5 && b < click) { d = hop(b, on(2), c, 5.5, 1, 130); l = 5.5; } else if (b >= click) { d = b < 7.1 ? hop(b, c, e, click, 0.6, 260) : e; l = 7.1; }
  if (d) dot(d.x, d.y, d.r, C.gold, ...land(b, l)); if (b >= click) { const u = (b - click) / 0.8; if (u < 1) ring(CX, 600, 60 + 700 * E.out3(u), 26 * (1 - u), C.gold, 1 - u); }
  stripes(b, 7.62, () => fillBg(KEYS[0][2]));
}

// ---------------------------------------------------------------- free slots: the bars are the day, the dot finds the gaps
const HX = (h) => 150 + (h - 9) * 190.6, EVS = [{ a: 9, z: 10, s: 'Stand-up', t: '09:00–10:00', c: C.work }, { a: 11.5, z: 13, s: 'Budget review', t: '11:30–13:00', c: C.personal }, { a: 14.5, z: 16, s: 'Call with Hana', t: '14:30–16:00', c: C.old }];
const GAPS = [{ a: 10, z: 11.5, t: '10:00–11:30' }, { a: 13, z: 14.5, t: '13:00–14:30' }, { a: 16, z: 17.5, t: '16:00–17:30' }], FIND = [2, 2.5, 3], DROP = [4, 4.75, 5.5];
const MW = 900, MH = 620, MLINE = (i) => 330 + i * 52, SENDB = { x: 24 + 65, y: MH - 50 };
/** The reply; `n` slots inserted, `clip` once the file is attached. */
const replyTex = (n, clip) => tex(`reply${n}${clip}`, MW, MH, (g, w, h) => {
  const k = T.light; sheet(g, w, h, 22); const line = (y) => { g.fillStyle = k.line; g.fillRect(28, y, w - 56, 1.5); };
  txt(g, 'To', 30, 52, 20, k['ink-subtle']); g.fillStyle = k['accent-soft']; rr(g, 104, 27, 156, 38, 19); g.fill(); txt(g, 'Lena Fischer', 182, 52.5, 19, k['accent-ink'], 560, { align: 'center' }); line(80); txt(g, 'Subject', 30, 116, 20, k['ink-subtle']); txt(g, 'Re: Q3 roadmap review', 114, 116, 20, k.ink, 600); line(142);
  txt(g, 'Hi Lena, the draft is attached.', 30, 192, 23, k.ink); txt(g, 'Shall we go through it on Friday?', 30, 226, 23, k.ink); txt(g, "I'm free at these times (Europe/Lisbon):", 30, 284, 23, k.ink);
  for (let i = 0; i < n; i++) { g.fillStyle = k.ink; g.beginPath(); g.arc(46, MLINE(i) - 8, 4, 0, TAU); g.fill(); txt(g, 'Fri, 15 Dec, ' + GAPS[i].t, 66, MLINE(i), 23, k.ink, 520); }
  if (clip) { g.fillStyle = rgba(k.ink, 0.06); rr(g, 30, 474, 300, 48, 12); g.fill(); icon(g, 'paperclip', 44, 486, 24, k.accent, 2); txt(g, 'Roadmap draft.pdf', 80, 505, 20, k.ink, 560); }
  line(h - 86); g.fillStyle = k.accent; rr(g, 24, h - 74, 130, 48, 11); g.fill(); icon(g, 'send', 42, h - 61, 21, k['on-accent'], 1.9); txt(g, 'Send', 74, h - 43, 21, k['on-accent'], 620); [['paperclip', 184], ['image', 232], ['link', 280], ['calendar', 328]].forEach(([ic, x]) => icon(g, ic, x, h - 62, 24, k['ink-muted']));
}, 1.8, 100);
/** Where the reply floats at the end of the free-slots scene, and where the next scene picks it up. */
const FLY = { x: 0, y: 115, z: -40, rx: 0.08, ry: -0.5, rz: -0.07 };
const streaks = (ph, a, c = C.white) => { for (let i = 0; i < 26; i++) { const L = 220 + 520 * rand(i + 2), v = 0.6 + rand(i + 31), x = W + L - (((ph * v + rand(i) * 3000) % (W + 2 * L))); bar({ x, y: 30 + ((i * 397) % 1020), w: L, h: 10 + 16 * rand(i + 60), a: a * (0.35 + 0.65 * v / 1.6), fill: c }); } };
function sFree(b) {
  brandBg(); if (b < 7) flood(b, 0, CX, CY, () => { fillBg(C.paper); glow(W, 0, 1200, C.lilac, 0.35); }, 0.45);
  const send = 6.5, clear = P(b, 3.35, 0.6, E.in3), y0 = 540, hh = 440, up = -clear * 1000;
  type('When are you free?', { b, in: 0.1, out: 3.2, size: 150, x: CX, y: 185, color: T.light.ink, stag: 0.015 });
  if (b < 4) { ctx.save(); ctx.globalAlpha = P(b, 0.05, 0.4, E.lin) * (1 - clear); ctx.textAlign = 'center'; for (let h = 9; h <= 17; h++) { const p = P(b, 0.05 + (h - 9) * 0.05, 0.5); ctx.fillStyle = rgba(C.indigo, 0.22); ctx.fillRect(HX(h) - 1.5, y0 + hh / 2 + 30 - (hh + 60) * p, 3, (hh + 60) * p); setFont(ctx, 30, 560, F.u); ctx.fillStyle = T.light['ink-muted']; ctx.fillText(`${h}:00`, HX(h), 850); } ctx.restore(); }
  // events: bars dropping on the hook
  if (b < 4) EVS.forEach((v, i) => {
    const at = HOOK[i], f = P(b, at - 0.22, 0.22, E.in3), w = P(b, at + 0.02, 0.4, E.back), k = hit(b, [at], 7); if (b < at - 0.22) return; const x = (HX(v.a) + HX(v.z)) / 2, ww = lerp(96, HX(v.z) - HX(v.a) - 10, w), h = hh * (1 - 0.14 * k), y = y0 + (hh - h) / 2 - (1 - f) * 1000 + up * (0.9 + i * 0.1);
    bar({ x, y, w: ww, h, r: lerp(48, 34, w), fill: v.c }); ctx.save(); ctx.globalAlpha = P(b, at + 0.2, 0.2, E.lin); ctx.textAlign = 'center'; ctx.fillStyle = C.ink; setFont(ctx, i ? 34 : 32, 720); ctx.fillText(v.s, x, y - 4); setFont(ctx, 24, 520, F.u); ctx.globalAlpha *= 0.7; ctx.fillText(v.t, x, y + 34); ctx.restore();
  });
  // the reply arrives on the right; the gaps fly into it and become its list
  const cx = 1330, arrive = spring(b, 3.4, 0.95, 5), S = 1.02, n = DROP.filter((q) => b >= q + 0.22).length, away = P(b, 6.85, 1.0, E.io3), kick0 = hit(b, DROP, 7);
  if (b >= 7) { ctx.save(); ctx.globalAlpha = P(b, 7, 0.6, E.lin); streaks(b * 2300, 0.3); ctx.restore(); }
  const M = xf({ x: lerp(cx - CX, FLY.x, away), y: lerp(900, 0, arrive) + kick0 * 10 + away * FLY.y, z: away * FLY.z - 120 * Math.sin(away * Math.PI), rx: away * FLY.rx, ry: lerp(-0.1, FLY.ry, away), rz: lerp(0.015, FLY.rz, away) + (1 - arrive) * 0.2, s: S });
  if (b > 3.4) { GL.quad(replyTex(n, 0), M, -MW / 2, -MH / 2); GL.flush(); }
  if (b < 7 && b > 3) { ['Free slots,', 'straight from', 'your calendar'].forEach((s, i) => type(s, { b, in: 4 + i * 0.75, out: 6.7 + i * 0.05, size: 116, x: 96, y: 430 + i * 136, align: 'left', color: i === 0 ? C.indigo : T.light.ink, stag: 0.02 })); }
  GAPS.forEach((g, i) => {
    const at = FIND[i], grow = spring(b, at, 1.3, 5.5), fly = P(b, DROP[i] - 0.62, 0.62, E.io3), gone = P(b, DROP[i] + 0.12, 0.4, E.lin); if (b < at || gone >= 1) return; const t = project(M(-MW / 2 + 215, -MH / 2 + MLINE(i) - 8, 0)), x = (HX(g.a) + HX(g.z)) / 2, h = Math.max(20, (hh - 8) * grow);
    const o = mixBar({ x, y: y0 + hh / 2 - h / 2 - 4, w: HX(g.z) - HX(g.a) - 14, h, r: 34, fill: C.gold }, { x: t[0], y: t[1], w: 400, h: 44, r: 12, fill: C.gold }, fly); o.y -= Math.sin(fly * Math.PI) * 90; o.a = 1 - gone; bar(o);
    ctx.save(); ctx.globalAlpha = P(b, at + 0.1, 0.15, E.lin) * (1 - gone); ctx.textAlign = 'center'; ctx.fillStyle = C.ink; setFont(ctx, lerp(38, 25, fly), 740, F.d); ctx.fillText(g.t, o.x, o.y + 10); if (fly < 0.4) { ctx.globalAlpha *= 1 - fly * 2.5; setFont(ctx, 28, 560, F.u); ctx.fillText('free', o.x, o.y + 50); } ctx.restore();
  });
  // the dot drops into every gap, waits by the list and presses Send
  const inGap = (i) => ({ x: (HX(GAPS[i].a) + HX(GAPS[i].z)) / 2, y: 300, r: 32 }), sb = project(M(-MW / 2 + SENDB.x, -MH / 2 + SENDB.y, 0)), sp = { x: sb[0] + 30, y: sb[1] + 6, r: 26 }, st = { x: 1700, y: 160, r: 32 }; let d, l = 2;
  if (b < 2) d = b < 0.8 ? hop(b, { x: CX, y: CY, r: 50 }, { x: 1690, y: 110, r: 32 }, 0, 0.8, 160) : hop(b, { x: 1690, y: 110, r: 32 }, inGap(0), 1.2, 0.8, 60); else if (b < 2.5) d = hop(b, inGap(0), inGap(1), 2, 0.5, 55); else if (b < 3) { d = hop(b, inGap(1), inGap(2), 2.5, 0.5, 55); l = 2.5; } else if (b < 5.6) { d = hop(b, inGap(2), st, 3.1, 0.6, 60); l = 3; } else { d = b < send ? hop(b, st, sp, 5.6, 0.9, 40) : sp; l = send; }
  dot(d.x, d.y, d.r * (1 - P(b, 6.75, 0.25, E.in3)), b < 7 ? GOLD_D : C.gold, ...land(b, l)); const u = (b - send) / 0.7; if (u > 0 && u < 1) ring(sp.x, sp.y, 30 + 420 * E.out3(u), 20 * (1 - u), GOLD_D, 1 - u);
}

// ---------------------------------------------------------------- "attached": the mail is stopped mid-air
const checkTex = () => tex('check', 640, 262, (g, w, h) => {
  const k = T.light; sheet(g, w, h, 20); icon(g, 'alert', 26, 24, 26, k['account-6']); txt(g, 'Before you send', 64, 45, 22, k.ink, 640); g.fillStyle = k.line; g.fillRect(0, 70, w, 1.5);
  txt(g, 'You mention an attachment, but nothing is attached.', 26, 114, 22, k.ink, 560); txt(g, 'Your message says “attached”, “enclosed” or “anexo”.', 26, 148, 19, k['ink-muted']); btn(g, 'Send anyway', w - 296, h - 68, 144, 46, 'ghost'); btn(g, 'Go back', w - 142, h - 68, 116, 46, 'primary');
}, 1.8, 90);
const STOP = 2, FIX = 5.5, GO = 6;
function sWait(b) {
  brandBg(); const halt = b >= STOP && b < GO, ph = b < STOP ? (b + 8) * 2300 : b < GO ? (STOP + 8) * 2300 + 130 * E.out3(clamp((b - STOP) / 0.5)) : 23130 + (b - GO) * 3600;
  if (b < STOP + 0.5) streaks(ph, 0.3); if (halt) flood(b, STOP, CX, CY, () => { fillBg(C.gold); streaks(ph, 0.09, C.ink); }, 0.3);
  if (b >= GO) { fillBg(C.gold); flood(b, GO, 1300, 560, () => { brandBg(); streaks(ph, 0.3 * (1 - P(b, 7.2, 0.7, E.lin))); }, 0.45); }
  type('Off it goes', { b, in: 0.05, out: 1.7, size: 190, x: CX, y: 200, stag: 0.02 });
  const stop = spring(b, STOP, 1.25, 4), jolt = hit(b, [STOP], 4), go = P(b, GO - 0.02, 0.62, E.in3), back = P(b, FIX + 0.12, 0.38, E.io3), snap = hit(b, [FIX], 6);
  const M = xf({ x: lerp(FLY.x, 440, stop) - 70 * back + go * 2600, y: FLY.y + (b < STOP ? Math.sin(b * 7) * 14 : 0) + snap * 14, z: lerp(FLY.z, -90, stop) - go * 500, rx: FLY.rx, ry: lerp(FLY.ry, -0.3, stop) - 0.25 * back, rz: FLY.rz + jolt * 0.2 - 0.05 * back + (halt ? 0.012 * Math.sin(b * 3) : 0), s: 1.02 });
  if (go < 1) { GL.quad(replyTex(3, b >= FIX ? 1 : 0), M, -MW / 2, -MH / 2); GL.flush(); }
  if (halt) {
    type('Wait', { b, in: STOP, out: 5.75, size: 430, x: 84, y: 480, align: 'left', color: C.ink, mode: 'slam' });
    const di = spring(b, 3, 1.2, 5), dout = P(b, 4.55, 0.3, E.in3); if (b > 3 && dout < 1) { ctx.save(); ctx.translate(480, 760 + dout * 500 + (1 - di) * 400); ctx.rotate((1 - di) * 0.15 - 0.012); blit(checkTex(), -376, -154, 1.175); ctx.restore(); }
    // the paperclip draws itself in one stroke and snaps on
    const dr = P(b, 4.55, 0.55, E.io3), sn = P(b, FIX - 0.28, 0.28, E.in3); if (dr > 0 && b < FIX + 0.02) { const t = project(M(-MW / 2 + 56, -MH / 2 + 498, 0)), s = lerp(460, 30, sn), x = lerp(480, t[0], sn), y = lerp(760, t[1], sn) - Math.sin(sn * Math.PI) * 120; ctx.save(); ctx.lineDashOffset = 0; ctx.setLineDash([70 * dr, 200]); icon(ctx, 'paperclip', x - s / 2, y - s / 2, s, C.ink, 2.6); ctx.restore(); }
  }
  type('Sent', { b, in: GO + 0.3, out: 7.3, size: 430, x: CX - 20, y: 680, mode: 'slam' });
  const e0 = stopAt('Wait', 430, 84, 480, 'left'), gb = { x: 480 - 376 * 1 + (640 - 84) * 1.175, y: 760 - 154 + (262 - 45) * 1.175, r: 28 }, e = stopAt('Sent', 430, CX - 20, 680), hold = { x: 1720, y: 170, r: 34 }; let d = null, l = STOP + 0.4;
  if (b >= STOP && b < 3.6) d = b < STOP + 0.4 ? hop(b, { x: CX + 700, y: -80, r: 60 }, e0, STOP, 0.4, 40) : e0; else if (b >= 3.6 && b < 4.5) d = hop(b, e0, gb, 3.6, 0.9, 120); else if (b >= 4.5 && b < GO) { d = hop(b, gb, hold, 4.65, 0.75, 200); l = 4.5; } else if (b >= GO) { d = b < 6.75 ? hop(b, hold, e, GO, 0.75, 60) : { x: lerp(e.x, CX, P(b, 7.3, 0.6, E.io3)), y: lerp(e.y, CY, P(b, 7.3, 0.6, E.io3)), r: lerp(e.r, 50, P(b, 7.3, 0.6, E.io3)) }; l = 6.75; }
  if (d) dot(d.x, d.y, d.r, halt ? PLUM : C.gold, ...land(b, l));
}

// ---------------------------------------------------------------- widgets: three bars, three widgets
const WG = [{ x: 0, y: -199, w: 340, h: 176 }, { x: -88, y: -57, w: 164, h: 84 }, { x: 88, y: -57, w: 164, h: 84 }], SWEEP = [4.75, 5.5, 6.5];
const wgInbox = (n) => tex('wgi' + n, 340, 176, (g, w, h) => { const k = T.light; g.fillStyle = k.bg; rr(g, 0, 0, w, h, 20); g.fill(); const s = txt(g, 'Inbox', 14, 28, 15, k.ink, 700); if (n) txt(g, `${n} unread`, 22 + s, 28, 12, k.accent, 450); else txt(g, 'Nothing to read. Inbox zero.', w / 2, 108, 13, k['ink-muted'], 420, { align: 'center' }); icon(g, 'pencil', w - 34, 12, 20, k.accent); }, 4, 3);
const wgRow = (i) => tex('wgr' + i, 340, 44, (g, w) => { const k = T.light, m = MAILS[i]; g.fillStyle = k['accent-soft']; g.beginPath(); g.arc(26, 22, 14, 0, TAU); g.fill(); txt(g, m.from.split(' ').map((x) => x[0]).join(''), 26, 26, 11, k.accent, 700, { align: 'center' }); txt(g, m.from, 50, 19, 13, k.ink, 700); txt(g, m.sub, 50, 35, 12, k['ink-muted']); txt(g, m.t, w - 26, 26, 11, k['ink-subtle'], 420, { align: 'right' }); g.fillStyle = k.accent; g.beginPath(); g.arc(w - 16, 22, 4, 0, TAU); g.fill(); }, 4, 3);
const wgCount = (n) => tex('wgc' + n, 164, 84, (g, w, h) => { const k = T.light; g.fillStyle = k.bg; rr(g, 0, 0, w, h, 20); g.fill(); txt(g, String(n), w / 2, 46, 30, n ? k.accent : k['ink-muted'], 720, { align: 'center' }); txt(g, 'unread', w / 2, 64, 11, k['ink-muted'], 450, { align: 'center' }); }, 4, 3);
const wgCompose = () => tex('wgn', 164, 84, (g, w, h) => { const k = T.light; g.fillStyle = k.accent; rr(g, 0, 0, w, h, 20); g.fill(); icon(g, 'pencil', 36, 32, 20, k['on-accent']); txt(g, 'Compose', 64, 47, 14, k['on-accent'], 700); }, 4, 3);
const homeTex = () => tex('home', PH_W, PH_H, (g, w, h) => {
  g.shadowColor = 'rgba(40,5,30,.5)'; g.shadowBlur = 80; g.shadowOffsetY = 36; g.fillStyle = '#0B0B0D'; rr(g, -11, -11, w + 22, h + 22, 56); g.fill(); g.shadowColor = 'transparent'; g.save(); rr(g, 0, 0, w, h, 45); g.clip(); const q = g.createLinearGradient(0, 0, w, h); q.addColorStop(0, '#2B2F78'); q.addColorStop(0.55, '#7B4FB8'); q.addColorStop(1, '#F2836B'); g.fillStyle = q; g.fillRect(0, 0, w, h);
  g.globalAlpha = 0.1; g.fillStyle = '#fff'; for (const m of MARK) { rr(g, 70 + (m.x - 3.25) * 7, 440 + (m.y - m.h / 2) * 7, 45, m.h * 7, 23); g.fill(); } g.globalAlpha = 1; g.restore(); g.fillStyle = '#0B0B0D'; g.beginPath(); g.arc(w / 2, 24, 8, 0, TAU); g.fill(); txt(g, '9:41', 30, 30, 13.5, '#fff', 600);
  const ap = [['#5163C4', 'mail'], ['#1F9D6B', 'smartphone'], ['#D9622B', 'image'], ['#C9407A', 'bell'], ['#2A8DA0', 'globe'], ['#8E44BD', 'clock'], ['#9A6A3A', 'folder'], ['#3F6FD8', 'calendar']]; ap.forEach(([c, ic], i) => { const x = 28 + (i % 4) * 85, y = i < 4 ? 566 : 680; if (i === 4) { g.fillStyle = 'rgba(255,255,255,.2)'; rr(g, 14, 666, w - 28, 88, 34); g.fill(); } g.fillStyle = c; rr(g, x, y, 60, 60, 19); g.fill(); icon(g, ic, x + 17, y + 17, 26, '#fff', 1.8); });
}, 2.2, 110);
function sWidgets(b) {
  brandBg(); if (b >= 4) flood(b, 4, CX + 430, CY, () => { fillBg(PLUM); glow(1500, 300, 1100, '#FF9AC4', 0.4); }, 0.5);
  const pull = P(b, 3.75, 0.85, E.ioX), Z0 = 2.55, my = lerp(410, 0, pull), S = lerp(Z0, 1.28, pull), tilt = P(b, 0.3, 2, E.io3);
  const M = xf({ x: lerp(0, 500, pull), y: my, z: 14 * kickEnv(b, 5), s: S, ry: lerp(-0.1 * tilt, -0.34 + (b - 4) * 0.07, pull), rx: lerp(0.1 * tilt, 0.06, pull), rz: lerp(-0.03 * tilt, 0.035, pull) });
  const n = 3 - SWEEP.filter((s) => b >= s).length; GL.quad(homeTex(), M, -PH_W / 2, -PH_H / 2, -6, P(b, 3.6, 0.35, E.lin)); GL.flush();
  WG.forEach((g, i) => {
    const at = HOOK[i], q = clamp(spring(b, at, 1.0, 5), 0, 1.1), col = [-190, 0, 190][i], f = { x: col / Z0, y: ([30, 5, 45][i] - 410) / Z0, w: 100 / Z0, h: [460, 400, 520][i] / Z0 }, L = (k) => lerp(f[k], g[k], q), a = P(b, at + 0.2, 0.25, E.lin), D = xf({ z: 26 * hit(b, [at], 4) }, M);
    if (a < 1) poly(D, rrPoly(L('x'), L('y'), L('w'), L('h'), 20), 0, i === 2 ? mix(C.white, C.indigo, q) : C.white); if (!a) return;
    const k = i === 1 ? hit(b, SWEEP, 6) * 10 : 0, x = g.x - g.w / 2, y = g.y - g.h / 2; GL.quad([wgInbox(n), wgCount(n), wgCompose()][i], D, x, y, k, a);
    if (!i) for (let r = 0; r < 3; r++) { const p = P(b, SWEEP[r] - 0.05, 0.32, E.in3); if (p >= 1) continue; const up = SWEEP.slice(0, r).reduce((s, t) => s + P(b, t + 0.15, 0.35, E.ioX), 0); GL.quad(wgRow(r), D, x + p * 560, y + 44 + (r - up) * 44, 2 + p * 60, a * (1 - P(b, SWEEP[r] + 0.12, 0.15, E.lin))); } GL.flush();
  });
  type('On your', { b, in: 4, out: 5.75, size: 178, x: 100, y: 470, align: 'left' }); type('home screen', { b, in: 4.75, out: 5.8, size: 178, x: 100, y: 660, align: 'left' });
  type('Inbox', { b, in: 6.5, size: 330, x: 88, y: 500, align: 'left', mode: 'slam' }); type('zero', { b, in: 6.75, size: 330, x: 88, y: 780, align: 'left', mode: 'slam' });
  // the dot: lands on the count, sweeps the rows, is the full stop
  const at = (x, y) => { const p = project(M(x, y, 8)); return { x: p[0], y: p[1], r: b < 4 ? 34 : 24 }; }, badge = at(-20, -92), row = at(-186, -221), e = stopAt('zero', 330, 88, 780, 'left'); let d = null, l = 2.5;
  if (b >= 1.7 && b < 4) d = b < 2.5 ? hop(b, { x: -60, y: 260, r: 34 }, badge, 1.7, 0.8, 200) : badge; else if (b >= 4 && b < 6.7) { const j = SWEEP.findIndex((s) => b < s + 0.3), s = SWEEP[Math.max(0, j)], u = P(b, s - 0.05, 0.3, E.in3), q = at(-186 + 390 * u, -221), pv = j > 0 ? at(204, -221) : badge, t0 = j > 0 ? SWEEP[j - 1] + 0.3 : 4; d = b < s - 0.05 ? hop(b, pv, row, t0, s - 0.05 - t0, 80) : q; l = -9; } else if (b >= 6.7) { d = hop(b, at(204, -221), e, 6.75, 0.6, 260); l = 7.35; }
  if (d) dot(d.x, d.y, d.r, C.gold, ...land(b, l));
}
