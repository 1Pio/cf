// Run after export. Keep the README files playable, small and consistent
// with the bench fixture even if a future edit changes the encoder.
import { strict as assert } from 'node:assert';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
const read = (name) => readFileSync(new URL(name, import.meta.url));
const media = process.argv.includes('--staged') ? 'out/' : '../../media/';
const mp4 = read(media + 'demo.mp4');
assert(mp4.length < 8_000_000);
assert(mp4.indexOf('moov') > 0 && mp4.indexOf('moov') < mp4.indexOf('mdat'));
const file = fileURLToPath(new URL(media + 'demo.mp4', import.meta.url));
const { streams } = JSON.parse(
  execFileSync('ffprobe', ['-v', 'error', '-show_streams', '-of', 'json', file]),
);
const [picture, sound] = streams;
assert.deepEqual(
  [picture.codec_name, picture.width, picture.height, picture.pix_fmt, picture.r_frame_rate],
  ['h264', 1920, 1080, 'yuv420p', '60/1'],
);
assert.equal(picture.nb_frames, '1680');
assert.equal(sound.codec_name, 'aac');
assert.equal(sound.channels, 2);
assert(Math.abs(Number(sound.duration) - 28) < 1 / 60);
execFileSync('ffmpeg', ['-v', 'error', '-xerror', '-i', file, '-f', 'null', '-']);
// Inspect the actual frames at quarter resolution. Allow small differences
// between Chrome rasterizers and encoder quality settings.
function frame(time) {
  return execFileSync('ffmpeg', [
    '-v',
    'error',
    '-ss',
    String(time),
    '-i',
    file,
    '-frames:v',
    '1',
    '-vf',
    'scale=480:270',
    '-pix_fmt',
    'gray',
    '-f',
    'rawvideo',
    '-',
  ]);
}
// All four blue pins and their white numerals belong to the product details.
for (const [x, y] of [
  [1152, 766],
  [1368, 522],
  [1468, 412],
  [1694, 304],
]) {
  const blue = count(0, x - 36, y - 36, 72, 72, (r, g, b) => b > 165 && r < 105 && g < 150);
  const white = count(0, x - 22, y - 22, 44, 44, (r, g, b) => r > 170 && g > 170 && b > 170);
  assert(blue > 620 && white > 20, 'Missing numbered pin on the opening frame');
}
// Leave the paper bare above and below the input through the correction.
for (const at of [0, 1.3]) {
  for (const y of [260, 696])
    assert(count(at, 200, y, 820, 130, r => r < 210) < 100, 'Unexpected artwork behind the opening field');
}
assert(count(4.9, 200, 380, 500, 340, (r, g, b) => r < 80 && b > 160) > 8000, 'Keep the sleeve in the recording');
assert(
  count(1.2, 144, 502, 868, 76, (r, g, b) => r < 65 && g < 65 && b < 65) > 1100,
  'Missing typed correction',
);
assert(count(2.68, 310, 550, 420, 350, crimson) > 4800, 'Control should be down');
assert(count(2.68, 1270, 160, 420, 360, crimson) > 4800, 'F should be down');
assert(count(4, 948, 922, 90, 114, (r) => r < 130) > 100, 'Show the microphone by four seconds');
const wide = frame(3.5);
function width(y) {
  const row = wide.subarray(480 * y, 480 * (y + 1));
  const edge = (pixel) => pixel < 221;
  return row.findLastIndex(edge) - row.findIndex(edge);
}
assert(width(70) > 225 && width(238) > width(70) * 1.08, 'Mac front edge must be wider than the display');
// The final consonant ends near 8.31 s. Keep both the editor and mic
// in their original positions for a short beat after it.
const lastWord = frame(8.45);
let editorInk = 0,
  micInk = 0;
for (let y = 60; y < 170; y++) for (let x = 25; x < 245; x++) if (lastWord[480 * y + x] < 65) editorInk++;
for (let y = 229; y < 246; y++) for (let x = 240; x < 255; x++) if (lastWord[480 * y + x] < 145) micInk++;
assert(editorInk > 21000 && micInk > 40, 'Keep the editor and microphone through "red"');
for (const t of [9.75, 10.85]) {
  const shot = frame(t);
  let white = 0,
    dark = 0;
  for (let y = 18; y < 54; y++)
    for (let x = 150; x < 190; x++) {
      const pixel = shot[480 * y + x];
      if (pixel > 200) white++;
      if (pixel < 50) dark++;
    }
  assert(white > 40 && dark > 870, 'Hold the white check on black beside the notch');
  let glass = 0,
    lettering = 0;
  for (let y = 120; y < 195; y++)
    for (let x = 175; x < 400; x++) {
      const pixel = shot[480 * y + x];
      if (pixel < 90) glass++;
      if (pixel > 200) lettering++;
    }
  assert(glass > 11000 && lettering > 1200, 'Clipboard should stand out in dark glass with light text');
}
// The key pull must contain newly rendered poses, even between the
// former 30 fps timestamps. A repeated-frame conversion fails here.
const pull = execFileSync('ffmpeg', [
  '-v',
  'error',
  '-ss',
  '2.88',
  '-i',
  file,
  '-frames:v',
  '24',
  '-vf',
  'scale=160:90',
  '-pix_fmt',
  'gray',
  '-f',
  'rawvideo',
  '-',
]);
const pixels = 160 * 90;
assert.equal(pull.length, 24 * pixels);
for (let offset = pixels; offset < pull.length; offset += pixels) {
  let change = 0;
  for (let i = offset; i < offset + pixels; i++) change += Math.abs(pull[i] - pull[i - pixels]);
  assert(change > pixels, 'Repeated frame in the MacBook camera move');
}
// A single paste and Return occupy the same bottom-centre slot. Follow
// that attachment across the wide shot, back to Astra and into the reply.
function count(time, x, y, w, h, test) {
  const data = execFileSync('ffmpeg', [
    '-v',
    'error',
    '-ss',
    String(time),
    '-i',
    file,
    '-frames:v',
    '1',
    '-vf',
    `crop=${w}:${h}:${x}:${y},scale=iw/2:ih/2`,
    '-pix_fmt',
    'rgb24',
    '-f',
    'rawvideo',
    '-',
  ]);
  let n = 0;
  for (let i = 0; i < data.length; i += 3) if (test(data[i], data[i + 1], data[i + 2])) n++;
  return n;
}
function crimson(r, g, b) {
  return r > 170 && g < 105 && b < 105;
}
for (const at of [12.28, 13.6])
  assert(count(at, 800, 850, 320, 136, crimson) > 4000, 'Keep the shortcut centred below the input');
const dark = (r) => r < 85;
for (const at of [16.1, 18.15]) {
  assert(count(at, 100, 520, 410, 220, dark) > 11000, 'Keep the laptop visible during delivery');
  assert(count(at, 1490, 460, 300, 356, dark) > 9000, 'Show the tower across from the laptop');
}
const bar = (t) => count(t, 960, 426, 342, 60, (r) => r > 170);
assert(bar(21.52) > bar(20.58) + 300, 'Show progress in the inline video tool');
function meanChange(from, to, x, y, w, h) {
  const a = frame(from),
    b = frame(to);
  let sum = 0;
  for (let row = y; row < y + h; row++)
    for (let col = x; col < x + w; col++) {
      const i = 480 * row + col;
      sum += Math.abs(a[i] - b[i]);
    }
  return sum / (w * h);
}
assert(meanChange(12.75, 13.2, 0, 0, 480, 270) > 0.25, 'Camera froze between paste and Return');
assert(meanChange(20.8, 21.42, 30, 85, 200, 45) < 2, 'Keep the status label still as the bar fills');
assert(count(23, 1110, 620, 510, 210, crimson) > 7300, 'Show the corrected button in the reply');
assert(count(23, 0, 0, 176, 1080, dark) > 43000, 'Keep the screenshot within the dark chat');
const end = frame(27.9);
assert(
  end.subarray(200 * 480, 230 * 480).filter((v) => v < 128).length > 400,
  'Missing macOS line below the shortcut',
);
const loop = read(media + 'demo.webp');
assert(loop.length < 6_000_000);
assert.equal(loop.toString('ascii', 8, 12), 'WEBP');
let ms = 0,
  repeats;
for (let offset = 12; offset < loop.length;) {
  const type = loop.toString('ascii', offset, offset + 4);
  const length = loop.readUInt32LE(offset + 4);
  if (type === 'ANIM') repeats = loop.readUInt16LE(offset + 12);
  if (type === 'ANMF') ms += loop.readUIntLE(offset + 20, 3);
  offset += 8 + length + (length % 2);
}
assert.equal(repeats, 0);
assert(Math.abs(ms - 28550) <= 1);
const poster = read(media + 'poster.png');
assert.equal(poster.readUInt32BE(16), 1920);
assert.equal(poster.readUInt32BE(20), 1080);
const rgb = execFileSync(
  'ffmpeg',
  ['-v', 'error', '-i', 'pipe:0', '-vf', 'scale=960:-2', '-pix_fmt', 'rgb24', '-f', 'rawvideo', '-'],
  { input: poster, maxBuffer: 2_000_000 },
);
let ink = 0,
  sleeve = 0;
for (let i = 0; i < rgb.length; i += 3) {
  if (rgb[i] > 190 && rgb[i + 1] < 130 && rgb[i + 2] < 130) ink++;
  if (rgb[i] < 80 && rgb[i + 1] < 110 && rgb[i + 2] > 150) sleeve++;
}
assert(ink > 180 && sleeve > 8000, 'Poster must show the red stroke and blue sleeve');
assert(read('assets/mark.svg').equals(read('../../media/mark-light.svg')));
const bench = JSON.parse(read('../../performance/after.json'));
const film = read('assets/film.js').toString();
const size = (bench.clip_kb['30s'] / 1000).toFixed(2) + ' MB';
assert(film.includes(size));
assert(film.includes(Math.round(bench.stop_ms.total.median) + ' ms'));
assert(film.includes('ready: ' + bench.stop_ms.total.median / 1000 + ','));
const flight = read('assets/flight.js').toString();
assert(flight.includes(size) && flight.includes('30 sec video'));
console.log('Verified demo video, audio stream, loop timing, poster and benchmark labels.');
