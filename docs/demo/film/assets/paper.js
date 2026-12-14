// A triangulated print. The boundary buckles first, the corners curl under
// and each crease turns away from the light at its own depth. Project the
// original pixels onto each facet, painter-sorted from back to front.
(() => {
  const noise = (n) => Math.sin(n * 132.317 + 11.22) * 0.5 + Math.sin(3.67 * n + 0.22) * 0.5;
  const ease = (t) => ((t = Math.max(0, Math.min(1, t))), t * t * (3 - 2 * t));
  const mesh = [],
    faces = [],
    cols = 24,
    rows = 15;
  for (let j = 0; j <= rows; j++)
    for (let i = 0; i <= cols; i++) {
      const n = mesh.length;
      const u = (i + (i % cols ? 0.32 * noise(n) : 0)) / cols;
      const v = (j + (j % rows ? 0.35 * noise(n + 38) : 0)) / rows;
      mesh.push([1920 * u, 1080 * v]);
      if (i * j) {
        const a = n - cols - 2,
          b = n - cols - 1,
          d = n - 1;
        if (noise(n) > 0.1) faces.push([a, b, d], [b, n, d]);
        else faces.push([a, b, n], [a, n, d]);
      }
    }
  window.crush = (c, s, t) => {
    const fold = ease(t / 0.74),
      toss = ease((t - 0.62) / 0.54),
      theta = -fold * 0.39 - 4 * toss;
    const v = mesh.map(([u, w], i) => {
      const x = (u - 960) / 960,
        y = (w - 540) / 540,
        radius = Math.hypot(x, y);
      const k = ease((t + 0.08 * radius - 0.08) / 0.7);
      const creases = ease(t / 0.27) * (1 - 0.46 * fold);
      const roll = radius * (1 + 0.97 * fold);
      const scale = Math.sin(roll) / Math.max(radius, 0.0001);
      const a =
        (1 - k) * (u - 960) + k * 152 * x * scale + (32 * noise(i * 3) + 38 * Math.sin(14 * y + x)) * creases;
      const b =
        (1 - k) * (w - 540) + k * 155 * y * scale + (36 * noise(i * 7) + 33 * Math.sin(12 * x + y * 7)) * creases;
      const z = k * 153 * Math.cos(roll) + creases * 81 * noise(i * 11);
      return [a, b, z];
    });
    c.save();
    c.translate(
      960 - 45 * fold + 1030 * toss,
      540 - 32 * fold - 175 * Math.sin(toss * Math.PI) + 922 * toss * toss,
    );
    c.rotate(theta);
    c.scale(1 - 0.35 * toss, 1 - 0.35 * toss);
    const order = faces.map((indices) => [indices.reduce((a, i) => a + v[i][2], 0), indices]);
    order.sort((a, b) => a[0] - b[0]);
    for (const [, indices] of order) {
      const [[x, y, z], [p, q, r], [m, n, o]] = indices.map((i) => v[i]);
      const [[a, b], [d, e], [g, h]] = indices.map((i) => mesh[i]);
      const det = (d - a) * (h - b) - (g - a) * (e - b);
      const A = ((p - x) * (h - b) - (m - x) * (e - b)) / det,
        B = ((q - y) * (h - b) - (n - y) * (e - b)) / det;
      const C = ((m - x) * (d - a) - (p - x) * (g - a)) / det,
        D = ((n - y) * (d - a) - (q - y) * (g - a)) / det;
      const nx = (q - y) * (o - z) - (r - z) * (n - y),
        ny = (r - z) * (m - x) - (p - x) * (o - z),
        nz = (p - x) * (n - y) - (q - y) * (m - x);
      const light = (nz - 0.45 * nx - 0.58 * ny) / Math.max(1, Math.hypot(nx, ny, nz));
      c.save();
      c.beginPath();
      const cx = (x + p + m) / 3,
        cy = (y + q + n) / 3;
      for (const i of indices) {
        const [X, Y] = v[i],
          gain = 1 + 1.6 / Math.max(2, Math.hypot(X - cx, Y - cy));
        c.lineTo(cx + (X - cx) * gain, cy + (Y - cy) * gain);
      }
      c.closePath();
      c.clip();
      if (nz > 0) {
        c.save();
        c.transform(A, B, C, D, x - A * a - C * b, y - B * a - D * b);
        c.drawImage(s, 0, 0);
        c.restore();
      } else {
        c.fillStyle = '#fff';
        c.fill();
      }
      const shade = nz > 0 ? light : -light;
      c.fillStyle =
        shade < 1
          ? 'rgba(14,18,30,' + Math.min(0.58, 0.46 * (1 - shade)) + ')'
          : 'rgba(255,255,255,' + (shade - 1) * 1.6 + ')';
      c.fill();
      c.restore();
    }
    c.restore();
  };
})();
