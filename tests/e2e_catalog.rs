//! End-to-end integration tests for `fabio catalog` commands.

mod common;

use common::{fabio, parse_json};
use serial_test::serial;
use wiremock::matchers::{body_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn catalog_search_succeeds() {
    let assert = fabio()
        .args(["catalog", "search", "--search", "test"])
        .assert()
        .success();
    let json = parse_json(&assert);
    // Result may be null (no matches), an array, or an object
    assert!(json.get("data").is_some());
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn catalog_search_with_type_filter() {
    let assert = fabio()
        .args([
            "catalog",
            "search",
            "--search",
            "Sales",
            "--type",
            "Lakehouse",
        ])
        .assert()
        .success();
    let json = parse_json(&assert);
    assert!(json.get("data").is_some());
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn catalog_search_table_objects_live() {
    let assert = fabio()
        .args([
            "--readonly",
            "--wrap-untrusted",
            "catalog",
            "search",
            "--type",
            "Table",
            "--top",
            "1",
        ])
        .assert()
        .success();
    let json = parse_json(&assert);
    assert!(json["data"].is_array());
    let first = json["data"]
        .as_array()
        .and_then(|items| items.first())
        .expect("live acceptance requires a real catalog table hit, not an empty list");
    assert_eq!(first["catalogEntryType"], "Object");
    assert_eq!(first["type"], "Table");
    assert!(first["id"].is_string());
    assert!(first["hierarchy"]["item"]["id"].is_string());
    assert!(first["hierarchy"]["workspace"]["id"].is_string());
}

#[test]
#[ignore = "requires a matching catalog search term in FABIO_TEST_CATALOG_SEARCH"]
#[serial]
fn catalog_search_highlights_and_score_live() {
    let term = std::env::var("FABIO_TEST_CATALOG_SEARCH").unwrap();
    let output = fabio()
        .args([
            "--readonly",
            "--wrap-untrusted",
            "catalog",
            "search",
            "--search",
            &term,
            "--highlight",
            "--top",
            "10",
        ])
        .assert()
        .success();
    let json = parse_json(&output);
    assert!(json["@search.approxCount"].is_u64());
    let hits = json["data"].as_array().unwrap();
    assert!(
        hits.iter().any(|hit| {
            hit["@search.score"].is_number()
                && hit["@search.highlights"].as_object().is_some_and(|fields| {
                    fields
                        .values()
                        .filter_map(serde_json::Value::as_array)
                        .flatten()
                        .filter_map(serde_json::Value::as_str)
                        .any(|snippet| snippet.contains("<em>"))
                })
        }),
        "expected a scored result with a highlighted match"
    );
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn catalog_search_with_top() {
    let assert = fabio()
        .args(["catalog", "search", "--search", "test", "--top", "2"])
        .assert()
        .success();
    let json = parse_json(&assert);
    assert!(json.get("data").is_some());
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn catalog_search_with_exclude_type() {
    let assert = fabio()
        .args([
            "catalog",
            "search",
            "--search",
            "test",
            "--exclude-type",
            "Dashboard",
        ])
        .assert()
        .success();
    let json = parse_json(&assert);
    assert!(json.get("data").is_some());
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn catalog_search_with_multiple_types() {
    let assert = fabio()
        .args([
            "catalog",
            "search",
            "--search",
            "test",
            "--type",
            "Notebook,Lakehouse",
            "--top",
            "5",
        ])
        .assert()
        .success();
    let json = parse_json(&assert);
    assert!(json.get("data").is_some());
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn catalog_search_dry_run() {
    let assert = fabio()
        .args([
            "--dry-run",
            "catalog",
            "search",
            "--search",
            "test",
            "--type",
            "Notebook",
            "--top",
            "3",
        ])
        .assert()
        .success();
    let json = parse_json(&assert);
    let data = json.get("data").expect("missing data");
    assert_eq!(data["dry_run"], true);
    // Verify the search body uses the correct CatalogQueryRequest fields
    // (search / pageSize / filter — NOT searchString / top / itemTypes).
    let details = &data["details"];
    assert_eq!(details["search"], "test");
    assert_eq!(details["pageSize"], 3);
    assert_eq!(details["filter"], "Type eq 'Notebook'");
}

#[test]
fn catalog_search_empty_browse_request_dry_run() {
    let assert = fabio()
        .args(["--dry-run", "catalog", "search"])
        .assert()
        .success();
    let json = parse_json(&assert);
    assert_eq!(json["data"]["details"], serde_json::json!({}));
}

#[test]
fn catalog_search_workspace_filter_dry_run() {
    let assert = fabio()
        .args([
            "--dry-run",
            "catalog",
            "search",
            "--search",
            "revenue",
            "--type",
            "Report,SemanticModel",
            "--workspace",
            "7f2c8a91-3b4d-4e5f-a6b7-c8d9e0f1a2b3",
            "--top",
            "2",
        ])
        .assert()
        .success();
    let json = parse_json(&assert);
    assert_eq!(
        json["data"]["details"]["filter"],
        "(Type eq 'Report' or Type eq 'SemanticModel') and Hierarchy/Workspace/Id eq '7f2c8a91-3b4d-4e5f-a6b7-c8d9e0f1a2b3'"
    );
}

#[test]
fn catalog_search_governance_filters_and_highlight_dry_run() {
    let assert = fabio()
        .args([
            "--dry-run",
            "catalog",
            "search",
            "--search",
            "sales",
            "--type",
            "Table",
            "--owning-item-type",
            "Lakehouse",
            "--sensitivity-label",
            "b7e2c4a1-9d3f-4e6a-a1b2-c3d4e5f60718",
            "--endorsement",
            "Certified,MasterData",
            "--highlight",
        ])
        .assert()
        .success();
    let json = parse_json(&assert);
    assert_eq!(json["data"]["details"]["highlight"], true);
    assert_eq!(
        json["data"]["details"]["filter"],
        "Type eq 'Table' and Hierarchy/Item/Type eq 'Lakehouse' and SensitivityLabel/Id eq 'b7e2c4a1-9d3f-4e6a-a1b2-c3d4e5f60718' and (Endorsement eq 'Certified' or Endorsement eq 'MasterData')"
    );
}

#[test]
fn catalog_search_table_filter_dry_run() {
    let assert = fabio()
        .args([
            "--dry-run",
            "catalog",
            "search",
            "--search",
            "customer",
            "--type",
            "Table",
            "--top",
            "4",
        ])
        .assert()
        .success();
    let json = parse_json(&assert);
    assert_eq!(json["data"]["details"]["filter"], "Type eq 'Table'");
    assert_eq!(json["data"]["details"]["pageSize"], 4);
}

#[test]
#[serial]
fn catalog_search_preserves_object_entry_hierarchy() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let (server_uri, _server) = rt.block_on(async {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/catalog/search"))
            .and(body_json(serde_json::json!({
                "search": "customer",
                "pageSize": 4,
                "filter": "Type eq 'Table'"
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "value": [{
                    "id": "opaque-table-id",
                    "type": "Table",
                    "catalogEntryType": "Object",
                    "displayName": "dimension_customer",
                    "hierarchy": {
                        "workspace": {"id": "workspace-id"},
                        "item": {"id": "item-id", "type": "Lakehouse"},
                        "object": {
                            "id": "opaque-schema-id",
                            "displayName": "dbo",
                            "type": "Schema"
                        }
                    }
                }]
            })))
            .expect(1)
            .mount(&server)
            .await;
        (server.uri(), server)
    });

    let output = fabio()
        .env("FABIO_ACCESS_TOKEN", "fake-test-token")
        .env("FABIO_FABRIC_API_ENDPOINT", &server_uri)
        .args([
            "catalog", "search", "--search", "customer", "--type", "Table", "--top", "4",
        ])
        .assert()
        .success();
    let json = parse_json(&output);
    assert_eq!(json["data"][0]["id"], "opaque-table-id");
    assert_eq!(json["data"][0]["catalogEntryType"], "Object");
    assert_eq!(json["data"][0]["hierarchy"]["item"]["type"], "Lakehouse");
    assert_eq!(json["data"][0]["hierarchy"]["object"]["displayName"], "dbo");
}

#[test]
#[serial]
fn catalog_search_preserves_highlights_score_and_approximate_count() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let (server_uri, _server) = rt.block_on(async {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/catalog/search"))
            .and(body_json(serde_json::json!({
                "search": "sales",
                "highlight": true
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "value": [{
                    "id": "workspace-app-id",
                    "type": "WorkspaceApp",
                    "catalogEntryType": "WorkspaceApp",
                    "displayName": "Sales App",
                    "endorsement": {"status": "Promoted"},
                    "sensitivityLabel": {"id": "label-id", "displayName": "Finance"},
                    "@search.highlights": {
                        "displayName": ["<em>Sales</em> App"]
                    },
                    "@search.score": 7.654_321
                }],
                "@search.approxCount": 17
            })))
            .expect(1)
            .mount(&server)
            .await;
        (server.uri(), server)
    });

    let output = fabio()
        .env("FABIO_ACCESS_TOKEN", "fake-test-token")
        .env("FABIO_FABRIC_API_ENDPOINT", &server_uri)
        .args(["catalog", "search", "--search", "sales", "--highlight"])
        .assert()
        .success();
    let json = parse_json(&output);
    assert_eq!(json["@search.approxCount"], 17);
    assert_eq!(json["data"][0]["catalogEntryType"], "WorkspaceApp");
    assert_eq!(json["data"][0]["endorsement"]["status"], "Promoted");
    assert_eq!(
        json["data"][0]["@search.highlights"]["displayName"][0],
        "<em>Sales</em> App"
    );
    assert_eq!(json["data"][0]["@search.score"], 7.654_321);
}

#[test]
fn catalog_search_continuation_rejects_new_filter() {
    fabio()
        .args([
            "catalog",
            "search",
            "--continuation-token",
            "token",
            "--type",
            "Workspace",
        ])
        .assert()
        .failure();
}

#[test]
fn catalog_search_continuation_rejects_highlight() {
    fabio()
        .args([
            "catalog",
            "search",
            "--continuation-token",
            "token",
            "--highlight",
        ])
        .assert()
        .failure();
}

#[test]
fn catalog_search_continuation_allows_page_size() {
    let assert = fabio()
        .args([
            "--dry-run",
            "catalog",
            "search",
            "--continuation-token",
            "token",
            "--top",
            "100",
        ])
        .assert()
        .success();
    let json = parse_json(&assert);
    assert_eq!(json["data"]["details"]["continuationToken"], "token");
    assert_eq!(json["data"]["details"]["pageSize"], 100);
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn catalog_search_content_flag_override() {
    // --content should override convenience flags
    let assert = fabio()
        .args([
            "catalog",
            "search",
            "--content",
            r#"{"search":"Sales","pageSize":1}"#,
        ])
        .assert()
        .success();
    let json = parse_json(&assert);
    assert!(json.get("data").is_some());
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn catalog_search_all_paginates_and_flattens() {
    // Regression for 113fc01: `--all` must auto-paginate the body-token pages
    // and flatten the `{value:[…]}` envelope to the standard `{data:[…],count}`
    // list shape (so agents can iterate `data`). The empty-string last-page
    // token must terminate cleanly (no InvalidContinuationToken).
    let assert = fabio()
        .args(["catalog", "search", "--search", "a", "--all"])
        .assert()
        .success();
    let json = parse_json(&assert);
    assert!(
        json.get("data").and_then(|d| d.as_array()).is_some(),
        "--all must return a flattened data array, got: {json}"
    );
    // count must be present on the list envelope.
    assert!(
        json.get("count").is_some(),
        "list envelope must carry count"
    );
}

#[test]
#[serial]
fn catalog_search_all_retains_top_across_pages() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let (server_uri, _server) = rt.block_on(async {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/catalog/search"))
            .and(body_json(serde_json::json!({
                "search": "Sales",
                "pageSize": 7
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "value": [{"id": "first"}],
                "continuationToken": "next-page",
                "@search.approxCount": 17
            })))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/catalog/search"))
            .and(body_json(serde_json::json!({
                "continuationToken": "next-page",
                "pageSize": 7
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "value": [{"id": "second"}],
                "continuationToken": ""
            })))
            .expect(1)
            .mount(&server)
            .await;
        (server.uri(), server)
    });

    let output = fabio()
        .env("FABIO_ACCESS_TOKEN", "fake-test-token")
        .env("FABIO_FABRIC_API_ENDPOINT", &server_uri)
        .args([
            "catalog", "search", "--search", "Sales", "--top", "7", "--all",
        ])
        .assert()
        .success();
    let json = parse_json(&output);
    assert_eq!(json["data"].as_array().unwrap().len(), 2);
    assert_eq!(json["@search.approxCount"], 17);
}

#[test]
#[ignore = "requires live Fabric tenant"]
#[serial]
fn catalog_search_exposes_workspace_column_path() {
    // Regression for 113fc01: the WORKSPACE column is projected from the nested
    // `hierarchy.workspace.displayName` path. Verify a matched item carries the
    // hierarchy.workspace object so the column resolves (was empty before).
    let assert = fabio()
        .args([
            "catalog",
            "search",
            "--search",
            "Lakehouse",
            "--type",
            "Lakehouse",
            "--top",
            "5",
        ])
        .assert()
        .success();
    let json = parse_json(&assert);
    if let Some(rows) = json.get("data").and_then(|d| d.as_array())
        && let Some(first) = rows.first()
    {
        // The source rows must expose hierarchy.workspace (the WORKSPACE column
        // source). Not all items have it, but a Lakehouse always lives in a
        // workspace, so at least the hierarchy key must be present.
        assert!(
            first.get("hierarchy").is_some(),
            "catalog row must carry the hierarchy object, got: {first}"
        );
    }
}
