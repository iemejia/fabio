//! Integration tests for `fabio managed-identity`.

mod common;

use common::{ScopedTestItem, extract_data, mock_fabio, parse_json};
use serial_test::serial;
use wiremock::matchers::{body_json, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const WORKSPACE: &str = "aaaaaaaa-1111-2222-3333-444444444444";
const IDENTITY: &str = "bbbbbbbb-1111-2222-3333-444444444444";

#[test]
fn test_create_dry_run_serializes_optional_fields() {
    let output = common::fabio()
        .args([
            "--dry-run",
            "managed-identity",
            "create",
            "--workspace",
            WORKSPACE,
            "--name",
            "Analytics identity",
            "--description",
            "Outbound authentication",
            "--definition",
            r#"{"format":"FabricManagedIdentity","parts":[{"path":"exportedDefinition.json","payload":"e30=","payloadType":"InlineBase64"}]}"#,
        ])
        .assert()
        .success();
    let json = parse_json(&output);
    let data = extract_data(&json);
    assert_eq!(data["would_execute"], "managed-identity create");
    assert_eq!(data["details"]["displayName"], "Analytics identity");
    assert_eq!(
        data["details"]["definition"]["format"],
        "FabricManagedIdentity"
    );
}

#[test]
fn test_delete_dry_run_is_destructive() {
    let output = common::fabio()
        .args([
            "--dry-run",
            "managed-identity",
            "delete",
            "--workspace",
            WORKSPACE,
            "--id",
            IDENTITY,
        ])
        .assert()
        .success();
    let json = parse_json(&output);
    let data = extract_data(&json);
    assert_eq!(data["would_execute"], "managed-identity delete");
    assert_eq!(data["details"]["id"], IDENTITY);
}

#[tokio::test]
async fn test_list_bindings_sets_preview_query() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!(
            "/workspaces/{WORKSPACE}/managedIdentities/{IDENTITY}/bindings"
        )))
        .and(query_param("preview", "true"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "value": [{
                "item": {
                    "referenceType": "ById",
                    "workspaceId": WORKSPACE,
                    "itemId": "cccccccc-1111-2222-3333-444444444444"
                },
                "itemDisplayName": "Daily ingest"
            }]
        })))
        .expect(1)
        .mount(&server)
        .await;
    let output = mock_fabio(&server)
        .args([
            "managed-identity",
            "list-bindings",
            "--workspace",
            WORKSPACE,
            "--id",
            IDENTITY,
        ])
        .assert()
        .success();
    let json = parse_json(&output);
    let data = extract_data(&json);
    assert_eq!(data[0]["itemDisplayName"], "Daily ingest");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_list_bindings_plain_output_item_ids() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!(
            "/workspaces/{WORKSPACE}/managedIdentities/{IDENTITY}/bindings"
        )))
        .and(query_param("preview", "true"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "value": [
                {"item": {"itemId": "cccccccc-1111-2222-3333-444444444444"}},
                {"item": {"itemId": "dddddddd-1111-2222-3333-444444444444"}}
            ]
        })))
        .expect(1)
        .mount(&server)
        .await;
    mock_fabio(&server)
        .args([
            "managed-identity",
            "list-bindings",
            "--workspace",
            WORKSPACE,
            "--id",
            IDENTITY,
            "--output",
            "plain",
        ])
        .assert()
        .success()
        .stdout("cccccccc-1111-2222-3333-444444444444\ndddddddd-1111-2222-3333-444444444444\n");
}

#[tokio::test]
async fn test_get_definition_sends_format_query() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(format!(
            "/workspaces/{WORKSPACE}/managedIdentities/{IDENTITY}/getDefinition"
        )))
        .and(query_param("format", "FabricManagedIdentity"))
        .and(body_json(serde_json::json!({})))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "definition": {"format": "FabricManagedIdentity", "parts": []}
        })))
        .expect(1)
        .mount(&server)
        .await;
    mock_fabio(&server)
        .args([
            "managed-identity",
            "get-definition",
            "--workspace",
            WORKSPACE,
            "--id",
            IDENTITY,
            "--format",
            "FabricManagedIdentity",
        ])
        .assert()
        .success();
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn test_managed_identity_live_lifecycle() {
    let fixture = ScopedTestItem::create("managed-identity", "fabio_e2e_managed_identity");

    fixture.command("show").assert().success();
    fixture.command("get-definition").assert().success();
    fixture.command("list-bindings").assert().success();

    fixture.cleanup();
}
