// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2025-2026 Jonathan D.A. Jewell <j.d.a.jewell@open.ac.uk>
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use ums_profiles::{compile_idaptik, read_and_validate_declared_profile};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("workspace root")
}

#[test]
fn slavia_border_path_validates_through_the_generic_profile_protocol() {
    let root = root();
    read_and_validate_declared_profile(
        &root.join("profiles/slavia/v1/profile.json"),
        &root.join("profiles/slavia/v1/fixtures/zone-a-border-path.json"),
    )
    .expect("bounded Slavia fixture validates");
}

#[test]
fn slavia_vocabulary_does_not_leak_into_ums_rust_core() {
    let root = root();
    let profile: Value = serde_json::from_str(
        &fs::read_to_string(root.join("profiles/slavia/v1/profile.json")).expect("profile"),
    )
    .expect("profile json");
    let terms = profile["vocabulary"].as_array().expect("vocabulary");
    for source in [
        root.join("crates/ums-ai-edit/src"),
        root.join("crates/ums-dlc/src"),
    ] {
        for entry in fs::read_dir(source).expect("source directory") {
            let path = entry.expect("source entry").path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
                continue;
            }
            let text = fs::read_to_string(&path).expect("source file");
            for term in terms {
                let term = term.as_str().expect("term");
                assert!(
                    !text.contains(term),
                    "{} leaked Slavia vocabulary `{term}`",
                    path.display()
                );
            }
        }
    }
}

#[test]
fn idaptik_compiler_consumes_the_sibling_game_contract() {
    // The sibling checkout defaults to ../IDApTIK, which is the local estate
    // layout. IDAPTIK_ROOT overrides it so CI can place the game elsewhere --
    // actions/checkout cannot write above the workspace, so the two repos are
    // not siblings there.
    //
    // Deliberately no skip path. If the contract is missing the test fails:
    // a gate that quietly passes when it cannot run is not a gate.
    let idaptik_root = match std::env::var_os("IDAPTIK_ROOT") {
        Some(explicit) => PathBuf::from(explicit),
        None => match root().parent() {
            Some(meta) => meta.join("IDApTIK"),
            None => panic!("UMS must have a meta-repos parent, or set IDAPTIK_ROOT"),
        },
    };
    let package = compile_idaptik(
        &root().join("profiles/idaptik/v1/ghost-lobby.ums.json"),
        &idaptik_root,
    )
    .expect("compile against game contract");
    assert_eq!(package["format"], "idaptik-package/v1");
    assert_eq!(package["scenario"]["scenario_id"], package["scenario_id"]);
    assert_eq!(package["contract"]["version"], "1.1.0");
}

#[test]
fn idaptik_compiler_generates_a_two_storey_building_with_a_lift() {
    let idaptik_root = match std::env::var_os("IDAPTIK_ROOT") {
        Some(explicit) => PathBuf::from(explicit),
        None => match root().parent() {
            Some(meta) => meta.join("IDApTIK"),
            None => panic!("UMS must have a meta-repos parent, or set IDAPTIK_ROOT"),
        },
    };
    let source = root().join("profiles/idaptik/v1/two-storey.ums.json");
    let package = compile_idaptik(&source, &idaptik_root).expect("compile two-storey");
    let scenario = &package["scenario"];
    assert_eq!(scenario["scenario_id"], package["scenario_id"]);
    assert_eq!(scenario["storeys"].as_array().map(Vec::len), Some(2));
    assert_eq!(
        scenario["lifts"][0]["stops"].as_array().map(Vec::len),
        Some(2)
    );
    // The game's own tuning travels with it untouched.
    let base: Value = serde_json::from_str(
        &fs::read_to_string(
            idaptik_root.join("contracts/idaptik/v1/fixtures/ghost-lobby-scenario.json"),
        )
        .expect("base"),
    )
    .expect("base json");
    assert_eq!(scenario["tuning"], base["tuning"]);
    assert_eq!(scenario["difficulty"], base["difficulty"]);
    // Deterministic: the same source compiles to the same bytes.
    let again = compile_idaptik(&source, &idaptik_root).expect("compile again");
    assert_eq!(package, again);
}

#[test]
fn generate_is_refused_when_the_game_contract_predates_storeys_and_lifts() {
    let idaptik_root = match std::env::var_os("IDAPTIK_ROOT") {
        Some(explicit) => PathBuf::from(explicit),
        None => match root().parent() {
            Some(meta) => meta.join("IDApTIK"),
            None => panic!("UMS must have a meta-repos parent, or set IDAPTIK_ROOT"),
        },
    };
    // A game checkout whose contract says 1.0.0, and a source that agrees with
    // it: nothing else would object, so only the version gate can refuse.
    let fake = std::env::temp_dir().join(format!("ums-old-contract-{}", std::process::id()));
    let contracts = fake.join("contracts/idaptik/v1");
    fs::create_dir_all(contracts.join("fixtures")).unwrap();
    let mut contract: Value = serde_json::from_str(
        &fs::read_to_string(idaptik_root.join("contracts/idaptik/v1/contract.json")).unwrap(),
    )
    .unwrap();
    contract["contract_version"] = "1.0.0".into();
    fs::write(contracts.join("contract.json"), contract.to_string()).unwrap();
    fs::copy(
        idaptik_root.join("contracts/idaptik/v1/fixtures/ghost-lobby-scenario.json"),
        contracts.join("fixtures/ghost-lobby-scenario.json"),
    )
    .unwrap();
    let mut source: Value = serde_json::from_str(
        &fs::read_to_string(root().join("profiles/idaptik/v1/two-storey.ums.json")).unwrap(),
    )
    .unwrap();
    source["contract"]["version"] = "1.0.0".into();
    let source_path = fake.join("old.ums.json");
    fs::write(&source_path, source.to_string()).unwrap();

    let result = compile_idaptik(&source_path, &fake);
    fs::remove_dir_all(&fake).unwrap();
    let error = result.expect_err("a 1.0.0 contract cannot carry a generated building");
    assert!(error.to_string().contains("1.1.0"), "{error}");
}
