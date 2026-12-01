// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cases the checker accepted although it had not checked them.

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};
use ums_dlc::taxonomy;

fn taxonomy_map() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/taxonomy-map.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[cfg(unix)]
#[test]
fn a_subfolder_that_cannot_be_read_fails_the_run() {
    let root = std::env::temp_dir().join(format!("ums-dlc-unreadable-{}", std::process::id()));
    let hidden = root.join("dlc/hidden");
    std::fs::create_dir_all(&hidden).unwrap();
    std::fs::create_dir_all(root.join("schemas")).unwrap();
    std::fs::write(
        root.join("schemas/taxonomy-map.json"),
        taxonomy_map().to_string(),
    )
    .unwrap();
    std::fs::write(hidden.join("bad.json"), "{").unwrap();
    std::fs::set_permissions(&hidden, std::fs::Permissions::from_mode(0o000)).unwrap();
    // Root ignores mode 000 and can still list the folder: nothing to test.
    if std::fs::read_dir(&hidden).is_ok() {
        std::fs::set_permissions(&hidden, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::remove_dir_all(&root).unwrap();
        eprintln!("skipped: the folder is still readable (running as root?)");
        return;
    }

    let out = Command::new(env!("CARGO_BIN_EXE_ums-dlc"))
        .arg("--root")
        .arg(&root)
        .output()
        .unwrap();

    std::fs::set_permissions(&hidden, std::fs::Permissions::from_mode(0o700)).unwrap();
    std::fs::remove_dir_all(&root).unwrap();
    assert!(
        !out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert!(String::from_utf8_lossy(&out.stderr).contains("hidden"));
}

#[test]
fn the_device_map_must_be_complete_and_the_identity() {
    let good = taxonomy_map();
    assert!(taxonomy::check(&good).is_empty());

    let mut partial = good.clone();
    partial["device-kinds"]
        .as_object_mut()
        .unwrap()
        .remove("Camera");
    assert!(!taxonomy::check(&partial).is_empty());

    let mut swapped = good;
    swapped["device-kinds"]["Laptop"] = json!("Desktop");
    swapped["device-kinds"]["Desktop"] = json!("Laptop");
    assert!(!taxonomy::check(&swapped).is_empty());
}

#[test]
fn override_only_segments_are_not_tier_defaults() {
    for segment in ["Iot", "Isp", "Service"] {
        let mut doc = taxonomy_map();
        doc["zone-tier-bands"][0]["segment"] = json!(segment);
        assert!(!taxonomy::check(&doc).is_empty(), "{segment}");
    }
}
