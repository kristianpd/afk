// One function a screen. Each gets {main, bar, arg, params} and fills main (and the bar at the foot for Find).
import {
  h, clear, can, call, src, q, link, go, card, errorBox, cmdBox, dialog, sheetDialog, engineSelect, download,
  KINDS, metres, count, ago, plural, counts, secs, label,
} from './ui.js';
import { ApiError } from './api.js';

const NAME = /^[A-Za-z0-9_-]{1,60}$/;
let packList = null;      // every pack, for "keep to the look of"
let lastFind = '';        // the address of the last search, for "Back to"
let engine = 'godot';     // the engine chosen last, kept for the page's life
let onEngine = () => {};  // shows the engine in the agent's command on screen

async function allPacks() {
  if (!packList) packList = (await call('GET', '/packs')).packs.map((p) => p.pack).sort();
  return packList;
}
const title = (t) => { document.title = t + ' · afk'; };
const majority = (things) => {
  const n = {};
  for (const t of things) if (t && t.pack) n[t.pack] = (n[t.pack] || 0) + 1;
  return Object.entries(n).sort((a, b) => b[1] - a[1]).map((e) => e[0])[0] || '';
};

/* ---------- Find ---------- */

const SIZES = [['', 'Longest side: any'], ['..0.5', 'Longest side: under 0.5 m'], ['0.5..2', 'Longest side: 0.5 to 2 m'],
  ['2..5', 'Longest side: 2 to 5 m'], ['5..', 'Longest side: over 5 m']];
const TRIS = [['', 'Triangles: any'], ['..1000', 'Triangles: under 1k'], ['..10000', 'Triangles: under 10k'],
  ['..50000', 'Triangles: under 50k'], ['50000..', 'Triangles: over 50k']];
const STATES = ['broken', 'open', 'closed', 'lit', 'empty', 'full', 'damaged'];

export async function find({ main, bar, params }) {
  const all = Object.fromEntries(params);
  const words = params.get('q') || '';
  const kinds = (params.get('kind') || '').split(',').filter(Boolean);
  const pick = (params.get('pick') || '').split(',').filter(Boolean);
  const used = new Set((params.get('use') || '').split(',').filter(Boolean));  // a scene's roles swapped to another thing
  const forSet = params.get('set') || '';
  const forRole = params.get('role') || '';
  const redo = (changes) => go('find', { ...Object.fromEntries(new URLSearchParams(location.hash.split('?')[1] || '')), ...changes });
  title(words ? 'Find: ' + words : 'Find');
  lastFind = location.hash;

  const input = h('input', { id: 'q', type: 'search', class: 'big', value: words, autocomplete: 'off',
    placeholder: 'tent, fire, backpack  or  roadside camp at night' });
  const form = h('form', { class: 'col', role: 'search', onsubmit: (e) => { e.preventDefault(); redo({ q: input.value.trim(), pick: '', use: '' }); } },
    h('label', { class: 'lead', for: 'q' }, 'What do you need? Things between commas, or a scene in words.'),
    h('div', { class: 'row' }, input, h('button', { class: 'main big', type: 'submit' }, 'Find')));

  const kindRow = h('div', { class: 'row', role: 'group', 'aria-label': 'Kinds' }, KINDS.map(([k, l]) =>
    h('button', { type: 'button', id: 'kind-' + k, class: 'chip', 'aria-pressed': kinds.includes(k) ? 'true' : 'false', onclick: () => {
      const next = kinds.includes(k) ? kinds.filter((x) => x !== k) : [...kinds, k];
      redo({ kind: next.join(',') });
    } }, l)));

  const select = (id, name, options, value) => h('select', { id, 'aria-label': options[0][1].split(':')[0],
    class: value ? 'on' : '', onchange: (e) => redo({ [name]: e.target.value }) },
  options.map(([v, l]) => h('option', { value: v, selected: v === value }, l)));
  const near = h('select', { id: 'near', 'aria-label': 'Keep to the look of a pack', class: all.near ? 'on' : '',
    onchange: (e) => redo({ near: e.target.value }) }, h('option', { value: '' }, 'Keep to the look of: any pack'));
  const state = h('select', { id: 'with', 'aria-label': 'In a state', class: all.with ? 'on' : '',
    onchange: (e) => redo({ with: e.target.value }) }, h('option', { value: '' }, 'In a state: any'),
  [...new Set([...STATES, all.with].filter(Boolean))].map((s) => h('option', { value: s, selected: s === all.with }, 'In a state: ' + s)));
  const filters = h('div', { class: 'row' },
    select('size', 'size', SIZES, all.size || ''), select('tris', 'tris', TRIS, all.tris || ''), state, near,
    all.pack ? h('button', { type: 'button', id: 'only-pack', class: 'on', onclick: () => redo({ pack: '' }) },
      'Only inside ' + all.pack, h('span', { 'aria-hidden': 'true' }, ' ✕'), h('span', { class: 'sr' }, ': show every pack')) : null);
  if (all.near && all.near.includes(',')) near.append(h('option', { value: all.near, selected: true }, 'Keep to the look of: ' + all.near.split(',').join(', ')));
  allPacks().then((list) => { for (const p of list) near.append(h('option', { value: p, selected: p === all.near }, 'Keep to the look of: ' + p)); })
    .catch(() => {});

  const banner = forSet ? h('p', { class: 'note' }, 'Choosing a thing for “' + forRole + '” in ',
    h('a', { href: link('set/' + forSet) }, forSet), '. Each picture has “Put in ' + forRole + '”.') : null;
  const results = h('div', { class: 'groups', 'aria-live': 'polite' });
  const sceneBox = h('div', { 'aria-live': 'polite' });
  clear(main, form, kindRow, filters, banner, sceneBox, results);
  if (!words) input.focus();

  // What is chosen lives in the address (pick=id,id) without making a step for Back.
  const chosen = new Map(pick.map((id) => [id, { id, name: id, question: '' }]));
  const keep = () => { go('find', { ...all, pick: [...chosen.keys()].join(','), use: [...used].join(',') }, true); lastFind = location.hash; };
  const drawBar = () => footBar(bar, chosen, () => { chosen.clear(); keep(); drawBar(); for (const b of results.querySelectorAll('.pick input')) { b.checked = false; b.closest('.card').classList.remove('chosen'); } });

  if (!words) { drawBar(); results.append(h('p', { class: 'say' }, 'Ask for several things at once: each question between commas gets its own row of pictures. Or describe a scene, and afk answers with the packs that make it up together.')); return; }
  // Words without commas read as a scene: the packs that make it up are asked for beside the things.
  const sceneLike = !forSet && !words.includes(',') && words.trim().split(/\s+/).length >= 3;
  const hooks = { chosen, used, keep, drawBar: () => drawBar() };
  const sceneAsked = sceneLike ? scene(words, sceneBox, hooks).catch((e) => clear(sceneBox, errorBox(e))) : null;
  results.append(h('p', { class: 'say' }, 'Looking…'));
  const ask = new URLSearchParams({ q: words, n: params.get('n') || '12' });
  for (const k of ['kind', 'size', 'tris', 'pack', 'near', 'with']) if (all[k]) ask.set(k, all[k]);
  const answer = await call('GET', '/find?' + ask);
  if (!forSet && !sceneAsked && answer.groups.length === 1 && answer.groups[0].say.includes('a theme?')) scene(words, sceneBox, hooks).catch(() => {});
  let num = 0;
  clear(results);
  for (const g of answer.groups) {
    if (sceneLike && !g.match.length && sceneBox.firstChild) continue;
    const things = [...g.match.map((t) => [t, false]), ...g.other.map((t) => [t, true])];
    const head = [plural(g.match.length, 'match', 'matches'), g.other.length ? g.other.length + ' near' : ''].filter(Boolean).join(', ');
    results.append(h('section', { class: 'group', 'aria-label': g.question },
      h('h2', {}, g.question, ' ', h('span', { class: 'dim' }, head)),
      g.say.map((s) => h('p', { class: 'say' }, s)),
      h('div', { class: 'cards' }, things.map(([t, other]) => {
        num++;
        if (chosen.has(t.id)) chosen.set(t.id, { id: t.id, name: t.name, question: g.question });
        return card(t, { num, other, chosen: chosen.has(t.id),
          pick: (on) => { if (on) chosen.set(t.id, { id: t.id, name: t.name, question: g.question }); else chosen.delete(t.id); keep(); drawBar(); },
          extra: forSet && can('note') ? h('button', { type: 'button', onclick: async (e) => {
            e.target.disabled = true;
            try { await call('PUT', '/sets/' + q(forSet) + '/roles/' + q(forRole), { id: t.id }); go('set/' + forSet); }
            catch (err) { e.target.after(errorBox(err)); e.target.disabled = false; }
          } }, 'Put in ' + forRole) : null });
      }))));
  }
  drawBar();
}

function footBar(bar, chosen, unchoose) {
  if (!chosen.size) { bar.replaceChildren(); return; }
  const ids = [...chosen.keys()].slice(0, 36);
  clear(bar,
    h('span', { style: null }, h('strong', {}, chosen.size + ' chosen')),
    h('span', { class: 'names' }, [...chosen.values()].map((c) => c.name).join(' · ')),
    chosen.size > 36 ? h('span', { class: 'names' }, 'A sheet shows the first 36.') : null,
    h('button', { type: 'button', onclick: () => sheetDialog('Side by side', '/sheet?ids=' + ids.join(',') + '&on=dark') }, 'Side by side'),
    h('button', { type: 'button', onclick: () => sheetDialog('To one scale, beside a person', '/sheet?ids=' + ids.join(',') + '&on=dark&to_scale=1') }, 'To scale'),
    can('note') ? h('button', { type: 'button', class: 'main', onclick: () => saveAsSet(chosen) }, 'Save as a set') : null,
    h('button', { type: 'button', onclick: unchoose }, 'Clear'));
}

function saveAsSet(chosen, called = '') {
  const status = h('div', { 'aria-live': 'polite' });
  const name = h('input', { id: 'set-name', type: 'text', required: true, pattern: '[A-Za-z0-9_\\-]{1,60}', autocomplete: 'off', placeholder: 'roadside-camp', value: called });
  const used = {};
  const rows = [...chosen.values()].map((c) => {
    let role = (c.question || c.name).slice(0, 40);
    used[role] = (used[role] || 0) + 1;
    if (used[role] > 1) role = (role.slice(0, 36) + ' ' + used[role]);
    return { c, input: h('input', { type: 'text', value: role, maxlength: 40, required: true, 'aria-label': 'Role for ' + c.name }) };
  });
  dialog('Save as a set',
    h('form', { class: 'col', onsubmit: async (e) => {
      e.preventDefault();
      status.replaceChildren();
      const set = name.value.trim();
      if (!NAME.test(set)) { status.append(errorBox('A set’s name is letters, digits, - and _, at most 60.')); return; }
      const roles = rows.map((r) => r.input.value.trim());
      if (roles.some((x) => !x)) { status.append(errorBox('Every thing needs a role.')); return; }
      if (new Set(roles).size !== roles.length) { status.append(errorBox('Two things have the same role; a role holds one thing.')); return; }
      let done = 0;
      try {
        for (const r of rows) { await call('PUT', '/sets/' + q(set) + '/roles/' + q(r.input.value.trim()), { id: r.c.id }); done++; }
        document.getElementById('dialog').close();
        go('set/' + set);
      } catch (err) {
        status.append(errorBox(err));
        if (done) status.append(h('p', { class: 'say' }, done + ' of ' + rows.length + ' were saved in ', h('a', { href: link('set/' + set) }, set), '.'));
      }
    } },
    h('label', { for: 'set-name' }, 'Name of the set (letters, digits, - and _)'), name,
    h('p', { class: 'say' }, 'Each thing fills a role. A set of that name already there gains these roles.'),
    h('div', { class: 'pairs' }, rows.map((r) => h('label', { class: 'row' }, h('span', { class: 'mono small' }, r.c.name), r.input))),
    h('div', { class: 'row' }, h('button', { class: 'main', type: 'submit' }, 'Save')), status));
  name.focus();
}

/* ---------- One thing ---------- */

export async function thing({ main, arg, params }) {
  const all = Object.fromEntries(params);
  const on = ['dark', 'light', 'check'].includes(all.on) ? all.on : 'dark';
  let t = await call('GET', '/things/' + q(arg));
  const model = t.kind === 'model';
  const person = model && all.person !== '0';
  title(t.called || t.name);

  const now = () => Object.fromEntries(new URLSearchParams(location.hash.split('?')[1] || ''));
  const redo = (changes) => go('thing/' + t.id, { ...now(), ...changes }, true) || draw();
  const stage = h('div', { class: 'stage' });
  const draw = () => {
    const here = now();
    const bg = ['dark', 'light', 'check'].includes(here.on) ? here.on : 'dark';
    const withPerson = model && here.person !== '0';
    stage.style.background = bg === 'light' ? '#eef1f4' : bg === 'check' ? '#ffffff' : '';
    clear(stage, h('img', { src: src('/things/' + t.id + '/picture?side=512&on=' + bg + (withPerson ? '&person=1' : '')),
      alt: label(t) + (withPerson ? ', beside a person 1.8 metres tall' : '') }),
    t.kind === 'sound' ? h('audio', { controls: true, preload: 'none', src: src('/things/' + t.id + '/sound'), 'aria-label': 'Listen to ' + t.name }) : null);
    for (const b of bgRow.querySelectorAll('[data-on]')) b.setAttribute('aria-pressed', b.dataset.on === bg ? 'true' : 'false');
    if (personBtn) personBtn.setAttribute('aria-pressed', withPerson ? 'true' : 'false');
  };
  const personBtn = model ? h('button', { type: 'button', onclick: () => redo({ person: personBtn.getAttribute('aria-pressed') === 'true' ? '0' : '' }) }, 'Beside a person') : null;
  const bgRow = h('div', { class: 'row', role: 'group', 'aria-label': 'Drawn on' }, h('span', { class: 'say' }, 'Drawn on'),
    [['dark', 'Dark'], ['light', 'Light'], ['check', 'Checks']].map(([v, l]) =>
      h('button', { type: 'button', 'data-on': v, onclick: () => redo({ on: v }) }, l)),
    model ? h('span', { class: 'sep' }) : null, personBtn);

  const like = h('div', { class: 'cards' }, h('p', { class: 'say' }, 'Looking…'));
  const family = h('div', { class: 'cards' });
  const side = h('div', { class: 'side' });

  clear(main,
    lastFind ? h('a', { href: lastFind, class: 'button quiet', style: null }, 'Back to: ' + decodeURIComponent((lastFind.match(/[?&]q=([^&]*)/) || [])[1] || 'Find').replace(/\+/g, ' ')) : null,
    h('div', { class: 'split' },
      h('div', { class: 'wide' }, stage, bgRow,
        t.family.length ? h('div', { class: 'row', style: 'margin-top: 12px' }, h('h2', { class: 'grow' }, 'Its family: ' + plural(t.family.length + 1, 'variant')),
          h('button', { type: 'button', onclick: () => sheetDialog('The family of ' + t.name, '/sheet?ids=' + t.id + '&variants=1&on=dark') }, 'Side by side')) : null,
        family,
        h('h2', {}, 'Most like it'), like),
      side));
  draw();
  drawSide();

  call('GET', '/things/' + t.id + '/like?n=12').then((a) => clear(like, a.like.length ? a.like.map((l) => card(l.thing, { small: true, score: l.score })) :
    h('p', { class: 'say' }, 'Nothing close.'))).catch((e) => clear(like, errorBox(e)));
  if (t.family.length) Promise.all(t.family.slice(0, 12).map((id) => call('GET', '/things/' + id).catch(() => ({ id, gone: true }))))
    .then((list) => clear(family, list.map((f) => card(f, { small: true })))).catch(() => {});

  function drawSide() {
    const focused = document.activeElement && side.contains(document.activeElement) ? document.activeElement.id : '';
    const facts = [];
    const fact = (k, v) => { if (v !== '' && v !== null && v !== undefined && !(Array.isArray(v) && !v.length)) facts.push(h('dt', {}, k), h('dd', {}, v)); };
    fact('Size', metres(t.size) ? h('span', { class: 'mono' }, metres(t.size)) : '');
    fact('Triangles', t.tris ? h('span', { class: 'mono' }, count(t.tris)) : '');
    fact('Length', t.ms ? secs(t.ms) : '');
    fact('Pixels', t.px && t.px[0] ? t.px[0] + ' × ' + t.px[1] : '');
    fact('States', t.flags.join(', '));
    fact('Looks', t.print);
    fact('Parts', t.parts.join(', '));
    if (model) fact('Collider', t.colliders || 'none in the file; afk can fit one');
    fact('Detail levels', t.lods || '');
    fact('Comes as', t.builds.length ? h('span', { class: 'mono' }, t.builds.join(', ')) : '');
    fact('Measured', t.tags.join(' · '));
    fact('Described', t.is);
    fact('Says', t.says);
    fact('Textures', t.textures.length ? t.textures.map((id, i) => [i ? ', ' : '', h('a', { href: link('thing/' + id), class: 'mono' }, id)]) : '');
    for (const [k, ids] of Object.entries(t.related || {})) fact('Goes with (' + k + ')', ids.map((id, i) => [i ? ', ' : '', h('a', { href: link('thing/' + id), class: 'mono' }, id)]));
    fact('Also in', t.also_in.join(', '));
    fact('In a game', t.in_game.join(', '));
    fact('In sets', t.sets.map((s, i) => [i ? ', ' : '', h('a', { href: link('set/' + s) }, s)]));
    fact('Path', t.paths.map((p) => h('div', { class: 'mono small' }, p)));

    const status = h('div', { 'aria-live': 'polite' });
    const act = async (fn) => { status.replaceChildren(); try { t = await fn(); drawSide(); } catch (e) { status.append(errorBox(e)); } };

    clear(side,
      h('div', { class: 'col' },
        h('h1', {}, t.called || t.name),
        t.called ? h('span', { class: 'say' }, 'Called ' + t.name + ' in the file; someone said it is really ' + t.called + '.') : null,
        h('span', { class: 'dim' }, 'in ', h('a', { href: link('pack/' + t.pack) }, t.pack), ' · ' + t.kind + ' · ', h('span', { class: 'mono' }, t.id)),
        t.hidden ? h('span', { class: 'badge' }, 'Hidden from every search') : null),
      h('dl', { class: 'facts box' }, facts),
      tagsBox(t, act),
      can('note') ? addToSet(t) : null,
      can('get') ? downloadBox({ ids: [t.id] }, t.name) : null,
      can('note') ? h('div', { class: 'row' },
        h('button', { type: 'button', id: 'btn-called', onclick: () => nameDialog(t, act) }, t.called ? 'Change what it is called' : 'The name is wrong'),
        t.called ? h('button', { type: 'button', id: 'btn-uncall', onclick: () => act(() => call('PUT', '/things/' + t.id + '/called', { name: '' }).then(() => call('GET', '/things/' + t.id))) }, 'Take back the name') : null,
        h('button', { type: 'button', id: 'btn-hide', onclick: () => act(() => call('PUT', '/things/' + t.id + '/hidden', { hidden: !t.hidden }).then(() => call('GET', '/things/' + t.id))) },
          t.hidden ? 'Show in searches again' : 'Hide from every search')) : null,
      status,
      agentBox('afk get ' + t.id + ' DEST', 'afk show ' + t.id));
    const back = focused && document.getElementById(focused);
    if (back) back.focus(); else if (focused) { const tag = document.getElementById('tag'); if (tag) tag.focus(); }
  }
}

function agentBox(getCmd, otherCmd) {
  const withEngine = () => getCmd + (engine ? ' --for ' + engine : '');
  const box = cmdBox('For an agent', can('get') ? withEngine() : otherCmd);
  onEngine = () => { box.code.textContent = can('get') ? withEngine() : otherCmd; };
  return box.el;
}

function downloadBox(body, name) {
  const status = h('div', { 'aria-live': 'polite', class: 'say' });
  return h('div', { class: 'col' },
    h('div', { class: 'row' },
      h('label', { class: 'sr', for: 'engine' }, 'Engine'),
      engineSelect('engine', engine, (v) => { engine = v; onEngine(); }),
      h('button', { type: 'button', class: 'main', onclick: () => download({ ...body, ...(engine ? { for: engine } : {}) }, name, status) }, 'Download')),
    status);
}

function tagsBox(t, act) {
  const mine = t.mine || [];
  if (!can('note')) return mine.length ? h('div', { class: 'col' }, h('strong', {}, 'Tags people gave it'),
    h('div', { class: 'row' }, mine.map((m) => h('span', { class: 'tag plain' }, m)))) : null;
  const put = (tags) => act(() => call('PUT', '/things/' + t.id + '/tags', { tags }));
  const input = h('input', { id: 'tag', type: 'text', maxlength: 40, disabled: mine.length >= 20, placeholder: 'add a tag', autocomplete: 'off', style: 'width: 150px' });
  return h('div', { class: 'col' },
    h('strong', {}, 'Your tags'),
    h('form', { class: 'row', onsubmit: (e) => {
      e.preventDefault();
      const v = input.value.trim();
      if (v && !mine.includes(v) && mine.length < 20) put([...mine, v]);
    } },
    mine.map((m) => h('span', { class: 'tag' }, m,
      h('button', { type: 'button', id: 'untag-' + mine.indexOf(m), 'aria-label': 'Take off the tag ' + m, onclick: () => put(mine.filter((x) => x !== m)) }, '✕'))),
    h('label', { class: 'sr', for: 'tag' }, 'Add a tag'), input,
    mine.length >= 20 ? h('span', { class: 'say' }, 'A thing holds at most 20 tags.') : h('button', { type: 'submit', id: 'tag-add' }, 'Add')),
    h('span', { class: 'say' }, 'Your tags are searched like names, for you and for agents.'));
}

function nameDialog(t, act) {
  const input = h('input', { id: 'called', type: 'text', value: t.called || '', maxlength: 60, required: true, autocomplete: 'off' });
  dialog('What is it really?', h('form', { class: 'col', onsubmit: (e) => {
    e.preventDefault();
    document.getElementById('dialog').close();
    act(() => call('PUT', '/things/' + t.id + '/called', { name: input.value.trim() }).then(() => call('GET', '/things/' + t.id)));
  } },
  h('label', { for: 'called' }, 'It is called ' + t.name + ' in the file. What is it?'), input,
  h('p', { class: 'say' }, 'Searched like a name from now on, for you and for agents.'),
  h('div', { class: 'row' }, h('button', { class: 'main', type: 'submit' }, 'Save'))));
  input.focus();
}

function addToSet(t) {
  const status = h('div', { 'aria-live': 'polite' });
  const choose = h('select', { id: 'to-set', 'aria-label': 'Set' }, h('option', { value: '' }, 'a new set…'));
  const fresh = h('input', { type: 'text', 'aria-label': 'Name of the new set', placeholder: 'new-set-name', pattern: '[A-Za-z0-9_\\-]{1,60}', autocomplete: 'off' });
  const role = h('input', { type: 'text', 'aria-label': 'Role', value: (t.called || t.name).replace(/_/g, ' ').slice(0, 40), maxlength: 40 });
  choose.addEventListener('change', () => fresh.classList.toggle('hide', !!choose.value));
  call('GET', '/sets').then((a) => {
    for (const s of a.sets) choose.append(h('option', { value: s.name }, s.name));
    if (a.sets.length) { choose.value = a.sets[0].name; fresh.classList.add('hide'); }
  }).catch(() => {});
  return h('form', { class: 'col', onsubmit: async (e) => {
    e.preventDefault();
    status.replaceChildren();
    const set = choose.value || fresh.value.trim();
    if (!NAME.test(set)) { status.append(errorBox('A set’s name is letters, digits, - and _, at most 60.')); return; }
    try {
      await call('PUT', '/sets/' + q(set) + '/roles/' + q(role.value.trim() || t.name), { id: t.id });
      clear(status, h('p', { class: 'note' }, 'In ', h('a', { href: link('set/' + set) }, set), ' as ' + (role.value.trim() || t.name) + '.'));
    } catch (err) { status.append(errorBox(err)); }
  } },
  h('strong', {}, 'Add to a set'),
  h('div', { class: 'row' }, choose, fresh, h('span', { class: 'say' }, 'as'), role, h('button', { type: 'submit' }, 'Add to the set')),
  status);
}

/* ---------- Sets ---------- */

export async function sets({ main }) {
  title('Sets');
  const a = await call('GET', '/sets');
  const name = h('input', { id: 'new-set', type: 'text', pattern: '[A-Za-z0-9_\\-]{1,60}', required: true, placeholder: 'roadside-camp', autocomplete: 'off' });
  clear(main, h('h1', {}, 'Sets'),
    h('p', { class: 'say' }, 'A set is your picks for one scene: one thing for each role it needs, such as shelter, fire or vehicle. It is the same whether you build it here or an agent saves what it picked. Choose things in Find and save them as a set.'),
    a.sets.length ? h('div', { class: 'table' }, h('table', {},
      h('thead', {}, h('tr', {}, ['Set', 'Roles', 'Changed', 'By'].map((x) => h('th', { scope: 'col' }, x)))),
      h('tbody', {}, a.sets.map((s) => h('tr', {},
        h('td', {}, h('a', { href: link('set/' + s.name) }, s.name)),
        h('td', {}, s.filled + ' of ' + plural(s.roles, 'role') + ' filled'),
        h('td', {}, ago(s.changed)), h('td', { class: 'dim' }, s.by)))))) : h('p', { class: 'note' }, 'No sets yet.'),
    can('note') ? h('form', { class: 'row', onsubmit: (e) => { e.preventDefault(); if (NAME.test(name.value.trim())) go('set/' + name.value.trim()); } },
      h('label', { for: 'new-set' }, 'A new set:'), name, h('button', { type: 'submit' }, 'Start it')) : null);
}

export async function set({ main, arg, params }) {
  const all = Object.fromEntries(params);
  if (!NAME.test(arg)) { clear(main, errorBox('A set’s name is letters, digits, - and _, at most 60.')); return; }
  let s;
  try { s = await call('GET', '/sets/' + q(arg)); }
  catch (e) { if (e.status !== 404) throw e; s = { name: arg, changed: 0, by: '', roles: [], odd: [], lacking: [], fresh: true }; }
  title(s.name);
  const status = h('div', { 'aria-live': 'polite' });
  const reload = (fn) => async () => { status.replaceChildren(); try { const n = await fn(); if (n) { s = n; draw(); } } catch (e) { status.append(errorBox(e)); } };
  const role = (r) => '/sets/' + q(s.name) + '/roles/' + q(r);
  const scale = all.scale !== '0';
  const box = h('div', { class: 'col' });
  clear(main, box);
  draw();

  function draw() {
    const odd = Object.fromEntries(s.odd.map((o) => [o.role, o.say]));
    const filled = s.roles.filter((r) => r.thing).length;
    const usual = majority(s.roles.map((r) => r.thing));
    const findLink = (r, extra) => link('find', { q: r.role.replace(/ \d+$/, ''), set: s.name, role: r.role, ...extra });
    const rows = s.roles.map((r) => {
      const t = r.thing;
      const acts = can('note') ? [
        t ? h('a', { href: findLink(r, { near: usual }), class: 'button' }, 'Swap') : null,
        !t && !r.none ? h('a', { href: findLink(r, { near: usual }), class: 'button' }, 'Find one') : null,
        !r.none ? h('button', { type: 'button', onclick: reload(() => call('PUT', role(r.role), { none: true })) }, 'Leave empty') : null,
        r.none ? h('button', { type: 'button', onclick: reload(() => call('PUT', role(r.role), {})) }, 'Fill it after all') : null,
        h('button', { type: 'button', class: 'danger', 'aria-label': 'Take the role ' + r.role + ' out of the set',
          onclick: reload(() => call('DELETE', role(r.role))) }, 'Take out'),
      ] : [];
      const who = h('span', { class: 'dim' }, r.by ? r.by + ' · ' + ago(r.when) : '');
      if (!t) return h('tr', {}, h('td', { class: 'role' }, r.role),
        h('td', { colspan: 3, class: 'dim' }, r.none ? 'None, on purpose' : 'Nothing picked yet', r.note ? h('div', { class: 'small' }, r.note) : null),
        h('td', {}, r.none ? who : null), h('td', {}, h('div', { class: 'row acts' }, acts)));
      return h('tr', { class: odd[r.role] ? 'odd' : '' },
        h('td', { class: 'role' }, r.role),
        h('td', {}, t.gone ? h('span', { class: 'dim' }, 'gone from the library (' + t.id + ')') : h('a', { href: link('thing/' + t.id) }, t.name),
          odd[r.role] ? h('div', { class: 'why' }, odd[r.role], ' ', h('a', { href: findLink(r, { near: usual }) }, 'See ' + (usual || 'others'))) : null,
          r.note ? h('div', { class: 'small dim' }, r.note) : null),
        h('td', {}, t.pack || ''), h('td', { class: 'mono small' }, metres(t.size) || t.kind || ''),
        h('td', {}, who), h('td', {}, h('div', { class: 'row acts' }, acts)));
    });
    const newRole = h('input', { id: 'new-role', type: 'text', maxlength: 40, required: true, placeholder: 'ground', autocomplete: 'off' });
    const sheetPath = '/sets/' + q(s.name) + '/sheet?on=dark' + (scale ? '&to_scale=1' : '');
    clear(box,
      h('div', { class: 'row', style: 'align-items: flex-end; gap: 12px 24px' },
        h('div', { class: 'col grow' }, h('h1', {}, s.name),
          h('span', { class: 'dim' }, s.fresh ? 'A new set: it is made when its first role is added.' :
            plural(s.roles.length, 'role') + ', ' + filled + ' filled' + (s.changed ? ' · last changed ' + ago(s.changed) + (s.by ? ' by ' + s.by : '') : ''))),
        can('get') && filled ? downloadBox({ set: s.name }, s.name) : null),
      s.lacking.length ? h('p', { class: 'note' }, 'Still lacking: ' + s.lacking.join(', ') + '.') : null,
      status,
      h('div', { class: 'split' },
        h('div', { class: 'col', style: 'flex: 1 1 100%; min-width: 0; gap: 12px' },
          s.roles.length ? h('div', { class: 'table' }, h('table', { style: 'min-width: 900px' },
            h('caption', { class: 'sr' }, 'The roles of ' + s.name),
            h('thead', {}, h('tr', {}, ['Role', 'Thing', 'Pack', 'Size', 'Chosen by', ''].map((x) => h('th', { scope: 'col' }, x)))),
            h('tbody', {}, rows))) : null,
          can('note') ? h('form', { class: 'row', onsubmit: (e) => {
            e.preventDefault();
            const r = newRole.value.trim();
            if (r) reload(() => call('PUT', role(r), {}))();
          } }, h('label', { for: 'new-role' }, 'A role still to fill:'), newRole, h('button', { type: 'submit' }, 'Add the role')) : null,
          agentBox('afk get --set ' + s.name + ' DEST', 'afk pick --set ' + s.name),
          can('note') && !s.fresh ? h('div', {}, h('button', { type: 'button', class: 'danger', onclick: () => {
            dialog('Delete ' + s.name + '?', h('p', {}, 'The set and its roles go. The things themselves stay in the library. This cannot be undone.'),
              h('div', { class: 'row', style: 'margin-top: 12px' }, h('button', { type: 'button', class: 'danger', onclick: async () => {
                try { await call('DELETE', '/sets/' + q(s.name)); document.getElementById('dialog').close(); go('sets'); }
                catch (e) { document.getElementById('dialog').append(errorBox(e)); }
              } }, 'Delete the set')));
          } }, 'Delete this set')) : null),
        filled ? h('div', { class: 'col', style: 'flex: 1 1 100%; min-width: 0; gap: 10px; max-width: 900px' },
          h('div', { class: 'row' }, h('h2', { class: 'grow' }, scale ? 'The set, to one scale' : 'The set, side by side'),
            h('button', { type: 'button', onclick: () => go('set/' + s.name, { scale: scale ? '0' : '' }) }, scale ? 'Side by side' : 'To one scale')),
          h('a', { href: '#', class: 'sheet', onclick: (e) => { e.preventDefault(); sheetDialog(s.name, sheetPath); } },
            h('img', { src: src(sheetPath), alt: s.name + (scale ? ' drawn to one scale, a number a role' : ' side by side, a number a role') })),
          h('ol', { class: 'small dim', style: 'margin: 0; padding-left: 20px' }, s.roles.filter((r) => r.thing).map((r) => h('li', {}, r.role + ': ' + (r.thing.name || r.thing.id)))),
          h('p', { class: 'say' }, 'Swap a piece and an agent sees the change the next time it reads the set.')) : null));
  }
}

/* ---------- Themes and packs ---------- */

// The old address for a scene opens Find, where a scene is asked like anything else.
export async function themes({ params }) {
  location.replace(link('find', { q: params.get('q') || '' }));
}

const singular = (w) => w.replace(/^(a|an|the|some) /, '').replace(/ies$/, 'y').replace(/(ch|sh|x)es$/, '$1').replace(/([^s])s$/, '$1');

// A scene answered as the packs that make it up together: the first pack that has some of its words, then each
// pack that adds words the others lack; and one search for what those packs hold, kept to their look.
async function scene(words, box, hooks) {
  let a;
  try { a = await call('GET', '/scene?q=' + q(words) + '&n=8'); }
  catch (e) { if (e instanceof ApiError && e.status === 404) return themeScene(words, box); throw e; }
  if (!a.packs.length && !a.roles.some((r) => r.thing)) return;
  const filled = a.roles.filter((r) => r.thing);
  const roles = a.roles.map((r) => {
    const all = r.thing ? [r.thing, ...r.other] : [];
    return { ...r, all, thing: all.find((x) => hooks.used.has(x.id)) || r.thing };
  });
  clear(box, h('section', { class: 'scene', 'aria-labelledby': 'scene-head' },
    h('h2', { id: 'scene-head' }, 'A scene: ' + words),
    a.packs.length ? h('p', {}, a.packs.length > 1 ? 'No one pack has it all; together these do. ' : '',
      a.packs.map((p, i) => [i ? '; ' : '', h('a', { href: link('pack/' + p.pack) }, p.pack),
        p.words.length ? (i ? ' adds ' : ' has ') + p.words.join(', ') : ' comes closest']),
      a.missing.length ? '. Nothing has ' + a.missing.join(', ') : '', '.') : null,
    h('div', { class: 'cards roles' }, roles.map((r, i) => roleCard(r, i, hooks))),
    h('div', { class: 'row' },
      can('note') && filled.length ? h('button', { type: 'button', class: 'main', onclick: () =>
        saveAsSet(new Map(roles.filter((r) => r.thing).map((r) => [r.thing.id, { id: r.thing.id, name: r.thing.name, question: r.role }])), setName(words)) },
      'Save the scene as a set') : null,
      roles.length ? h('a', { class: 'button', href: link('find', { q: roles.map((r) => r.role).join(','), near: a.packs.map((p) => p.pack).join(',') }) },
        'More for each role') : null,
      h('span', { class: 'say' }, plural(filled.length, 'role') + ' filled' + (filled.length < roles.length ? ' of ' + roles.length : '') + '. Choose the others from the row under each.')),
    alsoLine(a.also, words)));
}

const setName = (words) => words.toLowerCase().replace(/\b(a|an|the|at|in|on|of|by|with|and)\b/g, ' ').trim().split(/[^a-z0-9]+/).filter(Boolean).slice(0, 5).join('-').slice(0, 60);

// One role of a scene: the thing that fills it, with the others that could, to swap in.
function roleCard(r, i, hooks) {
  const box = h('div', { class: 'role' });
  const draw = () => {
    const head = h('h3', { id: 'role-' + i }, r.role);
    if (!r.thing) {
      clear(box, head, h('p', { class: 'say' }, r.say || 'no good match'), h('a', { href: link('find', { q: r.role }) }, 'Find one'));
      return;
    }
    const t = r.thing;
    const pickOf = (x) => ({ id: x.id, name: x.name, question: r.role });
    clear(box, head,
      card(t, { small: true, chosen: hooks.chosen.has(t.id), pick: (on) => {
        if (on) hooks.chosen.set(t.id, pickOf(t)); else hooks.chosen.delete(t.id); hooks.keep(); hooks.drawBar();
      } }),
      r.all.length > 1 ? h('div', { class: 'alts', role: 'group', 'aria-label': 'Others for ' + r.role },
        r.all.filter((x) => x.id !== t.id).map((x) => h('button', { type: 'button', class: 'alt', title: 'Use ' + x.name, onclick: () => {
          if (hooks.chosen.has(t.id)) { hooks.chosen.delete(t.id); hooks.chosen.set(x.id, pickOf(x)); hooks.keep(); hooks.drawBar(); }
          hooks.used.delete(t.id); if (x.id !== r.all[0].id) hooks.used.add(x.id); hooks.keep();
          r.thing = x; draw(); box.querySelector('.alt, .name').focus();
        } }, h('img', { src: src('/things/' + x.id + '/picture?side=128&on=dark'), alt: 'Use ' + label(x), loading: 'lazy', fetchpriority: 'low' })))) : null);
  };
  draw();
  return box;
}

function alsoLine(also, words) {
  return also.length ? h('p', { class: 'say' }, 'Elsewhere in the library for these words: ',
    also.map((x, i) => [i ? ', ' : '', counts({ [x.kind]: x.count }) + (x.words.length ? ' (' + x.words.join(', ') + ')' : ''), ' ',
      h('a', { href: link('find', { q: x.words.join(',') || words, kind: x.kind }) }, 'find them')]), '.') : null;
}

// Before the server has /scene: the packs that cover the scene, from /theme, and a search for what they hold.
async function themeScene(words, box) {
  const a = await call('GET', '/theme?q=' + q(words) + '&n=5');
  if (!a.packs.length) return;
  const wanted = new Set(a.packs.flatMap((p) => [...p.has, ...p.lacks]));
  const got = new Set();
  const cover = [];
  for (const p of a.packs) {
    const adds = p.has.filter((w) => !got.has(w));
    if (!adds.length) continue;
    cover.push({ p, adds });
    adds.forEach((w) => got.add(w));
    if (got.size === wanted.size) break;
  }
  if (!cover.length) cover.push({ p: a.packs[0], adds: [] });
  const missing = [...wanted].filter((w) => !got.has(w));
  const fill = [...new Set(cover.flatMap(({ p }) => (p.holds || '').split(',').map((x) => singular(x.trim())).filter(Boolean).slice(0, 4)))].slice(0, 10);
  const inCover = new Set(cover.map((c) => c.p.pack));
  const rest = a.packs.filter((p) => !inCover.has(p.pack));
  clear(box, h('section', { class: 'scene', 'aria-labelledby': 'scene-head' },
    h('h2', { id: 'scene-head' }, 'A scene: ' + words),
    h('p', {}, cover.length > 1 ? 'No one pack has it all; together these do. ' : '',
      cover.map(({ p, adds }, i) => [i ? '; ' : '', h('a', { href: link('pack/' + p.pack) }, p.pack),
        adds.length ? (i ? ' adds ' : ' has ') + adds.join(', ') : ' comes closest']),
      missing.length ? '. Nothing has ' + missing.join(', ') : '', '.'),
    fill.length ? h('div', { class: 'row' },
      h('a', { class: 'button main', href: link('find', { q: fill.join(','), near: cover[0].p.pack }) }, 'Fill the scene from ' + (cover.length > 1 ? 'these packs' : cover[0].p.pack)),
      h('span', { class: 'say' }, fill.join(', '))) : null,
    cover.map(({ p }) => packArticle(p, words)),
    rest.length ? h('details', {}, h('summary', {}, 'Other packs that suit it: ' + rest.map((p) => p.pack).join(', ')),
      h('div', { class: 'col', style: 'gap: 12px; margin-top: 12px' }, rest.map((p) => packArticle(p, words)))) : null,
    alsoLine(a.also, words)));
}

let articles = 0;
function packArticle(p, words) {
  const id = 'pack-' + (++articles);
  return h('article', { class: 'pack', 'aria-labelledby': id },
    h('div', { class: 'about' },
      h('h3', { id }, h('a', { href: link('pack/' + p.pack) }, p.pack)),
      h('span', {}, p.has.length ? ['Has: ', p.has.map((w, j) => [j ? ', ' : '', h('strong', {}, w)])] : 'Has none of the words',
        p.lacks.length ? ' · lacks: ' + p.lacks.join(', ') : ''),
      h('span', { class: 'dim' }, 'Holds ' + counts(p.count) + (p.holds ? ': ' + p.holds : '')),
      p.goes_with.length ? h('span', { class: 'dim' }, 'Goes with: ', p.goes_with.map((g, j) => [j ? ', ' : '', h('a', { href: link('pack/' + g) }, g)])) : null,
      h('a', { class: 'button', href: link('find', { q: (p.has.length ? p.has : words.split(' ')).join(','), pack: p.pack }),
        style: 'align-self: flex-start' }, 'Search inside ' + p.pack)),
    h('div', { class: 'look', role: 'list', 'aria-label': 'Six things that show the look of ' + p.pack },
      p.look.map((t) => h('a', { href: link('thing/' + t.id), role: 'listitem' },
        h('img', { src: src('/things/' + t.id + '/picture?side=256&on=dark'), alt: label(t), loading: 'lazy', fetchpriority: 'low' })))));
}

export async function packList_({ main, params }) {
  const words = params.get('q') || '';
  title('Packs');
  const a = await call('GET', '/packs' + (words ? '?q=' + q(words) : ''));
  const input = h('input', { id: 'pack-q', type: 'search', value: words, placeholder: 'words in a pack’s name or labels', autocomplete: 'off', style: 'flex: 1 1 260px' });
  clear(main, h('h1', {}, 'Packs'),
    h('p', { class: 'say' }, 'A pack is a folder of assets as it came from whoever made it. Things from one pack look alike. To start from a scene, describe it in Find: afk answers with the packs that make it up together.'),
    h('form', { class: 'row', role: 'search', onsubmit: (e) => { e.preventDefault(); go('packs', { q: input.value.trim() }); } },
      h('label', { class: 'sr', for: 'pack-q' }, 'Packs whose name or labels hold'), input, h('button', { type: 'submit' }, 'Show')),
    h('p', { class: 'say' }, plural(a.packs.length, 'pack') + (words ? ' for “' + words + '”' : '')),
    h('div', { class: 'table' }, h('table', {},
      h('thead', {}, h('tr', {}, ['Pack', 'Holds', 'About'].map((x) => h('th', { scope: 'col' }, x)))),
      h('tbody', {}, a.packs.map((p) => h('tr', {},
        h('td', {}, h('a', { href: link('pack/' + p.pack) }, p.pack)),
        h('td', {}, counts(p.count)),
        h('td', { class: 'dim' }, [p.about, p.labels].filter(Boolean).join(' · '))))))));
}
export { packList_ as packs };

export async function pack({ main, arg, params }) {
  const from = Math.max(0, parseInt(params.get('from') || '0', 10) || 0);
  const n = 200;
  const p = await call('GET', '/packs/' + q(arg) + '?from=' + from + '&n=' + n);
  title(p.pack);
  const shown = p.folders.reduce((a, f) => a + f.things.length, 0);
  const pager = () => h('nav', { class: 'pager', 'aria-label': 'Pages of ' + p.pack },
    from > 0 ? h('a', { class: 'button', href: link('pack/' + p.pack, { from: Math.max(0, from - n) || '' }) }, 'Before') : null,
    h('span', { class: 'say' }, (from + 1) + ' to ' + (from + shown) + ' of ' + p.things),
    from + shown < p.things ? h('a', { class: 'button', href: link('pack/' + p.pack, { from: from + n }) }, 'After') : null);
  clear(main,
    h('div', { class: 'col' }, h('h1', {}, p.pack),
      h('span', { class: 'dim' }, 'Holds ' + counts(p.count)),
      p.goes_with.length ? h('span', { class: 'dim' }, 'Goes with: ', p.goes_with.map((g, j) => [j ? ', ' : '', h('a', { href: link('pack/' + g) }, g)])) : null),
    h('div', { class: 'row' },
      h('a', { class: 'button main', href: link('find', { pack: p.pack }) }, 'Search inside ' + p.pack),
      h('a', { class: 'button', href: link('find', { near: p.pack }) }, 'Search keeping to its look')),
    pager(),
    p.folders.map((f) => h('section', { class: 'group', 'aria-label': f.folder || p.pack },
      h('h2', {}, f.folder || '(top folder)', ' ', h('span', { class: 'dim' }, String(f.things.length))),
      h('div', { class: 'cards' }, f.things.map((t) => card(t, { small: true }))))),
    p.things > n ? pager() : null);
}

/* ---------- Keys and the server's state ---------- */

export async function keys({ main }) {
  title('Keys');
  if (!can('run')) { clear(main, h('h1', {}, 'Keys'), h('p', { class: 'note' }, 'This key may not see the keys or the server’s state (it needs run).')); return; }
  const [tk, st] = await Promise.all([call('GET', '/tokens'), call('GET', '/status')]);
  const status = h('div', { 'aria-live': 'polite' });
  clear(main, h('h1', {}, 'Keys'),
    h('p', { class: 'say' }, 'A token is made only on the server’s machine: afk token new NAME --can look,get,note. It is printed once and never shown here.'),
    h('div', { class: 'table' }, h('table', {},
      h('thead', {}, h('tr', {}, ['Name', 'May', 'Made', 'Last used', ''].map((x) => h('th', { scope: 'col' }, x)))),
      h('tbody', {}, tk.tokens.map((t) => h('tr', {},
        h('td', { class: 'role' }, t.name), h('td', {}, t.can.join(', ')), h('td', {}, ago(t.made)), h('td', {}, t.used ? ago(t.used) : 'never'),
        h('td', {}, h('button', { type: 'button', class: 'danger', onclick: () => dialog('Take back ' + t.name + '?',
          h('p', {}, 'Whatever uses this token is refused from now on. The browser you use now is refused too if you signed in with it.'),
          h('div', { class: 'row', style: 'margin-top: 12px' }, h('button', { type: 'button', class: 'danger', onclick: async () => {
            document.getElementById('dialog').close();
            try { await call('DELETE', '/tokens/' + q(t.name)); await keys({ main }); }
            catch (e) { if (e.status === 401) location.reload(); else status.append(errorBox(e)); }
          } }, 'Take it back'))) }, 'Take back'))))))),
    status,
    h('h2', {}, 'The server'),
    h('dl', { class: 'facts box' },
      h('dt', {}, 'Things'), h('dd', { class: 'mono' }, String(st.things)),
      h('dt', {}, 'Indexed'), h('dd', {}, ago(st.indexed) + ' (' + new Date(st.indexed * 1000).toLocaleString() + ')')),
    st.sources.length ? h('div', { class: 'table' }, h('table', {},
      h('thead', {}, h('tr', {}, ['Source', 'Things'].map((x) => h('th', { scope: 'col' }, x)))),
      h('tbody', {}, st.sources.map((s) => h('tr', {}, h('td', {}, s.name), h('td', { class: 'mono' }, String(s.things))))))) : null,
    h('h2', {}, 'The last lines of the import'),
    h('pre', { class: 'log' }, st.import.join('\n') || '(nothing yet)'));
}
