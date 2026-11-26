//! What each file ending holds: the one table the indexer, `get` and the converters read.

/// One file ending. `class`: model, scene, anim, sound, picture, font or material. `read`: a reader of afk's measures
/// it. `engines`: which engines read it as it is, `g` Godot (and glTF's own pictures), `u` Unity, `r` Unreal.
pub struct Ext { pub ext: &'static str, pub class: &'static str, pub read: bool, pub engines: &'static str }
const fn e(ext: &'static str, class: &'static str, read: bool, engines: &'static str) -> Ext { Ext { ext, class, read, engines } }

pub const TABLE: &[Ext] = &[
    e("fbx", "model", true, "gur"), e("glb", "model", true, "gur"), e("gltf", "model", true, "gur"), e("obj", "model", true, "gur"),
    e("tscn", "model", true, "g"), e("prefab", "model", true, "u"), e("blend", "model", false, "g"), e("dae", "model", false, "gu"),
    e("uasset", "model", false, "r"),
    e("unity", "scene", true, "u"),
    e("anim", "anim", true, "u"),
    e("wav", "sound", true, "gur"), e("ogg", "sound", true, "gur"), e("flac", "sound", true, "ur"), e("mp3", "sound", false, "gu"),
    e("aif", "sound", false, "gu"), e("aiff", "sound", false, "gu"),
    e("png", "picture", true, "gur"), e("tga", "picture", true, "gur"), e("jpg", "picture", true, "gur"), e("jpeg", "picture", true, "gur"),
    e("bmp", "picture", false, "gur"), e("exr", "picture", false, "gur"), e("hdr", "picture", false, "gur"), e("psd", "picture", false, "ur"),
    e("tif", "picture", false, "u"), e("tiff", "picture", false, "u"), e("webp", "picture", false, "g"), e("svg", "picture", false, "g"),
    e("ttf", "font", false, "gur"), e("otf", "font", false, "gur"), e("woff2", "font", false, "g"),
    e("tres", "material", true, "g"), e("mat", "material", true, "u"), e("material", "material", false, "g"),
];

/// The row of a file ending, any case.
pub fn of(ext: &str) -> Option<&'static Ext> { TABLE.iter().find(|x| x.ext.eq_ignore_ascii_case(ext)) }
/// What a file ending holds.
pub fn class(ext: &str) -> Option<&'static str> { of(ext).map(|x| x.class) }
/// Whether a file ending is of this class.
pub fn is(ext: &str, class: &str) -> bool { of(ext).is_some_and(|x| x.class == class) }
/// The ending of a file name or path, lower case; empty when it has none.
pub fn ending(name: &str) -> String { name.rsplit('/').next().and_then(|n| n.rsplit_once('.')).map(|x| x.1.to_ascii_lowercase()).unwrap_or_default() }
/// The kind of asset afk indexes a file of this ending as, before what is in it or its folder says more.
pub fn kind(ext: &str) -> Option<&'static str> {
    of(ext).map(|x| match x.class { "picture" => "texture", "scene" => "model", c => c })
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_ending_once_and_lower_case() {
        for (i, a) in super::TABLE.iter().enumerate() {
            assert_eq!(a.ext, a.ext.to_ascii_lowercase());
            assert!(super::TABLE[i + 1..].iter().all(|b| b.ext != a.ext), "{} twice", a.ext);
            assert!(crate::index::KINDS.contains(&super::kind(a.ext).unwrap()), "{}", a.ext);
        }
        assert_eq!((super::kind("TIFF"), super::kind("aif"), super::kind("dae"), super::kind("anim"), super::kind("x")), (Some("texture"), Some("sound"), Some("model"), Some("anim"), None));
    }
}
