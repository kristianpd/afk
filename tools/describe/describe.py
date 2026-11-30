"""Describe assets with a vision model you run yourself, through afk's own describe loop.

python3 -I tools/describe/describe.py --model MODEL [--url URL] [-p PACK] [-k KIND] [--max 200 | --all]
                                      [-n 9] [--by NAME] [--afk PATH]

  --model   the model's name at that address, e.g. qwen2.5vl:7b
  --url     where it answers: Ollama's http://127.0.0.1:11434 (the default), or any server with an OpenAI-style
            /v1/chat/completions (LM Studio, llama.cpp's server, vLLM): give its address ending in /v1
  -p, -k    describe only this pack, or this kind (as afk describe todo takes them)
  --max     stop after this many assets (default 200); --all lifts it. Describe a part of a library, not all of it.
  -n        pictures a sheet (default 9: small models describe a sheet of 36 badly)
  --by      the describer's name its words are kept under (default: the model's name)

afk itself calls no model. This tool does, at the address you give and nowhere else; it downloads nothing.
It runs afk describe todo, shows the sheet to the model, and stores the answer with afk describe add, so it can
be stopped and run again, and works through an afk server as well as on the library's machine. An asset the model
gives no line for is said and passed over for the rest of the run. Exit 0 when done, 2 on an error.
"""
import base64, json, re, subprocess, sys, time, urllib.request

PROMPT = """You describe game assets for a search index. The picture is a sheet of numbered tiles; each tile shows one asset, its number top left and its size top right (metres, or pixels for flat pictures).
For EVERY tile write exactly one line, starting with its number, with all six fields in this order:
NUMBER<TAB>what: <plain noun phrase with its most telling detail>; also: <2-3 other words people search for, then 1-2 places it belongs, such as cellar, tavern, bedroom, kitchen, graveyard, forest, lab, ship deck, castle hall, street>; use: <its role>; style: <setting or genre>; mood: <the feeling it gives a scene, or ->; look: <main colours and materials>
How to choose:
- style: the pack's name usually names its setting; use that, then what the picture shows. Do not use one style for everything.
- use: from the size. Over 4 m: building, large structure, vehicle or terrain. Under 0.5 m: small prop or item. Flat pictures: icon, ui button, ui panel or texture. Otherwise prop, furniture, door, wall piece, floor tile, weapon, character, effect.
- mood: a feeling such as eerie, cosy, grim, festive, peaceful, tense; write - when the thing gives none.
Describe only what is drawn: never copy a file name or a size into the words, and never reuse the example's words. If a tile is unclear write what: unclear. At most 25 words a line. No other text.
Format example (things that are not in this library):
1	what: green garden hose coiled on a reel; also: hose, sprinkler, backyard, garden; use: small prop; style: modern suburban; mood: -; look: green rubber, grey plastic
2	what: orange traffic cone with white stripe; also: roadwork, barrier, street, construction site; use: small prop; style: modern urban; mood: -; look: orange plastic"""

FIELDS = ("what:", "also:", "use:", "style:", "mood:", "look:")


def opts(argv):
    o = {"--url": "http://127.0.0.1:11434", "--max": "200", "-n": "9", "--afk": "afk"}
    flags = {"--all"}
    i = 0
    while i < len(argv):
        a = argv[i]
        if a in flags:
            o[a] = True; i += 1
        elif a in ("--model", "--url", "-p", "-k", "--max", "-n", "--by", "--afk") and i + 1 < len(argv):
            o[a] = argv[i + 1]; i += 2
        elif a in ("-h", "--help"):
            print(__doc__.strip()); sys.exit(0)
        else:
            sys.exit("describe: unknown or incomplete option %s (--help)" % a)
    if "--model" not in o:
        sys.exit("describe: --model is needed: the name of a vision model you run (--help)")
    return o


def ask(o, pngs, listing):
    text = PROMPT + "\n\nThe tiles:\n" + listing
    images = [base64.b64encode(open(p, "rb").read()).decode() for p in pngs]
    url = o["--url"].rstrip("/")
    if url.endswith("/v1"):
        content = [{"type": "text", "text": text}] + [
            {"type": "image_url", "image_url": {"url": "data:image/png;base64," + b}} for b in images]
        body = {"model": o["--model"], "temperature": 0, "messages": [{"role": "user", "content": content}]}
        url += "/chat/completions"
    else:
        body = {"model": o["--model"], "stream": False, "options": {"temperature": 0},
                "messages": [{"role": "user", "content": text, "images": images}]}
        url += "/api/chat"
    req = urllib.request.Request(url, json.dumps(body).encode(), {"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=900) as r:
        got = json.load(r)
    return got["choices"][0]["message"]["content"] if "choices" in got else got["message"]["content"]


def todo(o, by, skip, n):
    cmd = [o["--afk"], "describe", "todo", "-n", str(n), "--by", by, "--from", str(skip + 1)]
    for f in ("-p", "-k"):
        if f in o:
            cmd += [f, o[f]]
    r = subprocess.run(cmd, capture_output=True, text=True)
    if r.returncode == 2:
        sys.exit("describe: afk describe todo: " + (r.stderr or r.stdout).strip())
    sheets = [s.split(" (")[0] for s in re.findall(r"^sheet: (.+)$", r.stdout, re.M)]
    rows = {}
    for line in r.stdout.splitlines():
        f = line.split("\t")
        if len(f) >= 5 and f[0].strip().isdigit() and re.fullmatch(r"[0-9a-f]{8}", f[1]):
            rows[f[0].strip()] = f
    return sheets, rows


def parse(text, rows):
    """id -> words for each line that starts with a number asked for and holds the fields."""
    out = {}
    for line in text.splitlines():
        p = re.match(r"^\s*(\d+)\s*[\t:.)]?\s+(.+)$", line.strip()) or re.match(r"^\s*(\d+)[\t:.)](.+)$", line.strip())
        if not p or p.group(1) not in rows or rows[p.group(1)][1] in out:
            continue
        words = re.sub(r"\s+", " ", p.group(2).replace("\t", " ")).strip()
        if not words.startswith("what:"):
            words = "what: " + words
        if sum(f in words for f in FIELDS) >= 3:
            out[rows[p.group(1)][1]] = words
    return out


def main():
    o = opts(sys.argv[1:])
    by = o.get("--by") or re.sub(r"[^A-Za-z0-9_-]", "-", o["--model"].replace(".", "_"))
    cap = None if o.get("--all") else int(o["--max"])
    n, skip, done, t0 = int(o["-n"]), 0, 0, time.time()
    while cap is None or done < cap:
        sheets, rows = todo(o, by, skip, n if cap is None else min(n, cap - done))
        if not rows:
            break
        if not sheets:
            sys.exit("describe: afk describe todo drew no sheet")
        listing = "\n".join("%s: from the pack %s" % (k, f[4]) + (" (no picture: %s, %s)" % (f[2], f[5] if len(f) > 5 else "")
                            if "(no picture)" in "\t".join(f) else "") for k, f in rows.items())
        try:
            words = parse(ask(o, sheets, listing), rows)
        except Exception as e:
            sys.exit("describe: the model at %s did not answer: %s" % (o["--url"], e))
        if words:
            tsv = "".join("%s\t%s\n" % kv for kv in words.items())
            r = subprocess.run([o["--afk"], "describe", "add", "-", "--by", by], input=tsv, capture_output=True, text=True)
            if r.returncode == 2:
                sys.exit("describe: afk describe add: " + (r.stderr or r.stdout).strip())
        missed = [f[1] for f in rows.values() if f[1] not in words]
        if missed:
            print("no line from the model for %s: passed over" % " ".join(missed), flush=True)
        skip += len(missed)
        done += len(words)
        print("%d described (%.1f s an asset)" % (done, (time.time() - t0) / max(done, 1)), flush=True)
    print("done: %d described by %s%s" % (done, by, "" if cap is None or done < cap else "; --max reached, run again for more"))


if __name__ == "__main__":
    main()
