use anyhow::Result;
use serde_json::Value;

use crate::cli::Cli;
use crate::client::FabricClient;
use crate::errors::{ErrorCode, FabioError, enrich_forbidden};
use crate::output;

use super::OutboundIpFirewallRuleType;
use super::read_json_body;

pub(super) async fn get_network_policy(
    cli: &Cli,
    client: &FabricClient,
    workspace: &str,
) -> Result<()> {
    let data = client
        .get(&format!(
            "/workspaces/{workspace}/networking/communicationPolicy"
        ))
        .await
        .map_err(|e| enrich_forbidden(e, "workspace get-network-policy", "Admin"))?;
    output::render_object(cli, &data, "workspaceId");
    Ok(())
}

pub(super) async fn set_network_policy(
    cli: &Cli,
    client: &FabricClient,
    workspace: &str,
    file: Option<&str>,
    content: Option<&str>,
) -> Result<()> {
    let raw = match (file, content) {
        (Some(path), _) => std::fs::read_to_string(path)
            .map_err(|e| anyhow::anyhow!("Failed to read file '{path}': {e}"))?,
        (_, Some(c)) => c.to_string(),
        (None, None) => {
            return Err(FabioError::with_hint(
                ErrorCode::InvalidInput,
                "Either --file or --content must be provided".to_string(),
                "Example: fabio workspace set-network-policy --workspace <WS> --file policy.json"
                    .to_string(),
            )
            .into());
        }
    };

    let body: Value =
        serde_json::from_str(&raw).map_err(|e| anyhow::anyhow!("Invalid JSON: {e}"))?;

    if output::dry_run_guard(cli, "workspace set-network-policy", &body) {
        return Ok(());
    }

    let data = client
        .put(
            &format!("/workspaces/{workspace}/networking/communicationPolicy"),
            &body,
        )
        .await
        .map_err(|e| enrich_forbidden(e, "workspace set-network-policy", "Admin"))?;
    output::render_object(cli, &data, "workspaceId");
    Ok(())
}

pub(super) async fn get_firewall_rules(
    cli: &Cli,
    client: &FabricClient,
    workspace: &str,
) -> Result<()> {
    let data = client
        .get(&format!(
            "/workspaces/{workspace}/networking/communicationPolicy/inbound/firewall"
        ))
        .await
        .map_err(|e| enrich_forbidden(e, "workspace get-firewall-rules", "Viewer"))?;
    output::render_object(cli, &data, "workspaceId");
    Ok(())
}

pub(super) async fn set_firewall_rules(
    cli: &Cli,
    client: &FabricClient,
    workspace: &str,
    file: Option<&str>,
    content: Option<&str>,
) -> Result<()> {
    let body = read_json_body(file, content, "workspace set-firewall-rules")?;

    if output::dry_run_guard(cli, "workspace set-firewall-rules", &body) {
        return Ok(());
    }

    let data = client
        .put(
            &format!("/workspaces/{workspace}/networking/communicationPolicy/inbound/firewall"),
            &body,
        )
        .await
        .map_err(|e| enrich_forbidden(e, "workspace set-firewall-rules", "Admin"))?;
    output::render_object(cli, &data, "workspaceId");
    Ok(())
}

const OUTBOUND_IP_FIREWALL_RULES_PATH: &str =
    "networking/communicationPolicy/outbound/ipFirewallRules";

pub(super) async fn list_outbound_ip_firewall_rules(
    cli: &Cli,
    client: &FabricClient,
    workspace: &str,
    include_status: bool,
) -> Result<()> {
    let suffix = if include_status {
        "?include=Status"
    } else {
        ""
    };
    let response = client
        .get_list(
            &format!("/workspaces/{workspace}/{OUTBOUND_IP_FIREWALL_RULES_PATH}{suffix}"),
            "value",
            cli.all,
            cli.continuation_token.as_deref(),
        )
        .await
        .map_err(|e| enrich_forbidden(e, "workspace list-outbound-ip-firewall-rules", "Viewer"))?;
    output::render_list_with_token(
        cli,
        &response.items,
        &[
            "id",
            "type",
            "host",
            "ports",
            "status",
            "enforcementErrorCode",
        ],
        &["ID", "TYPE", "HOST", "PORTS", "STATUS", "ERROR CODE"],
        "id",
        response.continuation_token.as_deref(),
    );
    Ok(())
}

pub(super) async fn show_outbound_ip_firewall_rule(
    cli: &Cli,
    client: &FabricClient,
    workspace: &str,
    rule_id: &str,
    include_status: bool,
) -> Result<()> {
    crate::client::validate_uuid(rule_id, "--rule-id")?;
    let suffix = if include_status {
        "?include=Status"
    } else {
        ""
    };
    let data = client
        .get(&format!(
            "/workspaces/{workspace}/{OUTBOUND_IP_FIREWALL_RULES_PATH}/{rule_id}{suffix}"
        ))
        .await
        .map_err(|e| enrich_forbidden(e, "workspace show-outbound-ip-firewall-rule", "Viewer"))?;
    output::render_object(cli, &data, "id");
    Ok(())
}

pub(super) async fn create_outbound_ip_firewall_rule(
    cli: &Cli,
    client: &FabricClient,
    workspace: &str,
    rule_type: OutboundIpFirewallRuleType,
    host: &str,
    ports: &str,
) -> Result<()> {
    let body = serde_json::json!({
        "type": rule_type.as_str(),
        "host": host,
        "ports": ports,
    });
    if output::dry_run_guard(cli, "workspace create-outbound-ip-firewall-rule", &body) {
        return Ok(());
    }
    let data = client
        .post(
            &format!("/workspaces/{workspace}/{OUTBOUND_IP_FIREWALL_RULES_PATH}"),
            &body,
            false,
        )
        .await
        .map_err(|e| enrich_forbidden(e, "workspace create-outbound-ip-firewall-rule", "Admin"))?;
    output::render_object(cli, &data, "id");
    Ok(())
}

pub(super) async fn bulk_create_outbound_ip_firewall_rules(
    cli: &Cli,
    client: &FabricClient,
    workspace: &str,
    file: Option<&str>,
    content: Option<&str>,
) -> Result<()> {
    let body = read_json_body(
        file,
        content,
        "workspace bulk-create-outbound-ip-firewall-rules",
    )?;
    let rules = body
        .get("rules")
        .and_then(Value::as_array)
        .filter(|rules| !rules.is_empty())
        .ok_or_else(|| {
            FabioError::with_hint(
                ErrorCode::InvalidInput,
                "The request must contain a non-empty rules array".to_string(),
                r#"Example: --content '{"rules":[{"type":"Fqdn","host":"db.example.com","ports":"1433"}]}'"#.to_string(),
            )
        })?;
    if rules.iter().any(|rule| {
        !rule.get("type").is_some_and(Value::is_string)
            || !rule.get("host").is_some_and(Value::is_string)
            || !rule.get("ports").is_some_and(Value::is_string)
    }) {
        return Err(FabioError::new(
            ErrorCode::InvalidInput,
            "Every rule must contain string fields: type, host, and ports",
        )
        .into());
    }
    if output::dry_run_guard(
        cli,
        "workspace bulk-create-outbound-ip-firewall-rules",
        &body,
    ) {
        return Ok(());
    }
    let data = client
        .post(
            &format!("/workspaces/{workspace}/{OUTBOUND_IP_FIREWALL_RULES_PATH}/bulkCreate"),
            &body,
            false,
        )
        .await
        .map_err(|e| {
            enrich_forbidden(
                e,
                "workspace bulk-create-outbound-ip-firewall-rules",
                "Admin",
            )
        })?;
    let items = data
        .get("value")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    output::render_list(
        cli,
        &items,
        &["id", "type", "host", "ports", "status"],
        &["ID", "TYPE", "HOST", "PORTS", "STATUS"],
        "id",
    );
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn update_outbound_ip_firewall_rule(
    cli: &Cli,
    client: &FabricClient,
    workspace: &str,
    rule_id: &str,
    rule_type: Option<OutboundIpFirewallRuleType>,
    host: Option<&str>,
    ports: Option<&str>,
) -> Result<()> {
    crate::client::validate_uuid(rule_id, "--rule-id")?;
    let body = outbound_ip_firewall_update_body(rule_type, host, ports)?;
    if output::dry_run_guard(cli, "workspace update-outbound-ip-firewall-rule", &body) {
        return Ok(());
    }
    let data = client
        .patch(
            &format!("/workspaces/{workspace}/{OUTBOUND_IP_FIREWALL_RULES_PATH}/{rule_id}"),
            &body,
        )
        .await
        .map_err(|e| enrich_forbidden(e, "workspace update-outbound-ip-firewall-rule", "Admin"))?;
    output::render_object(cli, &data, "id");
    Ok(())
}

fn outbound_ip_firewall_update_body(
    rule_type: Option<OutboundIpFirewallRuleType>,
    host: Option<&str>,
    ports: Option<&str>,
) -> Result<Value> {
    if host.is_none() && ports.is_none() {
        return Err(FabioError::with_hint(
            ErrorCode::InvalidInput,
            "At least one of --host or --ports must be provided".to_string(),
            "When --host is supplied, also provide --type Fqdn|Ipv4".to_string(),
        )
        .into());
    }
    if host.is_some() && rule_type.is_none() {
        return Err(FabioError::with_hint(
            ErrorCode::InvalidInput,
            "--type is required when --host is supplied".to_string(),
            "Provide --type Fqdn or --type Ipv4".to_string(),
        )
        .into());
    }
    let mut body = serde_json::json!({});
    if let Some(value) = rule_type {
        body["type"] = Value::from(value.as_str());
    }
    if let Some(value) = host {
        body["host"] = Value::from(value);
    }
    if let Some(value) = ports {
        body["ports"] = Value::from(value);
    }
    Ok(body)
}

pub(super) async fn delete_outbound_ip_firewall_rule(
    cli: &Cli,
    client: &FabricClient,
    workspace: &str,
    rule_id: &str,
) -> Result<()> {
    crate::client::validate_uuid(workspace, "--workspace")?;
    crate::client::validate_uuid(rule_id, "--rule-id")?;
    if output::dry_run_guard(
        cli,
        "workspace delete-outbound-ip-firewall-rule",
        &serde_json::json!({ "workspace": workspace, "ruleId": rule_id }),
    ) {
        return Ok(());
    }
    client
        .delete(&format!(
            "/workspaces/{workspace}/{OUTBOUND_IP_FIREWALL_RULES_PATH}/{rule_id}"
        ))
        .await
        .map_err(|e| enrich_forbidden(e, "workspace delete-outbound-ip-firewall-rule", "Admin"))?;
    output::render_object(
        cli,
        &serde_json::json!({ "status": "deleted", "id": rule_id }),
        "status",
    );
    Ok(())
}

pub(super) async fn get_git_outbound_policy(
    cli: &Cli,
    client: &FabricClient,
    workspace: &str,
) -> Result<()> {
    let data = client
        .get(&format!(
            "/workspaces/{workspace}/networking/communicationPolicy/outbound/git"
        ))
        .await
        .map_err(|e| enrich_forbidden(e, "workspace get-git-outbound-policy", "Viewer"))?;
    output::render_object(cli, &data, "workspaceId");
    Ok(())
}

pub(super) async fn set_git_outbound_policy(
    cli: &Cli,
    client: &FabricClient,
    workspace: &str,
    file: Option<&str>,
    content: Option<&str>,
) -> Result<()> {
    let body = read_json_body(file, content, "workspace set-git-outbound-policy")?;

    if output::dry_run_guard(cli, "workspace set-git-outbound-policy", &body) {
        return Ok(());
    }

    let data = client
        .put(
            &format!("/workspaces/{workspace}/networking/communicationPolicy/outbound/git"),
            &body,
        )
        .await
        .map_err(|e| enrich_forbidden(e, "workspace set-git-outbound-policy", "Admin"))?;
    output::render_object(cli, &data, "workspaceId");
    Ok(())
}

pub(super) async fn get_inbound_azure_resource_rules(
    cli: &Cli,
    client: &FabricClient,
    workspace: &str,
) -> Result<()> {
    let data = client
        .get(&format!(
            "/workspaces/{workspace}/networking/communicationPolicy/inbound/azureResourceInstances"
        ))
        .await
        .map_err(|e| enrich_forbidden(e, "workspace get-inbound-azure-resource-rules", "Viewer"))?;
    output::render_object(cli, &data, "workspaceId");
    Ok(())
}

pub(super) async fn set_inbound_azure_resource_rules(
    cli: &Cli,
    client: &FabricClient,
    workspace: &str,
    file: Option<&str>,
    content: Option<&str>,
) -> Result<()> {
    let body = read_json_body(file, content, "workspace set-inbound-azure-resource-rules")?;

    if output::dry_run_guard(cli, "workspace set-inbound-azure-resource-rules", &body) {
        return Ok(());
    }

    let data = client
        .put(
            &format!(
                "/workspaces/{workspace}/networking/communicationPolicy/inbound/azureResourceInstances"
            ),
            &body,
        )
        .await
        .map_err(|e| {
            enrich_forbidden(e, "workspace set-inbound-azure-resource-rules", "Admin")
        })?;
    output::render_object(cli, &data, "workspaceId");
    Ok(())
}

pub(super) async fn get_outbound_cloud_connection_rules(
    cli: &Cli,
    client: &FabricClient,
    workspace: &str,
) -> Result<()> {
    let data = client
        .get(&format!(
            "/workspaces/{workspace}/networking/communicationPolicy/outbound/cloudConnections"
        ))
        .await
        .map_err(|e| {
            enrich_forbidden(e, "workspace get-outbound-cloud-connection-rules", "Viewer")
        })?;
    output::render_object(cli, &data, "workspaceId");
    Ok(())
}

pub(super) async fn set_outbound_cloud_connection_rules(
    cli: &Cli,
    client: &FabricClient,
    workspace: &str,
    file: Option<&str>,
    content: Option<&str>,
) -> Result<()> {
    let body = read_json_body(
        file,
        content,
        "workspace set-outbound-cloud-connection-rules",
    )?;

    if output::dry_run_guard(cli, "workspace set-outbound-cloud-connection-rules", &body) {
        return Ok(());
    }

    let data = client
        .put(
            &format!(
                "/workspaces/{workspace}/networking/communicationPolicy/outbound/cloudConnections"
            ),
            &body,
        )
        .await
        .map_err(|e| {
            enrich_forbidden(e, "workspace set-outbound-cloud-connection-rules", "Admin")
        })?;
    output::render_object(cli, &data, "workspaceId");
    Ok(())
}

/// Get the inbound External Data Shares bypass policy for a workspace.
/// Returns `defaultAction` (Allow/Deny) plus an `etag` field (from the response
/// `ETag` header) that can be passed to `set-inbound-external-data-shares-policy --if-match`.
pub(super) async fn get_inbound_external_data_shares_policy(
    cli: &Cli,
    client: &FabricClient,
    workspace: &str,
) -> Result<()> {
    let data = client
        .get_with_etag(&format!(
            "/workspaces/{workspace}/networking/communicationPolicy/inbound/externalDataShares"
        ))
        .await
        .map_err(|e| {
            enrich_forbidden(
                e,
                "workspace get-inbound-external-data-shares-policy",
                "Viewer",
            )
        })?;
    output::render_object(cli, &data, "defaultAction");
    Ok(())
}

/// Set the inbound External Data Shares bypass policy for a workspace (preview API).
/// Requires *admin* workspace role. Supports optimistic concurrency via `--if-match`.
pub(super) async fn set_inbound_external_data_shares_policy(
    cli: &Cli,
    client: &FabricClient,
    workspace: &str,
    default_action: &str,
    if_match: Option<&str>,
) -> Result<()> {
    let body = serde_json::json!({ "defaultAction": default_action });

    // Include the If-Match header in dry-run details so the preview fully describes the
    // planned request — conditional vs unconditional execution is material to this mutation.
    let dry_run_details = if_match.map_or_else(
        || body.clone(),
        |etag| serde_json::json!({ "defaultAction": default_action, "If-Match": etag }),
    );
    if output::dry_run_guard(
        cli,
        "workspace set-inbound-external-data-shares-policy",
        &dry_run_details,
    ) {
        return Ok(());
    }

    let data = client
        .put_with_if_match(
            &format!(
                "/workspaces/{workspace}/networking/communicationPolicy/inbound/externalDataShares"
            ),
            &body,
            if_match,
        )
        .await
        .map_err(|e| {
            enrich_forbidden(
                e,
                "workspace set-inbound-external-data-shares-policy",
                "Admin",
            )
        })?;
    output::render_object(cli, &data, "etag");
    Ok(())
}

pub(super) async fn get_outbound_gateway_rules(
    cli: &Cli,
    client: &FabricClient,
    workspace: &str,
) -> Result<()> {
    let data = client
        .get(&format!(
            "/workspaces/{workspace}/networking/communicationPolicy/outbound/gateways"
        ))
        .await
        .map_err(|e| enrich_forbidden(e, "workspace get-outbound-gateway-rules", "Viewer"))?;
    output::render_object(cli, &data, "workspaceId");
    Ok(())
}

pub(super) async fn set_outbound_gateway_rules(
    cli: &Cli,
    client: &FabricClient,
    workspace: &str,
    file: Option<&str>,
    content: Option<&str>,
) -> Result<()> {
    let body = read_json_body(file, content, "workspace set-outbound-gateway-rules")?;

    if output::dry_run_guard(cli, "workspace set-outbound-gateway-rules", &body) {
        return Ok(());
    }

    let data = client
        .put(
            &format!("/workspaces/{workspace}/networking/communicationPolicy/outbound/gateways"),
            &body,
        )
        .await
        .map_err(|e| enrich_forbidden(e, "workspace set-outbound-gateway-rules", "Admin"))?;
    output::render_object(cli, &data, "workspaceId");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn firewall_rule_type_preserves_wire_casing() {
        assert_eq!(OutboundIpFirewallRuleType::Fqdn.as_str(), "Fqdn");
        assert_eq!(OutboundIpFirewallRuleType::Ipv4.as_str(), "Ipv4");
    }

    #[test]
    fn firewall_rule_update_preserves_partial_fields() {
        assert_eq!(
            outbound_ip_firewall_update_body(None, None, Some("443")).unwrap(),
            serde_json::json!({"ports": "443"})
        );
        assert_eq!(
            outbound_ip_firewall_update_body(
                Some(OutboundIpFirewallRuleType::Fqdn),
                Some("db.example.com"),
                None
            )
            .unwrap(),
            serde_json::json!({"type": "Fqdn", "host": "db.example.com"})
        );
        assert!(outbound_ip_firewall_update_body(None, Some("db.example.com"), None).is_err());
        assert!(outbound_ip_firewall_update_body(None, None, None).is_err());
    }
}
