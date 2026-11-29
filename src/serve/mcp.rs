//! The Model Context Protocol over one tool layer: `POST /mcp` on the server, `afk mcp` over standard input and
//! output. Each tool is a reading command; it answers the command's text and the sheets it drew as pictures.
//! No tool hands out files. Versions: 2025-06-18 and 2025-11-25 with initialize, and 2026-07-28 without.
use crate::util::{json_str, Json};

pub const VERSIONS: [&str; 3] = ["2025-06-18", "2025-11-25", "2026-07-28"];
const STATELESS: &str = "2026-07-28";
const LATEST_INIT: &str = "2025-11-25";

pub const INSTRUCTIONS: &str = "afk, the asset fitting kit, shows an agent the game assets a library holds so it can choose by size and look, \
and hands them out to the game's engine. The loop: \
1) theme with the scene's words names the packs that hold it; choose the pack whose look is the scene's, and packs PACK lists what it holds. \
2) find two or three words a role, split by commas, inside the pack (pack), with near PACK for roles it lacks. Read every sheet: a name shows neither style nor truth. \
3) Throw out wrong sizes (metres: a tent 2-4 m, a door 2 m high) and choose on the picture; like ID shows more in the same look. \
4) pick with roles {ROLE: ID} answers each path and one sheet of the set: swap the odd one out, fill what it says is missing, look at what it says was on no recent sheet. sets reads the sets people keep. \
5) Hand out with afk get ID... DEST --for ENGINE on a machine that has the library or is signed in to it (no tool here does): \
read what it says was carried over, approximated and left behind; the game's .afk/assets.tsv keeps what it took, and afk get --again --for ENGINE hands it out for another engine.";

/// What runs a tool's command: the server for `/mcp`, this machine or its server for `afk mcp`.
pub trait Runner {
    /// argv as `/run` takes it; answers the exit code, the text, what went to stderr, and the sheets as PNG bytes.
    fn run(&self, argv: Vec<String>, rejected: Vec<String>) -> Result<(i32, String, String, Vec<Vec<u8>>), String>;
}

struct Tool { name: &'static str, title: &'static str, about: &'static str, schema: &'static str }
const REJ: &str = r#""rejected":{"type":"array","items":{"type":"string"},"description":"ids the game turned down, left out"}"#;
const TOOLS: [Tool; 8] = [
    Tool { name: "theme", title: "Packs for a scene", about: "The packs that hold a scene, best first: what each has, holds and goes with, and one sheet of their looks.", schema: r#""words":{"type":"string","description":"the scene, e.g. pirate tavern"},"n":{"type":"integer","minimum":1,"maximum":20},"kind":{"type":"string"}"# },
    Tool { name: "packs", title: "What a pack holds", about: "With pack: everything in it, a folder a line. With words alone: the packs that answer them.", schema: r#""pack":{"type":"string"},"words":{"type":"string"}"# },
    Tool { name: "find", title: "Find things", about: "Things that answer each question (split by commas), with a sheet of them unless sheet is false.", schema: r#""what":{"type":"string","description":"two or three words a role, split by commas"},"kind":{"type":"string","description":"model, texture, material, sound, anim, ui, vfx, scene; several split by commas"},"pack":{"type":"string"},"near":{"type":"string","description":"a pack, or several split by commas: theirs first, then the packs that go with them"},"size":{"type":"string"},"tris":{"type":"string"},"with":{"type":"string"},"n":{"type":"integer","minimum":1,"maximum":200},"sheet":{"type":"boolean"}"# },
    Tool { name: "show", title: "All that is known", about: "All afk knows of each id.", schema: r#""ids":{"type":"array","items":{"type":"string"},"minItems":1}"# },
    Tool { name: "like", title: "More in the same look", about: "Things most like one, with a sheet.", schema: r#""id":{"type":"string"},"n":{"type":"integer","minimum":1,"maximum":200},"near":{"type":"string"}"# },
    Tool { name: "sheet", title: "Draw them", about: "One sheet of these ids or questions.", schema: r#""items":{"type":"array","items":{"type":"string"},"minItems":1},"to_scale":{"type":"boolean"}"# },
    Tool { name: "pick", title: "Answer a set", about: "The things chosen a role each: their paths, what is odd or missing, and one sheet of the set; it says which picks were on no recent sheet. save keeps it as a set.", schema: r#""roles":{"type":"object","additionalProperties":{"type":"string"},"description":"role to id, or to none"},"for":{"type":"string","enum":["godot","unity"]},"save":{"type":"string"}"# },
    Tool { name: "sets", title: "Kept sets", about: "The sets people and agents keep; with name, one role by role.", schema: r#""name":{"type":"string"}"# },
];
fn required(name: &str) -> &'static str {
    match name { "theme" => r#"["words"]"#, "find" => r#"["what"]"#, "show" => r#"["ids"]"#, "like" => r#"["id"]"#, "sheet" => r#"["items"]"#, "pick" => r#"["roles"]"#, _ => "[]" }
}
fn tools_json() -> String {
    let t: Vec<String> = TOOLS.iter().map(|t| format!("{{\"name\":\"{}\",\"title\":{},\"description\":{},\"inputSchema\":{{\"type\":\"object\",\"properties\":{{{},{REJ}}},\"required\":{}}},\"annotations\":{{\"readOnlyHint\":{}}}}}",
        t.name, json_str(t.title), json_str(t.about), t.schema, required(t.name), t.name != "pick")).collect();
    format!("[{}]", t.join(","))
}

/// A tool's arguments as the command's words. A value never starts with `-`, so it is never taken for an option.
fn argv(name: &str, a: &Json) -> Result<Vec<String>, String> {
    let s = |k: &str| -> Result<Option<String>, String> {
        match a.get(k) {
            None | Some(Json::Null) => Ok(None),
            Some(Json::Str(v)) if v.starts_with('-') => Err(format!("{k}: a value, not an option")),
            Some(Json::Str(v)) if v.len() > 2000 => Err(format!("{k}: too long")),
            Some(Json::Str(v)) => Ok(Some(v.clone())),
            Some(Json::Num(n)) if n.fract() == 0.0 && *n >= 1.0 && *n <= 200.0 => Ok(Some((*n as u32).to_string())),
            _ => Err(format!("{k}: not what it takes")),
        }
    };
    let must = |k: &str| s(k)?.ok_or(format!("{k} is needed"));
    let list = |k: &str| -> Result<Vec<String>, String> {
        let v = a.get(k).map(|v| v.arr()).unwrap_or(&[]);
        if v.is_empty() || v.len() > 100 { return Err(format!("{k}: 1 to 100 of them")); }
        v.iter().map(|x| x.str().filter(|x| !x.starts_with('-') && x.len() <= 300).map(String::from).ok_or(format!("{k}: words, not options"))).collect()
    };
    let yes = |k: &str| a.get(k).and_then(|v| v.bool()) == Some(true);
    let mut w = vec![name.to_string()];
    let opt = |w: &mut Vec<String>, k: &str, flag: &str| -> Result<(), String> { if let Some(v) = s(k)? { w.push(flag.into()); w.push(v); } Ok(()) };
    match name {
        "theme" => { w.push(must("words")?); opt(&mut w, "n", "-n")?; opt(&mut w, "kind", "-k")?; }
        "packs" => { if let Some(p) = s("pack")? { w.push(p); } if let Some(q) = s("words")? { w.push(q); } }
        "find" => {
            w.push(must("what")?);
            for (k, f) in [("kind", "-k"), ("pack", "-p"), ("near", "--near"), ("size", "-s"), ("tris", "-t"), ("with", "--with"), ("n", "-n")] { opt(&mut w, k, f)?; }
            if a.get("sheet").and_then(|v| v.bool()) != Some(false) { w.push("--sheet".into()); }
        }
        "show" => w.extend(list("ids")?),
        "like" => { w.push(must("id")?); opt(&mut w, "n", "-n")?; opt(&mut w, "near", "--near")?; }
        "sheet" => { w.extend(list("items")?); if yes("to_scale") { w.push("--to-scale".into()); } }
        "pick" => {
            let Some(Json::Obj(roles)) = a.get("roles") else { return Err("roles: {ROLE: ID}".into()) };
            if roles.is_empty() || roles.len() > 100 { return Err("roles: 1 to 100".into()); }
            for (r, id) in roles {
                let id = id.str().ok_or("roles: each an id, or none")?;
                if r.is_empty() || r.starts_with('-') || r.contains('=') || r.len() > 40 || id.starts_with('-') { return Err(format!("{r}: a role and an id")); }
                w.push(format!("{r}={id}"));
            }
            opt(&mut w, "for", "--for")?;
            opt(&mut w, "save", "--save")?;
        }
        _ => return Err(format!("no tool {name}")),
    }
    Ok(w)
}

fn b64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 { o.push(if i <= c.len() { A[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' }); }
    }
    o
}
fn unb64(s: &str) -> Option<Vec<u8>> {
    let v = |c: u8| -> Option<u32> { Some(match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' => 62, b'/' => 63, _ => return None } as u32) };
    let s = s.trim_end_matches('=').as_bytes();
    let mut o = Vec::with_capacity(s.len() * 3 / 4);
    for c in s.chunks(4) {
        if c.len() == 1 { return None; }
        let mut n = 0u32;
        for (i, x) in c.iter().enumerate() { n |= v(*x)? << (18 - 6 * i); }
        for i in 0..c.len() - 1 { o.push((n >> (16 - 8 * i)) as u8); }
    }
    Some(o)
}

/// `tools/call`: the text, the sheets as pictures, and whether it failed.
fn call(p: &Json, run: &dyn Runner, sets: &dyn Fn(Option<&str>) -> Result<String, String>) -> Result<String, (i64, String)> {
    let name = p.get("name").and_then(|n| n.str()).ok_or((-32602, "params.name: the tool".to_string()))?;
    if !TOOLS.iter().any(|t| t.name == name) { return Err((-32602, format!("no tool {name}"))); }
    let empty = Json::Obj(vec![]);
    let a = p.get("arguments").unwrap_or(&empty);
    let done = |text: &str, pics: &[Vec<u8>], bad: bool| {
        let mut c = vec![format!("{{\"type\":\"text\",\"text\":{}}}", json_str(text))];
        for b in pics { c.push(format!("{{\"type\":\"image\",\"data\":\"{}\",\"mimeType\":\"image/png\"}}", b64(b))); }
        format!("{{\"content\":[{}],\"isError\":{bad}}}", c.join(","))
    };
    if name == "sets" {
        let n = match a.get("name") { None | Some(Json::Null) => None, Some(x) => Some(x.str().filter(|n| crate::notes::set_ok(n)).ok_or((-32602, "name: a set's name".to_string()))?) };
        return Ok(match sets(n) { Ok(t) => done(&t, &[], false), Err(e) => done(&e, &[], true) });
    }
    let w = match argv(name, a) { Ok(w) => w, Err(e) => return Ok(done(&e, &[], true)) };
    let rejected: Vec<String> = a.list("rejected").iter().filter_map(|x| x.str()).filter(|x| crate::notes::id_ok(x)).map(String::from).take(100_000).collect();
    Ok(match run.run(w, rejected) {
        // 1 is "nothing matched" to a search, and to pick a name it cannot find
        Ok((code, out, err, pics)) => done(&[out, err].concat(), &pics, code >= 2 || (code == 1 && name == "pick")),
        Err(e) => done(&e, &[], true),
    })
}

/// How a message came: over HTTP its headers are checked against it; over standard input there are none.
pub struct Came<'a> { pub header: &'a dyn Fn(&str) -> Option<String> }

/// One JSON-RPC message: the HTTP status and the answer, or None for a notification.
pub fn handle(body: &[u8], came: Option<&Came>, run: &dyn Runner, sets: &dyn Fn(Option<&str>) -> Result<String, String>) -> Option<(u16, String)> {
    let err = |status: u16, id: &str, code: i64, msg: &str, data: Option<String>| Some((status, format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"error\":{{\"code\":{code},\"message\":{}{}}}}}", json_str(msg), data.map(|d| format!(",\"data\":{d}")).unwrap_or_default())));
    let Some(m) = Json::whole(body) else { return err(400, "null", -32700, "not JSON", None) };
    if !matches!(m, Json::Obj(_)) { return err(400, "null", -32600, "one message, not a batch", None); }
    let id = match m.get("id") { Some(Json::Num(n)) => format!("{n}"), Some(Json::Str(s)) if s.len() <= 200 => json_str(s), None => String::new(), _ => return err(400, "null", -32600, "id: a number or a string", None) };
    let method = m.get("method").and_then(|x| x.str()).unwrap_or("");
    if id.is_empty() { return None; } // a notification needs no answer (initialized, cancelled)
    let empty = Json::Obj(vec![]);
    let p = m.get("params").unwrap_or(&empty);
    let hv = |k: &str| came.and_then(|c| (c.header)(k)).map(|v| decoded(&v));
    // the version: the header over HTTP; in a stateless message its own _meta
    let meta = p.get("_meta");
    let said = meta.and_then(|x| x.get("io.modelcontextprotocol/protocolVersion")).and_then(|x| x.str()).map(String::from);
    let ver = hv("mcp-protocol-version").or(said.clone()).unwrap_or_else(|| if method == "initialize" { String::new() } else { "2025-03-26".into() });
    let supported = format!("{{\"supported\":[{}],\"requested\":{}}}", VERSIONS.iter().map(|v| json_str(v)).collect::<Vec<_>>().join(","), json_str(&ver));
    if !ver.is_empty() && ver != "2025-03-26" && !VERSIONS.contains(&ver.as_str()) { return err(400, &id, -32022, "unsupported protocol version", Some(supported)); }
    let stateless = ver == STATELESS;
    if stateless {
        if said.as_deref() != Some(STATELESS) || meta.and_then(|x| x.get("io.modelcontextprotocol/clientCapabilities")).is_none() {
            return err(400, &id, -32602, "params._meta needs io.modelcontextprotocol/protocolVersion (as the header says) and io.modelcontextprotocol/clientCapabilities", None);
        }
        if came.is_some() {
            if hv("mcp-method").as_deref() != Some(method) { return err(400, &id, -32020, "the Mcp-Method header is not the message's method", None); }
            if method == "tools/call" && hv("mcp-name").as_deref() != p.get("name").and_then(|n| n.str()) { return err(400, &id, -32020, "the Mcp-Name header is not the tool called", None); }
        }
    }
    let ok = |r: String| Some((200, format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{r}}}")));
    let fin = |r: String, cache: bool| if stateless { let mut r = r; r.pop(); ok(format!("{r},\"resultType\":\"complete\"{}}}", if cache { ",\"ttlMs\":3600000,\"cacheScope\":\"private\"" } else { "" })) } else { ok(r) };
    let info = format!("{{\"name\":\"afk\",\"version\":\"{}\"}}", env!("CARGO_PKG_VERSION"));
    match method {
        "initialize" if !stateless => {
            let asked = p.get("protocolVersion").and_then(|v| v.str()).unwrap_or("");
            let v = if VERSIONS[..2].contains(&asked) { asked } else { LATEST_INIT };
            ok(format!("{{\"protocolVersion\":\"{v}\",\"capabilities\":{{\"tools\":{{}}}},\"serverInfo\":{info},\"instructions\":{}}}", json_str(INSTRUCTIONS)))
        }
        "server/discover" => ok(format!("{{\"resultType\":\"complete\",\"supportedVersions\":[{}],\"capabilities\":{{\"tools\":{{}}}},\"_meta\":{{\"io.modelcontextprotocol/serverInfo\":{info}}},\"instructions\":{},\"ttlMs\":3600000,\"cacheScope\":\"private\"}}",
            VERSIONS.iter().map(|v| json_str(v)).collect::<Vec<_>>().join(","), json_str(INSTRUCTIONS))),
        "ping" => fin("{}".into(), false),
        "tools/list" => fin(format!("{{\"tools\":{}}}", tools_json()), true),
        "tools/call" => match call(p, run, sets) { Ok(r) => fin(r, false), Err((c, e)) => err(if stateless { 400 } else { 200 }, &id, c, &e, None) },
        _ => err(if stateless { 404 } else { 200 }, &id, -32601, &format!("no method {method}"), None),
    }
}

/// A header value may come as `=?base64?...?=`.
fn decoded(v: &str) -> String {
    v.strip_prefix("=?base64?").and_then(|r| r.strip_suffix("?=")).and_then(unb64).and_then(|b| String::from_utf8(b).ok()).unwrap_or_else(|| v.to_string())
}

/// The sheets a command's text names (`sheet: WHERE`), as their files.
pub fn named_sheets(text: &str) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for l in text.lines() {
        if let Some(i) = l.find("sheet: ") {
            let s: String = l[i + 7..].chars().take_while(|c| !c.is_whitespace()).collect();
            if s.ends_with(".png") && !v.contains(&s) { v.push(s); }
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn base64_goes_both_ways() {
        for s in ["", "a", "ab", "abc", "abcd", "find tents"] { assert_eq!(unb64(&b64(s.as_bytes())).unwrap(), s.as_bytes()); }
        assert_eq!(b64(b"ab"), "YWI=");
        assert_eq!(decoded("=?base64?ZmluZA==?="), "find");
    }
    #[test]
    fn a_tool_value_is_never_an_option() {
        let j = Json::whole(br#"{"what":"--godot x"}"#).unwrap();
        assert!(argv("find", &j).is_err());
        let j = Json::whole(br#"{"roles":{"a":"-o"}}"#).unwrap();
        assert!(argv("pick", &j).is_err());
        let j = Json::whole(br#"{"what":"tent, fire","n":4}"#).unwrap();
        assert_eq!(argv("find", &j).unwrap(), ["find", "tent, fire", "-n", "4", "--sheet"]);
    }
}
