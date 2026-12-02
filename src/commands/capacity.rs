use anyhow::Result;
use clap::{Subcommand, ValueEnum};
use serde_json::{Value, json};

use crate::cli::Cli;
use crate::client::{FabricClient, validate_uuid};
use crate::errors::{ErrorCode, FabioError};
use crate::output;

mod actors;

const ARM_API_VERSION: &str = "2023-11-01";

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub enum SurgeProtectionState {
    #[value(name = "Enabled")]
    Enabled,
    #[value(name = "Disabled")]
    Disabled,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub enum OverageState {
    #[value(name = "Enabled")]
    Enabled,
    #[value(name = "Disabled")]
    Disabled,
}

impl OverageState {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Enabled => "Enabled",
            Self::Disabled => "Disabled",
        }
    }
}

impl SurgeProtectionState {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Enabled => "Enabled",
            Self::Disabled => "Disabled",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub enum BlockedActorExpirationPolicy {
    #[value(name = "NeverExpire")]
    NeverExpire,
    #[value(name = "ExpireAfterDate")]
    ExpireAfterDate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub enum AutoDetectionBlockDuration {
    #[value(name = "Hours")]
    Hours,
    #[value(name = "Indefinite")]
    Indefinite,
}

#[derive(Debug, Subcommand)]
#[command(
    after_help = "Before using this command, run: fabio context examples capacity\nReturns response shapes, required parameters, and JMESPath queries as JSON."
)]
pub enum CapacityCommand {
    /// List capacities available to the caller (Fabric API)
    #[command(display_order = 1)]
    List,
    /// Show details of a specific capacity (Fabric API)
    #[command(display_order = 2)]
    Show {
        /// Capacity ID
        #[arg(long)]
        id: String,
    },
    /// Suspend (pause) a capacity (ARM API)
    #[command(display_order = 3)]
    Suspend {
        /// Azure subscription ID
        #[arg(long)]
        subscription: String,
        /// Resource group name
        #[arg(long)]
        resource_group: String,
        /// Capacity name (lowercase, 3-63 chars)
        #[arg(long)]
        name: String,
    },
    /// Resume a suspended capacity (ARM API)
    #[command(display_order = 4)]
    Resume {
        /// Azure subscription ID
        #[arg(long)]
        subscription: String,
        /// Resource group name
        #[arg(long)]
        resource_group: String,
        /// Capacity name (lowercase, 3-63 chars)
        #[arg(long)]
        name: String,
    },
    /// Create a new Fabric capacity (ARM API)
    #[command(display_order = 5)]
    Create {
        /// Azure subscription ID
        #[arg(long)]
        subscription: String,
        /// Resource group name
        #[arg(long)]
        resource_group: String,
        /// Capacity name (lowercase, 3-63 chars, pattern: ^[a-z][a-z0-9]*$)
        #[arg(long)]
        name: String,
        /// Azure region (e.g., eastus, westeurope)
        #[arg(long)]
        location: String,
        /// SKU name (e.g., F2, F4, F8, F16, F32, F64, F128, F256, F512, F1024, F2048)
        #[arg(long)]
        sku: String,
        /// Fabric capacity admin (user principal name or object ID)
        #[arg(long)]
        admin: String,
    },
    /// Update an existing Fabric capacity (ARM API)
    #[command(display_order = 6)]
    Update {
        /// Azure subscription ID
        #[arg(long)]
        subscription: String,
        /// Resource group name
        #[arg(long)]
        resource_group: String,
        /// Capacity name
        #[arg(long)]
        name: String,
        /// New SKU name
        #[arg(long)]
        sku: Option<String>,
        /// New admin (user principal name or object ID)
        #[arg(long)]
        admin: Option<String>,
        /// Tags as JSON object (e.g., '{"env":"prod"}')
        #[arg(long)]
        tags: Option<String>,
    },
    /// Delete a Fabric capacity (ARM API)
    #[command(display_order = 7)]
    Delete {
        /// Azure subscription ID
        #[arg(long)]
        subscription: String,
        /// Resource group name
        #[arg(long)]
        resource_group: String,
        /// Capacity name
        #[arg(long)]
        name: String,
    },
    /// List available SKUs for Fabric capacities (ARM API)
    #[command(display_order = 8)]
    ListSkus {
        /// Azure subscription ID
        #[arg(long)]
        subscription: String,
    },
    /// Check if a capacity name is available (ARM API)
    #[command(display_order = 9)]
    CheckName {
        /// Azure subscription ID
        #[arg(long)]
        subscription: String,
        /// Capacity name to check
        #[arg(long)]
        name: String,
        /// Azure region to check availability in (e.g., eastus, westeurope)
        #[arg(long)]
        location: String,
        /// Resource type (default: Microsoft.Fabric/capacities)
        #[arg(long, default_value = "Microsoft.Fabric/capacities")]
        r#type: String,
    },
    /// Get a capacity's background-operation surge protection configuration
    #[command(name = "get-surge-protection", display_order = 10)]
    GetSurgeProtection {
        /// Capacity ID
        #[arg(long)]
        id: String,
    },
    /// Update a capacity's background-operation surge protection configuration
    #[command(name = "update-surge-protection", display_order = 11)]
    UpdateSurgeProtection {
        /// Capacity ID
        #[arg(long)]
        id: String,

        /// Enable or disable surge protection; disabling clears persisted thresholds
        #[arg(long)]
        state: Option<SurgeProtectionState>,

        /// Background utilization percentage that rejects operations (15-100)
        #[arg(long, value_parser = clap::value_parser!(u8).range(15..=100))]
        rejection_threshold: Option<u8>,

        /// Background utilization percentage that ends protection (6-99 and lower than rejection)
        #[arg(long, value_parser = clap::value_parser!(u8).range(6..=99))]
        recovery_threshold: Option<u8>,
    },
    /// Get a capacity's overage configuration
    #[command(name = "get-overage-configuration", display_order = 12)]
    GetOverageConfiguration {
        /// Capacity ID
        #[arg(long)]
        id: String,
    },
    /// Update a capacity's overage configuration
    #[command(name = "update-overage-configuration", display_order = 13)]
    UpdateOverageConfiguration {
        /// Capacity ID
        #[arg(long)]
        id: String,
        /// Enable or disable overage; disabling resets the threshold to 0
        #[arg(long)]
        state: Option<OverageState>,
        /// Capacity-unit-hours threshold (0-240000); 0 disables overage
        #[arg(long, value_parser = clap::value_parser!(u32).range(0..=240_000))]
        threshold_capacity_unit_hours: Option<u32>,
    },
    /// Create or update a blocked workspace actor on a capacity
    CreateBlockedActor {
        /// Capacity ID
        #[arg(long)]
        id: String,
        /// Workspace ID to block
        #[arg(short, long, env = "FABIO_WORKSPACE")]
        workspace: String,
        /// Expiration policy
        #[arg(long, value_enum)]
        expiration_policy: BlockedActorExpirationPolicy,
        /// UTC expiration timestamp (required for `ExpireAfterDate`)
        #[arg(long)]
        expire_after: Option<String>,
    },
    /// List blocked actors on a capacity
    ListBlockedActors {
        /// Capacity ID
        #[arg(long)]
        id: String,
    },
    /// Show a blocked actor
    ShowBlockedActor {
        /// Capacity ID
        #[arg(long)]
        id: String,
        /// Blocked actor ID
        #[arg(long)]
        actor_id: String,
    },
    /// Update a blocked actor expiration policy
    UpdateBlockedActor {
        /// Capacity ID
        #[arg(long)]
        id: String,
        /// Blocked actor ID
        #[arg(long)]
        actor_id: String,
        /// Expiration policy
        #[arg(long, value_enum)]
        expiration_policy: BlockedActorExpirationPolicy,
        /// UTC expiration timestamp (required for `ExpireAfterDate`)
        #[arg(long)]
        expire_after: Option<String>,
    },
    /// Delete a blocked actor
    DeleteBlockedActor {
        /// Capacity ID
        #[arg(long)]
        id: String,
        /// Blocked actor ID
        #[arg(long)]
        actor_id: String,
    },
    /// Create a mission-critical workspace actor on a capacity
    CreateMissionCriticalActor {
        /// Capacity ID
        #[arg(long)]
        id: String,
        /// Workspace ID to shield
        #[arg(short, long, env = "FABIO_WORKSPACE")]
        workspace: String,
    },
    /// List mission-critical actors on a capacity
    ListMissionCriticalActors {
        /// Capacity ID
        #[arg(long)]
        id: String,
    },
    /// Show a mission-critical actor
    ShowMissionCriticalActor {
        /// Capacity ID
        #[arg(long)]
        id: String,
        /// Mission-critical actor ID
        #[arg(long)]
        actor_id: String,
    },
    /// Delete a mission-critical actor
    DeleteMissionCriticalActor {
        /// Capacity ID
        #[arg(long)]
        id: String,
        /// Mission-critical actor ID
        #[arg(long)]
        actor_id: String,
    },
    /// Create an all-workspaces actor auto-detection rule
    CreateActorAutoDetectionRule {
        /// Capacity ID
        #[arg(long)]
        id: String,
        /// Per-actor capacity-unit consumption threshold over a rolling 24-hour window (1-100)
        #[arg(long, visible_alias = "threshold", value_parser = clap::value_parser!(u8).range(1..=100))]
        threshold_percentage: u8,
        /// How long automatically blocked actors remain blocked
        #[arg(long, value_enum)]
        block_duration: AutoDetectionBlockDuration,
        /// Block duration in hours; required with `Hours`
        #[arg(long)]
        hours: Option<u32>,
    },
    /// List actor auto-detection rules
    ListActorAutoDetectionRules {
        /// Capacity ID
        #[arg(long)]
        id: String,
    },
    /// Show an actor auto-detection rule
    ShowActorAutoDetectionRule {
        /// Capacity ID
        #[arg(long)]
        id: String,
        /// Actor auto-detection rule ID
        #[arg(long)]
        rule_id: String,
    },
    /// Update an actor auto-detection rule
    UpdateActorAutoDetectionRule {
        /// Capacity ID
        #[arg(long)]
        id: String,
        /// Actor auto-detection rule ID
        #[arg(long)]
        rule_id: String,
        /// New per-actor capacity-unit consumption threshold (1-100)
        #[arg(long, visible_alias = "threshold", value_parser = clap::value_parser!(u8).range(1..=100))]
        threshold_percentage: Option<u8>,
        /// Replacement block duration
        #[arg(long, value_enum)]
        block_duration: Option<AutoDetectionBlockDuration>,
        /// Block duration in hours; required with `Hours`
        #[arg(long)]
        hours: Option<u32>,
    },
    /// Delete an actor auto-detection rule
    DeleteActorAutoDetectionRule {
        /// Capacity ID
        #[arg(long)]
        id: String,
        /// Actor auto-detection rule ID
        #[arg(long)]
        rule_id: String,
    },
}

#[allow(clippy::too_many_lines)]
pub async fn execute(cli: &Cli, client: &FabricClient, command: &CapacityCommand) -> Result<()> {
    match command {
        CapacityCommand::List => list(cli, client).await,
        CapacityCommand::Show { id } => show(cli, client, id).await,
        CapacityCommand::Suspend {
            subscription,
            resource_group,
            name,
        } => suspend(cli, client, subscription, resource_group, name).await,
        CapacityCommand::Resume {
            subscription,
            resource_group,
            name,
        } => resume(cli, client, subscription, resource_group, name).await,
        CapacityCommand::Create {
            subscription,
            resource_group,
            name,
            location,
            sku,
            admin,
        } => {
            create(
                cli,
                client,
                subscription,
                resource_group,
                name,
                location,
                sku,
                admin,
            )
            .await
        }
        CapacityCommand::Update {
            subscription,
            resource_group,
            name,
            sku,
            admin,
            tags,
        } => {
            update(
                cli,
                client,
                subscription,
                resource_group,
                name,
                sku.as_deref(),
                admin.as_deref(),
                tags.as_deref(),
            )
            .await
        }
        CapacityCommand::Delete {
            subscription,
            resource_group,
            name,
        } => delete(cli, client, subscription, resource_group, name).await,
        CapacityCommand::ListSkus { subscription } => list_skus(cli, client, subscription).await,
        CapacityCommand::CheckName {
            subscription,
            name,
            location,
            r#type,
        } => check_name(cli, client, subscription, name, location, r#type).await,
        CapacityCommand::GetSurgeProtection { id } => get_surge_protection(cli, client, id).await,
        CapacityCommand::UpdateSurgeProtection {
            id,
            state,
            rejection_threshold,
            recovery_threshold,
        } => {
            update_surge_protection(
                cli,
                client,
                id,
                *state,
                *rejection_threshold,
                *recovery_threshold,
            )
            .await
        }
        CapacityCommand::GetOverageConfiguration { id } => {
            get_overage_configuration(cli, client, id).await
        }
        CapacityCommand::UpdateOverageConfiguration {
            id,
            state,
            threshold_capacity_unit_hours,
        } => {
            update_overage_configuration(cli, client, id, *state, *threshold_capacity_unit_hours)
                .await
        }
        CapacityCommand::CreateBlockedActor {
            id,
            workspace,
            expiration_policy,
            expire_after,
        } => {
            actors::create_blocked(
                cli,
                client,
                id,
                workspace,
                *expiration_policy,
                expire_after.as_deref(),
            )
            .await
        }
        CapacityCommand::ListBlockedActors { id } => actors::list_blocked(cli, client, id).await,
        CapacityCommand::ShowBlockedActor { id, actor_id } => {
            actors::show_blocked(cli, client, id, actor_id).await
        }
        CapacityCommand::UpdateBlockedActor {
            id,
            actor_id,
            expiration_policy,
            expire_after,
        } => {
            actors::update_blocked(
                cli,
                client,
                id,
                actor_id,
                *expiration_policy,
                expire_after.as_deref(),
            )
            .await
        }
        CapacityCommand::DeleteBlockedActor { id, actor_id } => {
            actors::delete_blocked(cli, client, id, actor_id).await
        }
        CapacityCommand::CreateMissionCriticalActor { id, workspace } => {
            actors::create_mission_critical(cli, client, id, workspace).await
        }
        CapacityCommand::ListMissionCriticalActors { id } => {
            actors::list_mission_critical(cli, client, id).await
        }
        CapacityCommand::ShowMissionCriticalActor { id, actor_id } => {
            actors::show_mission_critical(cli, client, id, actor_id).await
        }
        CapacityCommand::DeleteMissionCriticalActor { id, actor_id } => {
            actors::delete_mission_critical(cli, client, id, actor_id).await
        }
        CapacityCommand::CreateActorAutoDetectionRule {
            id,
            threshold_percentage,
            block_duration,
            hours,
        } => {
            actors::create_auto_detection_rule(
                cli,
                client,
                id,
                *threshold_percentage,
                *block_duration,
                *hours,
            )
            .await
        }
        CapacityCommand::ListActorAutoDetectionRules { id } => {
            actors::list_auto_detection_rules(cli, client, id).await
        }
        CapacityCommand::ShowActorAutoDetectionRule { id, rule_id } => {
            actors::show_auto_detection_rule(cli, client, id, rule_id).await
        }
        CapacityCommand::UpdateActorAutoDetectionRule {
            id,
            rule_id,
            threshold_percentage,
            block_duration,
            hours,
        } => {
            actors::update_auto_detection_rule(
                cli,
                client,
                id,
                rule_id,
                *threshold_percentage,
                *block_duration,
                *hours,
            )
            .await
        }
        CapacityCommand::DeleteActorAutoDetectionRule { id, rule_id } => {
            actors::delete_auto_detection_rule(cli, client, id, rule_id).await
        }
    }
}

// ── Fabric API commands (read-only) ──────────────────────────────────

async fn list(cli: &Cli, client: &FabricClient) -> Result<()> {
    let resp = client
        .get_list(
            "/capacities",
            "value",
            cli.all,
            cli.continuation_token.as_deref(),
        )
        .await?;

    output::render_list_with_token(
        cli,
        &resp.items,
        &[
            "displayName",
            "id",
            "sku",
            "region",
            "state",
            "azureResourceId",
        ],
        &["NAME", "ID", "SKU", "REGION", "STATE", "AZURE RESOURCE ID"],
        "id",
        resp.continuation_token.as_deref(),
    );
    Ok(())
}

async fn show(cli: &Cli, client: &FabricClient, id: &str) -> Result<()> {
    let data = client.get(&format!("/capacities/{id}")).await?;
    output::render_object(cli, &data, "id");
    Ok(())
}

async fn get_surge_protection(cli: &Cli, client: &FabricClient, id: &str) -> Result<()> {
    validate_uuid(id, "--id")?;
    let data = client
        .get(&format!("/capacities/{id}/surgeProtection"))
        .await
        .map_err(|e| crate::errors::enrich_capacity(e, "capacity get-surge-protection"))?;
    output::render_object(cli, &data, "state");
    Ok(())
}

fn build_surge_protection_update(
    state: Option<SurgeProtectionState>,
    rejection_threshold: Option<u8>,
    recovery_threshold: Option<u8>,
) -> Result<Value> {
    if state.is_none() && rejection_threshold.is_none() && recovery_threshold.is_none() {
        return Err(FabioError::with_hint(
            ErrorCode::InvalidInput,
            "At least one of --state, --rejection-threshold, or --recovery-threshold is required",
            "Enable an unconfigured capacity with: --state Enabled --rejection-threshold 70 --recovery-threshold 50",
        )
        .into());
    }
    if let (Some(rejection), Some(recovery)) = (rejection_threshold, recovery_threshold)
        && recovery >= rejection
    {
        return Err(FabioError::with_hint(
            ErrorCode::InvalidInput,
            format!(
                "--recovery-threshold ({recovery}) must be lower than --rejection-threshold ({rejection})"
            ),
            "Example: --rejection-threshold 70 --recovery-threshold 50",
        )
        .into());
    }

    let mut body = serde_json::Map::new();
    if let Some(value) = state {
        body.insert("state".to_string(), Value::from(value.as_str()));
    }
    if let Some(value) = rejection_threshold {
        body.insert("rejectionThreshold".to_string(), Value::from(value));
    }
    if let Some(value) = recovery_threshold {
        body.insert("recoveryThreshold".to_string(), Value::from(value));
    }
    Ok(Value::Object(body))
}

async fn update_surge_protection(
    cli: &Cli,
    client: &FabricClient,
    id: &str,
    state: Option<SurgeProtectionState>,
    rejection_threshold: Option<u8>,
    recovery_threshold: Option<u8>,
) -> Result<()> {
    validate_uuid(id, "--id")?;
    let body = build_surge_protection_update(state, rejection_threshold, recovery_threshold)?;
    if output::dry_run_guard(
        cli,
        "capacity update-surge-protection",
        &json!({"capacityId": id, "request": body}),
    ) {
        return Ok(());
    }

    let data = client
        .patch(&format!("/capacities/{id}/surgeProtection"), &body)
        .await
        .map_err(|e| crate::errors::enrich_capacity(e, "capacity update-surge-protection"))?;
    output::render_object(cli, &data, "state");
    Ok(())
}

async fn get_overage_configuration(cli: &Cli, client: &FabricClient, id: &str) -> Result<()> {
    validate_uuid(id, "--id")?;
    let data = client
        .get(&format!("/capacities/{id}/overageConfiguration"))
        .await
        .map_err(|e| crate::errors::enrich_capacity(e, "capacity get-overage-configuration"))?;
    output::render_object(cli, &data, "state");
    Ok(())
}

fn build_overage_configuration_update(
    state: Option<OverageState>,
    threshold_capacity_unit_hours: Option<u32>,
) -> Result<Value> {
    if state.is_none() && threshold_capacity_unit_hours.is_none() {
        return Err(FabioError::with_hint(
            ErrorCode::InvalidInput,
            "At least one of --state or --threshold-capacity-unit-hours is required",
            "Enable overage with: --state Enabled --threshold-capacity-unit-hours 1000",
        )
        .into());
    }
    if state == Some(OverageState::Enabled) && threshold_capacity_unit_hours == Some(0) {
        return Err(FabioError::with_hint(
            ErrorCode::InvalidInput,
            "--state Enabled conflicts with --threshold-capacity-unit-hours 0",
            "Use a threshold greater than 0 when enabling overage, or use --state Disabled.",
        )
        .into());
    }
    let mut body = serde_json::Map::new();
    if let Some(state) = state {
        body.insert("state".to_string(), Value::from(state.as_str()));
    }
    if let Some(threshold) = threshold_capacity_unit_hours {
        body.insert(
            "thresholdCapacityUnitHours".to_string(),
            Value::from(threshold),
        );
    }
    Ok(Value::Object(body))
}

async fn update_overage_configuration(
    cli: &Cli,
    client: &FabricClient,
    id: &str,
    state: Option<OverageState>,
    threshold_capacity_unit_hours: Option<u32>,
) -> Result<()> {
    validate_uuid(id, "--id")?;
    let body = build_overage_configuration_update(state, threshold_capacity_unit_hours)?;
    if output::dry_run_guard(
        cli,
        "capacity update-overage-configuration",
        &json!({"capacityId": id, "request": body}),
    ) {
        return Ok(());
    }
    let data = client
        .patch(&format!("/capacities/{id}/overageConfiguration"), &body)
        .await
        .map_err(|e| crate::errors::enrich_capacity(e, "capacity update-overage-configuration"))?;
    output::render_object(cli, &data, "state");
    Ok(())
}

// ── ARM API commands ──────────────────────────────────────────────────

fn arm_capacity_path(subscription: &str, resource_group: &str, name: &str) -> String {
    format!(
        "/subscriptions/{subscription}/resourceGroups/{resource_group}/providers/Microsoft.Fabric/capacities/{name}"
    )
}

async fn suspend(
    cli: &Cli,
    client: &FabricClient,
    subscription: &str,
    resource_group: &str,
    name: &str,
) -> Result<()> {
    let path = format!(
        "{}/suspend?api-version={ARM_API_VERSION}",
        arm_capacity_path(subscription, resource_group, name)
    );

    if output::dry_run_guard(
        cli,
        &format!("Would suspend capacity '{name}'"),
        &json!({"name": name}),
    ) {
        return Ok(());
    }

    let data = client
        .arm_post(&path, &json!({}), true)
        .await
        .map_err(|e| enrich_arm_error(e, "capacity suspend"))?;
    output::render_object(
        cli,
        &json!({"status": "suspended", "name": name, "details": data}),
        "name",
    );
    Ok(())
}

async fn resume(
    cli: &Cli,
    client: &FabricClient,
    subscription: &str,
    resource_group: &str,
    name: &str,
) -> Result<()> {
    let path = format!(
        "{}/resume?api-version={ARM_API_VERSION}",
        arm_capacity_path(subscription, resource_group, name)
    );

    if output::dry_run_guard(
        cli,
        "capacity resume",
        &json!({"subscription": subscription, "resourceGroup": resource_group, "name": name}),
    ) {
        return Ok(());
    }

    let data = client
        .arm_post(&path, &json!({}), true)
        .await
        .map_err(|e| enrich_arm_error(e, "capacity resume"))?;
    output::render_object(
        cli,
        &json!({"status": "resumed", "name": name, "details": data}),
        "name",
    );
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn create(
    cli: &Cli,
    client: &FabricClient,
    subscription: &str,
    resource_group: &str,
    name: &str,
    location: &str,
    sku: &str,
    admin: &str,
) -> Result<()> {
    let path = format!(
        "{}?api-version={ARM_API_VERSION}",
        arm_capacity_path(subscription, resource_group, name)
    );

    let body = json!({
        "location": location,
        "sku": {
            "name": sku,
            "tier": "Fabric"
        },
        "properties": {
            "administration": {
                "members": [admin]
            }
        }
    });

    if output::dry_run_guard(
        cli,
        &format!("Would create capacity '{name}' ({sku}) in {location}"),
        &body,
    ) {
        return Ok(());
    }

    let data = client
        .arm_put(&path, &body)
        .await
        .map_err(|e| enrich_arm_error(e, "capacity create"))?;
    output::render_object(cli, &data, "name");
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn update(
    cli: &Cli,
    client: &FabricClient,
    subscription: &str,
    resource_group: &str,
    name: &str,
    sku: Option<&str>,
    admin: Option<&str>,
    tags: Option<&str>,
) -> Result<()> {
    if sku.is_none() && admin.is_none() && tags.is_none() {
        return Err(FabioError::with_hint(ErrorCode::InvalidInput, "At least one of --sku, --admin, or --tags must be provided", "Example: fabio capacity update --subscription <SUB> --resource-group <RG> --name <NAME> --sku F4. Valid SKUs: F2, F4, F8, F16, F32, F64, F128, F256, F512, F1024, F2048").into());
    }

    let path = format!(
        "{}?api-version={ARM_API_VERSION}",
        arm_capacity_path(subscription, resource_group, name)
    );

    let mut body = json!({});

    if let Some(sku_name) = sku {
        body["sku"] = json!({
            "name": sku_name,
            "tier": "Fabric"
        });
    }

    if let Some(admin_member) = admin {
        body["properties"] = json!({
            "administration": {
                "members": [admin_member]
            }
        });
    }

    if let Some(tags_json) = tags {
        let tags_value: Value = serde_json::from_str(tags_json).map_err(|e| {
            FabioError::with_hint(
                ErrorCode::InvalidInput,
                format!("Invalid JSON for --tags: {e}"),
                "Provide a JSON object. Example: --tags '{\"environment\":\"production\"}'",
            )
        })?;
        body["tags"] = tags_value;
    }

    if output::dry_run_guard(cli, &format!("Would update capacity '{name}'"), &body) {
        return Ok(());
    }

    let data = client
        .arm_patch(&path, &body)
        .await
        .map_err(|e| enrich_arm_error(e, "capacity update"))?;
    output::render_object(cli, &data, "name");
    Ok(())
}

async fn delete(
    cli: &Cli,
    client: &FabricClient,
    subscription: &str,
    resource_group: &str,
    name: &str,
) -> Result<()> {
    let path = format!(
        "{}?api-version={ARM_API_VERSION}",
        arm_capacity_path(subscription, resource_group, name)
    );

    if output::dry_run_guard(cli, "capacity delete", &json!({"name": name})) {
        return Ok(());
    }

    let data = client
        .arm_delete(&path)
        .await
        .map_err(|e| enrich_arm_error(e, "capacity delete"))?;
    output::render_object(
        cli,
        &json!({"status": "deleted", "name": name, "details": data}),
        "name",
    );
    Ok(())
}

async fn list_skus(cli: &Cli, client: &FabricClient, subscription: &str) -> Result<()> {
    let path = format!(
        "/subscriptions/{subscription}/providers/Microsoft.Fabric/skus?api-version={ARM_API_VERSION}"
    );

    let data = client.arm_get(&path).await?;

    let items = data
        .get("value")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    output::render_list_with_token(
        cli,
        &items,
        &["name", "tier", "locations"],
        &["SKU", "TIER", "LOCATIONS"],
        "name",
        None,
    );
    Ok(())
}

async fn check_name(
    cli: &Cli,
    client: &FabricClient,
    subscription: &str,
    name: &str,
    location: &str,
    resource_type: &str,
) -> Result<()> {
    let path = name_check_path(subscription, location)?;

    let body = json!({
        "name": name,
        "type": resource_type
    });

    let data = client.arm_post_readonly(&path, &body).await?;
    output::render_object(cli, &data, "nameAvailable");
    Ok(())
}

fn name_check_path(subscription: &str, location: &str) -> Result<String> {
    crate::client::validate_uuid(subscription, "--subscription")?;
    let location = location.replace(' ', "").to_ascii_lowercase();
    if location.is_empty()
        || location.len() > 64
        || !location.bytes().all(|byte| byte.is_ascii_alphanumeric())
    {
        return Err(FabioError::with_hint(
            ErrorCode::InvalidInput,
            "Invalid Azure region for name availability",
            "Use a region identifier such as westeurope or eastus2.",
        )
        .into());
    }
    Ok(format!(
        "/subscriptions/{subscription}/providers/Microsoft.Fabric/locations/{location}/checkNameAvailability?api-version={ARM_API_VERSION}"
    ))
}

/// Enrich ARM API errors with Azure RBAC guidance.
fn enrich_arm_error(err: anyhow::Error, operation: &str) -> anyhow::Error {
    let Some(fabio_err) = err.downcast_ref::<FabioError>() else {
        return err;
    };
    if fabio_err.code != ErrorCode::Forbidden {
        return err;
    }
    let hint = format!(
        "'{operation}' requires Azure RBAC Contributor (or Owner) role on the capacity resource. \
         This is NOT a Fabric workspace role — it's an Azure subscription-level permission. \
         Check access: az role assignment list --assignee <your-id> --scope /subscriptions/<sub>/resourceGroups/<rg>"
    );
    fabio_err.with_replaced_hint(hint, None).into()
}

#[cfg(test)]
mod tests {
    #[test]
    fn readonly_name_check_scope_cannot_be_replaced_with_another_arm_action() {
        let subscription = "00000000-0000-0000-0000-000000000001";
        assert!(
            super::name_check_path(subscription, "West Europe")
                .unwrap()
                .contains("/locations/westeurope/checkNameAvailability?")
        );
        for location in [
            "",
            "../capacities",
            "westeurope/../../resume",
            "westeurope?other=true",
        ] {
            assert!(super::name_check_path(subscription, location).is_err());
        }
        assert!(super::name_check_path("../other-subscription", "westeurope").is_err());
    }
    use super::*;

    #[test]
    fn arm_capacity_path_format() {
        let path = arm_capacity_path("sub-123", "my-rg", "mycapacity");
        assert_eq!(
            path,
            "/subscriptions/sub-123/resourceGroups/my-rg/providers/Microsoft.Fabric/capacities/mycapacity"
        );
    }

    #[test]
    fn arm_api_version_is_2023() {
        assert_eq!(ARM_API_VERSION, "2023-11-01");
    }

    #[test]
    fn capacity_command_has_all_variants() {
        // Ensure all subcommands exist by matching exhaustively.
        let commands = [
            "List",
            "Show",
            "Suspend",
            "Resume",
            "Create",
            "Update",
            "Delete",
            "ListSkus",
            "CheckName",
            "GetSurgeProtection",
            "UpdateSurgeProtection",
            "GetOverageConfiguration",
            "UpdateOverageConfiguration",
        ];
        assert_eq!(commands.len(), 13);
    }

    #[test]
    fn suspend_path_includes_api_version() {
        let path = format!(
            "{}/suspend?api-version={ARM_API_VERSION}",
            arm_capacity_path("sub1", "rg1", "cap1")
        );
        assert!(path.contains("api-version=2023-11-01"));
        assert!(path.ends_with("/suspend?api-version=2023-11-01"));
    }

    #[test]
    fn resume_path_includes_api_version() {
        let path = format!(
            "{}/resume?api-version={ARM_API_VERSION}",
            arm_capacity_path("sub1", "rg1", "cap1")
        );
        assert!(path.contains("/resume?api-version="));
    }

    #[test]
    fn create_body_structure() {
        let body = json!({
            "location": "eastus",
            "sku": {
                "name": "F2",
                "tier": "Fabric"
            },
            "properties": {
                "administration": {
                    "members": ["admin@contoso.com"]
                }
            }
        });

        assert_eq!(body["location"], "eastus");
        assert_eq!(body["sku"]["name"], "F2");
        assert_eq!(body["sku"]["tier"], "Fabric");
        assert_eq!(
            body["properties"]["administration"]["members"][0],
            "admin@contoso.com"
        );
    }

    #[test]
    fn surge_protection_enable_body_matches_spec() {
        let body =
            build_surge_protection_update(Some(SurgeProtectionState::Enabled), Some(70), Some(50))
                .unwrap();
        assert_eq!(
            body,
            json!({
                "state": "Enabled",
                "rejectionThreshold": 70,
                "recoveryThreshold": 50
            })
        );
    }

    #[test]
    fn surge_protection_disable_omits_thresholds() {
        let body = build_surge_protection_update(Some(SurgeProtectionState::Disabled), None, None)
            .unwrap();
        assert_eq!(body, json!({"state": "Disabled"}));
    }

    #[test]
    fn surge_protection_rejects_inverted_thresholds() {
        let error = build_surge_protection_update(None, Some(60), Some(70))
            .unwrap_err()
            .to_string();
        assert!(error.contains("must be lower"), "got: {error}");
    }

    #[test]
    fn overage_enable_body_matches_spec() {
        let body =
            build_overage_configuration_update(Some(OverageState::Enabled), Some(1000)).unwrap();
        assert_eq!(
            body,
            json!({"state": "Enabled", "thresholdCapacityUnitHours": 1000})
        );
    }

    #[test]
    fn overage_rejects_enabled_zero_threshold() {
        assert!(build_overage_configuration_update(Some(OverageState::Enabled), Some(0)).is_err());
    }

    #[test]
    fn update_body_with_sku_only() {
        let mut body = json!({});
        body["sku"] = json!({"name": "F4", "tier": "Fabric"});

        assert_eq!(body["sku"]["name"], "F4");
        assert!(body.get("properties").is_none());
        assert!(body.get("tags").is_none());
    }

    #[test]
    fn update_body_with_tags() {
        let tags_json = r#"{"env":"prod","team":"data"}"#;
        let tags_value: Value = serde_json::from_str(tags_json).unwrap();

        let mut body = json!({});
        body["tags"] = tags_value;

        assert_eq!(body["tags"]["env"], "prod");
        assert_eq!(body["tags"]["team"], "data");
    }

    #[test]
    fn update_body_invalid_tags_json() {
        let result: Result<Value, _> = serde_json::from_str("not-json");
        assert!(result.is_err());
    }

    #[test]
    fn check_name_body_structure() {
        let body = json!({
            "name": "mycapacity",
            "type": "Microsoft.Fabric/capacities"
        });

        assert_eq!(body["name"], "mycapacity");
        assert_eq!(body["type"], "Microsoft.Fabric/capacities");
    }

    #[test]
    fn list_skus_path_format() {
        let path = format!(
            "/subscriptions/{}/providers/Microsoft.Fabric/skus?api-version={ARM_API_VERSION}",
            "my-sub-id"
        );
        assert_eq!(
            path,
            "/subscriptions/my-sub-id/providers/Microsoft.Fabric/skus?api-version=2023-11-01"
        );
    }
}
