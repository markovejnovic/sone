#!/usr/bin/env python3
"""Builds the Portrait mockups: one HTML page per screen, then a 2x PNG of each via headless Chrome.

    python3 docs/design/portrait/src/build.py            # all screens
    python3 docs/design/portrait/src/build.py main-light # one screen (prefix match)

Every metric here is the spec (spec.md); change both together.
"""
import json
import pathlib
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent                       # docs/design/portrait
ART = ROOT.parent.parent / "research" / "art" / "render"
HTML = ROOT / "html"
PNG = ROOT / "png"
CHROME = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
LAYOUT = json.loads((ART / "layout.json").read_text())

# ---------------------------------------------------------------------------------------------
# Tokens
# ---------------------------------------------------------------------------------------------
# Papers: one seamless backdrop per room. top/bottom are the two gradient stops of the window
# background; ink is the text and fill colour on that paper; swatch is the dot in the room strip.
PAPERS = {
    "fjord":    dict(light=dict(top="#C3CED7", bot="#D9E1E7", ink="#17212A", swatch="#9FB2C2"),
                     dark=dict(top="#1B2631", bot="#121A21", ink="#E4ECF2", swatch="#4F6779", glow="#8FB2CF")),
    "sage":     dict(light=dict(top="#C6D0C1", bot="#DCE3D8", ink="#18211A", swatch="#A3B49C"),
                     dark=dict(top="#1B261E", bot="#121A14", ink="#E3ECDF", swatch="#566B58", glow="#9DC2A0")),
    "clay":     dict(light=dict(top="#D7C8C2", bot="#E8DDD8", ink="#2A1C18", swatch="#C2A49A"),
                     dark=dict(top="#2A1F1C", bot="#1B1412", ink="#F1E5E0", swatch="#7A5A51", glow="#D9A898")),
    "heather":  dict(light=dict(top="#CEC9D8", bot="#E1DEE8", ink="#201B2A", swatch="#ACA3BE"),
                     dark=dict(top="#241F2E", bot="#17141E", ink="#EAE5F1", swatch="#63587A", glow="#B6A6D6")),
    "lagoon":   dict(light=dict(top="#C1D4D2", bot="#D8E6E4", ink="#132220", swatch="#97B8B4"),
                     dark=dict(top="#172826", bot="#0F1A19", ink="#E0EEEC", swatch="#4A706B", glow="#8CC7BF")),
    "graphite": dict(light=dict(top="#CFCFCD", bot="#E2E2E0", ink="#1D1D1C", swatch="#AEAEAB"),
                     dark=dict(top="#232324", bot="#161617", ink="#ECECEA", swatch="#5E5E5F", glow="#BDBDBD")),
}
PAPER_ORDER = ["fjord", "sage", "clay", "heather", "lagoon", "graphite"]

ROOMS = {   # alphabetical order assigns papers 0, 1, 2
    "Bedroom":     dict(paper="fjord", art="five-pair"),
    "Kitchen":     dict(paper="sage", art="one-sl"),
    "Living Room": dict(paper="clay", art="playbar"),
}
ROOM_ORDER = ["Bedroom", "Kitchen", "Living Room"]

FONT = '"SF Pro Rounded", ui-rounded, -apple-system, system-ui, sans-serif'

# ---------------------------------------------------------------------------------------------
# Icons: 24x24, drawn in currentColor. Shipped as one-colour SVGs for gpui's svg() element.
# ---------------------------------------------------------------------------------------------
ICONS = {
    "play": '<path d="M8.2 5.3v13.4c0 .8.9 1.3 1.6.9l10.6-6.7c.6-.4.6-1.4 0-1.8L9.8 4.4c-.7-.4-1.6.1-1.6.9z" fill="currentColor"/>',
    "pause": '<rect x="6.2" y="4.8" width="4.1" height="14.4" rx="1.6" fill="currentColor"/>'
             '<rect x="13.7" y="4.8" width="4.1" height="14.4" rx="1.6" fill="currentColor"/>',
    "next": '<path d="M4.6 6.4v11.2c0 .8.9 1.3 1.6.8l8.4-5.6c.6-.4.6-1.2 0-1.6L6.2 5.6c-.7-.5-1.6 0-1.6.8z" fill="currentColor"/>'
            '<rect x="16.6" y="5.4" width="2.8" height="13.2" rx="1.4" fill="currentColor"/>',
    "prev": '<path d="M19.4 6.4v11.2c0 .8-.9 1.3-1.6.8l-8.4-5.6c-.6-.4-.6-1.2 0-1.6l8.4-5.6c.7-.5 1.6 0 1.6.8z" fill="currentColor"/>'
            '<rect x="4.6" y="5.4" width="2.8" height="13.2" rx="1.4" fill="currentColor"/>',
    "speaker": '<path d="M3.5 10.1v3.8c0 .6.5 1.1 1.1 1.1h2.6l4.2 3.6c.6.5 1.6.1 1.6-.7V6.1c0-.8-1-1.2-1.6-.7L7.2 9H4.6c-.6 0-1.1.5-1.1 1.1z" fill="currentColor"/>'
               '<path d="M16 9.2a4 4 0 0 1 0 5.6M18.6 6.6a7.6 7.6 0 0 1 0 10.8" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"/>',
    "muted": '<path d="M3.5 10.1v3.8c0 .6.5 1.1 1.1 1.1h2.6l4.2 3.6c.6.5 1.6.1 1.6-.7V6.1c0-.8-1-1.2-1.6-.7L7.2 9H4.6c-.6 0-1.1.5-1.1 1.1z" fill="currentColor"/>'
             '<path d="M16 9.5l5 5M21 9.5l-5 5" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"/>',
    "sliders": '<path d="M4 8h8.5M17.5 8H20M4 16h2.5M11.5 16H20" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"/>'
               '<circle cx="15" cy="8" r="2.4" fill="none" stroke="currentColor" stroke-width="1.9"/>'
               '<circle cx="9" cy="16" r="2.4" fill="none" stroke="currentColor" stroke-width="1.9"/>',
    "check": '<path d="M7 12.4l3.3 3.3L17 9" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/>',
    "plus": '<path d="M12 7v10M7 12h10" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>',
    "chev-down": '<path d="M7 10l5 5 5-5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>',
    "refresh": '<path d="M18.5 12a6.5 6.5 0 1 1-1.9-4.6M18.6 4.8v3.4h-3.4" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/>',
    "moon": '<path d="M19.2 14.6A7.6 7.6 0 0 1 9.4 4.8a7.6 7.6 0 1 0 9.8 9.8z" fill="currentColor"/>',
    "stop": '<rect x="6" y="6" width="12" height="12" rx="2.6" fill="currentColor"/>',
    "pause-all": '<rect x="7" y="6" width="3.4" height="12" rx="1.3" fill="currentColor"/><rect x="13.6" y="6" width="3.4" height="12" rx="1.3" fill="currentColor"/>',
}


def icon(name, size=20, cls=""):
    return (f'<svg class="ic {cls}" width="{size}" height="{size}" viewBox="0 0 24 24" '
            f'aria-hidden="true">{ICONS[name]}</svg>')


def art(name):
    return f"../../../research/art/render/{name}.svg"


# ---------------------------------------------------------------------------------------------
# CSS
# ---------------------------------------------------------------------------------------------
def css(theme, paper):
    p = PAPERS[paper][theme]
    dark = theme == "dark"
    ink = p["ink"]
    return f"""
:root {{
  --top: {p['top']}; --bot: {p['bot']}; --ink: {ink};
  --ink2: color-mix(in srgb, {ink} {64 if dark else 76}%, transparent);
  --ink3: color-mix(in srgb, {ink} {46 if dark else 58}%, transparent);
  --ink4: color-mix(in srgb, {ink} {22 if dark else 24}%, transparent);
  --track: {'rgba(255,255,255,0.075)' if dark else f'color-mix(in srgb, {ink} 8%, transparent)'};
  --plate: {'rgba(255,255,255,0.05)' if dark else 'rgba(255,255,255,0.34)'};
  --track-hover: {'rgba(255,255,255,0.11)' if dark else f'color-mix(in srgb, {ink} 12%, transparent)'};
  --fill: {f'color-mix(in srgb, {ink} 86%, {p["top"]})' if dark else '#FCFCFB'};
  --on-fill: {p['top'] if dark else ink};
  --solid: {ink};
  --on-solid: {p['top'] if dark else p['bot']};
  --hair: color-mix(in srgb, {ink} {12 if dark else 11}%, transparent);
  --glow: {(p.get('glow') or '#fff')};
  --glow-a: {0.34 if dark else 0.85};
  --swatch: {p['swatch']};
  --font: {FONT};
}}
* {{ box-sizing: border-box; margin: 0; padding: 0; }}
html, body {{ width: 100%; height: 100%; overflow: hidden; }}
body {{ font-family: var(--font); color: var(--ink); -webkit-font-smoothing: antialiased;
       font-feature-settings: "tnum" 0; }}
.win {{ position: relative; overflow: hidden; background: linear-gradient(180deg, var(--top), var(--bot)); }}
.tl {{ position: absolute; top: 15px; left: 15px; display: flex; gap: 8px; z-index: 5; }}
.tl i {{ display: block; width: 12px; height: 12px; border-radius: 50%; box-shadow: inset 0 0 0 0.5px rgba(0,0,0,.18); }}
.tl i:nth-child(1) {{ background: #FF5F57; }} .tl i:nth-child(2) {{ background: #FEBC2E; }} .tl i:nth-child(3) {{ background: #28C840; }}
.tl.inactive i {{ background: {'#4a4a4c' if dark else '#cfcfcf'}; }}
.ic {{ display: block; flex: none; }}

/* titlebar strip ------------------------------------------------------------------------ */
.bar {{ position: absolute; top: 0; left: 0; right: 0; height: 44px; z-index: 4; }}
.iconbtn {{ position: absolute; width: 28px; height: 28px; border-radius: 14px; display: grid; place-items: center; color: var(--ink2); }}
.sleep {{ position: absolute; left: 50%; transform: translateX(-50%); top: 10px; height: 22px; padding: 0 9px 0 7px; border-radius: 11px;
          display: flex; align-items: center; gap: 5px; font-size: 11.5px; font-weight: 600; color: var(--ink2); background: var(--track);
          font-feature-settings: "tnum" 1; white-space: nowrap; }}
.iconbtn.hover {{ background: var(--track); color: var(--ink); }}

/* hero ------------------------------------------------------------------------------------ */
.hero {{ position: absolute; left: 0; right: 0; }}
.hero img {{ position: absolute; }}
.light {{ position: absolute; border-radius: 50%; background: var(--glow); opacity: var(--glow-a);
          filter: blur({38 if dark else 34}px); }}
.paused img.main {{ opacity: .55; }}
.offline img {{ filter: grayscale(1); opacity: .28; }}
.member {{ opacity: .92; }}

/* caption ------------------------------------------------------------------------------- */
.cap {{ position: absolute; left: 24px; right: 24px; text-align: center; }}
.room {{ font-size: 24px; line-height: 30px; font-weight: 600; letter-spacing: -0.2px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }}
.now {{ margin-top: 3px; font-size: 13px; line-height: 18px; font-weight: 500; color: var(--ink2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }}
.now b {{ font-weight: 500; color: var(--ink3); }}
.with {{ margin-top: 3px; font-size: 12px; line-height: 16px; font-weight: 500; color: var(--ink3); display: flex; justify-content: center; align-items: center; gap: 5px; }}

/* volume rail ---------------------------------------------------------------------------- */
.rail {{ position: absolute; left: 24px; right: 24px; border-radius: 999px; background: var(--track); }}
.rail .fill {{ position: absolute; top: 0; bottom: 0; left: 0; border-radius: 999px; background: var(--fill);
               box-shadow: 0 1px 2px rgba(0,0,0,{0.25 if dark else 0.06}), 0 4px 14px -6px rgba(0,0,0,{0.4 if dark else 0.10}); }}
.rail.muted .fill, .rail.dis .fill {{ background: var(--ink4); box-shadow: none; }}
.rail.dis .val {{ color: var(--ink3) !important; }} .rail.dis .lead {{ color: var(--ink3) !important; }}
.discs {{ display: inline-flex; margin-right: 2px; }}
.disc {{ width: 20px; height: 20px; border-radius: 10px; position: relative; overflow: hidden; box-shadow: 0 0 0 1.5px var(--bot), inset 0 0 0 1px var(--hair); }}
.disc + .disc {{ margin-left: -6px; }}
.disc img {{ position: absolute; }}
.mrow {{ flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 5px; padding: 6px 0 8px; }}
.mrow .top {{ display: flex; align-items: baseline; justify-content: space-between; font-size: 13px; font-weight: 500; }}
.mrow .top small {{ font-size: 11.5px; color: var(--ink3); margin-left: 6px; }}
.mrow .top .n {{ font-weight: 600; color: var(--ink2); font-feature-settings: "tnum" 1; }}
.mrow .mini {{ flex: none; }}
.rail .lead {{ position: absolute; top: 0; bottom: 0; display: grid; place-items: center; }}
.rail .val {{ position: absolute; top: 0; bottom: 0; right: 20px; display: flex; align-items: center; gap: 6px;
              font-size: 17px; font-weight: 600; font-feature-settings: "tnum" 1; letter-spacing: -0.2px; }}
.rail .val small {{ font-size: 12px; font-weight: 500; color: var(--ink3); letter-spacing: 0; }}
.rail.focus {{ box-shadow: 0 0 0 2px var(--top), 0 0 0 4px var(--ink3); }}

/* transport ------------------------------------------------------------------------------ */
.trans {{ position: absolute; left: 0; right: 0; display: flex; justify-content: center; align-items: center; gap: 28px; }}
.tbtn {{ width: 44px; height: 44px; border-radius: 22px; display: grid; place-items: center; color: var(--ink); }}
.tbtn.off {{ color: var(--ink4); }}
.play {{ width: 60px; height: 60px; border-radius: 30px; background: var(--solid); color: var(--on-solid); display: grid; place-items: center;
         box-shadow: 0 6px 16px -6px color-mix(in srgb, {ink} {50 if dark else 38}%, transparent); }}
.play.off {{ background: var(--track); color: var(--ink3); box-shadow: none; }}

/* room strip ----------------------------------------------------------------------------- */
.strip {{ position: absolute; left: 12px; right: 12px; height: 26px; display: flex; justify-content: center; align-items: center; gap: 4px; }}
.chip {{ height: 26px; padding: 0 9px; border-radius: 13px; display: flex; align-items: center; gap: 6px;
         font-size: 12px; font-weight: 500; color: var(--ink3); white-space: nowrap; }}
.chip .sw {{ width: 8px; height: 8px; border-radius: 4px; background: transparent !important; box-shadow: inset 0 0 0 1.5px var(--swc); }}
.chip.cur {{ color: var(--ink); font-weight: 600; background: var(--track); }}
.chip.lit .sw {{ background: var(--swc) !important; box-shadow: inset 0 0 0 1px var(--hair); }}
.together {{ display: flex; align-items: center; border-radius: 13px; box-shadow: inset 0 0 0 1px var(--hair); }}
.dots {{ display: flex; gap: 8px; align-items: center; }}
.dots i {{ display: block; width: 7px; height: 7px; border-radius: 4px; background: var(--ink4); }}
.dots i.cur {{ width: 18px; background: var(--ink); }}

/* back view ------------------------------------------------------------------------------ */
.back {{ position: absolute; inset: 0; }}
.bhead {{ position: absolute; top: 0; left: 0; right: 0; height: 52px; display: flex; align-items: center; justify-content: center; z-index: 3;
          background: linear-gradient(180deg, var(--top) 70%, color-mix(in srgb, var(--top) 0%, transparent)); }}
.bhead .t {{ font-size: 13px; font-weight: 600; margin-top: -8px; display: flex; align-items: center; gap: 7px; }}
.bhead .t .sw {{ width: 8px; height: 8px; border-radius: 4px; background: var(--swatch); box-shadow: inset 0 0 0 1px var(--hair); }}
.done {{ position: absolute; right: 12px; top: 8px; height: 26px; padding: 0 12px; border-radius: 13px; background: var(--track);
         font-size: 12px; font-weight: 600; display: flex; align-items: center; }}
.scroll {{ position: absolute; left: 0; right: 0; bottom: 0; overflow: hidden; }}
.inner {{ position: absolute; left: 20px; right: 20px; }}
.sec {{ margin-bottom: 22px; }}
.sec h2 {{ font-size: 15px; line-height: 20px; font-weight: 600; margin: 0 4px 8px; display: flex; justify-content: space-between; align-items: baseline; }}
.sec h2 span {{ font-size: 12px; font-weight: 500; color: var(--ink3); }}
.plate {{ border-radius: 14px; background: var(--plate); padding: 4px 12px; }}
.row {{ min-height: 44px; display: flex; align-items: center; gap: 10px; }}
.row + .row {{ box-shadow: inset 0 1px 0 var(--hair); }}
.row .lab {{ flex: 1; min-width: 0; font-size: 13px; font-weight: 500; line-height: 17px; }}
.row .lab small {{ display: block; font-size: 11.5px; font-weight: 500; color: var(--ink3); line-height: 15px; margin-top: 1px; }}
.row .num {{ width: 34px; text-align: right; font-size: 13px; font-weight: 600; font-feature-settings: "tnum" 1; color: var(--ink2); }}
.row .pic {{ width: 40px; height: 40px; flex: none; position: relative; }}
.row .pic img {{ position: absolute; inset: -4px; width: 48px; height: 48px; }}
.row.dim .pic img {{ opacity: .55; }}
.sw2 {{ width: 40px; height: 24px; border-radius: 12px; background: color-mix(in srgb, {ink} {16 if dark else 18}%, transparent); position: relative; flex: none; }}
.sw2::after {{ content: ""; position: absolute; top: 2px; left: 2px; width: 20px; height: 20px; border-radius: 10px;
               background: {f'color-mix(in srgb, {ink} 58%, {p["top"]})' if dark else '#fff'}; box-shadow: 0 1px 3px rgba(0,0,0,.22); }}
.sw2.on {{ background: var(--solid); }}
.sw2.on::after {{ left: 18px; background: {p['top'] if dark else '#fff'}; }}
.sw2.dis {{ opacity: .4; }}
.mini {{ position: relative; height: 24px; border-radius: 12px; background: var(--track); flex: 1; }}
.mini .fill {{ position: absolute; top: 0; bottom: 0; border-radius: 12px; background: var(--fill); box-shadow: 0 1px 2px rgba(0,0,0,{0.25 if dark else 0.08}); }}
.mini .tick {{ position: absolute; top: 7px; bottom: 7px; width: 2px; margin-left: -1px; border-radius: 1px; background: var(--ink4); }}
.seg {{ display: flex; padding: 2px; border-radius: 10px; background: var(--track); flex: none; }}
.seg i {{ font-style: normal; height: 24px; min-width: 34px; padding: 0 8px; border-radius: 8px; display: grid; place-items: center;
          font-size: 12px; font-weight: 600; color: var(--ink2); font-feature-settings: "tnum" 1; }}
.seg i.on {{ background: var(--fill); color: var(--on-fill); box-shadow: 0 1px 2px rgba(0,0,0,{0.3 if dark else 0.08}); }}
.seg.wide {{ flex: 1; }} .seg.wide i {{ flex: 1; min-width: 0; padding: 0; }}
.check {{ width: 26px; height: 26px; border-radius: 13px; display: grid; place-items: center; flex: none; box-shadow: inset 0 0 0 1.5px var(--ink4); color: transparent; }}
.check.on {{ background: var(--solid); color: var(--on-solid); box-shadow: none; }}
.acts {{ display: flex; gap: 8px; margin-top: 10px; }}
.act {{ flex: 1; height: 32px; border-radius: 16px; background: var(--track); display: flex; align-items: center; justify-content: center; gap: 5px;
        font-size: 12px; font-weight: 600; color: var(--ink); white-space: nowrap; }}
.act.dis {{ color: var(--ink4); }}
.note {{ font-size: 12px; line-height: 16px; font-weight: 500; color: var(--ink3); padding: 10px 0; }}
.fade-b {{ position: absolute; left: 0; right: 0; bottom: 0; height: 28px; background: linear-gradient(180deg, transparent, var(--bot)); z-index: 2; }}
.sbar {{ position: absolute; right: 3px; width: 4px; border-radius: 2px; background: var(--ink4); z-index: 3; }}

/* empty states ----------------------------------------------------------------------------- */
.msg {{ position: absolute; left: 28px; right: 28px; text-align: center; }}
.msg h1 {{ font-size: 20px; line-height: 26px; font-weight: 600; }}
.msg p {{ margin-top: 6px; font-size: 13px; line-height: 18px; font-weight: 500; color: var(--ink2); }}
.btn {{ display: inline-flex; align-items: center; gap: 6px; height: 34px; padding: 0 16px; border-radius: 17px; background: var(--solid); color: var(--on-solid);
        font-size: 13px; font-weight: 600; margin-top: 18px; }}
.hint {{ font-size: 11.5px; color: var(--ink3); font-weight: 500; margin-top: 10px; }}
.kbd {{ display: inline-block; min-width: 18px; padding: 0 5px; height: 18px; line-height: 18px; border-radius: 5px; background: var(--track); font-size: 11px; font-weight: 600; color: var(--ink2); text-align: center; }}
.keys {{ position: absolute; inset: 0; padding: 50px 20px 0; }}
.kh {{ font-size: 15px; font-weight: 600; margin: 0 4px 12px; }}
.kg {{ display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }}
.kc {{ border-radius: 14px; background: var(--plate); padding: 10px 10px 9px; display: flex; flex-direction: column; gap: 7px; }}
.caps {{ display: flex; gap: 4px; }}
.cap1 {{ display: inline-grid; place-items: center; min-width: 26px; height: 26px; padding: 0 7px; border-radius: 7px; background: var(--fill); color: var(--on-fill);
         font-size: 12px; font-weight: 600; box-shadow: 0 1px 0 color-mix(in srgb, {ink} 22%, transparent), 0 1px 2px rgba(0,0,0,{0.3 if dark else 0.08}); }}
.cap1.sm {{ min-width: 20px; height: 20px; padding: 0 5px; border-radius: 5px; font-size: 11px; vertical-align: middle; }}
.kl {{ font-size: 12px; font-weight: 500; color: var(--ink2); line-height: 15px; }}
.kf {{ font-size: 12px; font-weight: 500; color: var(--ink3); text-align: center; margin-top: 14px; }}
.comp {{ position: absolute; inset: 0; padding: 18px 20px; display: flex; flex-direction: column; gap: 9px; }}
.cl {{ font-size: 11.5px; font-weight: 600; color: var(--ink3); margin-top: 8px; }}
.crow {{ display: flex; align-items: center; gap: 14px; }}
.rail.hover {{ background: var(--track-hover); }}
.rail.drag .fill {{ box-shadow: 0 1px 2px rgba(0,0,0,{0.3 if dark else 0.08}), 0 8px 22px -8px rgba(0,0,0,{0.55 if dark else 0.22}); }}
.play.hover {{ background: color-mix(in srgb, var(--solid) 86%, var(--bot)); }}
.play.pressed {{ background: color-mix(in srgb, var(--solid) 70%, var(--bot)); box-shadow: none; }}
.play.focus {{ box-shadow: 0 0 0 2px var(--bot), 0 0 0 4px var(--ink2); }}
.tbtn.hover {{ background: var(--track); }}
.chip.hov {{ background: color-mix(in srgb, var(--track) 55%, transparent); color: var(--ink2); }}
.sw2.focus {{ box-shadow: 0 0 0 2px var(--bot), 0 0 0 4px var(--ink2); }}
.sw2.focus::after {{ left: 18px; background: {p['top'] if dark else '#fff'}; }}
.toast {{ position: absolute; left: 50%; transform: translateX(-50%); height: 28px; padding: 0 12px; border-radius: 14px; background: var(--solid); color: var(--on-solid);
          font-size: 12px; font-weight: 600; display: flex; align-items: center; gap: 6px; white-space: nowrap; z-index: 6; }}
"""


# ---------------------------------------------------------------------------------------------
# Layout metrics (spec §2)
# ---------------------------------------------------------------------------------------------
def metrics(W, H, lines=2):
    """Vertical rhythm of the front. Compact below 520 pt tall. The caption is anchored to the rail and
    grows upwards (into the hero) when a third line (grouping) is shown."""
    compact = H < 520
    m = dict(bar=44, cap=30 + 3 + 18 + (26 if lines == 3 else 0), gap1=14 if compact else 18, rail=48 if compact else 56, gap2=16 if compact else 22,
             trans=52 if compact else 60, gap3=12 if compact else 18, strip=26, bottom=14 if compact else 18,
             play=52 if compact else 60)
    fixed = m["bar"] + m["cap"] + m["gap1"] + m["rail"] + m["gap2"] + m["trans"] + m["gap3"] + m["strip"] + m["bottom"]
    m["hero"] = H - fixed
    y = m["bar"]
    m["hero_y"] = y; y += m["hero"]
    m["cap_y"] = y; y += m["cap"] + m["gap1"]
    m["rail_y"] = y; y += m["rail"] + m["gap2"]
    m["trans_y"] = y; y += m["trans"] + m["gap3"]
    m["strip_y"] = y
    return m


def place(name, W, hero_h, baseline_pad=16, wfrac=0.74, hfrac=0.74, smax=2.2):
    """Fit a drawing's bounds into the hero and stand it on the floor line. Returns geometry in pt."""
    x1, y1, x2, y2 = LAYOUT[name]["bounds"]
    bw, bh = x2 - x1, y2 - y1
    s = min(W * wfrac / bw, hero_h * hfrac / bh, smax)
    size = 160 * s
    base = hero_h - baseline_pad
    left = W / 2 - (x1 + bw / 2) * s
    top = base - y2 * s
    return dict(s=s, size=size, left=left, top=top, w=bw * s, h=bh * s, cx=W / 2, cy=base - bh * s / 2, base=base)


# ---------------------------------------------------------------------------------------------
# Components
# ---------------------------------------------------------------------------------------------
def traffic(inactive=False):
    return f'<div class="tl{" inactive" if inactive else ""}"><i></i><i></i><i></i></div>'


def hero(room, W, m, state="playing", members=(), volume=40):
    g = place(ROOMS[room]["art"], W, m["hero"])
    parts = []
    cls = {"playing": "", "paused": "paused", "offline": "offline"}[state]
    if state == "playing":
        # Key light: an ellipse behind the drawing, blurred (gpui: BoxShadow blur on a rounded_full div).
        lw, lh = g["w"] * 1.05 + 36, g["h"] * 1.05 + 40
        a = 0.55 + 0.45 * volume / 100
        parts.append(f'<div class="light" style="left:{g["cx"]-lw/2:.1f}px;top:{g["cy"]-lh/2:.1f}px;width:{lw:.1f}px;height:{lh:.1f}px;'
                     f'opacity:calc(var(--glow-a) * {a:.2f})"></div>')
    # Members of the group stand behind, smaller, on a higher floor line.
    if members:
        n = len(members)
        for i, mem in enumerate(members):
            mg = place(ROOMS[mem]["art"], W * 0.42, m["hero"] * 0.5, baseline_pad=0)
            side = -1 if (i % 2 == 0) else 1
            gap = g["w"] / 2 + mg["w"] * 0.05
            cx = W / 2 + side * gap
            cx = max(mg["w"] / 2 + 14, min(W - mg["w"] / 2 - 14, cx))
            base = g["base"] - 30
            x1, y1, x2, y2 = LAYOUT[ROOMS[mem]["art"]]["bounds"]
            left = cx - (x1 + (x2 - x1) / 2) * mg["s"]
            top = base - y2 * mg["s"]
            parts.append(f'<img class="member" src="{art(ROOMS[mem]["art"])}" style="left:{left:.1f}px;top:{top:.1f}px;width:{mg["size"]:.1f}px;height:{mg["size"]:.1f}px">')
    parts.append(f'<img class="main" src="{art(ROOMS[room]["art"])}" style="left:{g["left"]:.1f}px;top:{g["top"]:.1f}px;width:{g["size"]:.1f}px;height:{g["size"]:.1f}px">')
    return f'<div class="hero {cls}" style="top:{m["hero_y"]}px;height:{m["hero"]}px">{"".join(parts)}</div>'


def disc(room, theme):
    p = PAPERS[ROOMS[room]["paper"]][theme]
    a = ROOMS[room]["art"]
    x1, y1, x2, y2 = LAYOUT[a]["bounds"]
    s = min(15 / (x2 - x1), 14 / (y2 - y1))
    size = 160 * s
    left = 10 - (x1 + (x2 - x1) / 2) * s
    top = 10 - (y1 + (y2 - y1) / 2) * s
    return (f'<span class="disc" style="background:{p["bot"] if theme == "light" else p["swatch"]}">'
            f'<img src="{art(a)}" style="left:{left:.1f}px;top:{top:.1f}px;width:{size:.1f}px;height:{size:.1f}px"></span>')


def caption(room, m, now, now2=None, with_=None, theme="light"):
    w = ""
    if with_:
        names = " and ".join(with_)
        w = f'<div class="with" style="margin-top:6px">Playing with <span class="discs">{"".join(disc(r, theme) for r in with_)}</span>{names}</div>'
    second = f' <b>by</b> {now2}' if now2 else ""
    return (f'<div class="cap" style="top:{m["cap_y"]}px"><div class="room">{room}</div>'
            f'<div class="now">{now}{second}</div>{w}</div>')


def rail(W, m, vol, muted=False, label=None, focus=False, dis=False):
    h = m["rail"]
    inner = W - 48
    fw = h + (inner - h) * vol / 100
    lead_w = h
    lead_on_fill = True  # the fill is never narrower than the lead glyph's circle
    ic = icon("muted" if muted else "speaker", 22)
    lead_color = "var(--on-fill)" if (lead_on_fill and not muted) else "var(--ink2)"
    val_on_fill = fw > inner - 60
    val_color = "var(--on-fill)" if val_on_fill else "var(--ink)"
    lab = f'<small>{label}</small>' if label else ""
    shown = "Muted" if muted else str(vol)
    vstyle = 'font-size:13px;font-weight:600;color:var(--ink2)' if muted else f"color:{val_color}"
    return (f'<div class="rail{" muted" if muted else ""}{" focus" if focus else ""}{" dis" if dis else ""}" style="top:{m["rail_y"]}px;height:{h}px">'
            f'<div class="fill" style="width:{fw:.1f}px"></div>'
            f'<div class="lead" style="left:0;width:{lead_w}px;color:{lead_color}">{ic}</div>'
            f'<div class="val" style="{vstyle}">{lab}{shown}</div></div>')


def transport(m, playing=True, prev=True, nxt=True, center="pausePlay", center_off=False):
    ps = m["play"]
    g = "pause" if playing else "play"
    if center == "mute":
        g = "muted"
    elif center == "stop" and playing:
        g = "stop"
    return (f'<div class="trans" style="top:{m["trans_y"]}px;height:{m["trans"]}px">'
            f'<div class="tbtn{"" if prev else " off"}">{icon("prev", 24)}</div>'
            f'<div class="play{" off" if center_off else ""}" style="width:{ps}px;height:{ps}px;border-radius:{ps/2}px">{icon(g, 26 if ps>55 else 24)}</div>'
            f'<div class="tbtn{"" if nxt else " off"}">{icon("next", 24)}</div></div>')


def strip(m, cur, theme, playing=(), groups=(), mode="names"):
    if mode == "dots":
        dots = "".join(f'<i class="{"cur" if r == cur else ""}"></i>' for r in ROOM_ORDER)
        return f'<div class="strip" style="top:{m["strip_y"]}px"><div class="dots">{dots}</div></div>'
    def chip(r):
        sw = PAPERS[ROOMS[r]["paper"]][theme]["swatch"]
        cls = "chip" + (" cur" if r == cur else "") + (" lit" if r in playing else "")
        return f'<div class="{cls}"><span class="sw" style="--swc:{sw}"></span>{r}</div>'
    order, out = [], []
    grouped = {r for g in groups for r in g}
    seen = set()
    for r in ROOM_ORDER:
        if r in seen:
            continue
        g = next((g for g in groups if r in g), None)
        if g:
            out.append('<div class="together">' + "".join(chip(x) for x in g) + "</div>")
            seen.update(g)
        else:
            out.append(chip(r))
            seen.add(r)
    return f'<div class="strip" style="top:{m["strip_y"]}px">{"".join(out)}</div>'


def settings_btn(W, hover=False, sleep=None):
    sl = (f'<div class="sleep">{icon("moon", 12)}{sleep}</div>' if sleep else "")
    return f'<div class="bar">{sl}<div class="iconbtn{" hover" if hover else ""}" style="right:12px;top:8px">{icon("sliders", 18)}</div></div>'


# ---------------------------------------------------------------------------------------------
# Screens
# ---------------------------------------------------------------------------------------------
def front(W, H, theme, room, *, state="playing", now="", now2=None, vol=40, muted=False, members=(), with_=None,
          trans=None, strip_kw=None, focus=False, toast=None, label=None, sleep=None):
    m = metrics(W, H, lines=3 if with_ else 2)
    t = trans or {}
    body = [traffic(), settings_btn(W, sleep=sleep),
            hero(room, W, m, state=state, members=members, volume=vol),
            caption(room, m, now, now2, with_, theme),
            rail(W, m, vol, muted=muted, label=label, focus=focus, dis=(state == 'offline')),
            transport(m, playing=(state == "playing"), **t),
            strip(m, room, theme, **(strip_kw or {}))]
    if toast:
        body.append(f'<div class="toast" style="top:{m["hero_y"] + 6}px">{toast}</div>')
    return "".join(body)


def back(W, H, theme, room, sections, scroll=0, content_h=900):
    view_h = H - 52
    bar_h = max(28, view_h * view_h / content_h)
    bar_top = 52 + (view_h - bar_h) * (scroll / max(1, content_h - view_h))
    return (traffic() +
            f'<div class="bhead"><div class="t"><span class="sw"></span>{room}</div><div class="done">Done</div></div>'
            f'<div class="scroll" style="top:44px"><div class="inner" style="top:{10 - scroll}px">{"".join(sections)}</div></div>'
            f'<div class="fade-b"></div><div class="sbar" style="top:{bar_top:.0f}px;height:{bar_h:.0f}px"></div>')


def bipolar(v, lo, hi, w_hint=None):
    """Mini rail whose fill runs from the centre detent to the value (spec §4.3)."""
    t = (v - lo) / (hi - lo)
    c = 0.5
    a, b = min(c, t), max(c, t)
    # fill is a pill at least 24 wide: from a*(W-24) to b*(W-24)+24, in % of the free width
    return (f'<div class="mini"><div class="tick" style="left:50%"></div>'
            f'<div class="fill" style="left:calc((100% - 24px) * {a:.3f});width:calc((100% - 24px) * {b - a:.3f} + 24px)"></div></div>')


def unipolar(v):
    return f'<div class="mini"><div class="fill" style="left:0;width:calc((100% - 24px) * {v/100:.3f} + 24px)"></div></div>'


def sw(on=False, dis=False):
    return f'<div class="sw2{" on" if on else ""}{" dis" if dis else ""}"></div>'


def pic(name, dim=False):
    return f'<div class="pic"><img src="{art(name)}"></div>'


def sec_together(cur, members, vols, statuses, group_vol=None):
    rows = []
    order = [cur] + [r for r in ROOM_ORDER if r in members and r != cur] + [r for r in ROOM_ORDER if r not in members]
    for r in order:
        inn = r in members
        a = ROOMS[r]["art"]
        if inn:
            tail = (f'<div class="check on">{icon("check", 18)}</div>' if r != cur else '<div style="width:26px"></div>')
            rows.append(f'<div class="row">{pic(a)}<div class="mrow"><div class="top"><span>{r}<small>{statuses[r]}</small></span>'
                        f'<span class="n">{vols[r]}</span></div>{unipolar(vols[r])}</div>{tail}</div>')
        else:
            rows.append(f'<div class="row dim">{pic(a)}<div class="lab">{r}<small>{statuses[r]}</small></div>'
                        f'<div class="check">{icon("check", 18)}</div></div>')
    head = '<h2>Together<span>' + (f'{len(members)} rooms' if len(members) > 1 else 'Not grouped') + '</span></h2>'
    gv = ""
    if group_vol is not None:
        gv = (f'<div class="row">{pic("group")}<div class="mrow"><div class="top"><span>Group volume</span>'
              f'<span class="n">{group_vol}</span></div>{unipolar(group_vol)}</div><div style="width:26px"></div></div>')
    acts = (f'<div class="acts"><div class="act">Group all</div><div class="act{"" if len(members) > 1 else " dis"}">Ungroup all</div>'
            f'<div class="act">{icon("pause-all", 14)}Pause all</div></div>')
    return f'<div class="sec">{head}<div class="plate">{gv}{"".join(rows)}</div>{acts}</div>'


def sec_playback(available=True, shuffle=False, repeat="Off", xfade=False, source="TV"):
    if not available:
        body = f'<div class="note">Shuffle, repeat and crossfade work with queues and playlists, not with {source}.</div>'
        return f'<div class="sec"><h2>Playback</h2><div class="plate">{body}</div></div>'
    rep = "".join(f'<i class="{"on" if x == repeat else ""}">{x}</i>' for x in ["Off", "All", "One"])
    return ('<div class="sec"><h2>Playback</h2><div class="plate">'
            f'<div class="row"><div class="lab">Shuffle</div>{sw(shuffle)}</div>'
            f'<div class="row"><div class="lab">Repeat</div><div class="seg">{rep}</div></div>'
            f'<div class="row"><div class="lab">Crossfade</div>{sw(xfade)}</div>'
            '</div></div>')


def sec_sleep(sel="Off", remaining=None):
    opts = "".join(f'<i class="{"on" if x == sel else ""}">{x}</i>' for x in ["Off", "15", "30", "45", "60", "90"])
    head = '<h2>Sleep timer' + (f'<span>{remaining}</span>' if remaining else '<span>Minutes</span>') + '</h2>'
    return f'<div class="sec">{head}<div class="plate"><div class="row"><div class="seg wide">{opts}</div></div></div></div>'


def sec_sound(bass=0, treble=0, loud=True, balance=None):
    rows = [f'<div class="row"><div class="lab" style="flex:none;width:58px">Bass</div>{bipolar(bass, -10, 10)}<div class="num">{bass:+d}</div></div>'.replace("+0", "0"),
            f'<div class="row"><div class="lab" style="flex:none;width:58px">Treble</div>{bipolar(treble, -10, 10)}<div class="num">{treble:+d}</div></div>'.replace("+0", "0")]
    if balance is not None:
        lab = "C" if balance == 0 else (f"L{-balance}" if balance < 0 else f"R{balance}")
        rows.append(f'<div class="row"><div class="lab" style="flex:none;width:58px">Balance</div>{bipolar(balance, -100, 100)}<div class="num">{lab}</div></div>')
    rows.append(f'<div class="row"><div class="lab">Loudness<small>Fuller sound at low volume</small></div>{sw(loud)}</div>')
    return f'<div class="sec"><h2>Sound</h2><div class="plate">{"".join(rows)}</div></div>'


def level_row(v, lo, hi, label, sub=None):
    lab = f'{label}<small>{sub}</small>' if sub else label
    return (f'<div class="row" style="padding-left:50px"><div class="lab" style="flex:none;width:62px;color:var(--ink2)">{lab}</div>'
            f'{bipolar(v, lo, hi)}<div class="num">{v:+d}</div></div>').replace(">+0<", ">0<")


def sec_theatre(night=False, speech=False, surround=True, slevel=0, sub=None, sublevel=0, tv=True):
    rows = [f'<div class="row"><div class="lab">Night sound<small>Softens loud moments</small></div>{sw(night)}</div>',
            f'<div class="row"><div class="lab">Speech enhancement<small>Brings voices forward</small></div>{sw(speech)}</div>',
            f'<div class="row">{pic("play1")}<div class="lab">Surrounds<small>Two Play:1 behind you</small></div>{sw(surround)}</div>',
            level_row(slevel, -15, 15, "Level", "for TV" if tv else "for music")]
    if sub is not None:
        rows += [f'<div class="row">{pic("sub")}<div class="lab">Sub</div>{sw(sub)}</div>', level_row(sublevel, -15, 15, "Level")]
    return f'<div class="sec"><h2>Home theatre</h2><div class="plate">{"".join(rows)}</div></div>'


def sec_sub_only(sub=True, sublevel=0):
    rows = [f'<div class="row">{pic("sub")}<div class="lab">Sub<small>Paired with these Fives</small></div>{sw(sub)}</div>',
            level_row(sublevel, -15, 15, "Level")]
    return f'<div class="sec"><h2>Sub</h2><div class="plate">{"".join(rows)}</div></div>'


def empty(W, H, theme, kind):
    m = metrics(W, H)
    hero_h = m["hero"] + 20
    g = place("generic", W, hero_h, wfrac=0.5, hfrac=0.62)
    if kind == "looking":
        img = (f'<div class="hero" style="top:{m["hero_y"] + 30}px;height:{hero_h}px">'
               f'<img src="{art("generic")}" style="left:{g["left"]:.1f}px;top:{g["top"]:.1f}px;width:{g["size"]:.1f}px;height:{g["size"]:.1f}px;opacity:.42;filter:grayscale(1)"></div>')
        msg = ('<h1>Looking for speakers</h1><p>Searching this network for Sonos players. This usually takes under a second.</p>')
    else:
        img = (f'<div class="hero offline" style="top:{m["hero_y"] + 30}px;height:{hero_h}px">'
               f'<img src="{art("generic")}" style="left:{g["left"]:.1f}px;top:{g["top"]:.1f}px;width:{g["size"]:.1f}px;height:{g["size"]:.1f}px"></div>')
        msg = ('<h1>No speakers found</h1><p>Nothing answered on this network. Check that this Mac is on the same Wi-Fi as your speakers.</p>'
               f'<div class="btn">{icon("refresh", 16)}Search again</div><div class="hint"><span class="kbd">⌘</span> <span class="kbd">R</span></div>')
    return traffic() + img + f'<div class="msg" style="top:{m["hero_y"] + 30 + hero_h + 6}px">{msg}</div>'


KEYS = [
    ("space", "Play or pause"), ("⇧ space", "Pause every room"),
    ("↑ ↓", "Volume, 1 step"), ("⇧ ↑ ↓", "Volume, 5 steps"),
    ("m", "Mute"), (", .", "Previous, next track"),
    ("← →", "Previous, next room"), ("1–9", "Go to room"),
    ("s", "Settings"), ("g", "Group with…"),
    ("z", "Sleep timer"), ("n", "Night sound"),
]


def keys_overlay(W, H, theme, room):
    cells = "".join(f'<div class="kc"><div class="caps">' + "".join(f'<span class="cap1">{k}</span>' for k in ks.split(" ")) +
                    f'</div><div class="kl">{lab}</div></div>' for ks, lab in KEYS)
    return (traffic() + f'<div class="keys"><div class="kh">Keys</div><div class="kg">{cells}</div>'
            f'<div class="kf">Press <span class="cap1 sm">?</span> or <span class="cap1 sm">esc</span> to close</div></div>')


def components(W, H, theme):
    """Component states (spec §4). Static positions; each block is labelled with its state."""
    def lab(t):
        return f'<div class="cl">{t}</div>'
    def railx(v, cls="", val=None, lead="speaker", label=None):
        fw = f"calc(56px + (100% - 56px) * {v/100:.2f})"
        lc = "var(--ink3)" if ("dis" in cls) else "var(--on-fill)"
        vv = val if val is not None else str(v)
        l = f"<small>{label}</small>" if label else ""
        return (f'<div class="rail {cls}" style="position:relative;left:0;right:0;height:56px">'
                f'<div class="fill" style="width:{fw}"></div><div class="lead" style="left:0;width:56px;color:{lc}">{icon(lead, 22)}</div>'
                f'<div class="val">{l}{vv}</div></div>')
    blocks = []
    blocks.append(lab("Volume rail: rest, hover, dragging, keyboard focus"))
    blocks.append(railx(40))
    blocks.append(railx(40, "hover"))
    blocks.append(railx(63, "drag"))
    blocks.append(railx(40, "focus"))
    blocks.append(lab("Volume rail: grouped, muted, offline"))
    blocks.append(railx(36, label="Group"))
    blocks.append(railx(40, "muted", val="Muted", lead="muted"))
    blocks.append(railx(25, "dis"))
    blocks.append(lab("Play button: rest, hover, pressed, focus, unavailable"))
    blocks.append('<div class="crow">' + "".join(
        f'<div class="play {c}">{icon("pause", 26)}</div>' for c in ["", "hover", "pressed", "focus", "off"]) + '</div>')
    blocks.append(lab("Track buttons and the settings button: rest, hover, unavailable"))
    blocks.append('<div class="crow">' + f'<div class="tbtn">{icon("next", 24)}</div><div class="tbtn hover">{icon("next", 24)}</div>'
                  f'<div class="tbtn off">{icon("next", 24)}</div><div style="width:20px"></div>'
                  f'<div class="iconbtn" style="position:static">{icon("sliders", 18)}</div><div class="iconbtn hover" style="position:static">{icon("sliders", 18)}</div></div>')
    blocks.append(lab("Room strip: idle, playing, current, hover, grouped"))
    sw_ = PAPERS["fjord"][theme]["swatch"]; sw2 = PAPERS["sage"][theme]["swatch"]; sw3 = PAPERS["clay"][theme]["swatch"]
    blocks.append('<div class="crow" style="gap:4px">'
                  f'<div class="chip"><span class="sw" style="--swc:{sw_}"></span>Bedroom</div>'
                  f'<div class="chip lit"><span class="sw" style="--swc:{sw2}"></span>Kitchen</div>'
                  f'<div class="chip cur lit"><span class="sw" style="--swc:{sw3}"></span>Living</div>'
                  f'<div class="chip hov"><span class="sw" style="--swc:{sw_}"></span>Bed</div></div>')
    blocks.append('<div class="crow" style="gap:4px"><div class="together">'
                  f'<div class="chip lit"><span class="sw" style="--swc:{sw2}"></span>Kitchen</div>'
                  f'<div class="chip cur lit"><span class="sw" style="--swc:{sw3}"></span>Living Room</div></div>'
                  '<div style="width:10px"></div><div class="dots"><i></i><i class="cur"></i><i></i><i></i><i></i><i></i><i></i></div></div>')
    blocks.append(lab("Switch, check, segmented: off, on, focus, unavailable"))
    blocks.append('<div class="crow">' + sw(False) + sw(True) + '<div class="sw2 on focus"></div>' + sw(True, dis=True) +
                  f'<div style="width:8px"></div><div class="check">{icon("check", 18)}</div><div class="check on">{icon("check", 18)}</div></div>')
    blocks.append('<div class="crow"><div class="seg">' + "".join(f'<i class="{"on" if x == "All" else ""}">{x}</i>' for x in ["Off", "All", "One"]) +
                  '</div><div class="seg">' + "".join(f'<i class="{"on" if x == "30" else ""}">{x}</i>' for x in ["Off", "15", "30", "45", "60", "90"]) + '</div></div>')
    blocks.append(lab("Small rails: 0..100, and centred at -10, 0, +6"))
    blocks.append(f'<div class="crow" style="display:block"><div style="display:flex;gap:10px">{unipolar(28)}{bipolar(-10, -10, 10)}</div>'
                  f'<div style="display:flex;gap:10px;margin-top:8px">{bipolar(0, -10, 10)}{bipolar(6, -10, 10)}</div></div>')
    blocks.append(lab("Toast, key cap, room disc"))
    blocks.append(f'<div class="crow"><div class="toast" style="position:static;transform:none">{icon("check", 14)}Night sound on</div>'
                  f'<span class="cap1">space</span><span class="cap1">m</span>{disc("Kitchen", theme)}{disc("Bedroom", theme)}{disc("Living Room", theme)}</div>')
    blocks.append(lab("Icons (24 pt grid, drawn at 20-26 pt)"))
    blocks.append('<div class="crow" style="gap:12px;color:var(--ink)">' + "".join(icon(n, 22) for n in ICONS) + '</div>')
    return f'<div class="comp">{"".join(blocks)}</div>'


def page(W, H, theme, paper, body):
    return f"""<!DOCTYPE html><html><head><meta charset="utf-8"><title>dial</title>
<style>{css(theme, paper)}</style></head>
<body><div class="win" style="width:{W}px;height:{H}px">{body}</div></body></html>"""


# ---------------------------------------------------------------------------------------------
# Screen list
# ---------------------------------------------------------------------------------------------
DEF, MIN, MAX = (320, 560), (300, 480), (380, 680)

KITCHEN_PLAYING = dict(room="Kitchen", state="playing", now="Holocene", now2="Bon Iver", vol=32,
                       strip_kw=dict(playing=("Kitchen", "Living Room")))
LR_TV = dict(room="Living Room", state="playing", now="TV", vol=40,
             trans=dict(prev=False, nxt=False, center="mute"), strip_kw=dict(playing=("Living Room",)))


def screens():
    S = []
    for theme in ("light", "dark"):
        S.append((f"a-main-playing-{theme}", *DEF, theme, "sage", lambda W, H, t: front(W, H, t, **KITCHEN_PLAYING)))
    S.append(("d-main-min-light", *MIN, "light", "sage", lambda W, H, t: front(W, H, t, **KITCHEN_PLAYING)))
    S.append(("d-main-max-light", *MAX, "light", "sage", lambda W, H, t: front(W, H, t, **KITCHEN_PLAYING)))
    S.append(("d-main-min-dark", *MIN, "dark", "sage", lambda W, H, t: front(W, H, t, **KITCHEN_PLAYING)))
    S.append(("x-corner-wide-short", MAX[0], MIN[1], "light", "clay", lambda W, H, t: front(W, H, t, **LR_TV)))
    S.append(("x-corner-narrow-tall", MIN[0], MAX[1], "dark", "fjord", lambda W, H, t: front(
        W, H, t, room="Bedroom", state="playing", now="Line-In", vol=41, trans=dict(prev=False, nxt=False, center="stop"),
        strip_kw=dict(playing=("Bedroom", "Living Room")), sleep="23 min")))
    S.append(("d-main-max-dark", *MAX, "dark", "sage", lambda W, H, t: front(W, H, t, **KITCHEN_PLAYING)))
    # home theatre room on TV
    for theme in ("light", "dark"):
        S.append((f"e-livingroom-tv-{theme}", *DEF, theme, "clay", lambda W, H, t: front(W, H, t, **LR_TV)))
    # paused
    for theme in ("light", "dark"):
        S.append((f"f-bedroom-paused-{theme}", *DEF, theme, "fjord", lambda W, H, t: front(
            W, H, t, room="Bedroom", state="paused", now="Line-In", vol=41,
            trans=dict(prev=False, nxt=False), strip_kw=dict(playing=("Living Room",)))))
    # grouped: Living Room playing a playlist with Kitchen
    for theme in ("light", "dark"):
        S.append((f"g-grouped-{theme}", *DEF, theme, "clay", lambda W, H, t: front(
            W, H, t, room="Living Room", state="playing", now="Holocene", now2="Bon Iver", vol=36,
            with_=("Kitchen",), label="Group", strip_kw=dict(playing=("Kitchen", "Living Room"), groups=(("Kitchen", "Living Room"),)))))
    # offline
    for theme in ("light", "dark"):
        S.append((f"h-offline-{theme}", *DEF, theme, "sage", lambda W, H, t: front(
            W, H, t, room="Kitchen", state="offline", now="Not responding, trying again", vol=25,
            trans=dict(prev=False, nxt=False, center_off=True), strip_kw=dict(playing=("Living Room",)))))
    # discovery + none found
    for theme in ("light", "dark"):
        S.append((f"i-looking-{theme}", *DEF, theme, "graphite", lambda W, H, t: empty(W, H, t, "looking")))
        S.append((f"j-none-{theme}", *DEF, theme, "graphite", lambda W, H, t: empty(W, H, t, "none")))

    # back view: together (b) and sound (c)
    statuses = {"Bedroom": "Paused", "Kitchen": "", "Living Room": "This room"}
    vols = {"Bedroom": 41, "Kitchen": 28, "Living Room": 44}
    together = sec_together("Living Room", ("Living Room", "Kitchen"), vols, statuses, group_vol=36)
    for theme in ("light", "dark"):
        S.append((f"b-back-together-{theme}", *DEF, theme, "clay", lambda W, H, t: back(
            W, H, t, "Living Room",
            [together, sec_playback(True, shuffle=True, repeat="All"), sec_sleep()], scroll=0, content_h=1040)))
    lr_secs = [sec_together("Living Room", ("Living Room",), vols | {"Living Room": 40},
                            {"Bedroom": "Paused", "Kitchen": "Paused", "Living Room": "This room"}),
               sec_playback(False, source="TV"), sec_sleep("30", "Stops in 27 min"),
               sec_theatre(night=True, speech=False, surround=True, slevel=3), sec_sound(bass=-2, treble=1, loud=True)]
    for theme in ("light", "dark"):
        S.append((f"c-back-sound-{theme}", *DEF, theme, "clay", lambda W, H, t: back(
            W, H, t, "Living Room", lr_secs, scroll=372, content_h=1010)))
    # bedroom: sub + balance
    bed_secs = [sec_together("Bedroom", ("Bedroom",), {"Bedroom": 41, "Kitchen": 25, "Living Room": 40},
                             {"Bedroom": "This room", "Kitchen": "Paused", "Living Room": "Playing TV"}),
                sec_playback(False, source="Line-In"), sec_sleep("45", "Stops at 23:40"), sec_sub_only(True, 2),
                sec_sound(bass=0, treble=0, loud=False, balance=-10)]
    for theme in ("light", "dark"):
        S.append((f"k-back-bedroom-{theme}", *DEF, theme, "fjord", lambda W, H, t: back(
            W, H, t, "Bedroom", bed_secs, scroll=392, content_h=960)))
    for theme in ("light", "dark"):
        S.append((f"z-components-{theme}", 360, 1010, theme, "sage", lambda W, H, t: components(W, H, t)))
    S.append(("m-back-min-light", *MIN, "light", "clay", lambda W, H, t: back(
        W, H, t, "Living Room", lr_secs, scroll=0, content_h=1010)))
    S.append(("n-front-toast-dark", *DEF, "dark", "clay", lambda W, H, t: front(
        W, H, t, **(LR_TV | dict(toast=icon("check", 14) + "Night sound on")))))
    for theme in ("light", "dark"):
        S.append((f"l-keys-{theme}", *DEF, theme, "sage", lambda W, H, t: keys_overlay(W, H, t, "Kitchen")))
    return S


def render(only=None):
    HTML.mkdir(exist_ok=True)
    PNG.mkdir(exist_ok=True)
    for name, W, H, theme, paper, fn in screens():
        if only and not name.startswith(only):
            continue
        html = HTML / f"{name}.html"
        html.write_text(page(W, H, theme, paper, fn(W, H, theme)))
        out = PNG / f"{name}.png"
        subprocess.run([CHROME, "--headless", "--disable-gpu", "--hide-scrollbars", "--force-device-scale-factor=2",
                        f"--window-size={W},{H}", f"--screenshot={out}", "--allow-file-access-from-files",
                        "--default-background-color=00000000", html.as_uri()],
                       check=True, capture_output=True)
        print(f"{out.relative_to(ROOT)}  {W}x{H} {theme}")


if __name__ == "__main__":
    render(sys.argv[1] if len(sys.argv) > 1 else None)
