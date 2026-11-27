// The pages of afk serve: one address a screen, kept in the hash so a link reopens it and Back works.
import { ready, FAKE, ApiError } from './api.js';
import { h, clear, me, can, call, link, count, ago, errorBox } from './ui.js';
import * as screens from './screens.js';

const top = document.getElementById('top');
const main = document.getElementById('main');
const bar = document.getElementById('bar');

const TABS = [['find', 'Find'], ['themes', 'Themes'], ['packs', 'Packs'], ['sets', 'Sets'], ['keys', 'Keys', 'run']];
const SECTION = { find: 'find', thing: 'find', themes: 'themes', packs: 'packs', pack: 'packs', sets: 'sets', set: 'sets', keys: 'keys' };

function parse() {
  const raw = location.hash.slice(1);
  const at = raw.indexOf('?');
  const path = at < 0 ? raw : raw.slice(0, at);
  const params = new URLSearchParams(at < 0 ? '' : raw.slice(at + 1));
  const [route, ...rest] = path.split('/');
  return { route: route || 'find', arg: rest.map(decodeURIComponent).join('/'), params };
}

function nav(route) {
  const section = SECTION[route];
  clear(top, h('nav', { 'aria-label': 'afk' },
    h('span', { class: 'brand' }, 'afk'),
    me.who ? TABS.filter((t) => !t[2] || can(t[2])).map(([r, l]) =>
      h('a', { class: 'tab', href: link(r), 'aria-current': section === r ? 'page' : null }, l)) : null,
    h('span', { class: 'grow' }),
    FAKE ? h('span', { class: 'fake', title: 'Answers come from a made-up library in fake.js' }, 'fake library') : null,
    me.who ? h('span', { class: 'state' }, count(me.things) + ' things · indexed ' + ago(me.indexed)) : null,
    me.who ? h('span', { class: 'who' }, me.who + ' · ' + me.can.join(', ')) : null,
    me.who ? h('button', { type: 'button', class: 'quiet', onclick: signOut }, 'Sign out') : null));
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
async function render() {
  await ready();
  if (!me.who) {
    try { Object.assign(me, await call('GET', '/me')); }
    catch (e) {
      if (e instanceof ApiError && e.status === 401) return signIn();
      nav(''); clear(main, h('h1', {}, 'afk'), errorBox(e)); return;
    }
  }
  const { route, arg, params } = parse();
  const screen = screens[route];
  nav(route);
  const key = route + '/' + arg;
  const moved = key !== last;
  last = key;
  if (!screen) { clear(main, h('h1', {}, 'Nothing here'), h('a', { href: link('find') }, 'Find something')); return; }
  try {
    await screen({ main, bar, arg, params, render });
  } catch (e) {
    if (e instanceof ApiError && e.status === 401) { me.who = ''; return signIn('The session ended. Sign in again.'); }
    bar.replaceChildren();
    clear(main, errorBox(e));
  }
  if (moved) { window.scrollTo(0, 0); }
}

addEventListener('hashchange', render);
document.querySelector('.skip').addEventListener('click', (e) => { e.preventDefault(); main.focus(); });
render();
