//! `afk collider`: fits simple shapes to one model and writes them down, for any engine or as a Godot scene.
use crate::facts;
use crate::fit::{self, Shape, Tri, Want, P};
use crate::util::json_str;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;

/// The triangles of a model file in metres, sized as the library says it is: an FBX with the scale the Unity import
/// settings beside it give it.
pub fn load(p: &Path) -> Result<Vec<(String, Vec<Tri>)>, String> {
    match p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
        "fbx" => {
            let (mut v, unit) = facts::fbx::mesh(&std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?)?;
            scaled(&mut v, facts::import_scale(p, unit) as f64);
            Ok(v)
        }
        "glb" | "gltf" => facts::gltf::mesh(p),
        "obj" => facts::media::obj_mesh(p),
        _ => Err(format!("{}: colliders are fitted to fbx, glb, gltf and obj", p.display())),
    }
}
pub struct Fitted { pub shapes: Vec<(String, Shape)>, pub score: Option<fit::Score>, pub volume: f64, pub centre: P, pub longest: f64, pub mesh: Option<(Vec<P>, Vec<[usize; 3]>)> }
/// `scale` corrects a model saved at the wrong size, so the numbers are right without a scaled node.
/// `still` is for things that never move: one shape if one is close enough, else the model's own triangles, so nothing
/// sliding over it meets a seam between shapes.
pub fn run(p: &Path, want: Want, limbs: bool, still: bool, scale: f64) -> Result<Fitted, String> {
    let mut parts = load(p)?;
    scaled(&mut parts, scale);
    of(parts, want, limbs, still).ok_or_else(|| format!("{}: nothing drawn in it", p.display()))
}
pub fn scaled(parts: &mut [(String, Vec<Tri>)], k: f64) {
    if k != 1.0 { for x in parts.iter_mut().flat_map(|g| g.1.iter_mut()).flatten().flatten() { *x *= k; } }
}
/// Shapes for these triangles, or nothing when there are none.
pub fn of(parts: Vec<(String, Vec<Tri>)>, want: Want, limbs: bool, still: bool) -> Option<Fitted> {
    let all: Vec<Tri> = parts.iter().flat_map(|g| g.1.iter().copied()).collect();
    if all.is_empty() { return None; }
    let (volume, centre, longest) = fit::solid(&all);
    if limbs { return Some(Fitted { shapes: fit::limbs(&parts), score: None, volume, centre, longest, mesh: None }); }
    if still {
        let groups: Vec<Vec<Tri>> = vec![all.clone()];
        let (v, s) = fit::fit(&groups, Want { max: 1, ..want });
        let near = want.within.unwrap_or(want.tol * longest);
        if v.len() == 1 && s.gap <= near && s.bare <= 0.02 { return Some(Fitted { shapes: v.into_iter().map(|s| (String::new(), s)).collect(), score: Some(s), volume, centre, longest, mesh: None }); }
        return Some(Fitted { shapes: vec![], score: None, volume, centre, longest, mesh: Some(welded(&all, longest * 1e-6)) });
    }
    let groups: Vec<Vec<Tri>> = parts.into_iter().map(|g| g.1).collect();
    let (v, s) = fit::fit(&groups, want);
    Some(Fitted { shapes: v.into_iter().map(|s| (String::new(), s)).collect(), score: Some(s), volume, centre, longest, mesh: None })
}
/// Shared corners once, slivers and repeats dropped.
fn welded(t: &[Tri], eps: f64) -> (Vec<P>, Vec<[usize; 3]>) {
    let (mut v, mut f, mut at) = (Vec::new(), Vec::new(), HashMap::new());
    let mut seen = std::collections::HashSet::new();
    for q in t {
        let i = q.map(|p| *at.entry(p.map(|k| (k / eps.max(1e-9)).round() as i64)).or_insert_with(|| { v.push(p); v.len() - 1 }));
        let mut key = i;
        key.sort();
        if key[0] != key[1] && key[1] != key[2] && seen.insert(key) { f.push(i); }
    }
    (v, f)
}
fn n(x: f64) -> String { let s = format!("{x:.4}"); let s = s.trim_end_matches('0').trim_end_matches('.'); if s == "-0" { "0".into() } else { s.into() } }
fn v3(p: &P) -> String { format!("{},{},{}", n(p[0]), n(p[1]), n(p[2])) }
pub fn text(f: &Fitted, out: &mut String) {
    for (name, s) in &f.shapes {
        let _ = match s {
            Shape::Sphere { c, r } => write!(out, "sphere  at {}  radius {}", v3(c), n(*r)),
            Shape::Capsule { a, b, r } => write!(out, "capsule  from {}  to {}  radius {}", v3(a), v3(b), n(*r)),
            Shape::Cylinder { c, axis, half, r } => write!(out, "cylinder  at {}  along {}  height {}  radius {}", v3(c), v3(axis), n(half * 2.0), n(*r)),
            Shape::Box { c, ax, h } => write!(out, "box  at {}  size {}{}", v3(c), v3(&h.map(|x| x * 2.0)), if ax[0] == [1.0, 0.0, 0.0] && ax[1] == [0.0, 1.0, 0.0] { String::new() } else { format!("  axes {} {} {}", v3(&ax[0]), v3(&ax[1]), v3(&ax[2])) }),
            Shape::Hull(h) => write!(out, "hull  {} points  {}", h.v.len(), h.v.iter().map(v3).collect::<Vec<_>>().join(" ")),
        };
        if !name.is_empty() { let _ = write!(out, "  bone {name}"); }
        out.push('\n');
    }
    if let Some((v, t)) = &f.mesh { let _ = writeln!(out, "mesh  {} triangles, {} points: for something that never moves  (--json or --godot writes it)", t.len(), v.len()); }
    if f.score.is_some() { let _ = writeln!(out, "{}", close(f)); }
    let _ = writeln!(out, "volume {} m3, centre of mass {}", n(f.volume), v3(&f.centre));
}
/// How many shapes and how close they are, or that the model's own triangles are the shape.
pub fn close(f: &Fitted) -> String {
    match (&f.score, &f.mesh) {
        (Some(s), _) => format!("{} shapes, 95% within {} m ({:.1}% of its size), {:.1}% of the surface sticks out", f.shapes.len(), n(s.gap), s.gap / f.longest * 100.0, s.bare * 100.0),
        (_, Some((_, t))) => format!("a mesh of {} triangles, for something that never moves", t.len()),
        _ => format!("{} shapes", f.shapes.len()),
    }
}
pub fn json(f: &Fitted) -> String {
    let a = |p: &P| format!("[{}]", v3(p));
    let shapes: Vec<String> = f.shapes.iter().map(|(name, s)| {
        let mut o = match s {
            Shape::Sphere { c, r } => format!("\"centre\":{},\"radius\":{}", a(c), n(*r)),
            Shape::Capsule { a: p, b, r } => format!("\"from\":{},\"to\":{},\"radius\":{}", a(p), a(b), n(*r)),
            Shape::Cylinder { c, axis, half, r } => format!("\"centre\":{},\"axis\":{},\"height\":{},\"radius\":{}", a(c), a(axis), n(half * 2.0), n(*r)),
            Shape::Box { c, ax, h } => format!("\"centre\":{},\"size\":{},\"axes\":[{},{},{}]", a(c), a(&h.map(|x| x * 2.0)), a(&ax[0]), a(&ax[1]), a(&ax[2])),
            Shape::Hull(h) => format!("\"points\":[{}]", h.v.iter().map(a).collect::<Vec<_>>().join(",")),
        };
        if !name.is_empty() { let _ = write!(o, ",\"bone\":{}", json_str(name)); }
        format!("{{\"shape\":\"{}\",{o}}}", s.name())
    }).collect();
    let score = f.score.as_ref().map(|s| format!(",\"gap\":{},\"uncovered\":{}", n(s.gap), n(s.bare))).unwrap_or_default();
    let mesh = f.mesh.as_ref().map(|(v, t)| format!(",\"mesh\":{{\"points\":[{}],\"faces\":[{}]}}", v.iter().map(a).collect::<Vec<_>>().join(","), t.iter().map(|q| format!("[{},{},{}]", q[0], q[1], q[2])).collect::<Vec<_>>().join(","))).unwrap_or_default();
    format!("{{\"shapes\":[{}]{mesh},\"volume\":{},\"centre_of_mass\":{}{score}}}", shapes.join(","), n(f.volume), a(&f.centre))
}
/// The shapes as a Godot scene writes them: what they are, a node for each under `parent`, and how many.
fn shapes(f: &Fitted, parent: &str) -> (String, String, usize) {
    let (mut res, mut nodes) = (String::new(), String::new());
    // columns are where the shape's own x, y and z point
    let place = |c: &P, x: P, y: P, z: P| format!("Transform3D({})", [x[0], y[0], z[0], x[1], y[1], z[1], x[2], y[2], z[2], c[0], c[1], c[2]].iter().map(|k| n6(*k)).collect::<Vec<_>>().join(", "));
    for (i, (bone, s)) in f.shapes.iter().enumerate() {
        let id = format!("s{i}");
        let (kind, set, at) = match s {
            Shape::Sphere { c, r } => ("SphereShape3D", format!("radius = {}", n6(*r)), place(c, [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0])),
            Shape::Capsule { a, b, r } => {
                let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
                let (x, y, z) = fit::frame(if l > 1e-9 { d.map(|k| k / l) } else { [0.0, 1.0, 0.0] });
                ("CapsuleShape3D", format!("radius = {}\nheight = {}", n6(*r), n6(l + 2.0 * r)), place(&[0, 1, 2].map(|k| (a[k] + b[k]) / 2.0), x, y, z))
            }
            Shape::Cylinder { c, axis, half, r } => { let (x, y, z) = fit::frame(*axis); ("CylinderShape3D", format!("height = {}\nradius = {}", n6(half * 2.0), n6(*r)), place(c, x, y, z)) }
            Shape::Box { c, ax, h } => ("BoxShape3D", format!("size = Vector3({}, {}, {})", n6(h[0] * 2.0), n6(h[1] * 2.0), n6(h[2] * 2.0)), place(c, ax[0], ax[1], ax[2])),
            Shape::Hull(h) => ("ConvexPolygonShape3D", format!("points = PackedVector3Array({})", h.v.iter().flatten().map(|k| n6(*k)).collect::<Vec<_>>().join(", ")), String::new()),
        };
        let _ = write!(res, "[sub_resource type=\"{kind}\" id=\"{id}\"]\n{set}\n\n");
        let label: String = if bone.is_empty() { format!("{}{i}", kind.trim_end_matches("Shape3D")) } else { bone.chars().map(|c| if c.is_alphanumeric() || c == '_' { c } else { '_' }).collect() };
        let _ = write!(nodes, "[node name=\"{label}\" type=\"CollisionShape3D\" parent=\"{parent}\"]\n{}shape = SubResource(\"{id}\")\n\n", if at.is_empty() { String::new() } else { format!("transform = {at}\n") });
    }
    if let Some((v, t)) = &f.mesh {
        let data = t.iter().flatten().flat_map(|i| v[*i]).map(n6).collect::<Vec<_>>().join(", ");
        let _ = write!(res, "[sub_resource type=\"ConcavePolygonShape3D\" id=\"mesh\"]\ndata = PackedVector3Array({data})\n\n");
        let _ = write!(nodes, "[node name=\"Mesh\" type=\"CollisionShape3D\" parent=\"{parent}\"]\nshape = SubResource(\"mesh\")\n\n");
    }
    (res, nodes, f.shapes.len() + f.mesh.is_some() as usize)
}
fn node_name(name: &str) -> String { name.chars().map(|c| if c.is_alphanumeric() || c == '_' { c } else { '_' }).collect() }
/// A Godot scene: a body with one collision shape a fitted shape, no scaled nodes.
pub fn godot(name: &str, f: &Fitted) -> String {
    let (res, nodes, n) = shapes(f, ".");
    format!("[gd_scene load_steps={} format=3]\n\n{res}[node name=\"{}\" type=\"StaticBody3D\"]\n\n{nodes}", n + 1, node_name(name))
}
/// A scene to place: the scene or mesh at `path` (a `res://` one), and beside it a still body of shapes fitted to it.
pub fn around(name: &str, path: &str, mesh: bool, f: &Fitted) -> String {
    let (res, nodes, n) = shapes(f, "Body");
    let path = path.replace('\\', "\\\\").replace('"', "\\\"");
    let (kind, model) = if mesh { ("ArrayMesh", "[node name=\"Model\" type=\"MeshInstance3D\" parent=\".\"]\nmesh = ExtResource(\"model\")") } else { ("PackedScene", "[node name=\"Model\" parent=\".\" instance=ExtResource(\"model\")]") };
    format!("[gd_scene load_steps={} format=3]\n\n[ext_resource type=\"{kind}\" path=\"{path}\" id=\"model\"]\n\n{res}[node name=\"{}\" type=\"Node3D\"]\n\n{model}\n\n[node name=\"Body\" type=\"StaticBody3D\" parent=\".\"]\n\n{nodes}", n + 2, node_name(name))
}
fn n6(x: f64) -> String { let s = format!("{x:.6}"); let s = s.trim_end_matches('0').trim_end_matches('.'); if s == "-0" { "0".into() } else { s.into() } }
