"""rebuild.py and check_sizes.py on made-up packages: a whole run, then each thing they are to refuse or catch.
Leaves nothing behind.

python3 -I tools/rebuild/rebuild_test.py [AFK]   AFK: target/release/afk.

The runs with a real Godot ($GODOT, else godot on PATH) are skipped, and said to be, where there is none; the rest use
a stand-in for it.
"""
import gzip, io, json, os, shutil, struct, subprocess, sys, tarfile, tempfile, zlib

HERE = os.path.dirname(os.path.abspath(__file__))
AFK = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else HERE + '/../../target/release/afk')
GODOT = os.environ.get('GODOT') or shutil.which('godot')
top = os.path.realpath(tempfile.mkdtemp())
lib = top + '/lib'

def guid(c):
    return c * 32

def png(r, g, b):
    chunk = lambda k, d: struct.pack('>I', len(d)) + k + d + struct.pack('>I', zlib.crc32(k + d))
    rows = (b'\0' + bytes((r, g, b)) * 4) * 4
    return b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', 4, 4, 8, 2, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(rows)) + chunk(b'IEND', b'')

def material(name, picture):
    return ('%%YAML 1.1\n--- !u!21 &2100000\nMaterial:\n  m_Name: %s\n  m_SavedProperties:\n    m_TexEnvs:\n    - _MainTex:\n'
            '        m_Texture: {fileID: 2800000, guid: %s, type: 3}\n' % (name, picture)).encode()

def prefab(name, size, paint):
    """A box of Unity's own, wearing a material."""
    return ('%%YAML 1.1\n--- !u!1 &1\nGameObject:\n  m_Component:\n  - component: {fileID: 2}\n  m_Name: %s\n  m_IsActive: 1\n'
            '--- !u!4 &2\nTransform:\n  m_GameObject: {fileID: 1}\n  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}\n  m_LocalPosition: {x: 0, y: 0, z: 0}\n'
            '  m_LocalScale: {x: %g, y: %g, z: %g}\n  m_Father: {fileID: 0}\n'
            '--- !u!33 &3\nMeshFilter:\n  m_GameObject: {fileID: 1}\n  m_Mesh: {fileID: 10202, guid: 0000000000000000e000000000000000, type: 0}\n'
            '--- !u!23 &4\nMeshRenderer:\n  m_GameObject: {fileID: 1}\n  m_Enabled: 1\n  m_Materials:\n  - {fileID: 2100000, guid: %s, type: 2}\n' % ((name,) + size + (paint,))).encode()

def package(path, box):
    held = [('a', 'Assets/Own/%s.prefab' % box, prefab(box, (2, 1, 3), guid('b'))),
            ('b', 'Assets/Common/Paint/Used.mat', material('Used', guid('c'))),
            ('c', 'Assets/Common/Art/used.png', png(200, 20, 20)),
            ('d', 'Assets/Common/Paint/Unused.mat', material('Unused', guid('e'))),
            ('e', 'Assets/Common/Art/unused.png', png(20, 20, 200))]
    raw = io.BytesIO()
    with tarfile.open(fileobj=raw, mode='w', format=tarfile.USTAR_FORMAT) as t:
        for c, where, data in held:
            for kind, d in (('asset', data), ('asset.meta', ('fileFormatVersion: 2\nguid: %s\n' % guid(c)).encode()), ('pathname', where.encode())):
                i = tarfile.TarInfo('%s/%s' % (guid(c), kind))
                i.size = len(d)
                t.addfile(i, io.BytesIO(d))
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'wb') as f:
        f.write(gzip.compress(raw.getvalue(), mtime=0))

def tree(at):
    out = {}
    for d, _, fs in os.walk(at):
        out[os.path.relpath(d, at)] = None
        for f in fs:
            with open(os.path.join(d, f), 'rb') as h:
                out[os.path.relpath(os.path.join(d, f), at)] = h.read()
    return out

def text(path):
    try:
        with open(path, encoding='utf-8') as h:
            return h.read()
    except OSError:
        return ''

def write(path, what, mode=None):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w') as h:
        h.write(what)
    if mode:
        os.chmod(path, mode)
    return path

package(lib + '/toy-alpha/toy_v1_9.unitypackage', 'Old')
package(lib + '/toy-alpha/toy_v1_10.unitypackage', 'Crate')
write(lib + '/toy-alpha/._toy_v2.unitypackage', 'not a package')
package(lib + '/toy-anim-beta/beta.unitypackage', 'Barrel')
package(lib + '/other-gamma/gamma.unitypackage', 'Sack')
write(lib + '/toy-delta/._delta.unitypackage', 'what a Mac leaves beside a file')
config = write(top + '/config.json', json.dumps({'prefix': 'toy-', 'shared': ['Common'], 'folders': {'anim': 'animation'}, 'lines': {'Licence': 'made up for a test'}}))
library = tree(lib)

env = {k: v for k, v in os.environ.items() if k not in ('AFK_WORDS', 'AFK_SEEN', 'AFK_HOME', 'GODOT', 'FAKE')}
env['HOME'] = top + '/user'  # Godot keeps its own things there
os.makedirs(env['HOME'])

# a stand-in for Godot: FAKE says what goes wrong
fake = write(top + '/fake-godot', '''#!%s
import os, sys
a, bad = sys.argv[1:], os.environ.get('FAKE', '')
top = a[a.index('--path') + 1]
if '--import' in a:
    open(%r, 'a').write(top + '\\n')
    if bad == 'import': sys.exit(3)
    if bad == 'errors': print('ERROR: made up\\nERROR: 2 resources still in use at exit')
    sys.exit(0)
if bad == 'silent': sys.exit(0)
if bad == 'vanished': print("WARNING: node has vanished")
with open(a[-1], 'w') as out:
    for d, _, fs in os.walk(top):
        for f in fs:
            if f.endswith('.tscn'):
                p = 'res://' + os.path.relpath(os.path.join(d, f), top)
                tail = {'broken': 'BROKEN', 'empty': '1\\t1\\t1\\t12\\t0\\t1\\t1\\t0\\t0'}.get(bad, '2.000\\t1.000\\t3.000\\t12\\t0\\t1\\t0\\t0\\t1')
                out.write(p + '\\t' + tail + '\\n')
''' % (sys.executable, top + '/imported.txt'), 0o755)

def wrong(name, add):
    """An afk that leaves something in the project after migrating, to stand in for a conversion that lets code through."""
    return write(top + '/' + name, '''#!%s
import os, subprocess, sys
r = subprocess.run([%r, *sys.argv[1:]]).returncode
if sys.argv[1] == 'migrate':
    top = sys.argv[3]
    %s
sys.exit(r)
''' % (sys.executable, AFK, add), 0o755)

def run(work, *more, godot=fake, afk=AFK, source=lib, conf=config, bad='', packs=()):
    cmd = [sys.executable, '-I', HERE + '/rebuild.py', '--from', source, '--work', work, '--afk', afk, '--godot', godot, '--free', '0', *(['--config', conf] if conf else []), *more, *packs]
    r = subprocess.run(cmd, env=dict(env, FAKE=bad), capture_output=True, text=True, timeout=600)
    return r.returncode, r.stdout + r.stderr

def row(out, pack):
    return next((l for l in out.split('\n') if l.startswith(pack + '\t')), '')

fails = []
def check(what, ok, said=''):
    print(('ok   ' if ok else 'FAIL ') + what)
    if not ok:
        fails.append(what)
        print(said[-1500:])

# a whole run, by the real Godot if there is one
for real in ([True] if GODOT else []) + [False]:
    by = 'Godot' if real else 'the stand-in'
    godot = GODOT if real else fake
    work, dest = '%s/work-%d' % (top, real), '%s/dest-%d' % (top, real)
    code, out = run(work, '--dest', dest, godot=godot)
    a, b = row(out, 'toy-alpha'), row(out, 'toy-anim-beta')
    check(by + ': both packages are built and checked', code == 0 and '\tdone\t' in a and '\tdone\t' in b and 'scenes 1\tbroken 0\tempty 0' in a and '2 packs, 0 to look at' in out, out + text(work + '/logs/toy-alpha/check.log'))
    check(by + ': a name outside the prefix is left out', not row(out, 'other-gamma') and not os.path.exists(work + '/lib/other-gamma'), out)
    p = dest + '/toy-alpha'
    check(by + ': the newest package is the one converted', os.path.isfile(p + '/Own/Crate.tscn') and not os.path.exists(p + '/Own/Old.tscn'), out)
    check(by + ': a word of the name picks the folder', os.path.isfile(dest + '/animation/toy-anim-beta/Own/Barrel.tscn'), out)
    check(by + ': what is used of a shared folder stays', os.path.isfile(p + '/Common/Paint/Used.tres') and os.path.isfile(p + '/Common/Art/used.png'), out)
    check(by + ': what is not used of it goes', not os.path.exists(p + '/Common/Paint/Unused.tres') and not os.path.exists(p + '/Common/Art/unused.png') and 'kept 2\tremoved 2' in a, out)
    md = text(p + '/PACK.md')
    check(by + ': PACK.md has the version, the lines given and the original', all(s in md for s in ('# toy-alpha\n', '**Version:** 1.10', '**Licence:** made up for a test', '`lib/toy-alpha/toy_v1_10.unitypackage`', '1 scenes load in Godot, 0 broken', '(2 of 4)')), md)
    check(by + ': no cache or part folder is copied', not os.path.exists(p + '/.godot') and not os.path.exists(dest + '/.toy-alpha.part'), out)
    check(by + ': the log has a line a package', text(work + '/log.tsv').count('\tdone\t') == 2, text(work + '/log.tsv'))
    check(by + ': the library is only read', tree(lib) == library, out)
    code, out = run(work, '--dest', dest, godot=godot)
    check(by + ': what is done is not done again', code == 0 and '\thave\t' in row(out, 'toy-alpha') and '\thave\t' in row(out, 'toy-anim-beta'), out)
    if real:
        home = top + '/afk-home'
        for args in (['add', dest], ['index']):
            r = subprocess.run([AFK, *args], env=dict(env, AFK_HOME=home), capture_output=True, text=True)
            check('afk ' + args[0] + ' reads the projects', r.returncode == 0, r.stdout + r.stderr)
        def sizes(*packs):
            before = tree(home)
            r = subprocess.run([sys.executable, '-I', HERE + '/check_sizes.py', work, '--home', home, *packs], env=env, capture_output=True, text=True)
            assert tree(home) == before, 'check_sizes wrote in the home'
            return r.returncode, r.stdout + r.stderr
        code, out = sizes()
        check('sizes: afk and Godot agree', code == 0 and '2 packs: 2 agree, 0 differ' in out, out)
        tsv = work + '/logs/toy-alpha/check.tsv'
        was = text(tsv)
        c = was.split('\t')
        c[2] = '%.3f' % (float(c[2]) * 2)
        write(tsv, '\t'.join(c))
        code, out = sizes()
        check('sizes: a size that differs is said', code == 1 and '1 agree, 1 differ' in out and 'toy-alpha crate: afk' in out, out)
        write(tsv, was.replace('Crate', 'Chest'))
        code, out = sizes('toy-alpha')
        check('sizes: a scene the index lacks is said, and nothing compared is no pass', code == 1 and '1 not in the index' in out, out)
        code, out = sizes('toy-nothing')
        check('sizes: a pack with no result is said', code == 1 and 'no check.tsv for: toy-nothing' in out, out)

# which scenes check_sizes.py compares, and with which asset: an index and results written by hand
home, work = top + '/hand-home', top + '/hand-work'
cols = 'id kind name pack w h d source paths'.split()
assets = [('crate', 'a', '1', '1', '1', 'a/Deep/Er/Crate.fbx'), ('crate', 'a', '2', '2', '2', 'a/Crate.fbx|a/Other/Thing.prefab'),
          ('crate', 'b', '9', '9', '9', 'b/Crate.fbx'), ('sack', 'a', '0.00', '0.00', '0.00', 'a/Sack.fbx'), ('flat', 'a', '5', '5', '5', 'a/Flat.prefab')]
write(home + '/index.tsv', '#' + '\t'.join(cols) + '\n' + ''.join('\t'.join(['00000000', 'model', n, p, w, h, d, 'lib', at]) + '\n' for n, p, w, h, d, at in assets))
scene = lambda path, size, meshes: '\t'.join(['res://' + path, size, size, size, '12', '0', meshes, '0', '0', '0']) + '\n'
write(work + '/logs/a/check.tsv', scene('X/Crate.tscn', '2.040', '1') + scene('Sack.tscn', '1.000', '1') + scene('Flat.tscn', '1.000', '0') + 'res://Crate_bad.tscn\tBROKEN\n')
r = subprocess.run([sys.executable, '-I', HERE + '/check_sizes.py', work, '--home', home], env=env, capture_output=True, text=True)
check('sizes: the nearest the top of its own pack, within the margin; no size, no mesh and broken said apart',
      r.returncode == 0 and 'a: 1 agree, 0 differ, 1 no size, 0 not in the index' in r.stdout, r.stdout + r.stderr)

# what is said of a project that is not sound
for bad, said in (('import', 'import 1 failed (3)'), ('silent', 'check failed (no result)'), ('broken', 'broken 1'), ('empty', 'empty 1'), ('vanished', 'lost 1')):
    code, out = run('%s/bad-%s' % (top, bad), bad=bad, packs=['toy-alpha'])
    check('a project with a fault is said: ' + bad, code == 1 and said in row(out, 'toy-alpha') and '1 to look at' in out, out)
code, out = run(top + '/bad-errors', bad='errors', packs=['toy-alpha'])
check("Godot's errors are counted, those of a headless exit left out", code == 0 and 'errors 1' in row(out, 'toy-alpha'), out)

for n, (add, found) in enumerate((("open(top + '/Own/run.gd', 'w').write('extends Node')", 'Own/run.gd'),
                                  ("open(top + '/Own/Crate.tscn', 'a').write('\\n[sub_resource type=\"GDScript\" id=\"s\"]\\n')", 'Own/Crate.tscn'),
                                  ("open(top + '/Own/held.res', 'w').write('RSRC')", 'Own/held.res'))):
    write(top + '/imported.txt', '')
    code, out = run('%s/code-%d' % (top, n), afk=wrong('code-afk-%d' % n, add), packs=['toy-alpha'])
    check('code is not given to Godot: ' + found, code == 1 and 'has code in it: ' + found in out and not text(top + '/imported.txt'), out)

# a failed build forgets what was said of the one before it
work = top + '/again'
run(work, packs=['toy-alpha'])
code, out = run(work, '--redo', bad='import', packs=['toy-alpha'])
code, out = run(work, packs=['toy-alpha'])
check('after a redo that failed, the pack is built again', code == 0 and '\tdone\t' in row(out, 'toy-alpha'), out)
check('what the earlier build left is moved aside', len(os.listdir(work + '/old')) >= 1, out)
code, out = run(work, conf=write(top + '/other.json', '{"prefix": "toy-"}'), packs=['toy-alpha'])
check('other shared folders build the pack again', code == 0 and '\tdone\t' in row(out, 'toy-alpha') and os.path.isfile(work + '/lib/toy-alpha/Common/Paint/Unused.tres'), out)

# a destination is never written over
dest = top + '/kept'
write(dest + '/toy-alpha/mine.txt', 'mine')
code, out = run(top + '/over', '--dest', dest, packs=['toy-alpha'])
check('a folder that is there is left as it is', code == 1 and 'there already' in out and tree(dest + '/toy-alpha') == {'.': None, 'mine.txt': b'mine'}, out)
check('and no part folder is left beside it', not os.path.exists(dest + '/.toy-alpha.part'), out)
code, out = run(top + '/over', '--dest', dest, '--redo', packs=['toy-alpha'])
check('and by --redo too', code == 1 and tree(dest + '/toy-alpha') == {'.': None, 'mine.txt': b'mine'}, out)
shutil.rmtree(dest + '/toy-alpha')
write(dest + '/.toy-alpha.part/half', 'half')
code, out = run(top + '/over', '--dest', dest, packs=['toy-alpha'])
check('a copy that stopped is finished', code == 0 and os.path.isfile(dest + '/toy-alpha/PACK.md') and not os.path.exists(dest + '/toy-alpha/half') and not os.path.exists(dest + '/.toy-alpha.part'), out)
away = top + '/away'
write(away + '/mine.txt', 'mine')
os.makedirs(top + '/linked')
os.symlink(away, top + '/linked/.toy-alpha.part')
code, out = run(top + '/over2', '--dest', top + '/linked', packs=['toy-alpha'])
check('a part folder that is a link is not written through', code == 1 and tree(away) == {'.': None, 'mine.txt': b'mine'}, out)
os.makedirs(top + '/linked2')
os.symlink(lib + '/other-gamma', top + '/linked2/animation')
code, out = run(top + '/over3', '--dest', top + '/linked2', packs=['toy-anim-beta'])
check('a folder that leads into the library is not written through', code == 1 and 'not copied' in out and tree(lib) == library, out)

# what is refused before anything is written
for what, more, kw, said in (
        ('--work inside --from', (), {'work': lib + '/work'}, 'must be apart'),
        ('--dest inside --from', ('--dest', lib + '/out'), {}, 'must be outside'),
        ('--dest inside --work', ('--dest', top + '/no/out'), {}, 'must be outside'),
        ('a key no config has', (), {'conf': write(top + '/c1.json', '{"shard": []}')}, 'no keys but'),
        ('a shared folder that is everything', (), {'conf': write(top + '/c2.json', '{"shared": ["/"]}')}, 'list of folders'),
        ('a folder that leads out of DEST', (), {'conf': write(top + '/c3.json', '{"folders": {"a": ".."}}')}, 'one folder name'),
        ('a line of two lines', (), {'conf': write(top + '/c4.json', '{"lines": {"a": "b\\nc"}}')}, 'one line of text'),
        ('a pack that is not there', (), {'packs': ['toy-none']}, 'no Unity package for: toy-none'),
        ('a prefix nothing has', (), {'conf': write(top + '/c5.json', '{"prefix": "zz"}')}, 'no NAME/*.unitypackage'),
        ('a Godot that is not there', (), {'godot': top + '/none'}, 'no godot')):
    work = kw.pop('work', top + '/no')
    code, out = run(work, *more, **kw)
    check('refused: ' + what, code == 1 and said in out and not os.path.exists(work) and tree(lib) == library, out)
code, out = run(top + '/full', '--free', '1e12', packs=['toy-alpha'])
check('no package is started with too little room', code == 1 and 'stopped: less than' in out and not os.path.exists(top + '/full/lib/toy-alpha'), out)

shutil.rmtree(top)
if not GODOT:
    print('skip the runs with a real Godot, and check_sizes.py against a real index: no Godot')
print('%d failed' % len(fails) if fails else 'all ok')
sys.exit(bool(fails))
