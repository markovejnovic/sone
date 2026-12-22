// dial — "Calculator" concept mockup renderer.
// metrics() is the layout algorithm the spec defines; the GPUI build should port it 1:1.

const ART = '../../research/art/render/';
const LAYOUT = {
  "five": {"bounds": [16.0, 34.1, 144.0, 121.9], "floor": [80.0, 109.2, 52.4, 8.9]},
  "one-sl": {"bounds": [42.6, 26.0, 117.4, 130.0], "floor": [80.0, 119.3, 31.7, 7.8]},
  "play1": {"bounds": [44.5, 26.0, 115.5, 130.0], "floor": [80.0, 120.5, 30.9, 7.6]},
  "playbar": {"bounds": [9.0, 49.4, 151.0, 106.6], "floor": [80.0, 84.6, 65.8, 20.5]},
  "sub": {"bounds": [32.0, 28.0, 128.0, 128.0], "floor": [80.0, 119.7, 41.2, 7.3]},
  "group": {"bounds": [10.0, 36.8, 150.0, 119.2], "floor": [76.9, 102.7, 64.3, 15.6]},
  "generic": {"bounds": [42.9, 28.0, 117.1, 128.0], "floor": [80.0, 118.7, 27.4, 6.8]},
  "five-pair": {"bounds": [8.0, 49.4, 152.0, 106.6], "floor": [80.0, 95.1, 65.7, 9.5]}
};

const I = {
  play: '<path d="M8 5.6v12.8c0 .8.9 1.3 1.6.9l10-6.4c.6-.4.6-1.3 0-1.7l-10-6.4C8.9 4.3 8 4.8 8 5.6z"/>',
  pause: '<rect x="6.5" y="5" width="4" height="14" rx="1.4"/><rect x="13.5" y="5" width="4" height="14" rx="1.4"/>',
  prev: '<rect x="5" y="6" width="2.4" height="12" rx="1.1"/><path d="M19 7.1v9.8c0 .8-.9 1.2-1.5.8l-7.3-4.9c-.6-.4-.6-1.2 0-1.6l7.3-4.9c.6-.4 1.5 0 1.5.8z"/>',
  next: '<rect x="16.6" y="6" width="2.4" height="12" rx="1.1"/><path d="M5 7.1v9.8c0 .8.9 1.2 1.5.8l7.3-4.9c.6-.4.6-1.2 0-1.6L6.5 6.3C5.9 5.9 5 6.3 5 7.1z"/>',
  minus: '<rect x="5" y="10.9" width="14" height="2.2" rx="1.1"/>',
  plus: '<rect x="5" y="10.9" width="14" height="2.2" rx="1.1"/><rect x="10.9" y="5" width="2.2" height="14" rx="1.1"/>',
  mute: '<path d="M3.5 9.6h2.9l4.1-3.5c.5-.4 1.3-.1 1.3.6v10.6c0 .7-.8 1-1.3.6l-4.1-3.5H3.5c-.6 0-1-.4-1-1V10.6c0-.6.4-1 1-1z"/><path d="M15.2 9.2l5.6 5.6M20.8 9.2l-5.6 5.6" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" fill="none"/>',
  speaker: '<path d="M3.5 9.6h2.9l4.1-3.5c.5-.4 1.3-.1 1.3.6v10.6c0 .7-.8 1-1.3.6l-4.1-3.5H3.5c-.6 0-1-.4-1-1V10.6c0-.6.4-1 1-1z"/><path d="M15 8.8c1 .9 1.6 2 1.6 3.2s-.6 2.3-1.6 3.2M17.7 6.6c1.6 1.4 2.6 3.3 2.6 5.4s-1 4-2.6 5.4" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" fill="none"/>',
  shuffle: '<path d="M3.5 7.5h3.2c1.3 0 2.5.7 3.2 1.7l4.2 5.6c.7 1 1.9 1.7 3.2 1.7h2.2M3.5 16.5h3.2c1.3 0 2.5-.7 3.2-1.7l.6-.8M13.9 10l.4-.6c.7-1 1.9-1.7 3.2-1.7h2.2" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" fill="none"/><path d="M18.6 5l2.6 2.6-2.6 2.6M18.6 13.8l2.6 2.6-2.6 2.6" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" fill="none"/>',
  repeat: '<path d="M4.5 11.2V10c0-1.7 1.3-3 3-3h11.2M19.5 12.8V14c0 1.7-1.3 3-3 3H5.3" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" fill="none"/><path d="M16.4 4.5L19 7l-2.6 2.5M7.6 19.5L5 17l2.6-2.5" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" fill="none"/>',
  repeat1: '<path d="M4.5 11.2V10c0-1.7 1.3-3 3-3h11.2M19.5 12.8V14c0 1.7-1.3 3-3 3H5.3" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" fill="none"/><path d="M16.4 4.5L19 7l-2.6 2.5M7.6 19.5L5 17l2.6-2.5" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M11.2 10.6l1.3-.9v4.8" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" fill="none"/>',
  xfade: '<path d="M3.5 17c3.5 0 5.5-10 8.5-10s5 10 8.5 10M3.5 7c3.5 0 5.5 10 8.5 10s5-10 8.5-10" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" fill="none"/>',
  moon: '<path d="M19 14.6A7.5 7.5 0 0 1 9.4 5a7.5 7.5 0 1 0 9.6 9.6z"/>',
  speech: '<path d="M4 6.5C4 5.1 5.1 4 6.5 4h11C18.9 4 20 5.1 20 6.5v7c0 1.4-1.1 2.5-2.5 2.5H11l-4.2 3.4c-.5.4-1.3 0-1.3-.6V16h0C4.7 16 4 14.9 4 13.5v-7z"/>',
  surround: '<circle cx="12" cy="12" r="2.4"/><path d="M7.4 7.4a6.5 6.5 0 0 0 0 9.2M16.6 7.4a6.5 6.5 0 0 1 0 9.2M4.6 4.6a10.4 10.4 0 0 0 0 14.8M19.4 4.6a10.4 10.4 0 0 1 0 14.8" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" fill="none"/>',
  link: '<path d="M10 14l4-4M8.6 11.2l-1.9 1.9a3.2 3.2 0 0 0 4.5 4.5l1.9-1.9M15.4 12.8l1.9-1.9a3.2 3.2 0 0 0-4.5-4.5l-1.9 1.9" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" fill="none"/>',
  retry: '<path d="M18.5 12a6.5 6.5 0 1 1-2-4.7" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" fill="none"/><path d="M17.2 3.8v4.1h-4.1" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" fill="none"/>',
  loud: '<path d="M3.5 8.5c2.6 0 3.6 7 8.5 7s5.9-7 8.5-7" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" fill="none"/><circle cx="3.5" cy="8.5" r="1.6"/><circle cx="20.5" cy="8.5" r="1.6"/>',
  subicon: '<rect x="4" y="4" width="16" height="16" rx="4.5" fill="none" stroke="currentColor" stroke-width="1.8"/><rect x="7.5" y="10.2" width="9" height="3.6" rx="1.8"/>',
  stop: '<rect x="6.5" y="6.5" width="11" height="11" rx="2"/>',
  tv: '<rect x="3" y="5" width="18" height="12" rx="2"/><rect x="8" y="18.6" width="8" height="1.8" rx=".9"/>',
};
const icon = (n, cls = '') => `<svg viewBox="0 0 24 24" class="${cls}">${I[n]}</svg>`;

const clamp = (v, a, b) => Math.max(a, Math.min(b, v));

// ---------- layout algorithm (spec §2) ----------
// pageNeed: height the open page asks for (0 on the main keypad).
function metrics(W, H, pageNeed = 0) {
  const P = 12, G = 8, T = 38, gD = 10, gT = 12, gP = 12;
  const C = (W - 2 * P - 3 * G) / 4;                  // column width
  const Dw = W - 2 * P;                                // display width
  let key = clamp(Math.round(C * 0.84), 48, 60);       // transport / volume row height
  let tray = clamp(Math.round(C * 1.06), 64, 82);      // room-key row height
  const DMIN = 172, DMAX = Math.round(Dw * 0.8), DC = 68, DFULL = 150;
  let fn = 34;
  const chrome = () => (fn = clamp(Math.round(key * 0.6), 32, 40), T + gD + tray + gT + fn + G + key + G + key + P);
  let D = H - chrome();
  if (D < DMIN) {                                      // short window: keys give way first
    let need = DMIN - D;
    const k2 = Math.max(48, key - Math.ceil(need / 2 / 2)); need -= (key - k2) * 2; key = k2;
    tray = Math.max(64, tray - need);
    D = H - chrome();
  }
  if (D > DMAX) {                                      // tall window: keys grow, then the display
    let extra = D - DMAX;
    const t2 = Math.min(96, tray + Math.round(extra * 0.4)); extra -= t2 - tray; tray = t2;
    const k2 = Math.min(68, key + Math.floor(extra / 2)); extra -= (k2 - key) * 2; key = k2;
    D = H - chrome();
  }
  const y = { display: T };
  y.tray = T + D + gD;
  y.fn = y.tray + tray + gT;
  y.transport = y.fn + fn + G;
  y.volume = y.transport + key + G;
  // pages: the display gives up only the height the page needs
  const pageChrome = T + gD + tray + gT + fn + gP + P;
  const Dp = clamp(H - pageChrome - pageNeed, DC, D);
  const yp = { display: T };
  yp.tray = T + Dp + gD;
  yp.fn = yp.tray + tray + gT;
  yp.page = yp.fn + fn + gP;
  yp.pageH = H - P - yp.page;
  return { W, H, P, G, T, C, Dw, key, tray, fn, D, Dp, DC, DFULL, gD, gT, y, yp };
}

const col = (m, i) => m.P + i * (m.C + m.G);           // x of column i
const span = (m, n) => n * m.C + (n - 1) * m.G;         // width of n columns

// ---------- pieces ----------
function titlebar(m, s) {
  const conn = s.connected !== false;
  return `<div class="titlebar" style="height:${m.T}px">
    <div class="tl" style="left:14px;background:var(--tl-red)"></div>
    <div class="tl" style="left:34px;background:var(--tl-yel)"></div>
    <div class="tl" style="left:54px;background:var(--tl-grn)"></div>
    <div class="brand">dial</div>
  </div>`;
}

function artBox(name, S) {                       // visible-drawing box of an art file at square size S
  const b = LAYOUT[name].bounds, k = S / 160;
  return { x0: b[0] * k, y0: b[1] * k, w: (b[2] - b[0]) * k, h: (b[3] - b[1]) * k };
}

function picture(name, S, x, y, opts = {}) {
  // x,y = where the visible drawing's top-left should land
  const bx = artBox(name, S), k = S / 160;
  const left = x - bx.x0, top = y - bx.y0;
  let glow = '';
  if (opts.glow) {
    const f = LAYOUT[name].floor;
    // floor pool (spec §5.2): an 8 pt pill with NO fill whose only paint is a wide blurred shadow
    const rx = f[2] * k * 0.78, ry = 4;
    const gx = f[0] * k - rx, gy = f[1] * k - ry + (name === 'playbar' ? 2 * k : 0);
    const col = opts.muted ? 'var(--glow-mute)' : 'var(--glow)';
    // CSS paints no outer shadow under the box itself, GPUI does; emulate GPUI's shadow as a filled,
    // spread-expanded pill blurred with sigma = blur / 2.
    const sp = 0.06 * S, bl = 0.15 * S;
    glow = `<div class="glow" style="left:${gx - sp}px;top:${gy - sp}px;width:${rx * 2 + 2 * sp}px;height:${ry * 2 + 2 * sp}px;border-radius:${ry + sp}px;background:${col};filter:blur(${bl / 2}px);opacity:${opts.glow}"></div>`;
  }
  let badge = '';
  if (opts.badge) {
    badge = `<div class="badge" style="left:${bx.x0 + bx.w - 6}px;top:${bx.y0 - 10}px">${opts.badge}</div>`;
  }
  const cls = opts.offline ? 'offline' : opts.paused ? 'paused' : '';
  return `<div class="pic ${cls}" style="left:${left}px;top:${top}px;width:${S}px;height:${S}px">${glow}<img src="${ART}${name}.svg">${badge}</div>`;
}

function ruler(v, w, cls = '') {
  let ticks = '';
  for (let i = 0; i <= 10; i++) ticks += `<div class="tick ${i % 5 === 0 ? 'major' : ''}" style="left:${Math.round(i * (w - 1) / 10)}px"></div>`;
  const fw = v == null ? 0 : Math.max(4, w * v / 100);
  return `<div class="ruler ${cls}"><div class="track"></div><div class="fill" style="width:${fw}px"></div><div class="ticks">${ticks}</div></div>`;
}

function flagsHtml(flags) {
  return (flags || []).map(f => {
    if (f.state) return `<span class="flag ${f.acc ? 'acc' : ''}"><span class="dot ${f.off ? 'off' : ''}"></span>${f.t}</span>`;
    return `<span class="flag ${f.acc ? 'acc' : ''} ${f.dim ? 'dim' : ''}">${f.t}</span>`;
  }).join('');
}

function keymap(m, s, D) {
  const rows = [['space', 'Play / pause'], ['↑ ↓', 'Volume ±1  (⇧ ±5)'], ['0–9 ⏎', 'Type a volume'], ['M', 'Mute'],
    [', .', 'Previous / next track'], ['← →', 'Previous / next room'], ['⌘1–9', 'Go to room'], ['G S R Z', 'Group · Sound · Mode · Sleep'],
    ['⌥ space', 'Pause all rooms'], ['esc', 'Back / cancel']];
  const lh = clamp(Math.floor((D - 44) / rows.length), 15, 22);
  const body = rows.map(([k, v]) => `<div style="display:flex;height:${lh}px;align-items:center"><div style="width:84px;font-size:11px;font-weight:700;color:var(--ink);letter-spacing:.02em;font-variant-numeric:tabular-nums">${k}</div><div style="font-size:11.5px;color:var(--ink-2);white-space:nowrap">${v}</div></div>`).join('');
  return `<div class="display" style="margin:0 ${m.P}px;height:${D}px">
    <div class="d-head"><div class="room-name" style="font-size:13px">Keys</div><div class="flags"><span class="flag">RELEASE ⌘ TO CLOSE</span></div></div>
    <div style="position:absolute;left:14px;right:14px;top:${36 + (D - 44 - lh * rows.length) / 2}px">${body}</div></div>`;
}

function display(m, s, D) {
  const d = s.display, Dw = m.W - 2 * m.P;
  if (s.keymap) return keymap(m, s, D);
  const head = `<div class="d-head"><div class="room-name">${d.name}</div><div class="flags">${flagsHtml(d.flags)}</div></div>`;
  // footer block: now playing + ruler
  const footH = 17 + 9 + 14;
  const footTop = D - 12 - footH;
  const bodyTop = 12 + 18 + 6, bodyBot = d.msg ? D - 18 : footTop - 6, Bh = bodyBot - bodyTop;
  // picture
  const lay = LAYOUT[d.art], ratioH = (lay.bounds[3] - lay.bounds[1]) / 160, ratioW = (lay.bounds[2] - lay.bounds[0]) / 160;
  const N = Math.round(clamp(Math.min(Bh * 0.56, Dw * 0.26), 44, 96));
  const numBox = Math.round(N * 1.22);                 // two tabular digits; "100" is drawn at 0.8 N
  let S = Math.min(224, (Dw - 28 - (d.msg ? Dw * 0.5 : numBox) - 14) / ratioW, (Bh - 2) / ratioH);
  S = clamp(S, 64, 224);
  const bx = artBox(d.art, S);
  const px = 14, py = bodyTop + (Bh - bx.h) / 2 + (d.art === 'playbar' || d.art === 'five-pair' ? 2 : 0);
  let pics = '';
  if (d.behind) {             // grouped: other member drawn smaller, behind and to the right
    const S2 = S * 0.52, b2 = artBox(d.behind, S2);
    pics += picture(d.behind, S2, px + bx.w * 0.58, py + bx.h - b2.h - Math.min(14, bx.h * 0.35), { paused: d.paused, offline: d.offline });
  }
  pics += picture(d.art, S, px, py, { glow: d.glow, muted: d.muted, paused: d.paused, offline: d.offline, badge: d.badge });
  // number
  const numTxt = d.entry != null ? `${d.entry}<span class="caret" style="height:${N * 0.72}px"></span>` : (d.vol == null ? '<span style="color:var(--ink-3)">––</span>' : d.vol);
  const vol = `<div class="vol ${d.muted ? 'muted' : ''} ${d.entry != null ? 'entry' : ''}" style="right:14px;top:${bodyTop + (Bh - N * 0.86 - 14) / 2}px">
      <span class="num" style="font-size:${d.vol === 100 && d.entry == null ? Math.round(N * 0.8) : N}px">${numTxt}</span><span class="cap">${d.cap || 'VOLUME'}</span></div>`;
  const np = `<div class="np">${d.np || ''}</div>`;
  const foot = `<div class="d-foot" style="top:${footTop}px">${np}${d.msg ? '' : ruler(d.entry != null ? null : d.vol, Dw - 28, d.muted ? 'muted' : '')}</div>`;
  const msg = d.msg ? `<div style="position:absolute;left:${14 + bx.w + 16}px;right:16px;top:${bodyTop}px;height:${Bh}px;display:flex;flex-direction:column;justify-content:center;gap:6px">${d.msg}</div>` : '';
  return `<div class="display" style="margin:0 ${m.P}px;height:${D}px">${pics}${head}${d.msg ? '' : vol}${msg}${d.hideFoot ? '' : foot}</div>`;
}

function displayCompact(m, s, D) {
  const d = s.display, Dw = m.W - 2 * m.P;
  const lay = LAYOUT[d.art], ratioH = (lay.bounds[3] - lay.bounds[1]) / 160, ratioW = (lay.bounds[2] - lay.bounds[0]) / 160;
  const boxH = clamp(D - 30, 40, 72), boxW = clamp(boxH * 1.4, 58, 84);
  const S = Math.min(boxW / ratioW, boxH / ratioH);
  const bx = artBox(d.art, S);
  const pic = picture(d.art, S, 12 + (boxW - bx.w) / 2, (D - 4 - bx.h) / 2, { glow: d.glow ? d.glow * 0.8 : 0, muted: d.muted, paused: d.paused, offline: d.offline });
  const N = Math.round(clamp(D * 0.36, 34, 44));
  const vol = `<div class="vol ${d.muted ? 'muted' : ''}" style="right:14px;top:${(D - 4 - N * 0.86 - 12) / 2}px"><span class="num" style="font-size:${N}px">${d.vol == null ? '––' : d.vol}</span><span class="cap" style="margin-top:0">${d.cap || 'VOLUME'}</span></div>`;
  const text = `<div style="position:absolute;left:${12 + boxW + 10}px;right:${14 + N * 1.22 + 8}px;top:${(D - 4 - 34) / 2}px">
      <div class="room-name" style="font-size:14px;line-height:17px">${d.nameShort || d.name}</div>
      <div class="np" style="font-size:11.5px;line-height:16px;margin-top:1px">${d.npShort || d.np || ''}</div></div>`;
  const lvl = d.vol == null ? 0 : (Dw - 28) * d.vol / 100;
  const line = `<div style="position:absolute;left:14px;right:14px;bottom:7px;height:2px;border-radius:1px;background:var(--track)"></div>
                <div style="position:absolute;left:14px;bottom:7px;height:2px;width:${lvl}px;border-radius:1px;background:${d.muted ? 'var(--ink-3)' : 'var(--fill)'}"></div>`;
  return `<div class="display compact" style="margin:0 ${m.P}px;height:${D}px">${pic}${text}${vol}${line}</div>`;
}

let HINTS = null;   // map of key id -> hint text, set by the 'hints' screen
function key(x, y, w, h, inner, cls = '', extra = '', id = null) {
  const hint = HINTS && id && HINTS[id] ? `<div class="hint">${HINTS[id]}</div>` : '';
  return `<div class="key ${cls}" style="left:${x}px;top:${y}px;width:${w}px;height:${h}px;${extra}">${inner}${hint}</div>`;
}

function roomKey(m, r, x, y, w, h) {
  if (r.ghost) return key(x, y, w, h, '', 'room ghost');
  const boxW = w - 18, boxH = h - 32;
  const lay = LAYOUT[r.art], ratioH = (lay.bounds[3] - lay.bounds[1]) / 160, ratioW = (lay.bounds[2] - lay.bounds[0]) / 160;
  const S = Math.min(boxW / ratioW, boxH / ratioH, 128);
  const bx = artBox(r.art, S);
  const pl = (w - bx.w) / 2 - bx.x0, pt = 9 + (boxH - bx.h) / 2 + 1 - bx.y0;
  const img = r.ghost ? '' : `<div class="rpic" style="left:${pl}px;top:${pt}px;width:${S}px;height:${S}px;margin:0"><img src="${ART}${r.art}.svg"></div>`;
  const led = r.ghost ? '' : `<div class="led ${r.playing ? 'on' : ''}"></div>`;
  const name = r.ghost ? '' : `<div class="rname">${r.name}</div>`;
  const cls = ['room', r.selected ? 'down' : '', r.offline ? 'off' : '', r.ghost ? 'ghost' : ''].join(' ');
  return key(x, y, w, h, `${led}${img}${name}`, cls, '', r.hintId);
}

function tray(m, s, y) {
  const rooms = s.rooms, n = rooms.length;
  const w = (m.W - 2 * m.P - (n - 1) * m.G) / n;
  let out = '';
  rooms.forEach((r, i) => { r.hintId = 'room' + (i + 1); out += roomKey(m, r, m.P + i * (w + m.G), y, w, m.tray); });
  // printed group bracket under contiguous grouped keys
  if (s.bracket) {
    const [a, b] = s.bracket, x0 = m.P + a * (w + m.G) + 10, x1 = m.P + b * (w + m.G) + w - 10;
    out += `<div class="bracket" style="left:${x0}px;top:${y + m.tray + 3}px;width:${x1 - x0}px"></div>`;
    out += `<div style="position:absolute;left:${(x0 + x1) / 2 - 9}px;top:${y + m.tray - 1}px;width:18px;height:12px;display:flex;justify-content:center;background:var(--shell-bot);color:var(--print)">${icon('link').replace('<svg', '<svg style="width:12px;height:12px"')}</div>`;
  }
  return out;
}

function fnRow(m, s, y) {
  const page = s.page;
  const keys = [
    ['group', 'Group', s.fnSub && s.fnSub.group],
    ['sound', 'Sound', s.fnSub && s.fnSub.sound],
    ['mode', 'Mode', s.fnSub && s.fnSub.mode],
    ['sleep', 'Sleep', s.fnSub && s.fnSub.sleep],
  ];
  return keys.map(([id, label, sub], i) => {
    const on = page === id;
    const lit = on || (s.fnLit && s.fnLit[id]);
    const inner = `<div class="led ${lit ? 'on' : ''}" style="top:6px;left:7px;width:4px;height:4px"></div>
      <div class="legend" style="font-size:10px;letter-spacing:.07em">${label}${sub ? `<small>${sub}</small>` : ''}</div>`;
    return key(col(m, i), y, m.C, m.fn, inner, `fn ${on ? 'down' : ''} ${s.fnOff ? 'disabled' : ''}`, sub ? 'padding-top:1px' : '', id);
  }).join('');
}

function mainKeys(m, s, y1, y2) {
  const t = s.transport || {};
  const playing = s.playing;
  let out = '';
  if (t.retry) {
    out += key(col(m, 0), y1, span(m, 4), m.key, `<div class="row">${icon('retry')}<span class="legend">Search again</span></div>`, 'acc', '', 'play');
  } else {
  out += key(col(m, 0), y1, m.C, m.key, icon('prev'), t.prev === false ? 'disabled' : '', '', 'prev');
  const playInner = t.tv ? `<div class="row" style="gap:6px">${icon('tv').replace('<svg', '<svg style="width:17px;height:17px"')}<span class="legend">TV</span></div>`
                         : icon(t.stop ? 'stop' : playing ? 'pause' : 'play');
  out += key(col(m, 1), y1, span(m, 2), m.key, playInner, t.play === false ? 'disabled' : 'acc', '', 'play');
  out += key(col(m, 3), y1, m.C, m.key, icon('next'), t.next === false ? 'disabled' : '', '', 'next');
  }
  out += key(col(m, 0), y2, m.C, m.key, icon('minus'), s.noVol ? 'disabled' : '', '', 'minus');
  const muteInner = `<div class="led ${s.muted ? 'on' : ''}" style="top:${(m.key - 5) / 2}px;left:14px"></div><div class="row">${icon(s.muted ? 'mute' : 'speaker')}<span class="legend">${s.muted ? 'Muted' : 'Mute'}</span></div>`;
  out += key(col(m, 1), y2, span(m, 2), m.key, muteInner, (s.muted ? 'down ' : '') + (s.noVol ? 'disabled' : ''), '', 'mute');
  out += key(col(m, 3), y2, m.C, m.key, icon('plus'), s.noVol ? 'disabled' : '', '', 'plus');
  return out;
}

// ---------- pages ----------
// Every page is laid out on the same 4-column grid, top-anchored, in rows:
// section label 18 · fader 40 · latch key KH · gaps 14 (22 where a printed bracket sits above).
const SEC = 18, FAD = 40, BR = 22;
let GAP = 14;
const latchH = m => m.tight ? 44 : clamp(m.key - 4, 46, 60);

function section(y, label, em = '') {
  return `<div class="section" style="top:${y}px;padding:0 2px"><span>${label}</span><i></i>${em ? `<em>${em}</em>` : ''}</div>`;
}

function fader(x, y, w, label, value, min, max, opts = {}) {
  const gy = 21, cw = 18;
  const tw = w - cw;
  const t = (value - min) / (max - min);
  const cx = t * tw;
  const zero = opts.zero != null ? opts.zero : min;
  const tz = (zero - min) / (max - min) * tw + cw / 2;
  const tv = cx + cw / 2;
  const fl = Math.min(tz, tv), fr = Math.max(tz, tv);
  let ticks = '';
  const nt = opts.ticks || 11;
  for (let i = 0; i < nt; i++) {
    const tx = cw / 2 + i * tw / (nt - 1);
    const mid = opts.center && i === (nt - 1) / 2;
    ticks += `<div class="tk" style="left:${tx}px;top:${gy + 11}px;${mid ? 'height:5px;opacity:1' : ''}"></div>`;
  }
  const val = opts.valText != null ? opts.valText : (value > 0 && opts.signed ? '+' + value : value);
  const ends = opts.ends ? `<div class="ends" style="top:${gy - 3}px"><b style="left:-11px">${opts.ends[0]}</b><b style="right:-11px">${opts.ends[1]}</b></div>` : '';
  return `<div class="fader ${opts.disabled ? 'disabled' : ''}" style="left:${x}px;top:${y}px;width:${w}px;height:${FAD}px">
    <div class="lab">${label}</div><div class="val">${val}</div>
    <div class="groove" style="top:${gy}px;left:${cw / 2 - 3}px;right:${cw / 2 - 3}px"></div>
    <div class="gfill" style="top:${gy}px;left:${fl}px;width:${Math.max(0, fr - fl)}px"></div>
    ${ticks}${ends}
    <div class="cap" style="left:${cx}px;top:${gy - 8}px"></div>
  </div>`;
}

function latch(x, y, w, h, label, on, opts = {}) {
  const ic = opts.icon ? icon(opts.icon).replace('<svg', '<svg style="width:20px;height:20px"') : '';
  const sub = opts.sub ? `<small>${opts.sub}</small>` : '';
  const small = opts.small || label.length > 7;
  const inner = `<div class="led ${on ? 'on' : ''}"></div>
     <div style="display:flex;flex-direction:column;align-items:center;gap:${ic ? 5 : 0}px;${opts.disabled ? 'opacity:.4' : ''}">${ic}<div class="legend" style="${small ? 'font-size:9.5px;letter-spacing:.04em' : ''}">${label}${sub}</div></div>`;
  return key(x, y, w, h, inner, (on ? 'down ' : '') + (opts.fn ? 'fn ' : '') + (opts.disabled ? 'disabled' : ''));
}

function smallPic(name, x, y, boxW, boxH, opts = {}) {
  const lay = LAYOUT[name], ratioH = (lay.bounds[3] - lay.bounds[1]) / 160, ratioW = (lay.bounds[2] - lay.bounds[0]) / 160;
  const S = Math.min(boxW / ratioW, boxH / ratioH);
  const bx = artBox(name, S);
  return picture(name, S, x + (boxW - bx.w) / 2, y + (boxH - bx.h) / 2, opts);
}

function bracketAbove(m, y, c0, c1, label) {
  const x0 = col(m, c0) - m.P + 6, x1 = col(m, c1) - m.P + m.C - 6;
  return `<div style="position:absolute;left:${x0}px;top:${y - 9}px;width:${x1 - x0}px;height:5px;border:1px solid var(--print);border-bottom:none;border-radius:3px 3px 0 0;opacity:.85"></div>
    <div class="print" style="left:${(x0 + x1) / 2 - 50}px;width:100px;text-align:center;top:${y - 14}px"><span style="background:var(--shell-bot);padding:0 5px">${label}</span></div>`;
}

// SOUND: tone (bass, treble, loudness), balance for pairs, sub for rooms with :SW, home theatre for soundbars
function needSound(m, s) {
  const r = s.sound, KH = latchH(m);
  let h = SEC + FAD + (r.ht ? BR : GAP) + KH;
  if (r.ht) h += GAP + FAD;
  if (r.balance != null) h += GAP + 6 + FAD;
  if (r.sub) h += GAP + FAD;
  return h;
}
function pageSound(m, s, y0) {
  const r = s.sound, W = m.W - 2 * m.P, KH = latchH(m);
  let out = '', y = y0;
  out += section(y, 'Tone'); y += SEC;
  out += fader(0, y, span(m, 2) - 6, 'Bass', r.bass, -10, 10, { zero: 0, signed: true, center: true, ticks: 11 });
  out += fader(col(m, 2) - m.P + 6, y, span(m, 2) - 6, 'Treble', r.treble, -10, 10, { zero: 0, signed: true, center: true, ticks: 11 });
  y += FAD;
  if (r.ht) {
    y += BR;
    out += latch(0, y, m.C, KH, 'Loudness', r.loudness, { icon: 'loud' });
    out += latch(col(m, 1) - m.P, y, m.C, KH, 'Night', r.night, { icon: 'moon' });
    out += latch(col(m, 2) - m.P, y, m.C, KH, 'Speech', r.speech, { icon: 'speech' });
    out += latch(col(m, 3) - m.P, y, m.C, KH, 'Surround', r.surround, { icon: 'surround' });
    out += bracketAbove(m, y, 1, 3, 'Home theatre');
    y += KH + GAP;
    out += smallPic('play1', 0, y + 3, 20, 32) + smallPic('play1', 17, y + 6, 20, 32);
    out += fader(48, y, W - 48, 'Surround level', r.surroundLevel, -15, 15, { zero: 0, signed: true, center: true, ticks: 7, disabled: !r.surround });
    y += FAD;
  } else {
    y += GAP;
    out += latch(0, y, span(m, 2), KH, 'Loudness', r.loudness, { icon: 'loud' });
    if (r.sub) out += latch(col(m, 2) - m.P, y, span(m, 2), KH, 'Sub', r.subOn, { icon: 'subicon' });
    y += KH + GAP;
    if (r.balance != null) {
      out += fader(12, y, W - 24, 'Balance', r.balance, -10, 10, { zero: 0, center: true, ticks: 11, valText: r.balance === 0 ? 'Centre' : (r.balance < 0 ? 'L ' + -r.balance : 'R ' + r.balance), ends: ['L', 'R'] });
      y += FAD + GAP + 6;
    }
    if (r.sub) {
      out += smallPic('sub', 0, y + 4, 34, 32);
      out += fader(48, y, W - 48, 'Sub level', r.subLevel, -15, 15, { zero: 0, signed: true, center: true, ticks: 7, disabled: !r.subOn });
      y += FAD;
    }
  }
  return out;
}

// GROUP: group volume, one row per room (latching key + member volume), house-wide keys
const groupRowH = m => m.tight ? 44 : clamp(m.key - 6, 44, 54);
// tight: the group-volume fader is dropped (the display still carries group volume and takes drags)
const groupFader = (m, g) => !m.tight && g.rows.filter(r => r.member).length > 1;
function needGroup(m, s) {
  const g = s.group, RH = groupRowH(m);
  return SEC + (groupFader(m, g) ? FAD + GAP : 0) + g.rows.length * (RH + 8) - 8 + GAP + 40;
}
function pageGroup(m, s, y0) {
  const g = s.group, W = m.W - 2 * m.P, RH = groupRowH(m);
  let out = '', y = y0;
  out += section(y, 'Play together', g.summary); y += SEC;
  if (groupFader(m, g)) {
    out += fader(0, y, W, 'Group volume', g.vol, 0, 100, { ticks: 11 });
    y += FAD + GAP;
  }
  const kw = span(m, 2);
  g.rows.forEach(r => {
    const pw = 30, ph = RH - 18;
    const inner = `<div class="led ${r.member ? 'on' : ''}" style="top:7px;left:8px"></div>
      <div style="position:absolute;left:14px;top:${(RH - ph) / 2}px;width:${pw}px;height:${ph}px">${smallPic(r.art, 0, 0, pw, ph, { offline: r.offline })}</div>
      <div class="mkey" style="position:absolute;left:${14 + pw + 8}px;right:6px;top:${(RH - 31) / 2}px">
        <div class="mname">${r.name}</div><div class="msub">${r.sub}</div></div>`;
    out += key(0, y, kw, RH, inner, (r.member ? 'down ' : '') + (r.offline ? 'disabled' : ''), 'justify-content:flex-start');
    if (r.member) {
      out += fader(kw + 14, y + (RH - FAD) / 2 + 1, W - kw - 14, '', r.vol, 0, 100, { ticks: 11 });
    } else {
      out += `<div style="position:absolute;left:${kw + 14}px;right:2px;top:${y + (RH - 14) / 2}px;font-size:10px;font-weight:700;letter-spacing:.12em;text-transform:uppercase;color:var(--print)">${r.hint || 'Not in group'}</div>`;
    }
    y += RH + 8;
  });
  y += GAP - 8;
  const fy = y, FH = 40;
  const w3 = (W - 2 * m.G) / 3;
  out += key(0, fy, w3, FH, '<span class="legend" style="font-size:9.5px">Group all</span>', 'fn');
  out += key(w3 + m.G, fy, w3, FH, '<span class="legend" style="font-size:9.5px">Ungroup all</span>', 'fn');
  out += key(2 * (w3 + m.G), fy, w3, FH, `<div class="row" style="gap:5px">${icon('pause').replace('<svg', '<svg style="width:12px;height:12px"')}<span class="legend" style="font-size:9.5px">Pause all</span></div>`, 'fn');
  return out;
}

// MODE: shuffle, repeat, repeat one, crossfade (gated on the source's valid play modes)
const modeKH = m => clamp(m.key + 6, 56, 70);
function needMode(m, s) { return SEC + modeKH(m) + (s.mode.note2 ? 30 : 0); }
function pageMode(m, s, y0) {
  const r = s.mode, KH = modeKH(m);
  let out = '', y = y0;
  out += section(y, 'Play mode', r.note || ''); y += SEC;
  out += latch(0, y, m.C, KH, 'Shuffle', r.shuffle, { icon: 'shuffle', disabled: r.off });
  out += latch(col(m, 1) - m.P, y, m.C, KH, 'Repeat', r.repeat === 'all', { icon: 'repeat', disabled: r.off });
  out += latch(col(m, 2) - m.P, y, m.C, KH, 'Repeat 1', r.repeat === 'one', { icon: 'repeat1', disabled: r.off });
  out += latch(col(m, 3) - m.P, y, m.C, KH, 'Crossfade', r.xfade, { icon: 'xfade', disabled: r.off });
  y += KH;
  if (r.note2) out += `<div class="note" style="left:4px;right:4px;top:${y + 10}px">${r.note2}</div>`;
  return out;
}

// SLEEP: preset keys like a numeric pad
const sleepKH = m => clamp(m.key - 2, 46, 60);
function needSleep(m, s) { return SEC + 2 * sleepKH(m) + m.G; }
function pageSleep(m, s, y0) {
  const r = s.sleep, KH = sleepKH(m);
  let out = '', y = y0;
  out += section(y, 'Sleep timer', r.left ? `${r.left} left` : 'Off'); y += SEC;
  const presets = [['15', 'min'], ['30', 'min'], ['45', 'min'], ['60', 'min'], ['90', 'min'], ['2', 'hours'], ['+15', 'more'], ['Off', '']];
  presets.forEach((p, i) => {
    const c = i % 4, rr = Math.floor(i / 4);
    const isOff = p[0] === 'Off';
    const on = isOff ? !r.left : r.active === p[0];
    const inner = `<div class="led ${on ? 'on' : ''}"></div><div style="text-align:center">
       <div style="font-size:${isOff ? 11 : 20}px;line-height:${isOff ? 13 : 22}px;font-weight:${isOff ? 600 : 400};letter-spacing:${isOff ? '.08em' : '0'};${isOff ? 'text-transform:uppercase' : ''};font-variant-numeric:tabular-nums">${p[0]}</div>
       ${p[1] ? `<div style="font-size:8.5px;line-height:11px;font-weight:700;letter-spacing:.12em;color:var(--ink-2);text-transform:uppercase">${p[1]}</div>` : ''}</div>`;
    const disabled = p[0] === '+15' && !r.left;
    out += key(col(m, c) - m.P, y + rr * (KH + m.G), m.C, KH, inner, (on ? 'down ' : '') + (isOff ? 'fn ' : '') + (disabled ? 'disabled' : ''));
  });
  return out;
}

function pageMessage(m, s, y0) {
  const r = s.message, W = m.W - 2 * m.P;
  let out = '';
  const kh = 46;
  if (r.button) {
    const y = m.yp.pageH - kh;
    out += key(0, y, W, kh, `<div class="row">${icon(r.buttonIcon || 'retry')}<span class="legend">${r.button}</span></div>`, r.buttonAcc ? 'acc' : '');
  }
  if (r.text) out += `<div class="note" style="left:8px;right:8px;top:${y0 + 4}px">${r.text}</div>`;
  return out;
}

// ---------- screen ----------
const PAGES = { sound: [pageSound, needSound], group: [pageGroup, needGroup], mode: [pageMode, needMode],
                sleep: [pageSleep, needSleep], message: [pageMessage, () => 150] };
function screen(s) {
  const isPage = s.page && s.page !== 'main';
  const m0 = metrics(s.w, s.h, 0);
  GAP = 14;
  let need = isPage ? PAGES[s.page][1](m0, s) : 0;
  let m = metrics(s.w, s.h, need);
  if (isPage && m.yp.pageH < need) {          // tight: smaller gaps and keys, optional rows dropped
    m0.tight = true; GAP = 10;
    need = PAGES[s.page][1](m0, s);
    m = metrics(s.w, s.h, need); m.tight = true;
  }
  let body = titlebar(m, s);
  const Dh = isPage ? m.Dp : m.D;
  body += Dh < m.DFULL ? displayCompact(m, s, Dh) : display(m, s, Dh);
  const yT = isPage ? m.yp.tray : m.y.tray, yF = isPage ? m.yp.fn : m.y.fn;
  let abs = '';
  abs += tray(m, s, yT);
  abs += fnRow(m, s, yF);
  if (!isPage) abs += mainKeys(m, s, m.y.transport, m.y.volume);
  else {
    const y0 = m.yp.page;
    const inner = PAGES[s.page][0](m, s, 0);
    abs += `<div style="position:absolute;left:${m.P}px;top:${y0}px;width:${m.W - 2 * m.P}px;height:${m.yp.pageH}px">${inner}</div>`;
  }
  return `<div class="win ${s.theme}" style="width:${s.w}px;height:${s.h}px">${body}<div class="keys" style="position:absolute;left:0;top:0;width:100%;height:100%;pointer-events:none">${abs}</div></div>`;
}

// ---------- household fixtures ----------
const NP_TRACK = '<b>Harbour Lights</b> · The Quiet Hours';
function baseRooms(sel, opts = {}) {
  const rooms = [
    { name: 'Bedroom', art: 'five-pair', playing: false },
    { name: 'Kitchen', art: 'one-sl', playing: false },
    { name: 'Living Room', art: 'playbar', playing: true },
  ];
  rooms.forEach((r, i) => { r.selected = i === sel; Object.assign(r, (opts[i] || {})); });
  return rooms;
}

const SCREENS = {
  main: (t, w = 320, h = 540) => ({
    theme: t, w, h, page: 'main', playing: true, muted: false,
    rooms: baseRooms(2),
    display: { name: 'Living Room', art: 'playbar', vol: 40, glow: 0.35 + 0.65 * 0.4,
      flags: [{ t: 'PLAYING', state: true, acc: true }],
      np: NP_TRACK, npShort: 'Harbour Lights' },
  }),
  mainTV: (t, w = 320, h = 540) => ({
    theme: t, w, h, page: 'main', playing: true, muted: false,
    transport: { prev: false, play: false, next: false },
    rooms: baseRooms(2),
    fnLit: { sound: false },
    display: { name: 'Living Room', art: 'playbar', vol: 40, glow: 0.35 + 0.65 * 0.4,
      flags: [{ t: 'NIGHT' }, { t: 'TV', state: true, acc: true }],
      np: '<span class="src">TV</span><b>TV audio</b> · optical' },
  }),
  paused: (t, w = 320, h = 540) => ({
    theme: t, w, h, page: 'main', playing: false,
    rooms: baseRooms(0),
    display: { name: 'Bedroom', art: 'five-pair', vol: 41, paused: true,
      flags: [{ t: 'PAUSED', state: true, off: true }],
      np: '<b>Line-In</b>' },
  }),
  muted: (t, w = 320, h = 540) => ({
    theme: t, w, h, page: 'main', playing: true, muted: true,
    rooms: baseRooms(2),
    display: { name: 'Living Room', art: 'playbar', vol: 40, glow: 0.7, muted: true, cap: 'MUTED',
      flags: [{ t: 'MUTE', acc: true }, { t: 'PLAYING', state: true, acc: true }],
      np: NP_TRACK },
  }),
  entry: (t, w = 320, h = 540) => ({
    theme: t, w, h, page: 'main', playing: true,
    rooms: baseRooms(2),
    display: { name: 'Living Room', art: 'playbar', vol: 40, entry: '3', glow: 0.35 + 0.65 * 0.4, cap: 'RETURN TO SET',
      flags: [{ t: 'PLAYING', state: true, acc: true }],
      np: NP_TRACK },
  }),
  grouped: (t, w = 320, h = 540) => ({
    theme: t, w, h, page: 'main', playing: true,
    rooms: baseRooms(2, { 1: { playing: true } }),
    bracket: [1, 2],
    display: { name: 'Living Room <span class="plus">+ Kitchen</span>', art: 'playbar', behind: 'one-sl', vol: 32, glow: 0.35 + 0.65 * 0.32, cap: 'GROUP VOLUME',
      flags: [{ t: 'PLAYING', state: true, acc: true }],
      np: NP_TRACK, npShort: 'Harbour Lights' },
  }),
  group: (t, w = 320, h = 540) => ({
    theme: t, w, h, page: 'group', playing: true,
    rooms: baseRooms(2, { 1: { playing: true } }),
    bracket: [1, 2],
    display: { name: 'Living Room <span class="plus">+ Kitchen</span>', nameShort: 'Living Room <span class="plus">+ 1</span>', art: 'playbar', vol: 32, glow: 0.6, cap: 'GROUP',
      np: NP_TRACK, npShort: 'Harbour Lights · The Quiet Hours' },
    group: { summary: '2 of 3 rooms', vol: 32, rows: [
      { name: 'Living Room', art: 'playbar', member: true, vol: 40, sub: 'Leads · Playing' },
      { name: 'Kitchen', art: 'one-sl', member: true, vol: 25, sub: 'Joined' },
      { name: 'Bedroom', art: 'five-pair', member: false, sub: 'Paused · Line-In', hint: 'Press to add' },
    ] },
  }),
  sound: (t, w = 320, h = 540) => ({
    theme: t, w, h, page: 'sound', playing: true,
    rooms: baseRooms(2),
    display: { name: 'Living Room', art: 'playbar', vol: 40, glow: 0.6, np: NP_TRACK, npShort: 'Harbour Lights · The Quiet Hours',
      flags: [{ t: 'NIGHT' }, { t: 'PLAYING', state: true, acc: true }] },
    sound: { ht: true, bass: 2, treble: 0, loudness: true, night: true, speech: false, surround: true, surroundLevel: 3 },
  }),
  soundBedroom: (t, w = 320, h = 540) => ({
    theme: t, w, h, page: 'sound', playing: false,
    rooms: baseRooms(0),
    display: { name: 'Bedroom', art: 'five-pair', vol: 41, paused: true, np: 'Line-In', npShort: 'Paused · Line-In' },
    sound: { ht: false, bass: 0, treble: -2, loudness: false, balance: 0, sub: true, subOn: true, subLevel: -3 },
  }),
  mode: (t, w = 320, h = 540) => ({
    theme: t, w, h, page: 'mode', playing: true,
    rooms: baseRooms(2),
    display: { name: 'Living Room', art: 'playbar', vol: 40, glow: 0.6, np: NP_TRACK, npShort: 'Harbour Lights · The Quiet Hours',
      flags: [{ t: 'SHUFFLE' }, { t: 'REPEAT' }, { t: 'PLAYING', state: true, acc: true }] },
    mode: { shuffle: true, repeat: 'all', xfade: false },
  }),
  sleep: (t, w = 320, h = 540) => ({
    theme: t, w, h, page: 'sleep', playing: true,
    rooms: baseRooms(2),
    fnSub: { sleep: '0:24' },
    display: { name: 'Living Room', art: 'playbar', vol: 40, glow: 0.6, np: NP_TRACK, npShort: 'Harbour Lights · The Quiet Hours',
      flags: [{ t: 'SLEEP 0:24' }, { t: 'PLAYING', state: true, acc: true }] },
    sleep: { left: '24 min', active: null },
  }),
  tv: (t, w = 320, h = 540) => ({
    theme: t, w, h, page: 'main', playing: true,
    transport: { prev: false, play: false, next: false, tv: true },
    rooms: baseRooms(2),
    display: { name: 'Living Room', art: 'playbar', vol: 40, glow: 0.35 + 0.65 * 0.4,
      flags: [{ t: 'NIGHT' }, { t: 'PLAYING', state: true, acc: true }],
      np: '<b>TV</b> · optical' },
  }),
  soundKitchen: (t, w = 320, h = 540) => ({
    theme: t, w, h, page: 'sound', playing: false,
    rooms: baseRooms(1),
    display: { name: 'Kitchen', art: 'one-sl', vol: 25, paused: true, np: '<span class="src">SPOTIFY</span><b>Paused</b>', npShort: 'Paused · Spotify',
      flags: [{ t: 'PAUSED', state: true, off: true }] },
    sound: { ht: false, bass: 0, treble: 0, loudness: true },
  }),
  modeTV: (t, w = 320, h = 540) => ({
    theme: t, w, h, page: 'mode', playing: true,
    rooms: baseRooms(2),
    display: { name: 'Living Room', art: 'playbar', vol: 40, glow: 0.6, np: '<b>TV</b> · optical', npShort: 'TV · optical',
      flags: [{ t: 'PLAYING', state: true, acc: true }] },
    mode: { shuffle: false, repeat: 'off', xfade: false, off: true, note: 'Not for TV', note2: 'Shuffle, repeat and crossfade apply to music from a queue. This room is playing TV.' },
  }),
  keys: (t, w = 320, h = 540) => Object.assign(SCREENS.main(t, w, h), { keymap: true }),
  discovering: (t, w = 320, h = 540) => ({
    theme: t, w, h, page: 'main', playing: false, noVol: true, fnOff: true,
    transport: { prev: false, play: false, next: false },
    rooms: [{ ghost: true }, { ghost: true }, { ghost: true }],
    display: { name: 'Looking for speakers', art: 'generic', offline: true,
      flags: [{ t: 'SEARCHING', state: true, acc: true }],
      msg: '<div style="font-size:12.5px;line-height:17px;color:var(--ink-2)">Listening for Sonos players on this network.</div><div style="font-size:11px;line-height:15px;color:var(--ink-3)">Usually under a second.</div>',
      np: '' },
  }),
  none: (t, w = 320, h = 540) => ({
    theme: t, w, h, page: 'main', playing: false, noVol: true, fnOff: true,
    transport: { retry: true },
    rooms: [{ ghost: true }, { ghost: true }, { ghost: true }],
    display: { name: 'No speakers found', art: 'generic', offline: true,
      flags: [{ t: 'IDLE', state: true, off: true }],
      msg: '<div style="font-size:12.5px;line-height:17px;color:var(--ink-2)">Nothing answered in 10 seconds.</div><div style="font-size:11px;line-height:15px;color:var(--ink-3)">Check that this Mac and the speakers are on the same network.</div>',
      np: '' },
  }),
  offline: (t, w = 320, h = 540) => ({
    theme: t, w, h, page: 'main', playing: false, noVol: true,
    transport: { prev: false, play: false, next: false },
    rooms: baseRooms(1, { 1: { offline: true } }),
    display: { name: 'Kitchen', art: 'one-sl', vol: null, offline: true, cap: 'OFFLINE',
      flags: [{ t: 'RECONNECTING', state: true, off: true }],
      np: '<span style="color:var(--ink-3)">Not answering since 18:02 · retrying</span>' },
  }),
};

function boot() {
  const q = new URLSearchParams(location.search);
  if (q.get('hints')) HINTS = { prev: ',', play: 'space', next: '.', minus: '↓', plus: '↑', mute: 'M',
    group: 'G', sound: 'S', mode: 'R', sleep: 'Z', room1: '⌘1', room2: '⌘2', room3: '⌘3' };
  const kind = q.get('s') || 'main';
  if (kind === 'sheet') return sheet(q);
  const t = q.get('t') || 'light';
  const w = +(q.get('w') || 320), h = +(q.get('h') || 540);
  const s = SCREENS[q.get('v') || 'main'](t, w, h);
  document.body.innerHTML = screen(s);
  document.body.style.background = t === 'dark' ? '#000' : '#fff';
}

function sheet(q) {
  const t = q.get('t') || 'light';
  const items = (q.get('items') || '').split(',');
  const labels = (q.get('labels') || '').split('|');
  const w = +(q.get('w') || 320), h = +(q.get('h') || 540);
  let html = `<div class="sheet ${t}-bg">`;
  items.forEach((v, i) => {
    let [name, ww, hh] = v.split(':');
    const s = SCREENS[name](t, +(ww || w), +(hh || h));
    html += `<div class="cell"><div class="cap-l">${labels[i] || name}</div>${screen(s)}</div>`;
  });
  html += '</div>';
  document.body.innerHTML = html;
  document.body.style.background = t === 'dark' ? '#0B0B0B' : '#D9D7D2';
}

boot();
