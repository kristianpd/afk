// The pages of afk serve: one address a screen, kept in the hash so a link reopens it and Back works.
import { ready, FAKE, ApiError } from './api.js';
import { h, clear, me, can, call, link, count, ago, errorBox } from './ui.js';
import * as screens from './screens.js';

const top = document.getElementById('top');
const main = document.getElementById('main');
const bar = document.getElementById('bar');

const TABS = [['find', 'Find'], ['packs', 'Packs'], ['sets', 'Sets'], ['keys', 'Keys', 'run']];
const SECTION = { find: 'find', thing: 'find', themes: 'packs', packs: 'packs', pack: 'packs', sets: 'sets', set: 'sets', keys: 'keys' };

function parse() {
  const raw = location.hash.slice(1);
  const at = raw.indexOf('?');
  const path = at < 0 ? raw : raw.slice(0, at);
  const params = new URLSearchParams(at < 0 ? '' : raw.slice(at + 1));
  const [route, ...rest] = path.split('/');
  let arg = '';
  try { arg = rest.map(decodeURIComponent).join('/'); } catch { arg = '\u0000'; }
  return { route: route || 'find', arg, params };
}

function nav(route) {
  const section = SECTION[route];
  clear(top, h('nav', { 'aria-label': 'afk' },
    h('span', { class: 'brand' }, 'afk'),
    me.who ? TABS.filter((t) => !t[2] || can(t[2])).map(([r, l]) =>
      h('a', { class: 'tab', href: link(r), 'aria-current': section === r ? 'page' : null }, l)) : null,
    me.who && route !== 'find' ? navFind() : null,
    h('span', { class: 'grow' }),
    FAKE ? h('span', { class: 'fake', title: 'Answers come from a made-up library in fake.js' }, 'fake library') : null,
    me.who ? h('span', { class: 'state' }, count(me.things) + ' things · indexed ' + ago(me.indexed)) : null,
    me.who ? h('span', { class: 'who', title: 'May ' + me.can.join(', ') }, me.who) : null,
    me.who ? h('button', { type: 'button', class: 'quiet', onclick: signOut }, 'Sign out') : null));
}

// Things or a scene, asked from any page.
function navFind() {
  const input = h('input', { id: 'nav-q', type: 'search', placeholder: 'Find things or a scene', autocomplete: 'off', 'aria-label': 'Find things, or a scene in words' });
  return h('form', { class: 'navq', role: 'search', onsubmit: (e) => { e.preventDefault(); if (input.value.trim()) location.hash = link('find', { q: input.value.trim() }); } },
    input, h('button', { type: 'submit' }, 'Find'));
}

async function signOut() {
  try { await call('DELETE', '/session'); } catch { /* ended either way */ }
  me.who = ''; me.can = [];
  render();
}

function signIn(why) {
  nav('');
  bar.replaceChildren();
  document.title = 'Sign in · afk';
  const input = h('input', { id: 'token', type: 'password', autocomplete: 'off', spellcheck: 'false', required: true, class: 'big' });
  const status = h('div', { 'aria-live': 'polite' });
  clear(main, h('form', { class: 'signin', onsubmit: async (e) => {
    e.preventDefault();
    status.replaceChildren();
    try {
      await call('POST', '/session', { token: input.value.trim() });
      input.value = '';
      await render();
    } catch (err) { status.append(errorBox(err)); input.focus(); }
  } },
  h('h1', {}, 'Sign in'),
  why ? h('p', { class: 'note' }, why) : null,
  h('label', { class: 'lead', for: 'token' }, 'Paste a token afk made. On the server’s machine: afk token new NAME --can look,get,note'),
  h('div', { class: 'row' }, input, h('button', { class: 'main big', type: 'submit' }, 'Sign in')),
  h('p', { class: 'say' }, 'The token is sent once and kept by this browser only as a cookie the server sets.'),
  status));
  input.focus();
}

let last = '';
let turn = 0;
async function render() {
  const mine = ++turn;
  const current = () => mine === turn;
  await ready();
  if (!me.who) {
    try { Object.assign(me, await call('GET', '/me')); }
    catch (e) {
      if (!current()) return;
      if (e instanceof ApiError && e.status === 401) return signIn();
      nav(''); clear(main, h('h1', {}, 'afk'), errorBox(e)); return;
    }
    if (!current()) return;
  }
  const { route, arg, params } = parse();
  const screen = screens[route];
  nav(route);
  const key = route + '/' + arg + (route === 'find' ? '?' + (params.get('q') || '') : '');
  const moved = key !== last;
  last = key;
  // Each screen draws into its own view and foot bar, so a late answer for an address left behind lands nowhere.
  const focused = document.activeElement && document.activeElement.id;
  const view = h('div', { class: 'view' });
  const foot = h('div', { class: 'foot' });
  main.replaceChildren(view);
  bar.replaceChildren(foot);
  if (!screen) { clear(view, h('h1', {}, 'Nothing here'), h('a', { href: link('find') }, 'Find something')); return; }
  try {
    await screen({ main: view, bar: foot, arg, params, render, current });
  } catch (e) {
    if (!current()) return;
    if (e instanceof ApiError && e.status === 401) { me.who = ''; return signIn('The session ended. Sign in again.'); }
    foot.replaceChildren();
    clear(view, errorBox(e));
  }
  if (!current()) return;
  if (moved) {
    window.scrollTo(0, 0);
    if (!main.contains(document.activeElement)) main.focus({ preventScroll: true });
  } else if (focused && document.getElementById(focused)) {
    document.getElementById(focused).focus({ preventScroll: true });
  }
}

addEventListener('hashchange', render);
// A thing the server cannot draw (a sound it cannot read, say) shows its name where the picture would be.
document.addEventListener('error', (e) => {
  const img = e.target;
  if (!(img instanceof HTMLImageElement) || img.dataset.failed) return;
  img.dataset.failed = '1';
  img.replaceWith(h('span', { class: 'nopic', role: 'img', 'aria-label': img.alt }, img.alt));
}, true);
document.querySelector('.skip').addEventListener('click', (e) => { e.preventDefault(); main.focus(); });
render();
