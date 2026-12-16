// the page of the emulator: one HTML file with inline CSS and JS, no libraries. it polls /state
// every 30 ms (lines of text, see http.rs) and posts input lines to /input.

pub const PAGE: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Lua32 console</title>
<style>
  body { background: #1b1d22; color: #d8d8d8; font: 14px sans-serif; margin: 12px; user-select: none; }
  #wrap { display: flex; gap: 20px; align-items: flex-start; flex-wrap: wrap; }
  canvas { background: #000; image-rendering: pixelated; border: 6px solid #333; border-radius: 6px; }
  .panel { background: #262930; border-radius: 8px; padding: 10px; margin-bottom: 10px; }
  .panel h3 { margin: 0 0 6px 0; font-size: 12px; text-transform: uppercase; color: #8a8f9a; }
  .keys { display: grid; grid-template-columns: repeat(3, 44px); grid-auto-rows: 36px; gap: 4px; }
  .k { background: #3a3f4a; border: 1px solid #555; border-radius: 6px; color: #ddd; text-align: center; line-height: 36px; cursor: pointer; font-size: 12px; }
  .k.on { background: #e8a33a; color: #000; }
  .row { display: flex; gap: 14px; align-items: center; flex-wrap: wrap; }
  #joy { width: 120px; height: 120px; border-radius: 50%; background: #1b1d22; border: 2px solid #555; position: relative; touch-action: none; }
  #knob { width: 44px; height: 44px; border-radius: 50%; background: #5a8fd8; position: absolute; left: 38px; top: 38px; }
  #enc { width: 90px; height: 90px; border-radius: 50%; background: #3a3f4a; border: 6px solid #666; text-align: center; line-height: 78px; cursor: pointer; font-size: 12px; }
  #enc.on { border-color: #e8a33a; }
  #led { width: 16px; height: 16px; border-radius: 50%; background: #433; display: inline-block; vertical-align: middle; }
  #led.on { background: #ff4040; box-shadow: 0 0 8px #f44; }
  table { border-collapse: collapse; font-size: 12px; }
  td, th { padding: 2px 8px; text-align: left; }
  td.lvl { cursor: pointer; font-weight: bold; }
  button { background: #3a3f4a; color: #ddd; border: 1px solid #555; border-radius: 6px; padding: 6px 10px; cursor: pointer; }
  input[type=range] { width: 180px; vertical-align: middle; }
  #con { font: 11px monospace; white-space: pre; background: #111; color: #d0d0d0; padding: 4px 6px; margin-top: 6px; max-width: 470px; overflow: hidden; border-radius: 4px; }
  #con .err { color: #ff6060; }
  .small { color: #8a8f9a; font-size: 11px; }
</style>
</head>
<body>
<div id="wrap">
  <div>
    <canvas id="screen" width="240" height="320"></canvas>
    <div class="small" id="status">connecting...</div>
    <div id="con" style="display:none"></div>
  </div>
  <div>
    <div class="panel"><h3>Keys</h3>
      <div class="row">
        <div class="keys" id="dpad"></div>
        <div class="keys" id="btns"></div>
      </div>
      <div class="small">keyboard: arrows, Z = A, X = B, Enter = Start (KEY0), Shift = Select, Escape = Menu, , and . = encoder</div>
    </div>
    <div class="panel"><h3>Joystick, encoder, LED</h3>
      <div class="row">
        <div id="joy"><div id="knob"></div></div>
        <div id="enc" title="mouse wheel turns, click presses">wheel</div>
        <div>LED PC13 <span id="led"></span><br><span class="small" id="encinfo"></span></div>
      </div>
    </div>
    <div class="panel"><h3>Free pins</h3><table id="pins"></table></div>
    <div class="panel"><h3>ADC pins (raw 0..4095)</h3><div id="adc"></div></div>
    <div class="panel"><h3>Card</h3>
      <button id="card">pull the card</button> <span class="small" id="cardinfo"></span>
    </div>
  </div>
</div>
<script>
"use strict";
const $ = id => document.getElementById(id);
const held = {};
function send(lines) { fetch('/input', { method: 'POST', body: lines.join('\n') }).catch(() => {}); }
function key(n, down) { if (!!held[n] === down) return; held[n] = down; send(['key ' + n + ' ' + (down ? 1 : 0)]); }

// drawn keys
const keyEls = {};
function addKey(parent, name, label, col, row) {
  const d = document.createElement('div');
  d.className = 'k'; d.textContent = label;
  if (col) { d.style.gridColumn = col; d.style.gridRow = row; }
  d.onpointerdown = e => { d.setPointerCapture(e.pointerId); key(name, true); };
  d.onpointerup = () => key(name, false);
  d.onpointercancel = () => key(name, false);
  parent.appendChild(d); keyEls[name] = d;
}
addKey($('dpad'), 'up', 'up', 2, 1); addKey($('dpad'), 'left', 'left', 1, 2);
addKey($('dpad'), 'right', 'right', 3, 2); addKey($('dpad'), 'down', 'down', 2, 3);
addKey($('btns'), 'a', 'A', 3, 1); addKey($('btns'), 'b', 'B', 2, 2);
addKey($('btns'), 'select', 'select', 1, 3); addKey($('btns'), 'start', 'start', 2, 3);
addKey($('btns'), 'menu', 'menu', 3, 3); addKey($('btns'), 'stick', 'stick', 1, 1);

// keyboard
const KEYMAP = { ArrowUp: 'up', ArrowDown: 'down', ArrowLeft: 'left', ArrowRight: 'right',
  KeyZ: 'a', KeyX: 'b', Enter: 'start', ShiftLeft: 'select', ShiftRight: 'select', Escape: 'menu' };
window.onkeydown = e => {
  if (e.target.tagName === 'INPUT') return;
  if (e.code === 'Comma') { send(['enc -1']); e.preventDefault(); return; }
  if (e.code === 'Period') { send(['enc 1']); e.preventDefault(); return; }
  const k = KEYMAP[e.code];
  if (k) { e.preventDefault(); if (!e.repeat) key(k, true); }
};
window.onkeyup = e => { const k = KEYMAP[e.code]; if (k) { e.preventDefault(); key(k, false); } };
window.onblur = () => { for (const k in held) key(k, false); };

// joystick
const joy = $('joy'), knob = $('knob'), R = 38;
let jx = 0, jy = 0, drag = false;
function joyMove(e) {
  const r = joy.getBoundingClientRect();
  let dx = e.clientX - (r.left + r.width / 2), dy = e.clientY - (r.top + r.height / 2);
  const len = Math.hypot(dx, dy);
  if (len > R) { dx *= R / len; dy *= R / len; }
  setStick(dx / R, dy / R);
}
function setStick(x, y) {
  x = Math.round(x * 100) / 100; y = Math.round(y * 100) / 100;
  knob.style.left = (38 + x * R) + 'px'; knob.style.top = (38 + y * R) + 'px';
  if (x !== jx || y !== jy) { jx = x; jy = y; send(['stick ' + x + ' ' + y]); }
}
joy.onpointerdown = e => { drag = true; joy.setPointerCapture(e.pointerId); joyMove(e); };
joy.onpointermove = e => { if (drag) joyMove(e); };
joy.onpointerup = joy.onpointercancel = () => { drag = false; setStick(0, 0); };

// encoder
const enc = $('enc');
enc.onwheel = e => { e.preventDefault(); send(['enc ' + (e.deltaY < 0 ? 1 : -1)]); };
enc.onpointerdown = e => { enc.setPointerCapture(e.pointerId); key('enc', true); };
enc.onpointerup = enc.onpointercancel = () => key('enc', false);

$('card').onclick = () => send(['card ' + (cardIn ? 0 : 1)]);
let cardIn = true;

// the display: the picture of the cartridge when it draws (frames of 4 bit pixels, fetched
// only when the frame counter changes), else the text console: 40 columns, 32 rows, 6x10 pixels
const cv = $('screen'), ctx = cv.getContext('2d');
let pal = [], rot = 0, shownFrame = -1, mode = '';
function setSize(w, h, m) {
  if (mode === m && cv.width === w) return;
  cv.width = w; cv.height = h; cv.style.width = (w * 2) + 'px'; cv.style.height = (h * 2) + 'px'; mode = m; shownFrame = -1;
}
function draw(rows) {
  setSize(240, 320, 'text');
  ctx.fillStyle = '#000'; ctx.fillRect(0, 0, 240, 320);
  ctx.font = '10px monospace'; ctx.textBaseline = 'alphabetic';
  rows.forEach((r, i) => {
    ctx.fillStyle = r.err ? '#ff6060' : '#d0d0d0';
    for (let c = 0; c < r.text.length; c++) ctx.fillText(r.text[c], c * 6, i * 10 + 8);
  });
}
function showText(rows) {
  const box = $('con'); box.textContent = '';
  for (const r of rows) {
    const d = document.createElement('div'); d.textContent = r.text.length ? r.text : ' ';
    if (r.err) d.className = 'err';
    box.appendChild(d);
  }
}
// panel pixel (px, py) to the point of the picture the cartridge sees
function unrotate(px, py) {
  switch (rot) {
    case 90: return [py, 239 - px];
    case 180: return [239 - px, 319 - py];
    case 270: return [319 - py, px];
    default: return [px, py];
  }
}
function paint(buf) {
  const lw = (rot === 90 || rot === 270) ? 320 : 240, lh = (rot === 90 || rot === 270) ? 240 : 320;
  setSize(lw, lh, 'pic');
  const img = ctx.createImageData(lw, lh), d = img.data;
  const rgb = pal.map(h => [parseInt(h.slice(0, 2), 16), parseInt(h.slice(2, 4), 16), parseInt(h.slice(4, 6), 16)]);
  for (let py = 0; py < 320; py++) for (let px = 0; px < 240; px++) {
    const b = buf[py * 120 + (px >> 1)], c = rgb[(px & 1) ? (b & 15) : (b >> 4)] || [0, 0, 0];
    const [x, y] = unrotate(px, py), o = (y * lw + x) * 4;
    d[o] = c[0]; d[o + 1] = c[1]; d[o + 2] = c[2]; d[o + 3] = 255;
  }
  ctx.putImageData(img, 0, 0);
}
let fetching = false;
function fetchFrame(n) {
  if (fetching) return; fetching = true;
  fetch('/frame').then(r => r.arrayBuffer()).then(b => { paint(new Uint8Array(b)); shownFrame = n; })
    .catch(() => {}).finally(() => { fetching = false; });
}

const adcEls = {};
function showAdc(list) {
  const box = $('adc');
  for (const [name, val] of list) {
    if (!adcEls[name]) {
      const row = document.createElement('div');
      const lab = document.createElement('span'); lab.textContent = name + ' ';
      const s = document.createElement('input'); s.type = 'range'; s.min = 0; s.max = 4095;
      const v = document.createElement('span');
      s.oninput = () => send(['adc ' + name + ' ' + s.value]);
      row.append(lab, s, v); box.appendChild(row); adcEls[name] = { s, v };
    }
    const e = adcEls[name];
    if (document.activeElement !== e.s) e.s.value = val;
    e.v.textContent = ' ' + val;
  }
}

function showPins(list) {
  const t = $('pins'); t.textContent = '';
  const head = t.insertRow();
  for (const h of ['pin', 'mode', 'level', 'pwm', 'note']) { const th = document.createElement('th'); th.textContent = h; head.appendChild(th); }
  for (const p of list) {
    const r = t.insertRow();
    p.forEach((x, i) => {
      const c = r.insertCell(); c.textContent = x;
      if (i === 2) {
        c.className = 'lvl';
        if (p[1].startsWith('in')) c.onclick = () => send(['pin ' + p[0] + ' ' + (x === '1' ? 0 : 1)]);
      }
    });
  }
}

function render(text) {
  const rows = [], adc = [], pins = [];
  let status = '', msg = [], tick = '', keys = [], frame = 0, draws = false;
  for (const line of text.split('\n')) {
    const sp = line.indexOf(' ');
    const tag = sp < 0 ? line : line.slice(0, sp), rest = sp < 0 ? '' : line.slice(sp + 1);
    if (tag === 't' || tag === 'e') rows.push({ text: rest, err: tag === 'e' });
    else if (tag === 'status') status = rest;
    else if (tag === 'msg') msg.push(rest);
    else if (tag === 'tick') tick = rest;
    else if (tag === 'frame') frame = +rest;
    else if (tag === 'draws') draws = rest === '1';
    else if (tag === 'rot') rot = +rest;
    else if (tag === 'pal') pal = rest.split(' ');
    else if (tag === 'keys') keys = rest ? rest.split(' ') : [];
    else if (tag === 'led') $('led').className = rest === 'on' ? 'on' : '';
    else if (tag === 'card') { cardIn = rest === 'in'; $('card').textContent = cardIn ? 'pull the card' : 'insert the card'; $('cardinfo').textContent = cardIn ? 'card in' : 'card out'; }
    else if (tag === 'enc') $('encinfo').textContent = 'encoder count/delta: ' + rest.replace(' ', ' / ');
    else if (tag === 'adc') { const [n, v] = rest.split(' '); adc.push([n, v]); }
    else if (tag === 'pin') { const f = rest.split(' '); pins.push([f[0], f[1], f[2], f[3], f.slice(4).join(' ')]); }
  }
  for (const k in keyEls) keyEls[k].className = 'k' + (keys.includes(k) ? ' on' : '');
  enc.className = keys.includes('enc') ? 'on' : '';
  $('status').textContent = status + ' | tick ' + tick;
  if (draws) {
    $('con').style.display = 'block'; showText(rows);
    if (frame !== shownFrame || mode !== 'pic') fetchFrame(frame);
  } else { $('con').style.display = 'none'; draw(rows); }
  showAdc(adc); showPins(pins);
}

let busy = false;
function poll() {
  if (busy) return; busy = true;
  fetch('/state').then(r => r.text()).then(render).catch(() => { $('status').textContent = 'no connection to the tool'; }).finally(() => { busy = false; });
}
setInterval(poll, 30);
</script>
</body>
</html>
"##;
