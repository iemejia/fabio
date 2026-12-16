//! Integration tests for `fabio managed-identity`.

mod common;

use common::{ScopedTestItem, extract_data, mock_fabio, parse_json};
use serde_json::json;
use serial_test::serial;
use wiremock::matchers::{body_json, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const WORKSPACE: &str = "aaaaaaaa-1111-2222-3333-444444444444";
const IDENTITY: &str = "bbbbbbbb-1111-2222-3333-444444444444";

fn mock_item(server: &MockServer, operation: &str) -> assert_cmd::Command {
    let mut command = mock_fabio(server);
    command.args([
        "managed-identity",
        operation,
        "--workspace",
        WORKSPACE,
        "--id",
        IDENTITY,
    ]);
    command
}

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
    assert_eq!(data["destructive"], true);
    assert_eq!(data["details"]["id"], IDENTITY);
}

#[tokio::test]
async fn test_create_managed_identity_returns_the_lro_item() {
    const OPERATION: &str = "dddddddd-1111-2222-3333-444444444444";
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(format!("/workspaces/{WORKSPACE}/managedIdentities")))
        .and(body_json(json!({"displayName": "Test identity"})))
        .respond_with(
            ResponseTemplate::new(202)
                .insert_header("x-ms-operation-id", OPERATION)
                .insert_header("Retry-After", "0"),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/operations/{OPERATION}")))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header(
                    "Location",
                    format!("{}/operations/{OPERATION}/result", server.uri()),
                )
                .set_body_json(json!({"status": "Succeeded"})),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/operations/{OPERATION}/result")))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"id": IDENTITY, "type": "ManagedIdentity"})),
        )
        .expect(1)
        .mount(&server)
        .await;
    let output = mock_fabio(&server)
        .args([
            "managed-identity",
            "create",
            "--workspace",
            WORKSPACE,
            "--name",
            "Test identity",
        ])
        .assert()
        .success();
    assert_eq!(parse_json(&output)["data"]["id"], IDENTITY);
}

#[tokio::test]
async fn test_managed_identity_crud_uses_item_routes() {
    let server = MockServer::start().await;
    let collection = format!("/workspaces/{WORKSPACE}/managedIdentities");
    let item = format!("{collection}/{IDENTITY}");
    let identity =
        json!({"id": IDENTITY, "type": "ManagedIdentity", "displayName": "Mock identity"});
    Mock::given(method("GET"))
        .and(path(&collection))
        .and(query_param("recursive", "false"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"value": [&identity]})))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(&item))
        .respond_with(ResponseTemplate::new(200).set_body_json(&identity))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("PATCH"))
        .and(path(&item))
        .and(body_json(json!({"description": "Updated"})))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"id": IDENTITY, "description": "Updated"})),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path(&item))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&server)
        .await;

    let listed = mock_fabio(&server)
        .args([
            "--readonly",
            "managed-identity",
            "list",
            "--workspace",
            WORKSPACE,
            "--no-recursive",
        ])
        .assert()
        .success();
    assert_eq!(parse_json(&listed)["data"][0], identity);
    let shown = mock_item(&server, "show")
        .arg("--readonly")
        .assert()
        .success();
    assert_eq!(parse_json(&shown)["data"], identity);
    let updated = mock_item(&server, "update")
        .args(["--description", "Updated"])
        .assert()
        .success();
    assert_eq!(parse_json(&updated)["data"]["description"], "Updated");
    let deleted = mock_item(&server, "delete").assert().success();
    assert_eq!(
        parse_json(&deleted)["data"],
        json!({"id": IDENTITY, "status": "deleted"})
    );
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
            "--readonly",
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

#[tokio::test]
async fn test_update_managed_identity_definition_wraps_raw_payload() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(format!(
            "/workspaces/{WORKSPACE}/managedIdentities/{IDENTITY}/updateDefinition"
        )))
        .and(query_param("updateMetadata", "true"))
        .and(body_json(
            json!({"definition": {"format": "FabricManagedIdentity", "parts": [{
                "path": "exportedDefinition.json", "payload": "e30=", "payloadType": "InlineBase64"
            }]}}),
        ))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&server)
        .await;
    let args = ["--content", "{}", "--update-metadata"];
    let preview = mock_item(&server, "update-definition")
        .arg("--dry-run")
        .args(args)
        .assert()
        .success();
    assert_eq!(parse_json(&preview)["data"]["destructive"], true);
    let blocked = mock_item(&server, "update-definition")
        .arg("--readonly")
        .args(args)
        .assert()
        .failure();
    assert_eq!(
        common::parse_error(&blocked)["error"]["code"],
        "READONLY_MODE"
    );
    let updated = mock_item(&server, "update-definition")
        .args(args)
        .assert()
        .success();
    assert_eq!(parse_json(&updated)["data"]["status"], "definition_updated");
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
