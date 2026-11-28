"""trial.py on made-up files: a quiet run, then each thing it is to catch. Leaves nothing behind.

python3 -I tools/trial_test.py [AFK [TRIAL]]   AFK: target/release/afk; TRIAL: the trial.py beside this file.
"""
import os, shutil, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
AFK = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else HERE + '/../target/release/afk')
TOOL = sys.argv[2] if len(sys.argv) > 2 else HERE + '/trial.py'
top = tempfile.mkdtemp()
lib, real, link = top + '/lib', top + '/real-home', top + '/linked-home'
obj = ''.join('v %d %d %d\n' % (i, i % 7, i % 3) for i in range(600)) + 'f 1 2 3\n'

def pack(name, file='rock'):
    os.makedirs('%s/%s/models' % (lib, name), exist_ok=True)
    open('%s/%s/models/%s.obj' % (lib, name, file), 'w').write(obj if file == 'rock' else obj + 'f 2 3 4\n')

env = {k: v for k, v in os.environ.items() if k not in ('AFK_WORDS', 'AFK_SEEN')}
def afk(*a):
    subprocess.run([AFK, *a], env=dict(env, AFK_HOME=real), check=True, capture_output=True)

def snapshot():
    return {n: open(real + '/' + n, 'rb').read() for n in sorted(os.listdir(real)) if os.path.isfile(real + '/' + n)}

def trial(n, source, program=AFK):
    r = subprocess.run([sys.executable, '-I', TOOL, program, '%s/t%d' % (top, n), '--from', source], env=env, capture_output=True, text=True)
    return r.returncode, r.stdout + r.stderr

fails = []
def check(what, ok, said):
    print(('ok   ' if ok else 'FAIL ') + what)
    if not ok:
        fails.append(what)
        print(said[-900:])

for n in ('bravo', 'charlie'):
    pack(n)
pack('charlie', 'tree')
afk('add', lib)
afk('index')
os.symlink(real, link)
before = snapshot()

code, out = trial(1, link)
check('nothing to say', code == 0 and 'nothing lost' in out, out)
check('the home copied through a link is a real folder', not os.path.islink(top + '/t1'), out)
check('the home it copied is untouched', snapshot() == before, out)

# a read the program would keep but would not make again
L = open(real + '/facts.tsv').read().split('\n')
c = L[0].split('\t'); c[6] = '999'; L[0] = '\t'.join(c)
open(real + '/facts.tsv', 'w').write('\n'.join(L))
code, out = trial(2, real)
check('a stale read is caught', code == 1 and 'would not be read again' in out and 'tris' in out, out)
open(real + '/facts.tsv', 'wb').write(before['facts.tsv'])

# an id that moves, and a described line that goes with it
head = open(real + '/index.tsv').read().split('\n')
rock = next(l.split('\t')[0] for l in head[1:] if '\trock\t' in l)
os.makedirs(real + '/words')
open(real + '/words/someone.tsv', 'w').write(rock + '\twhat: a rock\n')
pack('alpha')
code, out = trial(3, real)
check('a new id that the old one still answers for is said, and is no fault', code == 0 and 'still answer to the one they had: 1' in out, out)

# a program that changes the file it wrote after indexing, to stand in for one that gets ids wrong
def wrong(name, change):
    at = top + '/' + name
    open(at, 'w').write('''#!%s
import os, subprocess, sys
subprocess.run([%r, *sys.argv[1:]], check=True)
p = os.environ['AFK_HOME'] + '/index.tsv'
L = open(p).read().split('\\n')
%s
open(p, 'w').write('\\n'.join(L))
''' % (sys.executable, AFK, change))
    os.chmod(at, 0o755)
    return at

# one that forgets the ids an asset answered to
forgetful = wrong('forgetful-afk', '''for n in range(1, len(L)):
    c = L[n].split('\\t')
    if len(c) > 25:
        c[25] = ''
        L[n] = '\\t'.join(c)''')
code, out = trial(7, real, forgetful)
# the rock's own id goes, and the one it answered to for the other pack that has it
check('a moved id is caught', code == 1 and 'under another id: 2' in out and '\n  %s bravo rock' % rock in out, out)
check('the described line left behind is caught', 'described lines that now name nothing: 1' in out, out)
# ids only answered to, not its own, are held to as well
afk('index')
code, out = trial(8, real, forgetful)
check('another id that stops answering is caught', code == 1 and 'under another id: 2' in out and '\n  %s alpha rock' % rock in out, out)
shutil.rmtree(lib + '/alpha')
afk('index')

# a file that is gone, and a measurement that is lost
os.remove(lib + '/charlie/models/tree.obj')
code, out = trial(4, real)
check('a vanished asset is caught', code == 1 and 'gone with their files: 1' in out, out)
pack('charlie', 'tree')
open(lib + '/charlie/models/tree.obj', 'w').write('nothing here\n')
code, out = trial(5, real)
check('a lost measurement is caught', code == 1 and 'lost a measurement: 1' in out, out)

# an id two assets come to share: a program that gives the second asset the first one's id after indexing
clash = wrong('clashing-afk', '''a, b = L[1].split('\\t'), L[2].split('\\t')
b[0] = a[0]
L[2] = '\\t'.join(b)''')
pack('charlie', 'tree')
code, out = trial(6, real, clash)
check('an id two assets come to share is caught', code == 1 and 'came to share: 1' in out, out)

# as afk looks one up, an asset's own id comes before another's other id
afk('index')
also = wrong('also-afk', '''a, b = L[1].split('\\t'), L[2].split('\\t')
b[25:] = [a[0]]
L[2] = '\\t'.join(b)''')
code, out = trial(9, real, also)
check('an own id is looked up before another asset\'s other id', code == 0 and 'still answer' not in out, out)

code, out = trial(1, real)
check('a folder that is there is refused', code != 0 and 'is there already' in out, out)
r = subprocess.run([sys.executable, '-I', TOOL, AFK, real + '/in', '--from', link], env=env, capture_output=True, text=True)
check('a copy inside the home is refused', r.returncode != 0 and 'inside the home' in r.stderr and not os.path.exists(real + '/in'), r.stderr)
shutil.rmtree(top)
sys.exit(1 if fails else 0)
