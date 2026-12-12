use serde_json::Value;
use std::process::Command;

#[test]
fn cli_benchmark_runs_in_isolated_tempdir_and_emits_valid_json() {
    let output = Command::new(env!("CARGO_BIN_EXE_coldshelf"))
        .args(["benchmark", "--sizes", "25,100", "--json"])
        .output()
        .expect("run coldshelf benchmark");

    assert!(
        output.status.success(),
        "benchmark failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let parsed: Value = serde_json::from_slice(&output.stdout).expect("valid benchmark JSON");
    let host = parsed.get("host").expect("host object");
    assert!(!host["os"].as_str().unwrap_or_default().is_empty());
    assert!(!host["buildProfile"].as_str().unwrap_or_default().is_empty());

    let results = parsed["results"].as_array().expect("results array");
    assert_eq!(results.len(), 2);
    assert_eq!(results[0]["gamesRequested"].as_u64(), Some(25));
    assert_eq!(results[1]["gamesRequested"].as_u64(), Some(100));

    let copies_100 = results[1]["copiesTotal"].as_u64().expect("copiesTotal");
    let groups_fuzzy = results[1]["groupsFuzzy"].as_u64().expect("groupsFuzzy");
    assert!(copies_100 >= 100);
    assert!(groups_fuzzy <= copies_100);
}
