/* cƒ hero film. Every frame is a pure function of t (seconds). */
(() => {
  const DUR = 28;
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
  // Zero velocity and acceleration at the seam, even at 15 fps.
  const loopEase = (t) => {
    const u = seg(t, DUR - 0.76, DUR - 1 / 30);
    return u ** 3 * (10 - 15 * u + 6 * u ** 2);
  };
  const p3Out = (t) => 1 - Math.pow(1 - clamp(t), 3);
  const p4Out = (t) => 1 - Math.pow(1 - clamp(t), 4);
  const p3In = (t) => Math.pow(clamp(t), 3);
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
    stopKeys: 12.22,
    ctrlDown2: 12.67,
    fDown2: 12.78,
    stop0: 13.62,
    ready: 0.71,
    card0: 14.84,
    pasteKeys: 15.86,
    cmdDown: 16.28,
    vDown: 16.38,
    paste: 16.49,
    pasteEnd: 17.4,
    send: 17.76,
    sentEnd: 18.22,
    fly0: 18.62,
    fly1: 20.06,
    reply0: 20.99,
    diff: 22.51,
    fix0: 22.58,
    fix1: 23.36,
    lock0: 23.81,
    expand0: 24.12,
    expand1: 24.92,
    glance: 25.07,
    swap: 25.18,
    settle0: 25.48,
    settle1: 25.91,
    claim0: 25.59,
    keysEnd: 25.93,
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
    { t: 0, x: 960, y: 565, s: 1.025 },
    { t: 3.38, x: 1175, y: 793, s: 1.395 },
    { t: 4.44, x: 1175, y: 793, s: 1.395 },
    { t: 5.25, x: 876, y: 83, s: 4.52 },
    { t: 5.62, x: 867, y: 81, s: 4.65 },
    { t: 6.5, x: 723, y: 756, s: 1.6 },
    { t: 12.02, x: 723, y: 756, s: 1.6 },
    { t: 12.66, x: 953, y: 562, s: 1.02 },
    { t: 13.61, x: 856, y: 82, s: 4.7 },
    { t: 16.42, x: 848, y: 80, s: 4.85 },
    { t: 16.99, x: 1230, y: 408, s: 2.02 },
    { t: 17.4, x: 1184, y: 786, s: 1.41 },
    { t: 17.76, x: 1186, y: 787, s: 1.42 },
    { t: 18.19, x: 1190, y: 783, s: 1.42 },
    { t: 18.98, x: 2550, y: 333, s: 0.346 },
    { t: 20.23, x: 2578, y: 320, s: 0.34 },
    { t: 20.67, x: 1440, y: 612, s: 0.77 },
    { t: 21.12, x: 1172, y: 786, s: 1.4 },
    { t: 23.38, x: 1172, y: 786, s: 1.4 },
    { t: 23.98, x: 960, y: 563, s: 1.02 },
    { t: 24.89, x: 799, y: 75, s: 6.2 },
    { t: DUR, x: 799, y: 75, s: 6.2 },
  ];
  // Interpolate the projected position of the notch, not the world-space
  // centre. This keeps the eyes on a continuous path as the lens pulls in.
  const focus = world(EYE.x, EYE.y);
  const projected = camKeys.map(({ t, x, y, s }) => ({
    t, x: (focus.x - x) * s, y: (focus.y - y) * s, l: Math.log(s)
  }));
  const camX = curve(projected, "x");
  const camY = curve(projected, "y");
  const camL = curve(projected, "l");
  const camAt = (t) => {
    const s = Math.exp(camL(t));
    return { x: focus.x - camX(t) / s, y: focus.y - camY(t) / s, s };
  };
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
    [0.0, 1.75, P(452, 610), P(520, 700), P(585, 830), P(677, 884), p2InOut],
    [5.28, 5.78, P(677, 884), P(560, 860), P(470, 836), P(424, 822), p2InOut],
    [5.98, 6.62, P(424, 822), P(470, 842), P(560, 872), P(674, 883), p2InOut],
    [6.62, 6.88, P(674, 883), P(540, 852), P(450, 838), circlePts[0], p2InOut],
    [7.8, 8.06, circlePts[circlePts.length - 1], P(560, 820), P(720, 852), arrowPts[0], p2InOut],
    [8.5, 8.64, arrowPts[arrowPts.length - 1], P(574, 782), P(588, 772), headPts[0], p2InOut],
    [9.72, 10.46, headPts[headPts.length - 1], P(700, 860), P(780, 900), underPts[0], p3InOut],
    [11.6, 12.9, underPts[underPts.length - 1], P(1000, 760), P(820, 700), P(742, 708), p2InOut],
    [22.34, 23.4, P(742, 708), P(700, 790), P(560, 950), P(470, 968), p2InOut],
  ];

  function pointerAt(t) {
    for (const s of strokes) {
      if (t >= s.t0 && t <= s.t1) return strokeAt(s, s.ease(seg(t, s.t0, s.t1)));
    }
    let last = moves[0][2];
    for (const m of moves) {
      if (t < m[0]) return m[2];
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
  function paintFace(ctx, f, cx, cy, k, morph = 0) {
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
        let index = 0;
        for (const [rad, cut, offset, winding] of [
          [r, outer, 0, 1],
          [p, inner, d, -1],
        ]) {
          const radius = rad + (7.5 + 1.45 * winding - rad) * m;
          const span = (PI - cut) * (1 - m) + 1.31 * m;
          for (let i = 0; i <= 160; i++) {
            const theta = angle + (i / 80 - 1) * span * winding;
            const x = Math.cos(theta) * radius + Math.cos(angle - PI) * offset * (1 - m);
            const y = Math.sin(theta) * radius + Math.sin(angle - PI) * offset * (1 - m);
            const arc = (1 - Math.pow(x / r, 2)) * 3.5 * f.squint * (1 - m);
            let [px, py] = point(x + side * 10.95 * (1 - m), y * (1 - flat) + arc);
            if (morph) {
              const target = contours[side < 0 ? 0 : 1][index++];
              px = lerp(px, target.x, morph);
              py = lerp(py, target.y, morph);
            }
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
    const out = { face: face0(), alpha: 1, morph: 0, slide: 1, expand: 0 };
    if (t >= T.rec0 && t < T.stop0) {
      if (t < T.tileOut) return null;
      out.slide = smooth(seg(t, T.tileOut, T.tileOut + 0.32));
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
      out.slide = smooth(seg(t, T.lock0, T.lock0 + 0.34));
      const open = 1 - smooth(seg(t, T.lock0 + 0.12, T.lock0 + 0.28));
      // Look at the viewer, blink once, then glance right: two crescents, two "c"s.
      const glance = p3InOut(seg(t, T.glance, T.glance + 0.16));
      const look = p2InOut(seg(t, T.lock0 + 0.1, T.lock0 + 0.5));
      const g0 = gazeFor(T.lock0);
      out.face.gaze = { x: lerp(lerp(g0.x, 0, look), 6.4, glance), y: lerp(lerp(g0.y, 0, look), 0.4, glance) };
      const b = T.expand1 - 0.08;
      const bl = smooth((t - b) / 0.06) * (1 - smooth((t - b - 0.075) / 0.1));
      out.face.blink = open;
      out.face.squint = bl * 0.85;
      out.expand = smooth(seg(t, T.expand0, T.expand1));
      out.morph = smooth(seg(t, T.swap, T.settle0));
      return out;
    }
    return null;
  }

  // Each crescent has two arcs of 161 vertices. Match their winding and
  // seam to the two original paths, then hand back to the SVG at rest.
  const markScale = 10.6;
  const contours = $("mark").firstElementChild.getAttribute("d").match(/M[^M]+/g).map((d, i) => {
    const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
    path.setAttribute("d", d);
    const length = path.getTotalLength();
    return Array.from({ length: 322 }, (_, j) => {
      const u = (1 + (i ? 0.215 : 0.52) - j / 322) % 1;
      const pt = path.getPointAtLength(u * length);
      return P(960 + (pt.x - 20.1) * markScale, 452 + (pt.y - 20) * markScale);
    });
  });

  const eyesCanvas = $("eyes");
  const ectx = eyesCanvas.getContext("2d");
  function drawEyes(t, cam) {
    ectx.clearRect(0, 0, FW, FH);
    const e = eyesAt(t);
    if (!e || e.morph === 1) return;
    const tl = project(cam, world(lerp(NOTCH_LEFT, TILE.x0, e.slide), TILE.y0));
    const br = project(cam, world(TILE.x1, TILE.y1));
    const ex = e.expand;
    // Keep the notch at its actual scale. Only the white eyes detach
    // from the display for the final glance.
    ectx.save();
    ectx.globalAlpha = e.alpha * (1 - smooth(seg(ex, 0.18, 0.86)));
    ectx.fillStyle = "#000";
    ectx.beginPath();
    ectx.roundRect(tl.x, tl.y, br.x - tl.x, br.y - tl.y, [0, 0, 0, 0.39 * H * cam.s]);
    ectx.fill();
    if (!ex) ectx.clip();
    ectx.globalAlpha = e.alpha;
    const c = project(cam, world(EYE.x, EYE.y));
    paintFace(ectx, e.face, lerp(c.x, 960, ex), lerp(c.y, 452, ex), lerp(UNIT * cam.s, 8, ex), e.morph);
    ectx.restore();
  }

  // ---------- DOM ----------
  const el = {
    cam: $("cam"),
    pointer: $("pointer"),
    inkGroup: $("ink-group"),
    draftText: $("draft-text"),
    caret: $("caret"),
    placeholder: $("placeholder"),
    draft: $("draft"),
    send: $("send"),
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
    mark: $("mark"),
    claim: $("claim"),
  };
  const strokeEls = strokes.map((s) => $(s.id));

  // The chip that stays in the sent message: the same card, at chip scale, in the world.
  const CHIP_K = 0.254;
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
    { el: $("cap1"), times: [6.28, 6.51, 6.75], out: 7.29 },
    { el: $("cap2"), times: [7.45, 7.67, 7.88, 8.21, 8.39, 8.62, 8.77], out: 9.48 },
    { el: $("cap3"), times: [9.66, 9.85, 10.13, 10.29, 10.66, 10.81, 10.97, 11.23], out: 12.03 },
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
    const replyHeight = el.reply.offsetHeight;
    el.diff.style.top = `${352 + replyHeight + 22}px`;
    el.reply.textContent = "";
    for (const id of ["keys-start", "keys-stop", "keys-paste", "keys-end", "label-mac", "label-remote"]) {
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
    const a = 1 - (1 - smooth(seg(t, enter, enter + 0.4))) ** 2;
    const o = p3In(seg(t, exit, exit + 0.3));
    let x = baseX;
    let y = baseY;
    let sc = k;
    if (from === "below") {
      y += (1 - a) * 150 + o * 360;
    } else if (from === "scale") {
      sc = k * lerp(1.22, 1, a) * lerp(1, 0.9, o);
      y += o * 340;
    } else if (from === "right") {
      x += (1 - a) * 180;
      y += o * 320;
    }
    node.style.opacity = String(clamp(a * 1.6) * (1 - smooth(seg(t, exit + 0.12, exit + 0.3))));
    node.style.transform = `translate(${x.toFixed(2)}px, ${y.toFixed(2)}px) scale(${sc.toFixed(4)})`;
    node.style.transformOrigin = "50% 50%";
    keys.forEach((k, i) => {
      const down = smooth(seg(t, downs[i], downs[i] + 0.05)) * (1 - smooth(seg(t, ups[i], ups[i] + 0.09)));
      k.style.setProperty("--depth", `${lerp(12, 3, down).toFixed(2)}px`);
    });
  }

  function wordIn(span, t, at, dur = 0.14) {
    const u = seg(t, at, at + dur);
    span.style.opacity = String(smooth(u));
    span.style.transform = `translateY(${6 * (1 - p3Out(u))}px)`;
  }

  // ---------- render ----------
  function render(t) {
    t = clamp(t, 0, DUR);
    // Pre-roll the opening under the departing title, matching frame zero.
    if (t >= DUR - 0.76) {
      const u = loopEase(t);
      render(0);
      el.cam.style.opacity = 1;
      el.cam.style.transform += ` translateY(${(1-u)*1080}px)`;
      renderLockup(t);
      return;
    }
    const cam = camAt(t);
    const exit = smooth(seg(t, T.expand0 + 0.16, T.expand1 - 0.08));
    // Let the local keyboard and attachment lead as the page passes behind.
    const keyLight = smooth(seg(t, 4.28, 4.56)) * (1 - smooth(seg(t, 4.88, 5.22)));
    const pasteLight = smooth(seg(t, 16.43, 16.74)) * (1 - smooth(seg(t, 17.02, 17.39)));
    $("win").style.opacity = 1 - 0.67 * keyLight - 0.72 * pasteLight;
    el.cam.style.opacity = 1 - exit;
    el.cam.style.transform = `translate(960px,540px) scale(${cam.s}) translate(${-cam.x}px,${-cam.y}px)`;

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
    const draft = t < T.del ? typedAt(t) : "";
    el.draftText.textContent = draft;
    const selected = t >= T.select && t < T.del;
    el.draftText.style.background = selected ? `rgba(10,132,255,${(0.55 * smooth(seg(t, T.select, T.select + 0.08))).toFixed(3)})` : "transparent";
    const typing0 = t < T.typeEnd;
    const caretOn = typing0 ? true : Math.floor((t - T.typeEnd) / 0.5) % 2 === 0;
    el.caret.style.opacity = t < T.rec0 + 0.4 && !selected && caretOn ? "1" : "0";
    el.placeholder.style.opacity = draft.length === 0 && !(t >= T.paste && t < T.sentEnd) ? "1" : "0";

    // chip in the input
    const chipGrow = smooth(seg(t, T.paste + 0.25, T.pasteEnd)) * (1 - smooth(seg(t, T.send, T.send + 0.25)));
    el.draft.style.minHeight = `${lerp(74, CARD_H * CHIP_K + 30, chipGrow).toFixed(2)}px`;
    const sendActive = draft.length > 0 || chipGrow > 0.5;
    const press = smooth(seg(t, T.send - 0.06, T.send)) * (1 - smooth(seg(t, T.send + 0.05, T.send + 0.2)));
    el.send.style.background = sendActive ? "#0a84ff" : "#3b3c45";
    el.send.style.transform = `scale(${(1 - 0.12 * press).toFixed(4)})`;

    // the page fix
    const fix = sineInOut(seg(t, T.fix0, T.fix1));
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
      c.el.style.opacity = String(1 - smooth(out));
    });

    // keycaps
    setKeys("keys-start", t, T.keysStart, [T.ctrlDown1, T.fDown1], [T.fDown1 + 0.26, T.fDown1 + 0.2], T.fDown1 + 0.12, "below", 957, 1, 354);
    setKeys("keys-stop", t, T.stopKeys, [T.ctrlDown2, T.fDown2], [T.fDown2 + 0.26, T.fDown2 + 0.2], T.fDown2 + 0.12, "scale", 1530, 0.83, 490);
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
    const labOut = 1 - smooth(seg(t, 20.22, 20.51));
    placeLabel(el.labelMac, project(cam, { x: 960, y: 1260 }), labIn(18.81) * labOut);
    placeLabel(el.labelRemote, project(cam, { x: 4250, y: 955 }), labIn(18.87) * labOut);

    renderLockup(t);
  }

  function placeLabel(node, at, a) {
    node.style.opacity = a.toFixed(3);
    node.style.transform = `translate(${(at.x - W[node.id] / 2).toFixed(2)}px, ${at.y.toFixed(2)}px)`;
  }

  function arcWorld(u) {
    const a = { x: CHIP_SENT.x + (CARD_W * CHIP_K) / 2, y: CHIP_SENT.y + (CARD_H * CHIP_K) / 2 };
    const b = REMOTE_IN;
    const c = { x: (a.x + b.x) / 2 - 200, y: -1870 };
    const v = 1 - u;
    return { x: v * v * a.x + 2 * v * u * c.x + u * u * b.x, y: v * v * a.y + 2 * v * u * c.y + u * u * b.y };
  }

  function renderClip(t, cam) {
    const c = el.clip;
    sentChip.style.opacity = t >= T.fly0 ? "1" : "0";
    if (t < T.card0 || t > T.fly1 + 0.3) {
      c.style.opacity = "0";
      el.arcPath.setAttribute("d", "");
      if (t > T.fly1 && t < 20.48) drawArc(t, cam, 1);
      return;
    }
    const big = { x: (FW - CARD_W) / 2, y: 384 };
    const eye = project(cam, world(EYE.x, EYE.y));
    let x;
    let y;
    let k;
    let alpha = 1;
    let note = 1;
    if (t < T.paste) {
      // born at the check, grows into the big file object
      const u = 1 - (1 - smooth(seg(t, T.card0, T.card0 + 0.58))) ** 2;
      k = lerp(0.04, 1, u);
      x = lerp(eye.x - (CARD_W * 0.04) / 2, big.x, u);
      y = lerp(eye.y + 30, big.y, u);
      alpha = smooth(seg(t, T.card0, T.card0 + 0.12));
    } else if (t < T.send) {
      const u = sineInOut(seg(t, T.paste, T.pasteEnd));
      const endCam = camAt(T.pasteEnd);
      const to = project(endCam, CHIP_IN_INPUT);
      const toK = CHIP_K * endCam.s;
      const now = project(cam, CHIP_IN_INPUT);
      const land = smooth(seg(u, 0.85, 1));
      to.x = lerp(to.x, now.x, land);
      to.y = lerp(to.y, now.y, land);
      k = Math.exp(lerp(0, Math.log(lerp(toK, CHIP_K * cam.s, land)), u));
      x = lerp(big.x, to.x, u) + 176 * Math.sin(u * PI);
      y = lerp(big.y, to.y, u) - 94 * Math.sin(u * PI);
      note = 1 - smooth(u / 0.4);
    } else if (t < T.fly0) {
      const u = smooth(seg(t, T.send, T.sentEnd));
      const a = project(cam, CHIP_IN_INPUT);
      const b = project(cam, CHIP_SENT);
      k = CHIP_K * cam.s;
      x = lerp(a.x, b.x, u);
      y = lerp(a.y, b.y, u);
      note = 0;
    } else {
      const u = smooth(seg(t, T.fly0, T.fly1));
      const w = arcWorld(u);
      const f = project(cam, w);
      const grow = smooth(seg(t, T.fly0, T.fly0 + 0.32));
      const arrive = smooth(seg(t, T.fly1 - 0.25, T.fly1 + 0.03));
      k = lerp(CHIP_K * cam.s, 0.436, grow) * (1 - 0.88 * arrive);
      x = f.x - (CARD_W * k) / 2;
      y = f.y - (CARD_H * k) / 2;
      note = 0;
      alpha = 1 - arrive;
      drawArc(t, cam, u);
    }
    c.style.opacity = alpha.toFixed(3);
    c.style.transform = `translate(${x.toFixed(2)}px, ${y.toFixed(2)}px) scale(${k.toFixed(5)})`;
    c.querySelector(".meta").style.transform = `translateY(${29 * (1-note)}px)`;
    el.clipNote.style.opacity = note.toFixed(3);
  }

  function drawArc(t, cam, u) {
    const fade = 1 - smooth(seg(t, 20.19, 20.48));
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
    const settle = sineInOut(seg(t, T.settle0, T.settle1));
    const k = lerp(markScale, 7.0, settle);
    // Mark glyph centre (20, 20) sits where the eye pair was, then rises.
    const cx = 960;
    const cy = lerp(452, 318, settle);
    el.mark.style.opacity = t >= T.settle0 ? 1 : 0;
    el.mark.style.transform = `translate(${(cx - 20.1 * k).toFixed(2)}px, ${(cy - 20 * k).toFixed(2)}px) scale(${k.toFixed(4)})`;

    el.claim.style.top = "548px";
    claimWords.forEach((w, i) => wordIn(w, t, T.claim0 + i * 0.058, 0.16));

    $("signature").firstElementChild.style.strokeDashoffset = 1 - sineInOut(seg(t, 26, 26.48));
    const kn = $("keys-end");
    const a = p4Out(seg(t, T.keysEnd, T.keysEnd + 0.5));
    kn.style.opacity = smooth(seg(t, T.keysEnd, T.keysEnd + 0.16)).toFixed(3);
    kn.style.transform = `translate(${(960 - W['keys-end'] / 2).toFixed(2)}px, ${(742 + (1 - a) * 40).toFixed(2)}px)`;

    const lo = loopEase(t);
    $("lockup").style.opacity = 1 - smooth(seg(lo, 0.42, 0.92));
    $("lockup").style.transform = `translateY(${-1080 * lo}px)`;
  }

  // ---------- wire to HyperFrames ----------
  window.__filmRender = render;
  const state = { t: 0 };
  const fontsReady = document.fonts
    ? Promise.all([document.fonts.load('500 40px "InterV"'), document.fonts.ready])
    : Promise.resolve();
  fontsReady.then(() => {
    measure();
    if (location.search === "?poster") {
      $("root").classList.add("poster");
      render(11.47);
      const cam = {x:960, y:526, s:1.094};
      el.cam.style.transform = `translate(960px,540px) scale(${cam.s}) translate(-960px,-526px)`;
      // The poster crops the menu bar at twice the film magnification.
      drawEyes(11.47, {x:960, y:290, s:cam.s*2});
      const chip = project(cam, world(1205, 676));
      el.clip.style.transform = `translate(${chip.x}px,${chip.y}px) scale(${CHIP_K*cam.s})`;
      el.clip.style.opacity = 1;
      el.clipNote.style.opacity = 0;
      el.clip.querySelector(".meta").style.transform = "translateY(29px)";
      return;
    }
    window.addEventListener("hf-seek", (e) => render(e.detail.time));
    const tl = gsap.timeline({ paused: true });
    tl.to(state, { t: DUR, duration: DUR, ease: "none", onUpdate: () => render(state.t) }, 0);
    window.__timelines = window.__timelines || {};
    window.__timelines["main"] = tl;
    render(0);
  });
})();
