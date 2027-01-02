/*
 * Short 2, "Find Lena's email": a game for the viewer. Three inboxes, five seconds (ten beats at 120 BPM). Her mail
 * really does pass by, at SEEN. Then the three become one list and the noise folds away, as in SmartInbox.svelte.
 */
const BPM = 120, BEATS = 38, DURATION = (BEATS * 60) / BPM;
const GO = 3, TIME = 13, SEEN = 8.6, BACK = 15, DROP = 18, FOLD = 21, LAND = 24, OUT = 28;
const N = (s, acc) => s.split('|').map((x) => { const [a, b] = x.split(':'); return [a, b, acc, 1]; });
const BOXES = [
  { s: 'Work', acc: 2, n: 1204, rows: N('Build bot:Pipeline passed|Leo Fischer:Team lunch|Cloud bill:Your invoice is ready|Jira:12 updates|Elena Foster:Parking spaces|HR portal:Please confirm|Design Weekly:Issue 88|Leonard F.:Fwd: Fwd: Agenda|Calendar:Event moved|Lina Fisher:Out of office|Ticket desk:Case closed|Build bot:Pipeline failed', 2) },
  { s: 'Personal', acc: 1, n: 862, rows: N('Daily Deals:Only today!|Harbor Bank:Your statement|Streamly:New this week|Lara Fields:Yoga on Monday|Gadget Hour:Top ten chargers|Parcel Co:Out for delivery|Fit Club:We miss you|Lena Fischer:Can you call me today?|Pizza Nord:2 for 1|Social:You have 9 alerts|Ellen Fisk:Book club|Shoe Shop:Last chance', 1) },
  { s: 'That old one', acc: 3, n: 3310, rows: N('Forum digest:31 new posts|Old Bank:Terms changed|Lenny F.:Chain letter|Coupons:Expires soon|Game Hub:Your friends play|Survey:5 minutes?|Leona Finch:Photos 2014|Photo Box:Memories|Alumni:Reunion|Lotto News:Almost!|Cinema:New releases|Travel Co:Fares from 19', 3) },
];
const PY = (i) => 590 + i * 352, PH = 334, HEAD = 76, VIS = PH - HEAD, LENA = 7, LOOP = 12 * ROWH;
/** Scroll of inbox i, in pixels. Inbox 1 has Lena in the middle of its window at beat SEEN. */
const roll = (i, b) => { const q = Math.min(b, TIME), back = i === 1 ? P(b, BACK, 0.7, E.io3) : 0, v = [235, 215, 255][i], at = (x) => (i === 1 ? LENA * ROWH + ROWH / 2 - VIS / 2 + (x - SEEN) * v : 300 + x * v * (i ? 1 : -1)); return lerp(at(q), at(SEEN), back); };
/** She passes once: on the lap before the clock starts, her place is taken. */
const DECOY = ['Lennart Falk', 'Hiking trip', 1, 1];
function inbox(i, b, dim, slide) {
  const X = BOXES[i], y = PY(i), off = ((roll(i, b) % LOOP) + LOOP) % LOOP, c = T.dark['account-' + X.acc]; ctx.save(); ctx.translate(slide, 0); ctx.globalAlpha = 1 - dim;
  solid({ x: CX, y: y + PH / 2, w: 1000, h: PH, r: 36, fill: '#fff' }, 16); ctx.save(); rr(ctx, 40, y, 1000, PH, 36); ctx.clip();
  for (let k = -1; k < 4; k++) { const n = Math.floor(off / ROWH) + k, q = ((n % 12) + 12) % 12, m = i === 1 && q === LENA && b < 5.5 ? DECOY : X.rows[q]; blit(bigRow(m), 60, y + HEAD + n * ROWH - off); }
  ctx.fillStyle = c; ctx.fillRect(40, y, 1000, HEAD); setFont(ctx, 46, 780); ctx.fillStyle = C.ink; ctx.fillText(X.s, 76, y + 54); ctx.textAlign = 'right'; setFont(ctx, 40, 700); ctx.fillText(fmt(X.n + (b < TIME ? b * 7 : TIME * 7)) + ' unread', 1004, y + 53); ctx.restore(); ctx.restore();
}
function sHunt(b) {
  const late = b >= TIME, heat = P(b, GO + 4, 6, E.lin), [sx, sy] = shake(b, [TIME, BACK + 0.7], 26); fillBg(mix(C.indigo, '#8E2F6B', late ? 1 : heat * 0.9)); if (late) flood(b, TIME, 880, 340, () => fillBg(C.ink), 0.4);
  ctx.save(); ctx.translate(sx, sy); const found = P(b, BACK + 0.6, 0.3, E.lin), out = P(b, 17.5, 0.5, E.in3);
  [0, 1, 2].forEach((i) => inbox(i, b, i === 1 ? 0 : 0.72 * found, (i % 2 ? 1 : -1) * 1200 * out));
  const t1 = ['Find', "Lena's email"], sz = 150; if (b < TIME) t1.forEach((s, n) => type(s, { b, in: -2, size: sz, x: 60, y: 375 + n * 142, align: 'left', wt: 800 }));
  type('Time!', { b, in: TIME, out: 14.7, size: 300, x: 60, y: 470, align: 'left', mode: 'slam' }); type('Right here', { b, in: BACK + 0.5, out: 17.4, size: 190, x: 60, y: 450, align: 'left', color: C.gold, stag: 0.02 });
  // the clock: the dot goes round once a second
  const cx = 912, cy = 330, r = 92, left = Math.ceil((TIME - b) / 2 - 1e-6), run = b >= GO && !late; if (b < BACK) { const pop = run ? hit(b, [3, 5, 7, 9, 11], 4) : 0; ctx.save(); ctx.globalAlpha = 1 - P(b, TIME, 0.2, E.lin); ring(cx, cy, r, 12, C.white, 0.3); ctx.strokeStyle = C.gold; ctx.lineWidth = 14; ctx.lineCap = 'round'; ctx.beginPath(); ctx.arc(cx, cy, r, -TAU / 4, -TAU / 4 + TAU * clamp((TIME - b) / 10)); ctx.stroke(); ctx.textAlign = 'center'; setFont(ctx, 120 * (1 + 0.3 * pop), 800); ctx.fillStyle = C.white; ctx.fillText(String(clamp(left, 1, 5)), cx - 3, cy + 42); ctx.restore(); }
  const a = -TAU / 4 + (run ? ((b - GO) / 2) * TAU : 0), home = { x: cx + Math.cos(a) * r, y: cy + Math.sin(a) * r, r: 24 }, ly = PY(1) + HEAD + VIS / 2, mark = { x: 956, y: ly, r: 30 };
  if (b >= BACK + 0.6) { const p = spring(b, BACK + 0.7, 1.3, 5); ctx.save(); ctx.globalAlpha = 1 - out; ctx.strokeStyle = C.gold; ctx.lineWidth = 14; rr(ctx, lerp(520, 30, p), ly - 74, lerp(40, 1020, p), 148, 40); ctx.stroke(); ctx.restore(); }
  const d = b < BACK ? (late ? { x: cx, y: cy + 30 * Math.abs(Math.sin((b - TIME) * 5)) * Math.exp(-(b - TIME)), r: 24 + 20 * P(b, TIME, 0.3) } : home) : hop(b, { x: cx, y: cy, r: 44 }, mark, BACK, 0.7, 120); ball(d.x + out * 1200, d.y, d.r, C.gold, land(b, BACK + 0.7)); ctx.restore();
}
// one list: people and noise by time, then the noise folds into its three rows
const MIX = [['Lena Fischer', 'Can you call me today?', 1, 1], ['Daily Deals', 'Only today!', 1, 1], ['Build bot', 'Pipeline passed', 2, 1], ['Tomás Rivera', 'Lunch Thursday?', 1, 1], ['Design sync', 'Invitation: Thu 14:00', 2, 1], ['Maya Okafor', 'Design sync notes', 2, 1], ['Forum digest', '31 new posts', 3, 1], ['Harbor Bank', 'Your statement', 1, 1], ['Hana Sato', 'Re: Contract draft', 3, 1]];
const FOLDTO = { 'Daily Deals': 2, 'Build bot': 1, 'Design sync': 0, 'Forum digest': 2, 'Harbor Bank': 1 }, FC = [{ ...CATS[1], n: 1 }, { ...CATS[2], n: 2, from: 'Build bot, Harbor Bank' }, { ...CATS[3], n: 2, from: 'Daily Deals, Forum digest' }], LY = 560, L0 = LY + 120;
const foldTex = (i) => tex('fold' + i, 940, 100, (g, w) => { const c = FC[i], k = T.light; g.fillStyle = k[`label-${c.tk}-bg`]; g.beginPath(); g.arc(58, 50, 34, 0, TAU); g.fill(); icon(g, c.ic, 38, 30, 40, k[`label-${c.tk}-ink`]); const s = txt(g, c.name, 116, 64, 41, k.ink, 660); txt(g, c.from, 134 + s, 63, 31, k['ink-subtle'], 430, { max: w - 250 - s }); txt(g, String(c.n), w - 72, 63, 36, k['ink-muted'], 520, { align: 'right' }); icon(g, 'chevron-down', w - 56, 34, 34, k['ink-subtle']); }, 1.4, 4);
function sOne(b) {
  fillBg(C.ink); const [sx, sy] = shake(b, [DROP, LAND], 20); flood(b, DROP, CX, 1000, brandBg, 0.45); ctx.save(); ctx.translate(sx, sy);
  const inn = spring(b, DROP, 1, 5), off = P(b, 27.45, 0.5, E.in3), fo = P(b, FOLD, 0.8, E.io3), f2 = P(b, FOLD + 0.1, 0.9, E.ioX); ctx.translate(0, off * 1700);
  solid({ x: CX, y: LY + 530, w: 1000 * lerp(0.4, 1, inn), h: 1060, r: 44, fill: '#fff' }, 22); ctx.save(); ctx.globalAlpha = P(b, DROP + 0.1, 0.3, E.lin); txtIn('All inboxes', 84, LY + 82, 60); ctx.restore();
  [0, 1, 2].forEach((i) => { const p = P(b, FOLD - 0.1 + i * 0.12, 0.5, E.back); if (b > FOLD - 0.1) { const k = 1 + 0.05 * hit(b, [FOLD + 0.55 + i * 0.1], 6); ctx.save(); ctx.translate(CX, L0 + 50 + i * 106); ctx.scale(k, k); blit(foldTex(i), -470, -50 - (1 - p) * 30, 1, clamp(p)); ctx.restore(); } });
  let ppl = 0; MIX.forEach((m, i) => {
    const at = DROP + 0.25 + i * 0.16, q = P(b, at, 0.6, E.outX), dir = m[2] === 1 ? 1 : m[2] === 2 ? -1 : 0; if (b < at) { if (!(m[0] in FOLDTO)) ppl++; return; }
    let x = 70 + (1 - q) * dir * 1100, y = L0 + i * 104 + (1 - q) * (dir ? 0 : 1000), a = 1, s = 1; if (y > LY + 1000) a = 0;
    if (m[0] in FOLDTO) { const f = P(b, FOLD + i * 0.03, 0.6, E.io3); y = lerp(y, L0 + FOLDTO[m[0]] * 106, f); s = lerp(1, 0.4, f); x = lerp(x, 300, f); a *= 1 - P(b, FOLD + 0.35 + i * 0.03, 0.3, E.lin); } else { y = lerp(y, L0 + 352 + ppl * 124, f2); ppl++; if (i === MIX.length - 1) a = 1; }
    if (a <= 0) return; const hot = i ? 0 : spring(b, LAND, 1.2, 5); if (hot > 0) { const k = 1 + 0.05 * hot; solid({ x: CX, y: y + 56, w: 970 * k, h: 136 * hot, r: 40, fill: C.gold }, 16); s *= k; x -= 25 * hot; y -= 4 * hot; } blit(bigRow(m), x, y, s, a);
  });
  const head = (s, a, z, c) => type(s, { b, in: a, out: z, size: fit([s], 940, 190), x: CX, y: 440, color: c, stag: 0.018 }); head('Or: one inbox', DROP + 0.1, 20.8, C.white); head('Noise, folded', FOLD, 23.7, C.white); head('There she is', LAND, 27.3, C.gold);
  const y = L0 + 352 + 56, d = hop(b, { x: 1180, y: 300, r: 34 }, { x: 956, y, r: 34 }, LAND - 0.9, 0.9, 180); if (b > LAND - 0.9) { ball(d.x, d.y, d.r, C.indigo, land(b, LAND)); const u = (b - LAND) / 0.9; if (u > 0 && u < 1) ring(956, y, 30 + 600 * E.out3(u), 24 * (1 - u), C.gold, 1 - u); } ctx.restore();
}
function txtIn(s, x, y, size) { setFont(ctx, size, 780); ctx.fillStyle = C.ink; ctx.fillText(s, x, y); }
function draw(b) { if (b < DROP) sHunt(b); else if (b < OUT) sOne(b); else closing(b, OUT, () => sHunt(0)); }
