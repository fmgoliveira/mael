/*
 * Short 1, "Email tennis": finding a time by mail is a rally that never ends, until the calendar answers.
 * Two bars are the paddles, the dot is the ball; then the bars are the day's events and the dot finds the gaps.
 * 48 beats at 140 BPM; the last frame runs into the first. score.py hits on HITS and on the hook.
 * Follows AvailabilityPopover.svelte: one-hour slots, inserted as a list into the reply.
 */
const BPM = 140, BEATS = 48, DURATION = (BEATS * 60) / BPM;
const YOU = C.indigo, SAM = RUST, TOP = 440, BOT = 1440, MID = 920;
const HITS = [[-0.12, 'Free|Tuesday?'], [2, "Tuesday's|bad."], [4, 'Wednesday?'], [6, 'What|time?'], [7, '10am?'], [8, 'Busy.'], [9, 'Noon?'], [10, 'Lunch.'], [11, '2pm?'], [12, 'Your 2pm|or mine?'], [12.5, 'Mine'], [13, 'No'], [13.5, '3pm?'], [14, 'No'], [14.5, '4pm?'], [15, 'No'], [15.25, '5?'], [15.5, 'No'], [15.75, 'Ugh']]
  .map(([t, s], i) => ({ t, s: s.split('|'), me: i % 2 === 0, x: [300, 760, 360, 700, 250, 800, 420, 640, 280, 770, 380, 720, 300, 660, 420, 760, 340, 700, 520][i] }));
const STOP = 16, RALLY = HITS.length;
const edge = (h) => (h.me ? BOT - 72 : TOP + 72);
function ballAt(b) {
  let i = HITS.findLastIndex((h) => b >= h.t); if (i < 0) return { x: HITS[0].x, y: edge(HITS[0]), i: 0, u: 0 };
  const p = HITS[i], q = HITS[i + 1] || { t: STOP, x: CX, me: false }, u = clamp((b - p.t) / (q.t - p.t)), slow = q.t - p.t > 0.9 ? 0.35 : 0;
  return { x: lerp(p.x, q.x, u) + Math.sin(u * Math.PI) * (i % 4 < 2 ? 90 : -90) * slow * 2, y: lerp(edge(p), i === RALLY - 1 ? MID : edge(q), lerp(u, E.out3(u), slow)), i, u };
}
/** Where a player's paddle is at beat b: it glides to the next ball and punches it. */
function paddleAt(b, me) {
  const own = HITS.filter((h) => h.me === me), n = own.findIndex((h) => h.t > b), q = n < 0 ? own.at(-1) : own[n], p = n < 0 ? q : n ? own[n - 1] : { t: q.t - 2, x: CX }, span = q.t - p.t || 1, u = E.io3(clamp((b - p.t - span * 0.12) / (span * 0.8)));
  const k = hit(b, own.map((h) => h.t), 7), pre = own.reduce((m, h) => Math.max(m, clamp(1 - Math.abs(b - h.t + 0.1) / 0.12)), 0), v = Math.sin(u * Math.PI) * Math.sign(q.x - p.x), s = me ? 1 : -1;
  return { x: lerp(p.x, q.x, u), y: (me ? BOT : TOP) + s * (26 * pre - 44 * k), w: 390 + 70 * k + 60 * Math.abs(v), h: 100 - 22 * k, rot: v * 0.1 * s, fill: C.white };
}
function paddle(o, name, c) { solid(o); ctx.save(); ctx.translate(o.x, o.y); ctx.rotate(o.rot || 0); ctx.textAlign = 'center'; setFont(ctx, 54, 760); ctx.fillStyle = c; ctx.globalAlpha *= o.na ?? 1; ctx.fillText(name, 0, 18); ctx.restore(); }

function sRally(b) {
  const B = ballAt(b), heat = P(b, 6, 10, E.in3), [sx, sy] = shake(b, HITS.map((h) => h.t), 10 + 26 * heat), zoom = 1 + 0.02 * hit(b, HITS.map((h) => h.t), 7) + 0.1 * heat;
  fillBg(C.ink); ctx.save(); ctx.translate(CX + sx, MID + sy); ctx.rotate(Math.sin(b * 0.8) * 0.018 + Math.sin(b * 2.6) * 0.09 * heat); ctx.scale(zoom, zoom); ctx.translate(-CX, -MID);
  const field = (i) => {
    const h = HITS[i]; if (!h) { ctx.fillStyle = C.ink; ctx.fillRect(-400, -400, W + 800, H + 800); return; }
    const c = h.me ? YOU : SAM; ctx.fillStyle = c; ctx.fillRect(-400, -400, W + 800, H + 800);
    // the subject line fills the court: one more "Re:" for every mail, then a wall of them
    const re = Math.round(1 + i * 1.1 + 0.09 * i * i); ctx.save(); setFont(ctx, 205, 800); ctx.fillStyle = rgba(C.white, 0.11); for (let n = 0; n < re + (i > 15 ? 30 : 0); n++) { const a = n === re - 1 && i < 16 ? P(b, h.t, 0.3, E.back) : 1; ctx.fillText('Re:', -20 + (n % 3) * 375, 190 + Math.floor(n / 3) * 205 + (1 - a) * 60); } ctx.restore();
    for (let n = 0; n < 13; n++) { ctx.fillStyle = rgba(C.white, 0.2); ctx.fillRect(-60 + n * 96, MID - 5, 56, 10); }
    const u = clamp((b - h.t) / 0.34), e = E.outX(u), k = lerp(0.35, 1, e), size = fit(h.s, 900, h.s.length > 1 ? 262 : 330), y0 = h.me ? 1250 : 620;
    ctx.save(); ctx.translate(lerp(h.x, CX, e), lerp(y0, MID, e)); ctx.scale(k, k); ctx.rotate((1 - e) * (h.me ? -0.25 : 0.25)); ctx.translate(-CX, -MID); shoved(h.s, size, CX, MID, C.white, B); ctx.restore();
  };
  const h = HITS[B.i], span = (HITS[B.i + 1]?.t ?? STOP) - h.t, p = P(b, h.t, Math.min(0.42, span * 0.85), E.out3);
  if (p < 1) { field(B.i - 1); withClipCircle(h.x, edge(h), p * 1900, () => field(B.i)); ring(h.x, edge(h), p * 1900, 22 * (1 - p), C.white, 0.5); } else field(B.i);
  [false, true].forEach((me) => paddle(paddleAt(b, me), me ? 'You' : 'Sam', me ? YOU : SAM));
  // the ball drags a comet tail; on the last hit it flies into the lens
  const last = B.i === RALLY - 1, big = last ? E.in3(B.u) : 0; for (let n = 12; n > 0; n--) { const q = ballAt(Math.max(h.t, b - n * 0.022)); dot(q.x, q.y, 40 * (1 - n / 14), rgba(C.gold, 0.16 + 0.03 * (12 - n))); }
  const dir = Math.atan2(ballAt(b + 0.01).y - B.y, ballAt(b + 0.01).x - B.x), str = clamp(0.5 / span, 0, 0.3) * Math.sin(B.u * Math.PI); ball(B.x, B.y, 40 + 1700 * big, C.gold, last ? [1, 1] : [1 + str, 1 - str * 0.6], dir); ctx.restore();
  // score
  ctx.save(); ctx.globalAlpha = 1 - big; const k = hit(b, HITS.map((q) => q.t), 6); setFont(ctx, 66, 720); ctx.fillStyle = rgba(C.white, 0.8); ctx.fillText('Email', 70, 320); setFont(ctx, 96 * (1 + 0.28 * k), 800); ctx.fillStyle = C.gold; ctx.fillText(String(B.i + 1), 252, 322); ctx.restore();
}

// ---------------------------------------------------------------- 16-20: silence; everybody is tired
const BOUNCE = [[16.3, 560], [17, 250], [17.62, 110], [18.06, 45], [18.36, 0]], REST = { x: 640, y: 1318 };
const LIMP = [{ x: 250, y: 350, w: 390, h: 100, rot: 0.9, fill: C.white }, { x: 560, y: BOT - 34, w: 390, h: 100, rot: 0.06, fill: C.white }];
function limp(b) { const sag = spring(b, 16.1, 0.7, 1.6); return [{ ...LIMP[0], x: lerp(520, 250, clamp(sag)), y: lerp(TOP, 350, clamp(sag)), rot: 0.9 * sag + 0.05 * Math.sin(b * 3) }, { ...LIMP[1], rot: 0.06 * sag, h: 100 - 5 * Math.sin(b * 4.2), y: LIMP[1].y + 2.5 * Math.sin(b * 4.2) }]; }
function sTired(b) {
  fillBg(C.ink); const col = P(b, 16, 0.3, E.out3), L = limp(b); if (b < 16.3) dot(lerp(CX, 560, col), lerp(MID, 758, col), lerp(1900, 40, col), C.gold);
  type('19 emails', { b, in: 16.3, out: 19.45, size: 205, x: CX, y: 740, mode: 'slam' }); type('Still no', { b, in: 17.5, out: 19.45, size: 150, x: CX, y: 950, color: T.dark['ink-muted'], stag: 0.02 }); type('meeting', { b, in: 17.7, out: 19.45, size: 150, x: CX, y: 1090, color: T.dark['ink-muted'], stag: 0.02 });
  const go = P(b, 19.5, 0.5, E.io3); paddle({ ...L[0], a: 1, na: 1 - go }, 'Sam', SAM); paddle({ ...L[1], na: 1 - go }, 'You', YOU);
  if (b < 16.3) return; const n = BOUNCE.findLastIndex((q) => b >= q[0]), q = BOUNCE[n], e = BOUNCE[n + 1], x = lerp(560, REST.x, clamp((b - 16.3) / 2)); let y = REST.y; if (n === 0) y = lerp(758, REST.y, E.in3((b - 16.3) / 0.7) * 0.5 + ((b - 16.3) / 0.7) ** 2 * 0.5); else if (e) { const u = (b - q[0]) / (e[0] - q[0]); y = REST.y - 4 * q[1] * u * (1 - u); }
  const up = b > 19.3 ? 4 * 420 * ((b - 19.3) / 0.7) * (1 - (b - 19.3) / 0.7) : 0, sq = P(b, 19.05, 0.25, E.io3) * (1 - P(b, 19.3, 0.1, E.lin)); ball(x - 100 * P(b, 19.3, 0.7, E.lin), y - up + sq * 12, 40, C.gold, [1 + 0.35 * sq, 1 - 0.35 * sq]);
}

// ---------------------------------------------------------------- 20-28: the paddles become the day
const HY = (h) => 610 + (h - 9) * 104, DAY = [{ a: 9, z: 10, s: 'Stand-up', c: C.work }, { a: 11, z: 13, s: 'Budget review', c: C.personal }, { a: 14, z: 16, s: 'Call with Hana', c: C.old }];
const FREE = [{ a: 10, t: '10:00–11:00' }, { a: 13, t: '13:00–14:00' }, { a: 16, t: '16:00–17:00' }], FIND = [22.5, 23, 23.5], DROP = [24.75, 25.5, 26.5], SENT = 28;
const CARD = { w: 940, h: 720, x: 70, y: 560 }, LINE = (i) => 388 + i * 82;
const replyCard = (n) => tex('sreply' + n, CARD.w, CARD.h, (g, w, h) => {
  const k = T.light; g.shadowColor = 'rgba(8,10,40,.3)'; g.shadowBlur = 70; g.shadowOffsetY = 30; g.fillStyle = '#fff'; rr(g, 0, 0, w, h, 40); g.fill(); g.shadowColor = 'transparent';
  txt(g, 'To', 48, 86, 38, k['ink-subtle']); g.fillStyle = k['accent-soft']; rr(g, 116, 40, 176, 68, 34); g.fill(); g.fillStyle = AV[5]; g.beginPath(); g.arc(150, 74, 24, 0, TAU); g.fill(); txt(g, 'S', 150, 86, 30, '#fff', 650, { align: 'center' }); txt(g, 'Sam', 186, 87, 37, k['accent-ink'], 600); g.fillStyle = k.line; g.fillRect(40, 138, w - 80, 3);
  txt(g, 'Hi Sam, pick one.', 48, 212, 45, k.ink); txt(g, "I'm free at these times (Europe/Lisbon):", 48, 296, 43, k.ink, 420, { max: w - 90 });
  for (let i = 0; i < n; i++) { g.fillStyle = k.ink; g.beginPath(); g.arc(68, LINE(i) - 15, 7, 0, TAU); g.fill(); txt(g, 'Fri, 8 Jan, ' + FREE[i].t, 100, LINE(i), 47, k.ink, 560); }
  g.fillStyle = k.line; g.fillRect(40, 592, w - 80, 3); g.fillStyle = k.accent; rr(g, 40, 618, 216, 78, 18); g.fill(); icon(g, 'send', 68, 638, 38, k['on-accent'], 2); txt(g, 'Send', 124, 671, 42, k['on-accent'], 640); [['paperclip', 306], ['image', 386], ['calendar', 466]].forEach(([ic, x]) => icon(g, ic, x, 636, 42, ic === 'calendar' ? k.accent : k['ink-muted'], 1.8));
}, 1.6, 120);
function sDay(b) {
  fillBg(C.ink); flood(b, 19.98, 540, REST.y, () => { fillBg(C.paper); glow(W, 200, 1100, C.lilac, 0.4); glow(0, H, 1000, '#C3A4F0', 0.35); }, 0.5);
  const clear = P(b, 24, 0.55, E.in3), ink = T.light.ink, x0 = 230, w = 780, cx = x0 + w / 2;
  ['Let your', 'calendar answer'].forEach((s, i) => type(s, { b, in: 20.1 + i * 0.3, out: 23.95, size: i ? 126 : 126, x: CX, y: 390 + i * 126, color: i ? C.indigo : ink, stag: 0.018 }));
  if (b < 24.7) { ctx.save(); ctx.globalAlpha = P(b, 20.1, 0.4, E.lin) * (1 - clear); for (let h = 9; h <= 17; h++) { const p = P(b, 20.1 + (h - 9) * 0.05, 0.5); ctx.fillStyle = rgba(C.indigo, 0.22); ctx.fillRect(x0 - 20, HY(h) - 1.5, (w + 40) * p, 3); setFont(ctx, 36, 560, F.u); ctx.fillStyle = T.light['ink-muted']; ctx.textAlign = 'right'; ctx.fillText(`${h}:00`, x0 - 36, HY(h) + 13); } ctx.restore(); }
  const L = limp(19.99); if (b < 24.7) DAY.forEach((v, i) => {
    const at = 20 + HOOK[i], h = (v.z - v.a) * 104 - 10, k = hit(b, [at], 7), to = { x: cx, y: HY((v.a + v.z) / 2), w, h, r: 30, fill: v.c, rot: 0 }; if (i === 2 && b < at - 0.3) return;
    const o = mixBar(i < 2 ? { ...L[i], fill: b < 20.02 ? C.white : C.indigo } : { ...to, y: -300, rot: -0.5, w: 390, h: 100, fill: C.white }, to, P(b, at - (i === 1 ? 0.6 : i ? 0.3 : 0.0), i === 1 ? 0.6 : 0.3, i ? E.in3 : E.outX)); o.h *= 1 - 0.18 * k; o.w *= 1 + 0.03 * k; o.x -= clear * (1300 + i * 200); bar(o);
    ctx.save(); ctx.globalAlpha = P(b, at + 0.05, 0.2, E.lin); ctx.textAlign = 'left'; ctx.fillStyle = C.ink; setFont(ctx, 54, 740); ctx.fillText(v.s, o.x - w / 2 + 40, o.y + 18); ctx.restore();
  });
  // the reply rises, the gaps fly in as its list, and Send folds it into the ball
  const arrive = spring(b, 23.95, 0.95, 5), n = DROP.filter((q) => b >= q).length, fold = P(b, SENT + 0.15, 0.75, E.io3), kk = hit(b, DROP, 7), press = P(b, SENT - 0.12, 0.12, E.in3) * (1 - P(b, SENT, 0.25)), cy = CARD.y + (1 - arrive) * 1500 + kk * 14, mid = { x: CX, y: lerp(CARD.y + CARD.h / 2, 1000, fold) };
  ['One reply'].forEach((s) => type(s, { b, in: 24.3, out: SENT + 0.2, size: 210, x: CX - 14, y: 450, color: ink, stag: 0.025 }));
  if (b > 23.95 && fold < 1) { const s = lerp(1, 0.085, fold); ctx.save(); ctx.translate(mid.x, mid.y + (1 - arrive) * 1500 + kk * 14); ctx.rotate((1 - arrive) * 0.16 + fold * 3 - 0.008 * kk); ctx.scale(s, s); const g = clamp((fold - 0.3) / 0.5); ctx.globalAlpha = 1 - g; blit(replyCard(n), -CARD.w / 2, -CARD.h / 2); ctx.globalAlpha = 1; if (g > 0) bar({ x: 0, y: 0, w: CARD.w, h: lerp(CARD.h, CARD.w, g), r: lerp(40, CARD.w / 2, g), fill: C.gold, a: g }); ctx.restore(); }
  FREE.forEach((g, i) => {
    const at = FIND[i], grow = spring(b, at, 1.3, 5.5), fly = P(b, DROP[i] - 0.7, 0.7, E.io3), gone = P(b, DROP[i], 0.3, E.lin); if (b < at || gone >= 1) return;
    const o = mixBar({ x: cx, y: HY(g.a + 0.5), w: Math.max(80, w * grow), h: 94, r: 30, fill: C.gold }, { x: CARD.x + 400, y: cy + LINE(i) - 16, w: 680, h: 70, r: 20, fill: C.gold }, fly); o.y -= Math.sin(fly * Math.PI) * 130; o.a = 1 - gone; solid(o, 14 * Math.sin(fly * Math.PI));
    ctx.save(); ctx.globalAlpha = P(b, at + 0.06, 0.12, E.lin) * (1 - gone); ctx.fillStyle = C.ink; setFont(ctx, lerp(54, 46, fly), 780); ctx.fillText(g.t, o.x - o.w / 2 + 40, o.y + 18); ctx.textAlign = 'right'; ctx.globalAlpha *= 1 - fly; ctx.fillText('free', o.x + o.w / 2 - 40, o.y + 18); ctx.restore();
  });
  const g = (i) => ({ x: 800 - i * 60, y: HY(FREE[i].a) + 8, r: 40 }), sb = { x: CARD.x + 200, y: CARD.y + 668, r: 36 }, wait = { x: 930, y: 560, r: 40 }; let d, l = FIND[0];
  if (b < 22.5) d = b < 21.5 ? hop(b, { x: 540, y: REST.y, r: 40 }, { x: 540, y: HY(9) - 40, r: 40 }, 20, 1.5, 300) : hop(b, { x: 540, y: HY(9) - 40, r: 40 }, g(0), 21.6, 0.9, 150); else if (b < 23) d = hop(b, g(0), g(1), 22.5, 0.5, 90); else if (b < 23.5) { d = hop(b, g(1), g(2), 23, 0.5, 90); l = 23; } else if (b < 27.2) { d = hop(b, g(2), wait, 23.6, 0.7, 200); l = 23.5; } else { d = hop(b, wait, sb, 27.2, 0.8, 60); l = SENT; }
  const a = P(b, SENT + 0.1, 0.2, E.lin); if (a < 1) dot(d.x, d.y + press * 8, d.r * (1 - a), GOLD_D, ...land(b, l)); const u = (b - SENT) / 0.8; if (u > 0 && u < 1) ring(sb.x, sb.y, 40 + 620 * E.out3(u), 26 * (1 - u), GOLD_D, 1 - u);
}

// ---------------------------------------------------------------- 28.9-38: serve, and match
const ACE = 30;
function sAce(b) {
  const me = { x: lerp(CX, 560, 0.5), y: BOT + 300 * (1 - spring(b, 28.7, 1.1, 5)), w: 390, h: 100, fill: C.white, rot: 0 }, k = hit(b, [ACE], 6), wind = P(b, 29.4, 0.45, E.io3) * (1 - P(b, 29.85, 0.15, E.in3));
  me.y += 70 * wind - 90 * k; me.w += 130 * k; me.h -= 22 * k;
  if (b < ACE) { fillBg(C.paper); glow(W, 200, 1100, C.lilac, 0.4); glow(0, H, 1000, '#C3A4F0', 0.35); const u = clamp((b - 28.9) / 1.1), y = lerp(1000, BOT - 80, u) - 4 * 560 * u * (1 - u); paddle({ ...me, fill: C.indigo }, 'You', C.white); ball(CX, y, 40, C.gold); return; }
  const [sx, sy] = shake(b, [ACE, 31], 30); ctx.save(); ctx.translate(sx, sy); fillBg(C.paper); flood(b, ACE, CX, BOT - 80, () => fillBg(YOU), 0.4); if (b > 30.45) flood(b, 30.45, CX, -40, () => fillBg(SAM), 0.5);
  const up = (b - ACE) / 0.42; if (up < 2) for (let i = 0; i < 9; i++) { const q = clamp(up - i * 0.07, 0, 9); bar({ x: CX + (i - 4) * 110, y: lerp(BOT, -400, q * (0.8 + rand(i) * 0.5)), w: 22, h: 420, fill: C.white, a: 0.28 }); }
  const dive = spring(b, 30.3, 0.8, 3), sam = { x: lerp(840, 720, clamp(dive)), y: TOP + 10, w: 390, h: 100, rot: 0.55 * (b < 30.3 ? 0 : Math.exp(-(b - 30.3) * 1.6) * Math.cos((b - 30.3) * 9)), fill: C.white }, off = P(b, 33.5, 0.45, E.in3); sam.y -= off * 900 - (b > 31 ? 14 * kickEnv(b) : 0); if (b > 31) pulse(b, C.white, 0.14, P(b, 31, 0.5)); me.y += off * 900;
  paddle(sam, 'Sam', SAM); paddle(me, 'You', YOU); if (up < 1.2) { bar({ x: CX, y: lerp(BOT - 80, -500, up), w: 62, h: 420, fill: C.gold }); }
  const p = spring(b, 31, 1.1, 5); if (b >= 31) { ctx.save(); ctx.translate(700, TOP + 90 - off * 1100); ctx.scale(p, p); ctx.rotate((1 - p) * 0.3); ctx.translate(-700, -TOP - 90); solid({ x: CX, y: 850, w: 900, h: 560, r: 90, fill: C.white }, 20); ctx.fillStyle = C.white; ctx.beginPath(); ctx.moveTo(620, 600); ctx.lineTo(700, TOP + 84); ctx.lineTo(790, 600); ctx.fill(); ctx.textAlign = 'center'; const z = fit(['1pm works!'], 790, 300); setFont(ctx, z); ctx.fillStyle = C.ink; ctx.fillText('1pm works!', CX, 840); setFont(ctx, 82, 620); ctx.fillStyle = T.light['ink-muted']; ctx.fillText('See you Friday', CX, 985); ctx.restore(); }
  ctx.restore();
}
const WORDS = [['Game', YOU], ['Set', RUST], ['Meeting', GREEN]];
function sMatch(b) {
  fillBg(SAM); const size = 262, x = 84, Y = (i) => 740 + i * 240, [sx, sy] = shake(b, [34, 34.75, 35.5, 36.5], 20), on = WORDS.filter((_, i) => b >= 34 + HOOK[i]).length, last = on - 1;
  if (last > 0) fillBg(WORDS[last - 1][1]); if (last >= 0) flood(b, 34 + HOOK[last], 300, Y(last) - 80, () => fillBg(WORDS[last][1]), 0.4); pulse(b, C.white, 0.14, 1 - P(b, 37.5, 0.5, E.in3));
  ctx.save(); ctx.translate(sx, sy); const wd = fit(['Meeting'], 830, size); WORDS.forEach(([s], i) => type(s, { b, in: 34 + HOOK[i], out: 37.6, size: wd, x, y: Y(i), align: 'left', mode: 'slam' }));
  const e = stopAt('Meeting', wd, x, Y(2), 'left'), from = { x: 980, y: -60, r: 40 }; if (b > 35.6) { const d = hop(b, from, e, 35.6, 0.9, 60), f = P(b, 37.55, 0.45, E.in3); ball(d.x, d.y, d.r * (1 - f), C.gold, land(b, 36.5)); const u = (b - 36.5) / 1; if (u > 0 && u < 1) ring(e.x, e.y, 30 + 500 * E.out3(u), 22 * (1 - u), C.gold, 1 - u); }
  ctx.restore();
}

// ---------------------------------------------------------------- 38-48: closing card, then back to the first serve
function sClose(b) {
  const E0 = endCard(b, 38, true), m = E0.dot, pr = hit(b, [40.5, 42.5, 44.5, 46.5], 3), go = P(b, 46.9, 0.98, E.io3), A = [paddleAt(-0.12, false), null, paddleAt(-0.12, true)];
  if (b >= 46.9) [0, 2].forEach((i) => { bar({ ...mixBar({ ...E0.bars[i], rot: -Math.PI / 2, w: E0.bars[i].h, h: E0.bars[i].w, a: 1 }, A[i], go), rot: lerp(-Math.PI / 2, 0, go) }); });
  if (b < 39.7) return; const d = b < 40.5 ? hop(b, { x: 1160, y: 100, r: m.r }, m, 39.7, 0.8, 90) : b < 46.9 ? m : hop(b, m, { x: HITS[0].x, y: edge(HITS[0]), r: 40 }, 46.9, 0.98, 120);
  [40.5, 44.5].forEach((q) => { const u = (b - q) / 1.4; if (u > 0 && u < 1) ring(m.x, m.y, m.r + 320 * E.out3(u), 12 * (1 - u), C.gold, 1 - u); }); dot(d.x, d.y, d.r * (1 + 0.18 * pr), C.gold, ...land(b, 40.5));
}
function draw(b) {
  if (b > BEATS - 0.12) b -= BEATS;
  if (b < STOP) sRally(b); else if (b < 20) sTired(b); else if (b < 28.95) sDay(b); else if (b < 34) sAce(b); else if (b < 38) sMatch(b); else sClose(b);
}
