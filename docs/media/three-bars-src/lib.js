/* Small deterministic motion toolkit: easing, type, capsules, and textured quads in 3D (WebGL2). */
/** The stage is 1920x1080 unless the page sets another size first (the Shorts are vertical). */
const [W, H] = window.STAGE || [1920, 1080], CX = W / 2, CY = H / 2, PERSP = 1900;
const TAU = Math.PI * 2;

// ---------------------------------------------------------------- maths and easing
const clamp = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x));
const lerp = (a, b, t) => a + (b - a) * t;
const frac = (x) => x - Math.floor(x);
const rand = (n) => frac(Math.sin(n * 127.1 + 311.7) * 43758.5453);
const E = {
  lin: (t) => t,
  in3: (t) => t * t * t,
  out3: (t) => 1 - (1 - t) ** 3,
  io3: (t) => (t < 0.5 ? 4 * t * t * t : 1 - (-2 * t + 2) ** 3 / 2),
  inX: (t) => (t <= 0 ? 0 : 2 ** (10 * t - 10)),
  outX: (t) => (t >= 1 ? 1 : 1 - 2 ** (-10 * t)),
  ioX: (t) => (t <= 0 ? 0 : t >= 1 ? 1 : t < 0.5 ? 2 ** (20 * t - 10) / 2 : (2 - 2 ** (-20 * t + 10)) / 2),
  back: (t) => 1 + 2.4 * (t - 1) ** 3 + 1.4 * (t - 1) ** 2,
};
/** Progress of beat b through [a, a + d], eased. */
const P = (b, a, d, e = E.outX) => e(clamp((b - a) / d));
/** Damped spring from 0 to 1 starting at beat a. */
const spring = (b, a, freq = 1.6, damp = 4.2) => (b < a ? 0 : 1 - Math.exp(-damp * (b - a)) * Math.cos(TAU * freq * (b - a)));
/** Impulse that jumps to 1 at each time in list and decays. */
const hit = (b, list, k = 5) => list.reduce((m, a) => (b >= a ? Math.max(m, Math.exp(-(b - a) * k)) : m), 0);
const kickEnv = (b, k = 5) => Math.exp(-frac(b) * k);
/** The hook: bar i (0-2) or the dot (3) inside every four-beat bar. */
const HOOK = [0, 0.75, 1.5, 2.5];
const hookEnv = (i, b, k = 3.2) => {
  const x = b % 4 - HOOK[i];
  return x >= 0 ? Math.exp(-x * k) : Math.exp(-(x + 4) * k);
};
const hex = (c) => [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16));
const mix = (a, b, t) => { const p = hex(a), q = hex(b); return '#' + p.map((v, i) => Math.round(lerp(v, q[i], clamp(t))).toString(16).padStart(2, '0')).join(''); };
const rgba = (c, a) => { const p = hex(c); return `rgba(${p[0]},${p[1]},${p[2]},${a})`; };

// ---------------------------------------------------------------- palette (brand + design/tokens.json)
const T = {};
for (const theme of ['light', 'dark']) { T[theme] = {}; for (const t of TOKENS.color.tokens) T[theme][t.name] = t.value[theme]; }
const C = { ink: T.dark['bg-canvas'], paper: T.light['bg-canvas'], white: '#FFFFFF', indigo: T.light.accent, sky: T.dark.accent, lilac: '#8FA2FF', violet: '#6E58D8', gold: '#FFD36B',
  personal: T.dark['account-1'], work: T.dark['account-2'], old: T.dark['account-3'], green: T.light.done, amber: T.light['account-6'] };

// ---------------------------------------------------------------- 2D helpers (all take the target context)
let ctx, SCALE = 1;
function fillBg(c) { ctx.fillStyle = c; ctx.fillRect(0, 0, W, H); }
function grad(x0, y0, x1, y1, ...stops) { const g = ctx.createLinearGradient(x0, y0, x1, y1); stops.forEach((s, i) => g.addColorStop(i / (stops.length - 1), s)); return g; }
function brandBg() { fillBg(grad(0, 0, W, H, C.lilac, C.violet)); }
function rr(c, x, y, w, h, r) { c.beginPath(); c.roundRect(x, y, w, h, Math.max(0, Math.min(r, w / 2, h / 2))); }
/** A bar is {x, y, w, h, rot, r, fill, a}: centre based, fully rounded unless r is set. */
function bar(o) {
  if (o.w <= 0 || o.h <= 0 || o.a === 0) return;
  ctx.save(); ctx.translate(o.x, o.y); if (o.rot) ctx.rotate(o.rot);
  ctx.globalAlpha *= o.a ?? 1; ctx.fillStyle = o.fill || C.white;
  rr(ctx, -o.w / 2, -o.h / 2, o.w, o.h, o.r ?? 1e4); ctx.fill(); ctx.restore();
}
const mixBar = (p, q, t) => {
  const o = {}; for (const k of ['x', 'y', 'w', 'h']) o[k] = lerp(p[k], q[k], t);
  o.rot = lerp(p.rot || 0, q.rot || 0, t); o.a = lerp(p.a ?? 1, q.a ?? 1, t);
  o.r = lerp(p.r ?? Math.min(p.w, p.h) / 2, q.r ?? Math.min(q.w, q.h) / 2, t);
  o.fill = p.fill === q.fill ? p.fill : mix(p.fill || C.white, q.fill || C.white, t); return o;
};
function dot(x, y, r, fill = C.gold, sx = 1, sy = 1, rot = 0) {
  if (r <= 0) return; ctx.save(); ctx.translate(x, y); ctx.rotate(rot); ctx.scale(sx, sy);
  ctx.fillStyle = fill; ctx.beginPath(); ctx.arc(0, 0, r, 0, TAU); ctx.fill(); ctx.restore();
}
function glow(x, y, r, c, a) { if (a <= 0) return; const g = ctx.createRadialGradient(x, y, 0, x, y, r); g.addColorStop(0, rgba(c, a)); g.addColorStop(0.35, rgba(c, a * 0.38)); g.addColorStop(1, rgba(c, 0)); ctx.fillStyle = g; ctx.fillRect(x - r, y - r, 2 * r, 2 * r); }
function ring(x, y, r, w, c, a = 1) { if (w <= 0 || a <= 0 || r <= 0) return; ctx.save(); ctx.globalAlpha *= a; ctx.strokeStyle = c; ctx.lineWidth = w; ctx.beginPath(); ctx.arc(x, y, r, 0, TAU); ctx.stroke(); ctx.restore(); }
function withClipCircle(x, y, r, fn) { if (r <= 0) return; ctx.save(); ctx.beginPath(); ctx.arc(x, y, r, 0, TAU); ctx.clip(); fn(); ctx.restore(); }

/** The mark's geometry (brand.ts units) placed so that unit (ux, uy) sits at (x, y). */
const MARK = [{ x: 3.25, y: 15, h: 30, a: 0.6 }, { x: 15.25, y: 13, h: 26, a: 0.8 }, { x: 27.25, y: 17, h: 34, a: 1 }];
const markBars = (ox, oy, s, fill = C.white, solid = false) => MARK.map((m) => ({ x: ox + m.x * s, y: oy + m.y * s, w: 6.5 * s, h: m.h * s, a: solid ? 1 : m.a, fill }));
const markDot = (ox, oy, s) => ({ x: ox + 37.6 * s, y: oy - 1.5 * s, r: 4.2 * s });
const LOGO = new Path2D(BRAND.text);
/** Moves a bar's height about its foot, so bars dance on the baseline like an equaliser. */
const dance = (o, k) => ({ ...o, y: o.y - (o.h * k) / 2, h: o.h * (1 + k) });

// ---------------------------------------------------------------- icons (web/src/lib/components/icons.ts)
const iconPaths = {}; for (const k in ICONS) { iconPaths[k] = new Path2D(); for (const d of ICONS[k]) iconPaths[k].addPath(new Path2D(d)); }
function icon(c, name, x, y, size, color, sw = 1.6) {
  c.save(); c.translate(x, y); c.scale(size / 24, size / 24); c.strokeStyle = color; c.lineWidth = sw; c.lineCap = c.lineJoin = 'round'; c.stroke(iconPaths[name]); c.restore();
}

// ---------------------------------------------------------------- type
const F = { d: 'Bricolage', u: 'Inter', m: 'monospace' };
function setFont(c, size, wt = 700, fam = F.d, track) { c.font = `${wt} ${size}px ${fam}`; c.letterSpacing = `${(track ?? (fam === F.d ? -0.04 : -0.012)) * size}px`; c.textBaseline = 'alphabetic'; }
function measure(s, size, wt, fam, track) { setFont(ctx, size, wt, fam, track); return ctx.measureText(s).width; }
/**
 * Kinetic line. Letters rise out of the baseline (or slam in from the camera), and leave upwards.
 * o: {b, in, out, size, x, y, align, color, wt, fam, mode: 'rise'|'slam'|'drop', stag}
 */
function type(s, o) {
  const { b, size, x, y } = o; const t0 = o.in ?? -99, t1 = o.out ?? 1e9;
  if (b < t0 || b > t1 + 1) return;
  const wt = o.wt ?? 800, fam = o.fam ?? F.d, w = measure(s, size, wt, fam, o.track), stag = o.stag ?? 0.035;
  const left = x - w * ({ left: 0, center: 0.5, right: 1 }[o.align || 'center']);
  ctx.save(); ctx.fillStyle = o.color || C.white;
  if (o.mode === 'slam') {
    const p = P(b, t0, 0.42, E.outX), q = P(b, t1, 0.28, E.in3), sc = lerp(2.6, 1, p) * lerp(1, 0.86, q);
    ctx.globalAlpha *= clamp((b - t0) / 0.09) * (1 - q); ctx.translate(x, y - size * 0.35); ctx.scale(sc, sc); ctx.translate(-x, -(y - size * 0.35));
    ctx.fillText(s, left, y); ctx.restore(); return;
  }
  ctx.beginPath(); ctx.rect(left - size, y - size * 1.02, w + 2 * size, size * 1.32); ctx.clip();
  [...s].forEach((ch, i) => {
    if (ch === ' ') return;
    const lx = left + (i ? ctx.measureText(s.slice(0, i + 1)).width - ctx.measureText(ch).width : 0);
    const p = o.mode === 'drop' ? spring(b, t0 + i * stag, 1.5, 6) : P(b, t0 + i * stag, 0.6, E.outX), q = P(b, t1 + i * stag * 0.5, 0.4, E.in3);
    const dy = (1 - p) * size * (o.mode === 'drop' ? -1.3 : 1.3) - q * size * 1.35;
    ctx.save(); ctx.translate(lx, y + dy); ctx.rotate((1 - p) * 0.22); ctx.fillText(ch, 0, 0); ctx.restore();
  });
  ctx.restore();
}

// ---------------------------------------------------------------- textures: UI drawn once, reused everywhere
const texCache = new Map();
/** Cached drawing of w x h units (plus padding for shadows and clean edges) at `res` pixels per unit. */
function tex(key, w, h, draw, res = 1.6, pad = 4) {
  if (!texCache.has(key)) {
    const c = document.createElement('canvas'); c.width = Math.ceil((w + 2 * pad) * res); c.height = Math.ceil((h + 2 * pad) * res);
    const g = c.getContext('2d'); g.scale(res, res); g.translate(pad, pad); draw(g, w, h); texCache.set(key, { c, w, h, pad, fw: c.width / res, fh: c.height / res });
  }
  return texCache.get(key);
}
/** Draws a texture flat in 2D with its top-left unit corner at (x, y). */
function blit(t, x, y, s = 1, a = 1) { ctx.save(); ctx.globalAlpha *= a; ctx.drawImage(t.c, x - t.pad * s, y - t.pad * s, t.fw * s, t.fh * s); ctx.restore(); }

// ---------------------------------------------------------------- 3D
/** Rigid transform: scale, then roll (rz), pitch (rx), yaw (ry), then translate. +z is towards the camera. */
function xf(o, parent) {
  const s = o.s ?? 1, cz = Math.cos(o.rz || 0), sz = Math.sin(o.rz || 0), cx = Math.cos(o.rx || 0), sx = Math.sin(o.rx || 0), cy = Math.cos(o.ry || 0), sy = Math.sin(o.ry || 0);
  return (x, y, z = 0) => {
    x *= s; y *= s; z *= s;
    [x, y] = [x * cz - y * sz, x * sz + y * cz]; [y, z] = [y * cx - z * sx, y * sx + z * cx]; [x, z] = [x * cy + z * sy, -x * sy + z * cy];
    const p = [x + (o.x || 0), y + (o.y || 0), z + (o.z || 0)]; return parent ? parent(...p) : p;
  };
}
const project = ([x, y, z]) => { const w = (PERSP - z) / PERSP; return [CX + x / w, CY + y / w, w]; };
/** Outline of a rounded rectangle centred on (x, y). */
function rrPoly(x, y, w, h, r, n = 9) {
  r = Math.min(r, w / 2, h / 2); const pts = [];
  [[1, -1, -90], [1, 1, 0], [-1, 1, 90], [-1, -1, 180]].forEach(([a, b, d]) => { for (let i = 0; i <= n; i++) { const t = ((d + (90 * i) / n) * Math.PI) / 180; pts.push([x + a * (w / 2 - r) + r * Math.cos(t), y + b * (h / 2 - r) + r * Math.sin(t)]); } });
  return pts;
}
function poly(M, pts, z, fill) {
  ctx.beginPath(); for (let i = 0; i < pts.length; i++) { const p = project(M(pts[i][0], pts[i][1], z)); if (p[2] < 0.04) return; i ? ctx.lineTo(p[0], p[1]) : ctx.moveTo(p[0], p[1]); }
  ctx.closePath(); ctx.fillStyle = fill; ctx.fill();
}
/** Extruded rounded slab: side colour shades from s0 (back) to s1 (front). */
function slab(M, x, y, w, h, r, depth, face, s0, s1) {
  const pts = rrPoly(x, y, w, h, r), n = Math.max(2, Math.ceil(depth / 3));
  for (let i = 0; i < n; i++) poly(M, pts, (-depth * (n - i)) / n, mix(s0, s1, i / n));
  poly(M, pts, 0, face);
}

const GL = (() => {
  const cv = document.createElement('canvas'); let gl, prog, loc, dirty = false; const texs = new Map();
  function init() {
    cv.width = W * SCALE; cv.height = H * SCALE;
    gl = cv.getContext('webgl2', { premultipliedAlpha: true, preserveDrawingBuffer: true, antialias: false, alpha: true });
    const sh = (ty, s) => { const o = gl.createShader(ty); gl.shaderSource(o, s); gl.compileShader(o); if (!gl.getShaderParameter(o, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(o)); return o; };
    prog = gl.createProgram();
    gl.attachShader(prog, sh(gl.VERTEX_SHADER, `#version 300 es
      in vec4 p; in vec2 t; out vec2 v; void main(){ gl_Position=p; v=t; }`));
    gl.attachShader(prog, sh(gl.FRAGMENT_SHADER, `#version 300 es
      precision highp float; in vec2 v; uniform sampler2D s; uniform float a; uniform vec4 tint; out vec4 o;
      void main(){ vec4 c=texture(s,v,-0.6); c.rgb=mix(c.rgb,tint.rgb*c.a,tint.a); o=c*a; }`));
    gl.linkProgram(prog); gl.useProgram(prog);
    loc = { p: gl.getAttribLocation(prog, 'p'), t: gl.getAttribLocation(prog, 't'), a: gl.getUniformLocation(prog, 'a'), tint: gl.getUniformLocation(prog, 'tint') };
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.enableVertexAttribArray(loc.p); gl.vertexAttribPointer(loc.p, 4, gl.FLOAT, false, 24, 0); gl.enableVertexAttribArray(loc.t); gl.vertexAttribPointer(loc.t, 2, gl.FLOAT, false, 24, 16);
    gl.enable(gl.BLEND); gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA); gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true); gl.viewport(0, 0, cv.width, cv.height); gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT);
  }
  function bind(t) {
    if (texs.has(t)) return gl.bindTexture(gl.TEXTURE_2D, texs.get(t));
    const g = gl.createTexture(); texs.set(t, g); gl.bindTexture(gl.TEXTURE_2D, g); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, t.c); gl.generateMipmap(gl.TEXTURE_2D);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  }
  /** Texture with its unit corner at (x, y, z) in the space of transform M. */
  function quad(t, M, x, y, z = 0, a = 1, s = 1, tint = null, ta = 0) {
    if (a <= 0.003) return; if (!gl) init();
    const x0 = x - t.pad * s, y0 = y - t.pad * s, x1 = x0 + t.fw * s, y1 = y0 + t.fh * s, v = [];
    for (const [px, py, u, w] of [[x0, y0, 0, 0], [x1, y0, 1, 0], [x0, y1, 0, 1], [x1, y1, 1, 1]]) {
      const q = project(M(px, py, z)); if (q[2] < 0.04) return; v.push((q[0] / CX - 1) * q[2], (1 - q[1] / CY) * q[2], 0, q[2], u, w);
    }
    bind(t); gl.uniform1f(loc.a, clamp(a)); const c = tint ? hex(tint).map((k) => k / 255) : [0, 0, 0]; gl.uniform4f(loc.tint, ...c, ta);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(v), gl.STREAM_DRAW); gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4); dirty = true;
  }
  /** Composites everything drawn since the last flush onto the 2D canvas. */
  function flush(alpha = 1) { if (!dirty) return; ctx.save(); ctx.globalAlpha *= alpha; ctx.drawImage(cv, 0, 0, W, H); ctx.restore(); gl.clear(gl.COLOR_BUFFER_BIT); dirty = false; }
  return { quad, flush };
})();

// ---------------------------------------------------------------- shared by the scenes
const GOLD_D = '#F0A800';
const shake = (b, list, amp) => { const k = hit(b, list, 6) * amp; return [Math.sin(b * 61) * k, Math.cos(b * 47) * k]; };
const fmt = (n) => Math.round(n).toLocaleString('en-US');
function flood(b, at, x, y, paint, d = 0.55) { const p = P(b, at, d, E.out3); if (p >= 1) paint(); else withClipCircle(x, y, p * 2300, paint); }
/** Text whose full stop is the gold dot. Returns the dot position. */
function stopAt(s, size, x, y, align = 'center', wt = 800) { const w = measure(s, size, wt); const l = x - w * { left: 0, center: 0.5, right: 1 }[align]; return { x: l + w + size * 0.12, y: y - size * 0.075, r: size * 0.085 }; }
/** Dot travelling from p to q as a hop that lands exactly at beat a + d. */
function hop(b, p, q, a, d, height) { const u = clamp((b - a) / d); return { x: lerp(p.x, q.x, u), y: lerp(p.y, q.y, u) - 4 * height * u * (1 - u), r: lerp(p.r, q.r, u) }; }
const land = (b, at) => { const k = hit(b, [at], 9); return [1 + 0.5 * k, 1 - 0.4 * k]; };

// ---------------------------------------------------------------- frame loop; the page defines draw(beat), BPM and DURATION
/** Renders beat b into the output canvas, averaging `sub` exposures over `shutter` of a frame. */
let out, octx, work;
function setup(scale) { SCALE = scale; out = document.getElementById('out'); work = document.createElement('canvas'); for (const c of [out, work]) { c.width = W * scale; c.height = H * scale; } octx = out.getContext('2d', { alpha: false }); ctx = work.getContext('2d', { alpha: false }); }
const probe = document.createElement('canvas'); [probe.width, probe.height] = [W / 10, H / 10]; const pctx = probe.getContext('2d', { willReadFrequently: true });
const thumb = () => { pctx.drawImage(work, 0, 0, probe.width, probe.height); return pctx.getImageData(0, 0, probe.width, probe.height).data; };
function expose(t) { ctx.setTransform(SCALE, 0, 0, SCALE, 0, 0); ctx.globalAlpha = 1; ctx.textAlign = 'left'; ctx.shadowColor = 'transparent'; draw((Math.min(t, DURATION - 1e-4) * BPM) / 60); }
function render(t, fps = 60, sub = 1, shutter = 0.6) {
  const at = (i) => t + (i / sub) * (shutter / fps), put = (i) => { octx.globalAlpha = 1 / (i + 1); octx.drawImage(work, 0, 0); };
  expose(t); put(0); if (sub < 2) return;
  // near-still frames need no blur: compare the first and last exposure before paying for the rest
  const p = thumb(); expose(at(sub - 1)); const q = thumb(); let peak = 0; for (let i = 0; i < p.length; i++) peak = Math.max(peak, Math.abs(p[i] - q[i])); put(1);
  if (peak > 5) for (let i = 1; i < sub - 1; i++) { expose(at(i)); put(i + 1); }
}
window.READY = (async () => { await Promise.all([400, 600, 800].flatMap((w) => [document.fonts.load(`${w} 40px Bricolage`), document.fonts.load(`${w} 40px Inter`)])); return true; })();
