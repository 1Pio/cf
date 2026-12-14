// Offline film mix. The edit list uses seconds, with no speed or pitch controls.
// Convert each source once to the common sample rate, then copy consecutive
// samples. All cue times below refer to audible contacts, not file starts.
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, writeFileSync } from 'node:fs';

const rate = 48000;
const output = new Float32Array(28 * rate * 2);
const cache = new Map();
const db = (d) => 10 ** (d / 20);
const fade = (x) => {
  const a = Math.max(0, Math.min(1, x));
  return a * a * (3 - 2 * a);
};
const folder = 'out/sound/public';
function source(id) {
  if (cache.has(id)) return cache.get(id);
  let file = 'assets/voice.mp3';
  if (id !== 'voice') {
    const music = id === 'music';
    const relative = music ? 'music/deep-techno-ambience-134.mp3' : 'sfx/mixkit-' + id + '.wav';
    file = folder + '/' + relative;
    if (!existsSync(file)) {
      mkdirSync(folder + (music ? '/music' : '/sfx'), { recursive: true });
      const item = music ? 'music/134/134.mp3' : 'active_storage/sfx/' + id + '/' + id + '.wav';
      const data = execFileSync('curl', ['-fsSL', '--retry', '2', 'https://assets.mixkit.co/' + item], {
        maxBuffer: 12e6,
      });
      writeFileSync(file, data);
    }
  }
  const eq = id === 'music' ? 'anull' : id === 'voice' ? 'highpass=f=75' : 'highpass=f=85,lowpass=f=12500';
  const data = execFileSync(
    'ffmpeg',
    ['-v', 'error', '-i', file, '-af', eq, '-ac', '2', '-ar', String(rate), '-f', 'f32le', '-'],
    { maxBuffer: 60e6 },
  );
  const samples = new Float32Array(data.buffer, data.byteOffset, data.byteLength / 4);
  cache.set(id, samples);
  return samples;
}
function cue(id, at, start, duration, level, pan = 0, attack = 0.003, release = 0.016, envelope = () => 1) {
  const samples = source(id);
  const input = Math.round(start * rate) * 2,
    dest = Math.round(at * rate) * 2;
  const n = Math.min(Math.round(duration * rate) * 2, samples.length - input, output.length - dest);
  if (n <= 0 || dest < 0) throw new Error('Invalid cue ' + id);
  let peak = 1;
  if (typeof id === 'number') {
    peak = 0;
    for (let i = 0; i < n; i++) peak = Math.max(peak, Math.abs(samples[input + i]));
  }
  const left = (db(level) * Math.sqrt(1 - pan)) / peak,
    right = (db(level) * Math.sqrt(1 + pan)) / peak;
  for (let i = 0; i < n; i += 2) {
    const t = i / (2 * rate);
    const a = fade(t / attack) * fade((n - i) / (2 * rate * release)) * envelope(t + at);
    output[dest + i] += samples[input + i] * left * a;
    output[dest + i + 1] += samples[input + i + 1] * right * a;
  }
}
// Alejandro Magaña, Deep Techno Ambience. Place the change in percussion
// at takeoff and cut to the recording's own final downbeat for the vinyl.
const stopAt = 9.2;
function level(t) {
  const dip = (a, b, c, d) => fade((t - a) / (b - a)) * fade((d - t) / (d - c));
  return db(
    -4.4 * (1 - fade((t - 2.28) / 0.45)) -
      6 * dip(1.27, 1.51, 2.32, 2.73) -
      12 * dip(3.7, 4.2, 8.36, 8.86) -
      2.5 * dip(stopAt - 0.06, stopAt + 0.06, stopAt + 0.21, stopAt + 0.62) -
      2 * dip(11.78, 12.14, 12.29, 12.61) -
      2.6 * dip(13.2, 13.47, 13.71, 14.12),
  );
}
// Splice out eight beats at 125 BPM as the conversation comes up.
cue('music', 0, 11.26, 11.69, -10.9, 0, 0.15, 0.16, level);
cue('music', 11.53, 26.63, 9.06, -10.9, 0, 0.16, 0.26, level);
cue('music', 20.33, 103.11, 7.67, -11.3, 0, 0.26, 1.37);
cue('voice', 4.2, 0, 4.4, 3.0, 0, 0.006, 0.08);

// Two typing bursts with a hesitation after the first reference.
cue(2537, 0, 5.29, 0.645, -11, -0.09);
cue(2537, 0.743, 6.56, 0.397, -11, 0.08);
cue(2997, 11.842, 0.198, 0.157, -11, -0.11, 0.001);
cue(2996, 1.452, 0, 0.74, -10, -0.1, 0.004, 0.088);
cue(2389, 1.794, 0.42, 0.628, -15, 0.23, 0.063, 0.068);
cue(2380, 2.19, 0.12, 0.54, -18, 0.42, 0.027, 0.068);

function key(at, loudness, pan, hard = false) {
  cue(hard ? 2542 : 2541, at - 0.031, hard ? 0.081 : 0.09, 0.165, loudness, pan);
}
key(2.43, -8, -0.26);
key(2.64, -7, 0.1, true);
cue(3194, 4.65, 0.24, 0.54, -24, 0.08, 0.054, 0.084);
cue(2369, 6.98, 0.015, 0.585, -24, -0.19, 0.034, 0.05);
key(stopAt - 0.1, -14, -0.17);
key(stopAt, -8, 0.13, true);
cue(1530, stopAt + 0.053, 0.275, 0.261, -16, 0, 0.02, 0.045);
key(12.193, -13, -0.21);
key(12.28, -8, 0.05, true);
cue(2537, 13.555, 8.587, 0.25, -7, 0.16);
cue(1103, 13.65, 0.84, 0.86, -14, -0.16, 0.078, 0.105);
cue(2380, 14.69, 0.143, 0.57, -17, 0.15, 0.046, 0.089);
cue(1530, 18.145, 0.09, 0.501, -15, 0.54, 0.04, 0.065);
cue(2389, 24.03, 0.46, 0.57, -22, -0.15, 0.052, 0.085);
writeFileSync('out/sound/film.f32', output);
