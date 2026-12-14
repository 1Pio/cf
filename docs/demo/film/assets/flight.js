// Local seconds from the single Return. The attachment unfolds into two
// dihedral wings and a pleated keel. The print lives in wing coordinates.
(() => {
  const clamp = (x) => Math.max(0, Math.min(1, x));
  const smooth = (a, b, t) => {
    const u = clamp((t - a) / (b - a));
    return u * u * (3 - 2 * u);
  };
  const { sin, cos, PI } = Math;
  const red = '#ff2129';

  function gradient(c, a, b, ...colors) {
    const g = c.createLinearGradient(...a, ...b);
    colors.forEach((color, i) => g.addColorStop(i / (colors.length - 1), color));
    return g;
  }
  function poly(c, fill, ...points) {
    c.beginPath();
    for (const p of points) c.lineTo(...p);
    c.closePath();
    c.fillStyle = fill;
    c.fill();
  }
  function oval(c, x, y, w, h, ink) {
    c.save();
    c.translate(x, y);
    c.scale(w, h);
    const shade = c.createRadialGradient(0, 0, 0, 0, 0, 1);
    shade.addColorStop(0, ink);
    shade.addColorStop(1, 'rgba(22,33,50,0)');
    c.fillStyle = shade;
    c.fillRect(-1, -1, 2, 2);
    c.restore();
  }

  function air(c, t) {
    c.save();
    c.globalAlpha *= smooth(-0.49, 0.48, t) * (1 - smooth(2.38, 2.93, t));
    c.translate(960, 540);
    c.rotate(-0.087 - 0.055 * sin(t * 3));
    for (let i = 0; i < 47; i++) {
      const a = (i * 0.61803399) % 1;
      const y = -734 + ((i * 511.7) % 1450);
      const x = ((i * 2971.2 - t * (1350 + a * 1600) + 16384) % 4096) - 2048;
      const len = 210 + a * a * 730;
      const ink = i % 8 ? '#52617755' : '#ff212997';
      const g = gradient(c, [x - len, 0], [x, 0], '#ffffff00', ink, '#ffffff00');
      poly(c, g, [x - len, y], [x - 80, y - 3 * a - 1], [x, y], [x - 80, y + 3 * a + 1]);
    }
    c.restore();
  }

  // Follow the folded attachment out towards the lens, across the set,
  // then down onto the top of the tower. Bank around the paper's spine.
  function folded(c, sec, target) {
    const t = sec - 1.4;
    const open = smooth(0.035, 0.65, sec);
    const launch = smooth(0.02, 1.85, sec);
    const pass = smooth(1.16, 3.68, sec);
    const dive = smooth(3.52, 4.64, sec);
    const dock = smooth(4.52, 4.74, sec);
    // Foreshorten as the plane recedes from the foreground. Aim the nose,
    // not its centre, so the tip only touches the case once.
    const scale =
      (0.195 + 0.667 * smooth(0.14, 2.12, sec) + 0.04 * sin(3.4 * t) * launch) *
      (1 - 0.82 * smooth(2.97, 4.18, sec)) *
      (1 - dock);
    if (scale < 0.001) return;
    const pitch = -0.32 + 0.244 * open + 0.085 * sin(t * 3.35) + 1.73 * dive;
    const bank = 0.89 + 0.14 * sin(t * 3.8 + 0.8) - 0.37 * dive;
    const yaw = 0.27 + 0.117 * sin(t * 2.9) - 0.18 * dive;

    // Orthographic projection. u is the spine, v the wingspan and h the
    // height above the ridge. The wings rotate independently about the spine.
    const project = (u, v, h = 0) => [
      u * cos(yaw) + v * sin(yaw),
      (v * cos(yaw) - u * sin(yaw)) * sin(bank) - h * cos(bank),
    ];
    const nose = project(645, 0);
    const aim = smooth(3.06, 4.16, sec);
    const rise = 1 - smooth(3.26, 4.11, sec);
    const guideX = 353 + 636 * launch + 44 * pass;
    const guideY = 370 + 26 * launch - 31 * pass - 42 * sin(sec * 3.4) * launch;
    const dx = (nose[0] * cos(pitch) - nose[1] * sin(pitch)) * scale;
    const dy = (nose[0] * sin(pitch) + nose[1] * cos(pitch)) * scale;
    const turn = smooth(2.9, 3.49, sec);
    const noseX = (guideX + dx) * (1 - turn) + (1540 + 17 * aim) * turn;
    const x = noseX * (1 - aim) + target.x * aim - dx;
    const y = guideY * rise + (target.y - dy - 74 * (1 - smooth(4.19, 4.65, sec))) * (1 - rise);
    c.save();
    c.globalAlpha *= smooth(0.0, 0.18, sec);
    c.translate(x, y);
    c.scale(scale, scale);
    c.rotate(pitch);
    const ridge = project(-526, 0, -197);
    const far = project(-438, -52);
    const near = project(-438, 52);
    const wing = (side) => {
      const angle = 0.09 + 0.08 * sin(4 * t + side) + (1 - open) * 0.73;
      return project(side < 0 ? -555 : -458, side * (52 + 405 * cos(angle)), 405 * sin(angle));
    };
    const tip = wing(-1),
      edge = wing(1);
    const mid = (a, b, u) => [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u];
    const seam = mid(far, nose, 0.67);

    // Wingtip vapour stretches out of the red trim as the camera falls
    // behind. Fade it into the paper, keeping the space ahead of the nose clear.
    c.save();
    c.globalAlpha *= smooth(0.88, 1.64, sec) * (1 - smooth(3.32, 3.87, sec));
    for (const [u, v] of [tip, edge]) {
      const run = 980 / scale;
      const d = 50 * sin(5 * t) - 100;
      c.beginPath();
      c.moveTo(u, v);
      c.bezierCurveTo(u - 205, v + 28, u - 0.44 * run, v + d, u - run, v + 100);
      c.bezierCurveTo(u - 0.44 * run, v + d + 8, u - 205, v + 37, u, v + 4);
      c.fillStyle = gradient(c, [u - run, v], [u, v], '#ff212900', '#ff212920', '#ff212987');
      c.fill();
    }
    c.restore();

    // Contact shadows on the folded sheets and a thin exposed cut edge.
    c.save();
    c.shadowColor = 'rgba(27,41,67,.20)';
    c.shadowOffsetY = 32 * scale;
    c.shadowBlur = 53 * scale;
    poly(c, '#b7bfcb', tip, nose, edge, near, ridge, far);
    c.restore();
    poly(c, gradient(c, tip, far, '#eceff4', '#fff', '#e1e5ec', '#abb4c2'), tip, nose, far);
    poly(c, gradient(c, tip, far, '#adb7c5', '#eef1f7', '#fff'), tip, nose, mid(tip, far, 0.27));
    poly(c, red, tip, mid(tip, nose, 0.012), mid(far, nose, 0.014), far);
    poly(c, gradient(c, far, ridge, '#697890', '#b2bece'), far, nose, ridge);
    poly(c, gradient(c, near, ridge, '#921122', '#ed1726', red), near, nose, ridge);
    poly(c, '#fff7f7', mid(near, ridge, 0.89), nose, mid(near, ridge, 0.91));
    poly(c, gradient(c, near, edge, '#ebeff4', '#fff', '#e8ecf3', '#cad0da'), near, nose, edge);
    poly(c, gradient(c, edge, seam, '#bac3d2', '#e2e6ed', '#e9edf4'), edge, nose, mid(edge, near, 0.125));
    poly(c, '#ffffff', near, nose, mid(near, edge, 0.012));
    poly(c, '#8d99aa', edge, nose, [edge[0], edge[1] + 2]);

    // Print and the airline stripes both use the same in-plane basis.
    c.save();
    c.transform(
      (nose[0] - near[0]) / 1083,
      (nose[1] - near[1]) / 1083,
      (edge[0] - near[0]) / 405,
      (edge[1] - near[1]) / 405,
      ...near,
    );
    c.beginPath();
    c.moveTo(0, 0);
    c.lineTo(1083, 0);
    c.lineTo(0, 405);
    c.closePath();
    c.clip();
    c.fillStyle = red;
    c.fillRect(0, 0, 15, 405);
    c.fillRect(24, 0, 5, 405);
    c.fillStyle = '#181d27';
    c.font = '585 131px InterV, sans-serif';
    c.letterSpacing = '-5px';
    c.textAlign = 'left';
    c.textBaseline = 'alphabetic';
    c.fillText('1.48 MB', 72, 151);
    c.letterSpacing = '-2px';
    c.fillStyle = '#454d5c';
    c.font = '550 65px InterV, sans-serif';
    c.fillText('30 sec video', 75, 226);
    c.restore();
    c.restore();
  }

  function box(c, x, y, w, h, r, color) {
    c.fillStyle = color;
    c.beginPath();
    c.roundRect(x, y, w, h, r);
    c.fill();
  }

  function casework(c, t) {
    c.save();
    // Project the top and side in the same direction as the ground shadow.
    const hit = smooth(4.59, 4.74, t) * (1 - smooth(4.82, 5.37, t));
    poly(
      c,
      gradient(c, [-96, -54], [170, 0], '#8a929c', '#313743'),
      [-102, -53],
      [153, -53],
      [267, 4],
      [7, 4],
    );
    for (let n = 0; n < 16; n++) {
      const x = -65 + n * 12;
      poly(c, '#191d22', [x, -44], [x + 5, -44], [x + 78, -8], [x + 73, -8]);
    }
    poly(c, gradient(c, [-101, 0], [0, 0], '#343a42', '#171b22'), [-102, -53], [8, 2], [8, 677], [-102, 616]);
    for (let n = 0; n < 2; n++) {
      const x = -87 + n * 67;
      poly(
        c,
        '#ffffff20',
        [x, -42 + (x + 87) / 2],
        [x + 2, -41 + (x + 87) / 2],
        [x + 2, 604 + (x + 87) / 2],
        [x, 604 + (x + 87) / 2],
      );
    }
    const alloy = (...colors) => gradient(c, [0, 0], [262, 0], ...colors);
    oval(c, 138, 694, 335, 48, '#131e3380');
    oval(c, 138, 692, 200, 14, '#010208ad');
    for (const x of [8, 219]) box(c, x, 677, 38, 18, 4, '#15181d');
    box(c, -2, 0, 275, 681, 12, alloy('#a4a7ac', '#555b66', '#242831', '#101217'));
    box(c, 0, 2, 271, 676, 10, alloy('#434950', '#2b3038', '#1f232a', '#23272d'));
    box(c, 10, 16, 251, 585, 7, '#111418');

    c.save();
    c.beginPath();
    c.roundRect(12, 17, 247, 582, 5);
    c.clip();
    c.fillStyle = '#080a0d';
    c.fillRect(12, 17, 247, 582);
    for (let i = 0; i < 3; i++) {
      c.save();
      c.translate(136, 114 + i * 195);
      c.rotate(t * 6 + i * 2);
      for (let blade = 0; blade < 10; blade++) {
        c.rotate(PI / 5);
        c.beginPath();
        c.moveTo(-4, -18);
        c.bezierCurveTo(-53, -30, -49, -58, -18, -91);
        c.quadraticCurveTo(-7, -94, 27, -86);
        c.quadraticCurveTo(-7, -58, 10, -18);
        c.fillStyle = gradient(c, [-35, -36], [14, -86], '#0a0d12', '#242a31', '#14181f');
        c.fill();
      }
      box(c, -32, -32, 64, 64, 32, '#13161b');
      c.restore();
    }
    const slat = gradient(c, [20, 0], [106, 584], '#58616d', '#2a3039', '#252932');
    for (let x = 11; x < 261; x += 8) {
      c.fillStyle = slat;
      c.fillRect(x, 16, 4.5, 585);
      c.fillStyle = '#ffffff23';
      c.fillRect(x, 16, 1, 585);
      c.fillStyle = '#00000066';
      c.fillRect(x + 3, 16, 1.5, 585);
    }
    c.restore();
    box(c, 218, 626, 27, 27, 14, alloy('#0b0c0d', '#121418', '#000000'));
    box(c, 220, 628, 23, 23, 12, '#373b40');
    box(c, 230, 632, 2.5, 7, 1, '#effaff');
    c.beginPath();
    c.arc(231.5, 640, 6, -1, 4.1);
    c.strokeStyle = '#e6f2fa';
    c.lineWidth = 1.8;
    c.stroke();
    box(c, 27, 634, 22, 10, 2, '#0d0f14');
    box(c, 28, 635, 19, 3, 1, '#777d8b');
    box(c, 61, 634, 22, 10, 2, '#0d0f14');
    box(c, 62, 635, 19, 3, 1, '#777d8b');
    box(c, 94, 636, 14, 6, 3, '#080b0e');
    box(c, 121, 634, 10, 10, 5, '#060809');
    box(c, 28, 612, 34, 2, 1, red);
    if (hit > 0) {
      c.globalAlpha *= hit;
      oval(c, 78, -23, 174, 51, '#ff33477a');
      c.shadowColor = red;
      c.shadowBlur = 14;
      box(c, 28, 611, 34, 4, 2, '#ff8586');
      box(c, 2, 1, 266, 2, 1, '#ff4343');
    }
    c.restore();
  }

  // A shared camera. The laptop sits on the near plane and the tower
  // stands further downstage. Move the lens home along the same axis.
  window.flight = (c, sec, remaining, screen, time) => {
    const distance = Math.min(sec, remaining);
    const wide = smooth(0.04, 1.6, distance);
    const track = smooth(0.23, 1.94, sec) * smooth(0.2, 1.55, remaining);
    const approach = smooth(3.11, 4.61, sec) * smooth(0.25, 1.43, remaining);
    const zoom = Math.exp(Math.log(1 / 0.7875) * (1 - wide) + Math.log(0.545) * wide + 0.11 * approach);
    const pan = 970 * track + 180 * approach;
    const tilt = 293 * wide + 18 * approach;
    const project = (x, y, depth) => {
      const k = zoom / (1 + (depth * zoom) / 2700);
      return { x: 960 + (x - pan) * k, y: 540 + (y + tilt) * k, k };
    };
    const mac = project(0, 0, 0);
    const tower = project(2190, 349, 390);
    const scale = 1.3 * tower.k;
    const top = tower.y - 694 * scale;
    const left = tower.x - 80 * scale;
    c.save();
    c.fillStyle = '#fff';
    c.fillRect(0, 0, 1920, 1080);
    c.translate(mac.x, mac.y);
    c.scale(mac.k, mac.k);
    c.translate(-960, -540);
    window.mac(c, screen, time, distance);
    c.restore();
    if (left - 250 * scale < 1920) {
      c.save();
      c.translate(left, top);
      c.scale(scale, scale);
      casework(c, sec);
      c.restore();
    }
    if (sec >= 4.74) return;
    c.save();
    c.globalAlpha = 0.53;
    air(c, sec - 1.19);
    c.restore();
    folded(c, sec, { x: tower.x, y: top - 19 * scale });
  };
})();
