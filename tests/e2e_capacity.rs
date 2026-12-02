//! E2E integration tests for the `fabio capacity` command group.

mod common;

use common::{extract_count, fabio, mock_fabio, parse_json};
use serial_test::serial;
use wiremock::matchers::{body_json, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn capacity_list_preserves_azure_resource_id() {
    let server = MockServer::start().await;
    let capacity_id = "96f3f0ff-4fe2-4712-b61b-05a456ba9357";
    let azure_resource_id = "/subscriptions/00000000-0000-0000-0000-000000000001/resourceGroups/example-rg/providers/Microsoft.Fabric/capacities/example-capacity";
    Mock::given(method("GET"))
        .and(path("/capacities"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "value": [{
                "id": capacity_id,
                "displayName": "Example capacity",
                "sku": "F4",
                "region": "West Central US",
                "state": "Active",
                "azureResourceId": azure_resource_id
            }]
        })))
        .expect(1)
        .mount(&server)
        .await;

    let output = mock_fabio(&server)
        .args(["capacity", "list"])
        .assert()
        .success();
    assert_eq!(
        parse_json(&output)["data"][0]["azureResourceId"],
        azure_resource_id
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn capacity_list_table_handles_present_and_missing_azure_resource_ids() {
    let server = MockServer::start().await;
    let azure_resource_id = "/subscriptions/00000000-0000-0000-0000-000000000001/resourceGroups/example-rg/providers/Microsoft.Fabric/capacities/example-capacity";
    Mock::given(method("GET"))
        .and(path("/capacities"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "value": [
                {
                    "id": "aaaaaaaa-1111-2222-3333-444444444444",
                    "displayName": "Azure capacity",
                    "sku": "F4",
                    "azureResourceId": azure_resource_id
                },
                {
                    "id": "bbbbbbbb-1111-2222-3333-444444444444",
                    "displayName": "Trial capacity",
                    "sku": "FTL64"
                }
            ]
        })))
        .expect(1)
        .mount(&server)
        .await;

    let output = mock_fabio(&server)
        .args(["capacity", "list", "--output", "table"])
        .assert()
        .success();
    let table = String::from_utf8_lossy(&output.get_output().stdout);
    assert!(table.contains("AZURE RESOURCE ID"));
    assert!(table.contains(azure_resource_id));
    assert!(table.contains("Trial capacity"));
}

#[test]
#[ignore = "requires live Fabric tenant with an Azure-backed capacity"]
fn capacity_azure_resource_id_live_list_show_and_table() {
    let listed = fabio()
        .args([
            "--wrap-untrusted",
            "--readonly",
            "capacity",
            "list",
            "--limit",
            "50",
        ])
        .assert()
        .success();
    let list_json = parse_json(&listed);
    let capacities = list_json["data"].as_array().expect("capacity array");
    let capacity = capacities
        .iter()
        .find(|capacity| capacity["azureResourceId"].is_string())
        .expect("an accessible Azure-backed capacity must expose azureResourceId");
    let resource_id = capacity["azureResourceId"].as_str().unwrap();
    assert!(resource_id.starts_with("/subscriptions/"));
    assert!(resource_id.contains("/providers/Microsoft.Fabric/capacities/"));

    let shown = fabio()
        .args([
            "--wrap-untrusted",
            "--readonly",
            "capacity",
            "show",
            "--id",
            capacity["id"].as_str().unwrap(),
        ])
        .assert()
        .success();
    // Keep live ARM identifiers out of assertion failure messages.
    let consistent_resource_id =
        parse_json(&shown)["data"]["azureResourceId"] == capacity["azureResourceId"];
    assert!(consistent_resource_id, "list/show resource IDs must agree");

    let rendered = fabio()
        .args([
            "--wrap-untrusted",
            "--readonly",
            "capacity",
            "list",
            "--limit",
            "50",
            "--output",
            "table",
        ])
        .assert()
        .success();
    let table = String::from_utf8_lossy(&rendered.get_output().stdout);
    assert!(table.contains("AZURE RESOURCE ID"));
    assert!(table.contains(resource_id));
}

#[test]
fn capacity_name_check_is_readonly_despite_using_post() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let server=runtime.block_on(async {
        let server=MockServer::start().await;
        Mock::given(method("POST")).and(path("/subscriptions/00000000-0000-0000-0000-000000000001/providers/Microsoft.Fabric/locations/westeurope/checkNameAvailability"))
            .and(body_json(serde_json::json!({"name":"syntheticcapacity","type":"Microsoft.Fabric/capacities"})))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"nameAvailable":true}))).expect(1).mount(&server).await;
        server
    });
    let result = mock_fabio(&server)
        .env("FABIO_ARM_ENDPOINT", server.uri())
        .args([
            "--readonly",
            "capacity",
            "check-name",
            "--subscription",
            "00000000-0000-0000-0000-000000000001",
            "--name",
            "syntheticcapacity",
            "--location",
            "westeurope",
        ])
        .assert()
        .success();
    assert_eq!(parse_json(&result)["data"]["nameAvailable"], true);
}

#[test]
#[ignore = "requires live Fabric tenant"]
fn capacity_list() {
    let output = fabio().args(["capacity", "list"]).assert().success();

    let json = parse_json(&output);
    let data = json
        .get("data")
        .and_then(|d| d.as_array())
        .expect("data should be array");
    assert!(!data.is_empty(), "expected at least one capacity");

    let first = &data[0];
    assert!(first.get("id").is_some());
    assert!(first.get("displayName").is_some());
}

#[test]
#[ignore = "requires live Fabric tenant"]
fn capacity_list_with_limit() {
    let output = fabio()
        .args(["capacity", "list", "--limit", "1"])
        .assert()
        .success();

    let json = parse_json(&output);
    let count = extract_count(&json);
    assert!(count <= 1);
}

#[test]
#[ignore = "requires live Fabric tenant"]
fn capacity_show() {
    // First list to get a capacity ID
    let list_output = fabio().args(["capacity", "list"]).assert().success();
    let list_json = parse_json(&list_output);
    let capacities = list_json["data"].as_array().expect("data should be array");
    let first_id = capacities[0]["id"].as_str().expect("id should be string");

    let output = fabio()
        .args(["capacity", "show", "--id", first_id])
        .assert()
        .success();

    let json = parse_json(&output);
    let data = json.get("data").expect("should have data");
    assert_eq!(data["id"].as_str().unwrap(), first_id);
}

#[test]
fn capacity_update_surge_protection_dry_run() {
    let output = fabio()
        .args([
            "--dry-run",
            "capacity",
            "update-surge-protection",
            "--id",
            "96f3f0ff-4fe2-4712-b61b-05a456ba9357",
            "--state",
            "Enabled",
            "--rejection-threshold",
            "70",
            "--recovery-threshold",
            "50",
        ])
        .assert()
        .success();
    let json = parse_json(&output);
    assert_eq!(
        json["data"]["would_execute"],
        "capacity update-surge-protection"
    );
    assert_eq!(json["data"]["destructive"], true);
    assert_eq!(json["data"]["details"]["request"]["state"], "Enabled");
    assert_eq!(json["data"]["details"]["request"]["rejectionThreshold"], 70);
    assert_eq!(json["data"]["details"]["request"]["recoveryThreshold"], 50);
}

#[test]
fn capacity_actor_auto_detection_rules_dry_runs() {
    let capacity = "96f3f0ff-4fe2-4712-b61b-05a456ba9357";
    let rule = "a1f0c3e4-5b6d-4890-abcd-ef1234567890";
    let created = fabio()
        .args([
            "--dry-run",
            "capacity",
            "create-actor-auto-detection-rule",
            "--id",
            capacity,
            "--threshold",
            "25",
            "--block-duration",
            "Hours",
            "--hours",
            "24",
        ])
        .assert()
        .success();
    let created = parse_json(&created);
    assert_eq!(
        created["data"]["details"]["blockDuration"],
        serde_json::json!({"type": "Hours", "hours": 24})
    );

    let updated = fabio()
        .args([
            "--dry-run",
            "capacity",
            "update-actor-auto-detection-rule",
            "--id",
            capacity,
            "--rule-id",
            rule,
            "--block-duration",
            "Indefinite",
        ])
        .assert()
        .success();
    assert_eq!(
        parse_json(&updated)["data"]["details"]["blockDuration"]["type"],
        "Indefinite"
    );

    let deleted = fabio()
        .args([
            "--dry-run",
            "capacity",
            "delete-actor-auto-detection-rule",
            "--id",
            capacity,
            "--rule-id",
            rule,
        ])
        .assert()
        .success();
    assert_eq!(
        parse_json(&deleted)["data"]["details"]["existingBlocksRemain"],
        true
    );
}

#[test]
#[serial]
fn capacity_update_surge_protection_sends_patch() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let (server_uri, _server) = rt.block_on(async {
        let server = MockServer::start().await;
        Mock::given(method("PATCH"))
            .and(path(
                "/capacities/96f3f0ff-4fe2-4712-b61b-05a456ba9357/surgeProtection",
            ))
            .and(body_json(serde_json::json!({
                "state": "Enabled",
                "rejectionThreshold": 70,
                "recoveryThreshold": 50
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "state": "Enabled",
                "rejectionThreshold": 70,
                "recoveryThreshold": 50
            })))
            .mount(&server)
            .await;
        (server.uri(), server)
    });

    let output = fabio()
        .env("FABIO_ACCESS_TOKEN", "fake-test-token")
        .env("FABIO_FABRIC_API_ENDPOINT", &server_uri)
        .args([
            "capacity",
            "update-surge-protection",
            "--id",
            "96f3f0ff-4fe2-4712-b61b-05a456ba9357",
            "--state",
            "Enabled",
            "--rejection-threshold",
            "70",
            "--recovery-threshold",
            "50",
        ])
        .assert()
        .success();
    let json = parse_json(&output);
    assert_eq!(json["data"]["state"], "Enabled");
    assert_eq!(json["data"]["rejectionThreshold"], 70);
}

#[test]
fn capacity_update_surge_protection_rejects_threshold_order() {
    fabio()
        .args([
            "--dry-run",
            "capacity",
            "update-surge-protection",
            "--id",
            "96f3f0ff-4fe2-4712-b61b-05a456ba9357",
            "--rejection-threshold",
            "50",
            "--recovery-threshold",
            "60",
        ])
        .assert()
        .failure();
}

#[test]
fn capacity_update_overage_configuration_dry_run() {
    let output = fabio()
        .args([
            "--dry-run",
            "capacity",
            "update-overage-configuration",
            "--id",
            "96f3f0ff-4fe2-4712-b61b-05a456ba9357",
            "--state",
            "Enabled",
            "--threshold-capacity-unit-hours",
            "1000",
        ])
        .assert()
        .success();
    let json = parse_json(&output);
    assert_eq!(
        json["data"]["would_execute"],
        "capacity update-overage-configuration"
    );
    assert_eq!(json["data"]["details"]["request"]["state"], "Enabled");
    assert_eq!(
        json["data"]["details"]["request"]["thresholdCapacityUnitHours"],
        1000
    );
}

#[test]
#[serial]
fn capacity_get_overage_configuration_sends_get() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let (server_uri, _server) = rt.block_on(async {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(
                "/capacities/96f3f0ff-4fe2-4712-b61b-05a456ba9357/overageConfiguration",
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "state": "Enabled",
                "thresholdCapacityUnitHours": 1000
            })))
            .mount(&server)
            .await;
        (server.uri(), server)
    });

    let output = fabio()
        .env("FABIO_ACCESS_TOKEN", "fake-test-token")
        .env("FABIO_FABRIC_API_ENDPOINT", &server_uri)
        .args([
            "capacity",
            "get-overage-configuration",
            "--id",
            "96f3f0ff-4fe2-4712-b61b-05a456ba9357",
        ])
        .assert()
        .success();
    let json = parse_json(&output);
    assert_eq!(json["data"]["state"], "Enabled");
    assert_eq!(json["data"]["thresholdCapacityUnitHours"], 1000);
}

#[test]
#[serial]
fn capacity_update_overage_configuration_sends_patch() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let (server_uri, _server) = rt.block_on(async {
        let server = MockServer::start().await;
        Mock::given(method("PATCH"))
            .and(path(
                "/capacities/96f3f0ff-4fe2-4712-b61b-05a456ba9357/overageConfiguration",
            ))
            .and(body_json(serde_json::json!({
                "state": "Enabled",
                "thresholdCapacityUnitHours": 1000
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "state": "Enabled",
                "thresholdCapacityUnitHours": 1000
            })))
            .mount(&server)
            .await;
        (server.uri(), server)
    });

    let output = fabio()
        .env("FABIO_ACCESS_TOKEN", "fake-test-token")
        .env("FABIO_FABRIC_API_ENDPOINT", &server_uri)
        .args([
            "capacity",
            "update-overage-configuration",
            "--id",
            "96f3f0ff-4fe2-4712-b61b-05a456ba9357",
            "--state",
            "Enabled",
            "--threshold-capacity-unit-hours",
            "1000",
        ])
        .assert()
        .success();
    let json = parse_json(&output);
    assert_eq!(json["data"]["state"], "Enabled");
}

#[test]
fn capacity_update_overage_configuration_rejects_enabled_zero() {
    fabio()
        .args([
            "--dry-run",
            "capacity",
            "update-overage-configuration",
            "--id",
            "96f3f0ff-4fe2-4712-b61b-05a456ba9357",
            "--state",
            "Enabled",
            "--threshold-capacity-unit-hours",
            "0",
        ])
        .assert()
        .failure();
}

#[test]
fn test_create_blocked_actor_dry_run() {
    let output = fabio()
        .args([
            "--dry-run",
            "capacity",
            "create-blocked-actor",
            "--id",
            "96f3f0ff-4fe2-4712-b61b-05a456ba9357",
            "--workspace",
            "b2c3d4e5-f6a7-4901-bcde-2345678901fa",
            "--expiration-policy",
            "ExpireAfterDate",
            "--expire-after",
            "2026-12-31T23:59:59Z",
        ])
        .assert()
        .success();
    let data = parse_json(&output)["data"].clone();
    assert_eq!(data["would_execute"], "capacity create-blocked-actor");
    assert_eq!(
        data["details"]["expirationPolicy"]["policyType"],
        "ExpireAfterDate"
    );
}

const CAPACITY: &str = "aaaaaaaa-1111-2222-3333-444444444444";
const ACTOR: &str = "bbbbbbbb-1111-2222-3333-444444444444";
const WORKSPACE: &str = "cccccccc-1111-2222-3333-444444444444";
const RULE: &str = "dddddddd-1111-2222-3333-444444444444";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn capacity_actor_previews_identify_each_target_without_requests() {
    let server = MockServer::start().await;
    for (capacity, actor) in [(CAPACITY, ACTOR), (ACTOR, WORKSPACE)] {
        for command in [
            "create-blocked-actor",
            "update-blocked-actor",
            "create-mission-critical-actor",
        ] {
            let mut cmd = mock_fabio(&server);
            cmd.args(["--dry-run", "capacity", command, "--id", capacity]);
            if command.starts_with("create") {
                cmd.args(["--workspace", WORKSPACE]);
            } else {
                cmd.args(["--actor-id", actor]);
            }
            if command.contains("blocked") {
                cmd.args(["--expiration-policy", "NeverExpire"]);
            }
            let output = cmd.assert().success();
            let data = parse_json(&output)["data"].clone();
            assert_eq!(data["dry_run"], true);
            assert_eq!(data["would_execute"], format!("capacity {command}"));
            assert_eq!(data["details"]["capacityId"], capacity);
            if command.starts_with("update") {
                assert_eq!(data["details"]["actorId"], actor);
            } else {
                assert_eq!(data["details"]["actorDetails"]["workspaceId"], WORKSPACE);
            }
            if command.contains("blocked") {
                assert_eq!(
                    data["details"]["expirationPolicy"]["policyType"],
                    "NeverExpire"
                );
            }
        }
    }
    assert_eq!(server.received_requests().await.unwrap().len(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn capacity_actor_forbidden_errors_teach_capacity_permissions() {
    for (command, collection, verb, actor) in [
        ("create-blocked-actor", "blockedActors", "POST", false),
        ("list-blocked-actors", "blockedActors", "GET", false),
        ("show-blocked-actor", "blockedActors", "GET", true),
        ("update-blocked-actor", "blockedActors", "PATCH", true),
        ("delete-blocked-actor", "blockedActors", "DELETE", true),
        (
            "create-mission-critical-actor",
            "missionCriticalActors",
            "POST",
            false,
        ),
        (
            "list-mission-critical-actors",
            "missionCriticalActors",
            "GET",
            false,
        ),
        (
            "show-mission-critical-actor",
            "missionCriticalActors",
            "GET",
            true,
        ),
        (
            "delete-mission-critical-actor",
            "missionCriticalActors",
            "DELETE",
            true,
        ),
    ] {
        let server = MockServer::start().await;
        let mut url = format!("/capacities/{CAPACITY}/surgeProtection/{collection}");
        if actor {
            url.push('/');
            url.push_str(ACTOR);
        }
        Mock::given(method(verb))
            .and(path(url))
            .respond_with(ResponseTemplate::new(403).set_body_json(serde_json::json!({
                "errorCode": "Forbidden", "message": "Mock access denied"
            })))
            .expect(1)
            .mount(&server)
            .await;
        let mut cmd = mock_fabio(&server);
        cmd.args(["--quiet", "capacity", command, "--id", CAPACITY]);
        if actor {
            cmd.args(["--actor-id", ACTOR]);
        }
        if verb == "POST" {
            cmd.args(["--workspace", WORKSPACE]);
        }
        if matches!(command, "create-blocked-actor" | "update-blocked-actor") {
            cmd.args(["--expiration-policy", "NeverExpire"]);
        }
        let output = cmd.assert().failure();
        let error: serde_json::Value = serde_json::from_slice(&output.get_output().stderr).unwrap();
        assert_eq!(error["error"]["code"], "FORBIDDEN");
        let hint = error["error"]["hint"].as_str().unwrap();
        assert!(
            hint.contains("capacity administrator permissions"),
            "{command}: {hint}"
        );
        assert!(!hint.contains("Ask a workspace Admin"), "{command}: {hint}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn capacity_blocked_actor_upsert_accepts_created_and_updated() {
    let body = serde_json::json!({
        "actorDetails": {"actorType": "Workspace", "workspaceId": WORKSPACE},
        "expirationPolicy": {"policyType": "ExpireAfterDate", "expireAfterDateTime": "2026-12-31T23:59:59Z"}
    });
    let mut actor = body.clone();
    actor["id"] = serde_json::Value::from(ACTOR);
    for status in [200, 201] {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path(format!(
                "/capacities/{CAPACITY}/surgeProtection/blockedActors"
            )))
            .and(body_json(&body))
            .respond_with(ResponseTemplate::new(status).set_body_json(&actor))
            .expect(1)
            .mount(&server)
            .await;
        let output = mock_fabio(&server)
            .args([
                "capacity",
                "create-blocked-actor",
                "--id",
                CAPACITY,
                "--workspace",
                WORKSPACE,
                "--expiration-policy",
                "ExpireAfterDate",
                "--expire-after",
                "2026-12-31T23:59:59Z",
            ])
            .assert()
            .success();
        assert_eq!(parse_json(&output)["data"], actor);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn capacity_actor_show_update_and_delete_use_scoped_endpoints() {
    for (collection, show, delete) in [
        (
            "blockedActors",
            "show-blocked-actor",
            "delete-blocked-actor",
        ),
        (
            "missionCriticalActors",
            "show-mission-critical-actor",
            "delete-mission-critical-actor",
        ),
    ] {
        let server = MockServer::start().await;
        let url = format!("/capacities/{CAPACITY}/surgeProtection/{collection}/{ACTOR}");
        let actor = serde_json::json!({
            "id": ACTOR, "actorDetails": {"actorType": "Workspace", "workspaceId": WORKSPACE},
            "expirationPolicy": {"policyType": "NeverExpire"}
        });
        Mock::given(method("GET"))
            .and(path(&url))
            .respond_with(ResponseTemplate::new(200).set_body_json(&actor))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("DELETE"))
            .and(path(&url))
            .respond_with(ResponseTemplate::new(204))
            .expect(1)
            .mount(&server)
            .await;
        let output = mock_fabio(&server)
            .args(["capacity", show, "--id", CAPACITY, "--actor-id", ACTOR])
            .assert()
            .success();
        assert_eq!(parse_json(&output)["data"], actor);
        if collection == "blockedActors" {
            Mock::given(method("PATCH"))
                .and(path(&url))
                .and(body_json(
                    serde_json::json!({"expirationPolicy": {"policyType": "NeverExpire"}}),
                ))
                .respond_with(ResponseTemplate::new(200).set_body_json(&actor))
                .expect(1)
                .mount(&server)
                .await;
            let output = mock_fabio(&server)
                .args([
                    "capacity",
                    "update-blocked-actor",
                    "--id",
                    CAPACITY,
                    "--actor-id",
                    ACTOR,
                    "--expiration-policy",
                    "NeverExpire",
                ])
                .assert()
                .success();
            assert_eq!(parse_json(&output)["data"], actor);
        }
        let output = mock_fabio(&server)
            .args(["capacity", delete, "--id", CAPACITY, "--actor-id", ACTOR])
            .assert()
            .success();
        assert_eq!(
            parse_json(&output)["data"],
            serde_json::json!({"id": ACTOR, "status": "deleted"})
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn capacity_mission_critical_actor_create_sends_workspace() {
    let server = MockServer::start().await;
    let body =
        serde_json::json!({"actorDetails": {"actorType": "Workspace", "workspaceId": WORKSPACE}});
    let mut actor = body.clone();
    actor["id"] = serde_json::Value::from(ACTOR);
    Mock::given(method("POST"))
        .and(path(format!(
            "/capacities/{CAPACITY}/surgeProtection/missionCriticalActors"
        )))
        .and(body_json(body))
        .respond_with(ResponseTemplate::new(201).set_body_json(&actor))
        .expect(1)
        .mount(&server)
        .await;
    let output = mock_fabio(&server)
        .args([
            "capacity",
            "create-mission-critical-actor",
            "--id",
            CAPACITY,
            "--workspace",
            WORKSPACE,
        ])
        .assert()
        .success();
    assert_eq!(parse_json(&output)["data"], actor);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn capacity_actor_lists_follow_continuation() {
    for (collection, command) in [
        ("blockedActors", "list-blocked-actors"),
        ("missionCriticalActors", "list-mission-critical-actors"),
    ] {
        let server = MockServer::start().await;
        let url = format!("/capacities/{CAPACITY}/surgeProtection/{collection}");
        Mock::given(method("GET"))
            .and(path(&url))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "value": [{"id": ACTOR}], "continuationToken": "next-page"
            })))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path(&url))
            .and(query_param("continuationToken", "next-page"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "value": [{"id": WORKSPACE}]
            })))
            .with_priority(1)
            .expect(1)
            .mount(&server)
            .await;
        let output = mock_fabio(&server)
            .args(["--all", "capacity", command, "--id", CAPACITY])
            .assert()
            .success();
        let json = parse_json(&output);
        assert_eq!(json["count"], 2);
        assert_eq!(json["data"][0]["id"], ACTOR);
        assert_eq!(json["data"][1]["id"], WORKSPACE);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(clippy::too_many_lines)]
async fn capacity_actor_auto_detection_rules_cover_crud_pagination_and_readonly() {
    let server = MockServer::start().await;
    let collection_path = format!("/capacities/{CAPACITY}/surgeProtection/actorAutoDetectionRules");
    let item_path = format!("{collection_path}/{RULE}");
    let create_body = serde_json::json!({
        "actorsSubjectToRule": {"type": "AllWorkspaces"},
        "capacityUnitsConsumptionThresholdPercentage": 25,
        "blockDuration": {"type": "Hours", "hours": 24}
    });
    let mut rule = create_body.clone();
    rule["id"] = serde_json::Value::from(RULE);
    Mock::given(method("POST"))
        .and(path(&collection_path))
        .and(body_json(&create_body))
        .respond_with(ResponseTemplate::new(201).set_body_json(&rule))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(&collection_path))
        .and(query_param("continuationToken", "next-page"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "value": [{"id": RULE}]
        })))
        .with_priority(1)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(&collection_path))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "value": [rule],
            "continuationToken": "next-page"
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(&item_path))
        .respond_with(ResponseTemplate::new(200).set_body_json(&rule))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("PATCH"))
        .and(path(&item_path))
        .and(body_json(serde_json::json!({
            "capacityUnitsConsumptionThresholdPercentage": 50
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(&rule))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path(&item_path))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;

    let created = mock_fabio(&server)
        .args([
            "capacity",
            "create-actor-auto-detection-rule",
            "--id",
            CAPACITY,
            "--threshold",
            "25",
            "--block-duration",
            "Hours",
            "--hours",
            "24",
        ])
        .assert()
        .success();
    assert_eq!(parse_json(&created)["data"], rule);

    let listed = mock_fabio(&server)
        .args([
            "--all",
            "capacity",
            "list-actor-auto-detection-rules",
            "--id",
            CAPACITY,
        ])
        .assert()
        .success();
    let listed = parse_json(&listed);
    assert_eq!(listed["count"], 2);
    assert_eq!(listed["data"][0]["id"], RULE);

    let shown = mock_fabio(&server)
        .args([
            "capacity",
            "show-actor-auto-detection-rule",
            "--id",
            CAPACITY,
            "--rule-id",
            RULE,
        ])
        .assert()
        .success();
    assert_eq!(parse_json(&shown)["data"], rule);

    let updated = mock_fabio(&server)
        .args([
            "capacity",
            "update-actor-auto-detection-rule",
            "--id",
            CAPACITY,
            "--rule-id",
            RULE,
            "--threshold",
            "50",
        ])
        .assert()
        .success();
    assert_eq!(parse_json(&updated)["data"], rule);

    let deleted = mock_fabio(&server)
        .args([
            "capacity",
            "delete-actor-auto-detection-rule",
            "--id",
            CAPACITY,
            "--rule-id",
            RULE,
        ])
        .assert()
        .success();
    assert_eq!(
        parse_json(&deleted)["data"],
        serde_json::json!({"id": RULE, "status": "deleted"})
    );

    for args in [
        vec![
            "capacity",
            "create-actor-auto-detection-rule",
            "--id",
            CAPACITY,
            "--threshold",
            "25",
            "--block-duration",
            "Hours",
            "--hours",
            "24",
        ],
        vec![
            "capacity",
            "update-actor-auto-detection-rule",
            "--id",
            CAPACITY,
            "--rule-id",
            RULE,
            "--threshold",
            "50",
        ],
        vec![
            "capacity",
            "delete-actor-auto-detection-rule",
            "--id",
            CAPACITY,
            "--rule-id",
            RULE,
        ],
    ] {
        let output = mock_fabio(&server)
            .args(["--quiet", "--readonly"])
            .args(args)
            .assert()
            .failure();
        let error: serde_json::Value = serde_json::from_slice(&output.get_output().stderr).unwrap();
        assert_eq!(error["error"]["code"], "READONLY_MODE");
    }

    assert_eq!(server.received_requests().await.unwrap().len(), 6);
}

#[test]
fn test_delete_mission_critical_actor_dry_run() {
    let output = fabio()
        .args([
            "--dry-run",
            "capacity",
            "delete-mission-critical-actor",
            "--id",
            "96f3f0ff-4fe2-4712-b61b-05a456ba9357",
            "--actor-id",
            "33445566-7788-49aa-bbcc-ddeeff001122",
        ])
        .assert()
        .success();
    let data = parse_json(&output)["data"].clone();
    assert_eq!(
        data["would_execute"],
        "capacity delete-mission-critical-actor"
    );
    assert_eq!(data["destructive"], true);
}

#[test]
fn test_create_actor_auto_detection_rule_dry_run() {
    let output = fabio()
        .args([
            "--dry-run",
            "capacity",
            "create-actor-auto-detection-rule",
            "--id",
            "96f3f0ff-4fe2-4712-b61b-05a456ba9357",
            "--threshold-percentage",
            "25",
            "--block-duration",
            "Hours",
            "--hours",
            "24",
        ])
        .assert()
        .success();
    let data = parse_json(&output)["data"].clone();
    assert_eq!(
        data["details"]["actorsSubjectToRule"]["type"],
        "AllWorkspaces"
    );
    assert_eq!(
        data["details"]["capacityUnitsConsumptionThresholdPercentage"],
        25
    );
}

#[test]
fn test_delete_actor_auto_detection_rule_dry_run() {
    let output = fabio()
        .args([
            "--dry-run",
            "capacity",
            "delete-actor-auto-detection-rule",
            "--id",
            "96f3f0ff-4fe2-4712-b61b-05a456ba9357",
            "--rule-id",
            "33445566-7788-49aa-bbcc-ddeeff001122",
        ])
        .assert()
        .success();
    let data = parse_json(&output)["data"].clone();
    assert_eq!(
        data["would_execute"],
        "capacity delete-actor-auto-detection-rule"
    );
}

#[test]
#[ignore = "requires capacity administrator permissions"]
fn capacity_get_surge_protection_live() {
    let capacity_id =
        std::env::var("FABIO_TEST_CAPACITY_ID").expect("FABIO_TEST_CAPACITY_ID required");
    let output = fabio()
        .args(["capacity", "get-surge-protection", "--id", &capacity_id])
        .assert()
        .success();
    let json = parse_json(&output);
    assert!(matches!(
        json["data"]["state"].as_str(),
        Some("Enabled" | "Disabled")
    ));
}

#[test]
#[ignore = "requires capacity administrator permissions"]
fn capacity_get_overage_configuration_live() {
    let capacity_id =
        std::env::var("FABIO_TEST_CAPACITY_ID").expect("FABIO_TEST_CAPACITY_ID required");
    let output = fabio()
        .args([
            "capacity",
            "get-overage-configuration",
            "--id",
            &capacity_id,
        ])
        .assert()
        .success();
    let json = parse_json(&output);
    assert!(matches!(
        json["data"]["state"].as_str(),
        Some("Enabled" | "Disabled")
    ));
    assert!(json["data"]["thresholdCapacityUnitHours"].is_number());
}

// ── ARM API tests ─────────────────────────────────────────────────────

#[test]
#[ignore = "requires live Fabric tenant"]
fn capacity_suspend_dry_run() {
    let output = fabio()
        .args([
            "capacity",
            "suspend",
            "--subscription",
            "00000000-0000-0000-0000-000000000000",
            "--resource-group",
            "test-rg",
            "--name",
            "testcapacity",
            "--dry-run",
        ])
        .assert()
        .success();

    let json = parse_json(&output);
    let data = json.get("data").expect("should have data");
    assert_eq!(data["dry_run"], true);
    assert!(data["would_execute"].as_str().unwrap().contains("suspend"));
}

#[test]
#[ignore = "requires live Fabric tenant"]
fn capacity_resume_dry_run() {
    let output = fabio()
        .args([
            "capacity",
            "resume",
            "--subscription",
            "00000000-0000-0000-0000-000000000000",
            "--resource-group",
            "test-rg",
            "--name",
            "testcapacity",
            "--dry-run",
        ])
        .assert()
        .success();

    let json = parse_json(&output);
    let data = json.get("data").expect("should have data");
    assert_eq!(data["dry_run"], true);
    assert!(data["would_execute"].as_str().unwrap().contains("resume"));
}

#[test]
#[ignore = "requires live Fabric tenant"]
fn capacity_create_dry_run() {
    let output = fabio()
        .args([
            "capacity",
            "create",
            "--subscription",
            "00000000-0000-0000-0000-000000000000",
            "--resource-group",
            "test-rg",
            "--name",
            "testcapacity",
            "--location",
            "eastus",
            "--sku",
            "F2",
            "--admin",
            "admin@contoso.com",
            "--dry-run",
        ])
        .assert()
        .success();

    let json = parse_json(&output);
    let data = json.get("data").expect("should have data");
    assert_eq!(data["dry_run"], true);
    assert!(data["would_execute"].as_str().unwrap().contains("create"));

    // Verify the details contain the expected body structure
    let details = &data["details"];
    assert_eq!(details["location"], "eastus");
    assert_eq!(details["sku"]["name"], "F2");
    assert_eq!(
        details["properties"]["administration"]["members"][0],
        "admin@contoso.com"
    );
}

#[test]
#[ignore = "requires live Fabric tenant"]
fn capacity_update_dry_run() {
    let output = fabio()
        .args([
            "capacity",
            "update",
            "--subscription",
            "00000000-0000-0000-0000-000000000000",
            "--resource-group",
            "test-rg",
            "--name",
            "testcapacity",
            "--sku",
            "F4",
            "--dry-run",
        ])
        .assert()
        .success();

    let json = parse_json(&output);
    let data = json.get("data").expect("should have data");
    assert_eq!(data["dry_run"], true);
    assert!(data["would_execute"].as_str().unwrap().contains("update"));
    assert_eq!(data["details"]["sku"]["name"], "F4");
}

#[test]
#[ignore = "requires live Fabric tenant"]
fn capacity_update_requires_at_least_one_field() {
    fabio()
        .args([
            "capacity",
            "update",
            "--subscription",
            "00000000-0000-0000-0000-000000000000",
            "--resource-group",
            "test-rg",
            "--name",
            "testcapacity",
        ])
        .assert()
        .failure();
}

#[test]
#[ignore = "requires live Fabric tenant"]
fn capacity_delete_dry_run() {
    let output = fabio()
        .args([
            "capacity",
            "delete",
            "--subscription",
            "00000000-0000-0000-0000-000000000000",
            "--resource-group",
            "test-rg",
            "--name",
            "testcapacity",
            "--dry-run",
        ])
        .assert()
        .success();

    let json = parse_json(&output);
    let data = json.get("data").expect("should have data");
    assert_eq!(data["dry_run"], true);
    assert!(data["would_execute"].as_str().unwrap().contains("delete"));
}

#[test]
#[ignore = "requires live Azure subscription"]
fn capacity_list_skus() {
    let subscription =
        std::env::var("FABIO_TEST_SUBSCRIPTION_ID").expect("FABIO_TEST_SUBSCRIPTION_ID required");
    let output = fabio()
        .args(["capacity", "list-skus", "--subscription", &subscription])
        .assert()
        .success();

    let json = parse_json(&output);
    let data = json
        .get("data")
        .and_then(|d| d.as_array())
        .expect("data should be array");
    assert!(!data.is_empty(), "expected at least one SKU");

    let first = &data[0];
    assert!(first.get("name").is_some());
}

#[test]
#[ignore = "requires live Azure subscription"]
fn capacity_check_name_available() {
    let subscription =
        std::env::var("FABIO_TEST_SUBSCRIPTION_ID").expect("FABIO_TEST_SUBSCRIPTION_ID required");
    let output = fabio()
        .args([
            "capacity",
            "check-name",
            "--subscription",
            &subscription,
            "--name",
            "zzztestfabiocapacityxyz123",
            "--location",
            "eastus",
        ])
        .assert()
        .success();

    let json = parse_json(&output);
    let data = json.get("data").expect("should have data");
    // Name should be available since it's a random non-existent name
    assert!(data.get("nameAvailable").is_some());
}
