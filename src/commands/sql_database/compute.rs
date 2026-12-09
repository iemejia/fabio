use anyhow::Result;
use serde_json::{Value, json};

use crate::cli::Cli;
use crate::client::{FabricClient, validate_uuid};
use crate::errors::enrich_forbidden;
use crate::output;

fn resize_body(max_vcores: i32) -> Value {
    json!({ "maxVCores": max_vcores })
}

pub(super) async fn get_compute_settings(
    cli: &Cli,
    client: &FabricClient,
    workspace: &str,
    id: &str,
) -> Result<()> {
    validate_uuid(workspace, "--workspace")?;
    validate_uuid(id, "--id")?;
    let data = client
        .get(&format!(
            "/workspaces/{workspace}/sqlDatabases/{id}/settings/compute"
        ))
        .await
        .map_err(|error| enrich_forbidden(error, "sql-database get-compute-settings", "Reader"))?;
    output::render_object(cli, &data, "maxVCores");
    Ok(())
}

pub(super) async fn resize_compute(
    cli: &Cli,
    client: &FabricClient,
    workspace: &str,
    id: &str,
    max_vcores: i32,
) -> Result<()> {
    validate_uuid(workspace, "--workspace")?;
    validate_uuid(id, "--id")?;
    let body = resize_body(max_vcores);
    if output::dry_run_guard(cli, "sql-database resize-compute", &body) {
        return Ok(());
    }

    let data = client
        .post_completed(
            &format!("/workspaces/{workspace}/sqlDatabases/{id}/settings/compute/resize"),
            &body,
        )
        .await
        .map_err(|error| enrich_forbidden(error, "sql-database resize-compute", "Contributor"))?;

    if data.is_null() || data.as_object().is_some_and(serde_json::Map::is_empty) {
        output::render_object(
            cli,
            &json!({
                "id": id,
                "maxVCores": max_vcores,
                "status": "compute_resized"
            }),
            "status",
        );
    } else {
        output::render_object(cli, &data, "status");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_body_matches_contract() {
        assert_eq!(resize_body(32), json!({"maxVCores": 32}));
    }
}
