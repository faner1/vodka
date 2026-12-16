use sha2::{Digest, Sha256};
use std::{env, fs, path::PathBuf};

include!("../../crates/larp-gpu/src/retired_shaders.rs");

const SHADOW_OD: &str = "nvidia-od/191ecaed66eea3b1.compute.dxil";
const PINNED_SHADER_PACK_SHA256: &str = "0fa6e8f72eff21e413135767c7817a0e5c7a4218c5299b8c17e45dd4eca0fbd5";

fn emit_shipped_shaders() -> Vec<String> {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let shaders_dir = manifest_dir.join("../../shaders/replace");
    println!("cargo:rerun-if-changed=../../crates/larp-gpu/src/retired_shaders.rs");
    println!("cargo:rerun-if-changed={}", shaders_dir.display());

    let mut names: Vec<String> = Vec::new();
    if let Ok(entries) = fs::read_dir(&shaders_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            let shipped = match ext.to_ascii_lowercase().as_str() {
                "hlsl" => path.with_extension("dxil"),
                "views" | "interface" | "cbvs" | "srvs" | "tsrvs" | "tuavs" => path,
                _ => continue,
            };
            if let Some(name) = shipped.file_name().and_then(|n| n.to_str()) {
                names.push(name.to_ascii_lowercase());
            }
        }
    }
    names.sort();
    names.dedup();

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let mut code = String::from("pub(crate) const SHIPPED_SHADERS: &[&str] = &[\n");
    for name in &names {
        code.push_str(&format!("    {name:?},\n"));
    }
    code.push_str("];\n");
    code.push_str("pub(crate) const RELEASE_SHADERS: &[&str] = &[\n");
    for name in &names {
        if let Some((stem, _)) = name.rsplit_once('.') && !RETIRED.contains(&stem) {
            code.push_str(&format!("    {name:?},\n"));
        }
    }
    code.push_str("];\n");
    fs::write(out_dir.join("shipped_shaders.rs"), code).unwrap();
    names
        .into_iter()
        .filter(|name| name.rsplit_once('.').is_some_and(|(stem, _)| !RETIRED.contains(&stem)))
        .collect()
}

/// Digest of the compiled `target/shader-replace` pack, hashed exactly like
/// `pcsetup::bundled_fingerprint`: sorted RELEASE_SHADERS plus the tiled-shadow
/// variant, each as name + NUL + SHA-256(file bytes).
///
/// The pinned v0.7.2 digest only matches DXIL emitted by the DXC build used for
/// the official release ZIP. Other DXC builds emit different (valid) bytes for
/// unchanged HLSL, so a source build overrides the expected digest with its own
/// compiled pack. Launcher-only builds without the pack keep the pinned value.
fn emit_shader_pack_hash(release: &[String]) {
    println!("cargo:rerun-if-changed=../../target/shader-replace");
    println!("cargo:rerun-if-changed=../../target/shader-replace/nvidia-od/191ecaed66eea3b1.compute.dxil");
    println!("cargo:rerun-if-env-changed=VODKA_SHADER_PACK_SHA256");
    if let Some(overridden) = env::var("VODKA_SHADER_PACK_SHA256").ok().filter(|v| !v.is_empty()) {
        let hash = overridden.to_ascii_lowercase();
        if hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            println!("cargo:rustc-env=VODKA_SHADER_PACK_SHA256={hash}");
            return;
        }
        println!("cargo:warning=VODKA_SHADER_PACK_SHA256 must be 64 hex digits; ignoring '{overridden}'");
    }
    let dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../target/shader-replace");
    let mut names: Vec<&str> = release.iter().map(String::as_str).collect();
    names.push(SHADOW_OD);
    names.sort_unstable();
    let mut pack = Sha256::new();
    for name in names {
        let Ok(bytes) = fs::read(dir.join(name)) else {
            println!(
                "cargo:warning=No compiled shader pack at {}; keeping the pinned v0.7.2 shader digest",
                dir.display()
            );
            println!("cargo:rustc-env=VODKA_SHADER_PACK_SHA256={PINNED_SHADER_PACK_SHA256}");
            return;
        };
        let mut digest = Sha256::new();
        digest.update(bytes.as_slice());
        let file_digest = digest.finalize();
        pack.update(name.as_bytes());
        pack.update([0u8]);
        pack.update(file_digest.as_slice());
    }
    let hash = format!("{:x}", pack.finalize());
    println!("cargo:rustc-env=VODKA_SHADER_PACK_SHA256={hash}");
}

fn main() {
    println!("cargo:rerun-if-changed=icons/icon.ico");
    println!("cargo:rerun-if-changed=icons/icon.png");
    // Release identity checked by scripts/build-release.ps1 (see apps/larp/build.rs).
    println!("cargo:rerun-if-env-changed=VODKA_BUILD_ID");
    let id = env::var("VODKA_BUILD_ID").ok().filter(|v| !v.is_empty());
    println!("cargo:rustc-env=VODKA_BUILD_ID={}", id.as_deref().unwrap_or("dev"));
    println!("cargo:rerun-if-env-changed=VODKA_SOURCE_COMMIT");
    let commit = env::var("VODKA_SOURCE_COMMIT").unwrap_or_else(|_| "dev".into());
    println!("cargo:rustc-env=VODKA_SOURCE_COMMIT={commit}");
    let release = emit_shipped_shaders();
    emit_shader_pack_hash(&release);
    tauri_build::build();
}
