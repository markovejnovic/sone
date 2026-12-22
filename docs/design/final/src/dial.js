// dial: final mockup renderer. metrics() and the page `need` functions are the layout
// algorithm design.md section 2 specifies; the GPUI build ports them 1:1 (crates/kit/src/layout.rs).
// LAYOUT and ../art/*.svg are written by tools/art/gen.py: the app's own drawings and records.

const ART = '../art/';
const LAYOUT = {
  "five": {"bounds": [16.0, 34.1, 144.0, 121.9], "floor": [80.0, 109.2, 52.4, 8.9]},
  "five-pair": {"bounds": [8.0, 49.4, 152.0, 106.6], "floor": [80.0, 95.1, 65.7, 9.5]},
  "one-sl": {"bounds": [42.6, 26.0, 117.4, 130.0], "floor": [80.0, 119.3, 31.7, 7.8]},
  "play1": {"bounds": [44.5, 26.0, 115.5, 130.0], "floor": [80.0, 120.5, 30.9, 7.6]},
  "playbar": {"bounds": [9.0, 49.4, 151.0, 106.6], "floor": [80.0, 84.6, 65.8, 20.5]},
  "sub": {"bounds": [33.1, 28.0, 126.9, 128.0], "floor": [80.0, 117.5, 40.5, 9.1]},
  "generic": {"bounds": [48.8, 28.0, 111.2, 128.0], "floor": [80.0, 118.6, 29.7, 7.3]},
  "one-sl-pair": {"bounds": [9.8, 28.0, 150.2, 128.0], "floor": [80.0, 114.0, 65.2, 11.5]},
  "play1-pair": {"bounds": [12.7, 28.0, 147.3, 128.0], "floor": [80.0, 115.1, 63.3, 11.2]},
  "generic-pair": {"bounds": [17.8, 28.0, 142.2, 128.0], "floor": [80.0, 115.2, 60.9, 11.0]}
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
  close: '<path d="M6 6l12 12M18 6L6 18" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" fill="none"/>',
  add: '<path d="M12 5v14M5 12h14" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" fill="none"/>',
};
const icon = (n, px) => `<svg viewBox="0 0 24 24"${px ? ` style="width:${px}px;height:${px}px"` : ''}>${I[n]}</svg>`;
const clamp = (v, a, b) => Math.max(a, Math.min(b, v));

// ---------- layout algorithm (design.md section 2) ----------
const P = 12, G = 8, T = 38, gD = 10, gT = 12, gP = 12;
const DMIN = 172, DC = 68, DFULL = 150;

function metrics(W, H) {
  const C = (W - 2 * P - 3 * G) / 4;                  // column width
  const Dw = W - 2 * P;                                // display width
  let key = clamp(Math.round(C * 0.84), 48, 60);       // transport / volume row height
  let tray = clamp(Math.round(C * 1.06), 64, 82);      // room-key row height
  const DMAX = Math.round(Dw * 0.8);
  let fn = 34;
  const chrome = () => (fn = clamp(Math.round(key * 0.6), 32, 40), T + gD + tray + gT + fn + G + key + G + key + P);
  let D = H - chrome();
  if (D < DMIN) {                                      // short window: keys give way first
    let need = DMIN - D;
    const k2 = Math.max(48, key - Math.ceil(need / 4)); need -= (key - k2) * 2; key = k2;
    tray = Math.max(64, tray - Math.max(0, need));
    D = H - chrome();
  }
  if (D > DMAX) {                                      // tall window: keys grow, then the display
    let extra = D - DMAX;
    const t2 = Math.min(96, tray + Math.round(extra * 0.4)); extra -= t2 - tray; tray = t2;
    const k2 = Math.min(68, key + Math.floor(extra / 2)); extra -= (k2 - key) * 2; key = k2;
    D = H - chrome();
  }
  const pageChrome = T + gD + tray + gT + fn + gP + P;
  return { W, H, C, Dw, key, tray, fn, D, pageChrome };
}

// Display height and page area for a page that asks for `need` points.
function pageBox(m, need) {
  const Dp = clamp(m.H - m.pageChrome - need, DC, m.D);
  const yTray = T + Dp + gD, yFn = yTray + m.tray + gT, yPage = yFn + m.fn + gP;
  return { Dp, yTray, yFn, yPage, pageH: m.H - P - yPage };
}

const col = (m, i) => P + i * (m.C + G);               // x of column i (window coordinates)
const pcol = (m, i) => i * (m.C + G);                   // x of column i inside the page area
const span = (m, n) => n * m.C + (n - 1) * G;           // width of n columns

// ---------- pieces ----------
function titlebar(s) {
  const flag = s.polling ? `<div class="titleflag"><span class="dot"></span>POLLING</div>` : '';
  return `<div class="titlebar" style="height:${T}px">
    <div class="tl" style="left:14px;background:var(--tl-red)"></div>
    <div class="tl" style="left:34px;background:var(--tl-yel)"></div>
    <div class="tl" style="left:54px;background:var(--tl-grn)"></div>${flag}</div>`;
}

function artBox(name, S) {                              // visible-drawing box of an art file at square size S
  const b = LAYOUT[name].bounds, k = S / 160;
  return { x0: b[0] * k, y0: b[1] * k, w: (b[2] - b[0]) * k, h: (b[3] - b[1]) * k };
}
const ratio = name => { const b = LAYOUT[name].bounds; return { w: (b[2] - b[0]) / 160, h: (b[3] - b[1]) / 160 }; };

function picture(name, S, x, y, o = {}) {               // x, y: where the visible drawing's top-left lands
  const bx = artBox(name, S), k = S / 160;
  let glow = '';
  if (o.glow) {
    const f = LAYOUT[name].floor;
    const rx = f[2] * k * 0.78, ry = 4;
    const gx = f[0] * k - rx, gy = f[1] * k - ry + (name === 'playbar' ? 2 * k : 0);
    // GPUI paints a shadow-only pill (design.md 5.2); CSS paints no outer shadow under its own box,
    // so the mockup emulates it with a filled, spread-expanded pill blurred at sigma = blur / 2.
    const sp = 0.06 * S, bl = 0.15 * S;
    glow = `<div class="glow" style="left:${gx - sp}px;top:${gy - sp}px;width:${rx * 2 + 2 * sp}px;height:${ry * 2 + 2 * sp}px;border-radius:${ry + sp}px;background:${o.muted ? 'var(--glow-mute)' : 'var(--glow)'};filter:blur(${bl / 2}px);opacity:${o.glow}"></div>`;
  }
  const cls = o.offline ? 'offline' : o.paused ? 'paused' : '';
  return `<div class="pic ${cls}" style="left:${x - bx.x0}px;top:${y - bx.y0}px;width:${S}px;height:${S}px">${glow}<img src="${ART}${name}.svg"></div>`;
}

function fitted(name, x, y, boxW, boxH, o = {}) {       // picture fitted and centred in a box
  const r = ratio(name);
  const S = Math.min(boxW / r.w, boxH / r.h, o.cap || 1e9);
  const bx = artBox(name, S);
  return picture(name, S, x + (boxW - bx.w) / 2, y + (boxH - bx.h) / 2, o);
}

function ruler(v, w, cls = '') {
  let ticks = '';
  for (let i = 0; i <= 10; i++) ticks += `<div class="tick ${i % 5 === 0 ? 'major' : ''}" style="left:${Math.round(i * (w - 1) / 10)}px"></div>`;
  const fw = v == null ? 0 : Math.max(4, w * v / 100);
  return `<div class="ruler ${cls}"><div class="track"></div><div class="fill" style="width:${fw}px"></div><div class="ticks">${ticks}</div></div>`;
}

// At most three flags plus the transport flag (design.md 5.1); the caller passes them in priority order.
const flagW = t => t.length * 7.1 + 7;                  // 9 pt bold caps, 0.09 em tracking, 7 pt apart
function flagsHtml(d, Dw) {
  const nameW = Math.min(96, d.name.replace(/<[^>]+>/g, '').length * 8.4);
  let budget = Dw - 28 - 8 - nameW - (d.state ? flagW(d.state.t) + (d.state.lit != null ? 10 : 0) : 0);
  const kept = [];
  for (const t of (d.flags || []).slice(0, 3)) { if (flagW(t) > budget) break; budget -= flagW(t); kept.push(t); }
  const extra = kept.reverse().map(t => `<span class="flag">${t}</span>`).join('');
  const st = d.state ? `<span class="flag ${d.state.lit ? 'acc' : ''}">${d.state.lit != null ? `<span class="dot ${d.state.lit ? '' : 'off'}" style="${d.state.lit ? '' : 'background:var(--led-off);box-shadow:inset 0 0 0 1px var(--ink-3)'}"></span>` : ''}${d.state.t}</span>` : '';
  return extra + st;
}

function keymap(s, D) {
  const rows = [['space', 'Play / pause'], ['↑ ↓', 'Volume ±1   (⇧ ±5)'], ['0–9 ↩', 'Type a volume'], ['M', 'Mute'],
    [', .', 'Previous / next track'], ['← →  ⌘1–9', 'Change room'], ['G S R Z', 'Group · Sound · Mode · Sleep'],
    ['⌥ space', 'Pause all rooms'], ['esc', 'Back / cancel']];
  if (s.polling) rows.push(['POLLING', 'macOS blocked live updates; checking every 2 s']);
  const lh = clamp(Math.floor((D - 46) / rows.length), 14, 21);
  const body = rows.map(([k, v]) => `<div style="display:flex;height:${lh}px;align-items:center"><div style="width:86px;font-size:10.5px;font-weight:700;color:var(--ink);letter-spacing:.02em;white-space:nowrap">${k}</div><div style="font-size:11px;color:var(--ink-2);white-space:nowrap;overflow:hidden;text-overflow:ellipsis">${v}</div></div>`).join('');
  return `<div class="display" style="margin:0 ${P}px;height:${D}px">
    <div class="d-head"><div class="room-name" style="font-size:14px">Keys</div><div class="flags"><span class="flag">? OR ESC TO CLOSE</span></div></div>
    <div style="position:absolute;left:14px;right:14px;top:${38 + (D - 46 - lh * rows.length) / 2}px">${body}</div></div>`;
}

function display(s, D, Dw) {
  const d = s.display;
  if (s.keymap) return keymap(s, D);
  if (d.blank) return `<div class="display" style="margin:0 ${P}px;height:${D}px"></div>`;
  const head = `<div class="d-head"><div class="room-name">${d.name}</div><div class="flags">${flagsHtml(d, Dw)}</div></div>`;
  const footH = 17 + 9 + 14, footTop = D - 12 - footH;
  const bodyTop = 36, bodyBot = d.msg ? D - 18 : footTop - 6, Bh = bodyBot - bodyTop;
  const r = ratio(d.art);
  const N = Math.round(clamp(Math.min(Bh * 0.56, Dw * 0.26), 44, 96));
  const numBox = Math.round(N * 1.22);
  const S = clamp(Math.min(224, (Dw - 28 - (d.msg ? Dw * 0.5 : numBox) - 14) / r.w, (Bh - 2) / r.h), 64, 224);
  const bx = artBox(d.art, S);
  const px = 14, py = bodyTop + (Bh - bx.h) / 2 + (d.art === 'playbar' || d.art === 'five-pair' ? 2 : 0);
  let pics = '';
  if (d.behind) {                                       // grouped: first other member, smaller and behind
    const S2 = S * 0.52, b2 = artBox(d.behind, S2);
    pics += picture(d.behind, S2, px + bx.w * 0.58, py + bx.h - b2.h - Math.min(14, bx.h * 0.35), { paused: d.paused, offline: d.offline });
  }
  pics += picture(d.art, S, px, py, { glow: d.glow, muted: d.muted, paused: d.paused, offline: d.offline });
  const numTxt = d.entry != null ? `${d.entry}<span class="caret" style="height:${N * 0.72}px"></span>` : (d.vol == null ? '<span style="color:var(--ink-3)">––</span>' : d.vol);
  const vol = `<div class="vol ${d.muted ? 'muted' : ''} ${d.entry != null ? 'entry' : ''}" style="right:14px;top:${bodyTop + (Bh - N * 0.86 - 14) / 2}px">
      <span class="num" style="font-size:${d.vol === 100 && d.entry == null ? Math.round(N * 0.8) : N}px">${numTxt}</span><span class="cap">${d.cap || 'VOLUME'}</span></div>`;
  const foot = `<div class="d-foot" style="top:${footTop}px"><div class="np">${d.np || ''}</div>${d.msg ? '' : ruler(d.entry != null ? null : d.vol, Dw - 28, d.muted ? 'muted' : '')}</div>`;
  const msg = d.msg ? `<div style="position:absolute;left:${14 + bx.w + 16}px;right:16px;top:${bodyTop}px;height:${Bh}px;display:flex;flex-direction:column;justify-content:center;gap:6px">${d.msg}</div>` : '';
  return `<div class="display" style="margin:0 ${P}px;height:${D}px">${pics}${head}${d.msg ? '' : vol}${msg}${d.hideFoot ? '' : foot}</div>`;
}

function displayCompact(s, D, Dw) {
  const d = s.display;
  const boxH = clamp(D - 30, 40, 72), boxW = clamp(boxH * 1.4, 58, 84);
  const r = ratio(d.art);
  const S = Math.min(boxW / r.w, boxH / r.h);
  const bx = artBox(d.art, S);
  const lx = 12 + (boxW - bx.w) / 2, ly = (D - 4 - bx.h) / 2;
  let pics = '';
  if (d.behind) {
    const S2 = S * 0.52, b2 = artBox(d.behind, S2);
    pics += picture(d.behind, S2, lx + bx.w * 0.58, ly + bx.h - b2.h - Math.min(14, bx.h * 0.35), { paused: d.paused });
  }
  pics += picture(d.art, S, lx, ly, { glow: d.glow ? d.glow * 0.8 : 0, muted: d.muted, paused: d.paused, offline: d.offline });
  const N = Math.round(clamp(D * 0.36, 34, 44));
  const vol = `<div class="vol ${d.muted ? 'muted' : ''}" style="right:14px;top:${(D - 4 - N * 0.86 - 12) / 2}px"><span class="num" style="font-size:${N}px">${d.vol == null ? '––' : d.vol}</span><span class="cap" style="margin-top:0">${d.capShort || d.cap || 'VOLUME'}</span></div>`;
  const text = `<div style="position:absolute;left:${12 + boxW + 10}px;right:${14 + N * 1.22 + 8}px;top:${(D - 4 - 34) / 2}px">
      <div class="room-name" style="font-size:14px;line-height:17px">${d.nameShort || d.name}</div>
      <div class="np" style="font-size:11.5px;line-height:16px;margin-top:1px">${d.npShort || d.np || ''}</div></div>`;
  const lvl = d.vol == null ? 0 : (Dw - 28) * d.vol / 100;
  const line = `<div style="position:absolute;left:14px;right:14px;bottom:7px;height:2px;border-radius:1px;background:var(--track)"></div>
                <div style="position:absolute;left:14px;bottom:7px;height:2px;width:${lvl}px;border-radius:1px;background:${d.muted ? 'var(--ink-3)' : 'var(--fill)'}"></div>`;
  return `<div class="display compact" style="margin:0 ${P}px;height:${D}px">${pics}${text}${vol}${line}</div>`;
}

function key(x, y, w, h, inner, cls = '', extra = '') {
  return `<div class="key ${cls}" style="left:${x}px;top:${y}px;width:${w}px;height:${h}px;${extra}">${inner}</div>`;
}
const led = (on, style = '') => `<div class="led ${on === 'pending' ? 'pending' : on ? 'on' : ''}" style="${style}"></div>`;

function roomKey(r, x, y, w, h) {
  if (r.ghost) return key(x, y, w, h, '', 'room ghost');
  // design.md 5.4: art box (w - 18) x (h - 32) at top 9, centred, square capped at 128; name at bottom 8
  const boxW = w - 18, boxH = h - 32;
  const pic = fitted(r.art, 9, 9, boxW, boxH, { cap: 128, offline: r.offline });
  const cls = ['room', r.selected ? 'sel' : '', r.offline ? 'off' : ''].join(' ');
  return key(x, y, w, h, `${led(r.playing)}<div style="position:absolute;inset:0">${pic}</div><div class="rname">${r.name}</div>`, cls);
}

function tray(m, s, y) {
  const rooms = s.rooms, n = rooms.length;
  const w = (m.W - 2 * P - (n - 1) * G) / n;
  let out = '';
  rooms.forEach((r, i) => { out += roomKey(r, P + i * (w + G), y, w, m.tray); });
  if (s.bracket) {                                     // printed group bracket under the current room's group
    const [a, b] = s.bracket, x0 = P + a * (w + G) + 10, x1 = P + b * (w + G) + w - 10;
    out += `<div class="bracket" style="left:${x0}px;top:${y + m.tray + 3}px;width:${x1 - x0}px"></div>`;
    out += `<div style="position:absolute;left:${(x0 + x1) / 2 - 9}px;top:${y + m.tray - 1}px;width:18px;height:12px;display:flex;justify-content:center;background:var(--shell-bot);color:var(--print)">${icon('link', 12)}</div>`;
  }
  return out;
}

// Function keys: the LED reports state (design.md 6.1), the pressed-in look says which page is open.
function fnRow(m, s, y) {
  const st = s.fn || {};
  return [['group', 'Group'], ['sound', 'Sound'], ['mode', 'Mode'], ['sleep', 'Sleep']].map(([id, label], i) => {
    const open = s.page === id, f = st[id] || {};
    const sub = f.sub ? `<small>${f.sub}</small>` : '';
    const inner = `${led(f.lit, 'top:6px;left:7px;width:5px;height:5px')}${open ? `<div class="x">${icon('close')}</div>` : ''}
      <div class="legend" style="font-size:10px;letter-spacing:.07em">${label}${sub}</div>`;
    return key(col(m, i), y, m.C, m.fn, inner, `fn ${open ? 'down' : ''} ${s.fnOff ? 'disabled' : ''}`, f.sub ? 'padding-top:1px' : '');
  }).join('');
}

function transportRow(m, s, y) {
  const t = s.transport || {};
  if (t.retry) return key(col(m, 0), y, span(m, 4), m.key, `<div class="row">${icon('retry')}<span class="legend">Search again</span></div>`, 'acc');
  let out = key(col(m, 0), y, m.C, m.key, icon('prev'), t.prev === false ? 'disabled' : '');
  if (t.tv) out += key(col(m, 1), y, span(m, 2), m.key, `<div class="row" style="gap:7px">${icon('tv', 16)}<span class="legend">TV audio</span></div>`, 'plate');
  else out += key(col(m, 1), y, span(m, 2), m.key, icon(t.stop ? 'stop' : s.playing ? 'pause' : 'play'), t.play === false ? 'disabled' : 'acc');
  out += key(col(m, 3), y, m.C, m.key, icon('next'), t.next === false ? 'disabled' : '');
  return out;
}

function volumeRow(m, s, y) {
  let out = key(col(m, 0), y, m.C, m.key, icon('minus'), s.noVol ? 'disabled' : '');
  const inner = `${led(s.muted, `top:${(m.key - 6) / 2}px;left:14px`)}<div class="row">${icon(s.muted ? 'mute' : 'speaker', 18)}<span class="legend">${s.muted ? 'Muted' : 'Mute'}</span></div>`;
  out += key(col(m, 1), y, span(m, 2), m.key, inner, 'latch ' + (s.muted ? 'down ' : '') + (s.noVol ? 'disabled' : ''), s.muted || s.noVol ? '' : 'color:var(--ink)');
  out += key(col(m, 3), y, m.C, m.key, icon('plus'), s.noVol ? 'disabled' : '');
  return out;
}

// ---------- pages ----------
// Rows on the 4-column grid, top-anchored: section label 18, fader 40, latch key KH,
// gaps 14 (10 in the compact form; 22 where a printed bracket sits above a row).
const SEC = 18, FAD = 40, BR = 22;
let GAP = 14;

function section(y, label, em = '') {
  return `<div class="section" style="top:${y}px;padding:0 2px"><span>${label}</span><i></i>${em ? `<em>${em}</em>` : ''}</div>`;
}

function fader(x, y, w, label, value, min, max, o = {}) {
  const gy = 21, cw = 18, tw = w - cw;
  const cx = (value - min) / (max - min) * tw;
  const zero = o.zero != null ? o.zero : min;
  const tz = (zero - min) / (max - min) * tw + cw / 2, tv = cx + cw / 2;
  const fl = Math.min(tz, tv), fr = Math.max(tz, tv);
  let ticks = '';
  const nt = o.ticks || 11;
  for (let i = 0; i < nt; i++) {
    const mid = o.center && i === (nt - 1) / 2;
    ticks += `<div class="tk" style="left:${cw / 2 + i * tw / (nt - 1)}px;top:${gy + 11}px;${mid ? 'height:5px;opacity:1' : ''}"></div>`;
  }
  const val = o.valText != null ? o.valText : (value > 0 && o.signed ? '+' + value : value);
  const ends = o.ends ? `<div class="ends" style="top:${gy - 3}px"><b style="left:-11px">${o.ends[0]}</b><b style="right:-11px">${o.ends[1]}</b></div>` : '';
  return `<div class="fader ${o.disabled ? 'disabled' : ''}" style="left:${x}px;top:${y}px;width:${w}px;height:${FAD}px">
    <div class="lab">${label}</div><div class="val">${val}</div>
    <div class="groove" style="top:${gy}px;left:${cw / 2 - 3}px;right:${cw / 2 - 3}px"></div>
    <div class="gfill" style="top:${gy}px;left:${fl}px;width:${Math.max(0, fr - fl)}px"></div>
    ${ticks}${ends}<div class="cap" style="left:${cx}px;top:${gy - 8}px"></div></div>`;
}

function latch(x, y, w, h, label, on, o = {}) {
  const ic = o.icon ? icon(o.icon, 20) : '';
  const small = label.length > 7;
  const inner = `${led(on)}<div style="display:flex;flex-direction:column;align-items:center;gap:${ic ? 5 : 0}px">${ic}<div class="legend" style="${small ? 'font-size:9.5px;letter-spacing:.04em' : ''}">${label}${o.sub ? `<small>${o.sub}</small>` : ''}</div></div>`;
  return key(x, y, w, h, inner, 'latch ' + (on ? 'down ' : '') + (o.disabled ? 'disabled' : ''));
}

// A channel row: picture of the satellite, its level fader, its on/off lamp key (design.md 6.3).
function channelRow(m, y, pics, label, value, on, iconName) {
  const W = m.W - 2 * P, LK = 44, picW = 44;
  return pics + fader(picW + 4, y, W - picW - 4 - LK - 12, label, value, -15, 15, { zero: 0, signed: true, center: true, ticks: 7, disabled: !on })
    + key(W - LK, y, LK, FAD, `${led(on, 'top:5px;left:6px')}${icon(iconName, 18)}`, 'latch ' + (on ? 'down' : ''));
}

function bracketAbove(m, y, x0, x1, label) {
  return `<div style="position:absolute;left:${x0}px;top:${y - 9}px;width:${x1 - x0}px;height:5px;border:1px solid var(--print);border-bottom:none;border-radius:3px 3px 0 0;opacity:.85"></div>
    <div class="print" style="left:${(x0 + x1) / 2 - 50}px;width:100px;text-align:center;top:${y - 14}px"><span style="background:var(--shell-bot);padding:0 5px">${label}</span></div>`;
}

const latchH = m => m.tight ? 44 : clamp(m.key - 4, 46, 60);

function needSound(m, s) {
  const r = s.sound, KH = latchH(m);
  let h = SEC + FAD + (r.ht ? BR : GAP) + KH;
  if (r.ht) h += GAP + FAD;
  if (r.balance != null) h += GAP + 6 + FAD;
  if (r.sub) h += GAP + FAD;
  return h;
}
function pageSound(m, s) {
  const r = s.sound, W = m.W - 2 * P, KH = latchH(m);
  let out = '', y = 0;
  out += section(y, 'Tone', r.makeup); y += SEC;
  out += fader(0, y, span(m, 2) - 6, 'Bass', r.bass, -10, 10, { zero: 0, signed: true, center: true });
  out += fader(pcol(m, 2) + 6, y, span(m, 2) - 6, 'Treble', r.treble, -10, 10, { zero: 0, signed: true, center: true });
  y += FAD;
  if (r.ht) {
    y += BR;
    const w3 = (W - 2 * G) / 3;
    out += latch(0, y, w3, KH, 'Loudness', r.loudness, { icon: 'loud' });
    out += latch(w3 + G, y, w3, KH, 'Night', r.night, { icon: 'moon' });
    out += latch(2 * (w3 + G), y, w3, KH, 'Speech', r.speech, { icon: 'speech' });
    out += bracketAbove(m, y, w3 + G + 6, W - 6, 'Home theatre');
    y += KH + GAP;
    const pics = fitted('play1', 0, y + 6, 22, 30) + fitted('play1', 18, y + 9, 22, 30);
    out += channelRow(m, y, pics, `Surround level · ${r.tv ? 'TV' : 'Music'}`, r.surroundLevel, r.surround, 'surround');
    y += FAD;
  } else {
    y += GAP;
    out += latch(0, y, span(m, 2), KH, 'Loudness', r.loudness, { icon: 'loud' });
    y += KH + GAP;
    if (r.balance != null) {
      out += fader(12, y, W - 24, 'Balance', r.balance, -10, 10, { zero: 0, center: true, valText: r.balance === 0 ? 'Centre' : (r.balance < 0 ? 'L ' + -r.balance : 'R ' + r.balance), ends: ['L', 'R'] });
      y += FAD + GAP + 6;
    }
    if (r.sub) out += channelRow(m, y, fitted('sub', 2, y + 5, 36, 32), 'Sub level', r.subLevel, r.subOn, 'subicon');
  }
  return out;
}

// GROUP: the current room's group. Member rows: latched row key (cols 1-2) + that room's volume
// fader (cols 3-4). Other rooms: one key across all four columns that adds the room.
const groupRowH = m => m.tight ? 44 : clamp(m.key - 6, 44, 54);
const houseH = m => m.tight ? 36 : 40;
function needGroup(m, s) {
  const g = s.group, RH = groupRowH(m), fad = !m.noGroupFader && g.rows.filter(r => r.member).length > 1;
  return SEC + (fad ? FAD + GAP : 0) + g.rows.length * (RH + G) - G + GAP + houseH(m);
}
function pageGroup(m, s) {
  const g = s.group, W = m.W - 2 * P, RH = groupRowH(m);
  const fad = !m.noGroupFader && g.rows.filter(r => r.member).length > 1;
  let out = '', y = 0;
  out += section(y, 'Play together', g.summary); y += SEC;
  if (fad) { out += fader(0, y, W, 'Group volume', g.vol, 0, 100); y += FAD + GAP; }
  const kw = span(m, 2), y0 = y;
  let firstMid = null, lastMid = null;
  g.rows.forEach(r => {
    const pw = 30, ph = RH - 18;
    const pic = `<div style="position:absolute;left:14px;top:${(RH - ph) / 2}px;width:${pw}px;height:${ph}px">${fitted(r.art, 0, 0, pw, ph, { offline: r.offline })}</div>`;
    const text = `<div class="mkey" style="position:absolute;left:${14 + pw + 8}px;right:${r.member ? 6 : 64}px;top:${(RH - 31) / 2}px"><div class="mname">${r.name}</div><div class="msub">${r.sub}</div></div>`;
    if (r.member) {
      out += key(0, y, kw, RH, `${led(true, 'top:7px;left:8px')}${pic}${text}`, 'latch down' + (r.anchor ? ' anchor' : ''), 'justify-content:flex-start');
      out += fader(kw + 14, y + (RH - FAD) / 2 + 1, W - kw - 14, '', r.vol, 0, 100);
      const mid = y + RH / 2; if (firstMid == null) firstMid = mid; lastMid = mid;
    } else {
      const add = `<div style="position:absolute;right:14px;top:${(RH - 14) / 2}px;display:flex;align-items:center;gap:5px;color:var(--ink-2)">${icon('add', 11)}<span class="legend" style="font-size:9.5px">Add</span></div>`;
      out += key(0, y, W, RH, `${led(r.pending ? 'pending' : false, 'top:7px;left:8px')}${pic}${text}${add}`, 'latch' + (r.offline ? ' disabled' : ''), 'justify-content:flex-start');
    }
    y += RH + G;
  });
  if (firstMid != null && lastMid > firstMid) {          // the bus: printed in the left margin, joins the members
    out += `<div class="bus" style="left:-7px;top:${firstMid}px;width:1.5px;height:${lastMid - firstMid + 1.5}px"></div>`;
    g.rows.forEach((r, i) => { if (r.member) out += `<div class="bus" style="left:-7px;top:${y0 + i * (RH + G) + RH / 2}px;width:7px;height:1.5px"></div>`; });
  }
  y += GAP - G;
  const w3 = (W - 2 * G) / 3, HH = houseH(m);
  out += key(0, y, w3, HH, '<span class="legend" style="font-size:9.5px">Group all</span>', 'fn');
  out += key(w3 + G, y, w3, HH, '<span class="legend" style="font-size:9.5px">Ungroup all</span>', 'fn');
  out += key(2 * (w3 + G), y, w3, HH, `<div class="row" style="gap:5px">${icon('pause', 12)}<span class="legend" style="font-size:9.5px">Pause all</span></div>`, 'fn');
  return out;
}

const modeKH = m => clamp(m.key + 6, 56, 70);
function needMode(m, s) { return SEC + modeKH(m) + (s.mode.note2 ? 34 : 0); }
function pageMode(m, s) {
  const r = s.mode, KH = modeKH(m);
  let out = section(0, 'Play mode', r.note || ''), y = SEC;
  out += latch(0, y, m.C, KH, 'Shuffle', r.shuffle, { icon: 'shuffle', disabled: r.off });
  out += latch(pcol(m, 1), y, m.C, KH, 'Repeat', r.repeat === 'all', { icon: 'repeat', disabled: r.off });
  out += latch(pcol(m, 2), y, m.C, KH, 'Repeat 1', r.repeat === 'one', { icon: 'repeat1', disabled: r.off });
  out += latch(pcol(m, 3), y, m.C, KH, 'Crossfade', r.xfade, { icon: 'xfade', disabled: r.off });
  y += KH;
  if (r.note2) out += `<div class="note" style="left:4px;right:4px;top:${y + 9}px">${r.note2}</div>`;
  return out;
}

const sleepKH = m => clamp(m.key - 8, 44, 52);
function needSleep(m) { return SEC + 2 * sleepKH(m) + G; }
function pageSleep(m, s) {
  const r = s.sleep, KH = sleepKH(m);
  let out = section(0, 'Sleep timer', r.note), y = SEC;
  const presets = [['15', 'min'], ['30', 'min'], ['45', 'min'], ['60', 'min'], ['90', 'min'], ['2', 'hours'], ['+15', 'more'], ['Off', '']];
  presets.forEach((p, i) => {
    const isOff = p[0] === 'Off';
    const inner = `<div style="text-align:center">
       <div style="font-size:${isOff ? 10.5 : 20}px;line-height:${isOff ? 12 : 22}px;font-weight:${isOff ? 600 : 400};letter-spacing:${isOff ? '.08em' : '0'};${isOff ? 'text-transform:uppercase' : ''};font-variant-numeric:tabular-nums">${p[0]}</div>
       ${p[1] ? `<div style="font-size:8.5px;line-height:11px;font-weight:700;letter-spacing:.12em;color:var(--ink-2);text-transform:uppercase">${p[1]}</div>` : ''}</div>`;
    const disabled = (p[0] === '+15' || isOff) && !r.running;
    out += key(pcol(m, i % 4), y + Math.floor(i / 4) * (KH + G), m.C, KH, inner, (isOff ? 'fn ' : '') + (disabled ? 'disabled' : ''));
  });
  return out;
}

const PAGES = { sound: [pageSound, needSound], group: [pageGroup, needGroup], mode: [pageMode, needMode], sleep: [pageSleep, needSleep] };
const KEEPS_VOLUME_ROW = { mode: true, sleep: true };   // short pages keep - MUTE + where the display stays full

// ---------- screen ----------
function screen(s) {
  const m = metrics(s.w, s.h);
  const Dw = m.W - 2 * P;
  const isPage = s.page && s.page !== 'main';
  let body = titlebar(s), abs = '';
  if (!isPage) {
    const yTray = T + m.D + gD, yFn = yTray + m.tray + gT, yT = yFn + m.fn + G, yV = yT + m.key + G;
    body += display(s, m.D, Dw);
    abs += tray(m, s, yTray) + fnRow(m, s, yFn) + transportRow(m, s, yT) + volumeRow(m, s, yV);
  } else {
    const [draw, needOf] = PAGES[s.page];
    GAP = 14; m.tight = false; m.noGroupFader = false;
    let need = needOf(m, s);
    if (m.H - m.pageChrome - need < DC) { m.tight = true; GAP = 10; need = needOf(m, s); }        // compact form
    if (m.H - m.pageChrome - need < DC && s.page === 'group') { m.noGroupFader = true; need = needOf(m, s); }
    let volRow = false;
    if (KEEPS_VOLUME_ROW[s.page] && m.H - m.pageChrome - (need + G + m.key) >= DFULL) { volRow = true; need += G + m.key; }
    const b = pageBox(m, need);
    body += b.Dp < DFULL ? displayCompact(s, b.Dp, Dw) : display(s, b.Dp, Dw);
    abs += tray(m, s, b.yTray) + fnRow(m, s, b.yFn);
    abs += `<div style="position:absolute;left:${P}px;top:${b.yPage}px;width:${Dw}px;height:${b.pageH}px">${draw(m, s)}</div>`;
    if (volRow) abs += volumeRow(m, s, m.H - P - m.key);
    GAP = 14;
  }
  return `<div class="win ${s.theme}" style="width:${s.w}px;height:${s.h}px">${body}<div class="keys" style="position:absolute;left:0;top:0;width:100%;height:100%;pointer-events:none">${abs}</div></div>`;
}

// ---------- household fixtures ----------
const NP_TRACK = '<b>Harbour Lights</b> · The Quiet Hours';
const glowOf = v => 0.35 + 0.65 * v / 100;
function rooms(sel, o = {}) {
  const r = [
    { name: 'Bedroom', art: 'five-pair', playing: false },
    { name: 'Kitchen', art: 'one-sl', playing: false },
    { name: 'Living Room', art: 'playbar', playing: true },
  ];
  r.forEach((x, i) => { x.selected = i === sel; Object.assign(x, o[i] || {}); });
  return r;
}
// Living Room leading Kitchen: groups sort by their coordinator's name and members follow it
// (design.md 5.4), so the tray reads Bedroom, Living Room, Kitchen.
function groupedRooms(o = {}) {
  const r = rooms(2, { 1: { playing: true } });
  const out = [r[0], r[2], r[1]];
  out.forEach((x, i) => Object.assign(x, o[i] || {}));
  return out;
}
const PLAYING = { t: 'PLAYING', lit: true }, PAUSED = { t: 'PAUSED', lit: false };
const base = (t, w, h, o) => Object.assign({ theme: t, w, h, page: 'main' }, o);

const SCREENS = {
  main: (t, w = 320, h = 540) => base(t, w, h, { playing: true, rooms: rooms(2),
    display: { name: 'Living Room', art: 'playbar', vol: 40, glow: glowOf(40), state: PLAYING, np: NP_TRACK, npShort: 'Harbour Lights' } }),
  paused: (t, w = 320, h = 540) => base(t, w, h, { playing: false, rooms: rooms(0), transport: { prev: false, next: false },
    display: { name: 'Bedroom', art: 'five-pair', vol: 41, paused: true, state: PAUSED, np: '<b>Line-In</b>' } }),
  tv: (t, w = 320, h = 540) => base(t, w, h, { playing: true, rooms: rooms(2), transport: { prev: false, next: false, tv: true },
    fn: { sound: { lit: true } },
    display: { name: 'Living Room', art: 'playbar', vol: 40, glow: glowOf(40), state: PLAYING, flags: ['NIGHT'], np: '<b>TV</b> · optical' } }),
  muted: (t, w = 320, h = 540) => base(t, w, h, { playing: true, muted: true, rooms: rooms(2),
    display: { name: 'Living Room', art: 'playbar', vol: 40, glow: 0.7, muted: true, cap: 'MUTED', state: PLAYING, flags: ['MUTE'], np: NP_TRACK } }),
  entry: (t, w = 320, h = 540) => base(t, w, h, { playing: true, rooms: rooms(2),
    display: { name: 'Living Room', art: 'playbar', vol: 40, entry: '3', glow: glowOf(40), cap: 'RETURN TO SET', state: PLAYING, np: NP_TRACK } }),
  grouped: (t, w = 320, h = 540) => base(t, w, h, { playing: true, rooms: groupedRooms(), bracket: [1, 2],
    fn: { group: { lit: true, sub: '2 rooms' } },
    display: { name: 'Living Room <span class="plus">+ Kitchen</span>', art: 'playbar', behind: 'one-sl', vol: 32, glow: glowOf(32), cap: 'GROUP VOLUME', state: PLAYING, np: NP_TRACK } }),
  group: (t, w = 320, h = 540) => base(t, w, h, { page: 'group', playing: true, rooms: groupedRooms(), bracket: [1, 2],
    fn: { group: { lit: true, sub: '2 rooms' } },
    display: { name: 'Living Room <span class="plus">+ Kitchen</span>', nameShort: 'Living Room <span class="plus">+ 1</span>', art: 'playbar', behind: 'one-sl', vol: 32, glow: glowOf(32), cap: 'GROUP VOLUME', capShort: 'GROUP', state: PLAYING, np: NP_TRACK, npShort: 'Harbour Lights · The Quiet Hours' },
    group: { summary: '2 of 3 rooms', vol: 32, rows: [
      { name: 'Living Room', art: 'playbar', member: true, anchor: true, vol: 40, sub: 'This room' },
      { name: 'Kitchen', art: 'one-sl', member: true, vol: 25, sub: 'Joined' },
      { name: 'Bedroom', art: 'five-pair', member: false, sub: 'Paused · Line-In' },
    ] } }),
  groupPending: (t, w = 320, h = 540) => Object.assign(SCREENS.group(t, w, h), {
    rooms: groupedRooms({ 0: { playing: 'pending' } }),
    group: { summary: 'Adding Bedroom…', vol: 32, rows: [
      { name: 'Living Room', art: 'playbar', member: true, anchor: true, vol: 40, sub: 'This room' },
      { name: 'Kitchen', art: 'one-sl', member: true, vol: 25, sub: 'Joined' },
      { name: 'Bedroom', art: 'five-pair', member: false, pending: true, sub: 'Joining…' },
    ] } }),
  sound: (t, w = 320, h = 540) => base(t, w, h, { page: 'sound', playing: true, rooms: rooms(2),
    fn: { sound: { lit: true } },
    display: { name: 'Living Room', art: 'playbar', vol: 40, glow: glowOf(40), state: PLAYING, flags: ['NIGHT'], np: '<b>TV</b> · optical', npShort: 'TV · optical' },
    sound: { ht: true, tv: true, makeup: 'Playbar + 2 Play:1', bass: 2, treble: 0, loudness: true, night: true, speech: false, surround: true, surroundLevel: 3 } }),
  soundBedroom: (t, w = 320, h = 540) => base(t, w, h, { page: 'sound', playing: false, rooms: rooms(0),
    display: { name: 'Bedroom', art: 'five-pair', vol: 41, paused: true, state: PAUSED, np: 'Line-In', npShort: 'Paused · Line-In' },
    sound: { makeup: '2 Five + Sub', bass: 0, treble: -2, loudness: false, balance: 0, sub: true, subOn: true, subLevel: -3 } }),
  soundKitchen: (t, w = 320, h = 540) => base(t, w, h, { page: 'sound', playing: false, rooms: rooms(1),
    display: { name: 'Kitchen', art: 'one-sl', vol: 25, paused: true, state: PAUSED, np: '<span class="src">SPOTIFY</span><b>Paused</b>', npShort: 'Paused · Spotify' },
    sound: { makeup: 'One SL', bass: 0, treble: 0, loudness: true } }),
  mode: (t, w = 320, h = 540) => base(t, w, h, { page: 'mode', playing: true, rooms: rooms(2),
    fn: { mode: { lit: true } },
    display: { name: 'Living Room', art: 'playbar', vol: 40, glow: glowOf(40), state: PLAYING, flags: ['REPEAT', 'SHUFFLE'], np: NP_TRACK, npShort: 'Harbour Lights · The Quiet Hours' },
    mode: { shuffle: true, repeat: 'all', xfade: false } }),
  modeTV: (t, w = 320, h = 540) => base(t, w, h, { page: 'mode', playing: true, rooms: rooms(2),
    display: { name: 'Living Room', art: 'playbar', vol: 40, glow: glowOf(40), state: PLAYING, np: '<b>TV</b> · optical', npShort: 'TV · optical' },
    mode: { off: true, note: 'Not for TV', note2: 'Shuffle, repeat and crossfade work on music from a queue. This room is playing TV.' } }),
  sleep: (t, w = 320, h = 540) => base(t, w, h, { page: 'sleep', playing: true, rooms: rooms(2),
    fn: { sleep: { lit: true, sub: '24′' } },
    display: { name: 'Living Room', art: 'playbar', vol: 40, glow: glowOf(40), state: PLAYING, flags: ['SLEEP 24′'], np: NP_TRACK, npShort: 'Harbour Lights · The Quiet Hours' },
    sleep: { running: true, note: '24 min left' } }),
  keys: (t, w = 320, h = 540) => Object.assign(SCREENS.main(t, w, h), { keymap: true }),
  polling: (t, w = 320, h = 540) => Object.assign(SCREENS.main(t, w, h), { polling: true }),
  pauseAll: (t, w = 320, h = 540) => Object.assign(SCREENS.tv(t, w, h), {
    display: Object.assign(SCREENS.tv(t, w, h).display, { np: '<span style="color:var(--ink)">Paused 2 rooms · TV can’t be paused</span>' }) }),
  fault: (t, w = 320, h = 540) => base(t, w, h, { playing: false, rooms: rooms(1),
    display: { name: 'Kitchen', art: 'one-sl', vol: 25, paused: true, state: PAUSED, np: '<span style="color:var(--ink)">Kitchen didn’t respond</span>' } }),
  blank: (t, w = 320, h = 540) => base(t, w, h, { noVol: true, fnOff: true, transport: { prev: false, play: false, next: false },
    rooms: [{ ghost: true }, { ghost: true }, { ghost: true }], display: { blank: true } }),
  discovering: (t, w = 320, h = 540) => base(t, w, h, { noVol: true, fnOff: true, transport: { prev: false, play: false, next: false },
    rooms: [{ ghost: true }, { ghost: true }, { ghost: true }],
    display: { name: 'Looking for speakers', art: 'generic', offline: true, state: { t: 'SEARCHING', lit: true },
      msg: '<div style="font-size:12.5px;line-height:17px;color:var(--ink-2)">Listening for Sonos players on this network.</div><div style="font-size:11px;line-height:15px;color:var(--ink-2)">Usually under a second.</div>' } }),
  none: (t, w = 320, h = 540) => base(t, w, h, { noVol: true, fnOff: true, transport: { retry: true },
    rooms: [{ ghost: true }, { ghost: true }, { ghost: true }],
    display: { name: 'No speakers found', art: 'generic', offline: true, state: { t: 'IDLE', lit: false },
      msg: '<div style="font-size:12.5px;line-height:17px;color:var(--ink-2)">Nothing answered in 10 seconds.</div><div style="font-size:11px;line-height:15px;color:var(--ink-2)">Check that this Mac and the speakers are on the same network.</div>' } }),
  offline: (t, w = 320, h = 540) => base(t, w, h, { noVol: true, fnOff: true, transport: { prev: false, play: false, next: false },
    rooms: rooms(1, { 1: { offline: true } }),
    display: { name: 'Kitchen', art: 'one-sl', vol: null, offline: true, cap: 'OFFLINE', state: { t: 'RECONNECTING', lit: false },
      np: '<span style="color:var(--ink-2)">Not responding since 18:02, trying again</span>' } }),
};

function boot() {
  const q = new URLSearchParams(location.search);
  if ((q.get('s') || 'main') === 'sheet') return sheet(q);
  const t = q.get('t') || 'light';
  const s = SCREENS[q.get('v') || 'main'](t, +(q.get('w') || 320), +(q.get('h') || 540));
  document.body.innerHTML = screen(s);
  document.body.style.background = t === 'dark' ? '#000' : '#fff';
}

function sheet(q) {
  const t = q.get('t') || 'light';
  const items = (q.get('items') || '').split(','), labels = (q.get('labels') || '').split('|');
  let html = `<div class="sheet ${t}-bg">`;
  items.forEach((v, i) => {
    const [name, ww, hh] = v.split(':');
    html += `<div class="cell"><div class="cap-l">${labels[i] || name}</div>${screen(SCREENS[name](t, +(ww || 320), +(hh || 540)))}</div>`;
  });
  document.body.innerHTML = html + '</div>';
  document.body.style.background = t === 'dark' ? '#0B0B0B' : '#D9D7D2';
}

boot();
