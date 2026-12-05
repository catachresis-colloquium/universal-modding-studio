// SPDX-License-Identifier: AGPL-3.0-or-later
use serde_json::{Value, json};

fn fixture() -> Value {
    json!({
        "profile": {"id": "test", "version": "1.0.0"},
        "demonstrates": [],
        "entities": [],
        "interactions": [],
        "completion": {"mode": "cooperative", "requires": ["exit"]}
    })
}

#[test]
fn a_mistyped_requirement_list_is_not_read_as_empty() {
    for key in ["required_semantics", "vocabulary"] {
        let mut profile = json!({"profile": {"id": "test", "version": "1.0.0"}});
        profile[key] = json!(["open-the-gate", 7]);
        let error = ums_profiles::validate_declared_profile(&profile, &fixture()).unwrap_err();
        assert!(format!("{error:?}").contains(key), "{error:?}");
    }
}

/// Third review, 28 Nov: a package its owner may not write (mode 0464: owner read-only, so not
/// `readonly()`) was replaced by rename, a write the file's permissions refuse. The writer now
/// writes in place again, as before the patch, and is refused.
#[cfg(unix)]
#[test]
fn a_package_its_permissions_refuse_is_not_replaced() {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let dir = std::env::temp_dir().join(format!("ums-refused-{}", std::process::id()));
    std::fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
    let out = dir.join("package.json");
    std::fs::write(&out, "kept\n").unwrap();
    std::fs::set_permissions(&out, std::fs::Permissions::from_mode(0o464)).unwrap();
    // Root may write anything; there the case does not arise.
    let refused = std::fs::OpenOptions::new().write(true).open(&out).is_err();
    let written = ums_profiles::write_pretty_json(&out, &json!({"a": 1}));
    let kept = std::fs::read_to_string(&out).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    if refused {
        assert!(written.is_err(), "the write succeeded");
        assert_eq!(kept, "kept\n");
    }
}
