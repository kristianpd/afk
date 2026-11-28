"""Indexes a copy of a home with another afk and says what changed, before that afk is let near the home itself.

python3 -I tools/trial.py AFK DIR [--from HOME] [--sample N]

AFK: the program to try (target/release/afk). DIR: a folder to make for the copy; it must not exist yet.
HOME: the home to copy, else $AFK_HOME, else ~/.afk. It and the library are only read.
N (600): how many files that AFK would leave as measured are measured again all the same.

Says: assets an id no longer names, ids that two assets came to share, assets that lost a size, triangles or colliders,
ids in words/ that no longer name anything, and files that read differently now although AFK would not have read them again (raise their reader's
version in src/facts/mod.rs). Exits 1 if there is any of these. How many assets have a new id and still answer to
the one they had (the also_ids column) is said too, and is no fault.
"""
import argparse, collections, os, random, shutil, subprocess, sys

# a facts line: key, size, mtime, then these
FACTS = 'w h d tris colliders lods ms px py textures err tags print ver parts core'.split()


def lines(path):
    try:
        with open(path, encoding='utf-8', errors='surrogateescape', newline='') as f:
            return [l for l in f.read().split('\n') if l]
    except FileNotFoundError:
        return []


def facts(home):
    """The last line of each file, as afk reads them."""
    return {l.split('\t', 1)[0]: l.split('\t') for l in lines(home + '/facts.tsv')}


def index(home):
    all_ = lines(home + '/index.tsv')
    if not all_:
        sys.exit('no index in ' + home)
    col = all_[0].lstrip('#').split('\t')
    return [dict(zip(col, l.split('\t'))) for l in all_[1:]]


def by_id(rows):
    """An id may name two assets: it is 32 bits of a hash."""
    out = collections.defaultdict(list)
    for r in rows:
        out[r['id']].append(r)
    return out


def others(r):
    return [i for i in r.get('also_ids', '').split(',') if i]


def answers(rows):
    """What each id names, as afk looks one up: the assets whose own it is, else those that answer to it."""
    also = collections.defaultdict(list)
    for r in rows:
        for i in others(r):
            also[i].append(r)
    return dict(also, **by_id(rows))


def files(r):
    return [p if p.startswith(':') else ':%s/%s' % (r['source'], p) for p in r['paths'].split('|')]


def differs(a, b):
    """What two reads of one unchanged file disagree on. Sizes a rounding apart are one size."""
    a, b = (dict(zip(FACTS, x[3:])) for x in (a, b))
    out = []
    for k in FACTS:
        x, y = a.get(k, ''), b.get(k, '')
        if k == 'ver' or x == y:
            continue
        if k in ('w', 'h', 'd') and abs(float(x or 0) - float(y or 0)) <= 0.011:
            continue
        out.append(k)
    return out


def said(home, ids):
    """Lines of words/ whose id names no asset."""
    out = set()
    d = home + '/words'
    for n in sorted(os.listdir(d)) if os.path.isdir(d) else []:
        out |= {(n, l.split('\t', 1)[0]) for l in lines(d + '/' + n) if not l.startswith('#') and l.split('\t', 1)[0] not in ids}
    return out


def some(title, found):
    if found:
        print('%s: %d' % (title, len(found)))
        for f in found[:5]:
            print('  ' + f)
    return bool(found)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument('afk')
    p.add_argument('dir')
    p.add_argument('--from', dest='home', default=os.environ.get('AFK_HOME') or os.path.expanduser('~/.afk'))
    p.add_argument('--sample', type=int, default=600)
    a = p.parse_args()
    home, to, afk = os.path.realpath(a.home), os.path.abspath(a.dir), os.path.abspath(a.afk)
    if os.path.lexists(to):
        sys.exit(to + ' is there already: name a folder that is not')
    if os.path.commonpath([home, os.path.realpath(to)]) == home:
        sys.exit('the copy cannot be inside the home it copies')
    if not os.path.isfile(home + '/sources.tsv'):
        sys.exit(home + ' is not a home: it has no sources.tsv')
    # a real folder with real files, whatever links lead to the home
    shutil.copytree(home, to, ignore=shutil.ignore_patterns('seen.tsv'))
    env = {k: v for k, v in os.environ.items() if k not in ('AFK_WORDS', 'AFK_SEEN')}
    run = lambda: subprocess.run([afk, 'index'], env=dict(env, AFK_HOME=to), check=True)

    old, old_facts = index(to), facts(to)
    run()
    new, first = index(to), facts(to)

    was, is_ = answers(old), answers(new)
    at = collections.defaultdict(list)
    for r in new:
        for f in files(r):
            at[f].append(r)
    moved, gone, lost, renamed = [], [], [], 0
    for r in old:
        for i in [r['id']] + others(r):
            # an id it answered to without that naming it, another asset having it as its own, is not its to lose
            if not any(x is r for x in was.get(i, [])):
                continue
            found = is_.get(i, [])
            # the asset the id names with a file of this one, else the only one the id has named both times
            n = next((x for x in found if set(files(x)) & set(files(r))), None)
            if n is None and len(found) == 1 and len(was[i]) == 1:
                n = found[0]
            if n is None:
                now = [x for f in files(r) for x in at.get(f, [])]
                if now:
                    moved.append('%s %s %s -> %s %s' % (i, r['pack'], r['name'], now[0]['id'], now[0]['pack']))
                else:
                    gone.append('%s %s %s' % (i, r['pack'], r['name']))
                continue
            if i != r['id']:
                continue
            renamed += n['id'] != i
            w = [k for k in ('w', 'tris', 'colliders') if r.get(k) not in ('', '0', '0.00', None) and n.get(k) in ('', '0', '0.00')]
            if w:
                lost.append('%s %s %s: no %s now' % (i, n['pack'], n['name'], ', '.join(w)))
    orphans = sorted('%s %s' % x for x in said(to, is_) - said(to, was))
    shared = ['%s %s' % (i, ' and '.join(x['name'] for x in v)) for i, v in is_.items() if len(v) > max(len(was.get(i, [])), 1)]

    # measure again some of what was left as it was: any difference is something the next index would not pick up
    left = sorted(k for k, v in first.items() if old_facts.get(k) == v)
    kinds = collections.defaultdict(list)
    for k in left:
        kinds[k.rsplit('.', 1)[-1].lower()].append(k)
    draw = random.Random(1)
    for v in kinds.values():
        draw.shuffle(v)
    # a kind at a time, so that rare kinds are looked at too
    order = [v[n] for n in range(max(map(len, kinds.values()), default=0)) for _, v in sorted(kinds.items()) if n < len(v)]
    sample = set(order[:max(a.sample, 0)])
    with open(to + '/facts.tsv', 'w', encoding='utf-8', errors='surrogateescape', newline='') as f:
        f.writelines('\t'.join(v) + '\n' for k, v in first.items() if k not in sample)
    run()
    second = facts(to)
    stale, again = [], 0
    for k in sorted(sample):
        v = second.get(k)
        if v is None or v[1:3] != first[k][1:3]:
            continue
        again += 1
        d = differs(first[k], v)
        if d:
            stale.append('%s: %s' % (k, ', '.join(d)))

    print('\n%d assets before, %d after, %d new ids; %d files measured by the new program, %d more measured again'
          % (len(old), len(new), len(by_id(new).keys() - was.keys()), sum(old_facts.get(k) != v for k, v in first.items()), again))
    if renamed:
        print('assets under a new id that still answer to the one they had: %d' % renamed)
    bad = [some('ids gone, their files now under another id', moved), some('ids gone with their files', gone), some('ids two assets came to share', shared),
           some('assets that lost a measurement', lost), some('described lines that now name nothing', orphans),
           some('files that read differently though they would not be read again', stale)]
    if not any(bad):
        print('nothing lost')
    print('the copy is in ' + to)
    sys.exit(1 if any(bad) else 0)


main()
