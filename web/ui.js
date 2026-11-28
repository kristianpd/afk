// Small pieces every screen uses. Text from the server is only ever set as text: h() makes text nodes.
import { call, src, q } from './api.js';

export const me = { who: '', can: [], things: 0, indexed: 0, version: '' };
export const can = (ability) => me.can.includes(ability);

// h('a', {href: '#x', class: 'c', onclick: f}, 'text', child) makes an element. Strings become text nodes.
export function h(tag, attrs, ...kids) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (v === null || v === undefined || v === false) continue;
    if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
    else if (k === 'class') el.className = v;
    else if (k === 'text') el.textContent = v;
    else if (k === 'style') el.style.cssText = v;
    else if (k === 'value') el.value = v;
    else if (k === 'checked') el.checked = !!v;
    else el.setAttribute(k, v === true ? '' : String(v));
  }
  add(el, kids);
  return el;
}
function add(el, kids) {
  for (const kid of kids) {
    if (kid === null || kid === undefined || kid === false) continue;
    if (Array.isArray(kid)) add(el, kid);
    else el.append(kid instanceof Node ? kid : document.createTextNode(String(kid)));
  }
}
export const clear = (el, ...kids) => { el.replaceChildren(); add(el, kids); return el; };

// The address holds the state: #find?q=tent,fire&kind=model
export function link(route, params) {
  const p = new URLSearchParams();
  for (const [k, v] of Object.entries(params || {})) if (v !== '' && v !== null && v !== undefined) p.set(k, v);
  const s = p.toString().replace(/%2C/g, ',');
  const path = route.split('/').map((part, i) => (i ? encodeURIComponent(part) : part)).join('/');
  return '#' + path + (s ? '?' + s : '');
}
export function go(route, params, replace) {
  const to = link(route, params);
  if (replace) { history.replaceState(null, '', to); return; }
  location.hash = to;
}

export const KINDS = [
  ['model', 'Models'], ['ui', 'Sprites and UI'], ['texture', 'Textures'], ['sound', 'Sounds'],
  ['anim', 'Animations'], ['vfx', 'Effects'], ['material', 'Materials'], ['font', 'Fonts'], ['scene', 'Scenes'],
];
export const ENGINES = [['godot', 'Godot'], ['unity', 'Unity'], ['unreal', 'Unreal'], ['', 'the files as they are']];

const m1 = (x) => (Math.round(x * 10) / 10).toFixed(1);
export const metres = (s) => s && s.some((x) => x > 0) ? s.map(m1).join(' × ') + ' m' : '';
export const longest = (s) => s && s.some((x) => x > 0) ? m1(Math.max(...s)) + ' m' : '';
export const count = (n) => n >= 1e6 ? (n / 1e6).toFixed(1) + 'M' : n >= 1e3 ? (Math.round(n / 100) / 10) + 'k' : String(n);
export const secs = (ms) => (ms / 1000).toFixed(ms < 10000 ? 1 : 0) + ' s';
export function ago(t) {
  if (!t) return '';
  const s = Math.max(0, Date.now() / 1000 - t);
  if (s < 90) return 'just now';
  if (s < 3570) return Math.round(s / 60) + ' minutes ago';
  if (s < 5400) return 'an hour ago';
  if (s < 129600) return Math.round(s / 3600) + ' hours ago';
  return Math.round(s / 86400) + ' days ago';
}
export const plural = (n, one, many) => n + ' ' + (n === 1 ? one : (many || one + 's'));
export function counts(c) {
  const names = { model: 'model', anim: 'animation', sound: 'sound', ui: 'sprite', texture: 'texture', material: 'material',
    font: 'font', scene: 'scene', vfx: 'effect' };
  return Object.entries(c || {}).sort((a, b) => b[1] - a[1]).map(([k, n]) => plural(n, names[k] || k)).join(', ');
}

// What a short form says under its name: its pack and size, length or pixels.
export function what(t) {
  const bits = [t.pack];
  if (t.kind === 'sound' || t.kind === 'anim') { if (t.ms) bits.push(secs(t.ms)); }
  else if (t.px && t.px[0]) bits.push(t.px[0] + ' × ' + t.px[1] + ' px');
  else if (metres(t.size)) bits.push(metres(t.size));
  else bits.push(t.kind);
  return bits.join(' · ');
}
export const label = (t) => t.name + ', ' + (t.kind || 'thing') + (t.pack ? ' in ' + t.pack : '');

export function picture(t, side, on) {
  return h('img', { src: src('/things/' + t.id + '/picture?side=' + side + '&on=' + (on || 'dark')), alt: label(t),
    loading: 'lazy', fetchpriority: 'low', width: side, height: side });
}

// A picture and its name. opts: num, small, pick (a function(checked) for a "choose" box), chosen, extra (nodes), score.
export function card(t, opts = {}) {
  if (t.gone) return h('div', { class: 'card' }, h('span', { class: 'dim' }, 'gone from the library: ' + t.id));
  const to = link('thing/' + t.id);
  const frame = h('a', { class: 'frame', href: to, tabindex: '-1', 'aria-hidden': 'true' },
    picture(t, opts.small ? 256 : 320),
    opts.num ? h('span', { class: 'num' }, opts.num) : null,
    opts.score !== undefined ? h('span', { class: 'num' }, Math.round(opts.score * 100) + '%') : null,
    !opts.small && longest(t.size) ? h('span', { class: 'len' }, longest(t.size)) : null);
  const el = h('div', { class: 'card' + (opts.small ? ' small' : '') + (opts.other ? ' other' : '') + (opts.chosen ? ' chosen' : '') },
    frame,
    h('a', { class: 'name', href: to }, t.name, t.flags && t.flags.length ? h('span', { class: 'dim' }, ' ' + t.flags.join(' ')) : null),
    opts.small ? null : h('span', { class: 'what' }, what(t)),
    t.says ? h('span', { class: 'says' }, t.says) : null,
    t.mine && t.mine.length && !opts.small ? h('span', { class: 'what' }, 'yours: ' + t.mine.join(', ')) : null,
    opts.pick ? h('label', { class: 'pick' },
      h('input', { type: 'checkbox', checked: opts.chosen, onchange: (e) => {
        el.classList.toggle('chosen', e.target.checked); opts.pick(e.target.checked);
      } }), 'Choose', h('span', { class: 'sr' }, ' ' + t.name)) : null,
    t.kind === 'sound' ? playButton(t) : null,
    opts.extra || null);
  return el;
}

// One sound plays at a time, from a small button under its picture.
let player = null, playing = null;
const reset = () => { if (playing) { playing.setAttribute('aria-pressed', 'false'); playing.textContent = '▶ Play'; } playing = null; };
export function playButton(t) {
  const b = h('button', { type: 'button', class: 'play', 'aria-pressed': 'false', onclick: () => {
    if (playing === b) { player.pause(); reset(); return; }
    if (!player) {
      player = new Audio();
      const stop = (e) => { if (e && e.type === 'pause' && !player.paused) return; reset(); };
      player.addEventListener('pause', stop); player.addEventListener('ended', stop);
      player.addEventListener('error', () => { const was = playing; stop(null); if (was) { was.textContent = 'Cannot play'; was.disabled = true; } });
    }
    reset();
    player.pause();
    player.src = src('/things/' + t.id + '/sound');
    playing = b; b.setAttribute('aria-pressed', 'true'); b.textContent = '■ Stop';
    player.play().catch((e) => { if (e.name !== 'AbortError') reset(); });
  } }, '▶ Play');
  b.setAttribute('aria-label', 'Play ' + t.name);
  return b;
}

export function errorBox(e) {
  let say = e && e.message ? e.message : String(e);
  if (e && e.status === 403 && e.needs) say += ' (this key may not ' + e.needs + ')';
  return h('p', { class: 'error', role: 'alert' }, say);
}

export function cmdBox(lead, text) {
  const code = h('code', {}, text);
  const btn = h('button', { type: 'button', onclick: async () => {
    try { await navigator.clipboard.writeText(code.textContent); btn.textContent = 'Copied'; }
    catch { const r = document.createRange(); r.selectNodeContents(code); getSelection().removeAllRanges(); getSelection().addRange(r); btn.textContent = 'Selected: copy it'; }
    setTimeout(() => { btn.textContent = 'Copy'; }, 2000);
  } }, 'Copy');
  return { el: h('div', { class: 'col' }, h('span', { class: 'say' }, lead), h('div', { class: 'cmd' }, code, btn)), code };
}

// A modal window, closed by Esc or its button; the last focus comes back.
export function dialog(title, ...body) {
  const d = document.getElementById('dialog');
  const back = document.activeElement;
  clear(d, h('div', { class: 'head' }, h('h2', { id: 'dialog-title' }, title),
    h('button', { type: 'button', onclick: () => d.close() }, 'Close')), ...body);
  d.setAttribute('aria-labelledby', 'dialog-title');
  d.onclose = () => { if (back && back.focus) back.focus(); };
  d.showModal();
  return d;
}

export function sheetDialog(title, path) {
  dialog(title, h('div', { class: 'sheet' }, h('img', { src: src(path), alt: title })));
}

export function engineSelect(id, value, onchange) {
  return h('select', { id, onchange: (e) => onchange && onchange(e.target.value) },
    ENGINES.map(([v, l]) => h('option', { value: v, selected: v === value }, 'for ' + l)));
}

// Asks for the files as a tar and hands it to the browser to save.
export async function download(body, name, status) {
  status.textContent = 'Gathering the files…';
  try {
    const blob = await call('POST', '/get', body);
    const url = URL.createObjectURL(blob);
    const a = h('a', { href: url, download: name + '.tar' });
    document.body.append(a); a.click(); a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 60000);
    status.textContent = 'Saved ' + name + '.tar. It holds the files, what they need and CREDITS.md.';
  } catch (e) { status.textContent = ''; status.append(errorBox(e)); }
}

export { call, src, q };
