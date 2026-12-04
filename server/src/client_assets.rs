//! textures and models a pack asks for and does not have. each one is a
//! purple-and-black checkerboard (or an invisible model) for a player.
//!
//! two sources: the client's own log, which names every texture and model
//! lookup that failed while it loaded (`missing_assets`), and the pack's menu
//! layouts (FancyMenu), checked against everything the staged client could
//! load (`missing_menu_art`). the second exists because a headless client
//! that joins straight in never draws the title screen, so the menu's art is
//! never looked up; it is exactly what Aged's exported pack lost (its
//! `resources/aged` folder, the title screen background and buttons).

use std::collections::HashSet;
use std::io::{Cursor, Read};
use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;

/// textures and models a client log says it could not find, each listed once, in first-seen order
pub fn missing_assets(log: &str) -> (Vec<String>, Vec<String>) {
    static TEXTURE: OnceLock<Regex> = OnceLock::new();
    static MODEL: OnceLock<Regex> = OnceLock::new();
    // "Failed to load texture: ns:path" (vanilla), "Resource not present: ns:textures/..." (FancyMenu and friends)
    let texture = TEXTURE.get_or_init(|| Regex::new(r"(?:Failed to load texture: |Resource not present: )([a-z0-9_.-]+:[^\s'\]]*textures/[^\s'\]]+|[a-z0-9_.-]+:[^\s'\]]+\.png)").expect("static regex"));
    // "Unable to load model: 'ns:item#inventory'", "missing model for variant: 'ns:block#facing=north'"
    let model = MODEL.get_or_init(|| Regex::new(r"(?:Unable to load model: |missing model for variant: )'([^']+)'").expect("static regex"));
    let collect = |pattern: &Regex| {
        let mut found: Vec<String> = Vec::new();
        for captures in pattern.captures_iter(log) {
            let name = captures[1].to_string();
            if !found.contains(&name) {
                found.push(name);
            }
        }
        found
    };
    (collect(texture), collect(model))
}

/// every "namespace:path" resource a client with this game directory can load:
/// assets in mod jars (and the jars bundled inside them), resource packs (zipped
/// or folders), and the `resources/` folder that Load My Resources serves
pub fn available_resources(game: &Path) -> HashSet<String> {
    let mut found = HashSet::new();
    for folder in ["mods", "resourcepacks"] {
        for entry in std::fs::read_dir(game.join(folder)).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                add_folder(&path.join("assets"), &mut found);
            } else if let Ok(bytes) = std::fs::read(&path) {
                add_archive(&bytes, &mut found, 1);
            }
        }
    }
    add_folder(&game.join("resources"), &mut found);
    found
}

/// "assets/ns/textures/a.png" -> "ns:textures/a.png"
fn resource_name(path_inside_assets: &str) -> Option<String> {
    let (namespace, rest) = path_inside_assets.split_once('/')?;
    (!namespace.is_empty() && !rest.is_empty() && !rest.ends_with('/')).then(|| format!("{namespace}:{rest}"))
}

fn add_archive(bytes: &[u8], found: &mut HashSet<String>, nested_levels: u8) {
    let Ok(mut archive) = zip::ZipArchive::new(Cursor::new(bytes)) else { return };
    let mut nested = Vec::new();
    for position in 0..archive.len() {
        let Ok(mut entry) = archive.by_index(position) else { continue };
        let name = entry.name().to_string();
        if let Some(resource) = name.strip_prefix("assets/").and_then(resource_name) {
            found.insert(resource);
        } else if nested_levels > 0 && name.starts_with("META-INF/jars/") && name.ends_with(".jar") {
            let mut inner = Vec::new();
            if entry.read_to_end(&mut inner).is_ok() {
                nested.push(inner);
            }
        }
    }
    for inner in nested {
        add_archive(&inner, found, nested_levels - 1);
    }
}

/// a folder laid out as `<namespace>/<path>`
fn add_folder(root: &Path, found: &mut HashSet<String>) {
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in std::fs::read_dir(&directory).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else if let Some(relative) = path.strip_prefix(root).ok().and_then(|relative| relative.to_str()) {
                if let Some(resource) = resource_name(&relative.replace('\\', "/")) {
                    found.insert(resource);
                }
            }
        }
    }
}

/// what FancyMenu layouts in a game directory point at: resource locations and local files
pub fn menu_references(game: &Path) -> (Vec<String>, Vec<String>) {
    static LOCATION: OnceLock<Regex> = OnceLock::new();
    static LOCAL: OnceLock<Regex> = OnceLock::new();
    let location = LOCATION.get_or_init(|| Regex::new(r#"\[source:location\]([a-z0-9_.-]+:[^\s\]"]+)"#).expect("static regex"));
    let local = LOCAL.get_or_init(|| Regex::new(r#"\[source:local\]([^\s\]"]+)"#).expect("static regex"));
    let (mut locations, mut locals) = (Vec::new(), Vec::new());
    let mut pending = vec![game.join("config/fancymenu")];
    while let Some(directory) = pending.pop() {
        for entry in std::fs::read_dir(&directory).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            if path.extension().is_none_or(|extension| extension != "txt") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            for captures in location.captures_iter(&text) {
                if !locations.contains(&captures[1].to_string()) {
                    locations.push(captures[1].to_string());
                }
            }
            for captures in local.captures_iter(&text) {
                if !locals.contains(&captures[1].to_string()) {
                    locals.push(captures[1].to_string());
                }
            }
        }
    }
    (locations, locals)
}

/// menu art the pack's layouts use that nothing in the staged client provides.
/// minecraft's own namespace lives in the game jar, which is not staged, so it is trusted
pub fn missing_menu_art(game: &Path) -> Vec<String> {
    let (locations, locals) = menu_references(game);
    if locations.is_empty() && locals.is_empty() {
        return vec![];
    }
    let available = available_resources(game);
    let missing_locations = locations.into_iter().filter(|name| !name.starts_with("minecraft:") && !available.contains(name));
    let missing_locals = locals.into_iter().filter(|file| !game.join(file).exists());
    missing_locations.chain(missing_locals).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn missing_textures_and_models_are_read_from_the_client_log_once_each() {
        // lines exactly as the aged r6 client printed them in the modrinth app (2026-12-04)
        let log = "\
[14:31:20] [Render thread/ERROR]: [FANCYMENU] Failed to read texture from ResourceLocation! Resource not present: aged:textures/modrinth.png
[14:31:21] [Render thread/WARN]: Failed to load texture: aged:textures/main_menu_background_with_aged.png
java.io.FileNotFoundException: aged:textures/main_menu_background_with_aged.png
[14:31:21] [Render thread/WARN]: Failed to load texture: aged:textures/main_menu_background_with_aged.png
[14:30:57] [Worker-ResourceReload-1/WARN]: Exception loading blockstate definition: 'endrem:blockstates/ancient_portal_frame.json' missing model for variant: 'endrem:ancient_portal_frame#eye=end_crystal_eye,facing=south'
[14:30:58] [Worker-ResourceReload-1/WARN]: Unable to load model: 'smallships:natures_spirit_saxaul_brigg#inventory' referenced from: smallships:natures_spirit_saxaul_brigg#inventory: java.io.FileNotFoundException: smallships:models/item/natures_spirit_saxaul_brigg.json
[14:31:21] [Worker-Main-5/ERROR]: Signature is missing from Property textures
";
        let (textures, models) = missing_assets(log);
        assert_eq!(textures, vec!["aged:textures/modrinth.png", "aged:textures/main_menu_background_with_aged.png"]);
        assert_eq!(models, vec!["endrem:ancient_portal_frame#eye=end_crystal_eye,facing=south", "smallships:natures_spirit_saxaul_brigg#inventory"]);
    }

    fn jar(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, body) in entries {
            writer.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            writer.write_all(body).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn menu_art_is_found_in_mods_bundled_jars_resource_packs_and_the_resources_folder() {
        let game = tempfile::tempdir().unwrap();
        let root = game.path();
        for folder in ["mods", "resourcepacks", "config/fancymenu/customization", "resources/aged/textures"] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        let bundled = jar(&[("assets/inner/textures/b.png", b"x")]);
        std::fs::write(root.join("mods/menu.jar"), jar(&[("assets/menumod/textures/a.png", b"x"), ("META-INF/jars/inner.jar", &bundled)])).unwrap();
        std::fs::write(root.join("resourcepacks/pack.zip"), jar(&[("assets/rp/textures/c.png", b"x")])).unwrap();
        std::fs::write(root.join("resources/aged/textures/present.png"), b"x").unwrap();
        // the aged title screen, as its layout names its art
        std::fs::write(
            root.join("config/fancymenu/customization/title.txt"),
            "source = [source:location]menumod:textures/a.png\nsource = [source:location]inner:textures/b.png\nsource = [source:location]rp:textures/c.png\nsource = [source:location]aged:textures/present.png\nsource = [source:location]aged:textures/main_menu_background.png\nsource = [source:location]minecraft:textures/gui/title/minecraft.png\nsource = [source:local]config/fancymenu/assets/gone.png\n",
        )
        .unwrap();
        assert_eq!(missing_menu_art(root), vec!["aged:textures/main_menu_background.png", "config/fancymenu/assets/gone.png"]);
    }

    #[test]
    fn a_pack_without_menu_layouts_has_no_menu_art_to_miss() {
        let game = tempfile::tempdir().unwrap();
        assert!(missing_menu_art(game.path()).is_empty());
    }
}
