//! End-to-end integration tests for `fabio workspace` commands.

mod common;

use common::{TestConfig, extract_count, extract_data, fabio, parse_json, unique_name};
use predicates::prelude::*;
use serial_test::serial;
use wiremock::matchers::{body_json, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const OUTBOUND_RULE: &str = "bbbbbbbb-1111-2222-3333-444444444444";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn workspace_show_preserves_identity_item_reference() {
    let server = MockServer::start().await;
    let workspace = "aaaaaaaa-1111-2222-3333-444444444444";
    let identity = "bbbbbbbb-1111-2222-3333-444444444444";
    let body = serde_json::json!({
        "id": workspace, "displayName": "Mock workspace",
        "workspaceIdentity": {
            "applicationId": identity, "servicePrincipalId": identity,
            "identityReference": {"referenceType": "ById", "itemId": identity, "workspaceId": workspace}
        }
    });
    Mock::given(method("GET"))
        .and(path(format!("/workspaces/{workspace}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(&body))
        .expect(1)
        .mount(&server)
        .await;
    let output = common::mock_fabio(&server)
        .args(["workspace", "show", "--id", workspace])
        .assert()
        .success();
    assert_eq!(parse_json(&output)["data"], body);
}

#[test]
fn test_create_outbound_ip_firewall_rule_dry_run() {
    let workspace = "aaaaaaaa-1111-2222-3333-444444444444";
    let output = fabio()
        .args([
            "--dry-run",
            "workspace",
            "create-outbound-ip-firewall-rule",
            "--workspace",
            workspace,
            "--type",
            "fqdn",
            "--host",
            "db.example.com",
            "--ports",
            "1433,8000-8080",
        ])
        .assert()
        .success();
    let json = parse_json(&output);
    let data = extract_data(&json);
    assert_eq!(
        data["would_execute"],
        "workspace create-outbound-ip-firewall-rule"
    );
    assert_eq!(data["details"]["type"], "Fqdn");
}

#[test]
fn test_update_outbound_ip_firewall_rule_requires_fields() {
    fabio()
        .args([
            "--dry-run",
            "workspace",
            "update-outbound-ip-firewall-rule",
            "--workspace",
            "aaaaaaaa-1111-2222-3333-444444444444",
            "--rule-id",
            OUTBOUND_RULE,
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "At least one of --host or --ports",
        ));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_delete_outbound_ip_firewall_rule_rejects_malformed_workspace() {
    let server = MockServer::start().await;
    for suffix in ["#", "?x=1"] {
        let workspace = format!("aaaaaaaa-1111-2222-3333-444444444444{suffix}");
        for dry_run in [false, true] {
            let mut command = common::mock_fabio(&server);
            command.args([
                "workspace",
                "delete-outbound-ip-firewall-rule",
                "--workspace",
                &workspace,
                "--rule-id",
                OUTBOUND_RULE,
            ]);
            if dry_run {
                command.arg("--dry-run");
            }
            command
                .assert()
                .failure()
                .stderr(predicate::str::contains("--workspace must be a valid UUID"));
        }
    }
    assert_eq!(server.received_requests().await.unwrap().len(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_delete_outbound_ip_firewall_rule_valid_workspace() {
    let server = MockServer::start().await;
    let workspace = "aaaaaaaa-1111-2222-3333-444444444444";
    Mock::given(method("DELETE"))
        .and(path(format!(
            "/workspaces/{workspace}/networking/communicationPolicy/outbound/ipFirewallRules/{OUTBOUND_RULE}"
        )))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;
    for dry_run in [true, false] {
        let mut command = common::mock_fabio(&server);
        command.args([
            "workspace",
            "delete-outbound-ip-firewall-rule",
            "--workspace",
            workspace,
            "--rule-id",
            OUTBOUND_RULE,
        ]);
        if dry_run {
            command.arg("--dry-run");
        }
        let output = command.assert().success();
        if dry_run {
            let json = parse_json(&output);
            assert_eq!(json["data"]["destructive"], true);
            assert_eq!(json["data"]["details"]["workspace"], workspace);
        }
    }
}

#[tokio::test]
async fn test_list_outbound_ip_firewall_rules_includes_status() {
    let server = MockServer::start().await;
    let workspace = "aaaaaaaa-1111-2222-3333-444444444444";
    Mock::given(method("GET"))
        .and(path(format!(
            "/workspaces/{workspace}/networking/communicationPolicy/outbound/ipFirewallRules"
        )))
        .and(query_param("include", "Status"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "value": [{
                "id": OUTBOUND_RULE,
                "type": "Fqdn",
                "host": "db.example.com",
                "ports": "1433",
                "status": "Active"
            }]
        })))
        .expect(1)
        .mount(&server)
        .await;
    let output = common::mock_fabio(&server)
        .args([
            "workspace",
            "list-outbound-ip-firewall-rules",
            "--workspace",
            workspace,
            "--include-status",
        ])
        .assert()
        .success();
    let json = parse_json(&output);
    assert_eq!(extract_data(&json)[0]["status"], "Active");
}

#[tokio::test]
async fn test_outbound_ip_firewall_rule_create_show_and_update() {
    let server = MockServer::start().await;
    let workspace = "aaaaaaaa-1111-2222-3333-444444444444";
    let rules =
        format!("/workspaces/{workspace}/networking/communicationPolicy/outbound/ipFirewallRules");
    let rule = format!("{rules}/{OUTBOUND_RULE}");
    let initial = serde_json::json!({"type": "Ipv4", "host": "192.0.2.1", "ports": "443"});
    let created = serde_json::json!({"id": OUTBOUND_RULE, "type": "Ipv4", "host": "192.0.2.1", "ports": "443", "status": "Pending"});
    Mock::given(method("POST"))
        .and(path(&rules))
        .and(body_json(&initial))
        .respond_with(ResponseTemplate::new(201).set_body_json(&created))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(&rule))
        .and(query_param("include", "Status"))
        .respond_with(ResponseTemplate::new(200).set_body_json(&created))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("PATCH"))
        .and(path(&rule))
        .and(body_json(serde_json::json!({"ports": "8443"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            serde_json::json!({"id": OUTBOUND_RULE, "ports": "8443", "status": "Pending"}),
        ))
        .expect(1)
        .mount(&server)
        .await;

    let create = common::mock_fabio(&server)
        .args([
            "workspace",
            "create-outbound-ip-firewall-rule",
            "--workspace",
            workspace,
            "--type",
            "ipv4",
            "--host",
            "192.0.2.1",
            "--ports",
            "443",
        ])
        .assert()
        .success();
    assert_eq!(parse_json(&create)["data"], created);

    let show = common::mock_fabio(&server)
        .args([
            "--readonly",
            "workspace",
            "show-outbound-ip-firewall-rule",
            "--workspace",
            workspace,
            "--rule-id",
            OUTBOUND_RULE,
            "--include-status",
        ])
        .assert()
        .success();
    assert_eq!(parse_json(&show)["data"], created);

    let update = common::mock_fabio(&server)
        .args([
            "workspace",
            "update-outbound-ip-firewall-rule",
            "--workspace",
            workspace,
            "--rule-id",
            OUTBOUND_RULE,
            "--ports",
            "8443",
        ])
        .assert()
        .success();
    assert_eq!(parse_json(&update)["data"]["ports"], "8443");
}

#[tokio::test]
async fn test_outbound_ip_firewall_bulk_create_posts_one_batch() {
    let server = MockServer::start().await;
    let workspace = "aaaaaaaa-1111-2222-3333-444444444444";
    let body = serde_json::json!({"rules": [
        {"type": "Ipv4", "host": "192.0.2.1", "ports": "443"},
        {"type": "Fqdn", "host": "example.com", "ports": "8443"}
    ]});
    let returned = serde_json::json!([
        {"id": OUTBOUND_RULE, "status": "Pending"},
        {"id": "cccccccc-1111-2222-3333-444444444444", "status": "Pending"}
    ]);
    Mock::given(method("POST"))
        .and(path(format!("/workspaces/{workspace}/networking/communicationPolicy/outbound/ipFirewallRules/bulkCreate")))
        .and(body_json(&body))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({"value": returned})))
        .expect(1)
        .mount(&server)
        .await;
    let args = [
        "workspace",
        "bulk-create-outbound-ip-firewall-rules",
        "--workspace",
        workspace,
        "--content",
    ];
    let malformed = common::mock_fabio(&server)
        .args(args)
        .arg(r#"{"rules":[]}"#)
        .assert()
        .failure();
    assert_eq!(
        common::parse_error(&malformed)["error"]["code"],
        "INVALID_INPUT"
    );
    let preview = common::mock_fabio(&server)
        .arg("--dry-run")
        .args(args)
        .arg(body.to_string())
        .assert()
        .success();
    assert_eq!(parse_json(&preview)["data"]["details"], body);
    let created = common::mock_fabio(&server)
        .args(args)
        .arg(body.to_string())
        .assert()
        .success();
    assert_eq!(parse_json(&created)["data"], returned);
}

#[test]
#[ignore = "requires live Fabric tenant with outbound access protection enabled"]
#[serial]
fn workspace_list_outbound_ip_firewall_rules_live() {
    let cfg = TestConfig::from_env();
    fabio()
        .args([
            "workspace",
            "list-outbound-ip-firewall-rules",
            "--workspace",
            &cfg.source_workspace,
            "--include-status",
        ])
        .assert()
        .success();
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_list_returns_workspaces() {
    let assert = fabio().args(["workspace", "list"]).assert().success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    let count = extract_count(&json);

    assert!(count > 0, "expected at least one workspace");
    assert!(data.is_array());
    let arr = data.as_array().unwrap();
    assert_ne!(arr.len(), 0);

    // Each workspace should have id, displayName, type
    let first = &arr[0];
    assert!(first.get("id").is_some());
    assert!(first.get("displayName").is_some());
    assert!(first.get("type").is_some());
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_list_table_format() {
    fabio()
        .args(["--output", "table", "workspace", "list"])
        .assert()
        .success()
        .stdout(predicate::str::contains("NAME"))
        .stdout(predicate::str::contains("ID"))
        .stdout(predicate::str::contains("TYPE"));
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_list_plain_format() {
    let cfg = TestConfig::from_env();

    fabio()
        .args(["--output", "plain", "workspace", "list"])
        .assert()
        .success()
        .stdout(predicate::str::contains(&cfg.source_workspace));
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_show_returns_details() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args(["workspace", "show", "--id", &cfg.source_workspace])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);

    assert_eq!(data["id"], cfg.source_workspace);
    assert!(data.get("displayName").is_some());
    assert!(data.get("capacityId").is_some());
    assert!(data.get("type").is_some());
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_show_not_found() {
    let assert = fabio()
        .args([
            "workspace",
            "show",
            "--id",
            "00000000-0000-0000-0000-000000000000",
        ])
        .assert()
        .failure();

    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);
    let err_json: serde_json::Value = serde_json::from_str(&stderr).unwrap();
    let code = err_json["error"]["code"].as_str().unwrap_or("");
    // Fabric may return API_ERROR or NOT_FOUND for invalid workspace IDs
    assert!(
        code == "NOT_FOUND" || code == "API_ERROR",
        "Expected NOT_FOUND or API_ERROR, got: {code}"
    );
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_create_with_description_and_delete() {
    let name = common::unique_name("ws_test");

    // Create workspace with description
    let assert = fabio()
        .args([
            "workspace",
            "create",
            "--name",
            &name,
            "--description",
            "Integration test workspace",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["displayName"], name);
    assert!(data.get("id").is_some());

    let ws_id = data["id"].as_str().unwrap().to_string();

    // Show workspace to verify description was set
    let assert = fabio()
        .args(["workspace", "show", "--id", &ws_id])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["displayName"], name);
    // Note: Fabric API may or may not return description in show, depending on version

    // Delete workspace
    let assert = fabio()
        .args(["workspace", "delete", "--id", &ws_id])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["status"], "deleted");
    assert_eq!(data["id"], ws_id);
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_create_without_description_and_delete() {
    let name = common::unique_name("ws_nodesc");

    // Create workspace without description
    let assert = fabio()
        .args(["workspace", "create", "--name", &name])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["displayName"], name);
    let ws_id = data["id"].as_str().unwrap().to_string();

    // Delete
    fabio()
        .args(["workspace", "delete", "--id", &ws_id])
        .assert()
        .success();
}

// `workspace create --capacity-id` (network-free): the request body must carry
// `capacityId` so the workspace is created directly on the capacity in one step
// (Fabric `POST /workspaces` accepts `capacityId`), instead of a two-step
// create + assign-capacity.
#[test]
fn workspace_create_capacity_id_dry_run_includes_capacity() {
    let assert = fabio()
        .args([
            "--dry-run",
            "workspace",
            "create",
            "--name",
            "fabio-capflag-dryrun",
            "--capacity-id",
            "11111111-2222-3333-4444-555555555555",
        ])
        .assert()
        .success();
    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert_eq!(
        data["details"]["capacityId"],
        "11111111-2222-3333-4444-555555555555"
    );
    assert_eq!(data["details"]["displayName"], "fabio-capflag-dryrun");
}

// `workspace create --capacity-id` (live): the created workspace is assigned to
// the capacity on creation (the response includes `capacityId`).
#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_create_with_capacity_and_delete() {
    let cfg = TestConfig::from_env();
    let name = common::unique_name("ws_capflag");

    let assert = fabio()
        .args([
            "workspace",
            "create",
            "--name",
            &name,
            "--capacity-id",
            &cfg.capacity_id,
        ])
        .assert()
        .success();
    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["displayName"], name);
    assert_eq!(data["capacityId"], cfg.capacity_id);
    let ws_id = data["id"].as_str().unwrap().to_string();

    fabio()
        .args(["workspace", "delete", "--id", &ws_id])
        .assert()
        .success();
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_assign_capacity() {
    let cfg = TestConfig::from_env();

    // Re-assign source workspace to its current capacity (idempotent)
    let assert = fabio()
        .args([
            "workspace",
            "assign-capacity",
            "--id",
            &cfg.source_workspace,
            "--capacity",
            &cfg.capacity_id,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["status"], "assigned");
    assert_eq!(data["workspaceId"], cfg.source_workspace);
    assert_eq!(data["capacityId"], cfg.capacity_id);
}

// ---------------------------------------------------------------------------
// workspace list --limit
// ---------------------------------------------------------------------------

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_list_with_limit() {
    let assert = fabio()
        .args(["workspace", "list", "--limit", "1"])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    let arr = data.as_array().expect("Expected array");
    assert_eq!(arr.len(), 1, "Expected exactly 1 workspace with --limit 1");
    // count should reflect total available, not limited
    let count = extract_count(&json);
    assert!(
        count >= 1,
        "Count should be >= 1 (total available, not limited)"
    );
}

// ---------------------------------------------------------------------------
// workspace show with --query extracts a field
// ---------------------------------------------------------------------------

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_show_with_query() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "workspace",
            "show",
            "--id",
            &cfg.source_workspace,
            "--query",
            "displayName",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    // --query displayName extracts the workspace name as a string
    assert!(data.is_string(), "Expected string from --query: {data}");
}

// ---------------------------------------------------------------------------
// workspace delete with non-existent ID returns error
// ---------------------------------------------------------------------------

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_delete_not_found() {
    let assert = fabio()
        .args([
            "workspace",
            "delete",
            "--id",
            "00000000-0000-0000-0000-000000000000",
        ])
        .assert()
        .failure();

    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);
    let err_json: serde_json::Value = serde_json::from_str(&stderr).unwrap();
    let code = err_json["error"]["code"].as_str().unwrap_or("");
    // Fabric may return API_ERROR or NOT_FOUND for invalid workspace IDs
    assert!(
        code == "NOT_FOUND" || code == "API_ERROR",
        "Expected NOT_FOUND or API_ERROR for invalid workspace, got: {code}"
    );
}

// ---------------------------------------------------------------------------
// workspace assign-capacity with invalid capacity fails with hint
// ---------------------------------------------------------------------------

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_assign_capacity_invalid() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "workspace",
            "assign-capacity",
            "--id",
            &cfg.source_workspace,
            "--capacity",
            "00000000-0000-0000-0000-000000000000",
        ])
        .assert()
        .failure();

    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);
    let err_json: serde_json::Value = serde_json::from_str(&stderr).unwrap();
    // Should be a client error (INVALID_INPUT or API_ERROR or NOT_FOUND)
    let code = err_json["error"]["code"].as_str().unwrap_or("");
    assert!(
        code == "NOT_FOUND" || code == "API_ERROR" || code == "INVALID_INPUT",
        "Expected error code for invalid capacity, got: {code}"
    );

    // Should have a hint about creating the capacity
    let hint = err_json["error"]["hint"].as_str().unwrap_or("");
    assert!(
        hint.contains("az fabric capacity"),
        "Expected hint with az CLI command, got: {hint}"
    );
}

// ===========================================================================
// workspace update
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_update_name_and_description() {
    let name = unique_name("ws_upd");

    // Create workspace
    let assert = fabio()
        .args(["workspace", "create", "--name", &name])
        .assert()
        .success();
    let json = parse_json(&assert);
    let ws_id = extract_data(&json)["id"].as_str().unwrap().to_string();

    // Update both name and description
    let new_name = format!("{name}_renamed");
    let assert = fabio()
        .args([
            "workspace",
            "update",
            "--id",
            &ws_id,
            "--name",
            &new_name,
            "--description",
            "Updated description",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["displayName"], new_name);
    assert_eq!(data["id"], ws_id);

    // Cleanup
    fabio()
        .args(["workspace", "delete", "--id", &ws_id])
        .assert()
        .success();
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_update_requires_at_least_one_field() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args(["workspace", "update", "--id", &cfg.source_workspace])
        .assert()
        .failure();

    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);
    let err_json: serde_json::Value = serde_json::from_str(&stderr).unwrap();
    let code = err_json["error"]["code"].as_str().unwrap_or("");
    assert_eq!(code, "INVALID_INPUT");
}

// ===========================================================================
// workspace unassign-capacity
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_unassign_capacity_on_nonexistent() {
    let assert = fabio()
        .args([
            "workspace",
            "unassign-capacity",
            "--id",
            "00000000-0000-0000-0000-000000000000",
        ])
        .assert()
        .failure();

    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);
    let err_json: serde_json::Value = serde_json::from_str(&stderr).unwrap();
    let code = err_json["error"]["code"].as_str().unwrap_or("");
    assert!(
        code == "NOT_FOUND" || code == "API_ERROR" || code == "FORBIDDEN",
        "Expected error for invalid workspace, got: {code}"
    );
}

// ===========================================================================
// workspace role-assignments
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_list_role_assignments() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "workspace",
            "list-role-assignments",
            "--id",
            &cfg.source_workspace,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    let count = extract_count(&json);

    assert!(
        count >= 1,
        "Expected at least one role assignment (the admin)"
    );
    let arr = data.as_array().unwrap();
    assert_ne!(arr.len(), 0);

    // Each assignment should have id and role
    let first = &arr[0];
    assert!(first.get("id").is_some());
    assert!(first.get("role").is_some());
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_add_role_assignment_invalid_role() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "workspace",
            "add-role-assignment",
            "--id",
            &cfg.source_workspace,
            "--principal-id",
            "00000000-0000-0000-0000-000000000000",
            "--principal-type",
            "User",
            "--role",
            "SuperAdmin",
        ])
        .assert()
        .failure();

    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);
    let err_json: serde_json::Value = serde_json::from_str(&stderr).unwrap();
    let code = err_json["error"]["code"].as_str().unwrap_or("");
    assert_eq!(code, "INVALID_INPUT");

    let hint = err_json["error"]["hint"].as_str().unwrap_or("");
    assert!(
        hint.contains("Admin") && hint.contains("Member"),
        "Expected hint with valid roles, got: {hint}"
    );
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_add_role_assignment_invalid_principal_type() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "workspace",
            "add-role-assignment",
            "--id",
            &cfg.source_workspace,
            "--principal-id",
            "00000000-0000-0000-0000-000000000000",
            "--principal-type",
            "Application",
            "--role",
            "Viewer",
        ])
        .assert()
        .failure();

    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);
    let err_json: serde_json::Value = serde_json::from_str(&stderr).unwrap();
    let code = err_json["error"]["code"].as_str().unwrap_or("");
    assert_eq!(code, "INVALID_INPUT");

    let hint = err_json["error"]["hint"].as_str().unwrap_or("");
    assert!(
        hint.contains("ServicePrincipal"),
        "Expected hint with valid principal types, got: {hint}"
    );
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_update_role_assignment_invalid_role() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "workspace",
            "update-role-assignment",
            "--id",
            &cfg.source_workspace,
            "--assignment-id",
            "00000000-0000-0000-0000-000000000000",
            "--role",
            "Owner",
        ])
        .assert()
        .failure();

    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);
    let err_json: serde_json::Value = serde_json::from_str(&stderr).unwrap();
    let code = err_json["error"]["code"].as_str().unwrap_or("");
    assert_eq!(code, "INVALID_INPUT");
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_delete_role_assignment_not_found() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "workspace",
            "delete-role-assignment",
            "--id",
            &cfg.source_workspace,
            "--assignment-id",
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
// workspace provision/deprovision identity
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_provision_identity_on_nonexistent() {
    let assert = fabio()
        .args([
            "workspace",
            "provision-identity",
            "--id",
            "00000000-0000-0000-0000-000000000000",
        ])
        .assert()
        .failure();

    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);
    let err_json: serde_json::Value = serde_json::from_str(&stderr).unwrap();
    let code = err_json["error"]["code"].as_str().unwrap_or("");
    assert!(
        code == "NOT_FOUND" || code == "API_ERROR" || code == "FORBIDDEN",
        "Expected error for invalid workspace, got: {code}"
    );
}

// ===========================================================================
// workspace update with --dry-run
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_update_dry_run() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "--dry-run",
            "workspace",
            "update",
            "--id",
            &cfg.source_workspace,
            "--name",
            "Should Not Change",
        ])
        .assert()
        .success();

    let stdout = String::from_utf8_lossy(&assert.get_output().stdout);
    assert!(
        stdout.contains("dry_run"),
        "Expected dry_run indicator in output"
    );

    // Verify workspace name did NOT change
    let assert = fabio()
        .args(["workspace", "show", "--id", &cfg.source_workspace])
        .assert()
        .success();
    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_ne!(
        data["displayName"].as_str().unwrap_or(""),
        "Should Not Change"
    );
}

// ===========================================================================
// workspace get-settings
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_get_settings() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "workspace",
            "get-settings",
            "--workspace",
            &cfg.source_workspace,
        ])
        .assert()
        .success();

    // Should return JSON (either a properties object or the full workspace)
    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert!(
        data.is_object(),
        "Expected settings to be a JSON object, got: {data}"
    );
}

// ===========================================================================
// workspace update-settings --dry-run
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_update_settings_dry_run() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "--dry-run",
            "workspace",
            "update-settings",
            "--workspace",
            &cfg.source_workspace,
            "--content",
            r#"{"automaticMetadataSync":"Enabled"}"#,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert_eq!(data["would_execute"], "workspace update-settings");
    assert_eq!(data["details"]["automaticMetadataSync"], "Enabled");
}

// ===========================================================================
// workspace update-settings requires --file or --content
// ===========================================================================

#[test]
fn workspace_update_settings_missing_input() {
    fabio()
        .args([
            "workspace",
            "update-settings",
            "--workspace",
            "00000000-0000-0000-0000-000000000000",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("--file or --content"));
}

// ===========================================================================
// workspace get-firewall-rules
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_get_firewall_rules() {
    let cfg = TestConfig::from_env();
    let assert = fabio()
        .args([
            "workspace",
            "get-firewall-rules",
            "--workspace",
            &cfg.source_workspace,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    // Should have a "rules" array
    assert!(data.get("rules").is_some(), "expected 'rules' field");
    assert!(data["rules"].is_array());
}

// ===========================================================================
// workspace set-firewall-rules roundtrip (add then clear)
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_set_firewall_rules_roundtrip() {
    let cfg = TestConfig::from_env();

    // Set a rule
    fabio()
        .args([
            "workspace",
            "set-firewall-rules",
            "--workspace",
            &cfg.source_workspace,
            "--content",
            r#"{"rules":[{"displayName":"E2ETest","value":"172.16.0.0/12"}]}"#,
        ])
        .assert()
        .success();

    // Verify it persisted
    let assert = fabio()
        .args([
            "workspace",
            "get-firewall-rules",
            "--workspace",
            &cfg.source_workspace,
        ])
        .assert()
        .success();
    let json = parse_json(&assert);
    let data = extract_data(&json);
    let rules = data["rules"].as_array().unwrap();
    assert!(
        rules.iter().any(|r| r["displayName"] == "E2ETest"),
        "expected E2ETest rule to be present"
    );

    // Clear rules
    fabio()
        .args([
            "workspace",
            "set-firewall-rules",
            "--workspace",
            &cfg.source_workspace,
            "--content",
            r#"{"rules":[]}"#,
        ])
        .assert()
        .success();
}

// ===========================================================================
// workspace set-firewall-rules dry-run
// ===========================================================================

#[test]
fn workspace_set_firewall_rules_dry_run() {
    let assert = fabio()
        .args([
            "--dry-run",
            "workspace",
            "set-firewall-rules",
            "--workspace",
            "00000000-0000-0000-0000-000000000000",
            "--content",
            r#"{"rules":[{"displayName":"Test","value":"1.2.3.4"}]}"#,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert_eq!(data["would_execute"], "workspace set-firewall-rules");
}

// ===========================================================================
// workspace get-git-outbound-policy
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_get_git_outbound_policy() {
    let cfg = TestConfig::from_env();
    let assert = fabio()
        .args([
            "workspace",
            "get-git-outbound-policy",
            "--workspace",
            &cfg.source_workspace,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    // Should have a "defaultAction" field
    assert!(
        data.get("defaultAction").is_some(),
        "expected 'defaultAction' field"
    );
}

// ===========================================================================
// workspace set-dataset-storage-format roundtrip
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_set_dataset_storage_format_roundtrip() {
    let cfg = TestConfig::from_env();

    // Set to Large
    let assert = fabio()
        .args([
            "workspace",
            "set-dataset-storage-format",
            "--workspace",
            &cfg.source_workspace,
            "--format",
            "Large",
        ])
        .assert()
        .success();
    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["defaultDatasetStorageFormat"], "Large");

    // Revert to Small
    let assert = fabio()
        .args([
            "workspace",
            "set-dataset-storage-format",
            "--workspace",
            &cfg.source_workspace,
            "--format",
            "Small",
        ])
        .assert()
        .success();
    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["defaultDatasetStorageFormat"], "Small");
}

// ===========================================================================
// workspace set-dataset-storage-format dry-run
// ===========================================================================

#[test]
fn workspace_set_dataset_storage_format_dry_run() {
    let assert = fabio()
        .args([
            "--dry-run",
            "workspace",
            "set-dataset-storage-format",
            "--workspace",
            "00000000-0000-0000-0000-000000000000",
            "--format",
            "Large",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert_eq!(
        data["would_execute"],
        "workspace set-dataset-storage-format"
    );
    assert_eq!(data["details"]["defaultDatasetStorageFormat"], "Large");
}

// ===========================================================================
// workspace set-firewall-rules missing input
// ===========================================================================

#[test]
fn workspace_set_firewall_rules_missing_input() {
    fabio()
        .args([
            "workspace",
            "set-firewall-rules",
            "--workspace",
            "00000000-0000-0000-0000-000000000000",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("--file or --content"));
}

#[test]
fn workspace_update_outbound_firewall_host_requires_type() {
    fabio()
        .args([
            "workspace",
            "update-outbound-ip-firewall-rule",
            "--workspace",
            "00000000-0000-0000-0000-000000000000",
            "--rule-id",
            "11111111-1111-1111-1111-111111111111",
            "--host",
            "db.example.com",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("--type <RULE_TYPE>"));
}

// ===========================================================================
// workspace get-dataset-storage-format
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_get_dataset_storage_format() {
    let cfg = TestConfig::from_env();
    let assert = fabio()
        .args([
            "workspace",
            "get-dataset-storage-format",
            "--workspace",
            &cfg.source_workspace,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert!(
        data.get("defaultDatasetStorageFormat").is_some(),
        "expected 'defaultDatasetStorageFormat' field"
    );
    let fmt = data["defaultDatasetStorageFormat"].as_str().unwrap();
    assert!(
        fmt == "Small" || fmt == "Large",
        "expected Small or Large, got {fmt}"
    );
}

// ===========================================================================
// workspace get-onelake-settings
// ===========================================================================

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn workspace_get_onelake_settings_preserves_boolean_access_time_tracking() {
    for enabled in [true, false] {
        let server = MockServer::start().await;
        let workspace = "aaaaaaaa-1111-2222-3333-444444444444";
        Mock::given(method("GET"))
            .and(path(format!("/workspaces/{workspace}/onelake/settings")))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "lifecycle": {
                    "defaultTier": "Cool",
                    "policy": "Active",
                    "accessTimeTracking": enabled
                }
            })))
            .expect(2)
            .mount(&server)
            .await;

        for projection in [false, true] {
            let mut command = common::mock_fabio(&server);
            command.args([
                "workspace",
                "get-onelake-settings",
                "--workspace",
                workspace,
            ]);
            if projection {
                command.args(["--query", "lifecycle.accessTimeTracking"]);
            }
            let output = command.assert().success();
            let json = parse_json(&output);
            let actual = if projection {
                &json["data"]
            } else {
                &json["data"]["lifecycle"]["accessTimeTracking"]
            };
            assert_eq!(actual, &serde_json::json!(enabled));
        }
        server.verify().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn workspace_modify_access_time_tracking_keeps_status_request_enum() {
    let server = MockServer::start().await;
    let workspace = "aaaaaaaa-1111-2222-3333-444444444444";
    for status in ["Enabled", "Disabled"] {
        Mock::given(method("POST"))
            .and(path(format!(
                "/workspaces/{workspace}/onelake/settings/modifyAccessTimeTracking"
            )))
            .and(body_json(serde_json::json!({"status": status})))
            .respond_with(ResponseTemplate::new(200))
            .expect(1)
            .mount(&server)
            .await;

        let output = common::mock_fabio(&server)
            .args([
                "workspace",
                "modify-access-time-tracking",
                "--workspace",
                workspace,
                "--status",
                status,
            ])
            .assert()
            .success();
        assert_eq!(parse_json(&output)["data"]["status"], "updated");
    }
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_get_onelake_settings() {
    let cfg = TestConfig::from_env();
    let assert = fabio()
        .args([
            "--wrap-untrusted",
            "--readonly",
            "workspace",
            "get-onelake-settings",
            "--workspace",
            &cfg.source_workspace,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert!(data.is_object(), "expected OneLake settings object");
    assert!(
        data.pointer("/lifecycle/accessTimeTracking")
            .is_some_and(serde_json::Value::is_boolean),
        "expected boolean OneLake lifecycle.accessTimeTracking"
    );
}

#[test]
fn workspace_modify_access_time_tracking_dry_run() {
    let assert = fabio()
        .args([
            "--dry-run",
            "workspace",
            "modify-access-time-tracking",
            "--workspace",
            "aaaaaaaa-1111-2222-3333-444444444444",
            "--status",
            "Enabled",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(
        data["would_execute"],
        "workspace modify-access-time-tracking"
    );
    assert_eq!(
        data["details"]["workspaceId"],
        "aaaaaaaa-1111-2222-3333-444444444444"
    );
    assert_eq!(data["details"]["status"], "Enabled");
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_modify_access_time_tracking_live_roundtrip() {
    struct AccessTimeTrackingRestore {
        workspace: String,
        status: String,
        attempted: bool,
    }

    impl AccessTimeTrackingRestore {
        fn command(&self) -> assert_cmd::Command {
            let mut command = fabio();
            command.args([
                "--wrap-untrusted",
                "workspace",
                "modify-access-time-tracking",
                "--workspace",
                &self.workspace,
                "--status",
                &self.status,
            ]);
            command
        }

        fn restore(mut self) {
            self.attempted = true;
            self.command().assert().success();
        }
    }

    impl Drop for AccessTimeTrackingRestore {
        fn drop(&mut self) {
            if !self.attempted
                && !self
                    .command()
                    .output()
                    .is_ok_and(|output| output.status.success())
            {
                eprintln!("Warning: failed to restore test workspace access-time tracking");
            }
        }
    }

    let cfg = TestConfig::from_env();
    let settings = fabio()
        .args([
            "--wrap-untrusted",
            "workspace",
            "get-onelake-settings",
            "--workspace",
            &cfg.source_workspace,
        ])
        .assert()
        .success();
    let json = parse_json(&settings);
    let current = extract_data(&json)
        .pointer("/lifecycle/accessTimeTracking")
        .and_then(serde_json::Value::as_bool)
        .expect("refusing to mutate access-time tracking without a known boolean initial state");
    let changed = if current { "Disabled" } else { "Enabled" };
    let restore = AccessTimeTrackingRestore {
        workspace: cfg.source_workspace.clone(),
        status: if current { "Enabled" } else { "Disabled" }.to_string(),
        attempted: false,
    };

    fabio()
        .args([
            "--wrap-untrusted",
            "workspace",
            "modify-access-time-tracking",
            "--workspace",
            &cfg.source_workspace,
            "--status",
            changed,
        ])
        .assert()
        .success();

    let updated = fabio()
        .args([
            "--wrap-untrusted",
            "workspace",
            "get-onelake-settings",
            "--workspace",
            &cfg.source_workspace,
        ])
        .assert()
        .success();
    let json = parse_json(&updated);
    assert_eq!(
        extract_data(&json)
            .pointer("/lifecycle/accessTimeTracking")
            .and_then(serde_json::Value::as_bool),
        Some(!current)
    );

    restore.restore();
    let restored = fabio()
        .args([
            "--wrap-untrusted",
            "--readonly",
            "workspace",
            "get-onelake-settings",
            "--workspace",
            &cfg.source_workspace,
        ])
        .assert()
        .success();
    assert_eq!(
        extract_data(&parse_json(&restored))
            .pointer("/lifecycle/accessTimeTracking")
            .and_then(serde_json::Value::as_bool),
        Some(current)
    );
}

// ===========================================================================
// workspace get-network-policy
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_get_network_policy() {
    let cfg = TestConfig::from_env();
    let assert = fabio()
        .args([
            "workspace",
            "get-network-policy",
            "--workspace",
            &cfg.source_workspace,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    // Network policy should be an object (may have inbound/outbound fields)
    assert!(data.is_object(), "expected network policy object");
}

// ===========================================================================
// workspace reset-shortcut-cache
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_reset_shortcut_cache() {
    let cfg = TestConfig::from_env();
    // reset-shortcut-cache is LRO; may return API_ERROR if no shortcuts exist
    let assert = fabio()
        .args([
            "workspace",
            "reset-shortcut-cache",
            "--workspace",
            &cfg.source_workspace,
        ])
        .assert();

    // Accept either success (workspace has shortcuts) or API_ERROR (no cache to reset)
    let output = assert.get_output();
    let code = output.status.code().unwrap_or(1);
    if code != 0 {
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("API_ERROR") || stderr.contains("ItemNotFound"),
            "unexpected error: {stderr}"
        );
    }
}

// ===========================================================================
// workspace show-role-assignment (via list first to get an ID)
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_show_role_assignment() {
    let cfg = TestConfig::from_env();

    // First list to get an assignment ID
    let assert = fabio()
        .args([
            "workspace",
            "list-role-assignments",
            "--id",
            &cfg.source_workspace,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    let arr = data.as_array().expect("expected array of role assignments");
    assert!(!arr.is_empty(), "expected at least one role assignment");

    let first_id = arr[0]["id"].as_str().expect("expected assignment id");

    // Now show that specific assignment
    let assert = fabio()
        .args([
            "workspace",
            "show-role-assignment",
            "--id",
            &cfg.source_workspace,
            "--assignment-id",
            first_id,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["id"].as_str().unwrap(), first_id);
    assert!(data.get("principal").is_some());
    assert!(data.get("role").is_some());
}

// ===========================================================================
// workspace folder lifecycle: create → list → show → update → move → delete
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_folder_lifecycle() {
    let cfg = TestConfig::from_env();
    let folder_name = unique_name("TestFolder");

    // Create folder
    let assert = fabio()
        .args([
            "workspace",
            "create-folder",
            "--workspace",
            &cfg.source_workspace,
            "--name",
            &folder_name,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    let folder_id = data["id"].as_str().expect("expected folder id").to_string();
    assert_eq!(data["displayName"].as_str().unwrap(), folder_name);

    // List folders — should contain our folder
    let assert = fabio()
        .args([
            "workspace",
            "list-folders",
            "--workspace",
            &cfg.source_workspace,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    let arr = data.as_array().expect("expected array of folders");
    assert!(
        arr.iter()
            .any(|f| f["id"].as_str() == Some(folder_id.as_str())),
        "created folder should appear in list"
    );

    // Show folder
    let assert = fabio()
        .args([
            "workspace",
            "show-folder",
            "--workspace",
            &cfg.source_workspace,
            "--folder-id",
            &folder_id,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["id"].as_str().unwrap(), folder_id);
    assert_eq!(data["displayName"].as_str().unwrap(), folder_name);

    // Update folder
    let updated_name = format!("{folder_name}Updated");
    let assert = fabio()
        .args([
            "workspace",
            "update-folder",
            "--workspace",
            &cfg.source_workspace,
            "--folder-id",
            &folder_id,
            "--name",
            &updated_name,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["displayName"].as_str().unwrap(), updated_name);

    // Create a second folder to test move
    let subfolder_name = unique_name("SubFolder");
    let assert = fabio()
        .args([
            "workspace",
            "create-folder",
            "--workspace",
            &cfg.source_workspace,
            "--name",
            &subfolder_name,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    let subfolder_id = data["id"].as_str().expect("subfolder id").to_string();

    // Move subfolder into the first folder
    fabio()
        .args([
            "workspace",
            "move-folder",
            "--workspace",
            &cfg.source_workspace,
            "--folder-id",
            &subfolder_id,
            "--target-folder-id",
            &folder_id,
        ])
        .assert()
        .success();

    // Delete subfolder first (child before parent)
    fabio()
        .args([
            "workspace",
            "delete-folder",
            "--workspace",
            &cfg.source_workspace,
            "--folder-id",
            &subfolder_id,
        ])
        .assert()
        .success();

    // Delete the main folder
    fabio()
        .args([
            "workspace",
            "delete-folder",
            "--workspace",
            &cfg.source_workspace,
            "--folder-id",
            &folder_id,
        ])
        .assert()
        .success();
}

// ===========================================================================
// workspace list with --roles filter
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_list_with_roles_filter() {
    let assert = fabio()
        .args(["workspace", "list", "--roles", "Admin"])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert!(data.is_array());
    // Should have at least our test workspace where we're Admin
    let count = extract_count(&json);
    assert!(count > 0, "expected at least one workspace with Admin role");
}

// ===========================================================================
// workspace export-lifecycle-policy (read-only)
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_export_lifecycle_policy() {
    let cfg = TestConfig::from_env();
    let output = fabio()
        .args([
            "workspace",
            "export-lifecycle-policy",
            "--workspace",
            &cfg.source_workspace,
        ])
        .output()
        .unwrap();

    // Accept success (policy exists) or API_ERROR (no policy configured)
    if output.status.success() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        let json: serde_json::Value = serde_json::from_str(&stdout).unwrap();
        assert!(
            json["data"].is_object(),
            "expected lifecycle policy object in data"
        );
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("API_ERROR")
                || stderr.contains("NOT_FOUND")
                || stderr.contains("ItemNotFound")
                || stderr.contains("FeatureNotAvailable"),
            "unexpected error: {stderr}"
        );
    }
}

// ===========================================================================
// workspace modify-default-tier roundtrip (Hot → Cool → Hot)
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_modify_default_tier_roundtrip() {
    let cfg = TestConfig::from_env();

    // Step 1: Get current tier from OneLake settings (nested at lifecycle.defaultTier)
    let assert = fabio()
        .args([
            "workspace",
            "get-onelake-settings",
            "--workspace",
            &cfg.source_workspace,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    let original_tier = data["lifecycle"]["defaultTier"]
        .as_str()
        .unwrap_or("Hot")
        .to_string();

    // Step 2: Change to a different tier
    let new_tier = if original_tier == "Hot" {
        "Cool"
    } else {
        "Hot"
    };
    let assert = fabio()
        .args([
            "workspace",
            "modify-default-tier",
            "--workspace",
            &cfg.source_workspace,
            "--tier",
            new_tier,
        ])
        .assert()
        .success();

    // The modify response returns {"data":{"defaultTier":"<new_tier>"}}
    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(
        data["defaultTier"].as_str().unwrap_or(""),
        new_tier,
        "modify response should confirm new tier"
    );

    // Step 3: Verify via get-onelake-settings
    let assert = fabio()
        .args([
            "workspace",
            "get-onelake-settings",
            "--workspace",
            &cfg.source_workspace,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    let current_tier = data["lifecycle"]["defaultTier"].as_str().unwrap_or("");
    assert_eq!(
        current_tier, new_tier,
        "tier should have changed to {new_tier}"
    );

    // Step 4: Restore original tier
    fabio()
        .args([
            "workspace",
            "modify-default-tier",
            "--workspace",
            &cfg.source_workspace,
            "--tier",
            &original_tier,
        ])
        .assert()
        .success();
}

// ===========================================================================
// workspace modify-default-tier --dry-run
// ===========================================================================

#[test]
fn workspace_modify_default_tier_dry_run() {
    let assert = fabio()
        .args([
            "--dry-run",
            "workspace",
            "modify-default-tier",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
            "--tier",
            "Cold",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert_eq!(data["would_execute"], "workspace modify-default-tier");
}

// ===========================================================================
// workspace apply-tags / unapply-tags lifecycle (creates tag via admin)
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant + admin access"]
#[serial]
fn workspace_tags_lifecycle() {
    let cfg = TestConfig::from_env();
    let tag_name = unique_name("fabio-ws-tag");

    // Step 1: Create a tag via admin API
    let create_body = serde_json::json!({
        "createTagsRequest": [{ "displayName": tag_name }]
    });
    let output = fabio()
        .args([
            "admin",
            "create-tags",
            "--content",
            &create_body.to_string(),
        ])
        .output()
        .unwrap();

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("FORBIDDEN") || stderr.contains("insufficient scopes") {
            eprintln!("SKIP: no admin access for workspace tags test");
            return;
        }
        panic!("admin create-tags failed: {stderr}");
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let create_json: serde_json::Value = serde_json::from_str(&stdout).unwrap();

    // Extract tag ID — response format: {"data":{"tags":[{"id":"...","displayName":"..."}]}}
    let tag_id = create_json["data"]["tags"]
        .as_array()
        .and_then(|arr| arr.first())
        .and_then(|t| t["id"].as_str())
        .unwrap_or_default()
        .to_string();

    if tag_id.is_empty() {
        // Try alternate response format
        let tag_id_alt = create_json["data"]
            .as_array()
            .and_then(|arr| arr.first())
            .and_then(|t| t["id"].as_str())
            .unwrap_or_default()
            .to_string();
        assert!(
            !tag_id_alt.is_empty(),
            "Failed to extract tag ID from response: {create_json}"
        );
        // Use alternate path
        workspace_tags_lifecycle_inner(&cfg, &tag_id_alt, &tag_name);
        return;
    }

    workspace_tags_lifecycle_inner(&cfg, &tag_id, &tag_name);
}

fn workspace_tags_lifecycle_inner(cfg: &TestConfig, tag_id: &str, _tag_name: &str) {
    // Step 2: Apply tag to workspace. The request body field is `tags` (an array
    // of tag ID UUIDs) — NOT `tagIds`, which the API rejects with InvalidInput.
    fabio()
        .args([
            "workspace",
            "apply-tags",
            "--workspace",
            &cfg.source_workspace,
            "--tag-ids",
            tag_id,
        ])
        .assert()
        .success();

    // Step 3: Unapply tag from workspace
    fabio()
        .args([
            "workspace",
            "unapply-tags",
            "--workspace",
            &cfg.source_workspace,
            "--tag-ids",
            tag_id,
        ])
        .assert()
        .success();

    // Step 4: Cleanup - delete the tag
    fabio()
        .args(["admin", "delete-tag", "--tag-id", tag_id])
        .assert()
        .success();
}

// ===========================================================================
// workspace apply-tags --dry-run
// ===========================================================================

#[test]
fn workspace_apply_tags_dry_run() {
    let assert = fabio()
        .args([
            "--dry-run",
            "workspace",
            "apply-tags",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
            "--tag-ids",
            "00000000-0000-0000-0000-000000000099",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert_eq!(data["would_execute"], "workspace apply-tags");
    // The request body field must be `tags` (not `tagIds`, which the API rejects).
    assert!(data["details"]["tags"].is_array());
    assert!(data["details"].get("tagIds").is_none());
}

// ===========================================================================
// workspace unapply-tags --dry-run
// ===========================================================================

#[test]
fn workspace_unapply_tags_dry_run() {
    let assert = fabio()
        .args([
            "--dry-run",
            "workspace",
            "unapply-tags",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
            "--tag-ids",
            "00000000-0000-0000-0000-000000000099",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert_eq!(data["would_execute"], "workspace unapply-tags");
}

// ===========================================================================
// workspace assign-to-domain / unassign-from-domain lifecycle
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant + admin access"]
#[serial]
fn workspace_domain_assignment_lifecycle() {
    let cfg = TestConfig::from_env();
    let domain_name = unique_name("fabio-ws-domain");

    // Step 1: Create a domain via admin API
    let output = fabio()
        .args([
            "admin",
            "create-domain",
            "--name",
            &domain_name,
            "--description",
            "E2E test domain for workspace assignment - safe to delete",
        ])
        .output()
        .unwrap();

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("FORBIDDEN") || stderr.contains("insufficient scopes") {
            eprintln!("SKIP: no admin access for workspace domain assignment test");
            return;
        }
        panic!("admin create-domain failed: {stderr}");
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let create_json: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    let domain_id = create_json["data"]["id"]
        .as_str()
        .expect("Created domain should have 'id'")
        .to_string();

    // Step 2: Assign workspace to domain
    fabio()
        .args([
            "workspace",
            "assign-to-domain",
            "--workspace",
            &cfg.source_workspace,
            "--domain-id",
            &domain_id,
        ])
        .assert()
        .success();

    // Step 3: Unassign workspace from domain
    fabio()
        .args([
            "workspace",
            "unassign-from-domain",
            "--workspace",
            &cfg.source_workspace,
        ])
        .assert()
        .success();

    // Step 4: Cleanup - delete the domain
    fabio()
        .args(["admin", "delete-domain", "--domain-id", &domain_id])
        .assert()
        .success();
}

// ===========================================================================
// workspace assign-to-domain --dry-run
// ===========================================================================

#[test]
fn workspace_assign_to_domain_dry_run() {
    let assert = fabio()
        .args([
            "--dry-run",
            "workspace",
            "assign-to-domain",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
            "--domain-id",
            "00000000-0000-0000-0000-000000000099",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert_eq!(data["would_execute"], "workspace assign-to-domain");
}

// ===========================================================================
// workspace unassign-from-domain --dry-run
// ===========================================================================

#[test]
fn workspace_unassign_from_domain_dry_run() {
    let assert = fabio()
        .args([
            "--dry-run",
            "workspace",
            "unassign-from-domain",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert_eq!(data["would_execute"], "workspace unassign-from-domain");
}

// ===========================================================================
// workspace modify-diagnostics --dry-run
// ===========================================================================

#[test]
fn workspace_modify_diagnostics_dry_run() {
    let assert = fabio()
        .args([
            "--dry-run",
            "workspace",
            "modify-diagnostics",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
            "--content",
            r#"{"enabled":true}"#,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert_eq!(data["would_execute"], "workspace modify-diagnostics");
}

// ===========================================================================
// workspace modify-diagnostics live
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_modify_diagnostics_live() {
    let cfg = TestConfig::from_env();
    let assert = fabio()
        .args([
            "workspace",
            "modify-diagnostics",
            "--workspace",
            &cfg.source_workspace,
            "--content",
            r#"{"diagnostics":{"enabled":false}}"#,
        ])
        .assert();

    // Accept success or API_ERROR (feature may not be enabled)
    let output = assert.get_output();
    let code = output.status.code().unwrap_or(1);
    if code != 0 {
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("API_ERROR")
                || stderr.contains("FeatureNotAvailable")
                || stderr.contains("InvalidInput")
                || stderr.contains("BadRequest"),
            "unexpected error: {stderr}"
        );
    }
}

// ===========================================================================
// workspace modify-immutability-policy --dry-run
// ===========================================================================

#[test]
fn workspace_modify_immutability_policy_dry_run() {
    let assert = fabio()
        .args([
            "--dry-run",
            "workspace",
            "modify-immutability-policy",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
            "--content",
            r#"{"immutabilityPolicy":{"enabled":false}}"#,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert_eq!(
        data["would_execute"],
        "workspace modify-immutability-policy"
    );
}

#[test]
fn test_modify_file_soft_delete_dry_run() {
    let output = fabio()
        .args([
            "--dry-run",
            "workspace",
            "modify-file-soft-delete",
            "--workspace",
            "00000000-0000-0000-0000-000000000000",
            "--status",
            "Enabled",
            "--retention-days",
            "14",
        ])
        .assert()
        .success();
    let json: serde_json::Value = serde_json::from_slice(&output.get_output().stdout).unwrap();
    assert_eq!(
        json["data"]["would_execute"],
        "workspace modify-file-soft-delete"
    );
    assert_eq!(json["data"]["details"]["retentionPeriodInDays"], 14);
}

// ===========================================================================
// workspace modify-immutability-policy live
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_modify_immutability_policy_live() {
    let cfg = TestConfig::from_env();
    let assert = fabio()
        .args([
            "workspace",
            "modify-immutability-policy",
            "--workspace",
            &cfg.source_workspace,
            "--content",
            r#"{"immutabilityPolicy":{"enabled":false}}"#,
        ])
        .assert();

    // Accept success or API_ERROR (feature may not be enabled or payload invalid)
    let output = assert.get_output();
    let code = output.status.code().unwrap_or(1);
    if code != 0 {
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("API_ERROR")
                || stderr.contains("FeatureNotAvailable")
                || stderr.contains("InvalidInput")
                || stderr.contains("BadRequest"),
            "unexpected error: {stderr}"
        );
    }
}

// ===========================================================================
// workspace import-lifecycle-policy --dry-run
// ===========================================================================

#[test]
fn workspace_import_lifecycle_policy_dry_run() {
    let assert = fabio()
        .args([
            "--dry-run",
            "workspace",
            "import-lifecycle-policy",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
            "--content",
            r#"{"rules":[]}"#,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert_eq!(data["would_execute"], "workspace import-lifecycle-policy");
}

// ===========================================================================
// workspace import-lifecycle-policy missing input
// ===========================================================================

#[test]
fn workspace_import_lifecycle_policy_missing_input() {
    fabio()
        .args([
            "workspace",
            "import-lifecycle-policy",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("INVALID_INPUT"));
}

// ===========================================================================
// workspace set-network-policy --dry-run
// ===========================================================================

#[test]
fn workspace_set_network_policy_dry_run() {
    let assert = fabio()
        .args([
            "--dry-run",
            "workspace",
            "set-network-policy",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
            "--content",
            r#"{"inbound":{},"outbound":{}}"#,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert_eq!(data["would_execute"], "workspace set-network-policy");
}

// ===========================================================================
// workspace set-network-policy missing input
// ===========================================================================

#[test]
fn workspace_set_network_policy_missing_input() {
    fabio()
        .args([
            "workspace",
            "set-network-policy",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("INVALID_INPUT"));
}

// ===========================================================================
// workspace deprovision-identity --dry-run
// ===========================================================================

#[test]
fn workspace_deprovision_identity_dry_run() {
    let assert = fabio()
        .args([
            "--dry-run",
            "workspace",
            "deprovision-identity",
            "--id",
            "00000000-0000-0000-0000-000000000001",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert_eq!(data["would_execute"], "workspace deprovision-identity");
}

// ===========================================================================
// workspace modify-diagnostics missing input
// ===========================================================================

#[test]
fn workspace_modify_diagnostics_missing_input() {
    fabio()
        .args([
            "workspace",
            "modify-diagnostics",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("INVALID_INPUT"));
}

// ===========================================================================
// workspace modify-immutability-policy missing input
// ===========================================================================

#[test]
fn workspace_modify_immutability_policy_missing_input() {
    fabio()
        .args([
            "workspace",
            "modify-immutability-policy",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("INVALID_INPUT"));
}

// ===========================================================================
// workspace set-network-policy roundtrip (read current → write back same)
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_set_network_policy_roundtrip() {
    let cfg = TestConfig::from_env();

    // Step 1: Get current network policy
    let assert = fabio()
        .args([
            "workspace",
            "get-network-policy",
            "--workspace",
            &cfg.source_workspace,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    let policy_str = serde_json::to_string(data).unwrap();

    // Step 2: Write back the same policy (idempotent roundtrip)
    let assert = fabio()
        .args([
            "workspace",
            "set-network-policy",
            "--workspace",
            &cfg.source_workspace,
            "--content",
            &policy_str,
        ])
        .assert();

    // Accept success or error (some tenants restrict PUT on network policy)
    let output = assert.get_output();
    let code = output.status.code().unwrap_or(1);
    if code != 0 {
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("API_ERROR")
                || stderr.contains("FORBIDDEN")
                || stderr.contains("FeatureNotAvailable")
                || stderr.contains("BadRequest"),
            "unexpected error: {stderr}"
        );
    }
}

// ===========================================================================
// workspace import-lifecycle-policy live (may fail if no policy exists)
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_import_lifecycle_policy_live() {
    let cfg = TestConfig::from_env();

    // Try to import a minimal lifecycle policy
    let policy = serde_json::json!({
        "rules": []
    });

    let assert = fabio()
        .args([
            "workspace",
            "import-lifecycle-policy",
            "--workspace",
            &cfg.source_workspace,
            "--content",
            &policy.to_string(),
        ])
        .assert();

    // Accept success or error (feature may not be enabled or payload format unknown)
    let output = assert.get_output();
    let code = output.status.code().unwrap_or(1);
    if code != 0 {
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("API_ERROR")
                || stderr.contains("NOT_FOUND")
                || stderr.contains("FeatureNotAvailable")
                || stderr.contains("BadRequest")
                || stderr.contains("InvalidInput"),
            "unexpected error: {stderr}"
        );
    }
}

// ─── OAP Networking Tests ────────────────────────────────────────────────────

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_set_git_outbound_policy_live() {
    let cfg = TestConfig::from_env();

    // Try to set the git outbound policy (requires workspace-level OAP / F64+ capacity)
    let policy = serde_json::json!({
        "defaultAction": "Deny",
        "rules": []
    });

    let assert = fabio()
        .args([
            "workspace",
            "set-git-outbound-policy",
            "--workspace",
            &cfg.source_workspace,
            "--content",
            &policy.to_string(),
        ])
        .assert();

    let output = assert.get_output();
    let code = output.status.code().unwrap_or(1);
    if code == 0 {
        // If it succeeded (F64+ with OAP enabled), verify we can read it back
        let verify = fabio()
            .args([
                "workspace",
                "get-git-outbound-policy",
                "--workspace",
                &cfg.source_workspace,
            ])
            .assert()
            .success();
        let json = parse_json(&verify);
        let data = extract_data(&json);
        assert_eq!(data["defaultAction"], "Deny");
    } else {
        // On Trial/F2 capacity: OAP not available — accept known error
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("FORBIDDEN")
                || stderr.contains("Outbound Access Protection")
                || stderr.contains("NOT_FOUND"),
            "unexpected error: {stderr}"
        );
    }
}

#[test]
fn workspace_set_git_outbound_policy_dry_run() {
    let assert = fabio()
        .args([
            "--dry-run",
            "workspace",
            "set-git-outbound-policy",
            "--workspace",
            "00000000-0000-0000-0000-000000000000",
            "--content",
            r#"{"defaultAction":"Allow","rules":[]}"#,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert!(
        data["would_execute"]
            .as_str()
            .unwrap()
            .contains("set-git-outbound-policy")
    );
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_get_inbound_azure_resource_rules_live() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "workspace",
            "get-inbound-azure-resource-rules",
            "--workspace",
            &cfg.source_workspace,
        ])
        .assert();

    let output = assert.get_output();
    let code = output.status.code().unwrap_or(1);
    if code == 0 {
        // Success: should have rules array
        let json = parse_json(&assert);
        let data = extract_data(&json);
        assert!(
            data.get("rules").is_some() || data.is_object(),
            "expected rules or object in response"
        );
    } else {
        // NOT_FOUND expected when no Private Endpoint infrastructure exists
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("NOT_FOUND") || stderr.contains("FORBIDDEN"),
            "unexpected error: {stderr}"
        );
    }
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_set_inbound_azure_resource_rules_live() {
    let cfg = TestConfig::from_env();

    let rules = serde_json::json!({"rules": []});

    let assert = fabio()
        .args([
            "workspace",
            "set-inbound-azure-resource-rules",
            "--workspace",
            &cfg.source_workspace,
            "--content",
            &rules.to_string(),
        ])
        .assert();

    let output = assert.get_output();
    let code = output.status.code().unwrap_or(1);
    if code != 0 {
        // NOT_FOUND expected without Private Endpoint infrastructure
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("NOT_FOUND") || stderr.contains("FORBIDDEN"),
            "unexpected error: {stderr}"
        );
    }
}

#[test]
fn workspace_set_inbound_azure_resource_rules_dry_run() {
    let assert = fabio()
        .args([
            "--dry-run",
            "workspace",
            "set-inbound-azure-resource-rules",
            "--workspace",
            "00000000-0000-0000-0000-000000000000",
            "--content",
            r#"{"rules":[]}"#,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert!(
        data["would_execute"]
            .as_str()
            .unwrap()
            .contains("set-inbound-azure-resource-rules")
    );
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_get_outbound_cloud_connection_rules_live() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "workspace",
            "get-outbound-cloud-connection-rules",
            "--workspace",
            &cfg.source_workspace,
        ])
        .assert();

    let output = assert.get_output();
    let code = output.status.code().unwrap_or(1);
    if code == 0 {
        let json = parse_json(&assert);
        let data = extract_data(&json);
        assert!(data.is_object(), "expected object in response");
    } else {
        // NOT_FOUND or FORBIDDEN expected without OAP enabled at workspace level
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("NOT_FOUND")
                || stderr.contains("FORBIDDEN")
                || stderr.contains("Outbound Access Protection"),
            "unexpected error: {stderr}"
        );
    }
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_set_outbound_cloud_connection_rules_live() {
    let cfg = TestConfig::from_env();

    let rules = serde_json::json!({"defaultAction": "Allow", "rules": []});

    let assert = fabio()
        .args([
            "workspace",
            "set-outbound-cloud-connection-rules",
            "--workspace",
            &cfg.source_workspace,
            "--content",
            &rules.to_string(),
        ])
        .assert();

    let output = assert.get_output();
    let code = output.status.code().unwrap_or(1);
    if code != 0 {
        // NOT_FOUND or FORBIDDEN expected without OAP (needs F64+ capacity)
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("NOT_FOUND")
                || stderr.contains("FORBIDDEN")
                || stderr.contains("Outbound Access Protection"),
            "unexpected error: {stderr}"
        );
    }
}

#[test]
fn workspace_set_outbound_cloud_connection_rules_dry_run() {
    let assert = fabio()
        .args([
            "--dry-run",
            "workspace",
            "set-outbound-cloud-connection-rules",
            "--workspace",
            "00000000-0000-0000-0000-000000000000",
            "--content",
            r#"{"defaultAction":"Allow","rules":[]}"#,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert!(
        data["would_execute"]
            .as_str()
            .unwrap()
            .contains("set-outbound-cloud-connection-rules")
    );
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_get_outbound_gateway_rules_live() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "workspace",
            "get-outbound-gateway-rules",
            "--workspace",
            &cfg.source_workspace,
        ])
        .assert();

    let output = assert.get_output();
    let code = output.status.code().unwrap_or(1);
    if code == 0 {
        let json = parse_json(&assert);
        let data = extract_data(&json);
        assert!(data.is_object(), "expected object in response");
    } else {
        // FORBIDDEN expected without OAP (needs F64+ capacity for outbound restriction)
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("FORBIDDEN")
                || stderr.contains("NOT_FOUND")
                || stderr.contains("Outbound Access Protection"),
            "unexpected error: {stderr}"
        );
    }
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_set_outbound_gateway_rules_live() {
    let cfg = TestConfig::from_env();

    let rules = serde_json::json!({"defaultAction": "Allow", "rules": []});

    let assert = fabio()
        .args([
            "workspace",
            "set-outbound-gateway-rules",
            "--workspace",
            &cfg.source_workspace,
            "--content",
            &rules.to_string(),
        ])
        .assert();

    let output = assert.get_output();
    let code = output.status.code().unwrap_or(1);
    if code != 0 {
        // FORBIDDEN expected without OAP (needs F64+ capacity)
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("FORBIDDEN")
                || stderr.contains("NOT_FOUND")
                || stderr.contains("Outbound Access Protection"),
            "unexpected error: {stderr}"
        );
    }
}

#[test]
fn workspace_set_outbound_gateway_rules_dry_run() {
    let assert = fabio()
        .args([
            "--dry-run",
            "workspace",
            "set-outbound-gateway-rules",
            "--workspace",
            "00000000-0000-0000-0000-000000000000",
            "--content",
            r#"{"defaultAction":"Allow","rules":[]}"#,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert!(
        data["would_execute"]
            .as_str()
            .unwrap()
            .contains("set-outbound-gateway-rules")
    );
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_get_inbound_external_data_shares_policy_live() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "workspace",
            "get-inbound-external-data-shares-policy",
            "--workspace",
            &cfg.source_workspace,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert!(
        data.get("defaultAction").is_some(),
        "expected 'defaultAction' field"
    );
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_set_inbound_external_data_shares_policy_live() {
    let cfg = TestConfig::from_env();
    let get_assert = fabio()
        .args([
            "workspace",
            "get-inbound-external-data-shares-policy",
            "--workspace",
            &cfg.source_workspace,
        ])
        .assert()
        .success();
    let get_json = parse_json(&get_assert);
    let get_data = extract_data(&get_json);
    let original_action = get_data["defaultAction"]
        .as_str()
        .expect("expected defaultAction in GET response");
    let original_etag = get_data["etag"]
        .as_str()
        .expect("expected etag in GET response")
        .to_string();
    let update_assert = fabio()
        .args([
            "workspace",
            "set-inbound-external-data-shares-policy",
            "--workspace",
            &cfg.source_workspace,
            "--default-action",
            original_action,
            "--if-match",
            &original_etag,
        ])
        .assert();

    let update_output = update_assert.get_output();
    let update_code = update_output.status.code().unwrap_or(1);
    if update_code != 0 {
        // FORBIDDEN expected without workspace admin role
        let stderr = String::from_utf8_lossy(&update_output.stderr);
        assert!(
            stderr.contains("FORBIDDEN") || stderr.contains("NOT_FOUND"),
            "unexpected error: {stderr}"
        );
        return;
    }

    // Verify the PUT response contains an etag field — proves the ETag header → JSON body
    // merge contract is working (server returns an empty body with an ETag response header;
    // merge_etag injects it as a field so the CLI output always contains the fresh token).
    let update_stdout = String::from_utf8_lossy(&update_output.stdout);
    let update_json: serde_json::Value =
        serde_json::from_str(&update_stdout).expect("expected valid JSON from set command");
    let update_returned_etag = update_json
        .get("data")
        .and_then(|d| d.get("etag"))
        .and_then(|v| v.as_str())
        .map(String::from);

    // GET immediately after the conditional PUT to verify the policy remains unchanged.
    let verify_assert = fabio()
        .args([
            "workspace",
            "get-inbound-external-data-shares-policy",
            "--workspace",
            &cfg.source_workspace,
        ])
        .assert()
        .success();
    let verify_stdout = String::from_utf8_lossy(&verify_assert.get_output().stdout);
    let verify_json: Option<serde_json::Value> = serde_json::from_str(&verify_stdout).ok();
    let verify_action = verify_json
        .as_ref()
        .and_then(|j| j.get("data"))
        .and_then(|d| d.get("defaultAction"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    // All assertions below — the conditional PUT is idempotent because it reuses the
    // original defaultAction and only exercises optimistic concurrency via --if-match.
    assert!(
        update_returned_etag.is_some(),
        "expected PUT response to contain 'etag' field (empty-body/header-merge contract)"
    );
    assert_eq!(
        verify_action, original_action,
        "GET after PUT should keep the original defaultAction"
    );
}

#[test]
fn workspace_set_inbound_external_data_shares_policy_dry_run() {
    let assert = fabio()
        .args([
            "--dry-run",
            "workspace",
            "set-inbound-external-data-shares-policy",
            "--workspace",
            "00000000-0000-0000-0000-000000000000",
            "--default-action",
            "Deny",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert!(
        data["would_execute"]
            .as_str()
            .unwrap()
            .contains("set-inbound-external-data-shares-policy")
    );
}

#[test]
fn workspace_set_inbound_external_data_shares_policy_dry_run_with_if_match() {
    // When --if-match is supplied, the dry-run preview must include the If-Match header so the
    // agent can see that this is a conditional (not unconditional) update.
    let assert = fabio()
        .args([
            "--dry-run",
            "workspace",
            "set-inbound-external-data-shares-policy",
            "--workspace",
            "00000000-0000-0000-0000-000000000000",
            "--default-action",
            "Deny",
            "--if-match",
            "\"abc123\"",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert!(
        data["would_execute"]
            .as_str()
            .unwrap()
            .contains("set-inbound-external-data-shares-policy")
    );
    // The details field must expose the If-Match header so agents know this is conditional.
    assert_eq!(
        data["details"]["If-Match"].as_str().unwrap_or(""),
        "\"abc123\""
    );
}

#[test]
fn workspace_set_inbound_external_data_shares_policy_invalid_value() {
    fabio()
        .args([
            "workspace",
            "set-inbound-external-data-shares-policy",
            "--workspace",
            "00000000-0000-0000-0000-000000000000",
            "--default-action",
            "Maybe",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("invalid value"))
        .stderr(predicate::str::contains("Maybe"))
        .stderr(predicate::str::contains("Allow"))
        .stderr(predicate::str::contains("Deny"));
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_inbound_restriction_roundtrip() {
    let cfg = TestConfig::from_env();

    // Read current state
    let before = fabio()
        .args([
            "workspace",
            "get-network-policy",
            "--workspace",
            &cfg.source_workspace,
        ])
        .assert()
        .success();
    let before_json = parse_json(&before);
    let before_data = extract_data(&before_json);

    // Enable inbound restriction (Deny)
    let deny_policy = serde_json::json!({
        "inbound": {"publicAccessRules": {"defaultAction": "Deny"}},
        "outbound": {"publicAccessRules": {"defaultAction": "Allow"}}
    });

    let set_result = fabio()
        .args([
            "workspace",
            "set-network-policy",
            "--workspace",
            &cfg.source_workspace,
            "--content",
            &deny_policy.to_string(),
        ])
        .assert();

    let set_output = set_result.get_output();
    if set_output.status.code().unwrap_or(1) != 0 {
        let stderr = String::from_utf8_lossy(&set_output.stderr);
        // If inbound restriction not supported, skip test
        assert!(
            stderr.contains("FORBIDDEN") || stderr.contains("not allowed"),
            "unexpected error: {stderr}"
        );
        return;
    }

    // Verify inbound is now Deny
    let verify = fabio()
        .args([
            "workspace",
            "get-network-policy",
            "--workspace",
            &cfg.source_workspace,
        ])
        .assert()
        .success();
    let verify_json = parse_json(&verify);
    let verify_data = extract_data(&verify_json);
    assert_eq!(
        verify_data["inbound"]["publicAccessRules"]["defaultAction"], "Deny",
        "expected inbound to be Deny after setting"
    );

    // Restore original state
    let restore_policy = serde_json::json!({
        "inbound": {"publicAccessRules": {"defaultAction": before_data["inbound"]["publicAccessRules"]["defaultAction"]}},
        "outbound": {"publicAccessRules": {"defaultAction": before_data["outbound"]["publicAccessRules"]["defaultAction"]}}
    });

    fabio()
        .args([
            "workspace",
            "set-network-policy",
            "--workspace",
            &cfg.source_workspace,
            "--content",
            &restore_policy.to_string(),
        ])
        .assert()
        .success();
}

// ===========================================================================
// workspace update-settings live roundtrip
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_update_settings_live() {
    let cfg = TestConfig::from_env();

    // Get current workspace description
    let show_assert = fabio()
        .args(["workspace", "show", "--id", &cfg.source_workspace])
        .assert()
        .success();
    let show_json = parse_json(&show_assert);
    let show_data = extract_data(&show_json);
    let original_desc = show_data["description"].as_str().unwrap_or("").to_string();

    // Update description via update-settings
    let new_desc = format!(
        "fabio-e2e-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis()
            % 100_000
    );
    let body = serde_json::json!({ "description": new_desc });

    let assert = fabio()
        .args([
            "workspace",
            "update-settings",
            "--workspace",
            &cfg.source_workspace,
            "--content",
            &body.to_string(),
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert!(data.is_object(), "expected JSON object response");

    // Verify the description changed
    let verify = fabio()
        .args(["workspace", "show", "--id", &cfg.source_workspace])
        .assert()
        .success();
    let verify_json = parse_json(&verify);
    let verify_data = extract_data(&verify_json);
    assert_eq!(
        verify_data["description"].as_str().unwrap_or(""),
        new_desc,
        "description should have been updated"
    );

    // Restore original description
    let restore_body = serde_json::json!({ "description": original_desc });
    fabio()
        .args([
            "workspace",
            "update-settings",
            "--workspace",
            &cfg.source_workspace,
            "--content",
            &restore_body.to_string(),
        ])
        .assert()
        .success();
}

// ===========================================================================
// workspace provision-identity / deprovision-identity live roundtrip
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_identity_roundtrip() {
    let cfg = TestConfig::from_env();

    // Step 1: Provision identity on the workspace
    let output = fabio()
        .args([
            "workspace",
            "provision-identity",
            "--id",
            &cfg.source_workspace,
        ])
        .output()
        .unwrap();

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        // Some tenants/capacities may not support workspace identity
        if stderr.contains("FORBIDDEN")
            || stderr.contains("not enabled")
            || stderr.contains("FeatureNotAvailable")
        {
            eprintln!("SKIP: workspace identity provisioning not available on this tenant");
            return;
        }
        panic!("provision-identity failed unexpectedly: {stderr}");
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let json: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    let data = extract_data(&json);
    // Should return servicePrincipalId or similar
    assert!(
        data.is_object(),
        "Expected JSON object from provision-identity, got: {data}"
    );

    // Step 2: Deprovision identity
    let depr_output = fabio()
        .args([
            "workspace",
            "deprovision-identity",
            "--id",
            &cfg.source_workspace,
        ])
        .output()
        .unwrap();

    if !depr_output.status.success() {
        let stderr = String::from_utf8_lossy(&depr_output.stderr);
        // If already deprovisioned or not supported, just skip
        if stderr.contains("NOT_FOUND") || stderr.contains("FORBIDDEN") {
            eprintln!("NOTE: deprovision returned error (may already be deprovisioned): {stderr}");
            return;
        }
        panic!("deprovision-identity failed unexpectedly: {stderr}");
    }

    let depr_stdout = String::from_utf8_lossy(&depr_output.stdout);
    let depr_json: serde_json::Value = serde_json::from_str(&depr_stdout).unwrap();
    let depr_data = extract_data(&depr_json);
    assert_eq!(depr_data["status"], "deprovisioned");
}

// ===========================================================================
// workspace url — returns Fabric portal URL
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_url_returns_portal_url() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args(["workspace", "url", "--id", &cfg.source_workspace])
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
        url.contains(&cfg.source_workspace),
        "URL should contain workspace ID: {url}"
    );
    assert_eq!(data["workspaceId"], cfg.source_workspace);
}

// ===========================================================================
// workspace list --capacity filter
// ===========================================================================

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_list_with_capacity_filter() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args(["workspace", "list", "--capacity", &cfg.capacity_id])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert!(data.is_array());
    let arr = data.as_array().unwrap();

    // Our source workspace is assigned to this capacity, so at least one match
    assert!(
        !arr.is_empty(),
        "expected at least one workspace on capacity"
    );

    // Verify all returned workspaces have the correct capacityId
    for ws in arr {
        let cap = ws.get("capacityId").and_then(|v| v.as_str()).unwrap_or("");
        assert_eq!(
            cap.to_lowercase(),
            cfg.capacity_id.to_lowercase(),
            "workspace {} has unexpected capacityId: {cap}",
            ws["displayName"]
        );
    }
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_list_with_capacity_filter_nonexistent() {
    // A capacity ID that doesn't exist should return zero results
    let assert = fabio()
        .args([
            "workspace",
            "list",
            "--capacity",
            "00000000-0000-0000-0000-000000000099",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    let arr = data.as_array().unwrap();
    assert!(arr.is_empty(), "expected no workspaces for fake capacity");
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_list_capacity_combined_with_roles() {
    let cfg = TestConfig::from_env();

    let assert = fabio()
        .args([
            "workspace",
            "list",
            "--roles",
            "Admin",
            "--capacity",
            &cfg.capacity_id,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert!(data.is_array());
    // Combined filter: Admin role AND on our capacity
    let arr = data.as_array().unwrap();
    assert!(
        !arr.is_empty(),
        "expected at least one Admin workspace on our capacity"
    );
}

// ─── CMK Encryption ──────────────────────────────────────────────────────────

#[test]
fn workspace_assign_encryption_dry_run() {
    fabio()
        .args([
            "workspace",
            "assign-encryption",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
            "--key-identifier",
            "https://myvault.vault.azure.net/keys/mykey",
            "--dry-run",
        ])
        .assert()
        .success();
}

#[test]
fn workspace_assign_encryption_missing_key_fails() {
    fabio()
        .args([
            "workspace",
            "assign-encryption",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
            // missing --key-identifier
        ])
        .assert()
        .failure();
}

#[test]
fn workspace_reset_encryption_dry_run() {
    fabio()
        .args([
            "workspace",
            "reset-encryption",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
            "--dry-run",
        ])
        .assert()
        .success();
}

#[test]
fn workspace_get_encryption_help() {
    fabio()
        .args(["workspace", "get-encryption", "--help"])
        .assert()
        .success();
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_get_encryption_live() {
    let cfg = TestConfig::from_env();
    // GET encryption settings — works even without CMK configured (returns Disabled status)
    let assert = fabio()
        .args([
            "workspace",
            "get-encryption",
            "--workspace",
            &cfg.source_workspace,
        ])
        .assert()
        .success();
    let json = parse_json(&assert);
    let data = extract_data(&json);
    // Should return encryption details (Disabled if no CMK configured)
    assert!(
        data.get("encryptionDetail").is_some()
            || data.get("encryptionStatus").is_some()
            || data.is_object(),
        "Expected encryption details in response"
    );
}

// --- workspace clone tests ---

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_clone_dry_run() {
    let cfg = TestConfig::from_env();
    let assert = fabio()
        .args([
            "workspace",
            "clone",
            "--source",
            &cfg.source_workspace,
            "--dest",
            &cfg.dest_workspace,
            "--allow-pairing-by-name",
            "--dry-run",
        ])
        .assert()
        .success();
    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["would_execute"], "workspace clone");
    assert_eq!(data["details"]["allow_pairing_by_name"], true);
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_clone_same_workspace_fails() {
    let cfg = TestConfig::from_env();
    fabio()
        .args([
            "workspace",
            "clone",
            "--source",
            &cfg.source_workspace,
            "--dest",
            &cfg.source_workspace,
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("cannot be the same"));
}

#[test]
fn workspace_clone_invalid_item_options_fails_before_network() {
    // Malformed --item-options must fail during LOCAL validation, before the two
    // resolve_workspace network lookups — deterministically and offline.
    fabio()
        .args([
            "workspace",
            "clone",
            "--source",
            "00000000-0000-0000-0000-000000000001",
            "--dest",
            "00000000-0000-0000-0000-000000000002",
            "--item-options",
            "not json",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("Invalid --item-options JSON"));
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_clone_with_item_types_dry_run() {
    let cfg = TestConfig::from_env();
    let assert = fabio()
        .args([
            "workspace",
            "clone",
            "--source",
            &cfg.source_workspace,
            "--dest",
            &cfg.dest_workspace,
            "--item-types",
            "Notebook,DataPipeline",
            "--dry-run",
        ])
        .assert()
        .success();
    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["would_execute"], "workspace clone");
}

#[test]
fn workspace_clone_with_item_options_dry_run() {
    // Hermetic: GUID --source/--dest resolve locally (resolve_workspace returns GUIDs
    // as-is) and the dry-run guard fires before any export/import request, so no live
    // tenant is needed to exercise the item-options preview.
    let logical_id = "88436e65-6ed1-8185-49ff-f61077fc73d4";
    let item_options =
        format!(r#"[{{"logicalId":"{logical_id}","options":{{"validateOnly":true}}}}]"#);
    let assert = fabio()
        .args([
            "workspace",
            "clone",
            "--source",
            "00000000-0000-0000-0000-000000000001",
            "--dest",
            "00000000-0000-0000-0000-000000000002",
            "--item-options",
            &item_options,
            "--dry-run",
        ])
        .assert()
        .success();
    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["details"]["item_options"][0]["logicalId"], logical_id);
}

#[test]
fn workspace_clone_item_options_purge_is_destructive() {
    // A per-item option forwarded to bulk import can nest allowPurgeData, making the
    // clone irreversible; the dry-run must carry the purge warning + destructive signal.
    let logical_id = "88436e65-6ed1-8185-49ff-f61077fc73d4";
    let item_options =
        format!(r#"[{{"logicalId":"{logical_id}","options":{{"allowPurgeData":true}}}}]"#);
    let assert = fabio()
        .args([
            "workspace",
            "clone",
            "--source",
            "00000000-0000-0000-0000-000000000001",
            "--dest",
            "00000000-0000-0000-0000-000000000002",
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
        "nested-purge clone preview must warn"
    );
}

// ─── Recoverable items ──────────────────────────────────────────────────────

#[test]
fn workspace_recover_item_dry_run() {
    let assert = fabio()
        .args([
            "workspace",
            "recover-item",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
            "--item-id",
            "00000000-0000-0000-0000-000000000002",
            "--dry-run",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert_eq!(data["would_execute"], "workspace recover-item");
    assert_eq!(
        data["details"]["workspaceId"],
        "00000000-0000-0000-0000-000000000001"
    );
    assert_eq!(
        data["details"]["itemId"],
        "00000000-0000-0000-0000-000000000002"
    );
    assert_eq!(data["details"]["recoversDescendants"], true);
}

#[test]
fn workspace_recover_item_mocked_synchronous_list_response() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let workspace = "00000000-0000-0000-0000-000000000001";
    let item_id = "00000000-0000-0000-0000-000000000002";
    let route = format!("/workspaces/{workspace}/recoverableItems/{item_id}/recover");

    let (server_uri, _server) = rt.block_on(async {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path(route))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "value": [
                    {
                        "displayName": "Recovered Lakehouse",
                        "id": item_id,
                        "type": "Lakehouse",
                        "workspaceId": workspace
                    }
                ]
            })))
            .expect(1)
            .mount(&server)
            .await;
        (server.uri(), server)
    });

    let assert = fabio()
        .env("FABIO_ACCESS_TOKEN", "fake-test-token")
        .env("FABIO_FABRIC_API_ENDPOINT", &server_uri)
        .args([
            "workspace",
            "recover-item",
            "--workspace",
            workspace,
            "--item-id",
            item_id,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(json["count"], 1);
    assert_eq!(data[0]["id"], item_id);
    assert_eq!(data[0]["workspaceId"], workspace);
}

#[test]
fn workspace_recover_item_mocked_accepted_without_lro_headers_renders_body() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let workspace = "00000000-0000-0000-0000-000000000001";
    let item_id = "00000000-0000-0000-0000-000000000002";
    let route = format!("/workspaces/{workspace}/recoverableItems/{item_id}/recover");

    let (server_uri, _server) = rt.block_on(async {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path(route))
            .respond_with(ResponseTemplate::new(202).set_body_json(serde_json::json!({
                "value": [
                    {
                        "displayName": "Recovered Lakehouse",
                        "id": item_id,
                        "type": "Lakehouse",
                        "workspaceId": workspace
                    }
                ]
            })))
            .expect(1)
            .mount(&server)
            .await;
        (server.uri(), server)
    });

    let assert = fabio()
        .env("FABIO_ACCESS_TOKEN", "fake-test-token")
        .env("FABIO_FABRIC_API_ENDPOINT", &server_uri)
        .args([
            "workspace",
            "recover-item",
            "--workspace",
            workspace,
            "--item-id",
            item_id,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(json["count"], 1);
    assert_eq!(data[0]["id"], item_id);
}

#[test]
fn workspace_delete_recoverable_item_dry_run_is_destructive() {
    let assert = fabio()
        // A recognized agent env var (see AGENT_ENV_VARS in src/agent.rs) so the
        // destructive dry-run emits the agentNotice. `GITHUB_COPILOT_AGENT` is NOT
        // recognized — using it made this pass only in agent shells (e.g. OpenCode)
        // that already set an agent var, and fail in clean CI.
        .env("CLAUDE_CODE", "1")
        .args([
            "workspace",
            "delete-recoverable-item",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
            "--item-id",
            "00000000-0000-0000-0000-000000000002",
            "--dry-run",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["dry_run"], true);
    assert_eq!(data["would_execute"], "workspace delete-recoverable-item");
    assert_eq!(data["details"]["permanent"], true);
    assert_eq!(data["destructive"], true);
    assert!(data["agentNotice"].is_string());
}

#[test]
fn workspace_delete_recoverable_item_mocked_delete_request() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let workspace = "00000000-0000-0000-0000-000000000001";
    let item_id = "00000000-0000-0000-0000-000000000002";
    let route = format!("/workspaces/{workspace}/recoverableItems/{item_id}");

    let (server_uri, _server) = rt.block_on(async {
        let server = MockServer::start().await;
        Mock::given(method("DELETE"))
            .and(path(route))
            .respond_with(ResponseTemplate::new(204))
            .expect(1)
            .mount(&server)
            .await;
        (server.uri(), server)
    });

    let assert = fabio()
        .env("FABIO_ACCESS_TOKEN", "fake-test-token")
        .env("FABIO_FABRIC_API_ENDPOINT", &server_uri)
        .args([
            "workspace",
            "delete-recoverable-item",
            "--workspace",
            workspace,
            "--item-id",
            item_id,
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["workspaceId"], workspace);
    assert_eq!(data["id"], item_id);
    assert_eq!(data["status"], "deleted");
    assert_eq!(data["permanent"], true);
}

#[test]
fn workspace_delete_recoverable_item_rejects_invalid_item_id() {
    fabio()
        .args([
            "workspace",
            "delete-recoverable-item",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
            "--item-id",
            "",
            "--dry-run",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("--item-id must be a valid UUID"));
}

#[test]
fn workspace_list_recoverable_items_requires_workspace() {
    fabio()
        .args(["workspace", "list-recoverable-items"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("--workspace"));
}

#[test]
fn workspace_list_recoverable_items_mocked_applies_filters_and_renders() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let workspace = "00000000-0000-0000-0000-000000000001";
    let route = format!("/workspaces/{workspace}/recoverableItems");

    let (server_uri, _server) = rt.block_on(async {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(route))
            // The command must forward both filters as query parameters.
            .and(query_param("type", "Lakehouse"))
            .and(query_param("recoverableByMe", "true"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "value": [
                    {
                        "id": "00000000-0000-0000-0000-000000000002",
                        "displayName": "Deleted Lakehouse",
                        "type": "Lakehouse",
                        "workspaceId": workspace,
                        "retentionExpirationDateTime": "2026-08-19T07:04:29.6759885"
                    }
                ]
            })))
            .expect(1)
            .mount(&server)
            .await;
        (server.uri(), server)
    });

    let assert = fabio()
        .env("FABIO_ACCESS_TOKEN", "fake-test-token")
        .env("FABIO_FABRIC_API_ENDPOINT", &server_uri)
        .args([
            "workspace",
            "list-recoverable-items",
            "--workspace",
            workspace,
            "--type",
            "Lakehouse",
            "--recoverable-by-me",
            "true",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(json["count"], 1);
    assert_eq!(data[0]["id"], "00000000-0000-0000-0000-000000000002");
    assert_eq!(data[0]["type"], "Lakehouse");
    assert_eq!(
        data[0]["retentionExpirationDateTime"],
        "2026-08-19T07:04:29.6759885"
    );
}

#[test]
fn workspace_recover_item_rejects_invalid_workspace() {
    fabio()
        .args([
            "workspace",
            "recover-item",
            "--workspace",
            "not-a-uuid",
            "--item-id",
            "00000000-0000-0000-0000-000000000002",
            "--dry-run",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("--workspace must be a valid UUID"));
}

#[test]
fn workspace_recover_item_rejects_invalid_item_id() {
    fabio()
        .args([
            "workspace",
            "recover-item",
            "--workspace",
            "00000000-0000-0000-0000-000000000001",
            "--item-id",
            "not-a-uuid",
            "--dry-run",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("--item-id must be a valid UUID"));
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_list_recoverable_items_live() {
    let cfg = TestConfig::from_env();
    let assert = fabio()
        .args([
            "workspace",
            "list-recoverable-items",
            "--workspace",
            &cfg.source_workspace,
            "--recoverable-by-me",
            "true",
        ])
        .assert()
        .success();

    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert!(data.is_array());
    assert!(json["count"].is_number());
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_recover_item_live_lifecycle() {
    let cfg = TestConfig::from_env();
    let item_id = create_soft_deleted_lakehouse(&cfg, "recover_lifecycle");

    let Some(list_json) = wait_for_recoverable_item(&cfg.dest_workspace, &item_id) else {
        // Recycle bin is disabled on this tenant (the `ConfigureArtifactRetentionPeriod`
        // tenant setting is off), so the soft-deleted item was permanently removed and
        // never entered the recoverable list. Nothing to recover — skip gracefully.
        eprintln!(
            "SKIP: 'Fabric item recovery' (ConfigureArtifactRetentionPeriod) appears disabled \
             on this tenant — item {item_id} did not enter the recycle bin; skipping recover test"
        );
        return;
    };
    assert!(extract_data(&list_json).is_array());
    assert!(list_json["count"].is_number());

    let assert = fabio()
        .args([
            "workspace",
            "recover-item",
            "--workspace",
            &cfg.dest_workspace,
            "--item-id",
            &item_id,
        ])
        .timeout(std::time::Duration::from_mins(2))
        .assert()
        .success();
    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert!(data.is_array());

    soft_delete_item(&cfg.dest_workspace, &item_id);
    purge_recoverable_item(&cfg.dest_workspace, &item_id);
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn workspace_delete_recoverable_item_live_lifecycle() {
    let cfg = TestConfig::from_env();
    let item_id = create_soft_deleted_lakehouse(&cfg, "purge_lifecycle");
    let Some(list_json) = wait_for_recoverable_item(&cfg.dest_workspace, &item_id) else {
        eprintln!(
            "SKIP: 'Fabric item recovery' (ConfigureArtifactRetentionPeriod) appears disabled \
             on this tenant — item {item_id} did not enter the recycle bin; skipping purge test"
        );
        return;
    };
    assert!(extract_data(&list_json).is_array());

    let assert = purge_recoverable_item(&cfg.dest_workspace, &item_id);
    let json = parse_json(&assert);
    let data = extract_data(&json);
    assert_eq!(data["id"], item_id);
    assert_eq!(data["status"], "deleted");
    assert_eq!(data["permanent"], true);
}

fn create_soft_deleted_lakehouse(cfg: &TestConfig, prefix: &str) -> String {
    let name = unique_name(prefix);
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
    let item_id = extract_data(&json)["id"].as_str().unwrap().to_string();
    soft_delete_item(&cfg.dest_workspace, &item_id);
    item_id
}

fn soft_delete_item(workspace: &str, item_id: &str) {
    // `item delete` without `--hard-delete` is the API's soft-delete path; these
    // lifecycle tests then exercise recovery/permanent deletion from the recycle bin.
    fabio()
        .args(["item", "delete", "--workspace", workspace, "--id", item_id])
        .assert()
        .success();
}

fn purge_recoverable_item(workspace: &str, item_id: &str) -> assert_cmd::assert::Assert {
    fabio()
        .args([
            "workspace",
            "delete-recoverable-item",
            "--workspace",
            workspace,
            "--item-id",
            item_id,
        ])
        .assert()
        .success()
}

/// Poll the recycle bin for a soft-deleted item. Returns `Some(list envelope)` once
/// the item appears, or `None` if it never shows up within the window — which on a live
/// tenant means the recycle bin is disabled (`ConfigureArtifactRetentionPeriod` off) and
/// the soft delete was permanent. Callers skip gracefully on `None`.
fn wait_for_recoverable_item(workspace: &str, item_id: &str) -> Option<serde_json::Value> {
    for _ in 0..10 {
        let assert = fabio()
            .args([
                "workspace",
                "list-recoverable-items",
                "--workspace",
                workspace,
                "--type",
                "Lakehouse",
            ])
            .assert()
            .success();
        let json = parse_json(&assert);
        let found = extract_data(&json)
            .as_array()
            .is_some_and(|items| items.iter().any(|item| item["id"] == item_id));
        if found {
            return Some(json);
        }
        std::thread::sleep(std::time::Duration::from_secs(3));
    }
    None
}
