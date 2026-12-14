// 14-inch MacBook Pro. One logical unit = 0.2 mm at the display.
// Long-lens studio camera, hinged display and a moving plane for each key.
(() => {
  const { sin, cos, PI } = Math;
  const pitch = 93.6;
  const half = (15 * pitch) / 2;
  const firstRow = 76;
  const mix = (a, b, p) => a + (b - a) * p;
  function ease(t, a, b) {
    const x = Math.min(1, Math.max(0, (t - a) / (b - a)));
    return x * x * x * (10 - 15 * x + 6 * x * x);
  }

  function rect(c, x, y, w, h, r, fill) {
    c.beginPath();
    c.roundRect(x, y, w, h, r);
    c.fillStyle = fill;
    c.fill();
  }
  function line(c, x, y, u, v, width, color) {
    c.beginPath();
    c.moveTo(x, y);
    c.lineTo(u, v);
    c.lineWidth = width;
    c.strokeStyle = color;
    c.stroke();
  }
  function grad(c, x, y, u, v, colors) {
    const g = c.createLinearGradient(x, y, u, v);
    colors.forEach((color, i) => g.addColorStop(i / (colors.length - 1), color));
    return g;
  }

  const rows = [
    [['esc', 1.5], ...Array.from({ length: 12 }, (_, i) => 'F' + (i + 1)), ['touch', 1.5]],
    ['~`', '!1', '@2', '#3', '$4', '%5', '^6', '&7', '*8', '(9', ')0', '–-', '+=', ['delete', 2]],
    [['tab', 1.5], ...'QWERTYUIOP', '{[', '}]', ['|\\', 1.5]],
    [['caps lock', 1.75], ...'ASDFGHJKL', ':;', '"\'', ['return', 2.25]],
    [['shift', 2.25], ...'ZXCVBNM', '<,', '>.', '?/', ['shift', 2.75]],
    ['fn', 'control', 'option', ['command', 1.25], ['', 5.5], ['command', 1.25], 'option', 'left', 'up', 'right'],
  ];
  // Outlines avoid depending on symbol or emoji fallback fonts in the encoder.
  const fnIcons = [
    'M6 0a6 6 0 1 0-12 0a6 6 0 1 0 12 0M9 0h2M-9 0h-2M0 -9v-2M0 9v2M6 6l2 2M-6 -6l-2 -2M6 -6l2 -2M-6 6l-2 2',
    'M7 0a7 7 0 1 0-14 0a7 7 0 1 0 14 0M10 0h4M-10 0h-4M0 -10v-4M0 10v4M7 7l3 3M-7 -7l-3 -3M7 -7l3 -3M-7 7l-3 3',
    'M-14 -10h10v8h-10ZM0 -10h14v8H0ZM-14 2H0v8h-14ZM4 2h10v8H4Z',
    'M5 -4a9 9 0 1 0-18 0a9 9 0 1 0 18 0M3 3l9 9',
    'M-5 -9a5 5 0 0 1 10 0v8a5 5 0 0 1-10 0ZM-9 0a9 9 0 0 0 18 0M0 9v4M-4 13h8',
    'M-1 -12A12 12 0 1 0 12 1A10.5 10.5 0 0 1-1 -12Z',
    'M-13 0L-1 -9V9ZM0 0L12 -9V9Z',
    'M-11 -9L1 0L-11 9ZM6 -9V9M11 -9V9',
    'M13 0L1 -9V9ZM0 0L-12 -9V9Z',
    'M-9 -4h5l7 -6v20l-7 -6h-5Z',
    'M-10 -4h5l7 -6v20l-7 -6h-5ZM6 -4Q10 0 6 4',
    'M-14 -4h5l7 -6v20l-7 -6h-5ZM2 -4Q6 0 2 4M6 -7Q13 0 6 7M10 -10Q20 0 10 10',
  ].map((d) => new Path2D(d));

  function legends(c, name, rx, row, right, ink) {
    c.fillStyle = c.strokeStyle = ink;
    c.textBaseline = 'middle';
    const label = (s, x, y, size, align = 'center') => {
      c.font = '440 ' + size + 'px "InterV",sans-serif';
      c.textAlign = align;
      c.fillText(s, x, y);
    };
    if (name === 'touch') {
      rect(c, -30, -30, 60, 60, 30, '#56575a');
      rect(c, -30, -31, 60, 60, 30, '#08090a');
      rect(c, -28, -27, 56, 56, 28, '#28292b');
    } else if (name === 'fn') {
      label(name, rx - 8, -21, 15, 'right');
      c.lineWidth = 1.4;
      c.beginPath();
      for (const r of [9.3, 4]) {
        c.moveTo(-21 + r, 20);
        c.ellipse(-21, 20, r, 9.3, 0, 0, 2 * PI);
      }
      c.stroke();
      for (const i of [-1, 1]) line(c, -29, 20 + i * 3, -13, 20 + i * 3, 1.25, ink);
    } else if (['control', 'command', 'option'].includes(name)) {
      const sign = right ? -1 : 1;
      label(name, 0, 20, 17);
      const x = sign * (rx - 18);
      c.lineCap = c.lineJoin = 'round';
      c.lineWidth = 2.35;
      c.beginPath();
      if (name === 'control') {
        c.moveTo(x - 8, -17);
        c.lineTo(x, -25);
        c.lineTo(x + 8, -17);
      } else if (name === 'option') {
        c.moveTo(x - 11, -28);
        c.lineTo(x - 6, -28);
        c.lineTo(x + 4, -13);
        c.lineTo(x + 10, -13);
        c.moveTo(x + 4, -28);
        c.lineTo(x + 10, -28);
      } else {
        c.lineWidth = 1.9;
        c.roundRect(x - 4.8, -25.8, 9.6, 9.6, 0);
        for (const i of [-1, 1])
          for (const j of [-1, 1]) {
            c.roundRect(x + i * 7.9 - 3.1, -21 + j * 7.9 - 3.1, 6.2, 6.2, [
              i + j === -2 ? 4 : 0,
              i - j === 2 ? 4 : 0,
              i + j === 2 ? 4 : 0,
              j - i === 2 ? 4 : 0,
            ]);
          }
      }
      c.stroke();
    } else if (row === 5) {
      if (name) {
        c.rotate((['right', 'down', 'left', 'up'].indexOf(name) * PI) / 2);
        c.fill(new Path2D('M-4 -6L5 0L-4 6Z'));
      }
    } else if (!row && name !== 'esc') {
      label(name, 0, 22, 13);
      c.translate(0, -8);
      c.lineCap = c.lineJoin = 'round';
      c.lineWidth = 2;
      c.stroke(fnIcons[Number(name.slice(1)) - 1]);
    } else if (name.length > 2) {
      label(name, right ? rx - 9 : 9 - rx, 21, 16, right ? 'right' : 'left');
      if (name === 'caps lock') rect(c, 12 - rx, -25, 5, 5, 2.5, '#0c0d0f');
    } else if (name.length === 2) {
      label(name[0], 0, -16, 19);
      label(name[1], 0, 16, 20);
    } else {
      label(name, 0, 1, 27);
      if (name === 'F' || name === 'J') {
        rect(c, -10, 27, 20, 3.4, 1.7, '#0d0e118a');
        rect(c, -10, 26, 20, 2.6, 1.3, '#ffffff30');
      }
    }
  }

  // Fine bead-blasted finish. The texture is attached to the metal, not the lens.
  let finish;
  function grain(c) {
    if (!finish) {
      const tile = document.createElement('canvas');
      tile.width = tile.height = 192;
      const g = tile.getContext('2d');
      const image = g.createImageData(192, 192);
      let seed = 981;
      for (let i = 0; i < image.data.length; i += 4) {
        seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
        image.data.fill(seed & 256 ? 255 : 0, i, i + 3);
        image.data[i + 3] = seed >>> 28;
      }
      g.putImageData(image, 0, 0);
      finish = c.createPattern(tile, 'repeat');
      finish.setTransform(new DOMMatrix().scale(0.45));
    }
    return finish;
  }

  function key(c, name, row, col, units, z, lift, press, detail) {
    const rx = (units * pitch - 12.4) / 2;
    const ry = row === 5 && col >= 12 ? 18.7 : 40.6;
    const x = (col + units / 2) * pitch - half;
    c.save();
    c.translate(x, z);
    // Contact, skirt, bevel, and a shallow dished face above the switch.
    const cap = (y, inset, color) =>
      rect(c, inset - rx, y + inset - ry, 2 * (rx - inset), 2 * (ry - inset), 9.5 - inset, color);
    const raised = lift * (1 - press * 0.85);
    cap(3, -2.8, '#06070997');
    cap(2, -1.4, '#07080a');
    cap(0, 0, grad(c, -rx, 0, rx, 0, ['#212329', '#151619', '#090a0b']));
    c.translate(0, -raised);
    cap(0, 0, grad(c, -14, -ry, 14, ry, ['#696b70', '#3a3d40', '#18191c']));
    cap(0.2, 0.85, grad(c, 0, -ry, 0, ry, ['#3f4145', '#232427', '#151619', '#202226']));
    cap(-0.5, 1.8, grad(c, -13, -ry, 13, ry, ['#333539', '#28292c', '#242528', '#303134']));
    if (detail) {
      c.globalAlpha = detail;
      cap(-0.6, 2.1, grad(c, -rx, -ry, rx, ry, ['#ffffff0d', '#03040605', '#0404071c']));
      c.globalAlpha = 0.28 * detail;
      cap(-0.6, 2.2, grain(c));
      c.globalAlpha = 1;
    }
    if (press) {
      c.globalAlpha = press;
      cap(0, 0, '#b1141a');
      cap(-0.8, 0.75, grad(c, 0, -ry, 0, ry, ['#ff8c89', '#fe2228', '#cf171c']));
      cap(-0.6, 1.6, grad(c, 0, -ry, 0, ry, ['#fd4546', '#ef2029', '#e01a22']));
      c.globalAlpha = 1;
    }
    legends(c, name, rx, row, x > 0, press ? 'white' : '#eeeff1');
    c.restore();
  }

  function keyboard(c, t, elevation, detail) {
    const width = 2 * half + 8;
    rect(c, -width / 2, firstRow - 50, width, 6 * pitch + 9, 16, '#ffffffeb');
    rect(c, -width / 2, firstRow - 52, width, 6 * pitch + 10, 16, '#55585b');
    rect(c, 1 - width / 2, firstRow - 51, width - 2, 6 * pitch + 9, 15, '#090a0c');
    rect(
      c,
      2 - width / 2,
      firstRow - 49,
      width - 4,
      6 * pitch + 6,
      14,
      grad(c, -640, 0, 500, 570, ['#27292b', '#141517', '#18191b']),
    );
    const lift = Math.min(10, 6.4 / Math.tan(elevation));
    const press = (at) => ease(t, at - 0.061, at) * (1 - ease(t, 2.78, 2.89));
    rows.forEach((keys, row) => {
      let col = 0;
      const z = firstRow + pitch * row;
      for (const item of keys) {
        const [name, units] = Array.isArray(item) ? item : [item, 1];
        const down = name === 'control' ? press(2.43) : name === 'F' ? press(2.64) : 0;
        const arrow = row === 5 && col >= 12;
        const cap = (keyName, offset) => key(c, keyName, row, col, units, z + offset, lift, down, detail);
        if (name === 'up') {
          cap('up', -21);
          cap('down', 21);
        } else cap(name, arrow ? 21 : 0);
        col += units;
      }
    });
  }

  function deck(c, t, elevation, detail) {
    rect(
      c,
      -781.5,
      0,
      1563,
      1070,
      49,
      grad(c, -780, 0, 780, 200, ['#b7bbc0', '#f0f1f2', '#c8cbcf', '#e4e7e9', '#9da1a5']),
    );
    rect(c, -779, 2, 1558, 1066, 47, grad(c, -627, 40, 450, 1100, ['#b0b3b8', '#c8cbd0', '#d8dadd', '#c6c8cc']));
    c.globalAlpha = detail;
    if (detail) rect(c, -779, 2, 1558, 1066, 47, grain(c));
    c.globalAlpha = 1;
    rect(c, -683, -10, 1366, 24, 5, '#111216');
    rect(c, -322, 634, 644, 402, 22, '#fbfcfe');
    rect(c, -322, 632, 644, 402, 22, '#72747a');
    rect(c, -320, 634, 640, 399, 20, grad(c, -315, 660, 309, 950, ['#bfc2c7', '#d0d2d6', '#c6c9ce']));
    c.globalAlpha = detail;
    if (detail) rect(c, -320, 634, 640, 399, 20, grain(c));
    c.globalAlpha = 1;
    // Blend to the mean grille albedo before the holes fall below pixel size.
    const holes = ease(elevation, 0.48, 0.74);
    for (const side of [-1, 1]) {
      const x = side * 740.5 - 25;
      c.save();
      c.globalAlpha = 1 - holes;
      rect(c, x, 30, 50, 560, 3, '#a2a5aa');
      if (holes) {
        c.globalAlpha = holes;
        c.fillStyle = '#53555b';
        for (let j = 0; j < 181; j++)
          for (let i = 0; i < 16; i++) c.fillRect(x + 3.1 * i + (j % 2) * 1.55, 30 + j * 3.1, 1.75, 1.75);
      }
      c.restore();
    }
    rect(c, -746, -1, 1492, 60, 4, grad(c, 0, 0, 0, 60, ['#0c0e1099', '#14161a00']));
    keyboard(c, t, elevation, detail);
    // Broad softbox reflection sweeps across the key well as the lens rises.
    const spot = mix(-390, -630, ease(t, 1.39, 3.63));
    rect(
      c,
      -half - 3,
      firstRow - 51,
      2 * half + 6,
      6 * pitch + 9,
      16,
      grad(c, spot - 330, 50, spot + 370, 740, ['#ddebfe1d', '#cfe1fb09', '#1418200c', '#00000022']),
    );
  }

  function caseFront(c) {
    c.beginPath();
    c.moveTo(-781, -14);
    c.lineTo(781, -14);
    c.lineTo(781, 9);
    c.bezierCurveTo(781, 30, 751, 46, 717, 46);
    c.lineTo(-717, 46);
    c.bezierCurveTo(-751, 46, -781, 30, -781, 9);
    c.closePath();
    c.fillStyle = grad(c, -781, 0, 781, 0, ['#5d6166', '#babec3', '#e9ebed', '#b9bdc2', '#7d7e84']);
    c.fill();
    c.save();
    c.clip();
    rect(c, -781, 0, 1562, 46, 0, grad(c, 0, 0, 0, 46, ['#ffffff38', '#0c10163d', '#090b10ac', '#1c1f24']));
    rect(c, -138, -16, 276, 32, 14, grad(c, 0, 0, 0, 15, ['#45484e', '#d0d3d6']));
    c.restore();
    for (const x of [-630, 515]) rect(c, x, 45, 115, 6, 3, '#292a2e');
  }

  function display(c, screen) {
    rect(
      c,
      -781.5,
      -1061,
      1563,
      1061,
      51,
      grad(c, -780, -1022, 780, -2, ['#74767a', '#edeeef', '#a9aaac', '#eceeef', '#747579']),
    );
    rect(c, -779.4, -1059, 1558.8, 1057, 49, '#18191b');
    rect(c, -777.8, -1057.4, 1555.6, 1053, 47, '#030405');
    rect(c, -774.5, -1054, 1549, 1046, 44, grad(c, -774, -1054, 370, -100, ['#191a1c', '#08090a', '#060608']));
    rect(c, -756, -1035, 1512, 982, [26, 26, 0, 0], 'black');
    c.clip();
    c.drawImage(screen, -756, -1035, 1512, 982);
  }

  // Macro lens. Tilt the focal plane through Control and F together.
  let optics;
  function depthOfField(c, t, x, y, slope) {
    const strength = 1 - ease(t, 2.87, 3.16);
    if (!strength) return;
    if (!optics) {
      optics = document.createElement('canvas');
      optics.width = 960;
      optics.height = 540;
    }
    const lens = optics.getContext('2d');
    lens.save();
    lens.clearRect(0, 0, 960, 540);
    lens.filter = 'blur(2px)';
    lens.drawImage(c.canvas, 0, 0, 960, 540);
    lens.filter = 'none';
    lens.globalCompositeOperation = 'destination-in';
    const near = 380 / Math.sqrt(1 + slope * slope);
    const mask = grad(lens, x / 2 + slope * near, y / 2 - near, x / 2 - slope * near, y / 2 + near, [
      '#000',
      '#000d',
      '#0005',
      '#0000',
      '#0000',
      '#0000',
      '#0004',
      '#000b',
      '#000',
    ]);
    lens.fillStyle = mask;
    lens.fillRect(0, 0, 960, 540);
    lens.restore();
    c.save();
    c.setTransform(1, 0, 0, 1, 0, 0);
    c.globalAlpha = strength;
    c.drawImage(optics, 0, 0, c.canvas.width, c.canvas.height);
    c.restore();
  }

  // Project the deck from the hinge towards the lens. Sample at the
  // destination scanlines to avoid seams and keep the key gaps legible.
  let plate;
  function perspectiveDeck(c, t, angle, depth) {
    plate ??= new OffscreenCanvas(3200, 2140).getContext('2d');
    plate.setTransform(2, 0, 0, 2, 1600, 0);
    plate.clearRect(-800, 0, 1600, 1070);
    deck(plate, t, angle, 0);
    const { a, e, f } = c.getTransform();
    const slope = a * sin(angle);
    const end = f + (1070 * slope) / (1 - depth * 1070);
    const z = (y) => Math.max(0, (y - f) / (slope + depth * (y - f)));
    c.save();
    c.resetTransform();
    c.imageSmoothingQuality = 'medium';
    for (let i = Math.max(0, Math.floor(f)); i < Math.min(c.canvas.height, end); i++) {
      const radius = (800 * a) / (1 - depth * z(i + 0.5));
      c.drawImage(plate.canvas, 0, z(i) * 2, 3200, (z(i + 1) - z(i)) * 2, e - radius, i, 2 * radius, 1);
    }
    c.restore();
  }

  function expose(c, screen, t, depart) {
    const drift = ease(t, 1.08, 3.24);
    const pull = ease(t, 2.68, 3.47);
    const push = depart == null ? ease(t, 3.47, 4.07) : 1 - ease(depart, 0, 1.13);
    const angle = ((51 - 7 * drift - 29 * pull) * PI) / 180;
    const yaw = ((-16 + 10 * drift) * (1 - ease(pull, 0, 0.62)) * PI) / 180;
    const tilt = PI / 12;
    const scale = mix(
      Math.exp(mix(Math.log(2.77 + 0.36 * drift), Math.log(0.634 + 0.035 * ease(t, 3.3, 3.8)), pull)),
      1,
      push,
    );
    const ax = cos(yaw),
      ay = sin(angle) * sin(yaw);
    const bx = -sin(yaw),
      by = sin(angle) * cos(yaw);
    const dx = bx * sin(tilt),
      dy = cos(angle) * cos(tilt) + by * sin(tilt);
    const focusX = mix(-428, -394, drift),
      focusZ = mix(474, 450, drift);
    const cx = 960 - (ax * focusX + bx * focusZ) * scale * (1 - pull);
    const cy = 540 + mix(-(ay * focusX + by * focusZ) * scale, mix(218, 544, push), pull);
    c.save();
    c.fillStyle = depart != null ? '#fff' : '#f6f7f9';
    c.fillRect(0, 0, 1920, 1080);
    c.translate(cx, cy);
    c.scale(scale, scale);
    if (c.getTransform().f < c.canvas.height) {
      // 21 degree horizontal field of view at the wide reveal. Rack
      // from the angled macro to the front camera during the pull.
      const depth = ((scale * cos(angle)) / 5180) * ease(pull, 0.66, 1);
      const near = 1 / (1 - 1070 * depth);
      c.save();
      c.translate(1070 * bx, 1070 * by * near);
      c.scale(near, near);
      c.transform(ax, ay, 0, cos(angle), 0, 0);
      const shadow = c.createRadialGradient(0, 0, 0, 0, 0, 1);
      shadow.addColorStop(0, '#06091066');
      shadow.addColorStop(0.72, '#05070a20');
      shadow.addColorStop(1, '#06070900');
      c.save();
      c.translate(0, 47);
      c.scale(975, 77);
      c.fillStyle = shadow;
      c.fillRect(-1, -1, 2, 2);
      c.restore();
      c.save();
      c.shadowColor = '#090a1280';
      c.shadowBlur = 12;
      rect(c, -722, 34, 1444, 13, 6, '#17191b');
      c.restore();
      caseFront(c);
      c.restore();
      c.save();
      if (depth > 0) perspectiveDeck(c, t, angle, depth);
      else {
        c.transform(ax, ay, bx, by, 0, 0);
        deck(c, t, angle, ease(scale, 1.0, 1.55));
      }
      c.restore();
    }
    c.save();
    c.transform(ax, ay, dx, dy, 0, 0);
    display(c, screen);
    c.restore();
    c.restore();
    const x = -4.125 * pitch,
      z = firstRow + 4 * pitch;
    return [
      cx + (ax * x + bx * z) * scale,
      cy + (ay * x + by * z) * scale,
      (3.75 * ay - 2 * by) / (3.75 * ax - 2 * bx),
    ];
  }

  // Short shutter on the fast pull. Render each sample from the same source
  // frame, so time never advances in the UI or depends on previous seeks.
  let shutter;
  window.mac = (c, screen, t, depart) => {
    const open = ease(t, 2.73, 2.94) * (1 - ease(t, 3.17, 3.40));
    if (!open) {
      const focus = expose(c, screen, t, depart);
      if (t < 3.16) depthOfField(c, t, ...focus);
      return;
    }
    if (!shutter) {
      const frame = document.createElement('canvas');
      frame.width = 1920;
      frame.height = 1080;
      shutter = frame.getContext('2d', { alpha: false });
    }
    c.save();
    let focus,
      weight = 0;
    for (let i = -4; i <= 4; i++) {
      const focalPlane = expose(shutter, screen, t + open * i * 0.00132);
      if (i === 0) focus = focalPlane;
      const w = 5 - Math.abs(i);
      weight += w;
      c.globalAlpha = w / weight;
      c.drawImage(shutter.canvas, 0, 0);
    }
    c.restore();
    depthOfField(c, t, ...focus);
  };
})();
