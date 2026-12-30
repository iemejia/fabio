use anyhow::Result;
use clap::{Subcommand, ValueEnum};
use serde_json::Value;

use crate::cli::Cli;
use crate::client::{FabricClient, validate_uuid};
use crate::errors::{ErrorCode, FabioError};
use crate::output;

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum CatalogEndorsement {
    #[value(name = "Promoted")]
    Promoted,
    #[value(name = "Certified")]
    Certified,
    #[value(name = "MasterData")]
    MasterData,
    #[value(name = "None")]
    None,
}

impl CatalogEndorsement {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Promoted => "Promoted",
            Self::Certified => "Certified",
            Self::MasterData => "MasterData",
            Self::None => "None",
        }
    }
}

#[derive(Debug, Subcommand)]
#[command(
    after_help = "For complete flag reference, run: fabio context agent\nReturns machine-readable JSON schema of all commands, flags, and types."
)]
pub enum CatalogCommand {
    /// Search `OneLake` catalog entries across accessible workspaces
    #[command(display_order = 1)]
    Search {
        /// Search names/descriptions; item/app workspace names; object column/path metadata
        #[arg(short = 's', long = "search")]
        search_query: Option<String>,

        /// Filter by entry type (e.g., Report, Lakehouse, `WorkspaceApp`, Table). Comma-separated for multiple.
        #[arg(short = 't', long = "type")]
        item_type: Option<String>,

        /// Exclude item types from results. Comma-separated for multiple.
        #[arg(long)]
        exclude_type: Option<String>,

        /// Filter object entries by owning item type (e.g., Lakehouse). Comma-separated for multiple.
        #[arg(long)]
        owning_item_type: Option<String>,

        /// Server page size (1-1000; defaults to 50)
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..=1000))]
        top: Option<u32>,

        /// Filter entries to a workspace ID (repeat up to 12 times)
        #[arg(long = "workspace", action = clap::ArgAction::Append)]
        workspaces: Vec<String>,

        /// Filter by sensitivity label ID (repeat up to 12 times)
        #[arg(long = "sensitivity-label", action = clap::ArgAction::Append)]
        sensitivity_labels: Vec<String>,

        /// Filter by endorsement status (Promoted, Certified, `MasterData`, or None)
        #[arg(long, value_delimiter = ',')]
        endorsement: Vec<CatalogEndorsement>,

        /// Return matched snippets in @search.highlights
        #[arg(long)]
        highlight: bool,

        /// Path to JSON file with full search request body
        #[arg(long)]
        file: Option<String>,

        /// Inline JSON search request body
        #[arg(long)]
        content: Option<String>,
    },
}

pub async fn execute(cli: &Cli, client: &FabricClient, command: &CatalogCommand) -> Result<()> {
    match command {
        CatalogCommand::Search {
            search_query,
            item_type,
            exclude_type,
            owning_item_type,
            top,
            workspaces,
            sensitivity_labels,
            endorsement,
            highlight,
            file,
            content,
        } => {
            search(
                cli,
                client,
                search_query.as_deref(),
                item_type.as_deref(),
                exclude_type.as_deref(),
                owning_item_type.as_deref(),
                *top,
                workspaces,
                sensitivity_labels,
                endorsement,
                *highlight,
                file.as_deref(),
                content.as_deref(),
            )
            .await
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
async fn search(
    cli: &Cli,
    client: &FabricClient,
    query: Option<&str>,
    item_type: Option<&str>,
    exclude_type: Option<&str>,
    owning_item_type: Option<&str>,
    top: Option<u32>,
    workspaces: &[String],
    sensitivity_labels: &[String],
    endorsement: &[CatalogEndorsement],
    highlight: bool,
    file: Option<&str>,
    content: Option<&str>,
) -> Result<()> {
    // --file and --content take full control of the body (raw passthrough).
    // A --continuation-token resumes a specific page: the token ENCODES the
    // original search/filter, so neither may be repeated
    // (`ConflictingFilterParameters`). `pageSize` remains independently valid.
    let has_new_query = query.is_some()
        || item_type.is_some()
        || exclude_type.is_some()
        || owning_item_type.is_some()
        || !workspaces.is_empty()
        || !sensitivity_labels.is_empty()
        || !endorsement.is_empty()
        || highlight
        || file.is_some()
        || content.is_some();
    if cli.continuation_token.is_some() && has_new_query {
        return Err(FabioError::with_hint(
            ErrorCode::InvalidInput,
            "--continuation-token cannot be combined with search, filter, highlight, file, or content inputs",
            "Resume with only: fabio catalog search --continuation-token <TOKEN> [--top <N>]",
        )
        .into());
    }
    if workspaces.len() > 12 {
        return Err(FabioError::with_hint(
            ErrorCode::InvalidInput,
            format!(
                "Catalog search supports at most 12 --workspace values; received {}",
                workspaces.len()
            ),
            "Provide no more than 12 workspace IDs.",
        )
        .into());
    }
    for workspace in workspaces {
        validate_uuid(workspace, "--workspace")?;
    }
    if sensitivity_labels.len() > 12 {
        return Err(FabioError::with_hint(
            ErrorCode::InvalidInput,
            format!(
                "Catalog search supports at most 12 --sensitivity-label values; received {}",
                sensitivity_labels.len()
            ),
            "Provide no more than 12 sensitivity label IDs.",
        )
        .into());
    }
    for label in sensitivity_labels {
        validate_uuid(label, "--sensitivity-label")?;
    }
    if endorsement.len() > 5 {
        return Err(FabioError::with_hint(
            ErrorCode::InvalidInput,
            format!(
                "Catalog search supports at most 5 --endorsement values; received {}",
                endorsement.len()
            ),
            "Provide no more than 5 endorsement values.",
        )
        .into());
    }
    validate_type_filter_values(item_type, exclude_type, owning_item_type)?;

    let mut body = if let Some(t) = cli.continuation_token.as_deref() {
        let mut body = serde_json::json!({ "continuationToken": t });
        if let Some(size) = top {
            body["pageSize"] = Value::from(size);
        }
        body
    } else {
        match (file, content) {
            (Some(path), _) => {
                let raw = std::fs::read_to_string(path)
                    .map_err(|e| anyhow::anyhow!("Failed to read file '{path}': {e}"))?;
                serde_json::from_str::<Value>(&raw)
                    .map_err(|e| anyhow::anyhow!("Invalid JSON: {e}"))?
            }
            (_, Some(c)) => serde_json::from_str::<Value>(c)
                .map_err(|e| anyhow::anyhow!("Invalid JSON: {e}"))?,
            _ => build_search_body(
                query,
                item_type,
                exclude_type,
                owning_item_type,
                top,
                workspaces,
                sensitivity_labels,
                endorsement,
                highlight,
            ),
        }
    };
    validate_catalog_request(&body)?;

    if output::dry_run_guard(cli, "catalog search", &body) {
        return Ok(());
    }

    // Auto-paginate when --all: keep posting with the returned continuationToken
    // until exhausted (accumulating pages). Without --all, fetch a single page
    // and surface the token so the caller can resume with --continuation-token.
    let mut all_items: Vec<Value> = Vec::new();
    let mut last_token: Option<String>;
    let mut metadata = serde_json::Map::new();
    loop {
        let data = client.post_readonly("/catalog/search", &body).await?;
        let Some(arr) = data.get("value").and_then(Value::as_array) else {
            output::render_object(cli, &data, "value");
            return Ok(());
        };
        all_items.extend(arr.iter().cloned());
        if let Some(approx_count) = data.get("@search.approxCount") {
            metadata.insert("@search.approxCount".to_string(), approx_count.clone());
        }
        last_token = next_page_token(&data);

        if !cli.all || last_token.is_none() {
            break;
        }
        // The token encodes the search/filter; pageSize can still be repeated.
        body = serde_json::json!({ "continuationToken": last_token.clone().unwrap_or_default() });
        if let Some(size) = top {
            body["pageSize"] = Value::from(size);
        }
    }

    // Flatten the `{value:[...]}` search envelope to the standard list shape
    // (`{data:[...],count:N}`) so agents can iterate/filter/project `data`
    // consistently with every other list command.
    output::render_list_with_token_and_metadata(
        cli,
        &all_items,
        &[
            "displayName",
            "id",
            "type",
            "catalogEntryType",
            "hierarchy.workspace.displayName",
            "hierarchy.workspaceApp.displayName",
            "hierarchy.item.type",
            "hierarchy.object.displayName",
            "endorsement.status",
            "sensitivityLabel.displayName",
            "@search.score",
            "description",
        ],
        &[
            "NAME",
            "ID",
            "TYPE",
            "ENTRY TYPE",
            "WORKSPACE",
            "WORKSPACE APP",
            "OWNER TYPE",
            "PARENT",
            "ENDORSEMENT",
            "SENSITIVITY",
            "SCORE",
            "DESCRIPTION",
        ],
        "id",
        // When --all exhausted the pages, there's no further token to surface.
        if cli.all { None } else { last_token.as_deref() },
        &metadata,
    );
    Ok(())
}

fn validate_type_filter_values(
    item_type: Option<&str>,
    exclude_type: Option<&str>,
    owning_item_type: Option<&str>,
) -> Result<()> {
    let values = item_type
        .into_iter()
        .chain(exclude_type)
        .chain(owning_item_type)
        .flat_map(|input| input.split(','))
        .map(str::trim)
        .collect::<Vec<_>>();
    if values.len() > 500 {
        return Err(FabioError::with_hint(
            ErrorCode::InvalidInput,
            format!(
                "Catalog search supports at most 500 Type filter values; received {}",
                values.len()
            ),
            "Reduce the comma-separated values passed to --type and --exclude-type.",
        )
        .into());
    }
    if let Some(value) = values.iter().find(|value| value.is_empty()) {
        return Err(FabioError::with_hint(
            ErrorCode::InvalidInput,
            format!("Catalog Type filter contains an empty value: '{value}'"),
            "Remove empty entries from --type and --exclude-type.",
        )
        .into());
    }
    if let Some(value) = values.iter().find(|value| value.chars().count() > 50) {
        return Err(FabioError::with_hint(
            ErrorCode::InvalidInput,
            format!("Catalog Type filter value exceeds 50 characters: '{value}'"),
            "Use Fabric item type names of at most 50 characters.",
        )
        .into());
    }
    Ok(())
}

/// Build a catalog search request body from convenience flags.
#[allow(clippy::too_many_arguments)]
fn build_search_body(
    query: Option<&str>,
    item_type: Option<&str>,
    exclude_type: Option<&str>,
    owning_item_type: Option<&str>,
    top: Option<u32>,
    workspaces: &[String],
    sensitivity_labels: &[String],
    endorsement: &[CatalogEndorsement],
    highlight: bool,
) -> Value {
    let mut body = serde_json::Map::new();

    // The `CatalogQueryRequest` fields are `search` / `pageSize` / `filter`
    // (NOT `searchString` / `top` / `itemTypes` — those are silently ignored by
    // the API, which then returns a default unfiltered listing).
    if let Some(q) = query {
        body.insert("search".to_string(), Value::from(q));
    }

    if let Some(t) = top {
        body.insert("pageSize".to_string(), Value::Number(t.into()));
    }
    if highlight {
        body.insert("highlight".to_string(), Value::Bool(true));
    }

    // `filter` is an OData-style string over the `Type` property, e.g.
    // "Type eq 'Report' or Type eq 'Lakehouse'". `--exclude-type` becomes
    // "Type ne 'X'" clauses ANDed with the include clause.
    if let Some(filter) = build_catalog_filter(
        item_type,
        exclude_type,
        owning_item_type,
        workspaces,
        sensitivity_labels,
        endorsement,
    ) {
        body.insert("filter".to_string(), Value::from(filter));
    }

    Value::Object(body)
}

/// Extract the continuation token for the NEXT page from a `/catalog/search`
/// response. The API returns an EMPTY-string token (not null/absent) on the last
/// page, so an empty token is normalized to `None` ("no more pages") — otherwise
/// a follow-up request with an empty token fails with `InvalidContinuationToken`.
fn next_page_token(data: &Value) -> Option<String> {
    data.get("continuationToken")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// Build the catalog `filter` string from comma-separated include/exclude item
/// types. Include types are joined with `or` (`Type eq 'A' or Type eq 'B'`),
/// exclude types with `and` (`Type ne 'C' and Type ne 'D'`); when both are
/// present they are combined with `and`. Workspace IDs are joined with `or` and
/// combined with type clauses using `and`. Returns `None` when no filter exists.
fn build_catalog_filter(
    item_type: Option<&str>,
    exclude_type: Option<&str>,
    owning_item_type: Option<&str>,
    workspaces: &[String],
    sensitivity_labels: &[String],
    endorsement: &[CatalogEndorsement],
) -> Option<String> {
    let include: Vec<String> = item_type
        .into_iter()
        .flat_map(|s| s.split(','))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|t| format!("Type eq '{t}'"))
        .collect();
    let exclude: Vec<String> = exclude_type
        .into_iter()
        .flat_map(|s| s.split(','))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|t| format!("Type ne '{t}'"))
        .collect();
    let owning_types: Vec<String> = owning_item_type
        .into_iter()
        .flat_map(|s| s.split(','))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|t| format!("Hierarchy/Item/Type eq '{t}'"))
        .collect();

    let mut clauses: Vec<String> = Vec::new();
    if !include.is_empty() {
        clauses.push(if include.len() == 1 {
            include.into_iter().next().unwrap_or_default()
        } else {
            format!("({})", include.join(" or "))
        });
    }
    if !exclude.is_empty() {
        clauses.push(exclude.join(" and "));
    }
    if !owning_types.is_empty() {
        clauses.push(if owning_types.len() == 1 {
            owning_types.into_iter().next().unwrap_or_default()
        } else {
            format!("({})", owning_types.join(" or "))
        });
    }
    if !workspaces.is_empty() {
        let workspace_clause = workspaces
            .iter()
            .map(|id| format!("Hierarchy/Workspace/Id eq '{id}'"))
            .collect::<Vec<_>>()
            .join(" or ");
        clauses.push(if workspaces.len() == 1 {
            workspace_clause
        } else {
            format!("({workspace_clause})")
        });
    }
    if !sensitivity_labels.is_empty() {
        let label_clause = sensitivity_labels
            .iter()
            .map(|id| format!("SensitivityLabel/Id eq '{id}'"))
            .collect::<Vec<_>>()
            .join(" or ");
        clauses.push(if sensitivity_labels.len() == 1 {
            label_clause
        } else {
            format!("({label_clause})")
        });
    }
    if !endorsement.is_empty() {
        let endorsement_clause = endorsement
            .iter()
            .map(|value| format!("Endorsement eq '{}'", value.as_str()))
            .collect::<Vec<_>>()
            .join(" or ");
        clauses.push(if endorsement.len() == 1 {
            endorsement_clause
        } else {
            format!("({endorsement_clause})")
        });
    }
    if clauses.is_empty() {
        None
    } else {
        Some(clauses.join(" and "))
    }
}

fn validate_catalog_request(body: &Value) -> Result<()> {
    let Some(object) = body.as_object() else {
        return Err(FabioError::with_hint(
            ErrorCode::InvalidInput,
            "Catalog search request body must be a JSON object",
            r#"Use --content '{"search":"sales"}' or provide typed search flags."#,
        )
        .into());
    };
    if object.contains_key("continuationToken")
        && ["search", "filter", "highlight"]
            .iter()
            .any(|key| object.contains_key(*key))
    {
        return Err(FabioError::with_hint(
            ErrorCode::InvalidInput,
            "Catalog continuationToken cannot be combined with search, filter, or highlight",
            "Send only continuationToken and optional pageSize when resuming a catalog search.",
        )
        .into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_search_body_query_only() {
        let body = build_search_body(
            Some("lakehouse"),
            None,
            None,
            None,
            None,
            &[],
            &[],
            &[],
            false,
        );
        assert_eq!(body["search"], "lakehouse");
        assert!(body.get("filter").is_none());
        assert!(body.get("pageSize").is_none());
    }

    #[test]
    fn build_search_body_with_type_filter() {
        let body = build_search_body(
            Some("test"),
            Some("Notebook,Lakehouse"),
            None,
            None,
            Some(5),
            &[],
            &[],
            &[],
            false,
        );
        assert_eq!(body["search"], "test");
        assert_eq!(body["pageSize"], 5);
        assert_eq!(
            body["filter"],
            "(Type eq 'Notebook' or Type eq 'Lakehouse')"
        );
    }

    #[test]
    fn next_page_token_treats_empty_string_as_done() {
        // The last-page quirk: an empty-string token means "no more pages".
        assert_eq!(
            next_page_token(&serde_json::json!({ "continuationToken": "" })),
            None
        );
    }

    #[test]
    fn next_page_token_returns_present_token() {
        assert_eq!(
            next_page_token(&serde_json::json!({ "continuationToken": "abc123" })),
            Some("abc123".to_string())
        );
    }

    #[test]
    fn next_page_token_none_when_absent() {
        assert_eq!(next_page_token(&serde_json::json!({ "value": [] })), None);
    }

    #[test]
    fn build_search_body_single_type_no_parens() {
        let body = build_search_body(
            None,
            Some("Lakehouse"),
            None,
            None,
            None,
            &[],
            &[],
            &[],
            false,
        );
        assert_eq!(body["filter"], "Type eq 'Lakehouse'");
    }

    #[test]
    fn build_search_body_with_exclude_type() {
        let body = build_search_body(
            None,
            None,
            Some("Dashboard"),
            None,
            None,
            &[],
            &[],
            &[],
            false,
        );
        assert_eq!(body["filter"], "Type ne 'Dashboard'");
    }

    #[test]
    fn build_search_body_both_filters() {
        let body = build_search_body(
            Some("sales"),
            Some("Notebook"),
            Some("Lakehouse"),
            None,
            Some(20),
            &[],
            &[],
            &[],
            false,
        );
        assert_eq!(body["search"], "sales");
        assert_eq!(body["pageSize"], 20);
        assert_eq!(body["filter"], "Type eq 'Notebook' and Type ne 'Lakehouse'");
    }

    #[test]
    fn build_catalog_filter_none_when_empty() {
        assert!(build_catalog_filter(None, None, None, &[], &[], &[]).is_none());
        assert!(build_catalog_filter(Some(""), Some("  "), None, &[], &[], &[]).is_none());
    }

    #[test]
    fn build_search_body_filters_workspace_and_type() {
        let workspaces = vec!["7f2c8a91-3b4d-4e5f-a6b7-c8d9e0f1a2b3".to_string()];
        let body = build_search_body(
            Some("revenue"),
            Some("Report,SemanticModel"),
            None,
            None,
            Some(2),
            &workspaces,
            &[],
            &[],
            false,
        );
        assert_eq!(
            body["filter"],
            "(Type eq 'Report' or Type eq 'SemanticModel') and Hierarchy/Workspace/Id eq '7f2c8a91-3b4d-4e5f-a6b7-c8d9e0f1a2b3'"
        );
    }

    #[test]
    fn build_search_body_supports_highlights_and_governance_filters() {
        let labels = vec!["b7e2c4a1-9d3f-4e6a-a1b2-c3d4e5f60718".to_string()];
        let body = build_search_body(
            Some("sales"),
            Some("Table"),
            None,
            Some("Lakehouse"),
            Some(10),
            &[],
            &labels,
            &[
                CatalogEndorsement::Certified,
                CatalogEndorsement::MasterData,
            ],
            true,
        );
        assert_eq!(body["highlight"], true);
        assert_eq!(
            body["filter"],
            "Type eq 'Table' and Hierarchy/Item/Type eq 'Lakehouse' and SensitivityLabel/Id eq 'b7e2c4a1-9d3f-4e6a-a1b2-c3d4e5f60718' and (Endorsement eq 'Certified' or Endorsement eq 'MasterData')"
        );
    }

    #[test]
    fn catalog_request_rejects_highlight_with_continuation() {
        let error = validate_catalog_request(&serde_json::json!({
            "continuationToken": "next",
            "highlight": true
        }))
        .unwrap_err()
        .to_string();
        assert!(error.contains("cannot be combined"), "got: {error}");
    }

    #[test]
    fn type_filter_rejects_overlong_value() {
        let value = "x".repeat(51);
        let error = validate_type_filter_values(Some(&value), None, None)
            .unwrap_err()
            .to_string();
        assert!(error.contains("exceeds 50 characters"), "got: {error}");
    }

    #[test]
    fn type_filter_rejects_more_than_500_values() {
        let value = std::iter::repeat_n("Report", 501)
            .collect::<Vec<_>>()
            .join(",");
        let error = validate_type_filter_values(Some(&value), None, None)
            .unwrap_err()
            .to_string();
        assert!(error.contains("at most 500"), "got: {error}");
    }
}
