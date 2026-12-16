use anyhow::Result;

use crate::cli::Cli;
use crate::client::FabricClient;
use crate::errors::enrich_forbidden;
use crate::output;

use super::WarehouseConnectionMode;

pub(super) async fn get(cli: &Cli, client: &FabricClient, workspace: &str) -> Result<()> {
    let data = client
        .get(&format!("/workspaces/{workspace}/warehouses/settings"))
        .await
        .map_err(|e| enrich_forbidden(e, "warehouse get-settings", "Viewer"))?;
    output::render_object(cli, &data, "connectionMode");
    Ok(())
}

pub(super) async fn set_connection_mode(
    cli: &Cli,
    client: &FabricClient,
    workspace: &str,
    connection_mode: WarehouseConnectionMode,
) -> Result<()> {
    let body = serde_json::json!({ "connectionMode": connection_mode.as_str() });
    if output::dry_run_guard(cli, "warehouse set-connection-mode", &body) {
        return Ok(());
    }
    let data = client
        .post(
            &format!("/workspaces/{workspace}/warehouses/settings/setConnectionMode"),
            &body,
            false,
        )
        .await
        .map_err(|e| enrich_forbidden(e, "warehouse set-connection-mode", "Admin"))?;
    if data.is_null() || data.as_object().is_some_and(serde_json::Map::is_empty) {
        output::render_object(
            cli,
            &serde_json::json!({
                "status": "updated",
                "connectionMode": connection_mode.as_str(),
            }),
            "status",
        );
    } else {
        output::render_object(cli, &data, "connectionMode");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connection_modes_use_pascal_case_on_the_wire() {
        assert_eq!(WarehouseConnectionMode::Proxy.as_str(), "Proxy");
        assert_eq!(WarehouseConnectionMode::Direct.as_str(), "Direct");
    }
}
