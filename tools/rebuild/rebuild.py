#!/usr/bin/env python3
"""Builds Godot projects from a folder of Unity packages, one project a package, and checks that every scene loads.

python3 -I tools/rebuild/rebuild.py --from LIBRARY --work DIR [--dest DIR] [--config FILE] [PACK...]

--from    a folder holding NAME/*.unitypackage (the last of a folder's packages by name and version is taken). Only read.
--work    a local folder for the projects, logs and results, kept for later runs
--dest    also copy each finished project to DEST/NAME. A folder that is there already is left as it is.
--config  a JSON file of what is true of one library only. Keep it outside this repository. Every key may be left out:
          {"prefix": "abc-",                    only the packages whose folder name starts so
           "shared": ["Vendor/Common/"],        folders many packages repeat: a project keeps what its own files use of them
           "folders": {"anim": "animation"},    a word of a pack's name (between - or _): the folder of DEST it goes in
                                                (afk takes models, animation, ui, vfx and the like for kinds, so the
                                                pack keeps its name; under any other folder it is that folder's)
           "lines": {"Licence": "..."}}         more lines for each project's PACK.md
--redo    build the named packages again (all of them if none is named)
--afk     the afk to convert with (else the one on PATH, else this repository's release build)
--godot   the Godot to import and check with (else $GODOT, else godot on PATH)
--jobs    packages at once (3)
--free    stop starting packages when DIR has less room than this many GB (25)

A package is converted with `afk migrate`, trimmed, imported twice by Godot, and every scene is loaded by check.gd
beside this file. A project holding code (a script file, a script inside a scene, a binary resource) is not given to
Godot. A package whose file, afk version and shared folders are as before is not built again, so a stopped run goes on
where it was. One line a package, also added to DIR/log.tsv: name, how it ended, counts. WORK/logs/NAME/check.tsv has
a line a scene (see check.gd); check_sizes.py compares those sizes with afk's.

Exits 1 if a package did not finish or has a broken scene, an empty mesh or a change Godot dropped.
"""
import argparse
import datetime
import json
import os
import re
import shutil
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
PROJECT = 'config_version=5\n\n[application]\nconfig/name=%s\n\n[rendering]\nrenderer/rendering_method="gl_compatibility"\n'
# what Godot could run, or could hold something it would run: none of it comes out of a conversion
CODE = ('.gd', '.cs', '.gdc', '.gdextension', '.dll', '.dylib', '.so', '.res', '.scn')
SCRIPT = re.compile(r'type="(GDScript|CSharpScript|Script)"')
TEXT = ('.tscn', '.tres', '.import', '.gdshader')


def settings(path):
    c = {'prefix': '', 'shared': [], 'folders': {}, 'lines': {}}
    if not path:
        return c
    try:
        with open(path, encoding='utf-8') as f:
            given = json.load(f)
    except (OSError, ValueError) as e:
        sys.exit('%s: %s' % (path, e))
    if not isinstance(given, dict) or set(given) - set(c):
        sys.exit('%s: an object with no keys but %s' % (path, ', '.join(c)))
    c.update(given)
    word = lambda x: isinstance(x, str) and x and '\n' not in x
    table = lambda x: isinstance(x, dict) and all(word(k) and word(v) for k, v in x.items())
    if not isinstance(c['prefix'], str):
        sys.exit(path + ': prefix is a string')
    if not isinstance(c['shared'], list) or not all(word(s) and s.strip('/') for s in c['shared']):
        sys.exit(path + ': shared is a list of folders')
    c['shared'] = [s.strip('/') + '/' for s in c['shared']]
    if not table(c['folders']) or any(v in ('.', '..') or '/' in v or '\\' in v for v in c['folders'].values()):
        sys.exit(path + ': folders gives a word one folder name')
    if not table(c['lines']):
        sys.exit(path + ': lines gives a title one line of text')
    return c


def newest(name):
    """Sorts v1_9 before v1_10."""
    return [int(x) if i % 2 else x.lower() for i, x in enumerate(re.split(r'(\d+)', name))]


def packages(top, prefix, names):
    out = []
    for d in sorted(os.listdir(top)):
        at = os.path.join(top, d)
        if d.startswith('.') or not d.startswith(prefix) or not os.path.isdir(at) or (names and d not in names):
            continue
        have = [f for f in os.listdir(at) if f.lower().endswith('.unitypackage') and not f.startswith('._')]
        if have:
            out.append((d, os.path.join(at, max(have, key=newest))))
    missing = set(names) - {p for p, _ in out}
    if missing:
        sys.exit('no Unity package for: ' + ', '.join(sorted(missing)))
    if not out:
        sys.exit('no NAME/*.unitypackage in %s%s' % (top, prefix and ' with a name starting ' + prefix))
    return out


def files(top):
    for d, dirs, fs in os.walk(top):
        dirs[:] = [x for x in dirs if x != '.godot' and not x.startswith('.afk')]
        for f in fs:
            yield os.path.relpath(os.path.join(d, f), top).replace(os.sep, '/')


def read(path):
    with open(path, encoding='utf-8', errors='replace') as h:
        return h.read()


def trim(top, folders):
    """Remove the files of the shared folders that nothing of the pack's own leads to. Returns (kept, removed)."""
    every = set(files(top))
    shared = {f for f in every if f.startswith(tuple(folders))} if folders else set()
    if not shared or len(shared) == len([f for f in every if '/' in f]):
        return len(shared), 0  # a pack that is the shared set itself keeps it
    refs, made = {}, {}
    for f in every:
        if not f.endswith(TEXT):
            continue
        t = read(os.path.join(top, f))
        refs[f] = set(re.findall(r'res://([^"\n]+)', t))
        if f.endswith('.import'):
            for m in re.findall(r'"save_to_file/path": "res://([^"]+)"', t):
                made[m] = f[:-7]  # a mesh Godot will write when it imports this model
    todo = [f for f in every if f not in shared]
    seen = set(todo)
    while todo:
        f = todo.pop()
        for r in refs.get(f, set()) | refs.get(f + '.import', set()):
            for x in (r, made.get(r)):
                if x and x in every and x not in seen:
                    seen.add(x)
                    todo.append(x)
        if f + '.import' in every:
            seen.add(f + '.import')
    gone = [f for f in shared if f not in seen]
    for f in gone:
        os.remove(os.path.join(top, f))
    for d, _, _ in sorted(os.walk(top), reverse=True):
        if d != top and not os.listdir(d):
            os.rmdir(d)
    return len(shared) - len(gone), len(gone)


def code(top):
    """The first file of a project that is code or holds some, else nothing."""
    for f in sorted(files(top)):
        low = f.lower()
        if low.endswith(CODE) or (low.endswith(TEXT) and SCRIPT.search(read(os.path.join(top, f)))):
            return f
    return None


def run(cmd, log, seconds, cwd=None, env=None):
    with open(log, 'w') as h:
        try:
            return subprocess.run(cmd, stdin=subprocess.DEVNULL, stdout=h, stderr=subprocess.STDOUT, timeout=seconds, cwd=cwd, env=env).returncode
        except subprocess.TimeoutExpired:
            return 'timeout'


def errors(log):
    """Godot's errors, the ones that only say the window or the exit was headless left out."""
    return [l.strip() for l in read(log).split('\n') if re.match(r'(SCRIPT )?ERROR:', l) and 'still in use at exit' not in l and 'leaked' not in l]


def lost(log):
    """Changes to the insides of a held scene that Godot drops, with only a warning, because nothing is at their path."""
    return sum('has vanished' in l for l in read(log).split('\n'))


def check(tsv):
    s = {'scenes': 0, 'broken': 0, 'empty': 0, 'bare': 0}
    for line in read(tsv).split('\n'):
        if not line:
            continue
        c = line.split('\t')
        s['scenes'] += 1
        if c[1] == 'BROKEN':
            s['broken'] += 1
            continue
        s['empty'] += int(c[7]) > 0
        s['bare'] += int(c[8]) > 0
    return s


def pack_md(pack, package, a, s):
    base = os.path.basename(package)
    ver = re.search(r'_v(\d+(?:[_.]\d+)*)', base)
    out = ['# ' + pack, '', '- **Version:** ' + (ver.group(1).replace('_', '.') if ver else 'unknown')]
    out += ['- **%s:** %s' % kv for kv in a.config['lines'].items()]
    out += ['- **Formats:** Godot project, converted from the Unity package',
            '- **Added:** %s' % datetime.date.today(),
            '- **Original:** `%s`' % os.path.relpath(package, os.path.dirname(a.source)),
            '- **Converted by:** `tools/rebuild/rebuild.py` with %s; what did not cross is in `migration.txt`' % a.version,
            '- **Checked:** %(scenes)d scenes load in Godot, %(broken)d broken, %(empty)d with an empty mesh, %(lost)d changes lost' % s]
    if s['kept'] + s['removed']:
        out.append('- **Shared files:** only those of the shared folders that this pack uses (%d of %d)' % (s['kept'], s['kept'] + s['removed']))
    return '\n'.join(out) + '\n'


def folder(pack, folders):
    return next((folders[w] for w in re.split(r'[-_ ]+', pack) if w in folders), '')


def copy(top, pack, a, log):
    """A finished project to DEST, whole or not at all. Gives (where it is, nothing) or (nothing, why not)."""
    into = os.path.join(a.dest, folder(pack, a.config['folders']))
    final, part = os.path.join(into, pack), os.path.join(into, '.%s.part' % pack)
    if os.path.lexists(final):
        return None, 'not copied, there already: ' + final
    if os.path.islink(part) or inside(os.path.realpath(into), a.source):
        return None, 'not copied, a link leads elsewhere: ' + into
    os.makedirs(into, exist_ok=True)
    # --delete reaches only into the part folder, which holds what an earlier copy of this pack left
    r = run(['rsync', '-a', '--delete', '--exclude', '.godot', '--exclude', '.DS_Store', top + '/', part + '/'], log, 7200)
    if r != 0:
        return None, 'copy failed (%s)' % r
    if os.path.lexists(final):
        return None, 'not copied, there already: ' + final
    os.rename(part, final)
    return final, None


def build(pack, package, a):
    top, logs = '%s/lib/%s' % (a.work, pack), '%s/logs/%s' % (a.work, pack)
    state = '%s/state/%s.json' % (a.work, pack)
    stamp = [os.path.basename(package), os.path.getsize(package), a.version, a.config['shared']]
    was = None
    if os.path.exists(state) and not a.redo:
        was = json.loads(read(state))
        if was['stamp'] != stamp:
            was = None
    target = a.dest and os.path.join(a.dest, folder(pack, a.config['folders']), pack)
    if was and (not a.dest or (was['copied'] == target and os.path.isdir(target))):
        return was | {'pack': pack, 'said': 'have'}
    t0 = time.time()
    if not was:
        # what is said of an earlier build is no longer true once this one starts
        if os.path.exists(state):
            os.remove(state)
        os.makedirs(top, exist_ok=True)
        os.makedirs(logs, exist_ok=True)
        if os.listdir(top):  # what an earlier try left
            os.makedirs(a.work + '/old', exist_ok=True)
            os.rename(top, '%s/old/%s-%d' % (a.work, pack, time.time_ns()))
            os.makedirs(top)
        env = os.environ | {'AFK_HOME': a.work + '/afk-home'}
        r = run([a.afk, 'migrate', package, top, '--to', 'godot', '--force'], logs + '/migrate.log', 1800, env=env)
        if r != 0:
            return {'pack': pack, 'said': 'migrate failed (%s)' % r}
        kept, removed = trim(top, a.config['shared'])
        found = code(top)
        if found:
            return {'pack': pack, 'said': 'has code in it: ' + found}
        with open(top + '/project.godot', 'w', encoding='utf-8') as h:
            h.write(PROJECT % json.dumps(pack, ensure_ascii=False))
        for k in (1, 2):  # Godot writes the meshes the scenes name on the first
            r = run([a.godot, '--headless', '--path', top, '--import'], '%s/import%d.log' % (logs, k), 3600, cwd=top)
            if r != 0:
                return {'pack': pack, 'said': 'import %d failed (%s)' % (k, r)}
        tsv = logs + '/check.tsv'
        if os.path.exists(tsv):
            os.remove(tsv)
        r = run([a.godot, '--headless', '--path', top, '-s', HERE + '/check.gd', '--', tsv], logs + '/check.log', 1800, cwd=top)
        if r != 0 or not os.path.isfile(tsv):
            return {'pack': pack, 'said': 'check failed (%s)' % (r or 'no result')}
        was = check(tsv) | {'stamp': stamp, 'kept': kept, 'removed': removed, 'copied': '', 'lost': lost(logs + '/check.log'),
                            'files': sum(1 for _ in files(top)), 'errors': len(errors(logs + '/import2.log')) + len(errors(logs + '/check.log'))}
        with open(top + '/PACK.md', 'w', encoding='utf-8') as h:
            h.write(pack_md(pack, package, a, was))
        save(state, was)
    if a.dest:
        at, why = copy(top, pack, a, logs + '/copy.log')
        if why:
            return was | {'pack': pack, 'said': why}
        was['copied'] = at
        save(state, was)
    return was | {'pack': pack, 'said': 'done', 'seconds': round(time.time() - t0)}


def save(path, what):
    with open(path + '.new', 'w') as h:
        json.dump(what, h)
    os.replace(path + '.new', path)


def inside(path, top):
    return os.path.commonpath([path, top]) == top


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument('packs', nargs='*', metavar='PACK')
    p.add_argument('--from', dest='source', required=True)
    p.add_argument('--work', required=True)
    p.add_argument('--dest')
    p.add_argument('--config')
    built = os.path.join(HERE, '..', '..', 'target', 'release', 'afk')
    p.add_argument('--afk', default=shutil.which('afk') or built)
    p.add_argument('--godot', default=os.environ.get('GODOT') or shutil.which('godot'))
    p.add_argument('--jobs', type=int, default=3)
    p.add_argument('--free', type=float, default=25)
    p.add_argument('--redo', action='store_true')
    a = p.parse_intermixed_args()  # names may follow options, on an older Python too
    a.source = os.path.realpath(a.source)
    if not os.path.isdir(a.source):
        sys.exit('no such folder: ' + a.source)
    a.work = os.path.realpath(a.work)
    a.dest = a.dest and os.path.realpath(a.dest)
    if inside(a.work, a.source) or inside(a.source, a.work):
        sys.exit('--work and --from must be apart')
    if a.dest and (inside(a.dest, a.source) or inside(a.dest, a.work) or inside(a.work, a.dest)):
        sys.exit('--dest must be outside --from and apart from --work')
    for name in ('afk', 'godot'):
        found = getattr(a, name) and shutil.which(getattr(a, name))
        if not found:
            sys.exit('no %s: say where with --%s' % (name, name))
        setattr(a, name, os.path.abspath(found))
    a.config = settings(a.config)
    todo = packages(a.source, a.config['prefix'], a.packs)
    for d in ('lib', 'logs', 'state', 'afk-home'):
        os.makedirs('%s/%s' % (a.work, d), exist_ok=True)
    a.version = subprocess.run([a.afk, '--version'], capture_output=True, text=True).stdout.strip() or 'afk of an unknown version'

    def one(x):
        if shutil.disk_usage(a.work).free < a.free * (1 << 30):
            return {'pack': x[0], 'said': 'stopped: less than %g GB free' % a.free}
        try:
            return build(*x, a)
        except Exception as e:
            return {'pack': x[0], 'said': 'failed: %s: %s' % (type(e).__name__, e)}

    bad = 0
    with ThreadPoolExecutor(max(a.jobs, 1)) as ex, open(a.work + '/log.tsv', 'a', encoding='utf-8', errors='surrogateescape') as log:
        for r in ex.map(one, todo):
            counts = ('scenes', 'broken', 'empty', 'bare', 'lost', 'errors', 'files', 'kept', 'removed', 'seconds')
            line = '\t'.join([r['pack'], ' '.join(r['said'].split())] + ['%s %s' % (k, r[k]) for k in counts if k in r])
            print(line, flush=True)
            print(line, file=log, flush=True)
            bad += r['said'] not in ('have', 'done') or r.get('broken', 0) + r.get('empty', 0) + r.get('lost', 0) > 0
    print('%d packs, %d to look at' % (len(todo), bad))
    return int(bad > 0)


if __name__ == '__main__':
    sys.exit(main())
