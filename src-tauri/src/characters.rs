//! Characters: the built-in one, plus any the user imported.
//!
//! Each imported character is a folder `<app data>/characters/<id>/` holding `model.vrm`
//! and `character.toml` (`name = "..."`). The chosen one is saved in `<app data>/settings.toml`.

use std::fs::{self, File};
use std::io::Read as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager};

use crate::settings;

pub const BUILT_IN: &str = "built-in";
const BUILT_IN_NAME: &str = "Default (pixiv sample)";
const MAX_BYTES: u64 = 300 * 1024 * 1024;
/// Bones the viewer moves directly; a model without them cannot be shown properly.
const REQUIRED_BONES: [&str; 5] = ["hips", "spine", "head", "leftUpperArm", "rightUpperArm"];

#[derive(Serialize, Deserialize)]
struct Manifest {
    name: String,
}

pub struct Character {
    pub id: String,
    pub name: String,
}

/// What an import shows the user before copying the model in.
pub struct VrmInfo {
    pub name: String,
    pub version: &'static str,
    pub license: Vec<String>,
    pub warnings: Vec<String>,
}

pub fn folder(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("characters"))
}

/// The built-in character first, then the imported ones by name.
pub fn list(app: &AppHandle) -> Vec<Character> {
    let mut imported: Vec<Character> = folder(app)
        .ok()
        .and_then(|dir| fs::read_dir(dir).ok())
        .into_iter()
        .flatten()
        .flatten()
        // Hidden folders are imports in progress (or left over from a crash).
        .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
        .filter(|entry| entry.path().join("model.vrm").is_file())
        .map(|entry| {
            let id = entry.file_name().to_string_lossy().into_owned();
            let name = fs::read_to_string(entry.path().join("character.toml"))
                .ok()
                .and_then(|text| toml::from_str::<Manifest>(&text).ok())
                .map_or_else(|| id.clone(), |manifest| manifest.name);
            Character { id, name }
        })
        .collect();
    imported.sort_by_key(|c| c.name.to_lowercase());
    let mut all = vec![Character { id: BUILT_IN.into(), name: BUILT_IN_NAME.into() }];
    all.extend(imported);
    all
}

/// The model file of an imported character; `None` for the built-in one or an unknown id.
pub fn model_path(app: &AppHandle, id: &str) -> Option<PathBuf> {
    let safe = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if id == BUILT_IN || !safe {
        return None;
    }
    let path = folder(app).ok()?.join(id).join("model.vrm");
    path.is_file().then_some(path)
}

/// Largest animation clip she will load.
const MAX_CLIP_BYTES: u64 = 50 * 1024 * 1024;

/// A clip name as listed by [`animations`]: a plain `.vrma` file name, nothing that could
/// point outside the character's `animations/` folder.
fn is_clip_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && !name.contains(['/', '\\', ':'])
        && name.to_ascii_lowercase().ends_with(".vrma")
}

/// The `.vrma` animation clips in a character's `animations/` folder, by file name.
/// The built-in character has none.
pub fn animations(app: &AppHandle, id: &str) -> Vec<String> {
    let Some(dir) = model_path(app, id).and_then(|m| Some(m.parent()?.join("animations"))) else {
        return Vec::new();
    };
    let mut names: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.metadata().is_ok_and(|m| m.is_file() && m.len() <= MAX_CLIP_BYTES))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| is_clip_name(name))
        .collect();
    names.sort();
    names
}

/// The file of one clip listed by [`animations`].
pub fn animation_path(app: &AppHandle, id: &str, name: &str) -> Option<PathBuf> {
    if !is_clip_name(name) {
        return None;
    }
    let path = model_path(app, id)?.parent()?.join("animations").join(name);
    path.is_file().then_some(path)
}

/// Where a character's voicelines would be; `None` for the built-in one.
pub fn voicelines_dir(app: &AppHandle, id: &str) -> Option<PathBuf> {
    Some(model_path(app, id)?.parent()?.join("voicelines"))
}

/// The chosen character, or the built-in one if none was chosen or it was deleted.
pub fn selected(app: &AppHandle) -> String {
    match settings::load(app).character {
        Some(id) if model_path(app, &id).is_some() => id,
        _ => BUILT_IN.into(),
    }
}

pub fn select(app: &AppHandle, id: &str) -> Result<(), String> {
    let mut saved = settings::load(app);
    saved.character = Some(id.into());
    settings::save(app, &saved)
}

/// A character being imported: copied or unpacked into a hidden folder next to the real
/// ones, holding `model.vrm`, until the user confirms ([`commit`]) or cancels ([`discard`]).
pub struct Staged {
    dir: PathBuf,
    /// The name in the pack's `character.toml`, if it had one.
    pub pack_name: Option<String>,
}

impl Staged {
    pub fn model(&self) -> PathBuf {
        self.dir.join("model.vrm")
    }

    pub fn voicelines(&self) -> PathBuf {
        self.dir.join("voicelines")
    }
}

/// Largest total size of a pack's unpacked files, and most files in one.
const MAX_PACK_BYTES: u64 = 500 * 1024 * 1024;
const MAX_PACK_FILES: usize = 2000;

/// Stage a `.vrm` file or a `.zip` character pack for import.
pub fn stage(root: &Path, source: &Path) -> Result<Staged, String> {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = root.join(format!(".importing-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).map_err(|e| format!("Could not prepare the import: {e}"))?;
    let is_zip = source.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    let result = if is_zip {
        unpack(source, &dir)
    } else {
        fs::copy(source, dir.join("model.vrm")).map(|_| None).map_err(|e| format!("Could not copy the model: {e}"))
    };
    match result {
        Ok(pack_name) => Ok(Staged { dir, pack_name }),
        Err(e) => {
            let _ = fs::remove_dir_all(&dir);
            Err(e)
        }
    }
}

/// Unpack a character pack: a zip with one `.vrm` and optionally `character.toml`
/// (and voicelines, animations...), either at the top or inside one folder.
/// Returns the name from its `character.toml`, if any.
fn unpack(zip_path: &Path, dir: &Path) -> Result<Option<String>, String> {
    let not_a_pack = |why: &str| format!("This is not a character pack: {why}");
    let file = File::open(zip_path).map_err(|e| format!("Could not open the file: {e}"))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|_| not_a_pack("it is not a readable zip file."))?;
    if zip.len() > MAX_PACK_FILES {
        return Err(not_a_pack("it has too many files."));
    }

    // The files to unpack, with paths that cannot escape the folder. Mac zips carry junk.
    let mut entries = Vec::new();
    for i in 0..zip.len() {
        let entry = zip.by_index(i).map_err(|_| not_a_pack("it is damaged."))?;
        if entry.is_dir() {
            continue;
        }
        let path = entry.enclosed_name().ok_or_else(|| not_a_pack("it contains unsafe file paths."))?;
        let junk = path.starts_with("__MACOSX") || path.file_name().is_some_and(|n| n == ".DS_Store");
        if !junk {
            entries.push((i, path));
        }
    }
    // Zipping a folder puts everything inside it: drop that folder.
    let first = entries.first().and_then(|(_, p)| p.components().next()).map(|c| c.as_os_str().to_owned());
    let wrapped = first.as_ref().is_some_and(|top| {
        entries.iter().all(|(_, p)| p.components().count() > 1 && p.components().next().unwrap().as_os_str() == top)
    });

    let mut total = 0u64;
    let mut models = Vec::new();
    for (i, path) in &entries {
        let path = if wrapped { path.iter().skip(1).collect::<PathBuf>() } else { path.clone() };
        let mut entry = zip.by_index(*i).map_err(|_| not_a_pack("it is damaged."))?;
        total += entry.size();
        if total > MAX_PACK_BYTES {
            return Err(not_a_pack(&format!("it unpacks to more than {} MB.", MAX_PACK_BYTES >> 20)));
        }
        let target = dir.join(&path);
        fs::create_dir_all(target.parent().unwrap()).map_err(|e| e.to_string())?;
        let mut out = File::create(&target).map_err(|e| e.to_string())?;
        // Never trust the size the zip claims: stop at the limit whatever it says.
        let written = std::io::copy(&mut (&mut entry).take(MAX_PACK_BYTES + 1), &mut out)
            .map_err(|_| not_a_pack("it is damaged."))?;
        if written > MAX_PACK_BYTES {
            return Err(not_a_pack(&format!("it unpacks to more than {} MB.", MAX_PACK_BYTES >> 20)));
        }
        if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("vrm")) {
            models.push(target);
        }
    }

    match models.as_slice() {
        [] => return Err(not_a_pack("it has no .vrm model in it.")),
        [model] => {
            if *model != dir.join("model.vrm") {
                fs::rename(model, dir.join("model.vrm")).map_err(|e| e.to_string())?;
            }
        }
        _ => return Err(not_a_pack("it has more than one .vrm model in it.")),
    }
    Ok(fs::read_to_string(dir.join("character.toml"))
        .ok()
        .and_then(|text| toml::from_str::<Manifest>(&text).ok())
        .map(|manifest| manifest.name))
}

/// Turn a staged import into a character named `name`. Returns the new character's id.
pub fn commit(root: &Path, staged: Staged, name: &str) -> Result<String, String> {
    let base = slug(name);
    let id = (1..)
        .map(|n| if n == 1 { base.clone() } else { format!("{base}-{n}") })
        .find(|id| !root.join(id).exists())
        .unwrap();
    // A pack's own character.toml is kept as it is (it may hold more than the name).
    if staged.pack_name.is_none() {
        let manifest = toml::to_string(&Manifest { name: name.into() }).map_err(|e| e.to_string())?;
        fs::write(staged.dir.join("character.toml"), manifest).map_err(|e| e.to_string())?;
    }
    fs::rename(&staged.dir, root.join(&id)).map_err(|e| {
        discard(staged);
        format!("Could not add the character: {e}")
    })?;
    Ok(id)
}

pub fn discard(staged: Staged) {
    let _ = fs::remove_dir_all(staged.dir);
}

/// Move an imported character's folder to the Trash / Recycle Bin.
pub fn remove(app: &AppHandle, id: &str) -> Result<(), String> {
    let dir = model_path(app, id).and_then(|model| model.parent().map(Path::to_path_buf));
    let dir = dir.ok_or("This character cannot be removed.")?;
    #[allow(unused_mut)]
    let mut trash = trash::TrashContext::default();
    #[cfg(target_os = "macos")]
    {
        // Finder would ask for permission to be controlled; the file manager call does not.
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        trash.set_delete_method(DeleteMethod::NsFileManager);
    }
    trash.delete(&dir).map_err(|e| format!("Could not move the character to the trash: {e}"))
}

/// A folder name from a character name: "Riko Chan!" -> "riko-chan".
fn slug(name: &str) -> String {
    let dashed: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect();
    let slug = dashed.split('-').filter(|part| !part.is_empty()).collect::<Vec<_>>().join("-");
    if slug.is_empty() || slug == BUILT_IN { "character".into() } else { slug }
}

/// Check that a file is a VRM OpenMate can show, and read its name and usage terms.
pub fn inspect(path: &Path) -> Result<VrmInfo, String> {
    let size = fs::metadata(path).map_err(|e| format!("Could not read the file: {e}"))?.len();
    if size > MAX_BYTES {
        return Err(format!(
            "This file is {} MB. Models over {} MB are not supported.",
            size >> 20,
            MAX_BYTES >> 20
        ));
    }
    let json = read_gltf_json(path)?;
    let extensions = &json["extensions"];

    let (version, meta, bones, expressions): (_, _, Vec<String>, Vec<String>) =
        if extensions["VRMC_vrm"].is_object() {
            let vrm = &extensions["VRMC_vrm"];
            let keys = |v: &Value| v.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
            ("1.0", &vrm["meta"], keys(&vrm["humanoid"]["humanBones"]), keys(&vrm["expressions"]["preset"]))
        } else if extensions["VRM"].is_object() {
            let vrm = &extensions["VRM"];
            let bones = vrm["humanoid"]["humanBones"]
                .as_array()
                .map(|a| a.iter().filter_map(|b| b["bone"].as_str().map(String::from)).collect())
                .unwrap_or_default();
            // VRM 0.x names the mouth-open expression "a" where 1.0 says "aa".
            let expressions = vrm["blendShapeMaster"]["blendShapeGroups"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|g| g["presetName"].as_str())
                        .map(|p| if p.eq_ignore_ascii_case("a") { "aa".into() } else { p.to_lowercase() })
                        .collect()
                })
                .unwrap_or_default();
            ("0.x", &vrm["meta"], bones, expressions)
        } else {
            return Err("This is a 3D model, but not a VRM: it has no VRM data (humanoid bones, \
                        expressions, usage terms). Export it as .vrm from VRoid Studio, or convert \
                        it with UniVRM in Unity."
                .into());
        };

    let missing: Vec<&str> =
        REQUIRED_BONES.iter().copied().filter(|b| !bones.iter().any(|x| x == b)).collect();
    if !missing.is_empty() {
        return Err(format!("The model is missing bones OpenMate needs: {}.", missing.join(", ")));
    }

    let mut warnings = Vec::new();
    if !expressions.iter().any(|e| e == "blink") {
        warnings.push("It has no blink expression, so she will not blink.".into());
    }
    if !expressions.iter().any(|e| e == "aa") {
        warnings.push("It has no mouth-open expression, so her mouth will not move with voicelines.".into());
    }
    if size > 100 * 1024 * 1024 {
        warnings.push(format!("It is large ({} MB) and may load slowly.", size >> 20));
    }

    let title = if version == "1.0" { &meta["name"] } else { &meta["title"] };
    let name = title
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .or_else(|| path.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "Character".into());
    let license = if version == "1.0" { license_1(meta) } else { license_0(meta) };
    Ok(VrmInfo { name, version, license, warnings })
}

/// The JSON part of a binary glTF (.vrm / .glb) file, without reading the rest of it.
fn read_gltf_json(path: &Path) -> Result<Value, String> {
    let not_vrm = || "This is not a VRM file.".to_string();
    let mut file = File::open(path).map_err(|e| format!("Could not open the file: {e}"))?;
    let mut header = [0u8; 20];
    file.read_exact(&mut header).map_err(|_| not_vrm())?;
    let version = u32::from_le_bytes(header[4..8].try_into().unwrap());
    if &header[0..4] != b"glTF" || version != 2 || &header[16..20] != b"JSON" {
        return Err(not_vrm());
    }
    let len = u32::from_le_bytes(header[12..16].try_into().unwrap()) as u64;
    if len > MAX_BYTES {
        return Err(not_vrm());
    }
    let mut json = vec![0u8; len as usize];
    file.read_exact(&mut json).map_err(|_| "The file is cut off or damaged.".to_string())?;
    serde_json::from_slice(&json).map_err(|_| "The model's data is damaged.".to_string())
}

fn line(label: &str, value: Option<String>) -> Option<String> {
    value.filter(|v| !v.trim().is_empty()).map(|v| format!("{label}: {v}"))
}

fn text(v: &Value) -> Option<String> {
    v.as_str().map(String::from)
}

/// Usage terms from a VRM 1.0 `meta`, in plain words.
fn license_1(meta: &Value) -> Vec<String> {
    let authors = meta["authors"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "));
    let who = text(&meta["avatarPermission"]).map(|v| match v.as_str() {
        "onlyAuthor" => "only the author".into(),
        "onlySeparatelyLicensedPerson" => "only people the author licensed separately".into(),
        "everyone" => "everyone".into(),
        _ => v,
    });
    let commercial = text(&meta["commercialUsage"]).map(|v| match v.as_str() {
        "personalNonProfit" => "personal, non-profit only".into(),
        "personalProfit" => "personal, including for profit".into(),
        "corporation" => "allowed, including companies".into(),
        _ => v,
    });
    let credit = text(&meta["creditNotation"]).map(|v| match v.as_str() {
        "required" => "required".into(),
        "unnecessary" => "not required".into(),
        _ => v,
    });
    let redistribution =
        meta["allowRedistribution"].as_bool().map(|b| if b { "allowed" } else { "not allowed" }.into());
    let modification = text(&meta["modification"]).map(|v| match v.as_str() {
        "prohibited" => "not allowed".into(),
        "allowModification" => "allowed, but not sharing the result".into(),
        "allowModificationRedistribution" => "allowed, including sharing the result".into(),
        _ => v,
    });
    [
        line("Author", authors),
        line("Copyright", text(&meta["copyrightInformation"])),
        line("Who may use it as an avatar", who),
        line("Commercial use", commercial),
        line("Credit", credit),
        line("Sharing the file", redistribution),
        line("Changing it", modification),
        line("Licence", text(&meta["licenseUrl"])),
    ]
    .into_iter()
    .flatten()
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A binary glTF file holding only `json`, written to a fresh temp file.
    fn glb(name: &str, json: &str) -> PathBuf {
        let mut chunk = json.as_bytes().to_vec();
        while chunk.len() % 4 != 0 {
            chunk.push(b' ');
        }
        let mut bytes = Vec::new();
        bytes.extend(b"glTF");
        bytes.extend(2u32.to_le_bytes());
        bytes.extend((12 + 8 + chunk.len() as u32).to_le_bytes());
        bytes.extend((chunk.len() as u32).to_le_bytes());
        bytes.extend(b"JSON");
        bytes.extend(chunk);
        let path = std::env::temp_dir().join(format!("openmate-test-{name}.vrm"));
        fs::write(&path, bytes).unwrap();
        path
    }

    const BONES_0: &str = r#"[{"bone":"hips"},{"bone":"spine"},{"bone":"head"},{"bone":"leftUpperArm"},{"bone":"rightUpperArm"}]"#;

    #[test]
    fn reads_the_bundled_vrm_1_sample() {
        let info = inspect(Path::new("../public/avatar.vrm")).unwrap();
        assert_eq!(info.version, "1.0");
        assert_eq!(info.name, "VRM1_Constraint_Twist_Sample");
        assert!(info.license.contains(&"Sharing the file: allowed".to_string()), "{:?}", info.license);
        assert!(info.license.contains(&"Who may use it as an avatar: everyone".to_string()));
    }

    #[test]
    fn reads_a_vrm_0_model() {
        let json = format!(
            r#"{{"extensions":{{"VRM":{{"meta":{{"title":"Old Model","author":"Someone","allowedUserName":"OnlyAuthor","commercialUssageName":"Disallow","licenseName":"CC_BY"}},"humanoid":{{"humanBones":{BONES_0}}},"blendShapeMaster":{{"blendShapeGroups":[{{"presetName":"Blink"}},{{"presetName":"A"}}]}}}}}}}}"#
        );
        let info = inspect(&glb("vrm0", &json)).unwrap();
        assert_eq!(info.version, "0.x");
        assert_eq!(info.name, "Old Model");
        assert!(info.warnings.is_empty(), "{:?}", info.warnings);
        assert_eq!(
            info.license,
            vec![
                "Author: Someone",
                "Who may use it as an avatar: only the author",
                "Commercial use: not allowed",
                "Licence: CC_BY"
            ]
        );
    }

    #[test]
    fn warns_about_missing_expressions_and_falls_back_to_the_file_name() {
        let json = format!(
            r#"{{"extensions":{{"VRM":{{"meta":{{}},"humanoid":{{"humanBones":{BONES_0}}}}}}}}}"#
        );
        let info = inspect(&glb("no-expressions", &json)).unwrap();
        assert_eq!(info.name, "openmate-test-no-expressions");
        assert_eq!(info.warnings.len(), 2);
    }

    #[test]
    fn rejects_glb_without_vrm_data() {
        let err = inspect(&glb("plain", r#"{"asset":{"version":"2.0"}}"#)).err().unwrap();
        assert!(err.contains("not a VRM"), "{err}");
    }

    #[test]
    fn rejects_missing_bones() {
        let json = r#"{"extensions":{"VRMC_vrm":{"meta":{"name":"x"},"humanoid":{"humanBones":{"hips":{},"head":{}}}}}}"#;
        let err = inspect(&glb("bones", json)).err().unwrap();
        assert!(err.contains("spine, leftUpperArm, rightUpperArm"), "{err}");
    }

    #[test]
    fn rejects_files_that_are_not_models() {
        let path = std::env::temp_dir().join("openmate-test-text.vrm");
        fs::write(&path, "hello, this is not a model at all").unwrap();
        assert_eq!(inspect(&path).err().unwrap(), "This is not a VRM file.");
    }

    /// A fresh empty folder for one test.
    fn temp_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("openmate-test-root-{name}"));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    /// A zip file with the given (path, contents) entries.
    fn zip(name: &str, files: &[(&str, &[u8])]) -> PathBuf {
        let path = std::env::temp_dir().join(format!("openmate-test-{name}.zip"));
        let mut writer = zip::ZipWriter::new(File::create(&path).unwrap());
        for (file, bytes) in files {
            writer.start_file(*file, zip::write::SimpleFileOptions::default()).unwrap();
            std::io::Write::write_all(&mut writer, bytes).unwrap();
        }
        writer.finish().unwrap();
        path
    }

    fn sample_vrm() -> Vec<u8> {
        fs::read("../public/avatar.vrm").unwrap()
    }

    #[test]
    fn imports_a_pack_zipped_as_a_folder() {
        let root = temp_root("pack");
        let model = sample_vrm();
        let pack = zip(
            "pack",
            &[
                ("Luka/luka.vrm", &model),
                ("Luka/character.toml", b"name = \"Luka\"\n"),
                ("Luka/voicelines/hello.ogg", b"not really audio"),
                ("__MACOSX/Luka/._luka.vrm", b"mac junk"),
            ],
        );
        let staged = stage(&root, &pack).unwrap();
        assert_eq!(staged.pack_name.as_deref(), Some("Luka"));
        assert_eq!(inspect(&staged.model()).unwrap().version, "1.0");

        let id = commit(&root, staged, "Luka").unwrap();
        assert_eq!(id, "luka");
        let dir = root.join("luka");
        assert_eq!(fs::read(dir.join("model.vrm")).unwrap().len(), model.len());
        assert_eq!(fs::read_to_string(dir.join("character.toml")).unwrap(), "name = \"Luka\"\n");
        assert!(dir.join("voicelines/hello.ogg").is_file());
        assert!(!dir.join("__MACOSX").exists());
        // Nothing left behind but the character.
        let left: Vec<_> = fs::read_dir(&root).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(left, vec!["luka"]);
    }

    #[test]
    fn imports_a_single_vrm_and_names_it() {
        let root = temp_root("single");
        let staged = stage(&root, Path::new("../public/avatar.vrm")).unwrap();
        assert_eq!(staged.pack_name, None);
        let id = commit(&root, staged, "My Mate").unwrap();
        assert_eq!(id, "my-mate");
        assert_eq!(fs::read_to_string(root.join("my-mate/character.toml")).unwrap(), "name = \"My Mate\"\n");
        // A second one with the same name gets its own folder.
        let again = commit(&root, stage(&root, Path::new("../public/avatar.vrm")).unwrap(), "My Mate").unwrap();
        assert_eq!(again, "my-mate-2");
    }

    #[test]
    fn cancelling_leaves_nothing_behind() {
        let root = temp_root("cancel");
        discard(stage(&root, Path::new("../public/avatar.vrm")).unwrap());
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
    }

    #[test]
    fn rejects_bad_packs_and_cleans_up() {
        let root = temp_root("bad");
        let model = sample_vrm();
        let cases: [(&str, Vec<(&str, &[u8])>, &str); 3] = [
            ("empty", vec![("readme.txt", b"hi")], "no .vrm model"),
            ("two", vec![("a.vrm", &model), ("b.vrm", &model)], "more than one .vrm"),
            ("escape", vec![("../evil.vrm", &model)], "unsafe file paths"),
        ];
        for (name, files, expected) in cases {
            let err = stage(&root, &zip(name, &files)).err().unwrap();
            assert!(err.contains(expected), "{name}: {err}");
        }
        let not_zip = std::env::temp_dir().join("openmate-test-notzip.zip");
        fs::write(&not_zip, "plain text").unwrap();
        assert!(stage(&root, &not_zip).err().unwrap().contains("not a readable zip"));
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0, "staging folders must be removed");
    }

    /// Every part of `docs/character-pack.md` at once: no wrapping folder, a model with any name.
    #[test]
    fn imports_a_complete_pack_as_the_format_describes_it() {
        let root = temp_root("complete");
        let model = sample_vrm();
        let manifest = b"[[line]]\nfile = \"hello.ogg\"\ntrigger = \"start\"\nexpression = \"happy\"\n\n[[line]]\nfile = \"purr.WAV\"\ntrigger = \"pet\"\n";
        let pack = zip(
            "complete",
            &[
                ("models/Hana Final.VRM", &model),
                ("character.toml", b"name = \"Hana\"\nnot_read_yet = 1\n"),
                ("animations/wave.vrma", b"a clip, not a second model"),
                ("voicelines/voicelines.toml", manifest),
                ("voicelines/hello.ogg", b"audio"),
                ("voicelines/purr.WAV", b"audio"),
                ("LICENSE.txt", b"anything else that belongs to her"),
                (".DS_Store", b"mac junk"),
            ],
        );
        let staged = stage(&root, &pack).unwrap();
        assert_eq!(staged.pack_name.as_deref(), Some("Hana"));
        assert_eq!(inspect(&staged.model()).unwrap().version, "1.0");
        assert!(crate::voice::check(&staged.voicelines()).is_empty());

        let dir = root.join(commit(&root, staged, "Hana").unwrap());
        assert!(dir.join("model.vrm").is_file());
        assert!(!dir.join("models/Hana Final.VRM").exists());
        assert!(dir.join("animations/wave.vrma").is_file() && dir.join("LICENSE.txt").is_file());
        assert!(!dir.join(".DS_Store").exists());
        // Her file is kept as written, so a later version can read more from it.
        assert!(fs::read_to_string(dir.join("character.toml")).unwrap().contains("not_read_yet"));
    }

    #[test]
    fn a_pack_without_a_usable_name_is_named_on_import() {
        for (test, toml) in [("no-name", "title = \"Hana\"\n"), ("damaged", "name = \"Hana\n")] {
            let root = temp_root(test);
            let pack = zip(test, &[("hana.vrm", &sample_vrm()), ("character.toml", toml.as_bytes())]);
            let staged = stage(&root, &pack).unwrap();
            assert_eq!(staged.pack_name, None);
            let id = commit(&root, staged, "From The Model").unwrap();
            let written = fs::read_to_string(root.join(id).join("character.toml")).unwrap();
            assert_eq!(written, "name = \"From The Model\"\n");
        }
    }

    #[test]
    fn rejects_packs_over_the_limits() {
        let root = temp_root("limits");
        let names: Vec<String> = (0..=MAX_PACK_FILES).map(|i| format!("{i}.txt")).collect();
        let files: Vec<(&str, &[u8])> = names.iter().map(|name| (name.as_str(), &b""[..])).collect();
        assert!(stage(&root, &zip("too-many", &files)).err().unwrap().contains("too many files"));

        // Zeros pack down to almost nothing, like a zip bomb would.
        let huge = vec![0u8; MAX_PACK_BYTES as usize + 1];
        let err = stage(&root, &zip("too-big", &[("huge.bin", &huge)])).err().unwrap();
        assert!(err.contains("more than 500 MB"), "{err}");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0, "staging folders must be removed");
    }

    #[test]
    fn a_pack_whose_paths_collide_fails_and_cleans_up() {
        let root = temp_root("collide");
        let pack = zip("collide", &[("x", b"a file"), ("x/y.vrm", b"needs x to be a folder")]);
        assert!(stage(&root, &pack).is_err());
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
    }

    #[test]
    fn rejects_cut_off_and_damaged_models() {
        let whole = fs::read(glb("whole", r#"{"asset":{"version":"2.0"}}"#)).unwrap();
        let path = std::env::temp_dir().join("openmate-test-cut.vrm");
        fs::write(&path, &whole[..whole.len() - 4]).unwrap();
        assert_eq!(inspect(&path).err().unwrap(), "The file is cut off or damaged.");
        assert_eq!(inspect(&glb("garbled", "{ not json")).err().unwrap(), "The model's data is damaged.");
    }

    #[test]
    fn only_plain_vrma_file_names_are_clips() {
        assert!(is_clip_name("wave.vrma"));
        assert!(is_clip_name("Happy Dance.VRMA"));
        assert!(!is_clip_name("../model.vrma"));
        assert!(!is_clip_name("sub\\wave.vrma"));
        assert!(!is_clip_name("C:wave.vrma"));
        assert!(!is_clip_name(".hidden.vrma"));
        assert!(!is_clip_name("wave.glb"));
    }

    #[test]
    fn makes_safe_folder_names() {
        assert_eq!(slug("Riko Chan!"), "riko-chan");
        assert_eq!(slug("  --  "), "character");
        assert_eq!(slug("Built In"), "character");
        assert_eq!(slug("ミク"), "character");
    }
}

/// Usage terms from a VRM 0.x `meta`, in plain words.
fn license_0(meta: &Value) -> Vec<String> {
    let who = text(&meta["allowedUserName"]).map(|v| match v.as_str() {
        "OnlyAuthor" => "only the author".into(),
        "ExplicitlyLicensedPerson" => "only people the author licensed explicitly".into(),
        "Everyone" => "everyone".into(),
        _ => v,
    });
    let commercial = text(&meta["commercialUssageName"]).map(|v| match v.as_str() {
        "Allow" => "allowed".into(),
        "Disallow" => "not allowed".into(),
        _ => v,
    });
    let licence = text(&meta["licenseName"]).map(|name| match text(&meta["otherLicenseUrl"]) {
        Some(url) if !url.is_empty() => format!("{name} ({url})"),
        _ => name,
    });
    [
        line("Author", text(&meta["author"])),
        line("Who may use it as an avatar", who),
        line("Commercial use", commercial),
        line("Licence", licence),
    ]
    .into_iter()
    .flatten()
    .collect()
}
