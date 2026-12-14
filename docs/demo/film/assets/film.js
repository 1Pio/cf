// All camera coordinates are in the 1920 × 1080 delivery frame. Artwork and
// interactions inside the laptop are in display points, at Retina density.
(() => {
  // All cues use film seconds.
  const T = {
    chatIn: 11.03,
    crush: 1.45,
    record: 2.64,
    scroll: 3.64,
    circle: 4.52,
    switch: 6.12,
    swatch: 6.91,
    stop: 9.2,
    ready: 0.02632,
    focus: 11.85,
    paste: 12.28,
    send: 13.6,
    returned: 19.88,
    watch: 20.36,
    fixed: 21.94,
    end: 24,
    duration: 28,
  };
  const ground = '#f6f7f9',
    black = '#151518',
    red = '#ff2129',
    poppy = '#e72534';
  const PI = Math.PI,
    TAU = 2 * PI;
  const clamp = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x));
  const lerp = (a, b, u) => a + (b - a) * u;
  const smooth = (x) => clamp(x) ** 2 * (3 - 2 * clamp(x));
  const step = (t, a, b) => smooth((t - a) / (b - a));
  const arrive = (t, a, b) => 1 - (1 - clamp((t - a) / (b - a))) ** 4;
  const layer = (c, draw) => {
    c.save();
    draw(c);
    c.restore();
  };
  function surface(w = 1920, h = 1080) {
    const s = document.createElement('canvas');
    s.width = w;
    s.height = h;
    return s.getContext('2d');
  }
  const ctx = document.querySelector('#stage').getContext('2d');
  const display = surface(3024, 1964),
    receipt = surface(),
    conversation = surface(),
    paper = surface();
  const mark = new Image(),
    knot = new Image();
  mark.src = 'assets/mark.svg';
  knot.src = 'assets/openai.svg';
  function view(c, x, y, s, cx = 960, cy = 540) {
    c.translate(cx, cy);
    c.scale(s, s);
    c.translate(-x, -y);
  }
  function box(c, x, y, w, h, r, color, border, lw = 1) {
    c.beginPath();
    c.roundRect(x, y, w, h, r);
    if (color) {
      c.fillStyle = color;
      c.fill();
    }
    if (border) {
      c.strokeStyle = border;
      c.lineWidth = lw;
      c.stroke();
    }
  }
  function disk(c, x, y, r, color) {
    c.beginPath();
    c.arc(x, y, r, 0, TAU);
    c.fillStyle = color;
    c.fill();
  }
  function line(c, points, color, w = 2) {
    c.beginPath();
    for (const pt of points) c.lineTo(...pt);
    c.lineWidth = w;
    c.lineCap = 'round';
    c.lineJoin = 'round';
    c.strokeStyle = color;
    c.stroke();
  }
  function text(
    c,
    msg,
    x,
    y,
    size,
    weight = 480,
    color = black,
    align = 'left',
    tracking = -0.016,
    font = 'InterV',
  ) {
    c.font = weight + ' ' + size + 'px ' + font;
    c.letterSpacing = size * tracking + 'px';
    c.textAlign = align;
    c.textBaseline = 'middle';
    c.fillStyle = color;
    c.fillText(msg, x, y);
  }
  function shadow(c, blur = 28, y = 10, strength = 0.16) {
    c.shadowBlur = blur;
    c.shadowColor = 'rgba(8,12,20,' + strength + ')';
    c.shadowOffsetY = y;
  }
  function pointer(c, x, y, s = 1) {
    layer(c, () => {
      c.translate(x, y);
      c.scale(s, s);
      shadow(c, 6, 3, 0.32);
      const p = new Path2D(
        'M0 0L1 49Q1 52 4 50L15 39 24 60Q25 62 28 61L35 58Q37 57 36 54L27 34 43 34Q46 34 44 31L3 -1Q0 -3 0 0Z',
      );
      c.strokeStyle = 'white';
      c.lineWidth = 5;
      c.lineJoin = 'round';
      c.stroke(p);
      c.shadowColor = 'transparent';
      c.fillStyle = '#101014';
      c.fill(p);
    });
  }
  function play(c, x, y, r, bg = '#ffffffea', fg = black) {
    disk(c, x, y, r, bg);
    layer(c, () => {
      c.translate(x, y);
      c.scale(r / 32, r / 32);
      c.fillStyle = fg;
      c.fill(new Path2D('M-8 -13Q-10 -14 -10 -10L-10 10Q-10 14 -6 12L12 2Q15 0 12 -2Z'));
    });
  }
  function curve(c, x, y, rx, ry, u) {
    const a = -1.9 + u * 6.77;
    return [
      x + rx * (Math.cos(a) + 0.038 * Math.sin(3 * a) + 0.04 * u),
      y + ry * (Math.sin(a) + 0.06 * Math.cos(2 * a) - 0.08 * u) - 0.045 * rx * Math.cos(a),
    ];
  }
  function oval(c, x, y, rx, ry, u, width = 3.6) {
    const pts = [];
    for (let i = 0; i < 150 * u; i++) pts.push(curve(c, x, y, rx, ry, i / 150));
    const tip = curve(c, x, y, rx, ry, u);
    pts.push(tip);
    line(c, pts, red, width);
    return tip;
  }
  function key(c, label, x, y, w, press = 0) {
    layer(c, () => {
      c.translate(x, y + press * 5);
      shadow(c, 14, 7, 0.22);
      box(c, 0, 0, w, 85, 17, '#080809');
      c.shadowColor = 'transparent';
      box(c, 1, 1, w - 2, 78, 16, press > 0.35 ? '#e92a32' : '#242528', '#ffffff55', 1.5);
      text(c, label, w / 2, 41, 36, 510, 'white', 'center');
    });
  }
  // Sleeve and record are original, procedural print designs. Cache the
  // fine grooves separately so the disc can turn behind the jacket.
  const record = surface(1200, 1200),
    jacket = surface(1200, 1200);
  function artwork() {
    const c = record;
    c.translate(600, 600);
    const vinyl = c.createConicGradient(-0.6, 0, 0);
    [
      '#101114',
      '#414148',
      '#15161b',
      '#050609',
      '#26272e',
      '#08090c',
      '#101114',
      '#55565c',
      '#15161b',
      '#050609',
      '#30323b',
      '#08090c',
      '#101114',
    ].forEach((v, i) => vinyl.addColorStop(i / 12, v));
    disk(c, 0, 0, 599, '#08090b');
    disk(c, 0, 0, 593, vinyl);
    for (let i = 200; i < 592; i += 4.8) {
      c.beginPath();
      c.arc(0, 0, i, 0, TAU);
      c.lineWidth = i % 87 < 4 ? 3 : 1.2;
      c.strokeStyle = i % 87 < 4 ? '#020204b0' : '#ffffff17';
      c.stroke();
    }
    disk(c, 0, 0, 185, '#e7ecff');
    disk(c, 0, 0, 11, '#12131c');
    text(c, 'A', 0, -97, 100, 580, '#233dcc', 'center');
    text(c, '33 ⅓ rpm', 0, 100, 29, 540, black, 'center');
    const j = jacket;
    box(j, 0, 0, 1200, 1200, 0, '#183ed3');
    // A swell cut from sixty offset contours, printed in cold white.
    for (let i = 0; i < 36; i++) {
      const pts = [];
      for (let x = -10; x <= 1210; x += 4) {
        const a = i / 36;
        const y =
          659 +
          10.2 * i +
          147 * Math.sin(x / 218 - 2.9 * a + 0.1) +
          78 * Math.sin(x / 153 + 4.1 * a) -
          199 * Math.exp(-(((x - 870 + 230 * a) / 220) ** 2));
        pts.push([x, y]);
      }
      line(j, pts, '#e2ecff', 5.1);
    }
    disk(j, 360, 302, 166, '#f8fafb');
    for (let i = 0; i < 4; i++)
      box(j, 1028 + i * 24, 84 + Math.cos(i * 2) * 14, 14, 67 - Math.cos(i * 2) * 28, 7, '#f8fafb');
    const edge = j.createLinearGradient(0, 0, 45, 0);
    ['#02105277', '#ffffff40', '#09134a44', '#ffffff08', '#ffffff00'].forEach((v, i) =>
      edge.addColorStop(i / 4, v),
    );
    box(j, 0, 0, 45, 1200, 0, edge);
  }
  function sleeve(c, x, y, w, t = 0) {
    if (t >= T.end) return;
    layer(c, () => {
      c.translate(x, y);
      c.scale(w / 480, w / 480);
      layer(c, () => {
        c.translate(397 + 5 * Math.sin(t * 1.1), 240);
        shadow(c, 21, 14, 0.27);
        c.drawImage(record.canvas, -236, -236, 472, 472);
      });
      layer(c, () => {
        shadow(c, 36, 17, 0.29);
        c.drawImage(jacket.canvas, 0, 0, 480, 480);
      });
    });
  }
  const button = [1084, 727];
  function shop(c, t, fix = 0) {
    box(c, 0, 0, 1512, 1250, 0, '#fafafa');
    const scroll = 155 * (1 - step(t, T.scroll, 4.35));
    layer(c, () => {
      c.translate(0, scroll);
      if (!fix) {
        layer(c, () => {
          c.translate(0, -125 * step(t, 4.11, 4.51));
          for (let i = 0; i < 4; i++)
            box(c, 98 + i * 8, 142 + Math.cos(i * 2) * 5, 5, 25 - Math.cos(i * 2) * 10, 3, black);
          text(c, 'Side A', 145, 156, 30, 630);
          text(c, 'Records', 1150, 156, 23, 510);
          text(c, 'Bag (0)', 1310, 156, 23, 510);
        });
      }
      sleeve(c, 137, 332, 434, t);
      productDetails(c, fix);
    });
  }
  function productDetails(c, fix = 0) {
    text(c, 'Low Tide', 876, 368, 87, 545);
    text(c, 'Mira Vale', 879, 451, 39, 465, '#606267');
    text(c, '$32', 878, 533, 49, 540);
    const y = button[1] - fix * 99;
    const tone = (a, b) => 'rgb(' + a.map((v, i) => Math.round(lerp(v, b[i], fix))).join(',') + ')';
    box(
      c,
      879,
      y - 43,
      410,
      86,
      43,
      tone([255, 255, 255], [231, 37, 52]),
      tone([32, 33, 36], [231, 37, 52]),
      2.3,
    );
    text(c, 'Add to bag', button[0], y + 1, 34, 535, tone([21, 21, 24], [255, 255, 255]), 'center');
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
    ctx.fillStyle = '#fff';
    ctx.strokeStyle = '#fff';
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
          for (let i = 0; i <= 160; i++) {
            const theta = angle + (i / 80 - 1) * span * winding;
            const x = Math.cos(theta) * radius + Math.cos(angle - PI) * offset * (1 - m);
            const y = Math.sin(theta) * radius + Math.sin(angle - PI) * offset * (1 - m);
            const arc = (1 - Math.pow(x / r, 2)) * 3.5 * f.squint * (1 - m);
            let [px, py] = point(x + side * 10.95 * (1 - m), y * (1 - flat) + arc);
            if (i === 0 && winding > 0) ctx.moveTo(px, py);
            else ctx.lineTo(px, py);
          }
        }
        ctx.closePath();
        ctx.fill('nonzero');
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
        ctx.lineCap = 'round';
        ctx.lineJoin = 'round';
        ctx.lineWidth = 2.9 * k;
        ctx.stroke();
      }
    }
  }

  const face0 = () => ({ gaze: { x: 0, y: 0 }, blink: 0, squint: 0, merge: 0, spin: 0, finish: 0 });
  function traffic(c, y) {
    ['#ff5e57', '#ffbd2f', '#29c840'].forEach((v, i) => disk(c, 32 + 24 * i, y, 7.3, v));
  }
  function browser(c, t, fix) {
    shop(c, t, fix);
    box(c, 0, 31, 1512, 68, 0, '#edf0f4');
    traffic(c, 65);
    for (let i = 0; i < 2; i++) {
      const x = 136 + i * 44,
        k = i ? -1 : 1;
      line(
        c,
        [
          [x + 6 * k, 56],
          [x - 3 * k, 65],
          [x + 6 * k, 74],
        ],
        i ? '#b5b8bd' : '#45484e',
        2.7,
      );
    }
    box(c, 416, 43, 680, 43, 22, '#fff', '#e1e3e6');
    text(c, 'sidea.store', 756, 65, 18, 475, black, 'center');
    line(
      c,
      [
        [1384, 57],
        [1384, 75],
      ],
      black,
      2,
    );
    line(
      c,
      [
        [1375, 66],
        [1393, 66],
      ],
      black,
      2,
    );
    box(c, 1439, 54, 22, 22, 5, null, black, 2);
    box(c, 1445, 48, 22, 22, 5, '#edf0f4', black, 2);
  }
  const sample = [572, 532];
  function editor(c, t) {
    // Switch to a floating editor window. The other app and the first
    // stroke remain in view behind it, just as they would on the Mac.
    const k = step(t, T.switch, 6.61);
    if (!k) return;
    layer(c, () => {
      c.translate(-890 * (1 - k), 0);
      layer(c, () => {
        shadow(c, 85, 34, 0.36);
        box(c, 64, 276, 746, 409, 24, '#202124');
      });
      c.translate(64, 276);
      box(c, 0, 0, 746, 409, 24, '#1c1e22', '#515153', 1);
      box(c, 0, 0, 746, 64, [24, 24, 0, 0], '#2b2d32');
      traffic(c, 32);
      text(c, 'theme.css', 374, 33, 25, 510, '#ffffff', 'center');
      const mono = (s, x, y, col) => text(c, s, x, y, 31, 480, col, 'left', -0.025, 'monospace');

      mono(':root {', 98, 114, '#efe7c2');
      ['paper', 'accent'].forEach((v, i) => {
        const y = 185 + i * 71,
          col = ['#fafafa', poppy][i];
        mono('--' + v + ':', 131, y, '#a3d2ff');
        box(c, 384, y - 18, 36, 36, 6, col, '#ffffff66', 1.5);
        mono(col + ';', 444, y, '#fff');
      });
      mono('}', 98, 327, 'white');
    });
  }
  function menu(c, t) {
    box(c, 0, 0, 1512, 32, 0, '#dfe6f1');
    text(c, '', 25, 16, 18, 530, black, 'center', 0, 'system-ui');
    text(c, t < T.switch + 0.2 ? 'Safari' : 'Code', 54, 16, 15, 660);
    text(c, 'File     Edit     View     Window     Help', 126, 16, 15, 465);
    disk(c, 1237, 16, 4, '#e88a10');
    box(c, 1254, 9, 17, 13, 3, null, '#774cc8', 2);
    line(
      c,
      [
        [1259, 25],
        [1267, 25],
      ],
      '#774cc8',
      2,
    );
    box(c, 1290, 10, 24, 12, 3, null, black, 1);
    box(c, 1292, 12, 17, 8, 1, black);
    box(c, 1316, 14, 2, 4, 1, black);
    for (const r of [4, 9, 14]) {
      c.beginPath();
      c.arc(1345, 23, r, PI * 1.23, PI * 1.77);
      c.strokeStyle = black;
      c.lineWidth = 2.6;
      c.stroke();
    }
    text(c, 'Mon 14 Dec  19:54', 1490, 16, 14, 530, black, 'right');
  }
  function eyes(c, t, p) {
    const elapsed = t - T.stop;
    const a = 1 - step(elapsed, T.ready + 1.71, T.ready + 1.85);
    if (t >= T.record && a > 0)
      layer(c, () => {
        c.globalAlpha *= a;
        box(c, 618.6, -4, 77, 36, [0, 0, 0, 12.48], '#000');
        const f = face0();
        const dx = p[0] - 652,
          dy = 13.76 - p[1],
          gain = 7.25 / Math.hypot(dx, dy, 85);
        f.gaze = { x: dx * gain, y: dy * gain };
        if (elapsed >= 0) stopFace(f, elapsed, T.ready);
        else f.blink = blink(t - T.record);
        paintFace(c, f, 651.88, 13.76, 1);
      });
    box(c, 673, -6, 166, 38, [0, 0, 12.5, 12.5], '#000');
    disk(c, 756, 12, 5, '#101116');
    disk(c, 756, 12, 3, '#0c1421');
    disk(c, 755, 11, 0.9, '#243049');
  }
  function capture(c, t, overlay = true) {
    browser(c, t, 0);
    editor(c, t);
    menu(c, t);
    let p = [740 + 300 * step(t, 3.5, T.circle), 432 + 230 * step(t, 3.5, T.circle)];
    if (t >= T.circle) {
      p = oval(c, ...button, 240, 62, step(t, T.circle, 5.42));
      const a = step(t, 5.42, 5.87);
      p = [lerp(p[0], 978, a), lerp(p[1], 576, a)];
      if (t > 5.86) {
        const tip = 970 + 205 * step(t, 5.86, 6.14);
        line(
          c,
          [
            [970, 576],
            [tip, 574],
          ],
          red,
          3.6,
        );
        p = [tip, 574];
      }
      if (t >= 6.14) {
        const k = step(t, 6.14, T.swatch);
        p = [lerp(1175, 534, k), lerp(574, 471, k) - 62 * Math.sin(k * PI)];
      }
      if (t >= T.swatch) {
        p = oval(c, ...sample, 162, 53, step(t, T.swatch, 7.82));
        const lift = step(t, 7.82, 8.38);
        p = [p[0] + 71 * lift, p[1] - 25 * lift];
      }
    }
    if (overlay) eyes(c, t, p);
    pointer(c, ...p, 0.81);
  }
  // RMS of the actual spoken request, sampled every 50 ms. This meter
  // accompanies the keystrokes in the film, never inside the MP4 thumbnail.
  const speech = [
    0.01, 0.0, 0.03, 0.22, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.91, 0.26, 0.14, 1.0, 1.0, 0.33, 0.25, 1.0,
    1.0, 0.45, 0.08, 0.95, 1.0, 1.0, 0.97, 0.9, 0.74, 0.81, 0.14, 0.38, 0.96, 1.0, 1.0, 1.0, 0.7, 0.16, 0.16,
    0.19, 0.18, 0.04, 0.01, 0.01, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.01, 0.62,
    1.0, 1.0, 1.0, 1.0, 1.0, 0.81, 1.0, 1.0, 1.0, 1.0, 0.69, 0.08, 0.93, 1.0, 0.97, 0.58, 0.2, 0.92, 1.0, 1.0,
    1.0, 0.85, 0.29, 0.26, 0.08, 0.03, 0.01,
  ];
  function showInput(c, t) {
    const k = step(t, 3.81, 4.05) - step(t, T.stop - 0.71, T.stop - 0.44);
    if (k <= 0) return;
    layer(c, () => {
      c.translate(0, 85 * (1 - k) + 30 * (1 - step(t, 4, 4.38)));
      c.globalAlpha = k;
      const pressed = step(t, 4.42, 4.52) - step(t, 6.16, 6.28) + step(t, 6.79, 6.91) - step(t, 7.82, 7.94);
      key(c, 'control', 738, 903, 187, pressed);
      c.translate(990, 947);
      box(c, -13, -26, 26, 37, 13, null, black, 4);
      c.beginPath();
      c.arc(0, -1, 22, 0, PI);
      c.lineWidth = 4;
      c.strokeStyle = black;
      c.stroke();
      line(
        c,
        [
          [0, 21],
          [0, 30],
        ],
        black,
        4,
      );
      line(
        c,
        [
          [-10, 30],
          [10, 30],
        ],
        black,
        4,
      );
      for (let i = 0; i < 17; i++) {
        const u = (t - 4.2) * 20 - (i - 7) * 0.73,
          n = Math.floor(u),
          a = u - n;
        const h = 7 + 52 * lerp(speech[n] || 0, speech[n + 1] || 0, smooth(a));
        box(c, 41 + i * 9, -h / 2, 5, h, 3, black);
      }
    });
  }
  function drawMac(c, t) {
    layer(display, () => {
      display.scale(2, 2);
      capture(display, t);
    });
    // Leave the swatch in view through the last word and the meter settling.
    const dt = t - T.stop;
    const zoom = step(t, 3.84, 4.61),
      back = step(t, 5.79, 6.66),
      stop = step(dt, -0.61, 0.08);
    const s = Math.exp(zoom * Math.log(1.37) - back * Math.log(1.075) + stop * Math.log(3.96));
    const x = 960 + 14 * zoom - 11 * back - 53 * stop;
    const y =
      stop > 0
        ? 65 + lerp(((597 - 65) * 1.37) / 1.075, ((76 * 1.37) / 1.075) * 3.96, stop) / s
        : 540 + 63 * zoom - 6 * back;
    layer(c, () => {
      view(c, x, y, s);
      window.mac(c, display.canvas, t);
      if (stop > 0.01) box(c, 794, 49, 302, 32, 0, '#dfe6f1');
    });
    defocus(c, t, 540 + (49 - y) * s);
    // Repaint the live face in vector space during the macro.
    if (stop > 0.01)
      layer(c, () => {
        view(c, x, y, s);
        c.translate(204, 49);
        c.beginPath();
        c.rect(590, 0, 302, 32);
        c.clip();
        eyes(c, t, [674, 351]);
      });
    showInput(c, t);
    const down = step(dt, -0.13, -0.01) - step(dt, 0.06, 0.23);
    const show = step(dt, -0.46, -0.23) - step(dt, 0.02, 0.17);
    if (show > 0)
      layer(c, () => {
        view(c, 960, 905, 1.26, 960, 904 + 135 * (1 - show));
        c.globalAlpha = show;
        key(c, 'control', 817, 863, 184, down);
        key(c, 'F', 1012, 863, 91, down);
      });
  }
  function opening(c, t) {
    // Four existing notes. Only the two references in the sentence react.
    const blue = '#2454ed';
    const pins = [
      [871, 721],
      [1036, 534],
      [1112, 450],
      [1284, 368],
    ];
    view(c, 724, 548, 1.31 + 0.092 * step(t, 0, 1.64));
    box(c, 0, 0, 1512, 1250, 0, '#fafafa');
    productDetails(c);
    for (const [i, [x, y]] of pins.entries()) {
      const at = i === 1 ? 0.57 : i === 2 ? 1.04 : -1;
      const pulse = step(t, at, at + 0.1) - step(t, at + 0.1, at + 0.32);
      layer(c, () => {
        c.translate(x, y);
        const r = 1 + 0.18 * pulse;
        c.scale(r, r);
        shadow(c, 12, 5, 0.2);
        disk(c, 0, 0, 31, 'white');
        c.shadowColor = 'transparent';
        disk(c, 0, 0, 28, blue);
        text(c, String(i + 1), 0, 1, 32, 630, 'white', 'center');
      });
    }
    layer(c, () => {
      c.translate(89, 485);
      shadow(c, 48, 15, 0.26);
      box(c, 0, 0, 758, 125, 25, 'white');
      c.shadowColor = 'transparent';
      box(c, 5, 5, 748, 115, 21, null, blue, 2.8);
      // The hesitation is after #2. Leave the whole correction in place
      // until the paper buckles.
      const message = 'Move this below #2… wait, #3?';
      const times = [
        0.025, 0.054, 0.082, 0.108, 0.131, 0.17, 0.2, 0.229, 0.258, 0.28, 0.318, 0.352, 0.38, 0.416, 0.46,
        0.5, 0.539, 0.57, 0.615, 0.73, 0.768, 0.8, 0.834, 0.866, 0.903, 0.945, 1.0, 1.04, 1.091,
      ];
      const msg = message.slice(0, times.filter((at) => t >= at).length);
      let x = 33;
      for (const part of msg.split(/(#[23])/)) {
        const ref = part.startsWith('#');
        text(c, part, x, 63, 42, ref ? 660 : 510, ref ? blue : black, 'left', -0.034);
        x += c.measureText(part).width;
      }
      box(c, x + 3, 37, 3, 51, 1.5, blue);
      disk(c, 696, 63, 34, msg ? blue : '#b8bcc4');
      c.strokeStyle = 'white';
      c.lineWidth = 4.6;
      c.lineCap = c.lineJoin = 'round';
      c.stroke(new Path2D('M696 78V48M682 62L696 48L710 62'));
    });
  }
  // Use one thumbnail for the clipboard, composer and sent message.
  const thumbs = surface(1512, 982);
  function video(c, x, y, w, h, r) {
    layer(c, () => {
      capture(thumbs, 5.67, false);
      box(c, x, y, w, h, r, '#fff');
      c.clip();
      // A cut-in of the capture, excluding the browser toolbars.
      const z = w / 1390;
      box(c, x, y, w, h, 0, '#fafafa');
      c.imageSmoothingQuality = 'high';
      c.beginPath();
      c.rect(x, y + h / 2 - 310 * z, w, 620 * z);
      c.clip();
      c.drawImage(thumbs.canvas, x + w / 2 - 755 * z, y + h / 2 - 531 * z, 1512 * z, 982 * z);
      play(c, x + w / 2, y + h / 2, Math.min(h, w) * 0.133, '#131315df', 'white');
    });
  }
  // Rack focus off Safari, leaving the real notch sharp. The small buffer
  // is sampled from this frame, so the glass follows the page on every seek.
  const frost = surface(480, 270);
  function defocus(c, t, top) {
    const strength = step(t, T.stop - 0.202, T.stop + 0.066);
    if (!strength) return;
    frost.clearRect(0, 0, 480, 270);
    frost.filter = 'blur(11px)';
    // Only the application behind the receipt falls out of focus.
    const below = top + 170;
    frost.drawImage(c.canvas, 0, below, 1920, 1080 - below, -24, -40, 528, 350);
    frost.filter = 'none';
    layer(c, () => {
      c.beginPath();
      c.rect(0, top, 1920, 1080 - top);
      c.clip();
      c.globalAlpha = strength;
      c.drawImage(frost.canvas, 0, 0, 1920, 1080);
      const veil = c.createLinearGradient(340, 0, 1280, 1080);
      veil.addColorStop(0, '#76829854');
      veil.addColorStop(0.6, '#53658478');
      veil.addColorStop(1, '#38475c8c');
      box(c, 0, 0, 1920, 1080, 0, veil);
    });
  }

  function clipboard(c, t) {
    const dt = t - T.stop - T.ready;
    if (dt < 0) return;
    const show = 1 - (1 + dt * 18) * Math.exp(-dt * 18);
    const leave = step(t, 10.97, 11.48);
    const settle = step(dt, 0.19, 3.08);
    const w = 1432,
      h = 408,
      r = 87;
    if (leave > 0) {
      receipt.clearRect(0, 0, 1920, 1080);
      paint(receipt);
      layer(c, () => {
        c.filter = 'blur(' + 20 * leave + 'px)';
        c.drawImage(receipt.canvas, 0, 0);
      });
    } else paint(c);
    function paint(c) {
      layer(c, () => {
        c.globalAlpha = (0.18 + 0.82 * step(dt, 0, 0.113)) * (1 - 0.32 * leave);
        view(
          c,
          w / 2,
          h / 2,
          (0.85 + 0.15 * show + 0.037 * settle) * (1 - 0.03 * leave),
          960,
          631 - 99 * (1 - show) - 12 * settle - 42 * leave,
        );
        layer(c, () => {
          shadow(c, 95, 40, 0.34);
          box(c, 0, 0, w, h, r, '#0a0e166e');
          shadow(c, 16, 6, 0.24);
          box(c, 0, 0, w, h, r, '#0a0e1640');
        });
        const glass = c.createLinearGradient(0, -12, 35, h);
        glass.addColorStop(0, '#393b42c9');
        glass.addColorStop(0.55, '#18191ed8');
        glass.addColorStop(1, '#101116dd');
        box(c, 0, 0, w, h, r, glass);
        const rim = c.createLinearGradient(0, 10, w, h);
        ['#ffffffcc', '#ffffff38', '#ffffff5c', '#ffffff19', '#ffffff87'].forEach((v, i) =>
          rim.addColorStop(i / 4, v),
        );
        box(c, 1, 1, w - 2, h - 2, r - 1, null, rim, 2.6);
        layer(c, () => {
          c.clip();
          const glint = c.createRadialGradient(95 + 130 * settle, 221, 0, 110, 228, 520);
          glint.addColorStop(0, '#4a77ef38');
          glint.addColorStop(1, '#4a77ef00');
          box(c, 0, 0, w, h, 0, glint);
        });
        layer(c, () => {
          shadow(c, 26, 10, 0.32);
          box(c, 70, 85, 333, 238, 32, '#111');
        });
        video(c, 70, 85, 333, 238, 32);
        box(c, 70, 85, 333, 238, 32, null, '#ffffff9a', 2);
        // The same overlapping sheets as the clipboard glyph in Spotlight.
        layer(c, () => {
          c.translate(382, 303);
          shadow(c, 12, 4, 0.33);
          disk(c, 0, 0, 50, '#3a3c43');
          c.shadowColor = 'transparent';
          box(c, -21, -13, 31, 38, 6, '#f4f5f9');
          box(c, -10, -25, 31, 38, 6, '#f4f5f9', '#3a3c43', 4);
          line(
            c,
            [
              [5, -25],
              [5, -11],
              [21, -11],
            ],
            '#3a3c43',
            3,
          );
        });
        text(c, 'Video copied to clipboard', 478, 131, 70, 485, '#f5f6fa', 'left', -0.023);
        text(c, '26 ms', 470, 262, 118, 565, '#fff', 'left', -0.024);
        disk(c, 846, 263, 9, '#a7a8ae');
        text(c, '1.48 MB', 931, 262, 113, 565, '#fff', 'left', -0.024);
      });
    }
  }
  function icon(c, name, x, y, s = 1, col = '#b8b8bc') {
    const paths = {
      clip: 'M23 11L12 22C4 30 -4 20 3 13L15 1C21 -5 29 2 23 8L11 20C7 24 3 19 7 15L17 5',
      film: 'M1 2H24V24H1ZM6 2V24M19 2V24M6 13H19M1 8H6M19 8H24M1 18H6M19 18H24',
      host: 'M2 1H25V10H2ZM2 15H25V24H2ZM6 5H8M6 19H8',
      folder: 'M1 5Q1 2 4 2H10L14 6H23Q26 6 26 9V21Q26 24 23 24H4Q1 24 1 21Z',
      branch:
        'M6 1V17M6 17C6 9 21 16 21 6M6 17A3 3 0 1 0 6 23A3 3 0 1 0 6 17M21 0A3 3 0 1 0 21 6A3 3 0 1 0 21 0',
      shield: 'M13 1Q18 5 24 6V13Q24 21 13 26Q2 21 2 13V6Q8 5 13 1M8 13L12 16L18 10',
      enter: 'M22 3V15H3M10 8L3 15L10 22',
      tick: 'M1 13L10 21L25 4',
    };
    layer(c, () => {
      c.translate(x, y);
      c.scale(s, s);
      c.strokeStyle = col;
      c.lineWidth = 2.1;
      c.lineCap = 'round';
      c.lineJoin = 'round';
      c.stroke(new Path2D(paths[name]));
    });
  }
  const filename = '1797246318096.mp4';
  function composer(c, t) {
    const filled = step(t, T.paste, T.paste + 0.32);
    const sent = step(t, T.send, T.send + 0.67);
    const hot = step(t, T.focus, T.focus + 0.09);
    const white = '#f3f2f2',
      grey = '#bdbbbc';
    const lift = 138 * step(t, T.focus, T.paste + 0.18);
    const bottom = 811,
      top = bottom - 239 - 176 * filled * (1 - sent);

    layer(c, () => {
      c.translate(0, -lift + 289 * sent + 449 * step(t, T.fixed - 0.3, T.fixed + 0.24));
      box(c, 187, top, 1546, bottom - top, 44, '#201f20', hot ? '#484749' : '#323133', 2.4);
      if (filled > 0 && sent < 1) {
        layer(c, () => {
          const fold = step(t, T.send, T.send + 0.21);
          // Reveal the thumbnail through the expanding composer. Keep the
          // filename anchored clear of the paperclip throughout the paste.
          c.clip();
          const attachment = bottom - 415;
          c.globalAlpha = filled * (1 - fold);
          view(
            c,
            353,
            attachment + 112,
            0.91 + 0.09 * filled - 0.16 * fold,
            353,
            attachment + 112 - 55 * fold,
          );
          video(c, 237, attachment + 36, 232, 153, 21);
          disk(c, 440, attachment + 63, 21, '#222225cf');
          text(c, '×', 440, attachment + 62, 32, 430, 'white', 'center');
          icon(c, 'film', 244, attachment + 225, 1.51, white);
          text(c, filename, 303, attachment + 246, 46, 460, white);
        });
      } else if (t < T.focus || sent === 1) {
        layer(c, () => {
          c.globalAlpha = 1 - sent + step(t, T.send + 0.67, T.send + 0.95);
          text(c, 'Ask Astra', 241, top + 76, 46, 440, '#99979a');
        });
      } else if (t < T.paste) box(c, 241, top + 45, 4, 56, 1, 'white');
      icon(c, 'clip', 249, 702, 1.6, grey);
      layer(c, () => {
        c.globalAlpha = 0.77;
        c.drawImage(knot, 1043, 699, 48, 48);
      });
      text(c, '6.3 Astra', 1110, 725, 47, 530, '#eee');
      text(c, 'Medium', 1321, 725, 47, 500, grey);
      const press = step(t, T.send - 0.08, T.send) - step(t, T.send, T.send + 0.13);
      disk(c, 1642, 723, 54 - 6 * press, filled ? '#e4e2e3' : '#49494b');
      if (sent > 0.56) box(c, 1625, 706, 34, 34, 6, '#211e22');
      else
        line(
          c,
          [
            [1642, 744],
            [1642, 704],
            [1624, 722],
            [1642, 704],
            [1660, 722],
          ],
          '#211e22',
          6,
        );
      icon(c, 'host', 222, 864, 1.4, white);
      text(c, 'Linux home server', 281, 883, 46, 555, white);
      const edge = 716;
      line(
        c,
        [
          [edge, 856],
          [edge, 906],
        ],
        '#4b494e',
        2,
      );
      icon(c, 'folder', edge + 46, 864, 1.4, grey);
      text(c, 'Current checkout', edge + 104, 883, 38, 450, grey);
      icon(c, 'branch', 1301, 864, 1.4, grey);
      text(c, 'main', 1357, 883, 38, 450, grey);
      icon(c, 'shield', 1512, 864, 1.4, grey);
      text(c, 'Auto', 1569, 883, 38, 450, grey);
    });
    const a = step(t, 11.12, T.focus),
      b = step(t, T.focus + 0.02, 12.49);
    layer(c, () => {
      c.globalAlpha = 1 - step(t, 12.02, 12.22);
      pointer(
        c,
        1455 - 727 * a + 465 * b,
        325 + 312 * a + 157 * b + 37 * Math.sin(a * PI),
        1.04 - 0.16 * (step(t, 11.79, T.focus) - step(t, T.focus, 11.94)),
      );
    });
  }
  function shortcut(c, t, at, kind) {
    const u = step(t, at - 0.31, at - 0.065) - step(t, at + 0.11, at + 0.27);
    if (u <= 0) return;
    const p = step(t, at - 0.085, at) - step(t, at, at + 0.135);
    layer(c, () => {
      view(c, 960, 216, 1.26, 960, 918 + 48 * (1 - u));
      c.globalAlpha = u;
      if (kind === 'paste') {
        key(c, '⌘', 857, 176, 98, p);
        key(c, 'V', 966, 176, 98, p);
      } else {
        key(c, 'return', 845, 170, 230, p);
        icon(c, 'enter', 1030, 198, 1, 'white');
      }
    });
  }
  // The sent clip and the response stay in one scrollable conversation.
  function thread(c, t) {
    box(c, 0, -0.5, 1920, 1081, 0, '#151415');
    c.shadowColor = 'transparent';
    const sent = step(t, T.send, T.send + 0.79);
    if (t < T.fixed + 0.46) composer(c, t);
    if (sent < 1) {
      layer(c, () => {
        c.translate(0, -146 * step(t, 11.86, 12.55) - 330 * sent);
        c.globalAlpha = step(t, 11.28, 11.66);
        c.drawImage(knot, 196, 197, 62, 62);
        text(c, 'Record shop', 289, 227, 49, 535, '#f3f3f3');
        text(c, 'The product page is ready.', 198, 324, 46, 430, '#bebcc0');
      });
      shortcut(c, t, T.paste, 'paste');
      shortcut(c, t, T.send, 'return');
    }
    if (!sent) return;
    const scroll = step(t, T.fixed - 0.19, T.fixed + 0.55);
    layer(c, () => {
      c.translate(0, 255 * (1 - sent) - 336 * scroll - 33);
      c.globalAlpha = step(sent, 0.36, 0.94);
      box(c, 1031, 137, 698, 156, 40, '#242325');
      video(c, 1053, 155, 180, 120, 20);
      text(c, filename, 1266, 215, 41, 465, '#eeedef');
      c.globalAlpha *= step(t, 18.28, 18.84);
      reply(c, t);
    });
  }
  function reply(c, t) {
    const watch = step(t, T.watch - 0.13, T.watch + 0.13);
    const progress = clamp((t - T.watch) / 1.32);
    const finish = step(t, T.fixed - 0.29, T.fixed + 0.06);
    const ink = '#f2f1f3';
    const y = 476;
    c.drawImage(knot, 198, y - 35, 70, 70);
    text(c, 'Astra', 297, y, 58, 550, ink);
    if (watch < 1)
      layer(c, () => {
        c.globalAlpha *= 1 - step(watch, 0, 0.54);
        const x = 204 + (((t - 18.24) * 454) % 685);
        const sheen = c.createLinearGradient(x, 0, x + 220, 0);
        for (const [i, color] of ['#97969a', '#fff', '#97969a'].entries()) sheen.addColorStop(i / 2, color);
        text(c, 'Thinking', 483, y + 2, 49, 445, sheen);
      });
    if (watch > 0 && finish < 1)
      layer(c, () => {
        c.globalAlpha *= step(watch, 0.46, 1) * (1 - step(finish, 0, 0.51));
        icon(c, 'film', 486, y - 20, 1.63);
        text(c, 'Watching video', 558, y, 50, 455, '#d9d7db');
        box(c, 962, y - 8, 410, 16, 8, '#3b393e');
        box(c, 962, y - 8, 16 + 394 * progress, 16, 8, '#f6f5f7');
      });
    if (finish > 0)
      layer(c, () => {
        c.globalAlpha *= step(finish, 0.48, 1);
        icon(c, 'tick', 482, y - 17, 1.45, '#b5b4b8');
        text(c, 'Watched video', 541, y + 1, 46, 430, '#b5b4b8');
        const lineIn = step(t, T.fixed - 0.08, T.fixed + 0.24);
        c.globalAlpha *= lineIn;
        text(
          c,
          'I moved the button under the price and made it red.',
          198,
          y + 108 + 32 * (1 - lineIn),
          53,
          455,
          ink,
        );
        const reveal = step(t, T.fixed + 0.04, T.fixed + 0.47);
        if (reveal <= 0) return;
        c.globalAlpha *= reveal;
        const frame = shot(t);
        box(c, 198, 679 + 45 * (1 - reveal), frame.w, frame.h, 31, '#fafafa');
        c.clip();
        view(c, 728, 549, frame.s, 198 + frame.w / 2, 679 + frame.h / 2 + 45 * (1 - reveal));
        shop(c, t, 1);
      });
  }
  function shot(t) {
    const w = 1406 + 34 * step(t, T.fixed + 0.31, T.end + 0.2);
    return { w, h: w * 0.444, s: w / 1350 };
  }
  function discPosition(t) {
    const { w, h, s } = shot(t);
    const left = 198 + w / 2 + (137 - 728) * s;
    const top = 679 - 369 + h / 2 + (332 - 549) * s;
    const size = 434 * s;
    return {
      left,
      top,
      size,
      x: left + ((397 + 5 * Math.sin(t * 1.1)) * size) / 480,
      y: top + size / 2,
      r: (size * 236) / 480,
    };
  }
  function close(c, t) {
    // Carry the actual disc out of Astra's inline screenshot. Its sleeve
    // stays in the message while the record clears the right edge.
    const u = step(t, T.end, T.end + 0.93);
    const disc = discPosition(t);
    const x = lerp(disc.x, 960, u) + 218 * Math.sin(Math.PI * u);
    const y = lerp(disc.y, 540, u);
    const r = lerp(disc.r, 1170, u ** 1.45);
    layer(c, () => {
      c.translate(x, y);
      c.rotate(4.85 * u);
      shadow(c, 24, 11, 0.27);
      c.drawImage(record.canvas, -r, -r, r * 2, r * 2);
    });
    if (u < 0.42) {
      layer(c, () => {
        const slide = step(u, 0, 0.42);
        c.globalAlpha = 1 - step(slide, 0.65, 1);
        shadow(c, 36, 17, 0.29);
        c.drawImage(jacket.canvas, disc.left - 338 * slide, disc.top, disc.size, disc.size);
      });
    }
    if (u < 0.015) return;
    disk(c, x, y, r * (0.309 + 0.82 * u), '#f8f9fb');
    layer(c, () => {
      const k = arrive(t, T.end + 0.2, T.end + 1.29);
      c.translate(x, y);
      c.scale(k, k);
      const size = 330 + 65 * step(t, 24.52, 28.45);
      c.translate(0, -69 * step(t, 24.78, 26.2));
      c.drawImage(mark, -size / 2, -size / 2 - 86, size, size);
      const n = step(t, 24.64, 25.35);
      if (n > 0)
        layer(c, () => {
          view(c, 0, 156, n * 1.4, 0, 213);
          c.rotate(-0.045 * (1 - n));
          key(c, 'control', -155, 116, 184);
          key(c, 'F', 48, 116, 105);
        });
      const caption = arrive(t, 25.51, 26.56);
      if (caption > 0)
        layer(c, () => {
          box(c, -750, 332, 1500, 117, 0, '#f8f9fb');
          c.clip();
          text(
            c,
            'An open-source macOS app',
            0,
            384 + 102 * (1 - caption),
            64,
            465,
            '#33363d',
            'center',
            -0.035,
          );
        });
    });
  }
  function depart(c, t) {
    const elapsed = t - T.send;
    layer(display, () => {
      display.scale(2, 2);
      box(display, 0, 0, 1512, 982, 0, '#151415');
      layer(display, () => {
        view(display, 960, 540, 0.7875, 756, 491);
        thread(display, t);
      });
      box(display, 673, -6, 166, 38, [0, 0, 12.5, 12.5], '#000');
    });
    window.flight(c, elapsed, T.returned - t, display.canvas, t);
  }

  // Short shutter on fast camera moves only. Integrate sub-frame poses,
  // never the preceding frame. The notch and key contacts stay frame-exact.
  const fastMoves = [
    [T.crush, T.crush + 1.16],
    [3.5, 4.42],
    [T.switch, 6.61],
    [T.stop - 0.61, T.stop - 0.03],
    [11.03, 11.6],
    [13.64, 14.99],
    [17.28, 18.23],
    [18.48, 19.83],
    [24.1, 24.94],
  ];
  let exposureFrame;
  function render(seconds) {
    const span = fastMoves.find(([a, b]) => seconds >= a && seconds < b);
    if (!span || ctx.canvas.hasAttribute('data-poster')) return draw(ctx, seconds);
    exposureFrame ??= surface();
    const [a, b] = span;
    const aperture = step(seconds, a, a + 0.08) * (1 - step(seconds, b - 0.08, b));
    layer(ctx, () => {
      let weight = 0;
      for (let i = -3; i <= 3; i++) {
        draw(exposureFrame, seconds + (aperture * i) / 720);
        const w = 4 - Math.abs(i);
        weight += w;
        ctx.globalAlpha = w / weight;
        ctx.drawImage(exposureFrame.canvas, 0, 0);
      }
    });
  }
  function draw(c, seconds) {
    box(c, 0, 0, 1920, 1080, 0, ground);
    if (c.canvas.hasAttribute('data-poster')) {
      layer(display, () => {
        display.scale(2, 2);
        capture(display, 5.51);
      });
      window.mac(c, display.canvas, 8);
      return;
    }
    const enter = step(seconds, T.chatIn, 11.68);
    if (seconds > T.crush && enter < 1) drawMac(c, seconds);
    if (seconds < T.crush + 1.16) {
      layer(paper, () => opening(paper, Math.min(seconds, T.crush)));
      if (seconds <= T.crush) c.drawImage(paper.canvas, 0, 0);
      else window.crush(c, paper.canvas, seconds - T.crush);
    }
    // Let the new window physically occlude the clipboard as focus shifts.
    if (seconds >= T.stop && enter < 0.84) clipboard(c, seconds);
    if (seconds >= T.send && seconds < T.returned) depart(c, seconds);
    else if (seconds >= T.chatIn && seconds < T.end + 0.93)
      layer(c, () => {
        c.translate(0, 1080 * (1 - enter));
        if (enter < 1) shadow(c, 52, -11, 0.28);
        if (seconds >= T.returned) return thread(c, seconds);
        // Move the entire raster at subpixel precision. Individual text runs
        // otherwise snap to different baselines during the slow approach.
        thread(conversation, seconds);
        box(c, 0, 0, 1920, 1080, 0, '#151415');
        c.shadowColor = 'transparent';
        view(c, 960, 540, 0.959 + 0.041 * step(seconds, 11.42, T.send));
        c.drawImage(conversation.canvas, 0, 0);
      });
    if (seconds >= T.end) close(c, seconds);
  }
  Promise.all([
    document.fonts.load('500 32px InterV'),
    ...(ctx.canvas.hasAttribute('data-poster') ? [] : [mark.decode(), knot.decode()]),
  ]).then(() => {
    artwork();
    const time = { t: 0 },
      tl = gsap.timeline({ paused: true });
    tl.to(time, { t: T.duration, duration: T.duration, ease: 'none', onUpdate: () => render(time.t) });
    window.__filmRender = render;
    window.addEventListener('hf-seek', (e) => render(e.detail.time));
    window.__timelines = window.__timelines || {};
    window.__timelines.main = tl;
    render(0);
  });
})();
