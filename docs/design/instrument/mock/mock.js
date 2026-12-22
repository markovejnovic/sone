// dial / Instrument — mockup renderer. index.html?screen=main&theme=light&w=340&h=580
// Every number here mirrors spec.md; the GPUI build computes the same geometry in render().

const Q = new URLSearchParams(location.search);
const W = +(Q.get('w') || 340), H = +(Q.get('h') || 580);
const THEME = Q.get('theme') || 'light';
const SCREEN = Q.get('screen') || 'main';

const LAYOUT = {
  'five': {bounds: [16.0, 34.1, 144.0, 121.9], floor: [80.0, 109.2, 52.4, 8.9]},
  'one-sl': {bounds: [42.6, 26.0, 117.4, 130.0], floor: [80.0, 119.3, 31.7, 7.8]},
  'play1': {bounds: [44.5, 26.0, 115.5, 130.0], floor: [80.0, 120.5, 30.9, 7.6]},
  'playbar': {bounds: [9.0, 49.4, 151.0, 106.6], floor: [80.0, 84.6, 65.8, 20.5]},
  'sub': {bounds: [32.0, 28.0, 128.0, 128.0], floor: [80.0, 119.7, 41.2, 7.3]},
  'group': {bounds: [10.0, 36.8, 150.0, 119.2], floor: [76.9, 102.7, 64.3, 15.6]},
  'generic': {bounds: [42.9, 28.0, 117.1, 128.0], floor: [80.0, 118.7, 27.4, 6.8]},
  'five-pair': {bounds: [8.0, 49.4, 152.0, 106.6], floor: [80.0, 95.1, 65.7, 9.5]},
};

// ---------------------------------------------------------------------------------------------
// Icons: 20x20 grid, 1.6 stroke, round caps. Shipped as one-colour SVGs drawn with svg().
const I = {
  play: `<path d="M7 4.6 L15.6 10 L7 15.4 Z" fill="currentColor" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"/>`,
  pause: `<rect x="5.6" y="4.6" width="2.8" height="10.8" rx="0.9" fill="currentColor"/><rect x="11.6" y="4.6" width="2.8" height="10.8" rx="0.9" fill="currentColor"/>`,
  prev: `<rect x="4.6" y="5" width="1.8" height="10" rx="0.9" fill="currentColor"/><path d="M15.4 5.4 L8.4 10 L15.4 14.6 Z" fill="currentColor" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/>`,
  next: `<rect x="13.6" y="5" width="1.8" height="10" rx="0.9" fill="currentColor"/><path d="M4.6 5.4 L11.6 10 L4.6 14.6 Z" fill="currentColor" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/>`,
  shuffle: `<g fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M3.5 6.5h2.2c1.6 0 2.5.8 3.4 2.4l1.8 3.2c.9 1.6 1.8 2.4 3.4 2.4h2"/><path d="M3.5 13.5h2.2c1.6 0 2.5-.8 3.4-2.4l1.8-3.2c.9-1.6 1.8-2.4 3.4-2.4h2"/><path d="M14.6 4.4l1.9 1.9-1.9 1.9"/><path d="M14.6 12.6l1.9 1.9-1.9 1.9"/></g>`,
  repeat: `<g fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M4 9.2V8.4a2.4 2.4 0 0 1 2.4-2.4h9.2"/><path d="M13.6 4l2 2-2 2"/><path d="M16 10.8v.8a2.4 2.4 0 0 1-2.4 2.4H4.4"/><path d="M6.4 16l-2-2 2-2"/></g>`,
  back: `<path d="M12 4.5 L6.5 10 L12 15.5" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/>`,
  plus: `<path d="M10 5v10M5 10h10" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>`,
  minus: `<path d="M5 10h10" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>`,
  link: `<g fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"><path d="M8.6 11.4l2.8-2.8"/><path d="M9.2 6.6l1.2-1.2a2.8 2.8 0 0 1 4 4l-1.2 1.2"/><path d="M10.8 13.4l-1.2 1.2a2.8 2.8 0 0 1-4-4l1.2-1.2"/></g>`,
  refresh: `<g fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M15.5 10a5.5 5.5 0 1 1-1.6-3.9"/><path d="M15.6 3.8v2.8h-2.8"/></g>`,
};
I.speaker = `<path d="M3.5 7.6h2.6L10 4.4v11.2L6.1 12.4H3.5z" fill="currentColor" stroke="currentColor" stroke-width="1.1" stroke-linejoin="round"/><path d="M13 7.4a3.6 3.6 0 0 1 0 5.2M15.2 5.4a6.4 6.4 0 0 1 0 9.2" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>`;
I.mute = `<path d="M3.5 7.6h2.6L10 4.4v11.2L6.1 12.4H3.5z" fill="currentColor" stroke="currentColor" stroke-width="1.1" stroke-linejoin="round"/><path d="M13 7.6l4.4 4.8M17.4 7.6L13 12.4" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>`;
const icon = (n, s = 20, style = '') => `<svg width="${s}" height="${s}" viewBox="0 0 20 20" style="${style}">${I[n]}</svg>`;

// ---------------------------------------------------------------------------------------------
// The dial. Reference geometry is a 320-unit square; everything scales by s = D / 320 except text.
const DEG = Math.PI / 180;
const BAR = Math.max(184, Math.min(236, W - 32 - 2 * (38 + 10)));   // transport bar width
const A0 = 135, SWEEP = 270;                       // 0 at lower-left, 100 at lower-right
const ang = v => (A0 + SWEEP * v / 100) * DEG;

function dial(D, o) {
  const s = D / 320, c = D / 2;
  const P = (r, a) => [c + r * s * Math.cos(a), c + r * s * Math.sin(a)];
  const v = o.volume ?? 0;
  const lit = o.state === 'playing' && !o.muted ? 'var(--accent)' : (o.state === 'dead' ? 'var(--ink-4)' : 'var(--ink-2)');
  let ticks = '';
  for (let i = 0; i <= 50; i++) {
    const tv = i * 2, a = ang(tv), major = tv % 10 === 0;
    const [r0, r1] = major ? [121, 135] : [126, 133];
    const [x0, y0] = P(r0, a), [x1, y1] = P(r1, a);
    const on = !['dead', 'search', 'none'].includes(o.state) && tv <= v;
    let col = on ? lit : 'var(--ink-4)';
    if (o.state === 'search') { const d = o.sweep - i; col = (d >= 0 && d < 10) ? `color-mix(in srgb, var(--ink) ${100 - d * 10}%, var(--ink-4))` : 'var(--ink-4)'; }
    ticks += `<line x1="${x0.toFixed(2)}" y1="${y0.toFixed(2)}" x2="${x1.toFixed(2)}" y2="${y1.toFixed(2)}" stroke="${col}" stroke-width="${major ? 1.25 : 1}" stroke-linecap="round"/>`;
  }
  // inner hairline track (270 deg) the pointer rides on
  const rt = 113;
  const [ax, ay] = P(rt, ang(0)), [bx, by] = P(rt, ang(100));
  let track = `<path d="M${ax} ${ay} A${rt * s} ${rt * s} 0 1 1 ${bx} ${by}" fill="none" stroke="var(--rule)" stroke-width="1"/>`;
  let pointer = '';
  if (o.state !== 'search' && o.state !== 'dead' && o.state !== 'none') {
    const [px_, py_] = P(rt, ang(v));
    // lit portion of the track
    const large = (SWEEP * v / 100) > 180 ? 1 : 0;
    if (v > 0 && o.arc) track += `<path d="M${ax} ${ay} A${rt * s} ${rt * s} 0 ${large} 1 ${px_} ${py_}" fill="none" stroke="${lit}" stroke-width="1.5" stroke-linecap="round" opacity="0.9"/>`;
    const pr = 3.6 * Math.max(s, 0.9);
    pointer = o.drag ? `<circle cx="${px_}" cy="${py_}" r="${pr + 5}" fill="var(--accent-soft)"/><circle cx="${px_}" cy="${py_}" r="${pr + 0.6}" fill="${lit}"/>`
      : o.hover ? `<circle cx="${px_}" cy="${py_}" r="${pr + 5}" fill="var(--rule-2)"/><circle cx="${px_}" cy="${py_}" r="${pr + 0.6}" fill="var(--bg)" stroke="${lit}" stroke-width="1.75"/>`
      : `<circle cx="${px_}" cy="${py_}" r="${pr}" fill="var(--bg)" stroke="${lit}" stroke-width="1.5"/>`;
  }
  // numerals every 20 outside the ticks
  let nums = '';
  if (o.numerals !== false) for (let tv = 0; tv <= 100; tv += 20) {
    const [x, y] = P(147, ang(tv));
    nums += `<div class="num" style="left:${x}px;top:${y}px">${tv}</div>`;
  }
  // picture(s)
  let pics = '';
  const pic = (name, size, cx, cy, cls = '', glow = false, z = 1) => {
    const L = LAYOUT[name], k = size / 160;
    const left = cx - size / 2, top = cy - size / 2;
    let g = '';
    if (glow) {
      const [fx, fy, rx, ry] = L.floor;
      const gw = (rx + 6) * 2 * k, gh = (ry + 4) * 2 * k;
      const a = 0.35 + 0.5 * v / 100;
      g = `<div class="glow" style="left:${left + fx * k - gw / 2}px;top:${top + fy * k - gh / 2 - 2000}px;width:${gw}px;height:${gh}px;box-shadow:0 2000px ${18 * k}px ${2 * k}px var(--glow);opacity:${a};z-index:${z}"></div>`;
    }
    return g + `<img class="pic ${cls}" src="art/${name}.svg" style="left:${left}px;top:${top}px;width:${size}px;height:${size}px;z-index:${z}">`;
  };
  const picCls = o.state === 'paused' || o.state === 'idle' ? 'paused' : (o.state === 'dead' || o.state === 'none' || o.state === 'search' ? 'dead' : '');
  const playing = o.state === 'playing' && !o.muted;
  const PS = 176 * s;                     // picture box size
  const pcx = c, pcy = c - 10 * s;
  if (o.pics && o.pics.length > 1) {
    // group: primary in front, others behind at 62%, offset left/right
    const back = o.pics.slice(1);
    back.forEach((n, i) => {
      const dx = (i % 2 === 0 ? 1 : -1) * 58 * s, sz = PS * 0.66;
      pics += pic(n, sz, pcx + dx, pcy - 22 * s, picCls, playing, 1);
    });
    pics += pic(o.pics[0], PS * 0.92, pcx - (back.length === 1 ? 14 * s : 0), pcy + 12 * s, picCls, playing, 2);
  } else if (o.pics) {
    pics += pic(o.pics[0], PS, pcx, pcy, picCls, playing, 1);
  }
  const readTop = c + 84 * s;
  const ro = o.readout === false ? '' :
    `<div class="readout ${o.muted ? 'muted' : ''}" style="top:${readTop}px">
       <div class="v">${o.readoutText ?? v}</div>
       ${o.label ? `<div class="l caps">${o.label}</div>` : ''}</div>`;
  return `<div class="dial" style="width:${D}px;height:${D}px">
     <svg width="${D}" height="${D}">${ticks}${track}${pointer}</svg>${nums}${pics}${ro}${o.center ?? ''}</div>`;
}

// ---------------------------------------------------------------------------------------------
function strip(inner = '') {
  return `<div class="strip"><div class="tl r"></div><div class="tl y"></div><div class="tl g"></div>${inner}</div>`;
}

function selector(rooms, cur, group = []) {
  const items = rooms.map((r, i) => `<div class="room ${i === cur ? 'on' : ''} ${r.state === 'dead' ? 'off' : ''}" data-i="${i}">
      <div class="lamp ${r.state === 'playing' ? 'lit' : r.state === 'dead' ? 'dead' : 'idle'}"></div>
      <div class="name caps">${r.name}</div>${i === cur ? '<div class="mark"></div>' : ''}</div>`).join('');
  return `<div class="sel">${items}</div>`;
}

function transport(o) {
  const t = o.transport || {prev: true, play: true, next: true};
  const pm = o.playModes !== false;
  return `<div class="transport">
    <div class="key side ${!pm ? 'dis' : o.shuffle ? 'lit' : ''}">${icon('shuffle', 18)}</div>
    <div class="key bar">
      <div class="seg ${t.prev ? '' : 'dis'}" style="width:${BAR * 0.29}px">${icon('prev', 20)}</div>
      <div class="seg ${t.play ? '' : 'dis'}" style="width:${BAR * 0.42}px">${icon(o.centerIcon || (o.state === 'playing' ? 'pause' : 'play'), 24)}</div>
      <div class="seg ${t.next ? '' : 'dis'}" style="width:${BAR * 0.29}px">${icon('next', 20)}</div>
    </div>
    <div class="key side ${!pm ? 'dis' : o.repeat ? 'lit' : ''}">${icon('repeat', 18)}${o.repeat === 'one' ? '<span class="badge">1</span>' : ''}</div>
  </div>`;
}

function fnrow(o) {
  const k = (label, lamp, val = '') => `<div class="key"><div class="lamp ${lamp ? 'lit' : ''}"></div><span class="label caps">${label}</span>${val ? `<span class="val">${val}</span>` : ''}</div>`;
  return `<div class="fn">${k('Mute', o.muted)}${k('Sleep', !!o.sleep, o.sleep ? o.sleep + '′' : '')}${k('Rooms', o.grouped, o.grouped ? o.grouped : '')}${k('Sound', o.soundLamp)}</div>`;
}


// ---------------------------------------------------------------------------------------------
// Small components
function fader(v, o = {}) {
  const min = o.min ?? 0, max = o.max ?? 100, t = (v - min) / (max - min);
  const c = o.center ? 0.5 : 0;
  const a = Math.min(c, t), b = Math.max(c, t);
  let tk = '';
  const n = o.center ? 6 : 10;
  for (let i = 0; i <= n; i++) {
    const p = i / n;
    tk += `<div class="tk ${o.center && i === n / 2 ? 'c' : ''}" style="left:calc(${p * 100}% - 0.25px)"></div>`;
  }
  return `<div class="fader ${o.dead ? 'dead' : ''}" style="${o.w ? `flex:0 0 ${o.w}px` : ''}">
    <div class="tr"></div>${o.dead ? '' : `<div class="fill ${o.neutral ? 'neutral' : ''}" style="left:${a * 100}%;width:${(b - a) * 100}%"></div>`}
    ${tk}<div class="cap" style="left:${t * 100}%"></div></div>`;
}

function knob(label, v, min, max, o = {}) {
  const S = 58, c = S / 2, t = (v - min) / (max - min);
  const a = d => (A0 + SWEEP * d) * DEG;
  let svg = '';
  const n = 20;
  for (let i = 0; i <= n; i++) {
    const p = i / n, aa = a(p), major = i === 0 || i === n || i === n / 2;
    const r0 = major ? 23.5 : 25, r1 = 28;
    const lit = o.center ? (p >= Math.min(0.5, t) - 1e-9 && p <= Math.max(0.5, t) + 1e-9 && t !== 0.5) : p <= t;
    const col = lit ? 'var(--accent)' : (major ? 'var(--ink-3)' : 'var(--ink-4)');
    svg += `<line x1="${c + r0 * Math.cos(aa)}" y1="${c + r0 * Math.sin(aa)}" x2="${c + r1 * Math.cos(aa)}" y2="${c + r1 * Math.sin(aa)}" stroke="${col}" stroke-width="${major ? 1.25 : 1}" stroke-linecap="round"/>`;
  }
  const ia = a(t);
  const ind = `<line x1="${c + 7 * Math.cos(ia)}" y1="${c + 7 * Math.sin(ia)}" x2="${c + 14.5 * Math.cos(ia)}" y2="${c + 14.5 * Math.sin(ia)}" stroke="var(--ink)" stroke-width="1.6" stroke-linecap="round"/>`;
  const txt = o.fmt ? o.fmt(v) : (v > 0 ? '+' + v : v === 0 ? '0' : '−' + (-v));
  return `<div class="knob"><div class="face"><div class="disc"></div><svg width="${S}" height="${S}">${svg}${ind}</svg></div>
    <div class="kv">${txt}</div><div class="kl caps">${label}</div></div>`;
}

const lampKey = (label, on, o = {}) => `<div class="key lk ${o.dis ? 'dis' : ''}" style="${o.style || ''}"><div class="lamp ${on && !o.dis ? 'lit' : ''}"></div><span class="label caps">${label}</span>${o.val ? `<span class="val" style="width:auto;margin-left:auto;font-size:10px;color:var(--ink-2)">${o.val}</span>` : ''}</div>`;
const lampBtn = (on, o = {}) => `<div class="key lampbtn ${o.dis ? 'dis' : ''}"><div class="lamp ${on && !o.dis ? 'lit' : ''}"></div></div>`;
const seg = (opts, sel) => `<div class="seg2">${opts.map(x => `<div class="o ${x === sel ? 'pick' : ''}">${x}</div>`).join('')}</div>`;
const sec = (h, x = '') => `<div class="sec"><span class="h caps">${h}</span><span class="r"></span>${x ? `<span class="x caps">${x}</span>` : ''}</div>`;
const fmtSigned = v => v > 0 ? '+' + v : v === 0 ? '0' : '−' + (-v);

// ---------------------------------------------------------------------------------------------
const ROOMS = [
  {name: 'Bedroom', pic: 'five-pair', state: 'paused'},
  {name: 'Kitchen', pic: 'one-sl', state: 'playing'},
  {name: 'Living Room', pic: 'playbar', state: 'playing'},
];

function selectorCompact(rooms, cur) {
  const lamps = rooms.map((r, i) => `<div class="cl-l ${i === cur ? 'cur' : ''}"><div class="lamp ${r.state === 'playing' ? 'lit' : r.state === 'dead' ? 'dead' : 'idle'}"></div></div>`).join('');
  return `<div class="sel compact"><div class="lamps">${lamps}</div>
    <div class="cname"><span class="chev">${icon('back', 12)}</span><span class="name caps">${rooms[cur].name}</span><span class="chev" style="transform:scaleX(-1)">${icon('back', 12)}</span></div></div>`;
}

function selector2(rooms, cur, group) {
  if (rooms.length > 4) return selectorCompact(rooms, cur);
  // group: [i, j] indices adjacent -> bracket
  const items = rooms.map((r, i) => `<div class="room ${i === cur ? 'on' : ''} ${r.state === 'dead' ? 'off' : ''}" id="room${i}">
      <div class="lamp ${r.state === 'playing' ? 'lit' : r.state === 'dead' ? 'dead' : r.state === 'none' ? '' : 'idle'}"></div>
      <div class="name caps">${r.name}</div>${i === cur ? '<div class="mark"></div>' : ''}</div>`).join('');
  return `<div class="sel" id="sel">${group ? '<div class="rail" id="rail"></div>' : ''}${items}</div>`;
}

function mainScreen(o) {
  const fixed = 38 + 34 + 40 + 52 + 34 + 12 + 14 + 18 + 4;
  const D = Math.max(200, Math.min(W - 32, H - fixed - 8, 360));
  const rooms = o.rooms || ROOMS;
  const off = o.disabled ? 'dim-all' : '';
  return `<div class="win" style="width:${W}px;height:${H}px">
    ${strip()}
    ${selector2(rooms, o.cur ?? 1, o.group)}
    <div class="dialbox"><div style="display:flex;flex-direction:column;align-items:center">${dial(D, o)}
    <div class="now" style="width:${W}px">${o.nowHtml ?? `<div class="t">${o.title}</div><div class="s">${o.sub}</div>`}</div></div></div>
    <div style="height:12px;flex-shrink:0"></div>
    ${o.transportHtml ?? `<div class="${off}">${transport(o)}</div>`}
    <div style="height:14px;flex-shrink:0"></div>
    <div class="${off}">${fnrow(o)}</div>
    <div style="height:18px;flex-shrink:0"></div>
  </div>`;
}

function pageShell(title, body, foot = '') {
  return `<div class="win" style="width:${W}px;height:${H}px">
    ${strip(`<div class="ptitle caps">${title}</div><div class="key done caps">Done</div>`)}
    <div class="page">${body}</div>
    ${foot ? `<div class="foot">${foot}</div><div style="height:16px;flex-shrink:0"></div>` : ''}
  </div>`;
}

function roomsScreen() {
  const row = (r, o) => `<div class="rrow">
      <div class="thumb"><img src="art/${r.pic}.svg" style="${o.dim ? 'opacity:.55' : ''}"></div>
      <div class="body">
        <div class="nm">${r.name}${o.here ? '<span class="here caps">This room</span>' : ''}</div>
        <div class="st">${o.status}</div>
        <div class="ctl">${fader(o.v, {neutral: r.state !== 'playing'})}<span class="val">${o.v}</span></div>
      </div>
      ${o.anchor ? `<div class="anchor-dot" id="${o.id}k"><i></i></div>` : `<div class="key linkkey ${o.link}" id="${o.id}k">${icon('link', 18)}</div>`}
    </div>`;
  const gthumb = `<div class="gthumb"><img src="art/one-sl.svg" style="width:46px;height:46px;left:14px;top:-4px"><img src="art/playbar.svg" style="width:62px;height:62px;left:-6px;top:4px"></div>`;
  const body = `
    ${sec('Group', '2 rooms')}
    <div class="rrow" style="height:66px">${gthumb}
      <div class="body"><div class="nm">Living Room + Kitchen</div>
        <div class="ctl">${fader(34, {})}<span class="val">34</span></div></div>
      <div style="width:32px;flex-shrink:0"></div></div>
    ${sec('Rooms')}
    <div style="position:relative">
    ${row(ROOMS[2], {id: 'r2', v: 40, status: 'Playing · TV', anchor: true, here: true})}
    ${row(ROOMS[1], {id: 'r1', v: 28, status: 'Playing with Living Room', link: 'on'})}
    ${row(ROOMS[0], {id: 'r0', v: 41, status: 'Paused · Line-In', link: '', dim: true})}
    <div class="bus" id="bus"></div>
    </div>`;
  const foot = `<div class="key caps">Group all</div><div class="key caps">Ungroup all</div><div class="key caps">Pause all</div>`;
  return pageShell('Rooms', body, foot);
}

function soundScreen(o) {
  const room = o.room || 'lr';
  const head = room === 'lr'
    ? `<div class="phead"><div class="pic"><img src="art/playbar.svg"></div><div><div class="nm">Living Room</div><div class="st">Playbar + 2 Play:1</div></div>
         <div class="rv"><div class="v">40</div><div class="l caps">Volume</div></div></div>`
    : `<div class="phead"><div class="pic"><img src="art/five-pair.svg"></div><div><div class="nm">Bedroom</div><div class="st">2 Five + Sub</div></div>
         <div class="rv"><div class="v">41</div><div class="l caps">Volume</div></div></div>`;
  const loud = `<div class="kcol"><div class="kkey">${lampBtn(true)}</div><div class="kv" style="color:var(--ink-2)">On</div><div class="kl caps">Loudness</div></div>`;
  const kcol = (l, v, mn, mx) => `<div class="kcol">${knob('', v, mn, mx, {center: true}).replace('<div class="kl caps"></div>', '').replace('class="knob"', 'class="knob" style="gap:0"')}<div class="kl caps">${l}</div></div>`;
  const tone = room === 'lr'
    ? `${kcol('Bass', 2, -10, 10)}${kcol('Treble', 0, -10, 10)}${loud}`
    : `${kcol('Bass', 0, -10, 10)}${kcol('Treble', 0, -10, 10)}${kcol('Balance', 0, -10, 10).replace('>0<', '>C<')}${loud}`;
  const chan = (pic, name, tag, v, on) => `<div class="chan"><div class="mini"><img src="art/${pic}.svg"></div>
      <div class="mid"><div class="top"><span class="lt">${name}</span><span class="ls">${tag}</span><span class="val">${fmtSigned(v)}</span></div>
        ${fader(v, {min: -15, max: 15, center: true, neutral: !on})}</div>
      ${lampBtn(on)}</div>`;
  const ht = room === 'lr'
    ? `${sec('Home theatre')}
       <div class="lkrow" style="margin-top:4px">${lampKey('Night sound', false)}${lampKey('Speech', true)}</div>
       ${chan('play1', 'Surrounds', 'TV level', 3, true)}`
    : `${sec('Sub')}${chan('sub', 'Sub', 'Level', -2, true)}`;
  const tv = room === 'lr';
  const body = `
    ${head}<div class="fgap"></div>
    ${sec('Tone')}
    <div class="kgrid">${tone}</div>
    <div class="fgap"></div>${ht}<div class="fgap"></div>
    ${sec('Playback')}
    <div class="lrow"><span class="lt">Crossfade</span><span class="ls">${tv ? 'Not available for TV' : 'Not available for Line-In'}</span>${lampBtn(false, {dis: true})}</div>
    <div class="lrow" style="min-height:40px"><div style="flex:0 0 auto;width:58px;display:flex;flex-direction:column"><span class="lt">Sleep</span>${tv ? `<span class="ls" style="color:var(--accent-text);font-weight:600">27:42</span>` : ''}</div>${seg(['Off', '15', '30', '45', '60', '90'], tv ? '30' : 'Off')}</div>
  `;
  return pageShell('Sound', body);
}


function componentsScreen() {
  const cell = (cap, html, w = 'auto') => `<div class="cc" style="width:${w}"><div class="cx">${html}</div><div class="cl">${cap}</div></div>`;
  const k = (cls, label, lamp = '') => `<div class="key ${cls}" style="height:34px;width:78px;border-radius:8px;gap:6px"><div class="lamp ${lamp}"></div><span class="label caps" style="font-size:9.5px;font-weight:600">${label}</span></div>`;
  const dialMini = (st, v, extra = {}) => `<div style="transform:scale(0.5);transform-origin:0 0;width:120px;height:120px">${dial(240, {volume: v, state: st, pics: ['one-sl'], numerals: false, readout: false, ...extra})}</div>`;
  return `<div class="win" style="width:${W}px;height:${H}px;padding:20px 24px;gap:6px">
    <div class="ch caps">Keys</div>
    <div class="crow">${cell('rest', k('', 'Mute'))}${cell('hover', k('hover', 'Mute'))}${cell('pressed', k('pressed', 'Mute'))}${cell('focused', k('focus', 'Mute'))}${cell('lit', k('', 'Mute', 'lit'))}${cell('disabled', k('dis', 'Mute'))}</div>
    <div class="ch caps">Lamps · lamp buttons</div>
    <div class="crow">${cell('playing', '<div class="lamp lit"></div>')}${cell('idle', '<div class="lamp idle"></div>')}${cell('offline', '<div class="lamp dead"></div>')}${cell('off', '<div class="lamp"></div>')}
      ${cell('on', lampBtn(true))}${cell('off', lampBtn(false))}${cell('hover', lampBtn(false).replace('lampbtn', 'lampbtn hover'))}${cell('disabled', lampBtn(false, {dis: true}))}</div>
    <div class="ch caps">Faders</div>
    <div class="crow">${cell('playing', `<div style="width:150px;display:flex">${fader(40)}</div>`)}${cell('paused', `<div style="width:150px;display:flex">${fader(40, {neutral: true})}</div>`)}${cell('dragging', `<div style="width:150px;display:flex" class="drag">${fader(62)}</div>`)}${cell('centre detent', `<div style="width:150px;display:flex">${fader(-4, {min: -15, max: 15, center: true})}</div>`)}</div>
    <div class="ch caps">Knobs · segmented</div>
    <div class="crow" style="align-items:flex-end">${cell('minimum', knob('', -10, -10, 10, {center: true}).replace('<div class="kl caps"></div>', ''))}${cell('centre', knob('', 0, -10, 10, {center: true}).replace('<div class="kl caps"></div>', ''))}${cell('boost', knob('', 6, -10, 10, {center: true}).replace('<div class="kl caps"></div>', ''))}${cell('dragging', `<div class="drag">${knob('', 6, -10, 10, {center: true}).replace('<div class="kl caps"></div>', '')}</div>`)}
      ${cell('segmented', `<div style="width:220px;display:flex">${seg(['Off', '15', '30', '45', '60', '90'], '30')}</div>`)}</div>
    <div class="ch caps">Dial pointer</div>
    <div class="crow" style="align-items:flex-end">${cell('rest', dialMini('playing', 32))}${cell('hover', dialMini('playing', 32, {hover: true}))}${cell('dragging', dialMini('playing', 58, {drag: true}))}${cell('paused', dialMini('paused', 32))}${cell('muted', dialMini('playing', 32, {muted: true}))}</div>
  </div>`;
}
const LR = 2, KI = 1, BR = 0;
const rooms = (over = {}) => ROOMS.map((r, i) => ({...r, ...(over[i] || {})}));

const SCREENS = {
  main: () => mainScreen({volume: 32, state: 'playing', pics: ['one-sl'], title: 'Avril 14th', sub: 'Aphex Twin  ·  Queue', repeat: 'all'}),
  arc: () => mainScreen({volume: 32, state: 'playing', pics: ['one-sl'], arc: true, title: 'Avril 14th', sub: 'Aphex Twin  ·  Queue', repeat: 'all'}),
  ht: () => mainScreen({cur: LR, volume: 40, state: 'playing', pics: ['playbar'], title: 'TV', sub: 'Optical input  ·  Speech on',
                        transport: {prev: false, play: true, next: false}, centerIcon: 'speaker', playModes: false, soundLamp: true, sleep: 28}),
  grouped: () => mainScreen({cur: LR, group: [KI, LR], volume: 34, state: 'playing', pics: ['playbar', 'one-sl'], label: 'Group · 2 rooms',
                        title: 'TV', sub: 'Living Room + Kitchen  ·  Optical input', transport: {prev: false, play: true, next: false}, centerIcon: 'speaker', playModes: false, grouped: 2}),
  paused: () => mainScreen({cur: BR, volume: 41, state: 'paused', pics: ['five-pair'], title: 'Line-In', sub: 'Paused',
                        transport: {prev: false, play: true, next: false}, playModes: false}),
  muted: () => mainScreen({volume: 32, state: 'playing', muted: true, pics: ['one-sl'], label: 'Muted', title: 'Avril 14th', sub: 'Aphex Twin  ·  Queue', repeat: 'all'}),
  offline: () => mainScreen({rooms: rooms({[KI]: {state: 'dead'}}), cur: KI, volume: 0, state: 'dead', pics: ['one-sl'], readoutText: '–', label: 'Offline',
                        title: 'Kitchen isn’t responding', sub: 'Trying again…', disabled: true}),
  discover: () => mainScreen({rooms: [], state: 'search', sweep: 14, readout: false, disabled: true,
                        center: `<div class="msg" style="top:44%"><div class="t">Looking for speakers</div></div>`, title: '', sub: ''}),
  none: () => mainScreen({rooms: [], state: 'none', readout: false, disabled: true, pics: ['generic'],
                        title: 'No speakers found', sub: 'Is this Mac on the same network as your speakers?',
                        transportHtml: `<div style="height:52px;display:flex;align-items:center;justify-content:center"><div class="key caps" style="height:34px;padding:0 18px;border-radius:8px;font-size:9.5px;font-weight:600;gap:7px">${icon('refresh', 14)}Try again</div></div>`}),
  many: () => mainScreen({rooms: [
      {name: 'Bathroom', state: 'idle'}, {name: 'Bedroom', state: 'paused'}, {name: 'Kitchen', state: 'playing'},
      {name: 'Living Room', state: 'playing'}, {name: 'Office', state: 'idle'}, {name: 'Patio', state: 'dead'}],
      cur: 3, volume: 40, state: 'playing', pics: ['playbar'], title: 'TV', sub: 'Optical input', transport: {prev: false, play: true, next: false}, centerIcon: 'speaker', playModes: false}),
  rooms: roomsScreen,
  components: componentsScreen,
  sound: () => soundScreen({room: 'lr'}),
  soundbed: () => soundScreen({room: 'br'}),
};

document.body.className = THEME;
document.body.innerHTML = (SCREENS[SCREEN] || SCREENS.main)();

// post-layout: group bracket in the selector and the link bus in Rooms
const rail = document.getElementById('rail');
if (rail) {
  const sel = document.getElementById('sel').getBoundingClientRect();
  const g = [1, 2].map(i => document.querySelector('#room' + i + ' .lamp').getBoundingClientRect());
  rail.style.left = (g[0].left + g[0].width / 2 - sel.left) + 'px';
  rail.style.width = (g[1].left - g[0].left) + 'px';
  rail.style.top = (g[0].top + g[0].height / 2 - sel.top - 0.5) + 'px';
}
const bus = document.getElementById('bus');
if (bus) {
  const par = bus.parentElement.getBoundingClientRect();
  const a = document.getElementById('r2k').getBoundingClientRect(), b = document.getElementById('r1k').getBoundingClientRect();
  bus.style.left = (a.left + a.width / 2 - par.left - 0.75) + 'px';
  bus.style.top = (a.bottom - par.top) + 'px';
  bus.style.height = (b.top - a.bottom) + 'px';
}
