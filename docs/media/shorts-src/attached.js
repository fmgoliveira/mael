/*
 * Short 5, "As attached": a small horror film. The mail goes out without its file, the thread turns sour, the tape rewinds
 * to the moment of sending, and this time the check (PreSendDialog.svelte) stops it. 36.5 beats at 124 BPM.
 */
const BPM = 124, BEATS = 36.5, DURATION = (BEATS * 60) / BPM;
const SEND = 4, REW = 12, STOP = 14.5, ASK = 15.6, BACKB = 19, CLIP = 20.75, GO = 22, OUT = 26.5, KW = 940, KH = 640;
const compose = (n, clip) => tex(`comp${n}${clip}`, KW, KH, (g, w, h) => {
  const k = T.light; face(g, w, h, 44); txt(g, 'To', 48, 86, 38, k['ink-subtle']); g.fillStyle = k['accent-soft']; rr(g, 116, 40, 186, 68, 34); g.fill(); avatar(g, 'Ana', 150, 74, 24, AV[3]); txt(g, 'Ana', 188, 87, 37, k['accent-ink'], 600); g.fillStyle = k.line; g.fillRect(40, 138, w - 80, 3);
  const s = 'Hi Ana,\nthe report is attached.'.slice(0, n).split('\n'); txt(g, s[0], 48, 224, 62, k.ink, 480); if (s[1] !== undefined) { const i = s[1].indexOf('att'), a = i < 0 ? s[1] : s[1].slice(0, i); setFont(g, 62, 480, F.u); const x = 48 + g.measureText(a).width; if (i >= 0) { const q = s[1].slice(i); const z = g.measureText(q).width; g.fillStyle = C.gold; rr(g, x - 10, 256, z + 20, 82, 16); g.fill(); txt(g, q, x, 318, 62, k.ink, 480); } txt(g, a, 48, 318, 62, k.ink, 480); }
  if (clip) { g.fillStyle = rgba(k.ink, 0.06); rr(g, 48, 388, 470, 92, 24); g.fill(); icon(g, 'paperclip', 72, 410, 48, k.accent, 2.2); txt(g, 'Q4 report.pdf', 136, 448, 42, k.ink, 600); }
  g.fillStyle = k.line; g.fillRect(40, 512, w - 80, 3); g.fillStyle = k.accent; rr(g, 40, 538, 226, 80, 20); g.fill(); icon(g, 'send', 70, 558, 40, k['on-accent'], 2); txt(g, 'Send', 128, 593, 44, k['on-accent'], 640); [['paperclip', 320], ['image', 400], ['link', 480]].forEach(([ic, x]) => icon(g, ic, x, 556, 44, k['ink-muted'], 1.8));
}, 1.6, 110);
const LEN = 31, SB = { x: CX - KW / 2 + 190, y: 900 - KH / 2 + 580, r: 36 };
function card(n, clip, x, y, rot, s = 1) { ctx.save(); ctx.translate(x, y); ctx.rotate(rot); ctx.scale(s, s); blit(compose(n, clip), -KW / 2, -KH / 2); ctx.restore(); }
const CHAT = [[6, 'Ana', ["Where's the file?"], 1], [7.5, 'You', ['Oops!', 'Attached now'], 0], [9, 'Ana', ['Still no file'], 1], [10, 'You', ['Sorry!!!'], 0], [11, 'Ana', ['…'], 1]], CY0 = [300, 560, 880, 1120, 1390];
function first(b) {
  const gloom = P(b, 5.8, 6, E.lin); fillBg(mix(PLUM, '#2A0A1E', gloom)); glow(CX, 500, 1100, '#FF9AC4', 0.35 * (1 - gloom)); const fly = P(b, SEND + 0.12, 0.8, E.in3), pr = hit(b, [SEND], 8);
  ['Ever sent', 'this one?'].forEach((s, i) => type(s, { b, in: -2, out: 3.5, size: 176, x: CX, y: 330 + i * 160, stag: 0.015 }));
  if (b > SEND) rush((b - SEND) * 3000, 0.5 * (1 - P(b, 5.3, 0.7, E.lin))); const n = Math.round(lerp(21, LEN, clamp((b - 0.3) / 1.6))); if (fly < 1) { card(n, 0, CX + fly * 90, 900 + pr * 12 - fly * 1900, 0.006 * Math.sin(b * 2) + fly * 0.25, 1 - 0.3 * fly); if (b < 2.4 && frac(b * 2) < 0.6) { /* caret */ } }
  if (b < SEND + 0.3) { const d = hop(b, { x: 1160, y: 1500, r: 36 }, SB, 3, 1, 160); ball(d.x, d.y, d.r * (1 - P(b, SEND + 0.05, 0.2)), C.gold, land(b, SEND)); } const u = (b - SEND) / 0.8; if (u > 0 && u < 1) ring(SB.x, SB.y, 30 + 560 * E.out3(u), 26 * (1 - u), C.gold, 1 - u);
  type('Sent!', { b, in: 4.7, out: 5.75, size: 330, x: CX - 10, y: 900, mode: 'slam' });
  const [sx, sy] = shake(b, CHAT.map((c) => c[0]), 20); ctx.save(); ctx.translate(sx, sy); CHAT.forEach(([t, who, s, left], i) => bubble(s, left ? 70 : 1010, CY0[i], i === 4 ? 300 : i === 0 ? 860 : 740, b < t ? 0 : spring(b, t, 1.3, 5), left ? '#fff' : C.indigo, left ? C.ink : C.white, left)); ctx.restore();
}
/** The tape runs backwards: torn into strips, with the colours bleeding. */
function rewind(b) {
  const u = (b - REW) / (STOP - REW), t = lerp(REW, SEND - 0.06, E.io3(u)); first(t); const c = work, S = SCALE, wob = Math.sin(u * Math.PI); ctx.save(); ctx.setTransform(1, 0, 0, 1, 0, 0);
  for (let i = 0; i < 24; i++) { const y = (i * H) / 24, dx = (rand(i + Math.floor(b * 16) * 31) - 0.5) * 170 * wob * (rand(i * 3 + Math.floor(b * 16)) > 0.55); if (Math.abs(dx) > 2) ctx.drawImage(c, 0, y * S, W * S, (H / 24) * S, dx * S, y * S, W * S, (H / 24) * S); } ctx.restore();
  for (let i = 0; i < 3; i++) { const y = ((b * 900 + i * 730) % (H + 200)) - 100; ctx.fillStyle = rgba(C.white, 0.16 * wob); ctx.fillRect(0, y, W, 26 + 30 * i); } ctx.fillStyle = rgba(C.ink, 0.28 * wob); ctx.fillRect(0, 0, W, H);
  ctx.save(); ctx.globalAlpha = clamp(u * 10) * (1 - P(u, 0.93, 0.07, E.lin)); const p = 1 + 0.06 * Math.sin(b * 14); ctx.translate(CX, 900); ctx.scale(p, p); ctx.fillStyle = C.gold; [-1, 1].forEach((q) => { ctx.beginPath(); ctx.moveTo(q * 105 - 105, 0); ctx.lineTo(q * 105 + 95, -130); ctx.lineTo(q * 105 + 95, 130); ctx.fill(); }); ctx.textAlign = 'center'; setFont(ctx, 170, 800); ctx.fillText('Rewind', -5, 320); ctx.restore();
}
const askTex = () => tex('ask', 960, 560, (g, w, h) => { const k = T.light; face(g, w, h, 44); icon(g, 'alert', 48, 42, 52, k['account-6'], 2); txt(g, 'Before you send', 122, 86, 46, k.ink, 660); g.fillStyle = k.line; g.fillRect(0, 130, w, 3); txt(g, 'You mention an attachment,', 48, 222, 59, k.ink, 620); txt(g, 'but nothing is attached.', 48, 296, 59, k.ink, 620); txt(g, 'Your message says “attached”.', 48, 366, 40, k['ink-muted']); txt(g, 'Send anyway', 500, 486, 42, k.ink, 560, { align: 'center' }); g.fillStyle = k.accent; rr(g, 668, 428, 244, 94, 22); g.fill(); txt(g, 'Go back', 790, 490, 44, k['on-accent'], 640, { align: 'center' }); }, 1.6, 110);
function second(b) {
  const sent = b >= GO; fillBg(PLUM); flood(b, STOP, SB.x, SB.y, () => fillBg(C.gold), 0.35); if (sent) { flood(b, GO, SB.x, SB.y, () => { fillBg(GREEN); rush((b - GO) * 3000, 0.45 * (1 - P(b, 23.5, 0.7, E.lin))); pulse(b, C.white, 0.14, P(b, 23, 0.5)); }, 0.45); }
  const [sx, sy] = shake(b, [STOP, ASK, CLIP], 26), dim = P(b, ASK, 0.3, E.lin) * (1 - P(b, BACKB, 0.3, E.lin)), fly = P(b, GO + 0.1, 0.8, E.in3), snap = hit(b, [CLIP], 6); ctx.save(); ctx.translate(sx, sy);
  type('Wait', { b, in: STOP, out: BACKB + 0.2, size: 380, x: CX - 30, y: 480, color: C.ink, mode: 'slam' }); const e = stopAt('Wait', 380, CX - 30, 480); type('Fixed it', { b, in: CLIP, out: GO - 0.1, size: 240, x: CX, y: 450, color: C.ink, stag: 0.02 });
  if (fly < 1) card(LEN, b >= CLIP ? 1 : 0, CX + fly * 90, 900 + snap * 16 - fly * 1900, (b < ASK ? 0.02 * Math.sin(b * 30) * Math.exp(-(b - STOP) * 3) : 0) + fly * 0.25, 1 - 0.3 * fly);
  const di = spring(b, ASK, 1.15, 4.6), dn = P(b, BACKB + 0.08, 0.4, E.in3); if (b > ASK && dn < 1) { ctx.save(); ctx.globalAlpha = 0.5 * dim; ctx.fillStyle = C.gold; ctx.fillRect(0, 560, W, 760); ctx.restore(); const pr = hit(b, [BACKB], 8); ctx.save(); ctx.translate(CX, 960 + (1 - di) * 1200 + dn * 1500); ctx.rotate((1 - di) * 0.2 - 0.02 + 0.01 * Math.sin(b * 2)); ctx.scale(1 - 0.03 * pr, 1 - 0.03 * pr); blit(askTex(), -480, -280); ctx.restore(); }
  // one stroke draws the clip, then it snaps onto the mail
  const dr = P(b, 19.4, 0.8, E.io3), sn = P(b, CLIP - 0.35, 0.35, E.in3); if (dr > 0 && b < CLIP) { const s = lerp(680, 48, sn), x = lerp(CX, CX - KW / 2 + 96, sn), y = lerp(880, 900 - KH / 2 + 434, sn); ctx.save(); ctx.setLineDash([70 * dr, 200]); icon(ctx, 'paperclip', x - s / 2, y - s / 2, s, sn > 0.5 ? C.indigo : PLUM, 2.8); ctx.restore(); }
  const gb = { x: 860, y: 1160, r: 36 }; let d, l; if (b < 18) { d = b < ASK - 0.5 ? hop(b, { ...SB }, e, STOP, 0.6, 200) : e; l = STOP + 0.6; } else if (b < 19.4) { d = hop(b, e, gb, 18, 1, 160); l = BACKB; } else { d = hop(b, gb, SB, 21, 1, 220); l = GO; } ball(d.x, d.y, d.r * (1 - P(b, GO + 0.05, 0.2)), b < GO ? PLUM : C.gold, land(b, l)); ctx.restore();
  [BACKB, GO].forEach((t) => { const u = (b - t) / 0.8, q = t === GO ? SB : gb; if (u > 0 && u < 1) ring(q.x, q.y, 30 + 560 * E.out3(u), 26 * (1 - u), t === GO ? C.gold : PLUM, 1 - u); });
  type('Sent', { b, in: 22.9, out: 26.1, size: 330, x: CX - 30, y: 560, mode: 'slam' }); if (b > 23.1) { const w = stopAt('Sent', 330, CX - 30, 560), q = hop(b, { x: 1160, y: 200, r: 60 }, w, 23.1, 0.7, 80); ball(q.x, q.y, q.r * (1 - P(b, 26, 0.3)), C.gold, land(b, 23.8)); }
  bubble(['Got it, thanks!'], 70, 760 + P(b, 26.05, 0.45, E.in3) * 1300, 900, b < 24.2 ? 0 : spring(b, 24.2, 1.2, 5), '#fff', C.ink, 1);
}
function draw(b) { if (b < REW) first(b); else if (b < STOP) rewind(b); else if (b < OUT) second(b); else closing(b, OUT, () => first(0)); }
