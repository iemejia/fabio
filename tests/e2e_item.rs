//! End-to-end integration tests for `fabio item` commands.

mod common;

use common::{TestConfig, extract_count, extract_data, fabio, parse_json};
use predicates::prelude::*;
use serial_test::serial;

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_list_returns_items() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args(["item", "list", "--workspace", &cfg.source_workspace])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    let count = extract_count(&json);

    assert!(count > 0);
    let arr = data.as_array().unwrap();
    assert_ne!(arr.len(), 0);

    // Each item should have id, displayName, type
    let first = &arr[0];
    assert!(first.get("id").is_some());
    assert!(first.get("displayName").is_some());
    assert!(first.get("type").is_some());
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_list_with_type_filter() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "item",
            "list",
            "--workspace",
            &cfg.source_workspace,
            "--type",
            "Lakehouse",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    let arr = data.as_array().unwrap();

    // All returned items should be Lakehouses
    for item in arr {
        assert_eq!(item["type"], "Lakehouse");
    }
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_list_without_type_filter_returns_all() {
    let cfg = TestConfig::from_env();

    // Without type filter, should return items of multiple types
    let assert = fabio()
        .args(["item", "list", "--workspace", &cfg.source_workspace])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    let arr = data.as_array().unwrap();

    // Collect unique types
    let types: std::collections::HashSet<&str> =
        arr.iter().filter_map(|i| i["type"].as_str()).collect();

    // Should have at least Lakehouse and Notebook
    assert!(
        types.len() >= 2,
        "expected multiple item types, got: {types:?}"
    );
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_show_returns_details() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "item",
            "show",
            "--workspace",
            &cfg.source_workspace,
            "--id",
            &cfg.source_lakehouse,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);

    assert_eq!(data["id"], cfg.source_lakehouse);
    assert_eq!(data["type"], "Lakehouse");
    assert!(data.get("displayName").is_some());
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_create_and_delete() {
    let cfg = TestConfig::from_env();
    let name = common::unique_name("item_test");

    // Create a Lakehouse item
    let assert = fabio()
        .args([
            "item",
            "create",
            "--workspace",
            &cfg.dest_workspace,
            "--name",
            &name,
            "--type",
            "Lakehouse",
        ])
        .timeout(std::time::Duration::from_mins(2))
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["displayName"], name);
    assert_eq!(data["type"], "Lakehouse");
    let new_id = data["id"].as_str().unwrap().to_string();

    // Delete the item
    let assert = fabio()
        .args([
            "item",
            "delete",
            "--workspace",
            &cfg.dest_workspace,
            "--id",
            &new_id,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["status"], "deleted");
    assert_eq!(data["id"], new_id);
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_copy_with_custom_name_and_delete() {
    let cfg = TestConfig::from_env();
    let copy_name = common::unique_name("test_copy");

    // Copy the notebook to dest workspace with explicit name
    let assert = fabio()
        .args([
            "item",
            "copy",
            "--source-workspace",
            &cfg.source_workspace,
            "--id",
            &cfg.notebook_id,
            "--dest-workspace",
            &cfg.dest_workspace,
            "--name",
            &copy_name,
        ])
        .timeout(std::time::Duration::from_mins(3))
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);

    assert_eq!(data["displayName"], copy_name);
    assert_eq!(data["type"], "Notebook");

    let new_id = data["id"].as_str().unwrap();

    // Delete the copy
    fabio()
        .args([
            "item",
            "delete",
            "--workspace",
            &cfg.dest_workspace,
            "--id",
            new_id,
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("deleted"));
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_copy_without_name_inherits_source_name() {
    let cfg = TestConfig::from_env();

    // First create a uniquely named notebook in source to avoid conflicts
    let src_name = common::unique_name("cp_src_nb");
    fabio()
        .args([
            "notebook",
            "create",
            "--workspace",
            &cfg.source_workspace,
            "--name",
            &src_name,
            "--content",
            "print('copy inherit name test')",
        ])
        .timeout(std::time::Duration::from_mins(2))
        .assert()
        .success();

    // Find the notebook ID
    let assert = fabio()
        .args([
            "item",
            "list",
            "--workspace",
            &cfg.source_workspace,
            "--type",
            "Notebook",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let items = extract_data(&json).as_array().unwrap().clone();
    let nb = items.iter().find(|i| i["displayName"] == src_name).unwrap();
    let nb_id = nb["id"].as_str().unwrap().to_string();

    // Copy without specifying --name (should inherit from source)
    let assert = fabio()
        .args([
            "item",
            "copy",
            "--source-workspace",
            &cfg.source_workspace,
            "--id",
            &nb_id,
            "--dest-workspace",
            &cfg.dest_workspace,
        ])
        .timeout(std::time::Duration::from_mins(3))
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);

    // Name should be the source notebook's name
    assert_eq!(data["displayName"], src_name);
    assert_eq!(data["type"], "Notebook");

    let new_id = data["id"].as_str().unwrap();

    // Cleanup: delete copy from dest
    fabio()
        .args([
            "item",
            "delete",
            "--workspace",
            &cfg.dest_workspace,
            "--id",
            new_id,
        ])
        .assert()
        .success();

    // Cleanup: delete source
    fabio()
        .args([
            "item",
            "delete",
            "--workspace",
            &cfg.source_workspace,
            "--id",
            &nb_id,
        ])
        .assert()
        .success();
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_move_to_dest_workspace() {
    let cfg = TestConfig::from_env();
    let name = common::unique_name("move_test");

    // First create a notebook in dest workspace (we'll move it back to source)
    fabio()
        .args([
            "notebook",
            "create",
            "--workspace",
            &cfg.dest_workspace,
            "--name",
            &name,
            "--content",
            "print('move test')",
        ])
        .timeout(std::time::Duration::from_mins(2))
        .assert()
        .success();

    // Find the notebook ID
    let assert = fabio()
        .args([
            "item",
            "list",
            "--workspace",
            &cfg.dest_workspace,
            "--type",
            "Notebook",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let items = extract_data(&json).as_array().unwrap().clone();
    let nb = items
        .iter()
        .find(|i| i["displayName"] == name)
        .expect("created notebook not found");
    let nb_id = nb["id"].as_str().unwrap().to_string();

    // Move from dest to source workspace
    let move_name = common::unique_name("moved_nb");
    let assert = fabio()
        .args([
            "item",
            "move",
            "--source-workspace",
            &cfg.dest_workspace,
            "--id",
            &nb_id,
            "--dest-workspace",
            &cfg.source_workspace,
            "--name",
            &move_name,
        ])
        .timeout(std::time::Duration::from_mins(3))
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["status"], "moved");
    assert_eq!(data["displayName"], move_name);
    assert_eq!(data["type"], "Notebook");

    let moved_id = data["id"].as_str().unwrap();

    // Verify original is gone (should fail)
    fabio()
        .args([
            "item",
            "show",
            "--workspace",
            &cfg.dest_workspace,
            "--id",
            &nb_id,
        ])
        .assert()
        .failure();

    // Cleanup: delete from source workspace
    fabio()
        .args([
            "item",
            "delete",
            "--workspace",
            &cfg.source_workspace,
            "--id",
            moved_id,
        ])
        .assert()
        .success();
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_move_without_name() {
    let cfg = TestConfig::from_env();
    let name = common::unique_name("move_noname");

    // Create notebook
    fabio()
        .args([
            "notebook",
            "create",
            "--workspace",
            &cfg.dest_workspace,
            "--name",
            &name,
            "--content",
            "print('move no rename')",
        ])
        .timeout(std::time::Duration::from_mins(2))
        .assert()
        .success();

    // Find ID
    let assert = fabio()
        .args([
            "item",
            "list",
            "--workspace",
            &cfg.dest_workspace,
            "--type",
            "Notebook",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let items = extract_data(&json).as_array().unwrap().clone();
    let nb = items.iter().find(|i| i["displayName"] == name).unwrap();
    let nb_id = nb["id"].as_str().unwrap().to_string();

    // Move without --name (should keep original name)
    let assert = fabio()
        .args([
            "item",
            "move",
            "--source-workspace",
            &cfg.dest_workspace,
            "--id",
            &nb_id,
            "--dest-workspace",
            &cfg.source_workspace,
        ])
        .timeout(std::time::Duration::from_mins(3))
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["status"], "moved");
    assert_eq!(data["displayName"], name);

    let moved_id = data["id"].as_str().unwrap();

    // Cleanup
    fabio()
        .args([
            "item",
            "delete",
            "--workspace",
            &cfg.source_workspace,
            "--id",
            moved_id,
        ])
        .assert()
        .success();
}

// ---------------------------------------------------------------------------
// item list with --limit
// ---------------------------------------------------------------------------

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_list_with_limit() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "item",
            "list",
            "--workspace",
            &cfg.source_workspace,
            "--limit",
            "2",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    let arr = data.as_array().expect("Expected array");
    assert!(
        arr.len() <= 2,
        "Expected at most 2 items with --limit 2, got {}",
        arr.len()
    );
}

// ---------------------------------------------------------------------------
// item show not found — error with hint
// ---------------------------------------------------------------------------

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_show_not_found_with_hint() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "item",
            "show",
            "--workspace",
            &cfg.source_workspace,
            "--id",
            "00000000-0000-0000-0000-000000000000",
        ])
        .assert()
        .failure();

    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);
    let err_json: serde_json::Value = serde_json::from_str(&stderr).unwrap();
    let error = &err_json["error"];
    assert_eq!(error["code"], "NOT_FOUND");
    // Should have a hint telling you how to list items
    let hint = error["hint"].as_str().expect("Expected hint field");
    assert!(
        hint.contains("fabio item list"),
        "Hint should suggest listing items: {hint}"
    );
    assert!(
        hint.contains(&cfg.source_workspace),
        "Hint should include workspace ID: {hint}"
    );
}

// ---------------------------------------------------------------------------
// item create with invalid type — error with valid types hint
// ---------------------------------------------------------------------------

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_create_invalid_type_with_hint() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "item",
            "create",
            "--workspace",
            &cfg.source_workspace,
            "--name",
            "test_invalid",
            "--type",
            "FakeItemType",
        ])
        .assert()
        .failure();

    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);
    let err_json: serde_json::Value = serde_json::from_str(&stderr).unwrap();
    let error = &err_json["error"];
    assert_eq!(error["code"], "INVALID_INPUT");
    // Should have a hint with valid item types
    let hint = error["hint"].as_str().expect("Expected hint field");
    assert!(
        hint.contains("Lakehouse"),
        "Hint should list valid types: {hint}"
    );
    assert!(
        hint.contains("Notebook"),
        "Hint should list valid types: {hint}"
    );
    assert!(
        hint.contains("Warehouse"),
        "Hint should list valid types: {hint}"
    );
}

// ---------------------------------------------------------------------------
// item delete not found — error
// ---------------------------------------------------------------------------

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_delete_not_found() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "item",
            "delete",
            "--workspace",
            &cfg.source_workspace,
            "--id",
            "00000000-0000-0000-0000-000000000000",
        ])
        .assert()
        .failure();

    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);
    let err_json: serde_json::Value = serde_json::from_str(&stderr).unwrap();
    let code = err_json["error"]["code"].as_str().unwrap_or("");
    assert!(
        code == "NOT_FOUND" || code == "API_ERROR",
        "Expected NOT_FOUND or API_ERROR, got: {code}"
    );
}

// ===========================================================================
// item update — rename/redescribe
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_update_name() {
    let cfg = TestConfig::from_env();
    let original_name = common::unique_name("upd_orig");
    let updated_name = common::unique_name("upd_new");

    // Create a Lakehouse
    let assert = fabio()
        .args([
            "item",
            "create",
            "--workspace",
            &cfg.dest_workspace,
            "--name",
            &original_name,
            "--type",
            "Lakehouse",
        ])
        .timeout(std::time::Duration::from_mins(2))
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    let item_id = data["id"].as_str().unwrap().to_string();

    // Update name
    let assert = fabio()
        .args([
            "item",
            "update",
            "--workspace",
            &cfg.dest_workspace,
            "--id",
            &item_id,
            "--name",
            &updated_name,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["displayName"], updated_name);

    // Cleanup
    fabio()
        .args([
            "item",
            "delete",
            "--workspace",
            &cfg.dest_workspace,
            "--id",
            &item_id,
        ])
        .assert()
        .success();
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_update_description() {
    let cfg = TestConfig::from_env();
    let name = common::unique_name("upd_desc");

    // Create a Lakehouse
    let assert = fabio()
        .args([
            "item",
            "create",
            "--workspace",
            &cfg.dest_workspace,
            "--name",
            &name,
            "--type",
            "Lakehouse",
        ])
        .timeout(std::time::Duration::from_mins(2))
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    let item_id = data["id"].as_str().unwrap().to_string();

    // Update description
    let assert = fabio()
        .args([
            "item",
            "update",
            "--workspace",
            &cfg.dest_workspace,
            "--id",
            &item_id,
            "--description",
            "Test description from e2e",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["description"], "Test description from e2e");

    // Cleanup
    fabio()
        .args([
            "item",
            "delete",
            "--workspace",
            &cfg.dest_workspace,
            "--id",
            &item_id,
        ])
        .assert()
        .success();
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_update_requires_at_least_one_field() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "item",
            "update",
            "--workspace",
            &cfg.source_workspace,
            "--id",
            &cfg.source_lakehouse,
        ])
        .assert()
        .failure();

    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);
    let err_json: serde_json::Value = serde_json::from_str(&stderr).unwrap();
    assert_eq!(err_json["error"]["code"], "INVALID_INPUT");
    let hint = err_json["error"]["hint"].as_str().unwrap();
    assert!(
        hint.contains("--name"),
        "Hint should mention --name: {hint}"
    );
}

#[test]
fn item_update_logical_id_dry_run_matches_spec_body() {
    let logical_id = "cfafbeb1-8037-4d0c-896e-a46fb27ff229";
    let assert = fabio()
        .args([
            "item",
            "update-logical-id",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
            "--id",
            "00000000-0000-0000-0000-000000000002",
            "--logical-id",
            logical_id,
            "--dry-run",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert_eq!(data["would_execute"], "item update-logical-id");
    assert_eq!(data["details"]["logicalId"], logical_id);
    assert!(
        data["details"]["warning"]
            .as_str()
            .is_some_and(|warning| warning.contains("automations"))
    );
}

#[test]
fn item_update_logical_id_rejects_empty_guid() {
    let assert = fabio()
        .args([
            "item",
            "update-logical-id",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
            "--id",
            "00000000-0000-0000-0000-000000000002",
            "--logical-id",
            "00000000-0000-0000-0000-000000000000",
            "--dry-run",
        ])
        .assert()
        .failure();

    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);
    let error: serde_json::Value = serde_json::from_str(&stderr).unwrap();
    assert_eq!(error["error"]["code"], "INVALID_INPUT");
    assert!(
        error["error"]["message"]
            .as_str()
            .is_some_and(|message| message.contains("empty GUID"))
    );
}

#[test]
fn item_update_logical_id_rejects_invalid_path_ids() {
    let assert = fabio()
        .args([
            "item",
            "update-logical-id",
            "--workspace",
            "../workspace",
            "--id",
            "00000000-0000-0000-0000-000000000002",
            "--logical-id",
            "00000000-0000-0000-0000-000000000003",
            "--dry-run",
        ])
        .assert()
        .failure();

    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);
    let error: serde_json::Value = serde_json::from_str(&stderr).unwrap();
    assert_eq!(error["error"]["code"], "INVALID_INPUT");
    assert!(
        error["error"]["message"]
            .as_str()
            .is_some_and(|message| message.contains("--workspace"))
    );

    let assert = fabio()
        .args([
            "item",
            "update-logical-id",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
            "--id",
            "../item",
            "--logical-id",
            "00000000-0000-0000-0000-000000000003",
            "--dry-run",
        ])
        .assert()
        .failure();

    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);
    let error: serde_json::Value = serde_json::from_str(&stderr).unwrap();
    assert_eq!(error["error"]["code"], "INVALID_INPUT");
    assert!(
        error["error"]["message"]
            .as_str()
            .is_some_and(|message| message.contains("--id"))
    );
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_update_logical_id_live() {
    struct ItemCleanup {
        workspace: String,
        id: String,
    }

    impl Drop for ItemCleanup {
        fn drop(&mut self) {
            let _ = fabio()
                .args([
                    "item",
                    "delete",
                    "--workspace",
                    &self.workspace,
                    "--id",
                    &self.id,
                ])
                .assert();
        }
    }

    let cfg = TestConfig::from_env();
    let name = common::unique_name("logical_id");
    let create = fabio()
        .args([
            "item",
            "create",
            "--workspace",
            &cfg.dest_workspace,
            "--name",
            &name,
            "--type",
            "Lakehouse",
        ])
        .timeout(std::time::Duration::from_mins(2))
        .assert()
        .success();
    let created = parse_json(&create);
    let item_id = extract_data(&created)["id"].as_str().unwrap().to_owned();
    let _cleanup = ItemCleanup {
        workspace: cfg.dest_workspace.clone(),
        id: item_id.clone(),
    };
    let logical_id = uuid::Uuid::new_v4().to_string();

    let update = fabio()
        .args([
            "item",
            "update-logical-id",
            "--workspace",
            &cfg.dest_workspace,
            "--id",
            &item_id,
            "--logical-id",
            &logical_id,
        ])
        .assert()
        .success();
    let updated = parse_json(&update);
    assert_eq!(extract_data(&updated)["logicalId"], logical_id);

    let show = fabio()
        .args([
            "item",
            "show",
            "--workspace",
            &cfg.dest_workspace,
            "--id",
            &item_id,
        ])
        .assert()
        .success();
    assert_eq!(extract_data(&parse_json(&show))["logicalId"], logical_id);
}

// ===========================================================================
// item get-definition
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_get_definition_notebook() {
    let cfg = TestConfig::from_env();

    // get-definition for a notebook (known to support definitions)
    let assert = fabio()
        .args([
            "item",
            "get-definition",
            "--workspace",
            &cfg.source_workspace,
            "--id",
            &cfg.notebook_id,
        ])
        .timeout(std::time::Duration::from_mins(2))
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);

    // Should have a definition with parts
    let definition = &data["definition"];
    assert!(
        definition.get("parts").is_some(),
        "Expected definition.parts: {data}"
    );
}

// ===========================================================================
// item list-connections
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_list_connections_returns_array() {
    let cfg = TestConfig::from_env();

    // list-connections for the lakehouse (may be empty but should succeed)
    let assert = fabio()
        .args([
            "item",
            "list-connections",
            "--workspace",
            &cfg.source_workspace,
            "--id",
            &cfg.source_lakehouse,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    // data should be an array (possibly empty)
    assert!(data.is_array(), "Expected array, got: {data}");
}

// ===========================================================================
// item update-definition (create notebook, update definition, verify)
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_update_definition_inline() {
    let cfg = TestConfig::from_env();
    let name = common::unique_name("upd_def");

    // Create a notebook
    let assert = fabio()
        .args([
            "notebook",
            "create",
            "--workspace",
            &cfg.dest_workspace,
            "--name",
            &name,
            "--content",
            "print('original')",
        ])
        .timeout(std::time::Duration::from_mins(2))
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    let item_id = data["id"].as_str().unwrap().to_string();

    // Build an updated .ipynb definition inline
    let notebook_json = serde_json::json!({
        "nbformat": 4,
        "nbformat_minor": 5,
        "metadata": {},
        "cells": [{
            "cell_type": "code",
            "source": ["print('updated definition')"],
            "metadata": {},
            "outputs": []
        }]
    });
    let encoded = base64::Engine::encode(
        &base64::engine::general_purpose::STANDARD,
        serde_json::to_string(&notebook_json).unwrap().as_bytes(),
    );

    let definition_payload = serde_json::json!({
        "definition": {
            "parts": [{
                "path": "notebook-content.py",
                "payload": encoded,
                "payloadType": "InlineBase64"
            }]
        }
    });

    let assert = fabio()
        .args([
            "item",
            "update-definition",
            "--workspace",
            &cfg.dest_workspace,
            "--id",
            &item_id,
            "--definition",
            &serde_json::to_string(&definition_payload).unwrap(),
        ])
        .timeout(std::time::Duration::from_mins(2))
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["status"], "definition_updated");

    // Cleanup
    fabio()
        .args([
            "item",
            "delete",
            "--workspace",
            &cfg.dest_workspace,
            "--id",
            &item_id,
        ])
        .assert()
        .success();
}

// ===========================================================================
// item update-definition requires file or definition
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_update_definition_requires_input() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "item",
            "update-definition",
            "--workspace",
            &cfg.source_workspace,
            "--id",
            &cfg.notebook_id,
        ])
        .assert()
        .failure();

    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);
    let err_json: serde_json::Value = serde_json::from_str(&stderr).unwrap();
    assert_eq!(err_json["error"]["code"], "INVALID_INPUT");
    let hint = err_json["error"]["hint"].as_str().unwrap();
    assert!(
        hint.contains("--file"),
        "Hint should mention --file: {hint}"
    );
}

#[test]
fn item_create_with_definition_options_dry_run() {
    let definition =
        r#"{"parts":[{"path":"definition.json","payload":"e30=","payloadType":"InlineBase64"}]}"#;
    let assert = fabio()
        .args([
            "item",
            "create",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
            "--name",
            "Option test",
            "--type",
            "SemanticModel",
            "--definition",
            definition,
            "--options",
            r#"{"allowPurgeData":true}"#,
            "--dry-run",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    let details = &data["details"];
    assert_eq!(details["definition"]["parts"][0]["path"], "definition.json");
    assert_eq!(details["options"]["allowPurgeData"], true);
    // item create is destructive ONLY because --options enabled allowPurgeData.
    assert_eq!(data["destructive"], true);
    assert!(
        details["warning"]
            .as_str()
            .is_some_and(|w| w.contains("allowPurgeData")),
        "purge warning must appear in the dry-run preview"
    );
}

#[test]
fn item_update_definition_with_options_dry_run() {
    let assert = fabio()
        .args([
            "item",
            "update-definition",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
            "--id",
            "00000000-0000-0000-0000-000000000002",
            "--definition",
            r#"{"definition":{"parts":[]}}"#,
            "--options",
            r#"{"allowPurgeData":true}"#,
            "--dry-run",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let details = &extract_data(&json)["details"];
    assert_eq!(details["options"]["allowPurgeData"], true);
    assert!(
        details["warning"]
            .as_str()
            .is_some_and(|w| w.contains("allowPurgeData")),
        "purge warning must appear in the dry-run preview"
    );
}

#[test]
fn item_create_non_object_definition_fails_without_panic() {
    // `item create --definition '[]'` must fail locally with INVALID_INPUT rather than
    // reporting a successful dry-run or sending `definition: []` to Fabric.
    let assert = fabio()
        .args([
            "item",
            "create",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
            "--name",
            "Bad",
            "--type",
            "SemanticModel",
            "--definition",
            "[]",
            "--dry-run",
        ])
        .assert()
        .failure();
    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);
    let err_json: serde_json::Value = serde_json::from_str(&stderr).unwrap();
    assert_eq!(err_json["error"]["code"], "INVALID_INPUT");
    assert!(
        err_json["error"]["message"]
            .as_str()
            .is_some_and(|m| m.contains("must be a JSON object")),
        "got: {stderr}"
    );
}

#[test]
fn item_update_definition_non_object_definition_fails_without_panic() {
    // A --definition that parses to a JSON array (not the object envelope) combined
    // with --options must return a structured invalid-input error, never panic on the
    // `body["options"]` assignment.
    let assert = fabio()
        .args([
            "item",
            "update-definition",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
            "--id",
            "00000000-0000-0000-0000-000000000002",
            "--definition",
            "[]",
            "--options",
            r#"{"validateOnly":true}"#,
        ])
        .assert()
        .failure();
    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);
    let err_json: serde_json::Value = serde_json::from_str(&stderr).unwrap();
    assert_eq!(err_json["error"]["code"], "INVALID_INPUT");
    assert!(
        err_json["error"]["message"]
            .as_str()
            .is_some_and(|m| m.contains("must be a JSON object")),
        "expected a structured invalid-input error, got: {stderr}"
    );
}

#[test]
fn item_update_definition_nested_definition_array_fails() {
    // `{"definition":[]}` is a valid object but an invalid envelope (the nested
    // `definition` member must be an object) — reject it locally like `item create`.
    let assert = fabio()
        .args([
            "item",
            "update-definition",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
            "--id",
            "00000000-0000-0000-0000-000000000002",
            "--definition",
            r#"{"definition":[]}"#,
            "--dry-run",
        ])
        .assert()
        .failure();
    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);
    let err_json: serde_json::Value = serde_json::from_str(&stderr).unwrap();
    assert_eq!(err_json["error"]["code"], "INVALID_INPUT");
    assert!(
        err_json["error"]["message"]
            .as_str()
            .is_some_and(|m| m.contains("'definition' member")),
        "got: {stderr}"
    );
}

#[test]
fn item_update_definition_at_file_dry_run() {
    // `--definition @file` must be resolved (read from disk) just like `item create
    // --definition @file`, so the agent-facing example is valid.
    let tmp = tempfile::tempdir().expect("create temp dir");
    let path = tmp.path().join("definition.json");
    std::fs::write(
        &path,
        r#"{"definition":{"parts":[{"path":"model.bim","payload":"e30=","payloadType":"InlineBase64"}]}}"#,
    )
    .expect("write definition file");

    let assert = fabio()
        .args([
            "item",
            "update-definition",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
            "--id",
            "00000000-0000-0000-0000-000000000002",
            "--definition",
            &format!("@{}", path.to_str().unwrap()),
            "--options",
            r#"{"allowPurgeData":true}"#,
            "--dry-run",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let details = &extract_data(&json)["details"];
    assert_eq!(
        details["definition"]["parts"][0]["path"], "model.bim",
        "definition envelope should be read from the @file"
    );
    assert_eq!(details["options"]["allowPurgeData"], true);
    assert!(
        details["warning"]
            .as_str()
            .is_some_and(|w| w.contains("allowPurgeData")),
        "purge warning must appear in the dry-run preview"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn oversized_item_definition_is_rejected_before_http_submission() {
    use std::io::{BufWriter, Write};

    let server = wiremock::MockServer::start().await;
    let directory = tempfile::tempdir().unwrap();
    let definition = directory.path().join("definition.json");
    let mut body = BufWriter::new(std::fs::File::create(&definition).unwrap());
    // Write two individually valid 66 MB decoded parts without allocating their
    // contents in the test process or passing a giant argument on the CLI.
    let chunk = vec![b'A'; 88_000];
    body.write_all(br#"{"definition":{"parts":["#).unwrap();
    for (separator, part) in [("", "a"), (",", "b")] {
        write!(body, r#"{separator}{{"path":"{part}","payload":""#).unwrap();
        for _ in 0..1_000 {
            body.write_all(&chunk).unwrap();
        }
        body.write_all(br#"","payloadType":"InlineBase64"}"#)
            .unwrap();
    }
    body.write_all(b"]}}").unwrap();
    body.flush().unwrap();

    let result = common::mock_fabio(&server)
        .args([
            "item",
            "update-definition",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
            "--id",
            "00000000-0000-0000-0000-000000000002",
            "--definition",
            &format!("@{}", definition.display()),
        ])
        .timeout(std::time::Duration::from_mins(2))
        .assert()
        .failure();
    let error = common::parse_error(&result);
    assert_eq!(error["error"]["code"], "INVALID_INPUT");
    assert!(
        error["error"]["message"]
            .as_str()
            .unwrap()
            .contains("128 MB")
    );
    assert_eq!(server.received_requests().await.unwrap().len(), 0);
}

#[test]
fn item_bulk_import_allow_pairing_by_name_flag_dry_run() {
    // The --allow-pairing-by-name convenience flag sets options.allowPairingByName,
    // equivalent to including it in --content.
    let assert = fabio()
        .args([
            "item",
            "bulk-import-definitions",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
            "--content",
            r#"{"definitionParts":[]}"#,
            "--allow-pairing-by-name",
            "--dry-run",
        ])
        .assert()
        .success();
    let json = parse_json(&assert);
    let details = &extract_data(&json)["details"];
    assert_eq!(details["options"]["allowPairingByName"], true);
}

#[test]
fn item_bulk_definition_commands_require_request_body() {
    for command in ["bulk-export-definitions", "bulk-import-definitions"] {
        let output = fabio()
            .args([
                "item",
                command,
                "--workspace",
                "00000000-0000-0000-0000-000000000001",
                "--dry-run",
            ])
            .assert()
            .failure();
        let error: serde_json::Value =
            serde_json::from_slice(&output.get_output().stderr).expect("JSON error");
        assert_eq!(error["error"]["code"], "INVALID_INPUT", "{command}");
        assert!(
            error["error"]["message"]
                .as_str()
                .is_some_and(|message| message.contains("--file or --content")),
            "{command}"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bulk_import_uses_decoded_size_instead_of_serialized_request_size() {
    let server = wiremock::MockServer::start().await;
    let directory = tempfile::tempdir().unwrap();
    let request = directory.path().join("bulk-import.json");
    let workspace = "00000000-0000-0000-0000-000000000001";
    let request_path = format!("/workspaces/{workspace}/items/bulkImportDefinitions");

    // 132 MB of Base64 represents only 99 MB of definition data.
    write_bulk_import_request(&request, 66_000);
    let preview = common::mock_fabio(&server)
        .args([
            "item",
            "bulk-import-definitions",
            "--workspace",
            workspace,
            "--file",
        ])
        .arg(&request)
        .args(["--dry-run", "--query", "dry_run"])
        .timeout(std::time::Duration::from_mins(2))
        .assert()
        .success();
    assert_eq!(parse_json(&preview)["data"], true);

    // Two 66 MB decoded parts in different items; neither is oversized alone.
    write_bulk_import_request(&request, 88_000);
    let mut import = common::mock_fabio(&server);
    import
        .args([
            "item",
            "bulk-import-definitions",
            "--workspace",
            workspace,
            "--dry-run",
            "--file",
        ])
        .arg(&request);
    let mut rest = common::mock_fabio(&server);
    rest.args([
        "rest",
        "call",
        "--method",
        "post",
        "--path",
        &request_path,
        "--body",
    ])
    .arg(format!("@{}", request.display()));
    for mut command in [import, rest] {
        let result = command
            .timeout(std::time::Duration::from_mins(2))
            .assert()
            .failure();
        let error = common::parse_error(&result);
        assert_eq!(error["error"]["code"], "INVALID_INPUT");
        assert!(
            error["error"]["message"]
                .as_str()
                .unwrap()
                .contains("132000000 decoded bytes")
        );
    }
    assert_eq!(server.received_requests().await.unwrap().len(), 0);
}

fn write_bulk_import_request(request: &std::path::Path, encoded_chunk_size: usize) {
    use std::io::{BufWriter, Write};

    let mut body = BufWriter::new(std::fs::File::create(request).unwrap());
    let chunk = vec![b'A'; encoded_chunk_size];
    body.write_all(br#"{"definitionParts":["#).unwrap();
    for (separator, item) in [("", "A"), (",", "B")] {
        write!(
            body,
            r#"{separator}{{"path":"/{item}.Notebook/notebook-content.py","payload":""#
        )
        .unwrap();
        for _ in 0..1_000 {
            body.write_all(&chunk).unwrap();
        }
        body.write_all(br#"","payloadType":"InlineBase64"}"#)
            .unwrap();
    }
    body.write_all(b"]}").unwrap();
    body.flush().unwrap();
}

#[test]
#[ignore = "creates disposable Fabric workspaces using FABIO_TEST_CAPACITY_ID"]
fn item_bulk_import_round_trips_definition_parts_live() {
    let source = common::ScopedTestWorkspace::create("bulk_import_source");
    let target = common::ScopedTestWorkspace::create("bulk_import_target");
    let fixture = common::ScopedTestItem::create_in(&source.id, "notebook", "bulk_import_notebook");
    let exported = fabio()
        .args([
            "item",
            "bulk-export-definitions",
            "--workspace",
            &source.id,
            "--content",
            r#"{"mode":"All"}"#,
        ])
        .timeout(std::time::Duration::from_mins(4))
        .assert()
        .success();
    let exported = parse_json(&exported);
    let parts = exported["data"]["definitionParts"].as_array().unwrap();
    assert_ne!(parts.len(), 0);
    let input = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(
        input.path(),
        serde_json::json!({"definitionParts": parts}).to_string(),
    )
    .unwrap();
    let imported = fabio()
        .args([
            "item",
            "bulk-import-definitions",
            "--workspace",
            &target.id,
            "--file",
        ])
        .arg(input.path())
        .timeout(std::time::Duration::from_mins(4))
        .assert()
        .success();
    let imported = parse_json(&imported);
    let details = imported["data"]["importItemDefinitionsDetails"]
        .as_array()
        .unwrap();
    assert_eq!(details.len(), 1);
    assert_eq!(details[0]["operationStatus"], "Succeeded");
    let listed = fabio()
        .args(["--readonly", "notebook", "list", "--workspace", &target.id])
        .assert()
        .success();
    assert_eq!(parse_json(&listed)["data"][0]["displayName"], fixture.name);
    fixture.cleanup();
    target.cleanup();
    source.cleanup();
}

#[test]
fn item_bulk_import_item_options_dry_run() {
    let logical_id = "88436e65-6ed1-8185-49ff-f61077fc73d4";
    let item_options =
        format!(r#"[{{"logicalId":"{logical_id}","options":{{"validateOnly":true}}}}]"#);
    let assert = fabio()
        .args([
            "item",
            "bulk-import-definitions",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
            "--content",
            r#"{"definitionParts":[],"options":{"allowPairingByName":true}}"#,
            "--item-options",
            &item_options,
            "--dry-run",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let details = &extract_data(&json)["details"];
    assert_eq!(
        details["options"]["itemOptionsByLogicalId"][0]["logicalId"],
        logical_id
    );
    assert_eq!(
        details["options"]["itemOptionsByLogicalId"][0]["options"]["validateOnly"],
        true
    );
}

#[test]
fn item_bulk_import_deployment_plan_reference_dry_run() {
    let logical_id = "22222222-2222-2222-2222-222222222222";
    let assert = fabio()
        .args([
            "item",
            "bulk-import-definitions",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
            "--content",
            r#"{"definitionParts":[]}"#,
            "--deployment-plan-logical-id",
            logical_id,
            "--dry-run",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let reference = &extract_data(&json)["details"]["options"]["deploymentPlan"];
    assert_eq!(reference["referenceType"], "ByLogicalId");
    assert_eq!(reference["logicalId"], logical_id);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn item_bulk_import_plan_references_reach_beta_endpoint() {
    use wiremock::matchers::{body_json, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let workspace = "aaaaaaaa-1111-2222-3333-444444444444";
    let plan = "bbbbbbbb-1111-2222-3333-444444444444";
    let body = serde_json::json!({
        "definitionParts": [],
        "options": {"deploymentPlan": {"referenceType": "ByLogicalId", "logicalId": plan}}
    });
    for inline in [false, true] {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path(format!(
                "/workspaces/{workspace}/items/bulkImportDefinitions"
            )))
            .and(query_param("beta", "true"))
            .and(body_json(&body))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({"status": "Succeeded"})),
            )
            .expect(1)
            .mount(&server)
            .await;
        let content = if inline {
            body.to_string()
        } else {
            serde_json::json!({"definitionParts": []}).to_string()
        };
        let mut cmd = common::mock_fabio(&server);
        cmd.args([
            "item",
            "bulk-import-definitions",
            "--workspace",
            workspace,
            "--content",
            &content,
        ]);
        if !inline {
            cmd.args(["--deployment-plan-logical-id", plan]);
        }
        let output = cmd.assert().success();
        assert_eq!(parse_json(&output)["data"]["status"], "Succeeded");
    }
}

#[test]
fn item_bulk_import_deployment_plan_logical_id_validates_options() {
    let output = fabio()
        .args([
            "item",
            "bulk-import-definitions",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
            "--content",
            r#"{"definitionParts":[],"options":false}"#,
            "--deployment-plan-logical-id",
            "22222222-2222-2222-2222-222222222222",
            "--dry-run",
        ])
        .assert()
        .failure();
    let error: serde_json::Value =
        serde_json::from_slice(&output.get_output().stderr).expect("JSON error");
    assert_eq!(error["error"]["code"], "INVALID_INPUT");
    assert!(
        error["error"]["message"]
            .as_str()
            .is_some_and(|message| message.contains("'options'"))
    );
}

#[test]
fn item_bulk_import_body_deployment_plan_reference_dry_run() {
    let assert = fabio()
        .args([
            "item",
            "bulk-import-definitions",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
            "--content",
            r#"{"definitionParts":[],"options":{"deploymentPlan":{"referenceType":"ByLogicalId","logicalId":"22222222-2222-2222-2222-222222222222"}}}"#,
            "--dry-run",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let reference = &extract_data(&json)["details"]["options"]["deploymentPlan"];
    assert_eq!(reference["referenceType"], "ByLogicalId");
    assert_eq!(
        reference["logicalId"],
        "22222222-2222-2222-2222-222222222222"
    );
}

#[test]
fn item_bulk_import_item_options_purge_is_destructive() {
    // A per-item option nesting allowPurgeData makes the bulk import irreversible;
    // the dry-run must carry the purge warning + destructive signal.
    let logical_id = "88436e65-6ed1-8185-49ff-f61077fc73d4";
    let item_options =
        format!(r#"[{{"logicalId":"{logical_id}","options":{{"allowPurgeData":true}}}}]"#);
    let assert = fabio()
        .args([
            "item",
            "bulk-import-definitions",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
            "--content",
            r#"{"definitionParts":[]}"#,
            "--item-options",
            &item_options,
            "--dry-run",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["destructive"], true);
    assert!(
        data["details"]["warning"]
            .as_str()
            .is_some_and(|w| w.contains("allowPurgeData")),
        "nested-purge bulk import preview must warn"
    );
}

// ===========================================================================
// item exists — returns {exists: true/false}, never errors on 404
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_exists_returns_true_for_existing_item() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "item",
            "exists",
            "--workspace",
            &cfg.source_workspace,
            "--id",
            &cfg.source_lakehouse,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["exists"], true);
    assert_eq!(data["id"], cfg.source_lakehouse);
    assert_eq!(data["workspaceId"], cfg.source_workspace);
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_exists_returns_false_for_nonexistent_item() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "item",
            "exists",
            "--workspace",
            &cfg.source_workspace,
            "--id",
            "00000000-0000-0000-0000-000000000099",
        ])
        .assert()
        .success(); // Never errors — returns {exists: false}

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["exists"], false);
    assert_eq!(data["id"], "00000000-0000-0000-0000-000000000099");
}

// ===========================================================================
// item url — returns Fabric portal URL (no API call)
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_url_returns_portal_url_with_type() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "item",
            "url",
            "--workspace",
            &cfg.source_workspace,
            "--id",
            &cfg.source_lakehouse,
            "--type",
            "Lakehouse",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    let url = data["url"].as_str().unwrap();

    assert!(
        url.starts_with("https://app.fabric.microsoft.com/groups/"),
        "URL should start with portal base: {url}"
    );
    assert!(
        url.contains("/lakehouses/"),
        "Lakehouse type should map to /lakehouses/ path: {url}"
    );
    assert!(
        url.contains(&cfg.source_lakehouse),
        "URL should contain item ID: {url}"
    );
    assert_eq!(data["itemId"], cfg.source_lakehouse);
    assert_eq!(data["workspaceId"], cfg.source_workspace);
    assert_eq!(data["itemType"], "Lakehouse");
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_url_returns_generic_path_without_type() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "item",
            "url",
            "--workspace",
            &cfg.source_workspace,
            "--id",
            &cfg.source_lakehouse,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    let url = data["url"].as_str().unwrap();

    assert!(
        url.contains("/items/"),
        "Without --type, should use generic /items/ path: {url}"
    );
    // No itemType field when --type is not provided
    assert!(
        data.get("itemType").is_none(),
        "itemType should not be present without --type flag"
    );
}

// ===========================================================================
// item inspect — aggregated view (metadata + definition + connections)
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_inspect_returns_metadata() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "item",
            "inspect",
            "--workspace",
            &cfg.source_workspace,
            "--id",
            &cfg.source_lakehouse,
        ])
        .timeout(std::time::Duration::from_mins(1))
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);

    // Metadata is always present
    assert!(data.get("metadata").is_some(), "inspect must have metadata");
    let metadata = &data["metadata"];
    assert_eq!(metadata["id"], cfg.source_lakehouse);
    assert!(metadata.get("displayName").is_some());
    assert!(metadata.get("type").is_some());
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_inspect_notebook_includes_definition() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "item",
            "inspect",
            "--workspace",
            &cfg.source_workspace,
            "--id",
            &cfg.notebook_id,
        ])
        .timeout(std::time::Duration::from_mins(1))
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);

    // Notebooks support definitions
    assert!(data.get("metadata").is_some());
    assert!(
        data.get("definition").is_some(),
        "Notebook inspect should include definition"
    );
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_inspect_nonexistent_item_fails() {
    let cfg = TestConfig::from_env();

    fabio()
        .args([
            "item",
            "inspect",
            "--workspace",
            &cfg.source_workspace,
            "--id",
            "00000000-0000-0000-0000-000000000099",
        ])
        .assert()
        .failure();
}

// ---------------------------------------------------------------------------
// item list --folder filter
// ---------------------------------------------------------------------------

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_list_with_folder_filter_nonexistent() {
    let cfg = TestConfig::from_env();

    // A folder ID that doesn't exist should return zero results
    let assert = fabio()
        .args([
            "item",
            "list",
            "--workspace",
            &cfg.source_workspace,
            "--folder",
            "00000000-0000-0000-0000-000000000099",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    let arr = data.as_array().unwrap();
    assert!(
        arr.is_empty(),
        "expected no items for nonexistent folder, got {}",
        arr.len()
    );
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_list_folder_combined_with_type() {
    let cfg = TestConfig::from_env();

    // Both filters together — should succeed even with no matches
    let assert = fabio()
        .args([
            "item",
            "list",
            "--workspace",
            &cfg.source_workspace,
            "--type",
            "Notebook",
            "--folder",
            "00000000-0000-0000-0000-000000000099",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    let arr = data.as_array().unwrap();
    assert!(
        arr.is_empty(),
        "expected no items for nonexistent folder + type combo"
    );
}

// ─── Bulk Create ─────────────────────────────────────────────────────────────

#[test]
fn item_bulk_create_dry_run() {
    let assert = fabio()
        .args([
            "--dry-run",
            "item",
            "bulk-create",
            "--workspace",
            "aaaaaaaa-1111-2222-3333-444444444444",
            "--content",
            r#"[{"displayName":"BulkItem1","type":"Lakehouse"},{"displayName":"BulkItem2","type":"Lakehouse"}]"#,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert_eq!(data["details"]["count"], 2);
}

#[test]
fn item_bulk_create_empty_array_fails() {
    let assert = fabio()
        .args([
            "item",
            "bulk-create",
            "--workspace",
            "aaaaaaaa-1111-2222-3333-444444444444",
            "--content",
            "[]",
        ])
        .assert()
        .failure();

    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);
    let err: serde_json::Value = serde_json::from_str(&stderr).unwrap();
    assert_eq!(err["error"]["code"], "INVALID_INPUT");
    assert!(err["error"]["message"].as_str().unwrap().contains("empty"));
}

#[test]
fn item_bulk_create_non_array_fails() {
    let assert = fabio()
        .args([
            "item",
            "bulk-create",
            "--workspace",
            "aaaaaaaa-1111-2222-3333-444444444444",
            "--content",
            r#"{"displayName":"Single","type":"Lakehouse"}"#,
        ])
        .assert()
        .failure();

    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);
    let err: serde_json::Value = serde_json::from_str(&stderr).unwrap();
    assert_eq!(err["error"]["code"], "INVALID_INPUT");
    assert!(err["error"]["message"].as_str().unwrap().contains("array"));
}

// ─── Bulk Delete ─────────────────────────────────────────────────────────────

#[test]
fn item_bulk_delete_dry_run() {
    let assert = fabio()
        .args([
            "--dry-run",
            "item",
            "bulk-delete",
            "--workspace",
            "aaaaaaaa-1111-2222-3333-444444444444",
            "--ids",
            "id1,id2,id3",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert_eq!(data["details"]["count"], 3);
}

#[test]
fn item_bulk_delete_no_ids_fails() {
    let assert = fabio()
        .args([
            "item",
            "bulk-delete",
            "--workspace",
            "aaaaaaaa-1111-2222-3333-444444444444",
            "--ids",
            "",
        ])
        .assert()
        .failure();

    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);
    let err: serde_json::Value = serde_json::from_str(&stderr).unwrap();
    assert_eq!(err["error"]["code"], "INVALID_INPUT");
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_bulk_create_and_delete_live() {
    let cfg = TestConfig::from_env();

    // Bulk-create 2 lakehouses
    let items_json = serde_json::json!([
        {"displayName": "BulkTest1E2e", "type": "Lakehouse"},
        {"displayName": "BulkTest2E2e", "type": "Lakehouse"},
    ])
    .to_string();

    let assert = fabio()
        .args([
            "item",
            "bulk-create",
            "--workspace",
            &cfg.source_workspace,
            "--content",
            &items_json,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["succeeded"], 2);
    assert_eq!(data["failed"], 0);
    let items = data["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);

    // Extract IDs for cleanup
    let id1 = items[0]["id"].as_str().unwrap();
    let id2 = items[1]["id"].as_str().unwrap();
    let ids = format!("{id1},{id2}");

    // Bulk-delete both
    let assert = fabio()
        .args([
            "item",
            "bulk-delete",
            "--workspace",
            &cfg.source_workspace,
            "--ids",
            &ids,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["succeeded"], 2);
    assert_eq!(data["failed"], 0);
}

// ===========================================================================
// item delete --hard-delete (dry-run, no live tenant required)
// ===========================================================================

#[test]
fn item_delete_hard_delete_dry_run() {
    let assert = fabio()
        .args([
            "--dry-run",
            "item",
            "delete",
            "--workspace",
            "aaaaaaaa-1111-2222-3333-444444444444",
            "--id",
            "bbbbbbbb-1111-2222-3333-444444444444",
            "--hard-delete",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert_eq!(data["details"]["hardDelete"], true);
}

#[test]
fn item_delete_without_hard_delete_dry_run() {
    let assert = fabio()
        .args([
            "--dry-run",
            "item",
            "delete",
            "--workspace",
            "aaaaaaaa-1111-2222-3333-444444444444",
            "--id",
            "bbbbbbbb-1111-2222-3333-444444444444",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert_eq!(data["details"]["hardDelete"], false);
}

// ===========================================================================
// item move-to-folder (dry-run + live)
// ===========================================================================

#[test]
fn item_move_to_folder_dry_run() {
    let assert = fabio()
        .args([
            "--dry-run",
            "item",
            "move-to-folder",
            "--workspace",
            "aaaaaaaa-1111-2222-3333-444444444444",
            "--id",
            "bbbbbbbb-1111-2222-3333-444444444444",
            "--folder-id",
            "cccccccc-1111-2222-3333-444444444444",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert_eq!(
        data["details"]["targetFolderId"],
        "cccccccc-1111-2222-3333-444444444444"
    );
}

#[test]
fn item_move_to_folder_root_dry_run() {
    // Omitting --folder-id moves to workspace root (null)
    let assert = fabio()
        .args([
            "--dry-run",
            "item",
            "move-to-folder",
            "--workspace",
            "aaaaaaaa-1111-2222-3333-444444444444",
            "--id",
            "bbbbbbbb-1111-2222-3333-444444444444",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert!(data["details"]["targetFolderId"].is_null());
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_move_to_folder_not_found() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "item",
            "move-to-folder",
            "--workspace",
            &cfg.source_workspace,
            "--id",
            "00000000-0000-0000-0000-000000000000",
            "--folder-id",
            "00000000-0000-0000-0000-000000000001",
        ])
        .assert()
        .failure();

    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);
    let err_json: serde_json::Value = serde_json::from_str(&stderr).unwrap();
    let code = err_json["error"]["code"].as_str().unwrap_or("");
    assert!(
        code == "NOT_FOUND" || code == "API_ERROR",
        "Expected NOT_FOUND or API_ERROR, got: {code}"
    );
}

// ─── Item List with folder/recursive/include flags ──────────────────────────

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_list_with_recursive_flag() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "item",
            "list",
            "--workspace",
            &cfg.source_workspace,
            "--recursive",
            "true",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert!(data.is_array());
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_list_with_include_flag() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "item",
            "list",
            "--workspace",
            &cfg.source_workspace,
            "--include",
            "description",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert!(data.is_array());
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_list_with_type_and_recursive() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "item",
            "list",
            "--workspace",
            &cfg.source_workspace,
            "--type",
            "Lakehouse",
            "--recursive",
            "true",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert!(data.is_array());
}

// ===========================================================================
// item list-downstream-relations / list-upstream-relations (beta API)
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_list_downstream_relations_returns_object() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "item",
            "list-downstream-relations",
            "--workspace",
            &cfg.source_workspace,
            "--id",
            &cfg.source_lakehouse,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    // Response is an object with items/relations/workspaces arrays (possibly empty).
    assert!(data.is_object(), "Expected object, got: {data}");
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_list_upstream_relations_returns_object() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "item",
            "list-upstream-relations",
            "--workspace",
            &cfg.source_workspace,
            "--id",
            &cfg.source_lakehouse,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert!(data.is_object(), "Expected object, got: {data}");
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn item_list_downstream_relations_invalid_item_fails() {
    let cfg = TestConfig::from_env();

    fabio()
        .args([
            "item",
            "list-downstream-relations",
            "--workspace",
            &cfg.source_workspace,
            "--id",
            "00000000-0000-0000-0000-000000000000",
        ])
        .assert()
        .failure();
}

// ===========================================================================
// Sensitivity label support
// ===========================================================================

#[test]
fn item_create_dry_run_with_sensitivity_label() {
    let assert = fabio()
        .args([
            "--dry-run",
            "item",
            "create",
            "--workspace",
            "aaaaaaaa-1111-2222-3333-444444444444",
            "--name",
            "Labeled Item",
            "--type",
            "Lakehouse",
            "--sensitivity-label",
            "cccccccc-1111-2222-3333-444444444444",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert_eq!(
        data["details"]["sensitivityLabel"],
        "cccccccc-1111-2222-3333-444444444444"
    );
}

#[test]
fn item_create_dry_run_without_sensitivity_label() {
    let assert = fabio()
        .args([
            "--dry-run",
            "item",
            "create",
            "--workspace",
            "aaaaaaaa-1111-2222-3333-444444444444",
            "--name",
            "Unlabeled Item",
            "--type",
            "Lakehouse",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert!(
        data["details"]["sensitivityLabel"].is_null(),
        "sensitivityLabel should be null when not provided"
    );
}

// ── Typed create commands with sensitivity label (dry-run) ───────────────────

#[test]
fn lakehouse_create_dry_run_with_sensitivity_label() {
    let assert = fabio()
        .args([
            "--dry-run",
            "lakehouse",
            "create",
            "--workspace",
            "aaaaaaaa-1111-2222-3333-444444444444",
            "--name",
            "LabeledLH",
            "--sensitivity-label",
            "cccccccc-1111-2222-3333-444444444444",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert_eq!(
        data["details"]["sensitivityLabel"],
        "cccccccc-1111-2222-3333-444444444444"
    );
}

/// Endorsement is READ-ONLY (no public set API). Validate the read commands:
/// `list-endorsements` returns Power BI-lineage items with an endorsement
/// field, the `--endorsement` filter works, and `show-endorsement` on a
/// Fabric-native (non-endorsable-via-API) item returns a clear error. Uses the
/// admin metadata scanner, so the test identity must be a Fabric admin.
#[test]
#[ignore = "requires live Fabric tenant + Fabric-admin (metadata scanner)"]
#[serial]
fn item_endorsement_read_lifecycle() {
    let cfg = TestConfig::from_env();
    let ws = &cfg.source_workspace;

    // list-endorsements: every row has an endorsement field (None when unset).
    let assert = fabio()
        .args(["item", "list-endorsements", "--workspace", ws])
        .timeout(std::time::Duration::from_mins(2))
        .assert()
        .success();
    let rows_json = parse_json(&assert);
    let rows = extract_data(&rows_json);
    for r in rows.as_array().unwrap() {
        assert!(
            r.get("endorsement").is_some(),
            "each row must carry an endorsement field: {r}"
        );
    }

    // Filter by a valid level (Certified) — succeeds (may be empty).
    fabio()
        .args([
            "item",
            "list-endorsements",
            "--workspace",
            ws,
            "--endorsement",
            "Certified",
        ])
        .assert()
        .success();

    // An invalid endorsement filter is rejected.
    fabio()
        .args([
            "item",
            "list-endorsements",
            "--workspace",
            ws,
            "--endorsement",
            "Gold",
        ])
        .assert()
        .failure();

    // show-endorsement on a Fabric-native type (Lakehouse) returns a clear
    // error — endorsement isn't readable for it via the Power BI API.
    let assert = fabio()
        .args(["item", "list", "--workspace", ws, "--type", "Lakehouse"])
        .assert()
        .success();
    let lh_json = parse_json(&assert);
    if let Some(lh) = extract_data(&lh_json)
        .as_array()
        .and_then(|a| a.first())
        .and_then(|i| i["id"].as_str())
    {
        fabio()
            .args(["item", "show-endorsement", "--workspace", ws, "--id", lh])
            .assert()
            .failure();
    }
}

// ---------------------------------------------------------------------------
// create-external-data-share recipient shape (offline dry-run regression)
//
// The API rejects the old {objectId, recipientType} recipient shape (HTTP 500);
// it requires a discriminated union: User -> {type, userPrincipalName} and
// ServicePrincipal -> {type, principalId, tenantId}. These run offline (the
// recipient body is built and the dry-run guard fires before any network call).
// ---------------------------------------------------------------------------

#[test]
fn create_external_data_share_user_shape() {
    let assert = fabio()
        .args([
            "--dry-run",
            "item",
            "create-external-data-share",
            "--workspace",
            "aaaaaaaa-1111-2222-3333-444444444444",
            "--id",
            "bbbbbbbb-1111-2222-3333-444444444444",
            "--paths",
            "Files/data.csv",
            "--recipient-type",
            "User",
            "--recipient-email",
            "alice@contoso.com",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    let recipient = &data["details"]["recipient"];
    assert_eq!(recipient["type"], "User");
    assert_eq!(recipient["userPrincipalName"], "alice@contoso.com");
    // Must NOT use the old, rejected fields.
    assert!(recipient.get("objectId").is_none());
    assert!(recipient.get("recipientType").is_none());
}

#[test]
fn create_external_data_share_service_principal_shape() {
    let assert = fabio()
        .args([
            "--dry-run",
            "item",
            "create-external-data-share",
            "--workspace",
            "aaaaaaaa-1111-2222-3333-444444444444",
            "--id",
            "bbbbbbbb-1111-2222-3333-444444444444",
            "--paths",
            "Files/data.csv",
            "--recipient-type",
            "ServicePrincipal",
            "--recipient-id",
            "cccccccc-1111-2222-3333-444444444444",
            "--recipient-tenant-id",
            "dddddddd-1111-2222-3333-444444444444",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    let recipient = &data["details"]["recipient"];
    assert_eq!(recipient["type"], "ServicePrincipal");
    assert_eq!(
        recipient["principalId"],
        "cccccccc-1111-2222-3333-444444444444"
    );
    assert_eq!(
        recipient["tenantId"],
        "dddddddd-1111-2222-3333-444444444444"
    );
}

#[test]
fn create_external_data_share_user_requires_email() {
    fabio()
        .args([
            "item",
            "create-external-data-share",
            "--workspace",
            "aaaaaaaa-1111-2222-3333-444444444444",
            "--id",
            "bbbbbbbb-1111-2222-3333-444444444444",
            "--paths",
            "Files/data.csv",
            "--recipient-type",
            "User",
        ])
        .assert()
        .failure();
}

// ---------------------------------------------------------------------------
// assign-identity body/beta shape (offline dry-run regression)
//
// The associate-identity API requires an `assignmentType` body field and the
// `?beta=true` query param; the old empty {} body without beta always failed
// (InvalidInput / BetaParameterRequired).
// ---------------------------------------------------------------------------

#[test]
fn assign_identity_includes_assignment_type() {
    let assert = fabio()
        .args([
            "--dry-run",
            "item",
            "assign-identity",
            "--workspace",
            "aaaaaaaa-1111-2222-3333-444444444444",
            "--id",
            "bbbbbbbb-1111-2222-3333-444444444444",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["details"]["assignmentType"], "Caller");
}

// item apply-tags body field must be `tags` (not `tagIds`, which the API
// rejects with InvalidInput). Offline dry-run regression.
#[test]
fn item_apply_tags_uses_tags_field() {
    let assert = fabio()
        .args([
            "--dry-run",
            "item",
            "apply-tags",
            "--workspace",
            "aaaaaaaa-1111-2222-3333-444444444444",
            "--id",
            "bbbbbbbb-1111-2222-3333-444444444444",
            "--tag-ids",
            "cccccccc-1111-2222-3333-444444444444",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert!(data["details"]["tags"].is_array());
    assert!(data["details"].get("tagIds").is_none());
}

// get-invitation requires --provider-tenant-id (providerTenantId is a REQUIRED
// query param). Offline clap-validation regression.
#[test]
fn get_invitation_requires_provider_tenant_id() {
    fabio()
        .args([
            "item",
            "get-invitation",
            "--invitation-id",
            "aaaaaaaa-1111-2222-3333-444444444444",
        ])
        .assert()
        .failure();
}
