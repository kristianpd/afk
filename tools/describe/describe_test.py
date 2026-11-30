"""describe.py against a made-up model on localhost: Ollama's form and the OpenAI form, a line it leaves out,
a reply it garbles, --max, and a model that is not there. Leaves nothing behind.

python3 -I tools/describe/describe_test.py [AFK]   AFK: target/release/afk
"""
import http.server, json, os, re, shutil, subprocess, sys, tempfile, threading

HERE = os.path.dirname(os.path.abspath(__file__))
AFK = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else HERE + "/../../target/release/afk")
TOOL = HERE + "/describe.py"
top = tempfile.mkdtemp()
home, lib = top + "/home", top + "/lib/crates"
os.makedirs(lib + "/models")
for i, name in enumerate(("crate", "barrel", "lantern", "anvil", "ladder")):
    obj = "".join("v %d %d %d\n" % (j % (i + 2), j * (i + 1), j % (2 * i + 3)) for j in range(40 + 30 * i))
    obj += "".join("f %d %d %d\n" % (j, j + 1, j + 2) for j in range(1, 38 + 30 * i))
    open("%s/models/%s.obj" % (lib, name), "w").write(obj)
env = {k: v for k, v in os.environ.items() if k != "AFK_SEEN"}
env["AFK_HOME"] = home


def afk(*a):
    return subprocess.run([AFK, *a], env=env, capture_output=True, text=True)


afk("add", top + "/lib"); afk("index")
mode = {"skip": None, "garble": False}
asked = []


class Model(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        msg = body["messages"][0]
        text = msg["content"] if isinstance(msg["content"], str) else msg["content"][0]["text"]
        images = msg.get("images") or [c for c in msg["content"][1:] if c.get("type") == "image_url"]
        asked.append((self.path, len(images)))
        nums = re.findall(r"^(\d+): from the pack", text, re.M)
        lines = [] if mode["garble"] else [
            "%s what: wooden crate number %s; also: box, storage, cellar; use: prop; style: rustic; mood: -; look: brown wood" % (k, k)
            for k in nums if k != mode["skip"]]
        reply = "\n".join(lines) or "I see some boxes."
        out = {"choices": [{"message": {"content": reply}}]} if self.path.startswith("/v1") else {"message": {"content": reply}}
        data = json.dumps(out).encode()
        self.send_response(200); self.send_header("Content-Length", str(len(data))); self.end_headers(); self.wfile.write(data)


srv = http.server.HTTPServer(("127.0.0.1", 0), Model)
threading.Thread(target=srv.serve_forever, daemon=True).start()
url = "http://127.0.0.1:%d" % srv.server_address[1]


def run(*a):
    r = subprocess.run([sys.executable, "-I", TOOL, "--afk", AFK, *a], env=env, capture_output=True, text=True, timeout=120)
    return r.returncode, r.stdout + r.stderr


def words(by):
    """How many assets hold words by this describer."""
    try:
        return sum(1 for l in open("%s/words/%s.tsv" % (home, by)) if l.strip())
    except FileNotFoundError:
        return 0


def found():
    """How many assets a search finds by their words, every describer's together."""
    r = afk("find", "storage")
    return len(re.findall(r"^\s*[0-9a-f]{8}\s", r.stdout, re.M))


fails = []


def check(what, ok, said):
    if not ok:
        fails.append("%s\n%s" % (what, said))


try:
    mode["garble"] = True
    code, said = run("--model", "m", "--url", url, "--by", "garbled", "-n", "2")
    check("a garbled reply stores nothing and still ends", code == 0 and "done: 0 described" in said and said.count("passed over") >= 2, said)
    mode["garble"] = False

    mode["skip"] = "1"
    code, said = run("--model", "m", "--url", url, "--by", "olla", "-n", "2")
    check("Ollama's form (tile 1 of each sheet left out): the rest are stored, and the run ends", code == 0 and "done: 2 described by olla" in said
          and said.count("passed over") == 3 and words("olla") == 2, said)
    check("Ollama's form goes to /api/chat with a picture", asked and all(p == "/api/chat" and n >= 1 for p, n in asked), asked)
    mode["skip"] = None

    code, said = run("--model", "m", "--url", url, "--by", "olla")
    check("a second run does the three left out", code == 0 and "done: 3 described" in said and words("olla") == 5 and found() == 5, said)

    del asked[:]
    code, said = run("--model", "m", "--url", url + "/v1", "--max", "3", "-n", "2")
    check("the OpenAI form, kept under the model's name, stops at --max", code == 0 and "done: 3 described by m" in said
          and "--max reached" in said and words("m") == 3, said)
    check("the OpenAI form goes to /v1/chat/completions", asked and all(p == "/v1/chat/completions" and n >= 1 for p, n in asked), asked)

    code, said = run("--model", "vision2.5:3b", "--url", url, "--max", "1")
    check("a model's name with a dot and a colon is made a describer's name", code == 0 and "done: 1 described by vision2_5-3b" in said, said)

    code, said = run("--model", "m", "--url", "http://127.0.0.1:9", "--by", "gone")
    check("no model there is an error, said", code != 0 and "did not answer" in said, said)
    code, said = run("--url", url)
    check("no --model is an error, said", code != 0 and "--model is needed" in said, said)
finally:
    srv.shutdown()
    shutil.rmtree(top)

print("\n\n".join(fails) or "describe.py: all checks pass")
sys.exit(1 if fails else 0)
