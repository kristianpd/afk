//! General game vocabulary. Users add their own groups in `synonyms.txt` in the afk folder.

/// Shortenings used in asset names, and the words they stand for.
pub const SHORT: &[(&str, &str)] = &[
    ("veh", "vehicle"), ("bld", "building"), ("bldg", "building"), ("wep", "weapon"), ("wpn", "weapon"), ("chr", "character"),
    ("char", "character"), ("env", "environment"), ("fx", "effect"), ("vfx", "effect"), ("btn", "button"), ("ico", "icon"),
    ("spr", "sprite"), ("amb", "ambient"), ("sfx", "sound"), ("fwd", "forward"), ("bwd", "backward"), ("idl", "idle"),
    ("mg", "machine gun"), ("lmg", "machine gun"), ("hmg", "heavy machine gun"), ("smg", "submachine gun"), ("aa", "anti air"),
    ("at", "anti tank"), ("heli", "helicopter"), ("ps", "playstation"), ("xb", "xbox"), ("kb", "keyboard"), ("msg", "message"),
    ("emot", "emote"), ("loco", "locomotion"), ("att", "attachment"), ("acc", "accessory"), ("mil", "military"), ("int", "interior"),
    ("ext", "exterior"), ("lg", "large"), ("sml", "small"), ("med", "medium"), ("rnd", "round"), ("veg", "vegetation"),
    ("grnd", "ground"), ("dmg", "damaged"), ("masc", "masculine"), ("femn", "feminine"), ("femme", "feminine"), ("sig", "signal"), ("lt", "left trigger"), ("rt", "right trigger"), ("lb", "left bumper"), ("rb", "right bumper"), ("sub", "submarine"),
];

/// Words that stand for each other, in singular.
pub const GROUPS: &[&str] = &[
    "destroyed damaged wreck wrecked broken ruin ruined burnt burned burntout crashed rubble derelict",
    "army military soldier", "soldier infantry trooper rifleman", "character person human", "enemy bandit raider",
    "ground terrain terrainsized dirt soil", "watchtower guardtower lookout", "wall barrier", "barrier barricade roadblock jersey", "checkpoint roadblock gate", "crate box chest case",
    "crate pallet", "gun rifle weapon", "pistol handgun sidearm", "nest emplacement", "barrel drum", "fuel oil gasoline petrol gas diesel",
    "antenna aerial dish mast", "dish satellite", "comms communications radio antenna", "razor barbed barb", "reticle crosshair", "minimap map radar",
    "health hp heart life", "distant far distance", "helicopter chopper heli", "plane aircraft airplane jet", "jet fighter", "car vehicle sedan",
    "truck lorry pickup", "tank armor armored apc", "explosion explode blast boom", "static noise interference snow", "walkie radio",
    "heavy big large huge giant", "small little tiny mini", "whistle incoming whoosh", "muffled dull", "thump thud", "flyby pass whoosh",
    "click tap", "run sprint jog", "forward forwards", "backward back", "footstep step", "bullet ricochet projectile", "frame border panel",
    "generator powerbox power", "tent canopy marquee", "warehouse depot storage hangar shed", "hangar garage", "house home residential",
    "shop store market", "hut shack cabin shanty", "bunker pillbox shelter", "trench foxhole", "sandbag sandbags", "fence railing",
    "road street", "path footpath trail", "bridge overpass", "rock boulder stone", "tree pine palm", "bush shrub hedge", "grass foliage",
    "crop field wheat corn", "trash garbage rubbish litter debris", "dumpster skip bin", "debris rubble", "lamp light lantern", "floodlight spotlight",
    "pole post", "sign signage", "door gate", "stairs staircase ladder", "container shipping", "pipe pipeline", "silo tank", "chimney smokestack",
    "boat ship vessel", "train locomotive", "cart wagon", "bike motorcycle motorbike", "table desk", "chair seat stool", "bed bunk cot", "sofa couch",
    "medkit firstaid medical", "knife blade dagger", "sword blade", "grenade frag", "mine landmine", "bomb explosive", "missile rocket",
    "launcher rpg bazooka", "turret sentry gun", "cannon artillery howitzer", "mortar artillery", "ammo ammunition bullet magazine", "shield armor",
    "coin gold money", "gem jewel crystal", "gear cog settings", "close exit cancel", "confirm accept ok", "skull death", "badge rank medal emblem",
    "hit impact", "shot fire gunshot", "walk stroll", "crouch sneak", "idle stand", "jump leap", "fall drop", "die death dead", "attack strike swing",
    "engine motor", "wind breeze", "rain storm", "fire flame", "smoke fog", "water sea ocean", "river stream", "snow ice", "sand desert dune",
    "monster creature", "zombie undead", "robot mech droid", "spaceship starship", "castle fortress keep", "church chapel", "grave tombstone gravestone",
    "farm barn", "cow cattle", "dog hound", "bird crow", "computer pc terminal console", "screen monitor display tv", "cover sandbag barrier",
    "controller gamepad", "bumper shoulder lb rb l1 r1", "lt rt l2 r2", "thumbstick joystick stick analog", "beep bleep", "tarp cloth canvas", "bag sack backpack", "vent duct", "tyre tire wheel", "billboard hoarding", "poster banner",
    "flag banner", "tower mast", "airfield airport runway", "dock pier port jetty harbor harbour", "factory industrial plant", "office skyscraper highrise",
    "apartment flat tenement", "hospital clinic", "police cop swat", "school classroom", "village town", "medieval fantasy knight", "scifi space futuristic",
    "postapocalyptic apocalypse wasteland", "ui menu interface", "padlock lock", "sound audio", "armored armoured", "color colour", "gray grey", "ak rifle", "cliff mountain hill",
    // what is measured, in other words
    "shiny glossy polished reflective chrome", "matte dull", "bumpy textured rugged", "rough coarse", "metallic metal", "see transparent translucent", "glowing emissive neon luminous",
    "tiling seamless tileable repeating", "greyscale grayscale monochrome desaturated", "muted faded washed", "vivid saturated bright colourful colorful", "beige tan cream sand", "olive khaki", "navy blue", "teal cyan turquoise",
    "rumbling rumble bassy bass", "deep low", "bright crisp sharp tinny", "noisy hissy", "tonal pitched", "rapid fast quick", "loop ambience", "ambient atmosphere atmospheric", "soundtrack music bgm", "dungeon crypt catacomb cave cavern", "dark gloomy", "menacing ominous sinister eerie spooky creepy ghostly scary haunted horror", "punchy snappy", "energetic lively", "worn weathered aged rusty dirty grimy gritty grunge", "autocannon chaingun minigun gatling cannon", "gunship helicopter", "retro arcade 8bit pixel vintage", "futuristic scifi cyber", "calm relaxed gentle", "manta stingray", "octopus squid kraken",
];

/// What a word may be a form of, and whether the ending only bends it (`true`: closed, closing, ambience) or makes
/// a looser relative (`false`: rusty, wooden). Two words are one when their forms meet. The dropped `e` is tried
/// both ways rather than taken off, so plan and plane stay apart; endings that make another thing (crater,
/// soldier, portal, question) are left alone.
pub fn forms(w: &str) -> (Vec<String>, bool) {
    let mut out = vec![w.to_string()];
    if w.len() < 5 || !w.is_ascii() { return (out, true); }
    let vowel = |s: &str| s.bytes().any(|b| b"aeiouy".contains(&b));
    for (end, to) in [("iness", "y"), ("ied", "y"), ("ily", "y")] {
        if let Some(s) = w.strip_suffix(end).filter(|s| s.len() >= 3) { out.push(format!("{s}{to}")); return (out, end == "ied"); }
    }
    for end in ["ation", "ating", "ated"] {
        if let Some(s) = w.strip_suffix(end).filter(|s| s.len() >= 3 && vowel(s)) { out.push(format!("{s}ate")); return (out, true); }
    }
    for end in ["ience", "iance", "ient", "iant", "ence", "ance", "ent", "ant"] {
        // not a word, so it meets only its own kind
        if let Some(s) = w.strip_suffix(end).filter(|s| s.len() >= 3 && vowel(s)) { out.push(format!("{s}{}nt-", if end.starts_with('i') { "i" } else { "" })); return (out, true); }
    }
    for (end, bends) in [("ing", true), ("ed", true), ("ness", false), ("ly", false), ("en", false), ("y", false)] {
        let Some(s) = w.strip_suffix(end) else { continue };
        if s.len() < if bends { 3 } else { 4 } || !vowel(s) || (end == "ed" && s.ends_with('e')) { continue; }
        out.push(s.to_string());
        if end != "ness" && end != "ly" { out.push(format!("{s}e")); }
        let b = s.as_bytes();
        if b.len() >= 4 && b[b.len() - 1] == b[b.len() - 2] && !b"sl".contains(&b[b.len() - 1]) { out.push(s[..s.len() - 1].to_string()); }
        return (out, bends);
    }
    (out, true)
}

/// Whether two words are forms of one, from what `forms` says of each: `Some(true)` when an ending only bends it.
pub fn meet(a: &(Vec<String>, bool), b: &(Vec<String>, bool)) -> Option<bool> {
    let mut best = None;
    for (i, x) in a.0.iter().enumerate() {
        for (j, y) in b.0.iter().enumerate() {
            if x == y { best = best.max(Some((i == 0 || a.1) && (j == 0 || b.1))); }
        }
    }
    best
}

/// Words that say a thing is the broken version of something.
pub const BROKEN: &[&str] = &["destroyed", "damaged", "broken", "wreck", "wrecked", "burnt", "burned", "ruined", "crashed", "dmg"];
/// Ways one sprite is finished; the drawing under it is the same.
pub const FINISH: &[&str] = &["clean", "underlay", "stroke", "outline", "outlined", "shadow", "glow"];
pub const STOP: &[&str] = &["a", "an", "the", "of", "for", "on", "in", "and", "or", "with", "to", "at", "by", "from", "some", "any", "my", "that", "is", "it", "as"];
/// Folder words that say how files are stored, not what they are.
pub const FOLDERS: &[&str] = &["assets", "models", "model", "fbx", "obj", "prefabs", "prefab", "meshes", "mesh", "source", "sourcefiles", "files",
    "sprites", "textures", "texture", "png", "animations", "animation", "audio", "sounds", "extracted", "resources", "materials", "unity", "godot",
    "unreal", "content", "staticmeshes", "static", "static_meshes", "glb", "gltf", "ui", "wav", "ogg", "export", "exports", "import", "imported", "art", "lods", "lod"];
/// Words in a name for a piece worn by or fixed onto something else (a hat for a character), not the thing itself.
pub const WORN: &[&str] = &["attach", "attachment", "attachments", "accessory", "accessories"];
/// Prefixes of names that say how a file is stored (static or skinned mesh), not what it is.
pub const PREFIXES: &[&str] = &["sm", "sk", "smesh", "skm"];
/// The sort of thing a name's first word (after a prefix) says it is, in a short form or in full: `Veh_Pickup` is a
/// vehicle. Such a word is searched as that sort, below the words that say what the thing is.
pub fn sort_of(w: &str) -> Option<&'static str> {
    Some(match w {
        "veh" | "vehicle" | "vehicles" => "vehicle",
        "chr" | "char" | "character" | "characters" => "character",
        "bld" | "bldg" | "building" | "buildings" => "building",
        "env" | "environment" => "environment",
        "wep" | "wpn" | "weapon" | "weapons" => "weapon",
        "prop" | "props" => "prop",
        "item" | "items" => "item",
        "fx" | "vfx" | "effect" | "effects" => "effect",
        _ => return None,
    })
}
/// Kinds of a thing that answer for it when the thing is of their sort, a line each: `SORT: WORD... / KIND...`. A
/// question for one of the words finds things of that sort named by another word or a kind (a car: a vehicle called
/// Pickup). Users add their own in `synonyms.txt`, in the same form.
pub const KINDS_OF: &[&str] = &[
    "vehicle: car / sedan saloon convertible convertable pickup hatchback coupe van taxi suv jeep limousine limo sportscar",
    "character: person people citizen pedestrian civilian / man woman male female boy girl father mother kid child",
];
/// Words in the names of materials and pictures that say which map or file they are, not what is drawn.
pub const SKIN_NOISE: &[&str] = &["mat", "mats", "material", "materials", "mtl", "tex", "texture", "textures", "albedo", "normal", "normals", "nrm", "norm",
    "diffuse", "diff", "basecolor", "basecolour", "base", "color", "colour", "col", "map", "maps", "ao", "orm", "arm", "rma", "mask", "masks", "rough",
    "roughness", "metallic", "metalness", "gloss", "smoothness", "spec", "specular", "emission", "emissive", "emit", "height", "bump", "occlusion",
    "png", "tga", "psd", "jpg", "jpeg", "tif", "tiff", "exr", "dds", "tres", "res", "shader", "standard", "default", "lit", "unlit", "urp", "hdrp",
    "alt", "new", "copy", "final", "atlas", "lod", "opengl", "directx", "gl", "dx", "instance", "inst"];
/// A word of a folder's name that says which copy or version it is: `v2` and `1.0` are cut into `v` and numbers.
pub fn version(w: &str) -> bool { w.bytes().all(|b| b.is_ascii_digit()) || matches!(w, "v" | "ver" | "version" | "rev") }
pub const KIND_DIRS: &[&str] = &["models", "audio", "sounds", "sfx", "music", "ui", "textures", "animation", "animations", "vfx", "fonts", "materials"];
/// Query words that name a kind of asset rather than a thing.
pub fn kind_word(w: &str) -> bool { matches!(w, "icon" | "sprite" | "sound" | "audio" | "model" | "mesh" | "prop" | "texture" | "material" | "animation" | "anim" | "font" | "sfx" | "building") }
/// Words before which a question has said what it is after: "soundtrack for a dungeon", "barrel of oil".
pub const THEN: &[&str] = &["for", "of", "with", "in", "on", "from", "at", "by", "to", "that"];
/// Kinds of sound that are also what the sound is, so they stay in the question.
pub fn sound_named(w: &str) -> bool { matches!(w, "music" | "soundtrack" | "ambience" | "ambiance" | "bgm" | "song" | "jingle") }
/// The kind of asset a question's word names outright.
pub fn kind_named(w: &str) -> Option<&'static str> { Some(match w { "texture" => "texture", "material" => "material", "sound" | "audio" | "sfx" => "sound", "animation" | "anim" => "anim", "icon" | "sprite" => "ui", "font" => "font", _ => return None }) }

#[cfg(test)]
mod tests {
    use super::forms;
    fn same(a: &str, b: &str) -> Option<bool> {
        super::meet(&forms(a), &forms(b))
    }
    #[test]
    fn forms_of_one_word_meet() {
        for (a, b) in [("ambient", "ambience"), ("ambient", "ambiance"), ("distant", "distance"), ("resonant", "resonance"), ("silent", "silence"), ("close", "closing"), ("closed", "closing"), ("stop", "stopped"),
            ("loop", "looping"), ("rotate", "rotation"), ("rotating", "rotation"), ("carry", "carried"), ("run", "running"), ("crouched", "crouching"), ("wreck", "wrecked"), ("explode", "exploding")] {
            assert_eq!(same(a, b), Some(true), "{a} {b}");
        }
        for (a, b) in [("rust", "rusty"), ("rusted", "rusty"), ("noise", "noisy"), ("wood", "wooden"), ("dark", "darkness"), ("smooth", "smoothness"), ("ghost", "ghostly"), ("rustiness", "rusty")] { assert_eq!(same(a, b), Some(false), "{a} {b}"); }
        for (a, b) in [("plan", "plane"), ("crate", "crater"), ("sold", "soldier"), ("strip", "stripe"), ("slim", "slime"), ("state", "station"), ("port", "portal"), ("quest", "question"), ("miss", "mission"), ("spin", "spine"),
            ("general", "generator"), ("moth", "mother"), ("flow", "flower"), ("pla", "plant"), ("str", "string"), ("spe", "speed"), ("cent", "center"), ("army", "arm"), ("win", "wing"), ("plant", "planet"), ("strong", "string"), ("monk", "monkey"), ("corn", "corner"), ("mast", "master"), ("part", "party_"), ("sand", "sandal"), ("crow", "crown"), ("tank", "tanker"), ("shade", "shadow"), ("fair", "fairing_")] { assert_eq!(same(a, b), None, "{a} {b}"); }
        for w in ["", "é", "ééééing", "ing", "ating", "ence", "eeeeed"] { forms(w); }
    }
}
