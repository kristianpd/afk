#!/usr/bin/env python3
"""Compares the sizes afk read with the ones Godot measured in the projects rebuild.py built.

python3 -I tools/rebuild/check_sizes.py WORK [--home HOME] [PACK...]

WORK: the --work folder of rebuild.py; WORK/logs/PACK/check.tsv is read. HOME: afk's home, whose index.tsv is read
(else $AFK_HOME, else ~/.afk). Neither is written. With no PACK, every pack WORK has a result for.
A scene is compared with the asset of the pack of that name that has a file of the scene's name (the one with the
shortest path, if several have). Width, height and depth each agree within 6% and 5 cm. A scene with no visible mesh
is not compared. Says, a line a pack, how many agree, differ, have no size in the index, or are not in it; then the
first 25 that differ. Exits 1 if any differs or nothing was compared.
"""
import argparse, os, sys


def lines(path):
    with open(path, encoding='utf-8', errors='replace') as f:
        return [l for l in f.read().split('\n') if l]


def stem(path):
    return os.path.splitext(path.rsplit('/', 1)[-1])[0].lower()


def index(home, packs):
    """(pack, file name) -> [(path, [w, h, d] or nothing)] for the packs asked about."""
    all_ = lines(home + '/index.tsv')
    col = all_[0].lstrip('#').split('\t')
    out = {}
    for l in all_[1:]:
        r = dict(zip(col, l.split('\t')))
        if r.get('pack') not in packs:
            continue
        try:
            size = [float(r[k]) for k in ('w', 'h', 'd')]
        except (KeyError, ValueError):
            size = [0.0] * 3
        for p in r.get('paths', '').split('|'):
            if p:
                out.setdefault((r['pack'], stem(p)), []).append((p, size if any(size) else None))
    return out


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument('work')
    p.add_argument('packs', nargs='*', metavar='PACK')
    p.add_argument('--home', default=os.environ.get('AFK_HOME') or os.path.expanduser('~/.afk'))
    a = p.parse_intermixed_args()  # names may follow options, on an older Python too
    logs = a.work + '/logs'
    packs = a.packs or sorted(d for d in (os.listdir(logs) if os.path.isdir(logs) else []) if os.path.isfile('%s/%s/check.tsv' % (logs, d)))
    if not packs:
        sys.exit('no logs/PACK/check.tsv in ' + a.work)
    missing = [n for n in packs if not os.path.isfile('%s/%s/check.tsv' % (logs, n))]
    if missing:
        sys.exit('no check.tsv for: ' + ', '.join(missing))
    if not os.path.isfile(a.home + '/index.tsv'):
        sys.exit('no index in ' + a.home)
    have = index(a.home, set(packs))
    total = dict.fromkeys(('agree', 'differ', 'no size', 'not in the index'), 0)
    differ = []
    for pack in packs:
        n = dict.fromkeys(total, 0)
        for line in lines('%s/%s/check.tsv' % (logs, pack)):
            c = line.split('\t')
            if len(c) < 7 or c[6] == '0':  # broken, or nothing visible to measure
                continue
            found = have.get((pack, stem(c[0])))
            if not found:
                n['not in the index'] += 1
                continue
            sized = [x for x in found if x[1]]
            if not sized:
                n['no size'] += 1
                continue
            mine = min(sized, key=lambda x: (len(x[0]), x[0]))[1]
            engine = [float(x) for x in c[1:4]]
            if all(abs(x - y) <= 0.06 * y + 0.051 for x, y in zip(mine, engine)):
                n['agree'] += 1
            else:
                n['differ'] += 1
                differ.append('%s %s: afk %s, engine %s' % (pack, stem(c[0]), 'x'.join('%.2f' % v for v in mine), 'x'.join('%.2f' % v for v in engine)))
        print('%s: %s' % (pack, ', '.join('%d %s' % (v, k) for k, v in n.items())))
        for k in total:
            total[k] += n[k]
    for d in differ[:25]:
        print('  ' + d)
    print('%d packs: %s' % (len(packs), ', '.join('%d %s' % (v, k) for k, v in total.items())))
    sys.exit(int(bool(differ) or not total['agree']))


main()
