// A made-up afk server for the pages: open any page with ?fake and api.js imports this file.
// handle(method, url, body) answers like the routes in docs/API.md; draw(url) gives a picture or sound address.
// Everything here is invented: no real library, no network. State lives in memory (and sessionStorage when there is one).

const API = '/api/v1';
const now = () => Math.floor(Date.now() / 1000);
const query = new URLSearchParams(typeof location !== 'undefined' ? location.search : '');

function fnv(s) { let h = 0x811c9dc5; for (let i = 0; i < s.length; i++) { h ^= s.charCodeAt(i); h = Math.imul(h, 0x01000193) >>> 0; } return h >>> 0; }
function rng(seed) { let a = seed >>> 0; return () => { a = (a + 0x6d2b79f5) >>> 0; let t = Math.imul(a ^ (a >>> 15), 1 | a); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; }; }
const rgb = h => [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16));
const shade = (h, f) => '#' + rgb(h).map(v => Math.max(0, Math.min(255, Math.round(v * f))).toString(16).padStart(2, '0')).join('');
function colourName(h) {
  const [r, g, b] = rgb(h), mx = Math.max(r, g, b), mn = Math.min(r, g, b);
  if (mx - mn < 28) return mx > 200 ? 'white' : mx < 60 ? 'black' : 'grey';
  let hue = mx === r ? ((g - b) / (mx - mn) + 6) % 6 : mx === g ? (b - r) / (mx - mn) + 2 : (r - g) / (mx - mn) + 4;
  hue *= 60;
  if (hue < 20 || hue >= 345) return 'red';
  if (hue < 70) return mx < 190 ? 'brown' : hue < 45 ? 'orange' : 'yellow';
  if (hue < 170) return 'green';
  if (hue < 200) return 'cyan';
  if (hue < 260) return 'blue';
  return hue < 330 ? 'purple' : 'pink';
}

// ---- the made-up library ------------------------------------------------------------------------------------

const ALL = [];
// rows: "name shape colour dims extra"; dims are w,h,d metres for models and scenes, ms for sound/anim/vfx, w,h px otherwise
function F(pack, folder, kind, rows) {
  for (const r of rows) {
    const [name, shape, col, a, b] = r.split(' ');
    const t = { pack, folder, name, kind, shape, col: '#' + col, size: [0, 0, 0], tris: 0, ms: 0, px: [0, 0] };
    if (kind === 'model' || kind === 'scene') { t.size = a.split(',').map(Number); t.tris = +b; }
    else if (kind === 'sound' || kind === 'anim' || kind === 'vfx') t.ms = +a;
    else t.px = a.split(',').map(Number);
    t.id = fnv(pack + '/' + name).toString(16).padStart(8, '0');
    t.flags = ['broken', 'open', 'lit'].filter(f => name.endsWith('_' + f) || name.startsWith(f + '_'));
    ALL.push(t);
  }
}
F('props', 'camp', 'model', ['tent dome c9a14a 2.4,1.6,2.4 1800', 'bonfire round d9622b 1.1,0.6,1.1 900', 'backpack box 4f7a4a 0.35,0.55,0.25 2200',
  'duffel_bag box 6b5a8c 0.7,0.3,0.3 1400', 'lantern tall b8a24e 0.2,0.3,0.2 1100', 'lantern_lit tall f2d45c 0.2,0.3,0.2 1200',
  'camp_chair box 8a4b38 0.6,0.9,0.6 1600', 'cooler box 3a7fb5 0.6,0.4,0.4 700', 'sleeping_bag flat 9b3d4a 0.8,0.2,2.0 1000',
  'log flat 7a5632 0.4,0.4,2.2 600', 'firewood_stack box 8c6a3f 1.2,0.7,0.5 1300', 'cooking_pot round 55595e 0.3,0.2,0.3 800']);
F('props', 'road', 'model', ['fire_hydrant tall c23a32 0.4,0.75,0.4 1500', 'road_sign tall 3d8c5a 0.8,2.4,0.1 400', 'barrel round 2f6f8f 0.6,0.9,0.6 1000',
  'barrel_broken round 2f6f8f 0.6,0.7,0.6 1300', 'traffic_cone dome e2762b 0.35,0.7,0.35 300', 'fence flat 8f8a7c 3.0,1.2,0.1 500',
  'crate box a67c47 0.8,0.8,0.8 400', 'crate_open box a67c47 0.8,0.8,0.8 700', 'mailbox box 4a5f9c 0.4,1.2,0.5 900',
  'bench box 7a5b3c 1.8,0.9,0.6 1100', 'pickup_prop box 8a8f94 1.0,0.5,2.0 1500']);
F('props', 'textures', 'texture', ['canvas_cloth tile c9a14a 512,512']);
F('props', 'materials', 'material', ['wood_planks tile a67c47 1024,1024', 'metal_rust tile a0522d 1024,1024']);
F('vehicles', 'cars', 'model', ['pickup_truck car 8da0b5 2.3,1.9,5.2 6400', 'pickup_truck_armored car 5c6670 2.4,2.1,5.4 9100',
  'broken_car car 8b5a4a 1.8,1.4,4.4 5200', 'stationwagon car 5d8aa8 1.9,1.5,4.8 5800', 'camper_van car e8e2d0 2.1,2.8,5.6 7000',
  'sedan car a63a3a 1.8,1.4,4.6 5400', 'motorbike car 2a2a30 0.8,1.1,2.1 3000', 'trailer box 9aa7a0 2.4,2.5,6.0 2500',
  'tractor car 3f8f4a 2.3,2.8,4.1 6100', 'bus car e0b02e 2.5,3.2,11.0 8800']);
F('nature', 'trees', 'model', ['pine_tree tri 2f6b43 4.0,9.0,4.0 3200', 'oak_tree tri 4a7d3a 7.0,10.0,7.0 4800', 'dead_tree tall 6d5f50 2.5,7.0,2.5 2400', 'bush dome 4c8a4a 1.4,1.0,1.4 800']);
F('nature', 'ground', 'model', ['rock_large dome 7b7f86 3.2,2.4,3.0 1200', 'rock_small dome 8b8f96 0.6,0.4,0.5 300', 'grass_patch flat 6aa04a 1.5,0.3,1.5 500',
  'stump round 7a5c3c 0.8,0.5,0.8 400', 'boulder dome 6c7076 5.0,3.5,4.5 1800', 'fern dome 3d8a5a 0.9,0.7,0.9 600']);
F('nature', 'textures', 'texture', ['grass_ground tile 6aa04a 1024,1024', 'dirt_road tile 8a6f4f 1024,1024', 'rock_wall tile 7b7f86 512,512', 'bark tile 5d4630 512,512', 'asphalt tile 3a3d42 1024,1024']);
F('nature', 'scenes', 'scene', ['forest_clearing tri 3f7a45 60.0,12.0,60.0 48000']);
F('buildings', 'houses', 'model', ['cabin box a1743f 6.0,4.0,5.0 5000', 'gas_station box d8d3c4 14.0,5.5,9.0 9000', 'barn box a33d36 12.0,9.0,18.0 7000',
  'shed box 7c6f62 2.5,2.4,3.0 1500', 'water_tower tall 9aa3ab 5.0,18.0,5.0 3800', 'church tall e8e4da 8.0,14.0,16.0 11000', 'watchtower tall 6e553a 3.0,10.0,3.0 2600']);
F('buildings', 'scenes', 'scene', ['town_square box b9a98c 40.0,10.0,40.0 52000']);
F('interface', 'hud', 'ui', ['button_play tile 3aa05a 256,96', 'health_bar tile c0392b 320,32', 'icon_backpack tile 4f7a4a 64,64',
  `label_<b>bold</b>&"quote' tile 3a6ea5 256,64`, 'icon_fire tile d9622b 64,64', 'button_quit tile 8a2f2f 256,96', 'cursor tile cccccc 32,32', 'panel_dark tile 2a3340 512,384']);
F('interface', 'fonts', 'font', ['font_mono tile 777777 0,0']);
F('sounds', 'ambience', 'sound', ['campfire_loop wave e0803a 12000', 'crickets_night wave 7fa0c8 20000', 'wind_night wave 9aa7b4 15000', 'rain_loop wave 6a8fb0 30000', 'river_stream wave 4a8fa8 25000']);
F('sounds', 'effects', 'sound', ['door_creak wave a08060 1800', 'engine_start wave c0c0c0 3200', 'footstep_grass wave 6aa04a 400', 'branch_snap wave 8c6a3f 600']);
F('effects', 'fire', 'vfx', ['fire_small glow e0803a 2000', 'smoke glow 888888 4000', 'sparks glow f2d45c 1500', 'embers glow d9622b 3000', 'fire_large glow e8602a 2500']);
F('characters', 'people', 'model', ['hiker tall 4f7a4a 0.6,1.8,0.4 5200', 'ranger tall 3d6b3a 0.6,1.85,0.4 5600', 'scout tall 8a5a2b 0.55,1.6,0.35 4800', 'survivor tall 7a4a4a 0.6,1.75,0.4 6000']);
F('characters', 'anims', 'anim', ['walk path 4f7a4a 1100', 'sit_by_fire path d9622b 4000', 'run path 3d6b3a 800', 'idle path 7a8a9a 2000', 'wave path c9a14a 1500']);

const byId = Object.fromEntries(ALL.map(t => [t.id, t]));
const byName = Object.fromEntries(ALL.map(t => [t.name, t]));
const stem = n => n.replace(/_(armored|broken|open|lit)$/, '');
const famKey = t => t.pack + '/' + t.kind + '/' + stem(t.name);
const familyOf = t => ALL.filter(o => o !== t && famKey(o) === famKey(t));
const REL = { tent: ['canvas_cloth'], cabin: ['wood_planks'], crate: ['wood_planks'], crate_open: ['wood_planks'], barn: ['wood_planks'], fence: ['wood_planks'],
  pine_tree: ['bark'], oak_tree: ['bark'], grass_patch: ['grass_ground'], rock_large: ['rock_wall'], boulder: ['rock_wall'], broken_car: ['metal_rust'], barrel: ['metal_rust'], barrel_broken: ['metal_rust'] };
const PACKS = {
  props: { kw: 'camp roadside road tent fire bag barrel crate fence sign', labels: 'roadside camp', about: 'camp gear, road furniture and containers', holds: 'tents, fires, bags, signs, fences, barrels', goes: ['vehicles', 'nature'] },
  vehicles: { kw: 'roadside road car truck van bus trailer wreck', labels: 'roadside cars', about: 'cars, trucks and farm machines', holds: 'pickups, vans, wrecks, a bus', goes: ['props', 'buildings'] },
  nature: { kw: 'camp night forest tree rock grass pine ground wild', labels: 'forest', about: 'trees, rocks, ground cover and the textures that go on them', holds: 'trees, rocks, ferns, ground textures', goes: ['props', 'buildings'] },
  buildings: { kw: 'town roadside house cabin station barn village', labels: 'town', about: 'houses, farm buildings and a town square', holds: 'cabins, barns, a gas station, towers', goes: ['props', 'vehicles'] },
  interface: { kw: 'ui menu button icon hud health bar label font', labels: 'hud', about: 'buttons, icons and bars for a menu', holds: 'buttons, icons, bars, a font', goes: ['effects'] },
  sounds: { kw: 'sound audio ambience night wind rain river noise', labels: 'ambience', about: 'ambient loops and short effects', holds: 'fire, crickets, wind, rain, doors', goes: ['effects', 'nature'] },
  effects: { kw: 'fire smoke sparks vfx embers flame', labels: 'fire', about: 'fire and smoke particle effects', holds: 'flames, smoke, sparks', goes: ['props', 'nature'] },
  characters: { kw: 'person people hiker walk survivor ranger scout anim', labels: 'people', about: 'people and the ways they move', holds: 'hikers, rangers, walking and sitting', goes: ['props', 'buildings'] },
};
const countOf = (pred) => { const c = {}; for (const t of ALL) if (pred(t)) c[t.kind] = (c[t.kind] || 0) + 1; return c; };

// ---- state --------------------------------------------------------------------------------------------------

const KEY = 'afk-fake';
const store = () => { try { return typeof sessionStorage !== 'undefined' ? sessionStorage : null; } catch (e) { return null; } };
function fresh() {
  const t0 = now() - 7200, role = (r, thing) => ({ role: r, id: thing ? byName[thing].id : null, none: false, by: thing ? 'mac' : '', when: thing ? t0 : 0, note: '' });
  return {
    out: false, called: {}, hidden: {},
    mine: { [byName.pickup_truck.id]: ['getaway car'], [byName.tent.id]: ['shelter'], [byName.bonfire.id]: ['campfire'], [byName.hiker.id]: ['traveller'] },
    sets: {
      'roadside-camp': { name: 'roadside-camp', changed: t0, by: 'mac', roles: [role('shelter', 'tent'), role('fire', 'bonfire'), role('bag', 'backpack'), role('vehicle', 'pickup_truck'),
        role('ground'), role('fire sound'), { role: 'music', id: null, none: true, by: 'mac', when: t0, note: '' }] },
      'cabin-night': { name: 'cabin-night', changed: t0 + 1800, by: 'mac', roles: [role('shelter', 'cabin'), role('light', 'lantern_lit'), role('sound', 'wind_night'), role('ground')] },
    },
    tokens: [{ name: 'mac', can: ['look', 'get', 'note'], made: now() - 86400 * 20, used: now() - 600 }, { name: 'agent', can: ['look'], made: now() - 86400 * 5, used: now() - 3600 },
      { name: 'laptop', can: ['look', 'get'], made: now() - 86400 * 2, used: 0 }],
  };
}
let state = null;
try { const s = store(); state = s && JSON.parse(s.getItem(KEY)); } catch (e) { state = null; }
state = state && state.sets ? state : fresh();
if (query.has('out')) state.out = true;
const save = () => { try { const s = store(); if (s) s.setItem(KEY, JSON.stringify(state)); } catch (e) { /* no storage */ } };
const abilities = () => query.get('can') ? query.get('can').split(',').map(s => s.trim()).filter(Boolean) : ['look', 'get', 'note', 'run'];

// ---- shapes of answers ----------------------------------------------------------------------------------------

const short = (t, says = '') => ({ id: t.id, kind: t.kind, name: t.name, pack: t.pack, size: t.size.slice(), tris: t.tris, ms: t.ms, px: t.px.slice(),
  variants: familyOf(t).length, flags: t.flags.slice(), mine: (state.mine[t.id] || []).slice(), says });
const longest = t => Math.max(...t.size);
function long(t) {
  const h = fnv(t.id + 'x'), m = t.kind === 'model' || t.kind === 'scene', L = longest(t), cn = colourName(t.col);
  const sizeWord = L <= 0.5 ? 'handheld' : L <= 1.2 ? 'waist-high' : L <= 2.2 ? 'head-high' : L <= 6 ? 'car-sized' : L <= 12 ? 'house-sized' : 'huge';
  const parts = { car: ['back wheels', 'front wheel l', 'front wheel r', 'cabin'], dome: ['shell'], box: ['body', 'lid'], tall: ['pole', 'head'], flat: ['slab'], round: ['body', 'rim'], tri: ['trunk', 'crown'] }[t.shape] || [];
  const ext = { model: 'glb', anim: 'glb', sound: 'wav', ui: 'png', texture: 'png', material: 'mat', font: 'ttf', scene: 'tscn', vfx: 'tres' }[t.kind];
  const rel = {}; for (const n of REL[t.name] || []) { const o = byName[n]; (rel[o.kind] = rel[o.kind] || []).push(o.id); }
  return { ...short(t), colliders: m ? (t.shape === 'round' ? 'cylinder' : 'box') : '', lods: m ? 1 + (h % 3) : 0, builds: [ext], in_game: [], also_in: [],
    textures: (REL[t.name] || []).slice(),
    tags: m ? [...(h % 2 ? ['symmetric'] : []), cn, sizeWord, ...t.flags] : [t.kind, cn, ...t.flags],
    parts: m ? parts : [],
    print: m ? `${20 + (h % 60)}% flat faces, halves ${50 + ((h >> 8) % 45)}% alike, ${(h >> 16) % 20} loose parts, ${1 + ((h >> 20) % 4)} materials; ${cn} 66%, grey 21%, black 13%` : '',
    is: '', called: state.called[t.id] || '', hidden: !!state.hidden[t.id],
    family: familyOf(t).map(o => o.id), related: rel,
    sets: Object.values(state.sets).filter(s => s.roles.some(r => r.id === t.id)).map(s => s.name),
    paths: [`${t.pack}/${t.folder}/${t.name}.${ext}`] };
}
const ok = data => ({ status: 200, data });
const err = (status, error, extra) => ({ status, data: { error, ...extra } });
class Bad extends Error {}

// ---- finding ------------------------------------------------------------------------------------------------

const STOP = new Set(['a', 'an', 'the', 'of', 'at', 'in', 'on', 'and', 'for', 'with']);
const words = s => (String(s).toLowerCase().match(/[a-z0-9]+/g) || []).filter(w => !STOP.has(w));
const hay = t => words([t.name, state.called[t.id] || '', ...(state.mine[t.id] || [])].join(' '));
const stemOf = w => (w.length > 3 ? w.replace(/s$/, '') : w);
const hasWord = (hw, w) => hw.some(h => h === w || h.includes(stemOf(w)));
const pretty = n => n.replace(/_/g, ' ');
function range(s) {
  if (!s) return null;
  const [a, b] = s.includes('..') ? s.split('..') : [s, s];
  const lo = a === '' ? -Infinity : Number(a), hi = b === '' ? Infinity : Number(b);
  if (Number.isNaN(lo) || Number.isNaN(hi)) throw new Bad('a range looks like 1..4');
  return [lo, hi];
}
function filters(q) {
  const n = Number(q.get('n') || 12);
  return { kind: q.get('kind') ? q.get('kind').split(',').map(s => s.trim()) : null, pack: q.get('pack'), size: range(q.get('size')), tris: range(q.get('tris')),
    with: q.get('with'), near: q.get('near'), n: Number.isFinite(n) ? Math.max(1, Math.min(60, Math.round(n))) : 12 };
}
function passes(t, f) {
  if (state.hidden[t.id]) return false;
  if (f.kind && !f.kind.includes(t.kind)) return false;
  if (f.pack && t.pack !== f.pack) return false;
  if (f.size && !(longest(t) >= f.size[0] && longest(t) <= f.size[1] && longest(t) > 0)) return false;
  if (f.tris && !(t.tris >= f.tris[0] && t.tris <= f.tris[1] && t.tris > 0)) return false;
  if (f.with && !t.flags.includes(f.with)) return false;
  return true;
}
function remark(t, m, question) {
  if (m && t.kind === 'model' && m.kind === 'model' && longest(t) > 0 && longest(m) > 0) {
    const r = longest(m) / longest(t);
    if (r >= 1.6) return `small for a ${pretty(m.name)}: x${Math.round(r)} to fit`;
    if (r <= 1 / 1.6) return `big for a ${pretty(m.name)}: x${Math.round(1 / r)} to shrink`;
  }
  return `a ${t.name.split('_').pop()}, not a ${question}`;
}
const NOUNS = { backpack: 'bags', tent: 'shelters', bonfire: 'fires', pickup_truck: 'trucks' };
function ask(question, f) {
  const qw = words(question), qj = qw.join(' ');
  const rank = t => { const nm = pretty(t.name); return (nm === qj ? 100 : 0) + (nm.startsWith(qj) ? 30 : 0) - nm.length * 0.5 + (hay(t).length ? 0 : 0); };
  const nears = f.near ? f.near.split(',') : [], isNear = t => nears.includes(t.pack);
  const nearFirst = (a, b) => (nears.length ? isNear(b) - isNear(a) : 0) || rank(b) - rank(a);
  const match = qw.length ? ALL.filter(t => passes(t, f) && qw.every(w => hasWord(hay(t), w))).sort(nearFirst) : [];
  const ids = new Set(match.map(t => t.id)), top = match[0] || null, say = [];
  let other = ALL.filter(t => !ids.has(t.id) && passes(t, f) && (qw.some(w => hasWord(hay(t), w)) || match.some(m => m.pack === t.pack && m.folder === t.folder))).sort(nearFirst);
  let near = [];
  if (nears.length === 1 && top && !match.some(isNear)) {
    say.push(`${f.near} has nothing called that; its ${NOUNS[question.trim()] || 'things'} most like it follow`);
    near = ALL.filter(t => t.pack === f.near && t.kind === top.kind && passes(t, f)).slice(0, 3);
    other = other.filter(t => !near.includes(t));
  }
  const shown = [...near.map(t => short(t, `${f.near}'s closest to a ${question.trim()}`)), ...other.map(t => short(t, remark(t, top, question.trim())))].slice(0, Math.min(f.n, 3));
  if (!match.length && !shown.length) say.push('no good match');
  if (qw.length >= 3) say.push('a theme?');
  return { question: question.trim(), match: match.slice(0, f.n).map(t => short(t)), other: shown, say };
}
const findGroups = (q, f) => (q.get('q') || '').split(',').map(s => s.trim()).filter(Boolean).map(s => ask(s, f));

function like(t, f) {
  const [r, g, b] = rgb(t.col);
  const sc = o => {
    const [r2, g2, b2] = rgb(o.col), cs = 1 - Math.hypot(r - r2, g - g2, b - b2) / 441.7;
    const ss = longest(t) && longest(o) ? Math.min(longest(t), longest(o)) / Math.max(longest(t), longest(o)) : 0.5;
    const ps = o.pack === t.pack ? 1 : (f.near || '').split(',').includes(o.pack) ? 0.8 : 0;
    return Math.round((0.5 * cs + 0.3 * ss + 0.2 * ps) * 100) / 100;
  };
  const list = ALL.filter(o => o !== t && o.kind === t.kind && !state.hidden[o.id]).map(o => ({ score: sc(o), thing: short(o) })).sort((a, c) => c.score - a.score);
  return { of: short(t), like: list.slice(0, f.n) };
}

// ---- themes and packs ---------------------------------------------------------------------------------------

const kwMatch = (w, kw) => w === kw || (w.length > 3 && (kw.startsWith(w) || w.startsWith(kw)));
function theme(q, n) {
  const qw = words(q), res = [];
  for (const [pack, p] of Object.entries(PACKS)) {
    const kws = p.kw.split(' '), has = qw.filter(w => kws.some(k => kwMatch(w, k))), lacks = qw.filter(w => !has.includes(w));
    const label = qw.filter(w => [pack, ...p.labels.split(' ')].some(k => kwMatch(w, k)));
    if (!has.length) continue;
    const mine = ALL.filter(t => t.pack === pack && !state.hidden[t.id]), models = mine.filter(t => t.kind === 'model');
    const pool = models.length >= 6 ? models : mine, look = Array.from({ length: Math.min(6, pool.length) }, (_, i) => short(pool[Math.floor(i * pool.length / 6)]));
    res.push({ s: has.length * 2 + label.length, v: { pack, has, lacks, label, holds: p.holds, count: countOf(t => t.pack === pack), goes_with: p.goes.slice(), look } });
  }
  const also = [];
  for (const kind of ['sound', 'anim']) {
    const hit = ALL.filter(t => t.kind === kind && !state.hidden[t.id] && qw.some(w => hasWord(words(t.name), w)));
    if (hit.length) also.push({ kind, count: hit.length, words: [...new Set(hit.map(t => t.name.split('_')[0]))] });
  }
  return { packs: res.sort((a, b) => b.s - a.s).slice(0, n).map(r => r.v), also };
}
// A scene: the packs that make it up together, then a role for each thing they hold, filled from those packs first.
const singular = w => w.replace(/^(a|an|the|some) /, '').replace(/ies$/, 'y').replace(/(ch|sh|x)es$/, '$1').replace(/([^s])s$/, '$1');
function scene(q, n, f) {
  const th = theme(q, 8), wanted = new Set(words(q)), got = new Set(), packs = [];
  for (const p of th.packs) {
    const adds = p.has.filter(w => !got.has(w));
    if (!adds.length) continue;
    packs.push({ pack: p.pack, words: adds }); adds.forEach(w => got.add(w));
  }
  const inScene = packs.map(p => p.pack), roles = [];
  for (const pack of inScene) for (const item of PACKS[pack].holds.split(',').map(x => singular(x.trim())).filter(Boolean).slice(0, 3)) {
    if (roles.length >= n || roles.some(r => r.role === item)) continue;
    const rw = words(item), rank = t => (inScene.includes(t.pack) ? 10 - inScene.indexOf(t.pack) : 0) - t.name.length * 0.1;
    const hit = ALL.filter(t => passes(t, f) && rw.every(w => hasWord(hay(t), w))).sort((a, b) => rank(b) - rank(a));
    const name = ALL.filter(t => t.pack === pack).every(t => t.kind === 'sound') ? item + ' sound' : item;
    if (hit[0]) { const k = hit[0].kind; hit.splice(1, Infinity, ...hit.slice(1).filter(t => t.kind === k)); }
    roles.push(hit.length ? { role: name, thing: short(hit[0]), other: hit.slice(1, 4).map(t => short(t)), say: '' }
      : { role: name, thing: null, other: [], say: 'no good match' });
  }
  const last = (role, pick) => { const hit = ALL.filter(t => passes(t, { ...f, kind: null }) && pick(t)); roles.push(hit.length ? { role, thing: short(hit[0]), other: hit.slice(1, 4).map(t => short(t)), say: '' } : { role, thing: null, other: [], say: 'no good match' }); };
  roles.splice(Math.max(0, n - 3));
  last('ground', t => t.kind === 'texture' || t.kind === 'material');
  last('ambience', t => t.kind === 'sound' && wanted.size && [...wanted].some(w => hasWord(hay(t), w)));
  last('music', t => t.kind === 'sound' && hasWord(hay(t), 'music'));
  return { scene: q.trim(), packs: packs.slice(0, 3), missing: [...wanted].filter(w => !got.has(w)), roles, also: th.also };
}
const packInfo = name => ({ pack: name, count: countOf(t => t.pack === name), labels: PACKS[name].labels, about: PACKS[name].about });
function packPage(name, from, n) {
  const mine = [], folders = [];
  for (const t of ALL) if (t.pack === name) { let f = folders.find(x => x.folder === t.folder); if (!f) folders.push(f = { folder: t.folder, things: [] }); f.things.push(t); }
  for (const f of folders) mine.push(...f.things);
  const page = new Set(mine.slice(from, from + n));
  return { pack: name, count: countOf(t => t.pack === name), goes_with: PACKS[name].goes.slice(), things: mine.length,
    folders: folders.map(f => ({ folder: f.folder, things: f.things.filter(t => page.has(t)).map(t => short(t)) })).filter(f => f.things.length) };
}

// ---- sets ---------------------------------------------------------------------------------------------------

const okSetName = s => /^[A-Za-z0-9_-]{1,60}$/.test(s);
const okRole = s => s.length > 0 && s.length <= 40 && /^[\p{L}\p{N} _-]+$/u.test(s);
function setView(s) {
  const roles = s.roles.map(r => ({ role: r.role, thing: r.id ? (byId[r.id] ? short(byId[r.id]) : { id: r.id, gone: true }) : null, none: r.none, by: r.by, when: r.when, note: r.note }));
  const packs = {}; for (const r of s.roles) if (byId[r.id]) packs[byId[r.id].pack] = (packs[byId[r.id].pack] || 0) + 1;
  const common = Object.keys(packs).sort((a, b) => packs[b] - packs[a])[0], odd = [];
  if (common && packs[common] > 1) for (const r of s.roles) {
    const t = byId[r.id]; if (!t || t.kind !== 'model' || t.pack === common || PACKS[common].goes.includes(t.pack)) continue;
    const own = ALL.find(o => o.pack === common && o.kind === t.kind && o.name.split('_')[0] === t.name.split('_')[0]);
    odd.push({ role: r.role, say: 'from another pack than the rest' + (own ? `; ${common} has a ${own.name.split('_')[0]} of its own` : '') });
  }
  return { name: s.name, changed: s.changed, by: s.by, roles, odd, lacking: s.roles.filter(r => !r.id && !r.none).map(r => r.role) };
}
const filled = s => s.roles.filter(r => byId[r.id]).map(r => r.id);
function putRole(name, role, body) {
  if (!okSetName(name)) return err(400, 'a set name is letters, digits, - and _, at most 60');
  if (!okRole(role)) return err(400, 'a role is at most 40 letters');
  body = body || {};
  if (body.id !== undefined && !byId[body.id]) return err(404, `no asset ${body.id}`);
  const s = state.sets[name] || (state.sets[name] = { name, changed: 0, by: 'owner', roles: [] });
  let r = s.roles.find(x => x.role === role); if (!r) s.roles.push(r = { role, id: null, none: false, by: '', when: 0, note: '' });
  r.id = body.id !== undefined ? body.id : null; r.none = body.id === undefined && !!body.none;
  if (typeof body.note === 'string') r.note = body.note.slice(0, 200);
  r.by = 'owner'; r.when = s.changed = now(); s.by = 'owner';
  save(); return ok(setView(s));
}

// ---- the files, as a tar ------------------------------------------------------------------------------------

function tarOf(files) {
  const enc = new TextEncoder(), parts = [];
  for (const f of files) {
    const data = enc.encode(f.text), h = new Uint8Array(512), put = (s, o) => h.set(enc.encode(s), o);
    put(f.path.slice(0, 100), 0); put('0000644\0', 100); put('0000000\0', 108); put('0000000\0', 116);
    put(data.length.toString(8).padStart(11, '0') + '\0', 124); put(now().toString(8).padStart(11, '0') + '\0', 136);
    put('        ', 148); put('0', 156); put('ustar\0', 257); put('00', 263);
    let sum = 0; for (const b of h) sum += b;
    put(sum.toString(8).padStart(6, '0') + '\0 ', 148);
    parts.push(h, data, new Uint8Array((512 - (data.length % 512)) % 512));
  }
  parts.push(new Uint8Array(1024));
  return new Blob(parts, { type: 'application/x-tar' });
}
function getTar(body) {
  if (!body || (!Array.isArray(body.ids) && !body.set)) return err(400, 'say ids or a set');
  if (body.for !== undefined && !['godot', 'unity', 'unreal'].includes(body.for)) return err(400, 'for is godot, unity or unreal');
  let ids = body.ids;
  if (body.set) { if (!state.sets[body.set]) return err(404, `no set ${body.set}`); ids = filled(state.sets[body.set]); }
  for (const id of ids) if (!byId[id]) return err(404, `no asset ${id}`);
  const things = ids.map(id => byId[id]), ext = t => long(t).builds[0];
  const files = things.map(t => ({ path: `${t.pack}/${t.folder}/${t.name}.${ext(t)}`, text: `placeholder for ${t.name} (${t.kind}), made up, not a real file\n` }));
  files.push({ path: 'CREDITS.md', text: `# Credits\n\nFor ${body.for || 'the files as they are'}, ${things.length} files.\n\n` + things.map(t => `- ${t.name} (${t.pack}): made up for a test, no author\n`).join('') });
  return { status: 200, data: tarOf(files) };
}

// ---- the command line ---------------------------------------------------------------------------------------

const RUNS = ['find', 'show', 'like', 'theme', 'packs', 'sheet', 'pick', 'collider', 'version', 'help'];
const sizeText = t => (longest(t) ? t.size.join(' x ') + ' m' : t.ms ? t.ms + ' ms' : t.px[0] ? t.px.join('x') + ' px' : '');
const line = t => `${t.id}  ${t.name}  ${t.pack}  ${sizeText(t)}`.trimEnd();
function run(body) {
  const argv = body && Array.isArray(body.argv) ? body.argv.map(String) : null;
  if (!argv || !argv.length) return err(400, 'say argv');
  const bad = (code, e) => ok({ code, out: '', err: e, sheets: [] });
  if (!RUNS.includes(argv[0])) return bad(2, `afk: ${argv[0]} does not run here; only ${RUNS.join(' ')}`);
  if (argv.some(a => ['-o', '--credits', '--godot'].includes(a))) return bad(2, 'afk: that option names a file on the server');
  const rest = argv.slice(1).filter(a => !a.startsWith('-')), out = [];
  const opt = (...k) => { const i = argv.findIndex(a => k.includes(a)); return i > 0 ? argv[i + 1] : null; };
  if (argv[0] === 'find') {
    const q = new URLSearchParams({ q: rest[0] || '' }); if (opt('-k')) q.set('kind', opt('-k')); if (opt('-n')) q.set('n', opt('-n'));
    for (const g of findGroups(q, filters(q))) {
      out.push(`# ${g.question}: ${g.match.length} match${g.match.length === 1 ? '' : 'es'}`, ...g.match.map(t => '  ' + line(t)), ...g.other.map(t => `  ~ ${t.id}  ${t.name}  ${t.says}`), ...g.say.map(s => '  ' + s));
    }
  } else if (['show', 'like', 'collider'].includes(argv[0])) {
    const t = byId[rest[0]]; if (!t) return bad(1, `no asset ${rest[0]}`);
    if (argv[0] === 'show') out.push(line(t), `  paths: ${long(t).paths.join(', ')}`, `  tags: ${long(t).tags.join(', ')}`);
    else if (argv[0] === 'like') out.push(`# like ${t.name}`, ...like(t, filters(new URLSearchParams())).like.slice(0, 6).map(r => `  ${r.score.toFixed(2)}  ${line(r.thing)}`));
    else out.push(`${t.name}: ${long(t).colliders || 'none'} ${t.size.join(' x ')}`);
  } else if (argv[0] === 'theme') {
    for (const p of theme(rest.join(' '), 5).packs) out.push(`${p.pack}: has ${p.has.join(', ')}; lacks ${p.lacks.join(', ') || 'nothing'}`);
    if (!out.length) out.push('no good match');
  } else if (argv[0] === 'packs') out.push(...Object.keys(PACKS).map(n => `${n}  ${Object.values(countOf(t => t.pack === n)).reduce((a, b) => a + b, 0)}  ${PACKS[n].about}`));
  else if (argv[0] === 'version') out.push('afk 0.1.0 (made up)');
  else if (argv[0] === 'help') out.push('afk find show like theme packs sheet pick collider version help');
  else out.push(`${argv[0]}: done (made up)`);
  return ok({ code: 0, out: out.join('\n') + '\n', err: '', sheets: [] });
}

// ---- routes -------------------------------------------------------------------------------------------------

function needed(method, s0) {
  if (s0 === 'tokens' || s0 === 'status') return 'run';
  if (method === 'GET') return 'look';
  return s0 === 'get' ? 'get' : s0 === 'run' ? 'look' : 'note';
}
function route(method, url, body) {
  const u = new URL(url, 'http://fake');
  if (!u.pathname.startsWith(API + '/') && u.pathname !== API) return err(404, 'no such route');
  const seg = u.pathname.slice(API.length).split('/').filter(Boolean).map(decodeURIComponent), q = u.searchParams, s0 = seg[0], none = { status: 204, data: null };
  if (s0 === 'session' && seg.length === 1) {
    if (method === 'POST') {
      const tok = body && typeof body.token === 'string' ? body.token : '';
      if (!(tok.startsWith('afk_') && tok.length > 8)) return err(401, 'that token is not one afk made');
      state.out = false; save(); return none;
    }
    if (method === 'DELETE') { state.out = true; save(); return none; }
  }
  if (state.out) return err(401, 'no key');
  if (s0 === 'me' && method === 'GET') return ok({ who: 'owner', can: abilities(), things: ALL.length, indexed: now() - 240, version: '0.1.0' });
  const need = needed(method, s0);
  if (!abilities().includes(need)) return err(403, `this key may not ${need}`, { needs: need });
  const thingOf = id => byId[id] || null, nope = id => err(404, `no asset ${id}`);

  if (s0 === 'find' && method === 'GET') return ok({ groups: findGroups(q, filters(q)) });
  if (s0 === 'things' && seg[1]) {
    const t = thingOf(seg[1]); if (!t) return nope(seg[1]);
    const sub = seg[2];
    if (!sub && method === 'GET') return ok(long(t));
    if (sub === 'like' && method === 'GET') return ok(like(t, filters(q)));
    if (['picture', 'sound'].includes(sub) && method === 'GET') return media(url, sub === 'sound' ? 'audio/wav' : 'image/png');
    if (method === 'PUT' && sub === 'tags') {
      const tags = body && body.tags;
      if (!Array.isArray(tags) || tags.some(x => typeof x !== 'string')) return err(400, 'tags is a list of words');
      const clean = [...new Set(tags.map(x => x.trim()).filter(Boolean))];
      if (clean.some(x => x.length > 40)) return err(400, 'a tag is at most 40 letters');
      if (clean.length > 20) return err(400, 'a thing holds at most 20 tags');
      state.mine[t.id] = clean; save(); return ok(long(t));
    }
    if (method === 'PUT' && sub === 'called') {
      if (!body || typeof body.name !== 'string' || body.name.length > 60) return err(400, 'name is a short word or ""');
      if (body.name.trim()) state.called[t.id] = body.name.trim(); else delete state.called[t.id];
      save(); return ok(long(t));
    }
    if (method === 'PUT' && sub === 'hidden') {
      if (!body || typeof body.hidden !== 'boolean') return err(400, 'hidden is true or false');
      if (body.hidden) state.hidden[t.id] = true; else delete state.hidden[t.id];
      save(); return ok(long(t));
    }
  }
  if (s0 === 'sheet' && method === 'GET') return media(url, 'image/png');
  if (s0 === 'sheets' && method === 'GET') return media(url, 'image/png');
  if (s0 === 'theme' && method === 'GET') {
    const n = Math.max(1, Math.min(20, Number(q.get('n')) || 5));
    return ok(theme(q.get('q') || '', n));
  }
  if (s0 === 'scene' && method === 'GET' && !query.has('noscene')) {
    if (!words(q.get('q') || '').length) return err(400, 'q is a scene in words');
    const f = filters(q), n = Math.max(1, Math.min(20, Number(q.get('n')) || 8));
    return ok(scene(q.get('q'), n, { ...f, near: null }));
  }
  if (s0 === 'packs' && method === 'GET') {
    if (!seg[1]) {
      const w = words(q.get('q') || '');
      return ok({ packs: Object.keys(PACKS).filter(n => w.every(x => hasWord(words([n, PACKS[n].labels, PACKS[n].about].join(' ')), x))).map(packInfo) });
    }
    if (!PACKS[seg[1]]) return err(404, `no pack ${seg[1]}`);
    return ok(packPage(seg[1], Math.max(0, Number(q.get('from')) || 0), Math.max(1, Math.min(500, Number(q.get('n')) || 200))));
  }
  if (s0 === 'sets') {
    if (!seg[1] && method === 'GET') return ok({ sets: Object.values(state.sets).map(s => { const v = setView(s); return { name: s.name, roles: s.roles.length, filled: filled(s).length, changed: s.changed, by: s.by }; }) });
    const s = state.sets[seg[1]];
    if (seg[2] === 'roles' && seg[3] && method === 'PUT') return putRole(seg[1], seg[3], body);
    if (!s) return err(404, `no set ${seg[1]}`);
    if (seg.length === 2 && method === 'GET') return ok(setView(s));
    if (seg.length === 2 && method === 'DELETE') { delete state.sets[s.name]; save(); return none; }
    if (seg[2] === 'roles' && seg[3] && method === 'DELETE') {
      const i = s.roles.findIndex(r => r.role === seg[3]); if (i < 0) return err(404, `no role ${seg[3]}`);
      s.roles.splice(i, 1); s.changed = now(); s.by = 'owner'; save(); return ok(setView(s));
    }
    if (seg[2] === 'sheet' && method === 'GET') return media(url, 'image/png');
  }
  if (s0 === 'get' && method === 'POST') return getTar(body);
  if (s0 === 'run' && method === 'POST') return run(body);
  if (s0 === 'tokens') {
    if (!seg[1] && method === 'GET') return ok({ tokens: state.tokens.map(t => ({ ...t })) });
    if (seg[1] && method === 'DELETE') {
      const i = state.tokens.findIndex(t => t.name === seg[1]); if (i < 0) return err(404, `no token ${seg[1]}`);
      state.tokens.splice(i, 1); save(); return none;
    }
  }
  if (s0 === 'status' && method === 'GET') {
    const n = (...p) => ALL.filter(t => p.includes(t.pack)).length;
    return ok({ things: ALL.length, indexed: now() - 240, sources: [{ name: 'packs', things: n('props', 'vehicles', 'nature', 'buildings', 'characters') }, { name: 'audio', things: n('sounds', 'effects') }, { name: 'interface', things: n('interface') }],
      import: ['read 3 sources', `indexed ${ALL.length} things`, '0 files damaged', 'done'] });
  }
  return err(404, 'no such route');
}

// A picture or sound as a Blob, for handle(); the pages normally use draw() and an <img>.
function media(url, type) {
  const u = new URL(url, 'http://fake'), seg = u.pathname.slice(API.length).split('/').filter(Boolean).map(decodeURIComponent);
  if (seg[0] === 'things' && !byId[seg[1]]) return err(404, `no asset ${seg[1]}`);
  if (seg[0] === 'sets' && !state.sets[seg[1]]) return err(404, `no set ${seg[1]}`);
  if (type === 'audio/wav') return { status: 200, data: wav(seg[1]) };
  const du = draw(url), b = atob(du.split(',')[1]), a = new Uint8Array(b.length);
  for (let i = 0; i < b.length; i++) a[i] = b.charCodeAt(i);
  return { status: 200, data: new Blob([a], { type }) };
}

export async function handle(method, url, body, headers = {}) {
  if (String(method).toUpperCase() !== 'GET' && headers['X-Afk'] !== '1') return err(403, 'a change by cookie must carry X-Afk: 1');
  try { return route(String(method).toUpperCase(), url, body); }
  catch (e) { return e instanceof Bad ? err(400, e.message) : err(500, String((e && e.message) || e)); }
}

// ---- drawing ------------------------------------------------------------------------------------------------

const BG = { dark: '#1b2530', light: '#eef1f4' };
const ink = on => (on === 'light' || on === 'check' ? '#2a3340' : '#dfe6ee');
const canvas = (w, h) => { const c = document.createElement('canvas'); c.width = w; c.height = h; return [c, c.getContext('2d')]; };
function bg(ctx, x, y, w, h, on) {
  ctx.save(); ctx.beginPath(); ctx.rect(x, y, w, h); ctx.clip();
  if (on === 'check') for (let j = 0; j * 16 < h; j++) for (let i = 0; i * 16 < w; i++) { ctx.fillStyle = (i + j) % 2 ? '#ffffff' : '#cfd5dc'; ctx.fillRect(x + i * 16, y + j * 16, 16, 16); }
  else { ctx.fillStyle = BG[on] || BG.dark; ctx.fillRect(x, y, w, h); }
  ctx.restore();
}
function shape(ctx, kind, col, cx, base, w, h) {
  const x = cx - w / 2, top = base - h;
  ctx.fillStyle = col; ctx.strokeStyle = shade(col, 0.55); ctx.lineWidth = 2;
  if (kind === 'car') {
    ctx.fillRect(x, base - h * 0.62, w, h * 0.46); ctx.strokeRect(x, base - h * 0.62, w, h * 0.46);
    ctx.beginPath(); ctx.moveTo(x + w * 0.22, base - h * 0.62); ctx.lineTo(x + w * 0.32, top); ctx.lineTo(x + w * 0.68, top); ctx.lineTo(x + w * 0.8, base - h * 0.62); ctx.closePath(); ctx.fill(); ctx.stroke();
    ctx.fillStyle = '#111'; for (const f of [0.22, 0.78]) { ctx.beginPath(); ctx.arc(x + w * f, base - h * 0.16, h * 0.16, 0, 7); ctx.fill(); }
    return;
  }
  if (kind === 'tri') {
    ctx.beginPath(); ctx.moveTo(cx, top); ctx.lineTo(x + w, base - h * 0.15); ctx.lineTo(x, base - h * 0.15); ctx.closePath(); ctx.fill(); ctx.stroke();
    ctx.fillStyle = '#5a4128'; ctx.fillRect(cx - w * 0.06, base - h * 0.2, w * 0.12, h * 0.2); return;
  }
  ctx.beginPath();
  if (kind === 'dome') { ctx.ellipse(cx, base, w / 2, h, 0, Math.PI, 0); ctx.closePath(); }
  else if (kind === 'round') ctx.ellipse(cx, base - h / 2, w / 2, h / 2, 0, 0, 7);
  else ctx.rect(x, top, w, h);
  ctx.fill(); ctx.stroke();
}
function person(ctx, cx, base, s, on) {
  ctx.save(); ctx.strokeStyle = ink(on); ctx.lineWidth = 1.5; ctx.setLineDash([4, 3]);
  ctx.beginPath(); ctx.arc(cx, base - 1.68 * s, 0.11 * s, 0, 7); ctx.stroke();
  ctx.strokeRect(cx - 0.2 * s, base - 1.54 * s, 0.4 * s, 0.7 * s);
  ctx.beginPath(); ctx.moveTo(cx - 0.1 * s, base - 0.84 * s); ctx.lineTo(cx - 0.1 * s, base); ctx.moveTo(cx + 0.1 * s, base - 0.84 * s); ctx.lineTo(cx + 0.1 * s, base); ctx.stroke();
  ctx.restore();
}
function tile(ctx, t, ox, oy, side, on) {
  const rnd = rng(fnv(t.id)), c = ox + side / 2, m = oy + side / 2, ink0 = ink(on);
  if (t.kind === 'sound') {
    ctx.fillStyle = t.col; for (let i = 0; i < 40; i++) { const hgt = side * 0.5 * (0.15 + rnd() * 0.85) * Math.sin(Math.PI * (i + 1) / 42); ctx.fillRect(ox + side * 0.1 + i * side * 0.02, m - hgt / 2, side * 0.012, Math.max(1, hgt)); }
  } else if (t.kind === 'anim') {
    for (let i = 0; i < 6; i++) { ctx.fillStyle = shade(t.col, 0.6 + i * 0.08); ctx.beginPath(); ctx.arc(ox + side * (0.15 + i * 0.14), m + Math.sin(i * 1.1) * side * 0.15, side * 0.05, 0, 7); ctx.fill(); }
  } else if (t.kind === 'font') {
    ctx.fillStyle = ink0; ctx.font = `bold ${Math.round(side * 0.4)}px monospace`; ctx.textAlign = 'center'; ctx.textBaseline = 'middle'; ctx.fillText('Aa', c, m);
  } else if (t.kind === 'vfx') {
    const g = ctx.createRadialGradient(c, m, 2, c, m, side * 0.38); g.addColorStop(0, '#ffffff'); g.addColorStop(0.35, t.col); g.addColorStop(1, 'rgba(0,0,0,0)');
    ctx.fillStyle = g; ctx.fillRect(ox, oy, side, side);
  } else if (t.kind === 'material') {
    const g = ctx.createRadialGradient(c - side * 0.1, m - side * 0.1, 2, c, m, side * 0.35); g.addColorStop(0, shade(t.col, 1.4)); g.addColorStop(1, shade(t.col, 0.5));
    ctx.fillStyle = g; ctx.beginPath(); ctx.arc(c, m, side * 0.35, 0, 7); ctx.fill();
  } else if (t.kind === 'texture') {
    const n = 8, w = side * 0.8 / n; for (let j = 0; j < n; j++) for (let i = 0; i < n; i++) { ctx.fillStyle = shade(t.col, 0.8 + rnd() * 0.4); ctx.fillRect(ox + side * 0.1 + i * w, oy + side * 0.1 + j * w, w, w); }
  } else {
    const w = side * 0.8, h = Math.max(side * 0.12, w * (t.px[1] / (t.px[0] || 1))), hh = Math.min(h, side * 0.8);
    ctx.fillStyle = t.col; ctx.fillRect(c - w / 2, m - hh / 2, w, hh); ctx.strokeStyle = shade(t.col, 1.5); ctx.lineWidth = 2; ctx.strokeRect(c - w / 2 + 4, m - hh / 2 + 4, w - 8, hh - 8);
  }
}
// one thing in one square; o.s is a fixed pixels-per-metre, o.person puts a 1.8 m outline beside it
function thing(ctx, t, ox, oy, side, on, o = {}) {
  if (t.kind !== 'model' && t.kind !== 'scene') return tile(ctx, t, ox, oy, side, on);
  const wm = Math.max(t.size[0], t.size[2]) || 0.5, hm = t.size[1] || 0.5;
  let s, base, cx, px = null;
  if (o.person) {
    s = o.s || (0.8 * side) / Math.max(wm + 0.8, hm, 1.8); base = oy + side * 0.88;
    const x0 = ox + (side - (wm + 0.8) * s) / 2; cx = x0 + (wm * s) / 2; px = x0 + (wm + 0.55) * s;
  } else if (o.s) { s = o.s; base = oy + side * 0.88; cx = ox + side / 2; }
  else { s = (0.7 * side) / Math.max(wm, hm); base = oy + side / 2 + (hm * s) / 2; cx = ox + side / 2; }
  if (o.person || o.s) { ctx.strokeStyle = ink(on); ctx.globalAlpha = 0.35; ctx.beginPath(); ctx.moveTo(ox + 4, base); ctx.lineTo(ox + side - 4, base); ctx.stroke(); ctx.globalAlpha = 1; }
  shape(ctx, t.shape, t.col, cx, base, wm * s, hm * s);
  if (px !== null) person(ctx, px, base, s, on);
}
function chip(ctx, n, x, y, on) {
  ctx.fillStyle = on === 'light' || on === 'check' ? 'rgba(27,37,48,.85)' : 'rgba(238,241,244,.85)'; ctx.fillRect(x + 2, y + 2, 24, 18);
  ctx.fillStyle = on === 'light' || on === 'check' ? '#fff' : '#1b2530'; ctx.font = 'bold 13px sans-serif'; ctx.textAlign = 'left'; ctx.textBaseline = 'top'; ctx.fillText(String(n), x + 6, y + 4);
}
const num = (v, d, lo, hi) => Math.max(lo, Math.min(hi, Number(v) || d));
function sheet(ids, on, toScale, cell) {
  const items = ids.map(id => byId[id] || null), models = items.filter(t => t && t.kind === 'model');
  const cells = (toScale ? [{ person: true }] : []).concat(items.map((t, i) => ({ t, n: i + 1 })));
  const cols = Math.max(1, Math.min(cells.length, 6)), rows = Math.ceil(cells.length / cols) || 1;
  const [c, ctx] = canvas(cols * cell, rows * cell);
  const s = (0.8 * cell) / Math.max(1.8, ...models.map(t => Math.max(Math.max(t.size[0], t.size[2]), t.size[1])));
  cells.forEach((e, i) => {
    const x = (i % cols) * cell, y = Math.floor(i / cols) * cell;
    bg(ctx, x, y, cell, cell, on);
    if (e.person) person(ctx, x + cell / 2, y + cell * 0.88, s, on);
    else if (e.t) thing(ctx, e.t, x, y, cell, on, toScale ? { s } : {});
    else { ctx.fillStyle = '#808890'; ctx.fillRect(x + cell * 0.2, y + cell * 0.2, cell * 0.6, cell * 0.6); }
    ctx.strokeStyle = 'rgba(128,136,144,.4)'; ctx.lineWidth = 1; ctx.strokeRect(x + 0.5, y + 0.5, cell - 1, cell - 1);
    if (e.n) chip(ctx, e.n, x, y, on);
  });
  return c.toDataURL('image/png');
}
function grey(side, label) {
  const [c, ctx] = canvas(side, side); ctx.fillStyle = '#808890'; ctx.fillRect(0, 0, side, side);
  if (label) { ctx.fillStyle = '#fff'; ctx.font = '14px sans-serif'; ctx.textAlign = 'center'; ctx.fillText(label, side / 2, side / 2); }
  return c.toDataURL('image/png');
}

const wavs = new Map();
function wav(id) {
  if (wavs.has(id)) return wavs.get(id);
  const t = byId[id], N = 22050, buf = new ArrayBuffer(44 + N * 2), dv = new DataView(buf), rnd = rng(fnv(id || 'x'));
  const noisy = !!t && /wind|rain|river|smoke|footstep|snap/.test(t.name), f = 180 + (fnv(id || 'x') % 500);
  const tag = (o, s) => { for (let i = 0; i < s.length; i++) dv.setUint8(o + i, s.charCodeAt(i)); };
  tag(0, 'RIFF'); dv.setUint32(4, 36 + N * 2, true); tag(8, 'WAVEfmt '); dv.setUint32(16, 16, true); dv.setUint16(20, 1, true); dv.setUint16(22, 1, true);
  dv.setUint32(24, 22050, true); dv.setUint32(28, 44100, true); dv.setUint16(32, 2, true); dv.setUint16(34, 16, true); tag(36, 'data'); dv.setUint32(40, N * 2, true);
  for (let i = 0; i < N; i++) {
    const env = Math.min(1, i / 1500) * Math.min(1, (N - i) / 3000), v = noisy ? (rnd() * 2 - 1) * (0.6 + 0.4 * Math.sin(i / 1800)) : Math.sin((2 * Math.PI * f * i) / 22050) * (1 + 0.3 * Math.sin(i / 900)) / 1.3;
    dv.setInt16(44 + i * 2, Math.round(v * env * 9000), true);
  }
  const blob = new Blob([buf], { type: 'audio/wav' }); wavs.set(id, blob); return blob;
}

const urls = new Map();
export function draw(url) {
  const u = new URL(url, 'http://fake'), q = u.searchParams, seg = u.pathname.replace(API, '').split('/').filter(Boolean).map(decodeURIComponent);
  const on = ['dark', 'light', 'check'].includes(q.get('on')) ? q.get('on') : 'dark';
  if (seg[0] === 'things' && seg[2] === 'sound') {
    if (!urls.has(seg[1])) urls.set(seg[1], URL.createObjectURL(wav(seg[1])));
    return urls.get(seg[1]);
  }
  if (urls.has(url)) return urls.get(url);
  let out;
  if (seg[0] === 'things' && seg[2] === 'picture') {
    const side = num(q.get('side'), 320, 48, 1024), t = byId[seg[1]];
    if (!t) out = grey(side);
    else { const [c, ctx] = canvas(side, side); bg(ctx, 0, 0, side, side, on); thing(ctx, t, 0, 0, side, on, { person: q.get('person') === '1' && t.kind === 'model' }); out = c.toDataURL('image/png'); }
  } else if (seg[0] === 'sheet') {
    let ids = (q.get('ids') || '').split(',').map(s => s.trim()).filter(Boolean);
    if (q.get('variants') === '1' && ids.length === 1 && byId[ids[0]]) ids = [ids[0], ...familyOf(byId[ids[0]]).map(o => o.id)];
    out = sheet(ids.slice(0, 36), on, q.get('to_scale') === '1', num(q.get('cell'), 160, 48, 400));
  } else if (seg[0] === 'sets' && seg[2] === 'sheet') {
    const s = state.sets[seg[1]];
    out = s ? sheet(filled(s), on, q.get('to_scale') === '1', 160) : grey(160);
  } else out = grey(320, seg[0] === 'sheets' ? 'sheet' : '');
  if (seg[0] !== 'sets') urls.set(url, out);
  return out;
}
