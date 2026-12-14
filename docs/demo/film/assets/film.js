/* cƒ hero film. Every frame is a pure function of t (seconds). */
(() => {
  const DUR = 30.0;
  const FW = 1920;
  const FH = 1080;
  const $ = (id) => document.getElementById(id);

  // ---------- math ----------
  const clamp = (v, a = 0, b = 1) => Math.min(b, Math.max(a, v));
  const lerp = (a, b, t) => a + (b - a) * t;
  const seg = (t, a, b) => clamp((t - a) / (b - a));
  const smooth = (t) => {
    t = clamp(t);
    return t * t * (3 - 2 * t);
  };
  const expoOut = (t) => {
    t = clamp(t);
    return t >= 1 ? 1 : 1 - Math.pow(2, -10 * t);
  };
  const p3Out = (t) => 1 - Math.pow(1 - clamp(t), 3);
  const p4Out = (t) => 1 - Math.pow(1 - clamp(t), 4);
  const p3In = (t) => Math.pow(clamp(t), 3);
  const p2In = (t) => Math.pow(clamp(t), 2);
  const p2InOut = (t) => {
    t = clamp(t);
    return t < 0.5 ? 2 * t * t : 1 - Math.pow(-2 * t + 2, 2) / 2;
  };
  const p3InOut = (t) => {
    t = clamp(t);
    return t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2;
  };
  const sineInOut = (t) => 0.5 - 0.5 * Math.cos(Math.PI * clamp(t));
  const TAU = Math.PI * 2;
  const PI = Math.PI;

  // Steffen monotone cubic through keyframes: C1 smooth, never overshoots.
  function curve(keys, ch) {
    const xs = keys.map((k) => k.t);
    const ys = keys.map((k) => k[ch]);
    const n = xs.length;
    const m = new Array(n).fill(0);
    const sgn = (v) => (v > 0 ? 1 : v < 0 ? -1 : 0);
    for (let i = 1; i < n - 1; i++) {
      const h0 = xs[i] - xs[i - 1];
      const h1 = xs[i + 1] - xs[i];
      const s0 = (ys[i] - ys[i - 1]) / h0;
      const s1 = (ys[i + 1] - ys[i]) / h1;
      const p = (s0 * h1 + s1 * h0) / (h0 + h1);
      m[i] = (sgn(s0) + sgn(s1)) * Math.min(Math.abs(s0), Math.abs(s1), 0.5 * Math.abs(p)) || 0;
    }
    if (n > 1) {
      const h = xs[1] - xs[0];
      m[0] = ((3 * (ys[1] - ys[0])) / h - m[1]) / 2;
      const hl = xs[n - 1] - xs[n - 2];
      m[n - 1] = ((3 * (ys[n - 1] - ys[n - 2])) / hl - m[n - 2]) / 2;
    }
    return (t) => {
      if (t <= xs[0]) return ys[0];
      if (t >= xs[n - 1]) return ys[n - 1];
      let i = 0;
      while (t > xs[i + 1]) i++;
      const h = xs[i + 1] - xs[i];
      const u = (t - xs[i]) / h;
      const u2 = u * u;
      const u3 = u2 * u;
      return (
        (2 * u3 - 3 * u2 + 1) * ys[i] +
        (u3 - 2 * u2 + u) * h * m[i] +
        (-2 * u3 + 3 * u2) * ys[i + 1] +
        (u3 - u2) * h * m[i + 1]
      );
    };
  }

  // ---------- story clock (seconds) ----------
  const T = {
    typeEnd: 4.0,
    select: 4.06,
    del: 4.3,
    keysStart: 4.28, // keycaps rise
    ctrlDown1: 4.56,
    fDown1: 4.64,
    rec0: 4.66, // recording starts
    tileOut: 5.0, // eyes slide out of the notch
    eyesOpen: 5.18,
    // show and say
    lastLift: 10.86,
    stopKeys: 14.26,
    ctrlDown2: 14.5,
    fDown2: 14.58,
    stop0: 15.12, // eyes fold
    ready: 0.8, // seconds of spin before the check
    card0: 16.42,
    pasteKeys: 17.52,
    cmdDown: 17.78,
    vDown: 17.86,
    paste: 17.92,
    pasteEnd: 18.5,
    send: 18.8,
    sentEnd: 19.18,
    fly0: 19.6,
    fly1: 20.8,
    reply0: 21.75,
    diff: 23.35,
    fix0: 23.45,
    fix1: 24.25,
    lock0: 25.35, // eyes return
    expand0: 25.6,
    expand1: 26.15,
    glance: 26.6,
    swap: 26.85,
    settle0: 27.0,
    settle1: 27.6,
    claim0: 27.2,
    keysEnd: 27.62,
  };
  const INK_FADE0 = T.lastLift + 3.0;
  const INK_FADE1 = INK_FADE0 + 0.42;

  // ---------- geometry ----------
  // World: the laptop screen's top-left sits at (138, 54). Screen px = 1.5 per point,
  // so the 48 px notch is the 32-unit notch of src/eyes.rs.
  const SX = 138;
  const SY = 54;
  const H = 48; // notch height in screen px (32 units)
  const UNIT = H / 32;
  const NOTCH_LEFT = 692;
  const TILE = { x0: NOTCH_LEFT - 1.7 * H, x1: NOTCH_LEFT + 0.53 * H, y0: 0, y1: H };
  const EYE = { x: TILE.x0 + 1.04 * H, y: H - 0.57 * H }; // screen px
  const world = (sx, sy) => ({ x: sx + SX, y: sy + SY });

  // ---------- camera ----------
  const camKeys = [
    { t: 0.0, x: 950, y: 548, s: 0.95 },
    { t: 4.15, x: 1372, y: 792, s: 1.5 },
    { t: 4.62, x: 1378, y: 796, s: 1.52 },
    { t: 5.22, x: 800, y: 98, s: 5.6 },
    { t: 5.86, x: 799, y: 96, s: 5.82 },
    { t: 6.42, x: 700, y: 760, s: 1.55 },
    { t: 12.08, x: 708, y: 766, s: 1.59 },
    { t: 12.9, x: 900, y: 532, s: 1.0 },
    { t: 14.58, x: 904, y: 529, s: 1.025 },
    { t: 15.14, x: 800, y: 98, s: 5.6 },
    { t: 17.86, x: 799, y: 96, s: 5.88 },
    { t: 18.5, x: 1296, y: 804, s: 1.45 },
    { t: 18.8, x: 1300, y: 790, s: 1.46 },
    { t: 19.22, x: 1306, y: 700, s: 1.48 },
    { t: 20.16, x: 2560, y: 350, s: 0.355 },
    { t: 20.92, x: 2580, y: 346, s: 0.349 },
    { t: 21.62, x: 1427, y: 769, s: 1.18 },
    { t: 21.85, x: 1249, y: 810, s: 1.34 },
    { t: 24.2, x: 1237, y: 803, s: 1.365 },
    { t: 25.0, x: 958, y: 544, s: 0.95 },
    { t: 25.45, x: 950, y: 536, s: 0.965 },
    { t: 26.3, x: 870, y: 360, s: 1.28 },
    { t: DUR, x: 860, y: 340, s: 1.34 },
  ];
  const camX = curve(camKeys, "x");
  const camY = curve(camKeys, "y");
  const camL = curve(
    camKeys.map((k) => ({ t: k.t, l: Math.log(k.s) })),
    "l",
  );
  const camAt = (t) => ({ x: camX(t), y: camY(t), s: Math.exp(camL(t)) });
  const project = (cam, w) => ({ x: (w.x - cam.x) * cam.s + FW / 2, y: (w.y - cam.y) * cam.s + FH / 2 });

  // ---------- pointer and ink (screen px) ----------
  const bez = (p0, p1, p2, p3, u) => {
    const a = 1 - u;
    return {
      x: a * a * a * p0.x + 3 * a * a * u * p1.x + 3 * a * u * u * p2.x + u * u * u * p3.x,
      y: a * a * a * p0.y + 3 * a * a * u * p1.y + 3 * a * u * u * p2.y + u * u * u * p3.y,
    };
  };
  const sample = (fn, n) => Array.from({ length: n + 1 }, (_, i) => fn(i / n));
  const P = (x, y) => ({ x, y });

  // A rough, human loop around the low "Start trial" button.
  const circlePts = sample((u) => {
    const th = (200 / 180) * PI + u * TAU * 1.09;
    const wob = 1 + 0.035 * Math.sin(2 * th + 0.8) + 0.018 * Math.sin(5 * th + 0.3);
    const rx = 186 * wob;
    const ry = 62 * wob * (1 + 0.06 * u);
    const rot = (-3.5 * PI) / 180;
    const cx = 590 + 12 * u;
    const cy = 871 - 7 * u;
    const ex = Math.cos(th) * rx;
    const ey = Math.sin(th) * ry;
    return P(cx + ex * Math.cos(rot) - ey * Math.sin(rot), cy + ex * Math.sin(rot) + ey * Math.cos(rot));
  }, 140);
  const arrowPts = sample((u) => bez(P(774, 846), P(822, 790), P(704, 770), P(520, 789), u), 70);
  const headPts = (() => {
    const a = P(549, 768);
    const b = P(517, 789);
    const c = P(547, 807);
    return [...sample((u) => P(lerp(a.x, b.x, u), lerp(a.y, b.y, u) + Math.sin(u * PI) * 1.5), 14), ...sample((u) => P(lerp(b.x, c.x, u) + Math.sin(u * PI) * 1.2, lerp(b.y, c.y, u)), 14).slice(1)];
  })();
  const underPts = sample((u) => P(lerp(836, 1084, u), 853 + 3 * Math.sin(u * PI * 1.3) - 4 * u), 50);

  const strokes = [
    { id: "ink-circle", t0: 6.88, t1: 7.8, pts: circlePts, ease: (u) => 0.72 * u + 0.28 * sineInOut(u) },
    { id: "ink-arrow", t0: 8.06, t1: 8.5, pts: arrowPts, ease: (u) => 0.55 * u + 0.45 * sineInOut(u) },
    { id: "ink-head", t0: 8.64, t1: 8.86, pts: headPts, ease: (u) => 0.6 * u + 0.4 * sineInOut(u) },
    { id: "ink-under", t0: 10.46, t1: T.lastLift, pts: underPts, ease: (u) => 0.5 * u + 0.5 * sineInOut(u) },
  ];
  const strokeAt = (s, u) => {
    const f = clamp(u) * (s.pts.length - 1);
    const i = Math.floor(f);
    const a = s.pts[i];
    const b = s.pts[Math.min(i + 1, s.pts.length - 1)];
    return P(lerp(a.x, b.x, f - i), lerp(a.y, b.y, f - i));
  };

  // Pointer moves between strokes: [t0, t1, from, c1, c2, to, ease]
  const moves = [
    [0.0, 1.75, P(452, 610), P(520, 700), P(585, 830), P(604, 874), p2InOut],
    [5.28, 5.78, P(604, 874), P(560, 860), P(470, 836), P(424, 822), p2InOut],
    [5.98, 6.62, P(424, 822), P(470, 842), P(560, 872), P(598, 866), p2InOut],
    [6.62, 6.88, P(598, 866), P(540, 852), P(450, 838), circlePts[0], p2InOut],
    [7.8, 8.06, circlePts[circlePts.length - 1], P(560, 820), P(720, 852), arrowPts[0], p2InOut],
    [8.5, 8.64, arrowPts[arrowPts.length - 1], P(574, 782), P(588, 772), headPts[0], p2InOut],
    [9.72, 10.46, headPts[headPts.length - 1], P(700, 860), P(780, 900), underPts[0], p3InOut],
    [11.6, 12.9, underPts[underPts.length - 1], P(1000, 760), P(820, 700), P(742, 708), p2InOut],
    [23.0, 24.0, P(742, 708), P(700, 790), P(560, 950), P(470, 968), p2InOut],
  ];

  function pointerAt(t) {
    for (const s of strokes) {
      if (t >= s.t0 && t <= s.t1) return strokeAt(s, s.ease(seg(t, s.t0, s.t1)));
    }
    let last = moves[0][2];
    for (const m of moves) {
      if (t < m[0]) return last;
      if (t <= m[1]) return bez(m[2], m[3], m[4], m[5], m[6](seg(t, m[0], m[1])));
      last = m[5];
    }
    return last;
  }

  // ---------- eyes (a faithful port of Face::paint in src/eyes.rs) ----------
  function blink(age) {
    const t = ((age % 22.7) + 22.7) % 22.7;
    let v = 0;
    for (const start of [3.1, 8.4, 8.69, 12.8, 19.7]) {
      const d = t - start;
      v = Math.max(v, smooth(d / 0.057) * (1 - smooth((d - 0.069) / 0.097)));
    }
    return v;
  }

  function gazeFor(t) {
    const p = pointerAt(t - 0.04);
    const dx = (p.x - EYE.x) / UNIT;
    const dy = -(p.y - EYE.y) / UNIT;
    const gain = 7.25 / Math.sqrt(dx * dx + dy * dy + 85 * 85);
    return { x: dx * gain, y: dy * gain };
  }

  function stopFace(face, elapsed, readyAt) {
    const MERGE = 0.115;
    const spinTime = Math.min(Math.max(readyAt == null ? Infinity : readyAt, 0.18), elapsed);
    face.merge = smooth(elapsed / MERGE);
    face.spin = (Math.max(spinTime - MERGE, 0) * TAU) / 0.58;
    face.finish = smooth((elapsed - spinTime) / 0.15);
  }

  // Draw the face centred at (cx, cy) in frame px with k frame px per unit (y up in units).
  function paintFace(ctx, f, cx, cy, k) {
    const point = (x, y) => [cx + x * k, cy - y * k];
    const a = Math.atan2(f.gaze.y, f.gaze.x);
    const d = Math.max(Math.hypot(f.gaze.x, f.gaze.y), 0.001);
    const closed = Math.max(f.blink, f.squint);
    const r = 8.3;
    const p = 5.55 * (1 - 0.999 * closed);
    const outer = Math.acos(clamp((r * r + d * d - p * p) / (2 * r * d), -1, 1));
    const inner = Math.acos(clamp((r * r - d * d - p * p) / (2 * p * d), -1, 1));
    const m = f.merge;
    const flat = (1 - m) * Math.max(0.92 * f.blink, 0.84 * f.squint);
    ctx.fillStyle = "#fff";
    ctx.strokeStyle = "#fff";
    for (const side of [-1, 1]) {
      const start = a + PI;
      const target = side < 0 ? PI : 0;
      const turn = ((((target - start + PI) % TAU) + TAU) % TAU) - PI;
      const angle = start + turn * m - f.spin;
      ctx.beginPath();
      if (m < 1) {
        for (const [rad, cut, offset, winding] of [
          [r, outer, 0, 1],
          [p, inner, d, -1],
        ]) {
          const radius = rad + (7.5 + 1.45 * winding - rad) * m;
          const span = (PI - cut) * (1 - m) + 1.31 * m;
          for (let i = 0; i <= 48; i++) {
            const theta = angle + (i / 24 - 1) * span * winding;
            const x = Math.cos(theta) * radius + Math.cos(angle - PI) * offset * (1 - m);
            const y = Math.sin(theta) * radius + Math.sin(angle - PI) * offset * (1 - m);
            const arc = (1 - Math.pow(x / r, 2)) * 3.5 * f.squint * (1 - m);
            const [px, py] = point(x + side * 10.95 * (1 - m), y * (1 - flat) + arc);
            if (i === 0 && winding > 0) ctx.moveTo(px, py);
            else ctx.lineTo(px, py);
          }
        }
        ctx.closePath();
        ctx.fill("nonzero");
      } else {
        const left = side < 0 === Math.cos(f.spin) >= 0;
        const [[x0, y0], [x1, y1]] = left
          ? [
              [-7.7, 0.1],
              [-2.2, -5.2],
            ]
          : [
              [-2.2, -5.2],
              [8.0, 5.7],
            ];
        const tt = f.finish;
        for (let i = 0; i <= 24; i++) {
          const ff = i / 24;
          const theta = angle + (2 * ff - 1) * 1.31;
          const [px, py] = point(
            Math.cos(theta) * 7.5 * (1 - tt) + (x0 + ff * (x1 - x0)) * tt,
            Math.sin(theta) * 7.5 * (1 - tt) + (y0 + ff * (y1 - y0)) * tt,
          );
          if (i === 0) ctx.moveTo(px, py);
          else ctx.lineTo(px, py);
        }
        ctx.lineCap = "round";
        ctx.lineJoin = "round";
        ctx.lineWidth = 2.9 * k;
        ctx.stroke();
      }
    }
  }

  const face0 = () => ({ gaze: { x: 0, y: 0 }, blink: 0, squint: 0, merge: 0, spin: 0, finish: 0 });

  // Returns what the eyes look like at t, or null.
  function eyesAt(t) {
    const out = { face: face0(), alpha: 1, eyesAlpha: 1, slide: 1, expand: 0 };
    if (t >= T.rec0 && t < T.stop0) {
      if (t < T.tileOut) return null;
      out.slide = expoOut(seg(t, T.tileOut, T.tileOut + 0.32));
      out.face.gaze = gazeFor(t);
      const lid = 1 - smooth(seg(t, T.eyesOpen, T.eyesOpen + 0.16));
      out.face.blink = Math.max(blink(t - T.rec0), lid);
      return out;
    }
    if (t >= T.stop0 && t < T.stop0 + T.ready + 0.65) {
      out.face.gaze = gazeFor(T.stop0);
      const elapsed = t - T.stop0;
      stopFace(out.face, elapsed, elapsed >= T.ready ? T.ready : null);
      const age = t - (T.stop0 + T.ready);
      if (age > 0) out.alpha = smooth((0.65 - age) / 0.14);
      return out;
    }
    if (t >= T.lock0) {
      out.slide = expoOut(seg(t, T.lock0, T.lock0 + 0.34));
      const open = 1 - smooth(seg(t, T.lock0 + 0.12, T.lock0 + 0.28));
      // Look at the viewer, blink once, then glance right: two crescents, two "c"s.
      const glance = p3InOut(seg(t, T.glance, T.glance + 0.22));
      const look = p2InOut(seg(t, T.lock0 + 0.1, T.lock0 + 0.5));
      const g0 = gazeFor(T.lock0);
      out.face.gaze = { x: lerp(lerp(g0.x, 0, look), 6.4, glance), y: lerp(lerp(g0.y, 0, look), 0.4, glance) };
      const b = T.expand1 + 0.12;
      const bl = smooth((t - b) / 0.06) * (1 - smooth((t - b - 0.075) / 0.1));
      out.face.blink = Math.max(open, bl);
      out.expand = p3InOut(seg(t, T.expand0, T.expand1));
      out.eyesAlpha = 1 - smooth(seg(t, T.swap, T.swap + 0.16));
      return out;
    }
    return null;
  }

  const eyesCanvas = $("eyes");
  const ectx = eyesCanvas.getContext("2d");
  const GROUND = [11, 13, 18];

  function drawEyes(t, cam) {
    ectx.clearRect(0, 0, FW, FH);
    const e = eyesAt(t);
    eyesCanvas.style.opacity = "1";
    eyesCanvas.style.filter = "none";
    const flooded = !!(e && e.expand >= 1);
    el.flood.style.opacity = flooded ? "1" : "0";
    // Nothing of the world can be seen once the ground has flooded over it.
    el.scene.style.visibility = flooded ? "hidden" : "visible";
    if (!e) return;
    const tl = project(cam, world(lerp(NOTCH_LEFT, TILE.x0, e.slide), TILE.y0));
    const br = project(cam, world(TILE.x1, TILE.y1));
    const ex = e.expand;
    const x0 = lerp(tl.x, -320, ex);
    const y0 = lerp(tl.y, -320, ex);
    const x1 = lerp(br.x, FW + 320, ex);
    const y1 = lerp(br.y, FH + 320, ex);
    // The black shape swells out of the notch as a soft pill, then squares off past the frame.
    const pill = 0.5 * Math.min(x1 - x0, y1 - y0) * smooth(seg(ex, 0, 0.25)) * (1 - smooth(seg(ex, 0.55, 0.95)));
    const rad = Math.max(0.39 * H * cam.s * (1 - ex), pill);
    const rTop = pill;
    const col = GROUND.map((c) => Math.round(c * smooth(seg(ex, 0.45, 1))));
    ectx.save();
    ectx.globalAlpha = e.alpha;
    ectx.fillStyle = `rgb(${col.join(",")})`;
    ectx.beginPath();
    ectx.moveTo(x0 + rTop, y0);
    ectx.lineTo(x1 - rTop, y0);
    ectx.arcTo(x1, y0, x1, y0 + rTop, rTop);
    ectx.lineTo(x1, y1 - rTop);
    ectx.arcTo(x1, y1, x1 - rTop, y1, rTop);
    ectx.lineTo(x0 + rad, y1);
    ectx.arcTo(x0, y1, x0, y1 - rad, rad);
    ectx.lineTo(x0, y0 + rTop);
    ectx.arcTo(x0, y0, x0 + rTop, y0, rTop);
    ectx.closePath();
    if (ex < 1) ectx.fill();
    ectx.clip();
    ectx.globalAlpha = e.alpha * e.eyesAlpha;
    const c = project(cam, world(EYE.x, EYE.y));
    const k = lerp(UNIT * cam.s, 8, ex);
    const target = { x: 960, y: 452 };
    paintFace(ectx, e.face, lerp(c.x, target.x, ex), lerp(c.y, target.y, ex), k);
    ectx.restore();
    if (t >= T.swap) {
      const u = seg(t, T.swap, T.swap + 0.16);
      eyesCanvas.style.filter = `blur(${(8 * u).toFixed(2)}px)`;
    }
  }

  // ---------- DOM ----------
  const el = {
    cam: $("cam"),
    flood: $("flood"),
    scene: $("scene"),
    blur: $("mb-blur"),
    pointer: $("pointer"),
    inkGroup: $("ink-group"),
    draftText: $("draft-text"),
    caret: $("caret"),
    placeholder: $("placeholder"),
    draft: $("draft"),
    send: $("send"),
    input: $("input"),
    proCard: $("card-pro"),
    proBtn: $("pro-btn"),
    reply: $("reply"),
    diff: $("diff"),
    clip: $("clip"),
    clipNote: document.querySelector("#clip .note"),
    remoteLed: $("remote-led"),
    arcPath: $("arc-path"),
    labelMac: $("label-mac"),
    labelRemote: $("label-remote"),
    labelSize: $("label-size"),
    mark: $("mark"),
    claim: $("claim"),
  };
  const strokeEls = strokes.map((s) => $(s.id));

  // The chip that stays in the sent message: the same card, at chip scale, in the world.
  const CHIP_K = 0.27;
  const CARD_W = 1320;
  const CARD_H = 316;
  const sentChip = el.clip.cloneNode(true);
  sentChip.id = "sent-chip";
  sentChip.querySelector(".note").remove();
  Object.assign(sentChip.style, {
    left: `${474 - 24 - CARD_W * CHIP_K}px`,
    top: "222px",
    transform: `scale(${CHIP_K})`,
    boxShadow: "inset 0 2px 0 rgba(255,255,255,0.06)",
    opacity: "0",
  });
  $("msgs").appendChild(sentChip);

  // World rects of the chip in the input and in the sent message.
  const CHAT = world(1170, 48); // chat panel top-left in world
  const INPUT_BOTTOM = CHAT.y + 1032 - 60;
  const CHIP_IN_INPUT = { x: CHAT.x + 20 + 15, y: INPUT_BOTTOM - 15 - CARD_H * CHIP_K };
  const CHIP_SENT = { x: CHAT.x + 474 - 24 - CARD_W * CHIP_K, y: CHAT.y + 100 + 222 };
  const REMOTE_IN = { x: 3500 + 700, y: 360 + 170 + 75 };

  const caps = [
    { el: $("cap1"), times: [6.42, 6.62, 6.84], out: 7.42 },
    { el: $("cap2"), times: [7.48, 7.68, 7.84, 8.28, 8.5, 8.76, 8.9], out: 9.72 },
    { el: $("cap3"), times: [9.9, 10.05, 10.33, 10.47, 10.85, 10.97, 11.1, 11.38], out: 12.06 },
  ].map((c) => ({ ...c, words: [...c.el.querySelectorAll("span")] }));

  const claimWords = [...el.claim.querySelectorAll("span")];

  // Typing: [time, text] states built from keystrokes at a believable pace.
  const typing = (() => {
    const states = [];
    let text = "The button on the ";
    let t = -0.0001;
    states.push([t, text]);
    const type = (s, rate = 0.062) => {
      for (const ch of s) {
        t += rate * (0.82 + 0.36 * ((ch.charCodeAt(0) * 37) % 11) / 10);
        text += ch;
        states.push([t, text]);
      }
    };
    const pause = (d) => (t += d);
    const back = (n) => {
      for (let i = 0; i < n; i++) {
        t += 0.058;
        text = text.slice(0, -1);
        states.push([t, text]);
      }
    };
    type("second card, ");
    pause(0.2);
    type("no, the left");
    pause(0.26);
    back(4);
    pause(0.1);
    type("right edge, under the…", 0.062);
    return states;
  })();
  const typedAt = (t) => {
    let s = "";
    for (const [ts, txt] of typing) {
      if (ts <= t) s = txt;
      else break;
    }
    return s;
  };

  const replyText = "Moved “Start trial” under $24/mo and matched the 32 px padding of the other cards.";
  const replyTokens = replyText.split(/(\s+)/);
  // Static sizes, measured once after the font loads (never inside a seek).
  const W = {};
  function measure() {
    el.reply.textContent = replyText;
    const replyHeight = el.reply.getBoundingClientRect().height;
    el.diff.style.top = `${352 + replyHeight + 22}px`;
    el.reply.textContent = "";
    for (const id of ["keys-start", "keys-stop", "keys-paste", "keys-end", "label-mac", "label-remote", "label-size"]) {
      W[id] = $(id).offsetWidth;
    }
  }

  function setKeys(row, t, enter, downs, ups, exit, from, cxKeys = 960, k = 1, baseY = 772) {
    const node = $(row);
    if (t < enter || t > exit + 0.4) {
      node.style.opacity = "0";
      return;
    }
    const keys = node.querySelectorAll(".key");
    const w = W[row];
    const baseX = cxKeys - w / 2;
    const a = expoOut(seg(t, enter, enter + 0.42));
    const o = p3In(seg(t, exit, exit + 0.3));
    let x = baseX;
    let y = baseY;
    let sc = k;
    let blur = 0;
    if (from === "below") {
      y += (1 - a) * 300 + o * 360;
      blur = (1 - a) * 6 + o * 10;
    } else if (from === "scale") {
      sc = k * lerp(1.22, 1, a) * lerp(1, 0.9, o);
      y += o * 340;
      blur = (1 - a) * 10 + o * 10;
    } else if (from === "right") {
      x += (1 - a) * 420;
      y += o * 320;
      blur = (1 - a) * 8 + o * 10;
    }
    node.style.opacity = String(clamp(a * 1.6) * (1 - smooth(seg(t, exit + 0.12, exit + 0.3))));
    node.style.transform = `translate(${x.toFixed(2)}px, ${y.toFixed(2)}px) scale(${sc.toFixed(4)})`;
    node.style.transformOrigin = "50% 50%";
    node.style.filter = blur > 0.2 ? `blur(${blur.toFixed(2)}px)` : "none";
    keys.forEach((k, i) => {
      const down = smooth(seg(t, downs[i], downs[i] + 0.05)) * (1 - smooth(seg(t, ups[i], ups[i] + 0.09)));
      k.style.setProperty("--depth", `${lerp(12, 3, down).toFixed(2)}px`);
    });
  }

  function wordIn(span, t, at, dur = 0.14) {
    const u = seg(t, at, at + dur);
    span.style.opacity = String(smooth(u));
    span.style.filter = u < 1 ? `blur(${(6 * (1 - p3Out(u))).toFixed(2)}px)` : "none";
  }

  // ---------- render ----------
  let prevCam = null;
  function render(t) {
    t = clamp(t, 0, DUR);
    const cam = camAt(t);
    const pc = camAt(Math.max(0, t - 1 / 30));

    // camera + motion blur along the move; the world rises out of the ground at the loop point
    el.scene.style.opacity = p3Out(seg(t, 0, 0.5)).toFixed(3);
    el.cam.style.transform = `translate(${FW / 2}px, ${FH / 2}px) scale(${cam.s}) translate(${-cam.x}px, ${-cam.y}px)`;
    const dx = Math.abs(cam.x - pc.x) * pc.s;
    const dy = Math.abs(cam.y - pc.y) * pc.s;
    const dz = Math.abs(Math.log(cam.s / pc.s)) * 420;
    const bx = Math.min(5, dx * 0.1 + dz * 0.03);
    const by = Math.min(5, dy * 0.1 + dz * 0.03);
    if (bx > 0.5 || by > 0.5) {
      el.blur.setAttribute("stdDeviation", `${bx.toFixed(2)} ${by.toFixed(2)}`);
      el.scene.style.filter = "url(#mb)";
    } else {
      el.scene.style.filter = "none";
    }

    // pointer
    const p = pointerAt(t);
    el.pointer.style.transform = `translate(${(p.x - 3).toFixed(2)}px, ${(p.y - 2).toFixed(2)}px)`;

    // ink: strokes grow under the pointer, hold 3 s after the last lift, then fade together
    strokes.forEach((s, i) => {
      const u = s.ease(seg(t, s.t0, s.t1));
      if (t < s.t0) {
        strokeEls[i].setAttribute("d", "");
        return;
      }
      const n = Math.max(2, Math.ceil(u * (s.pts.length - 1)) + 1);
      const pts = s.pts.slice(0, n);
      pts[pts.length - 1] = strokeAt(s, u);
      strokeEls[i].setAttribute("d", "M" + pts.map((q) => `${q.x.toFixed(2)} ${q.y.toFixed(2)}`).join("L"));
    });
    const fadeT = seg(t, INK_FADE0, INK_FADE1);
    el.inkGroup.style.opacity = String(1 - smooth(fadeT));

    // typing, selection, delete
    let draft = t < T.del ? typedAt(t) : "";
    el.draftText.textContent = draft;
    const selected = t >= T.select && t < T.del;
    el.draftText.style.background = selected ? `rgba(10,132,255,${(0.55 * smooth(seg(t, T.select, T.select + 0.08))).toFixed(3)})` : "transparent";
    const typing0 = t < T.typeEnd;
    const caretOn = typing0 ? true : Math.floor((t - T.typeEnd) / 0.5) % 2 === 0;
    el.caret.style.opacity = t < T.rec0 + 0.4 && !selected && caretOn ? "1" : "0";
    el.placeholder.style.opacity = draft.length === 0 && !(t >= T.paste && t < T.sentEnd) ? "1" : "0";

    // chip in the input
    const chipInInput = t >= T.pasteEnd - 0.02 && t < T.send + 0.05;
    const chipGrow = smooth(seg(t, T.paste + 0.25, T.pasteEnd)) * (1 - smooth(seg(t, T.send, T.send + 0.25)));
    el.draft.style.minHeight = `${lerp(74, CARD_H * CHIP_K + 30, chipGrow).toFixed(2)}px`;
    const sendActive = draft.length > 0 || chipGrow > 0.5;
    const press = smooth(seg(t, T.send - 0.06, T.send)) * (1 - smooth(seg(t, T.send + 0.05, T.send + 0.2)));
    el.send.style.background = sendActive ? "#0a84ff" : "#3b3c45";
    el.send.style.transform = `scale(${(1 - 0.12 * press).toFixed(4)})`;

    // the page fix
    const fix = p3InOut(seg(t, T.fix0, T.fix1));
    const bad = 1 - fix;
    el.proCard.style.height = `${(484 + 70 * bad).toFixed(2)}px`;
    el.proBtn.style.top = `${(386 + 70 * bad).toFixed(2)}px`;
    el.proBtn.style.left = el.proBtn.style.right = `${(32 - 20 * bad).toFixed(2)}px`;

    // reply streaming
    if (t >= T.reply0) {
      const chars = (t - T.reply0) * 56;
      let n = 0;
      let out = "";
      for (const tok of replyTokens) {
        if (n + tok.length > chars && tok.trim()) break;
        out += tok;
        n += tok.length;
      }
      el.reply.textContent = out;
    } else el.reply.textContent = "";
    const dIn = p4Out(seg(t, T.diff, T.diff + 0.4));
    el.diff.style.opacity = String(smooth(seg(t, T.diff, T.diff + 0.18)));
    el.diff.style.transform = `translateY(${((1 - dIn) * 18).toFixed(2)}px)`;

    // captions
    caps.forEach((c) => {
      const out = seg(t, c.out, c.out + 0.18);
      c.words.forEach((w, i) => wordIn(w, t, c.times[i]));
      c.el.style.opacity = String(1 - out);
      c.el.style.filter = out > 0 ? `blur(${(8 * out).toFixed(2)}px)` : "none";
    });

    // keycaps
    setKeys("keys-start", t, T.keysStart, [T.ctrlDown1, T.fDown1], [T.fDown1 + 0.26, T.fDown1 + 0.2], T.fDown1 + 0.12, "below", 560);
    setKeys("keys-stop", t, T.stopKeys, [T.ctrlDown2, T.fDown2], [T.fDown2 + 0.26, T.fDown2 + 0.2], T.fDown2 + 0.12, "scale", 1606, 0.7, 560);
    setKeys("keys-paste", t, T.pasteKeys, [T.cmdDown, T.vDown], [T.vDown + 0.24, T.vDown + 0.18], T.vDown + 0.1, "right");

    // eyes
    drawEyes(t, cam);

    // the clip: file object -> chip in the input -> sent -> travels to the remote box
    renderClip(t, cam);

    // remote box reaction
    const lit = smooth(seg(t, T.fly1 - 0.02, T.fly1 + 0.12));
    el.remoteLed.style.background = lit > 0 ? `rgb(${Math.round(lerp(74, 255, lit))},${Math.round(lerp(78, 255, lit))},${Math.round(lerp(88, 255, lit))})` : "";
    el.remoteLed.style.boxShadow = lit > 0 ? `0 0 ${(40 * lit).toFixed(1)}px rgba(255,255,255,${(0.7 * lit).toFixed(2)})` : "none";

    // spectacle labels
    const labIn = (a) => smooth(seg(t, a, a + 0.22));
    const labOut = 1 - smooth(seg(t, 21.02, 21.3));
    placeLabel(el.labelMac, project(cam, { x: 960, y: 1222 }), labIn(19.75) * labOut);
    placeLabel(el.labelRemote, project(cam, { x: 4250, y: 920 }), labIn(19.86) * labOut);

    renderLockup(t);
    prevCam = cam;
  }

  function placeLabel(node, at, a) {
    node.style.opacity = a.toFixed(3);
    node.style.filter = a < 1 && a > 0 ? `blur(${(6 * (1 - a)).toFixed(2)}px)` : "none";
    node.style.transform = `translate(${(at.x - W[node.id] / 2).toFixed(2)}px, ${at.y.toFixed(2)}px)`;
  }

  function arcWorld(u) {
    const a = { x: CHIP_SENT.x + (CARD_W * CHIP_K) / 2, y: CHIP_SENT.y + (CARD_H * CHIP_K) / 2 };
    const b = REMOTE_IN;
    const c = { x: (a.x + b.x) / 2 - 200, y: -1900 };
    const v = 1 - u;
    return { x: v * v * a.x + 2 * v * u * c.x + u * u * b.x, y: v * v * a.y + 2 * v * u * c.y + u * u * b.y };
  }

  function renderClip(t, cam) {
    const c = el.clip;
    sentChip.style.opacity = t >= T.fly0 ? "1" : "0";
    if (t < T.card0 || t > T.fly1 + 0.3) {
      c.style.opacity = "0";
      el.arcPath.setAttribute("d", "");
      el.labelSize.style.opacity = "0";
      if (t > T.fly1 && t < 21.2) drawArc(t, cam, 1);
      return;
    }
    const big = { x: (FW - CARD_W) / 2, y: 384, k: 1 };
    const eye = project(cam, world(EYE.x, EYE.y));
    let x;
    let y;
    let k;
    let alpha = 1;
    let note = 1;
    let blur = 0;
    if (t < T.paste) {
      // born at the check, grows into the big file object
      const u = expoOut(seg(t, T.card0, T.card0 + 0.62));
      k = lerp(0.04, 1, u);
      x = lerp(eye.x - (CARD_W * 0.04) / 2, big.x, u);
      y = lerp(eye.y + 30, big.y, u);
      alpha = smooth(seg(t, T.card0, T.card0 + 0.12));
      blur = (1 - u) * 10;
    } else if (t < T.send) {
      const u = p3InOut(seg(t, T.paste, T.pasteEnd));
      const endCam = camAt(T.pasteEnd);
      const to = project(endCam, CHIP_IN_INPUT);
      const toK = CHIP_K * endCam.s;
      const now = project(cam, CHIP_IN_INPUT);
      const land = smooth(seg(u, 0.85, 1));
      to.x = lerp(to.x, now.x, land);
      to.y = lerp(to.y, now.y, land);
      k = Math.exp(lerp(0, Math.log(lerp(toK, CHIP_K * cam.s, land)), u));
      x = lerp(big.x, to.x, u);
      y = lerp(big.y, to.y, u);
      note = 1 - smooth(u / 0.4);
      blur = Math.sin(PI * u) * 5;
    } else if (t < T.fly0) {
      const u = expoOut(seg(t, T.send, T.sentEnd));
      const a = project(cam, CHIP_IN_INPUT);
      const b = project(cam, CHIP_SENT);
      k = CHIP_K * cam.s;
      x = lerp(a.x, b.x, u);
      y = lerp(a.y, b.y, u);
      note = 0;
    } else {
      const u = p2InOut(seg(t, T.fly0, T.fly1));
      const w = arcWorld(u);
      const f = project(cam, w);
      const grow = 1 + 1.25 * Math.sin(PI * Math.min(1, u * 1.15));
      const arrive = smooth(seg(t, T.fly1 - 0.12, T.fly1 + 0.08));
      k = CHIP_K * cam.s * grow * (1 - 0.85 * arrive);
      x = f.x - (CARD_W * k) / 2;
      y = f.y - (CARD_H * k) / 2;
      note = 0;
      alpha = 1 - arrive;
      blur = Math.sin(PI * u) * 2.2;
      drawArc(t, cam, u);
      const lab = smooth(seg(t, T.fly0 + 0.1, T.fly0 + 0.3)) * (1 - arrive);
      el.labelSize.style.opacity = lab.toFixed(3);
      el.labelSize.style.transform = `translate(${(f.x - W['label-size'] / 2).toFixed(2)}px, ${(f.y + (CARD_H * k) / 2 + 12).toFixed(2)}px)`;
    }
    if (t < T.fly0) el.labelSize.style.opacity = "0";
    c.style.opacity = alpha.toFixed(3);
    c.style.transform = `translate(${x.toFixed(2)}px, ${y.toFixed(2)}px) scale(${k.toFixed(5)})`;
    c.style.filter = blur > 0.3 ? `blur(${blur.toFixed(2)}px)` : "none";
    el.clipNote.style.opacity = note.toFixed(3);
  }

  function drawArc(t, cam, u) {
    const fade = 1 - smooth(seg(t, 20.92, 21.2));
    if (fade <= 0) {
      el.arcPath.setAttribute("d", "");
      return;
    }
    const pts = [];
    const n = 64;
    for (let i = 0; i <= n; i++) {
      const f = project(cam, arcWorld((i / n) * u));
      pts.push(`${f.x.toFixed(1)} ${f.y.toFixed(1)}`);
    }
    el.arcPath.setAttribute("d", "M" + pts.join("L"));
    el.arcPath.style.opacity = fade.toFixed(3);
  }

  function renderLockup(t) {
    // The mark takes over from the two crescents, then settles into the lockup.
    const MK = 10.6; // px per mark unit while it replaces the eyes
    const mIn = smooth(seg(t, T.swap, T.swap + 0.18));
    const settle = p3InOut(seg(t, T.settle0, T.settle1));
    const k = lerp(MK, 7.0, settle);
    // Mark glyph centre (20, 20) sits where the eye pair was, then rises.
    const cx = 960;
    const cy = lerp(452, 318, settle);
    el.mark.style.opacity = mIn.toFixed(3);
    el.mark.style.filter = mIn < 1 ? `blur(${(8 * (1 - mIn)).toFixed(2)}px)` : "none";
    el.mark.style.transform = `translate(${(cx - 20.1 * k).toFixed(2)}px, ${(cy - 20 * k).toFixed(2)}px) scale(${k.toFixed(4)})`;

    el.claim.style.top = "548px";
    claimWords.forEach((w, i) => wordIn(w, t, T.claim0 + i * 0.09, 0.16));

    const kn = $("keys-end");
    const a = expoOut(seg(t, T.keysEnd, T.keysEnd + 0.5));
    kn.style.opacity = smooth(seg(t, T.keysEnd, T.keysEnd + 0.16)).toFixed(3);
    kn.style.transform = `translate(${(960 - W['keys-end'] / 2).toFixed(2)}px, ${(742 + (1 - a) * 40).toFixed(2)}px)`;
    kn.style.filter = a < 1 ? `blur(${(5 * (1 - a)).toFixed(2)}px)` : "none";

    // Leave the ground empty for the loop back to the first frame.
    const lo = p3In(seg(t, DUR - 0.46, DUR - 0.08));
    const lk = $("lockup");
    lk.style.opacity = (1 - lo).toFixed(3);
    lk.style.transform = `translateY(${(-26 * lo).toFixed(2)}px)`;
    lk.style.filter = lo > 0.01 ? `blur(${(9 * lo).toFixed(2)}px)` : "none";
  }

  // ---------- wire to HyperFrames ----------
  window.__filmRender = render;
  const state = { t: 0 };
  const fontsReady = document.fonts
    ? Promise.all([document.fonts.load('500 40px "InterV"'), document.fonts.ready])
    : Promise.resolve();
  fontsReady.then(() => {
    measure();
    window.addEventListener("hf-seek", (e) => render(e.detail.time));
    const tl = gsap.timeline({ paused: true });
    tl.to(state, { t: DUR, duration: DUR, ease: "none", onUpdate: () => render(state.t) }, 0);
    window.__timelines = window.__timelines || {};
    window.__timelines["main"] = tl;
    render(0);
  });
})();
