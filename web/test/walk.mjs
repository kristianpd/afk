// Walks the pages in a headless Chrome against the fake (or a real server) and checks what a person would do.
//   node web/test/walk.mjs http://127.0.0.1:8123/        (the pages served from web/, ?fake is added)
//   AFK_TOKEN=... node web/test/walk.mjs http://127.0.0.1:2350/ real   (a real afk serve; signs in, then only reading steps)
// Needs Google Chrome; talks to it over the DevTools protocol with Node's own WebSocket. Not part of the pages.
import { spawn } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const base = process.argv[2] || 'http://127.0.0.1:8123/';
const real = process.argv[3] === 'real';
const chrome = process.env.CHROME || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const profile = mkdtempSync(join(tmpdir(), 'afk-walk-'));
const port = 9333 + Math.floor(Math.random() * 500);
const proc = spawn(chrome, ['--headless=new', '--disable-gpu', `--user-data-dir=${profile}`, `--remote-debugging-port=${port}`,
  '--window-size=1280,1000', '--autoplay-policy=no-user-gesture-required', 'about:blank'], { stdio: 'ignore' });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let ws, seq = 0;
const waiting = new Map();
const problems = [];
let failed = 0;

async function connect() {
  for (let i = 0; i < 50; i++) {
    try {
      const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
      const page = list.find((t) => t.type === 'page');
      if (page) { ws = new WebSocket(page.webSocketDebuggerUrl); break; }
    } catch { /* not up yet */ }
    await sleep(100);
  }
  await new Promise((r) => ws.addEventListener('open', r));
  ws.addEventListener('message', (m) => {
    const msg = JSON.parse(m.data);
    if (msg.id && waiting.has(msg.id)) { waiting.get(msg.id)(msg); waiting.delete(msg.id); }
    if (msg.method === 'Runtime.exceptionThrown') problems.push('exception: ' + msg.params.exceptionDetails.exception?.description);
    if (msg.method === 'Runtime.consoleAPICalled' && msg.params.type === 'error') problems.push('console: ' + msg.params.args.map((a) => a.value || a.description).join(' '));
    // A picture the server cannot draw is a 404 the page shows as the thing's name; anything else is a problem.
    if (msg.method === 'Log.entryAdded' && msg.params.entry.level === 'error' && !/404.*\/picture\?/.test(msg.params.entry.text + ' ' + (msg.params.entry.url || ''))) problems.push('log: ' + msg.params.entry.text + (msg.params.entry.url ? ' ' + msg.params.entry.url.replace(/^https?:\/\/[^/]+/, '') : ''));
  });
  await send('Runtime.enable'); await send('Log.enable'); await send('Page.enable');
}
function send(method, params = {}) {
  const id = ++seq;
  ws.send(JSON.stringify({ id, method, params }));
  return new Promise((r) => waiting.set(id, r));
}
async function js(expr) {
  const r = await send('Runtime.evaluate', { expression: `(async () => { ${expr} })()`, awaitPromise: true, returnByValue: true });
  if (r.result.exceptionDetails) throw new Error(r.result.exceptionDetails.exception?.description || 'evaluate failed');
  return r.result.result.value;
}
// In the page: $ finds, until() waits for a condition, click() presses, fill() types into a field.
const HELP = `
  const $ = (s) => document.querySelector(s), $$ = (s) => [...document.querySelectorAll(s)];
  const until = async (f, ms = ${real ? 10000 : 3000}) => { const t = Date.now(); while (Date.now() - t < ms) { const v = f(); if (v) return v; await new Promise(r => setTimeout(r, 50)); } throw new Error('timed out: ' + f); };
  const byText = (sel, text) => $$(sel).find(e => e.textContent.trim() === text);
  const click = (el) => { if (!el) throw new Error('nothing to click'); el.click(); };
  const fill = (el, v) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })); el.dispatchEvent(new Event('change', { bubbles: true })); };
  const submit = (form) => form.requestSubmit();
`;
async function open(hash, query = '') {
  await send('Page.navigate', { url: base + '?' + (real ? '' : 'fake') + query + '#' + hash });
  await sleep(400);
}
async function step(name, body) {
  const before = problems.length;
  try {
    const said = await js(HELP + body);
    if (problems.length > before) throw new Error(problems.slice(before).join('; '));
    console.log('ok   ' + name + (said ? ': ' + said : ''));
  } catch (e) { failed++; console.log('FAIL ' + name + ': ' + e.message.split('\n')[0]); }
}

await connect();
if (real) {
  // A real server: sign in through the page with a token from the environment (afk token new NAME --can look,run).
  if (!process.env.AFK_TOKEN) { console.log('FAIL set AFK_TOKEN to a token afk made'); process.exit(1); }
  await open('find');
  await step('sign in by pasting a token', `
    fill(await until(() => $('#token')), ${JSON.stringify(process.env.AFK_TOKEN)}); submit($('#token').form);
    await until(() => $('#q'));
    return 'ok';`);
  problems.length = 0;  // the 401 of /me before signing in
}

await open('find?q=tent,fire,backpack,pickup%20truck' + (real ? '' : '&near=props'));
await step('find answers a row a question', `
  await until(() => $$('.group').length === 4);
  return $$('.group h2').map(h => h.textContent).join(' | ');`);
await step('every picture has a name for a screen reader', `
  await until(() => $$('.card img').length);
  const bad = $$('img').filter(i => !i.alt);
  if (bad.length) throw new Error(bad.length + ' pictures without alt');
  if ($$('.card img').some(i => i.getAttribute('fetchpriority') !== 'low')) throw new Error('a picture would go ahead of a search');
  return $$('.card img').length + ' pictures';`);
await step('choosing fills the bar and the address', `
  click($$('.pick input')[0]); click($$('.pick input')[3]);
  await until(() => $('#bar').textContent.includes('2 chosen'));
  if (!/pick=[0-9a-f]{8},[0-9a-f]{8}/.test(location.hash)) throw new Error('address: ' + location.hash);
  return location.hash;`);
await step('a filter keeps the keyboard where it was', `
  const chip = $('#kind-model'); chip.focus(); click(chip);
  await until(() => location.hash.includes('kind=model') && $$('.group').length && $('#kind-model').getAttribute('aria-pressed') === 'true');
  await until(() => document.activeElement && document.activeElement.id === 'kind-model');
  click($('#kind-model'));
  await until(() => $('#kind-model').getAttribute('aria-pressed') === 'false' && $$('.group').length === 4 && $('#bar').textContent.includes('2 chosen'));
  return 'ok';
  return 'ok';`);
await step('to scale opens one sheet', `
  click(byText('#bar button', 'To scale'));
  const img = await until(() => $('dialog[open] .sheet img'));
  if (!img.getAttribute('src').startsWith(${real ? "'/api/v1/sheet?'" : "'data:image/png'"})) throw new Error(img.src.slice(0, 40));
  click(byText('dialog button', 'Close')); return 'ok';`);
if (!real) {
  await step('save as a set makes the set', `
    click(byText('#bar button', 'Save as a set'));
    fill(await until(() => $('#set-name')), 'walk-set');
    submit($('dialog form'));
    await until(() => location.hash === '#set/walk-set');
    await until(() => $$('tbody tr').length === 2);
    return $$('td.role').map(t => t.textContent).join(', ');`);
  await step('a role left empty on purpose', `
    click(await until(() => byText('button', 'Leave empty')));
    await until(() => $$('td').some(t => t.textContent.startsWith('None, on purpose')));
    return 'ok';`);
  await step('swap goes through find and back', `
    click(await until(() => byText('a', 'Swap')));
    await until(() => $('.note') && location.hash.includes('set=walk-set'));
    const put = await until(() => $$('.card button').find(b => b.textContent.startsWith('Put in')));
    click(put);
    await until(() => location.hash === '#set/walk-set');
    return 'ok';`);
  await step('a set is deleted only after asking', `
    click(await until(() => byText('button', 'Delete this set')));
    click(await until(() => byText('dialog button', 'Delete the set')));
    await until(() => location.hash === '#sets');
    await until(() => $('h1') && $('h1').textContent === 'Sets');
    if ($$('a').some(a => a.textContent === 'walk-set')) throw new Error('still listed');
    return 'ok';`);
}

if (!real) await open('find?q=label');
if (!real) await step('names are set as text, never as HTML', `
  const a = await until(() => $$('.card .name').find(n => n.textContent.includes('<b>')));
  if ($('main b')) throw new Error('a <b> element was made');
  return a.textContent;`);

await open('find?q=pickup%20truck');
const thing = await js(HELP + `const a = await until(() => $('.card .name')); return a.getAttribute('href');`);
await open(thing.slice(1));
await step('one thing: facts, like, family', `
  await until(() => $('dl.facts'));
  await until(() => $$('.cards .card').length > 1);
  return $('h1').textContent + ', ' + $$('dl.facts dt').length + ' facts, ' + $$('.cards .card').length + ' pictures';`);
await step('drawn on light, kept in the address', `
  click(byText('button', 'Light'));
  await until(() => location.hash.includes('on=light'));
  await until(() => byText('button', 'Light').getAttribute('aria-pressed') === 'true');
  return location.hash;`);
await step('beside a person keeps the light', `
  click(byText('button', 'Beside a person'));
  await until(() => location.hash.includes('person=0'));
  if (!location.hash.includes('on=light')) throw new Error(location.hash);
  return location.hash;`);
if (!real) {
  await step('tags: add one, take it off', `
    fill($('#tag'), 'hero prop'); submit($('#tag').form);
    await until(() => $$('.tag').some(t => t.textContent.includes('hero prop')));
    click($('[aria-label="Take off the tag hero prop"]'));
    await until(() => !$$('.tag').some(t => t.textContent.includes('hero prop')));
    return 'ok';`);
  await step('the name is wrong, then taken back', `
    click(byText('button', 'The name is wrong'));
    fill(await until(() => $('#called')), 'getaway truck'); submit($('dialog form'));
    await until(() => $('h1').textContent === 'getaway truck');
    click(await until(() => byText('button', 'Take back the name')));
    await until(() => $('h1').textContent !== 'getaway truck');
    return 'ok';`);
  await step('hide from every search and back', `
    click(byText('button', 'Hide from every search'));
    await until(() => $('.badge'));
    click(await until(() => byText('button', 'Show in searches again')));
    await until(() => !$('.badge'));
    return 'ok';`);
  await step('add to a set', `
    submit(byText('strong', 'Add to a set').closest('form'));
    await until(() => $('.note') && $('.note').textContent.startsWith('In '));
    return $('.note').textContent;`);
  await step('download for an engine', `
    fill($('#engine'), 'unity');
    await until(() => $('.cmd code').textContent.endsWith('--for unity'));
    click(byText('button', 'Download'));
    await until(() => $$('.say').some(s => s.textContent.startsWith('Saved ')));
    return $('.cmd code').textContent;`);
}

await open('sets');
await step('a scene asked from the box at the top', `
  fill(await until(() => $('#nav-q')), 'roadside camp at night'); submit($('#nav-q').form);
  await until(() => location.hash.startsWith('#find?q=roadside'));
  const head = await until(() => $('section.scene p'));
  const roles = await until(() => $$('section.scene .role').length && $$('section.scene .role'));
  if (!roles.some(r => r.querySelector('.card'))) throw new Error('no role is filled');
  return head.textContent + ' ' + roles.length + ' roles: ' + roles.map(r => r.querySelector('h3').textContent).join(', ');`);
await step('a role of the scene takes another thing', `
  const role = $$('section.scene .role').find(r => r.querySelector('.alt'));
  if (!role) { if (${real}) return 'no role with others'; throw new Error('no role has others'); }
  const was = role.querySelector('.card .name').textContent, alt = role.querySelector('.alt');
  const to = alt.title.slice(4); click(alt);
  await until(() => role.querySelector('.card .name').textContent === to);
  if (!role.contains(document.activeElement)) throw new Error('focus left the role');
  return was + ' -> ' + to;`);
{
  const before = await js(HELP + `await until(() => location.hash.includes('use=')); return JSON.stringify([location.hash, $$('section.scene .role .card .name').map(a => a.textContent)]);`).catch(() => null);
  if (before) {
    const [hash, names] = JSON.parse(before);
    await send('Page.navigate', { url: 'about:blank' }); await sleep(200);  // a real reload, not a change of hash
    await open(hash.slice(1));
    await step('a swapped role is still swapped after a reload', `
      await until(() => $$('section.scene .role .card .name').length === ${names.length});
      const now = $$('section.scene .role .card .name').map(a => a.textContent);
      if (now.join('|') !== ${JSON.stringify(names.join('|'))}) throw new Error(now.join(', '));
      return 'ok';`);
  } else if (!real) await step('a swapped role is kept in the address', `throw new Error('no use= in ' + location.hash);`);
}
await step('a sound plays from its card', `
  const b = await until(() => $('section.scene .card button.play'));
  click(b); await until(() => b.getAttribute('aria-pressed') === 'true');
  click(b); await until(() => b.getAttribute('aria-pressed') === 'false');
  return b.getAttribute('aria-label');`);
await step('a role chosen from the scene goes to the foot bar', `
  const box = $('section.scene .role .pick input'); click(box);
  await until(() => $('#bar .names') && location.hash.includes('pick='));
  click(box); await until(() => !$('#bar .names'));
  return 'ok';`);
if (!real) await step('the scene is saved as a set', `
  click(await until(() => byText('section.scene button', 'Save the scene as a set')));
  const name = await until(() => $('#set-name')); fill(name, 'walk-scene');
  const roles = $$('#dialog label.row input').map(i => i.value);
  submit(name.form);
  await until(() => location.hash === '#set/walk-scene' && $$('tbody tr').length);
  const short = $$('tbody td').filter(td => Math.abs(td.getBoundingClientRect().height - td.parentElement.getBoundingClientRect().height) > 1);
  if (short.length) throw new Error(short.length + ' cells shorter than their row');
  if ($$('tr.odd').length) throw new Error('packs that go together are marked odd');
  return $$('tbody tr').length + ' roles: ' + roles.join(', ');`);
if (!real) await open('find?q=' + encodeURIComponent('roadside camp at night'), '&noscene');
if (!real) await step('without /scene a scene is the packs that cover it', `
  const head = await until(() => $('section.scene article.pack') && $('section.scene p'));
  if ($$('section.scene > article.pack .look img').length !== 6 * $$('section.scene > article.pack').length) throw new Error('not six pictures a pack');
  return head.textContent;`);
if (!real) await step('a scene is filled from the packs that make it up', `
  click(await until(() => $$('section.scene a.button').find(a => a.textContent.startsWith('Fill the scene'))));
  await until(() => location.hash.includes('near=') && $$('.group').length > 1);
  const packs = new Set($$('.card').map(c => c.querySelector('.what')).filter(Boolean).map(w => w.textContent.split(' · ')[0]));
  if (packs.size < 2) throw new Error('only from ' + [...packs]);
  return $$('.group').length + ' rows from ' + [...packs].join(', ');`);
await open('themes?q=roadside%20camp');
await step('the old address of a scene opens Find', `await until(() => location.hash.startsWith('#find?q=roadside')); return 'ok';`);
await open('packs');
await step('the list of packs', `await until(() => $$('tbody tr').length); return $$('tbody tr').length + ' packs';`);
await step('one pack by folder', `
  click($('tbody a')); await until(() => $$('.group').length);
  return $('h1').textContent + ': ' + $$('.group').length + ' folders';`);
await open('keys');
await step('keys and the server', `await until(() => $('pre.log')); return $$('tbody tr').length + ' rows';`);

if (!real) {
  await open('find?q=tent', '&can=look');
  await step('a key that may only look is offered only looking', `
    await until(() => $$('.card').length);
    click($('.pick input'));
    await until(() => $('#bar').textContent.includes('chosen'));
    if (byText('#bar button', 'Save as a set')) throw new Error('save offered');
    if ($$('nav a').some(a => a.textContent === 'Keys')) throw new Error('keys offered');
    location.hash = $('.card .name').getAttribute('href');
    await until(() => $('dl.facts'));
    for (const t of ['Download', 'The name is wrong', 'Hide from every search', 'Add to the set'])
      if (byText('button', t)) throw new Error(t + ' offered');
    if ($('#tag')) throw new Error('tagging offered');
    return 'ok';`);
  await open('find', '&out');
  await step('sign in by pasting a token', `
    fill(await until(() => $('#token')), 'not a token'); submit($('#token').form);
    await until(() => $('.error'));
    fill($('#token'), 'afk_walk_0123456789'); submit($('#token').form);
    await until(() => $('#q'));
    return 'ok';`);
}

console.log(problems.length ? 'problems seen: ' + problems.join(' | ') : 'no errors in the console');
ws.close(); proc.kill();
try { rmSync(profile, { recursive: true, force: true }); } catch { /* left for the system */ }
process.exit(failed || problems.length ? 1 : 0);
