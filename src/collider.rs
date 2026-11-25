//! `afk collider`: fits simple shapes to one model and writes them down, for any engine or as a Godot scene.
use crate::facts;
use crate::fit::{self, Shape, Tri, Want, P};
use crate::util::json_str;
use std::fmt::Write as _;
use std::path::Path;

pub fn load(p: &Path) -> Result<Vec<(String, Vec<Tri>)>, String> {
    match p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
        "fbx" => facts::fbx::mesh(&std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?).map_err(String::from),
        "glb" | "gltf" => facts::gltf::mesh(p),
        "obj" => facts::media::obj_mesh(p),
        _ => Err(format!("{}: colliders are fitted to fbx, glb, gltf and obj", p.display())),
    }
}
pub struct Fitted { pub shapes: Vec<(String, Shape)>, pub score: Option<fit::Score>, pub volume: f64, pub centre: P, pub longest: f64 }
/// `scale` corrects a model saved at the wrong size, so the numbers are right without a scaled node.
pub fn run(p: &Path, want: Want, limbs: bool, scale: f64) -> Result<Fitted, String> {
    let mut parts = load(p)?;
    for x in parts.iter_mut().flat_map(|g| g.1.iter_mut()).flatten().flatten() { *x *= scale; }
    let all: Vec<Tri> = parts.iter().flat_map(|g| g.1.iter().copied()).collect();
    if all.is_empty() { return Err(format!("{}: nothing drawn in it", p.display())); }
    let (volume, centre, longest) = fit::solid(&all);
    if limbs { return Ok(Fitted { shapes: fit::limbs(&parts), score: None, volume, centre, longest }); }
    let groups: Vec<Vec<Tri>> = parts.into_iter().map(|g| g.1).collect();
    let (v, s) = fit::fit(&groups, want);
    Ok(Fitted { shapes: v.into_iter().map(|s| (String::new(), s)).collect(), score: Some(s), volume, centre, longest })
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
    if let Some(s) = &f.score {
        let _ = writeln!(out, "{} shapes, 95% within {} m ({:.1}% of its size), {:.1}% of the surface sticks out", f.shapes.len(), n(s.gap), s.gap / f.longest * 100.0, s.bare * 100.0);
    }
    let _ = writeln!(out, "volume {} m3, centre of mass {}", n(f.volume), v3(&f.centre));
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
    format!("{{\"shapes\":[{}],\"volume\":{},\"centre_of_mass\":{}{score}}}", shapes.join(","), n(f.volume), a(&f.centre))
}
/// A Godot scene: a body with one collision shape a fitted shape, no scaled nodes.
pub fn godot(name: &str, f: &Fitted) -> String {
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
        let _ = write!(nodes, "[node name=\"{label}\" type=\"CollisionShape3D\" parent=\".\"]\n{}shape = SubResource(\"{id}\")\n\n", if at.is_empty() { String::new() } else { format!("transform = {at}\n") });
    }
    let name: String = name.chars().map(|c| if c.is_alphanumeric() || c == '_' { c } else { '_' }).collect();
    format!("[gd_scene load_steps={} format=3]\n\n{res}[node name=\"{name}\" type=\"StaticBody3D\"]\n\n{nodes}", f.shapes.len() + 1)
}
fn n6(x: f64) -> String { let s = format!("{x:.6}"); let s = s.trim_end_matches('0').trim_end_matches('.'); if s == "-0" { "0".into() } else { s.into() } }
