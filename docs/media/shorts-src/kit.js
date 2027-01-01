/*
 * Shared by the Shorts: a vertical stage of 1080x1920. Words stay between y 250 and 1400, where the Shorts
 * interface does not cover them, and right of x 920 only above y 1000 (the like and comment buttons sit below).
 */
const RUST = '#D4592A', GREEN = '#137A50', PLUM = '#C9407A', TEAL = '#1F7D8F';
/** Largest size at which every line fits in w. */
const fit = (lines, w, max, wt = 800) => Math.min(max, (w * 100) / Math.max(...lines.map((l) => measure(l, 100, wt))));
/** A bar with a hard drop shadow, so it stands off a flat colour field. */
function solid(o, sh = 14, a = 0.22) { bar({ ...o, x: o.x + sh * 0.6, y: o.y + sh, fill: C.ink, a: a * (o.a ?? 1) }); bar(o); }
function ball(x, y, r, c = C.gold, k = [1, 1], rot = 0) { dot(x + 8, y + 14, r, rgba(C.ink, 0.22), ...k, rot); dot(x, y, r, c, ...k, rot); }
/** Word set letter by letter; letters near the ball are shoved out of its way. */
function shoved(lines, size, cx, cy, color, B, reach = 270) {
  setFont(ctx, size); const lh = size * 0.94, y0 = cy - ((lines.length - 1) * lh) / 2 + size * 0.34;
  lines.forEach((s, n) => {
    setFont(ctx, size); const left = cx - ctx.measureText(s).width / 2;
    [...s].forEach((ch, i) => {
      if (ch === ' ') return; const cw = ctx.measureText(ch).width, lx = left + ctx.measureText(s.slice(0, i + 1)).width - cw / 2, ly = y0 + n * lh, dx = lx - B.x, dy = ly - size * 0.34 - B.y, d = Math.hypot(dx, dy) || 1, p = clamp(1 - d / reach) ** 1.5;
      ctx.save(); ctx.translate(lx + (dx / d) * p * 84, ly + (dy / d) * p * 120); ctx.rotate((dx / d) * p * 0.5); ctx.fillStyle = color; ctx.fillText(ch, -cw / 2, 0); ctx.restore();
    });
  });
}

/** What the closing card says. Change it here for all five. */
const END = { line: ['All your accounts', 'in one inbox'], small: 'Free, open source, self-hosted', url: 'github.com/fmgoliveira/mael', cta: 'Full film linked below' };
/** Closing card, 10 beats from `t`: the bars land on the hook, the dot pings, and the card clears by beat 9. */
function endCard(b, t) {
  const u = b - t, H3 = HOOK, s = 10, ox = CX - 41 * s, oy = 470, out = P(u, 8.9, 0.5, E.in3), [sx, sy] = shake(u, H3.slice(0, 3), 16);
  fillBg(C.ink); glow(CX, 680, 1000, C.indigo, (0.5 * P(u, 0, 1) + 0.14 * hit(u, H3, 3)) * (1 - out)); pulse(u, C.indigo, 0.5, P(u, 0, 0.6) * (1 - out)); ctx.save(); ctx.translate(sx, sy);
  const mv = P(u, 2.45, 0.6, E.ioX), dx = (1 - mv) * (41 - 20.9) * s, dy = (1 - mv) * 220, B = markBars(ox + dx, oy + dy, s);
  B.forEach((m, i) => { const f = P(u, H3[i] - 0.22, 0.22, E.in3), k = hit(u, [H3[i]], 6); if (u < H3[i] - 0.22 || u > 8.9) return; m.y -= (1 - f) * 1300; bar({ ...dance(m, -0.16 * k + 0.16 * hookEnv(i, u) * (u > 3.5)), w: m.w * (1 + 0.3 * k) }); });
  ctx.save(); ctx.beginPath(); ctx.rect(ox, oy - 12 * s, 90 * s, 42.8 * s); ctx.clip(); ctx.translate(ox, oy + (1 - P(u, 2.85, 0.5) + out) * 60 * s); ctx.scale(s, s); ctx.fillStyle = C.white; ctx.fill(LOGO); ctx.restore();
  END.line.forEach((l, i) => type(l, { b: u, in: 3 + i * 0.25, out: 8.7, size: 104, x: CX, y: 960 + i * 108, stag: 0.015 }));
  type(END.small, { b: u, in: 3.7, out: 8.7, size: 40, x: CX, y: 1136, wt: 480, fam: F.u, color: T.dark['ink-muted'], stag: 0.006 });
  type(END.url, { b: u, in: 3.5, out: 8.7, size: fit([END.url], 900, 80, 760), x: CX, y: 1244, wt: 760, color: C.gold, stag: 0.01 });
  const c = spring(u, 4, 1.2, 5) * (1 - out), nod = Math.abs(Math.sin(u * Math.PI)) * 9; if (u > 4 && c > 0.02) { ctx.save(); ctx.translate(CX, 1368); ctx.scale(c, c); bar({ x: 0, y: 0, w: 690, h: 112, fill: C.gold }); ctx.textAlign = 'left'; setFont(ctx, 50, 760); ctx.fillStyle = C.ink; ctx.fillText(END.cta, -295, 17); ctx.strokeStyle = C.ink; ctx.lineWidth = 9; ctx.lineCap = ctx.lineJoin = 'round'; ctx.beginPath(); ctx.moveTo(282, -24 + nod); ctx.lineTo(282, 20 + nod); ctx.moveTo(262, 2 + nod); ctx.lineTo(282, 22 + nod); ctx.lineTo(302, 2 + nod); ctx.stroke(); ctx.restore(); }
  ctx.restore(); return { bars: B, dot: markDot(ox + dx, oy + dy, s) };
}
/** Ghost equaliser along the foot of a colour field: rhythm for the part the interface covers. */
function pulse(b, c = C.white, a = 0.14, k = 1) { for (let i = 0; i < 9; i++) { const h = k * (180 + 260 * rand(i * 3.3) + 330 * hookEnv(i % 3, b) + 170 * kickEnv(b, 4)); bar({ x: 60 + i * 120, y: H + 60 - h / 2, w: 78, h, fill: c, a }); } }
