//! Example command outputs for AI agents (response shapes + `JMESPath` tips).

use serde_json::{Value, json};

use crate::cli::Cli;
use crate::output;

use super::find_entry;

pub(super) fn execute(cli: &Cli, group: &str, command: Option<&str>) {
    if let Some(cmd) = command {
        // Exact lookup: group/command
        let key = format!("{group}/{cmd}");
        let normalized = key.to_lowercase().replace(['-', '_'], "");
        if let Some(content) = find_entry(OUTPUT_EXAMPLES, &normalized) {
            let val: Value =
                serde_json::from_str(content).unwrap_or_else(|_| json!({"content": content}));
            output::render_object(cli, &val, "command");
            return;
        }
        // Not found — fall through to show available for this group
    }

    // Group-only: list all examples matching this group prefix
    let group_normalized = group.to_lowercase().replace(['-', '_'], "");
    let matches: Vec<Value> = OUTPUT_EXAMPLES
        .iter()
        .filter(|(name, _)| {
            let prefix = name
                .split('/')
                .next()
                .unwrap_or("")
                .to_lowercase()
                .replace(['-', '_'], "");
            prefix == group_normalized
        })
        .filter_map(|(name, content)| {
            let val: Value = serde_json::from_str(content).ok()?;
            Some(json!({
                "name": name,
                "command": val.get("command").and_then(Value::as_str).unwrap_or(""),
                "description": val.get("description").and_then(Value::as_str).unwrap_or(""),
            }))
        })
        .collect();

    if matches.is_empty() {
        let available: Vec<&str> = OUTPUT_EXAMPLES.iter().map(|(name, _)| *name).collect();
        let msg = command.map_or_else(
            || format!("No output examples found for group '{group}'"),
            |cmd| format!("No output example found for '{group} {cmd}'"),
        );
        let result = json!({
            "error": msg,
            "available_examples": available,
            "hint": "Use 'fabio context list' to see all available examples"
        });
        output::render_object(cli, &result, "error");
    } else if matches.len() == 1 && command.is_none() {
        // Single example for this group — show the full content directly
        let (_, content) = OUTPUT_EXAMPLES
            .iter()
            .find(|(name, _)| {
                let prefix = name
                    .split('/')
                    .next()
                    .unwrap_or("")
                    .to_lowercase()
                    .replace(['-', '_'], "");
                prefix == group_normalized
            })
            .unwrap();
        let val: Value =
            serde_json::from_str(content).unwrap_or_else(|_| json!({"content": content}));
        output::render_object(cli, &val, "command");
    } else {
        // Multiple examples — show summary list
        output::render_list_with_token(
            cli,
            &matches,
            &["name", "description"],
            &["EXAMPLE", "DESCRIPTION"],
            "name",
            None,
        );
    }
}

pub(super) fn list_names() -> Vec<&'static str> {
    OUTPUT_EXAMPLES.iter().map(|(name, _)| *name).collect()
}

/// Expose example entries for cross-referencing by other context subcommands.
pub(super) const fn example_entries() -> &'static [(&'static str, &'static str)] {
    OUTPUT_EXAMPLES
}

const OUTPUT_EXAMPLES: &[(&str, &str)] = &[
    (
        "environment/update-staging-spark-compute",
        include_str!("data/examples/environment_release_compute.json"),
    ),
    (
        "environment/run-custom-live-pool",
        include_str!("data/examples/environment_run_custom_live_pool.json"),
    ),
    (
        "ontology/restore-version",
        include_str!("data/examples/ontology_restore_version.json"),
    ),
    (
        "microsoft-iq/retrieve",
        include_str!("data/examples/microsoft_iq_retrieve.json"),
    ),
    (
        "jobs/import",
        include_str!("data/examples/jobs_import.json"),
    ),
    (
        "dataflow/follow-upgrade",
        include_str!("data/examples/dataflow_follow_upgrade.json"),
    ),
    (
        "dataflow/plan-upgrade",
        include_str!("data/examples/dataflow_plan_upgrade.json"),
    ),
    (
        "admin/connection-hygiene",
        include_str!("data/examples/admin_connection_hygiene.json"),
    ),
    (
        "semantic-model/check-source",
        include_str!("data/examples/semantic_model_check_source.json"),
    ),
    (
        "semantic-model/refresh",
        include_str!("data/examples/semantic_model_refresh.json"),
    ),
    (
        "semantic-model/readiness",
        include_str!("data/examples/semantic_model_readiness.json"),
    ),
    (
        "environment/diagnostics",
        include_str!("data/examples/environment_diagnostics.json"),
    ),
    (
        "connection/diagnostics",
        include_str!("data/examples/connection_diagnostics.json"),
    ),
    (
        "workspace/diagnostics",
        include_str!("data/examples/workspace_diagnostics.json"),
    ),
    (
        "deployment-plan/validate",
        include_str!("data/examples/deployment_plan_validate.json"),
    ),
    (
        "environment/show-pool-activation",
        include_str!("data/examples/environment_pool_activation.json"),
    ),
    (
        "environment/get-publish-log",
        include_str!("data/examples/environment_publish_log.json"),
    ),
    (
        "reflex/query-activations",
        include_str!("data/examples/reflex_query_activations.json"),
    ),
    (
        "admin/get-active-policy-set",
        include_str!("data/examples/admin_get_active_policy_set.json"),
    ),
    (
        "cosmos-db-database/import",
        include_str!("data/examples/cosmos_db_database_import.json"),
    ),
    (
        "semantic-model/generate-dax",
        include_str!("data/examples/semantic_model_generate_dax.json"),
    ),
    (
        "azure-databricks-storage/external-location",
        include_str!("data/examples/azure_databricks_storage_external_location.json"),
    ),
    (
        "report/validate",
        include_str!("data/examples/report_validate.json"),
    ),
    (
        "lakehouse/list-tables",
        include_str!("data/examples/lakehouse_list_tables.json"),
    ),
    (
        "lakehouse/get-materialized-views-job-instance-lineage",
        include_str!("data/examples/lakehouse_materialized_views_lineage.json"),
    ),
    (
        "lakehouse/create-shortcut",
        include_str!("data/examples/lakehouse_create_shortcut.json"),
    ),
    (
        "workspace/get-inbound-external-data-shares-policy",
        include_str!("data/examples/workspace_get_inbound_external_data_shares_policy.json"),
    ),
    (
        "lakehouse/iceberg-table",
        include_str!("data/examples/lakehouse_iceberg_table.json"),
    ),
    (
        "lakehouse/iceberg-stats",
        include_str!("data/examples/lakehouse_iceberg_stats.json"),
    ),
    (
        "lakehouse/sync",
        include_str!("data/examples/lakehouse_sync.json"),
    ),
    (
        "workspace/list",
        include_str!("data/examples/workspace_list.json"),
    ),
    (
        "workspace/recover-item",
        include_str!("data/examples/workspace_recover_item.json"),
    ),
    ("item/list", include_str!("data/examples/item_list.json")),
    (
        "kql-dashboard/scaffold",
        include_str!("data/examples/kql_dashboard_scaffold.json"),
    ),
    (
        "lakehouse/iceberg-commit-table",
        include_str!("data/examples/lakehouse_iceberg_commit_table.json"),
    ),
    (
        "item/update-table-metadata",
        include_str!("data/examples/item_update_table_metadata.json"),
    ),
    (
        "item/get-endpoints",
        include_str!("data/examples/item_get_endpoints.json"),
    ),
    (
        "deploy/plan",
        include_str!("data/examples/deploy_plan.json"),
    ),
    (
        "deploy/apply",
        include_str!("data/examples/deploy_apply.json"),
    ),
    (
        "notebook/run",
        include_str!("data/examples/notebook_run.json"),
    ),
    (
        "data-agent/query",
        include_str!("data/examples/data_agent_query.json"),
    ),
    (
        "data-agent/evaluate",
        include_str!("data/examples/data_agent_evaluate.json"),
    ),
    (
        "data-agent/validate-fewshots",
        include_str!("data/examples/data_agent_validate_fewshots.json"),
    ),
    (
        "context/tenant",
        include_str!("data/examples/context_tenant.json"),
    ),
    (
        "context/tenant-summary",
        include_str!("data/examples/context_tenant_summary.json"),
    ),
    (
        "context/tenant-resolve",
        include_str!("data/examples/context_tenant_resolve.json"),
    ),
    (
        "context/persona",
        include_str!("data/examples/context_persona.json"),
    ),
    (
        "context/disambiguate",
        include_str!("data/examples/context_disambiguate.json"),
    ),
    (
        "context/item-capabilities",
        include_str!("data/examples/context_item_capabilities.json"),
    ),
    (
        "kql-database/list-entities",
        include_str!("data/examples/kql_database_list_entities.json"),
    ),
    (
        "kql-database/describe",
        include_str!("data/examples/kql_database_describe.json"),
    ),
    (
        "kql-database/sample",
        include_str!("data/examples/kql_database_sample.json"),
    ),
    (
        "kql-database/diagnostics",
        include_str!("data/examples/kql_database_diagnostics.json"),
    ),
    (
        "kql-database/deeplink",
        include_str!("data/examples/kql_database_deeplink.json"),
    ),
    (
        "kql-database/ingest",
        include_str!("data/examples/kql_database_ingest.json"),
    ),
    (
        "eventstream/validate",
        include_str!("data/examples/eventstream_validate.json"),
    ),
    (
        "eventstream/list-components",
        include_str!("data/examples/eventstream_list_components.json"),
    ),
    (
        "eventstream/get-source-connection",
        include_str!("data/examples/eventstream_get_source_connection.json"),
    ),
    (
        "eventstream/get-destination-connection",
        include_str!("data/examples/eventstream_get_destination_connection.json"),
    ),
    (
        "eventstream/get-source",
        include_str!("data/examples/eventstream_get_reference_lakehouse_source.json"),
    ),
    (
        "reflex/create-trigger",
        include_str!("data/examples/reflex_create_trigger.json"),
    ),
    (
        "ontology/import",
        include_str!("data/examples/ontology_import.json"),
    ),
    (
        "ontology/mcp-url",
        include_str!("data/examples/ontology_mcp_url.json"),
    ),
    (
        "ontology/bind",
        include_str!("data/examples/ontology_bind.json"),
    ),
    (
        "ontology/export",
        include_str!("data/examples/ontology_export.json"),
    ),
    (
        "warehouse/query",
        include_str!("data/examples/warehouse_query.json"),
    ),
    (
        "warehouse/get-definition",
        include_str!("data/examples/warehouse_get_definition.json"),
    ),
    (
        "warehouse/mcp-url",
        include_str!("data/examples/warehouse_mcp_url.json"),
    ),
    (
        "warehouse/list-tables",
        include_str!("data/examples/warehouse_list_tables.json"),
    ),
    (
        "warehouse/copy-into",
        include_str!("data/examples/warehouse_copy_into.json"),
    ),
    (
        "warehouse/get-sql-pools-config",
        include_str!("data/examples/warehouse_get_sql_pools_config.json"),
    ),
    (
        "semantic-model/query",
        include_str!("data/examples/semantic_model_query.json"),
    ),
    (
        "semantic-model/list-tables",
        include_str!("data/examples/semantic_model_list_tables.json"),
    ),
    (
        "sql-database/import",
        include_str!("data/examples/sql_database_import.json"),
    ),
    (
        "sql-endpoint/refresh-metadata",
        include_str!("data/examples/sql_endpoint_refresh_metadata.json"),
    ),
    (
        "data-pipeline/run",
        include_str!("data/examples/data_pipeline_run.json"),
    ),
    ("spark/run", include_str!("data/examples/spark_run.json")),
    ("git/status", include_str!("data/examples/git_status.json")),
    (
        "environment/get-staging-spark-settings",
        include_str!("data/examples/environment_spark_compute.json"),
    ),
    ("rest/call", include_str!("data/examples/rest_call.json")),
    (
        "capacity/list-skus",
        include_str!("data/examples/capacity_list_skus.json"),
    ),
    (
        "capacity/list-actor-auto-detection-rules",
        include_str!("data/examples/capacity_actor_auto_detection_rules.json"),
    ),
    (
        "admin/list-workspaces",
        include_str!("data/examples/admin_list_workspaces.json"),
    ),
    (
        "admin/list-network-policies",
        include_str!("data/examples/admin_list_network_policies.json"),
    ),
    (
        "lakehouse/query-materialized-view-execution-details",
        include_str!("data/examples/lakehouse_mlv_execution_details.json"),
    ),
    (
        "managed-identity/list-bindings",
        include_str!("data/examples/managed_identity_bindings.json"),
    ),
    (
        "warehouse/get-settings",
        include_str!("data/examples/warehouse_settings.json"),
    ),
    (
        "job-scheduler/run-on-demand",
        include_str!("data/examples/job_scheduler_run.json"),
    ),
    (
        "connection/create",
        include_str!("data/examples/connection_create.json"),
    ),
    (
        "connection/find-stale",
        include_str!("data/examples/connection_find_stale.json"),
    ),
    (
        "workspace/create-folder",
        include_str!("data/examples/workspace_folders.json"),
    ),
    (
        "dataflow/execute-query",
        include_str!("data/examples/dataflow_execute_query.json"),
    ),
    (
        "onelake-security/get-principal-access",
        include_str!("data/examples/onelake_security_principal_access.json"),
    ),
    (
        "catalog/search",
        include_str!("data/examples/catalog_search_object.json"),
    ),
    (
        "workspace/create",
        include_str!("data/examples/workspace_create.json"),
    ),
    (
        "workspace/show",
        include_str!("data/examples/workspace_show.json"),
    ),
    (
        "lakehouse/create",
        include_str!("data/examples/lakehouse_create.json"),
    ),
    (
        "lakehouse/upload",
        include_str!("data/examples/lakehouse_upload.json"),
    ),
    (
        "lakehouse/load-table",
        include_str!("data/examples/lakehouse_load_table.json"),
    ),
    (
        "lakehouse/list-files",
        include_str!("data/examples/lakehouse_list_files.json"),
    ),
    (
        "notebook/create",
        include_str!("data/examples/notebook_create.json"),
    ),
    (
        "notebook/get-definition",
        include_str!("data/examples/notebook_get_definition.json"),
    ),
    (
        "sql-database/query",
        include_str!("data/examples/sql_database_query.json"),
    ),
    (
        "sql-database/get-compute-settings",
        include_str!("data/examples/sql_database_compute_settings.json"),
    ),
    (
        "data-agent/add-datasource",
        include_str!("data/examples/data_agent_add_datasource.json"),
    ),
    (
        "data-agent/ground-ontology",
        include_str!("data/examples/data_agent_ground_ontology.json"),
    ),
    (
        "data-agent/list-datasources",
        include_str!("data/examples/data_agent_list_datasources.json"),
    ),
    (
        "data-agent/download-topic",
        include_str!("data/examples/data_agent_download_topic.json"),
    ),
    (
        "data-agent/update-config",
        include_str!("data/examples/data_agent_update_config.json"),
    ),
    (
        "connection/list",
        include_str!("data/examples/connection_list.json"),
    ),
    ("git/commit", include_str!("data/examples/git_commit.json")),
    (
        "workspace/get-onelake-settings",
        include_str!("data/examples/workspace_onelake_settings.json"),
    ),
    (
        "capacity/list",
        include_str!("data/examples/capacity_list.json"),
    ),
    (
        "capacity/get-surge-protection",
        include_str!("data/examples/capacity_surge_protection.json"),
    ),
    (
        "dataflow/list-upgrade-readiness",
        include_str!("data/examples/dataflow_list_upgrade_readiness.json"),
    ),
    (
        "dataflow/upgrade-gen1",
        include_str!("data/examples/dataflow_upgrade_gen1.json"),
    ),
    (
        "profile/list",
        include_str!("data/examples/profile_list.json"),
    ),
    (
        "item/exists",
        include_str!("data/examples/item_exists.json"),
    ),
    (
        "item/inspect",
        include_str!("data/examples/item_inspect.json"),
    ),
    (
        "deploy/export",
        include_str!("data/examples/deploy_export.json"),
    ),
    (
        "deploy/validate",
        include_str!("data/examples/deploy_validate.json"),
    ),
    (
        "semantic-model/create",
        include_str!("data/examples/semantic_model_create.json"),
    ),
    (
        "kql-database/query",
        include_str!("data/examples/kql_database_query.json"),
    ),
    (
        "eventhouse/query",
        include_str!("data/examples/eventhouse_query.json"),
    ),
    (
        "eventhouse/mcp-url",
        include_str!("data/examples/eventhouse_mcp_url.json"),
    ),
    (
        "eventstream/get-topology",
        include_str!("data/examples/eventstream_get_topology.json"),
    ),
    (
        "lakehouse/create-execution-definition",
        include_str!("data/examples/lakehouse_execution_definition.json"),
    ),
    (
        "variable-library/list-value-sets",
        include_str!("data/examples/variable_library_list_value_sets.json"),
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capacity_resource_id_example_query_matches_the_payload() {
        let example: Value =
            serde_json::from_str(find_entry(OUTPUT_EXAMPLES, "capacity/list").unwrap()).unwrap();
        let entry = example["query_examples"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["query"].as_str().unwrap().contains("azureResourceId"))
            .expect("capacity example must teach ARM resource ID projection");
        let query = entry["query"].as_str().unwrap();
        assert!(output::validate_query(query).is_none());
        assert_eq!(
            output::apply_query(&example["response"]["data"], query),
            example["response"]["data"][0]["azureResourceId"]
        );
        assert!(example["response"]["data"][0]["azureResourceId"].is_string());
    }

    #[test]
    fn onelake_tracking_example_queries_preserve_boolean_values() {
        let example: Value = serde_json::from_str(
            find_entry(OUTPUT_EXAMPLES, "workspace/getonelakesettings").unwrap(),
        )
        .unwrap();
        assert_eq!(
            example["response"]["data"]["lifecycle"]["accessTimeTracking"],
            true
        );
        let query = example["query_examples"][0]["query"].as_str().unwrap();
        assert!(output::validate_query(query).is_none());
        for enabled in [true, false] {
            let mut data = example["response"]["data"].clone();
            data["lifecycle"]["accessTimeTracking"] = json!(enabled);
            assert_eq!(output::apply_query(&data, query), json!(enabled));
        }
    }

    #[test]
    fn pool_activation_queries_match_the_example_payload() {
        let example: Value = serde_json::from_str(
            find_entry(OUTPUT_EXAMPLES, "environment/showpoolactivation").unwrap(),
        )
        .unwrap();
        let queries = example["query_examples"].as_array().unwrap();
        assert_eq!(queries.len(), 2);
        for (entry, expected) in queries.iter().zip([json!(2), json!("2.0")]) {
            let query = entry["query"].as_str().unwrap();
            assert!(output::validate_query(query).is_none(), "{query}");
            assert_eq!(
                output::apply_query(&example["response"]["data"], query),
                expected,
                "{query}"
            );
        }
    }
}
