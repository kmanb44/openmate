//! Characters: the built-in one, plus any the user imported.
//!
//! Each imported character is a folder `<app data>/characters/<id>/` holding `model.vrm`
//! and `character.toml` (`name = "..."`). The chosen one is saved in `<app data>/settings.toml`.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager};

pub const BUILT_IN: &str = "built-in";
const BUILT_IN_NAME: &str = "Default (pixiv sample)";
const MAX_BYTES: u64 = 300 * 1024 * 1024;
/// Bones the viewer moves directly; a model without them cannot be shown properly.
const REQUIRED_BONES: [&str; 5] = ["hips", "spine", "head", "leftUpperArm", "rightUpperArm"];

#[derive(Serialize, Deserialize)]
struct Manifest {
    name: String,
}

#[derive(Serialize, Deserialize, Default)]
struct Settings {
    character: Option<String>,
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

fn settings_file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("settings.toml"))
}

/// The built-in character first, then the imported ones by name.
pub fn list(app: &AppHandle) -> Vec<Character> {
    let mut imported: Vec<Character> = folder(app)
        .ok()
        .and_then(|dir| fs::read_dir(dir).ok())
        .into_iter()
        .flatten()
        .flatten()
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

/// The chosen character, or the built-in one if none was chosen or it was deleted.
pub fn selected(app: &AppHandle) -> String {
    let saved = settings_file(app)
        .ok()
        .and_then(|path| fs::read_to_string(path).ok())
        .and_then(|text| toml::from_str::<Settings>(&text).ok())
        .and_then(|settings| settings.character);
    match saved {
        Some(id) if model_path(app, &id).is_some() => id,
        _ => BUILT_IN.into(),
    }
}

pub fn select(app: &AppHandle, id: &str) -> Result<(), String> {
    let path = settings_file(app)?;
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    let text = toml::to_string(&Settings { character: Some(id.into()) }).map_err(|e| e.to_string())?;
    fs::write(path, text).map_err(|e| e.to_string())
}

/// Copy a checked model into its own character folder. Returns the new character's id.
pub fn add(app: &AppHandle, source: &Path, name: &str) -> Result<String, String> {
    let root = folder(app)?;
    let base = slug(name);
    let id = (1..)
        .map(|n| if n == 1 { base.clone() } else { format!("{base}-{n}") })
        .find(|id| !root.join(id).exists())
        .unwrap();
    let dir = root.join(&id);
    let copy = || -> std::io::Result<()> {
        fs::create_dir_all(&dir)?;
        fs::copy(source, dir.join("model.vrm"))?;
        let manifest = toml::to_string(&Manifest { name: name.into() }).map_err(std::io::Error::other)?;
        fs::write(dir.join("character.toml"), manifest)
    };
    copy().map_err(|e| {
        let _ = fs::remove_dir_all(&dir);
        format!("Could not copy the model: {e}")
    })?;
    Ok(id)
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
