use anyhow::Result;
use clap::{Subcommand, ValueEnum};
use serde_json::Value;

use crate::cli::Cli;
use crate::client::{FabricClient, validate_uuid};
use crate::errors::{ErrorCode, FabioError, enrich_forbidden};
use crate::output;

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum ManagedIdentityDefinitionFormat {
    #[value(name = "FabricManagedIdentity")]
    FabricManagedIdentity,
}

impl ManagedIdentityDefinitionFormat {
    const fn as_str(self) -> &'static str {
        match self {
            Self::FabricManagedIdentity => "FabricManagedIdentity",
        }
    }
}

#[derive(Debug, Subcommand)]
pub enum ManagedIdentityCommand {
    /// List Fabric managed identities in a workspace
    List {
        /// Workspace ID
        #[arg(short, long, env = "FABIO_WORKSPACE")]
        workspace: String,
        /// Only list identities directly in the root folder
        #[arg(long)]
        no_recursive: bool,
        /// Filter to a specific root folder ID
        #[arg(long)]
        root_folder_id: Option<String>,
    },
    /// Show a Fabric managed identity
    Show {
        /// Workspace ID
        #[arg(short, long, env = "FABIO_WORKSPACE")]
        workspace: String,
        /// Fabric managed identity ID
        #[arg(long)]
        id: String,
    },
    /// Create a Fabric managed identity
    Create {
        /// Workspace ID
        #[arg(short, long, env = "FABIO_WORKSPACE")]
        workspace: String,
        /// Display name
        #[arg(long)]
        name: String,
        /// Description (maximum 256 characters)
        #[arg(long)]
        description: Option<String>,
        /// Folder ID (defaults to the workspace root)
        #[arg(long)]
        folder_id: Option<String>,
        /// Sensitivity label ID to apply on creation
        #[arg(long)]
        sensitivity_label: Option<String>,
        /// Full public definition envelope as inline JSON
        #[arg(long, conflicts_with = "definition_file")]
        definition: Option<String>,
        /// Path to a full public definition envelope
        #[arg(long, conflicts_with = "definition")]
        definition_file: Option<String>,
    },
    /// Update Fabric managed identity metadata
    Update {
        /// Workspace ID
        #[arg(short, long, env = "FABIO_WORKSPACE")]
        workspace: String,
        /// Fabric managed identity ID
        #[arg(long)]
        id: String,
        /// New display name
        #[arg(long)]
        name: Option<String>,
        /// New description
        #[arg(long)]
        description: Option<String>,
    },
    /// Delete a Fabric managed identity
    Delete {
        /// Workspace ID
        #[arg(short, long, env = "FABIO_WORKSPACE")]
        workspace: String,
        /// Fabric managed identity ID
        #[arg(long)]
        id: String,
    },
    /// Get the Fabric managed identity public definition
    GetDefinition {
        /// Workspace ID
        #[arg(short, long, env = "FABIO_WORKSPACE")]
        workspace: String,
        /// Fabric managed identity ID
        #[arg(long)]
        id: String,
        /// Public definition format
        #[arg(long, value_enum)]
        format: Option<ManagedIdentityDefinitionFormat>,
        /// Decode inline Base64 definition parts
        #[arg(long)]
        decode: bool,
    },
    /// Replace the Fabric managed identity public definition
    UpdateDefinition {
        /// Workspace ID
        #[arg(short, long, env = "FABIO_WORKSPACE")]
        workspace: String,
        /// Fabric managed identity ID
        #[arg(long)]
        id: String,
        /// Path to exportedDefinition.json or a full definition envelope
        #[arg(long, conflicts_with = "content")]
        file: Option<String>,
        /// Inline exportedDefinition.json content or a full definition envelope
        #[arg(long)]
        content: Option<String>,
        /// Update item metadata from a supplied .platform definition part
        #[arg(long)]
        update_metadata: bool,
    },
    /// List items bound to a Fabric managed identity
    ListBindings {
        /// Workspace ID
        #[arg(short, long, env = "FABIO_WORKSPACE")]
        workspace: String,
        /// Fabric managed identity ID
        #[arg(long)]
        id: String,
    },
}

#[allow(clippy::too_many_lines)]
pub async fn execute(
    cli: &Cli,
    client: &FabricClient,
    command: &ManagedIdentityCommand,
) -> Result<()> {
    validate_ids(command)?;
    match command {
        ManagedIdentityCommand::List {
            workspace,
            no_recursive,
            root_folder_id,
        } => {
            crate::commands::crud::list_with_options(
                cli,
                client,
                "managedIdentities",
                workspace,
                *no_recursive,
                root_folder_id.as_deref(),
                &[
                    "displayName",
                    "id",
                    "description",
                    "properties.applicationId",
                    "properties.servicePrincipalId",
                ],
                &[
                    "NAME",
                    "ID",
                    "DESCRIPTION",
                    "APPLICATION ID",
                    "SERVICE PRINCIPAL ID",
                ],
            )
            .await
        }
        ManagedIdentityCommand::Show { workspace, id } => {
            crate::commands::crud::show(cli, client, "managedIdentities", workspace, id).await
        }
        ManagedIdentityCommand::Create {
            workspace,
            name,
            description,
            folder_id,
            sensitivity_label,
            definition,
            definition_file,
        } => {
            create(
                cli,
                client,
                workspace,
                name,
                description.as_deref(),
                folder_id.as_deref(),
                sensitivity_label.as_deref(),
                definition.as_deref(),
                definition_file.as_deref(),
            )
            .await
        }
        ManagedIdentityCommand::Update {
            workspace,
            id,
            name,
            description,
        } => {
            validate_description(description.as_deref())?;
            crate::commands::crud::update(
                cli,
                client,
                "managed-identity",
                "managedIdentities",
                "Contributor",
                workspace,
                id,
                name.as_deref(),
                description.as_deref(),
            )
            .await
        }
        ManagedIdentityCommand::Delete { workspace, id } => {
            crate::commands::crud::delete(
                cli,
                client,
                "managed-identity",
                "managedIdentities",
                "Contributor",
                workspace,
                id,
                false,
            )
            .await
        }
        ManagedIdentityCommand::GetDefinition {
            workspace,
            id,
            format,
            decode,
        } => {
            crate::commands::crud::get_definition_with_options(
                cli,
                client,
                "managed-identity",
                "managedIdentities",
                "Contributor",
                workspace,
                id,
                format.map(ManagedIdentityDefinitionFormat::as_str),
                *decode,
            )
            .await
        }
        ManagedIdentityCommand::UpdateDefinition {
            workspace,
            id,
            file,
            content,
            update_metadata,
        } => {
            crate::commands::crud::update_definition_with_options(
                cli,
                client,
                "managed-identity",
                "managedIdentities",
                "Contributor",
                "exportedDefinition.json",
                workspace,
                id,
                file.as_deref(),
                content.as_deref(),
                Some("FabricManagedIdentity"),
                *update_metadata,
            )
            .await
        }
        ManagedIdentityCommand::ListBindings { workspace, id } => {
            let data = client
                .get(&format!(
                    "/workspaces/{workspace}/managedIdentities/{id}/bindings?preview=true"
                ))
                .await
                .map_err(|e| enrich_forbidden(e, "managed-identity list-bindings", "Viewer"))?;
            let items = data
                .get("value")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            output::render_list(
                cli,
                &items,
                &[
                    "itemDisplayName",
                    "item.itemId",
                    "item.workspaceId",
                    "item.referenceType",
                ],
                &["ITEM", "ITEM ID", "WORKSPACE ID", "REFERENCE TYPE"],
                "item.itemId",
            );
            Ok(())
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn create(
    cli: &Cli,
    client: &FabricClient,
    workspace: &str,
    name: &str,
    description: Option<&str>,
    folder_id: Option<&str>,
    sensitivity_label: Option<&str>,
    definition: Option<&str>,
    definition_file: Option<&str>,
) -> Result<()> {
    validate_description(description)?;
    let mut body = serde_json::json!({ "displayName": name });
    if let Some(value) = description {
        body["description"] = Value::from(value);
    }
    if let Some(value) = folder_id {
        body["folderId"] = Value::from(value);
    }
    if let Some(value) = sensitivity_label {
        body["sensitivityLabelSettings"] = serde_json::json!({
            "sensitivityLabelId": value
        });
    }
    if let Some(value) = read_optional_json(definition, definition_file)? {
        body["definition"] = value.get("definition").cloned().unwrap_or(value);
    }

    if output::dry_run_guard(cli, "managed-identity create", &body) {
        return Ok(());
    }
    let data = client
        .post(
            &format!("/workspaces/{workspace}/managedIdentities"),
            &body,
            true,
        )
        .await
        .map_err(|e| enrich_forbidden(e, "managed-identity create", "Contributor"))?;
    output::render_object(cli, &data, "id");
    Ok(())
}

fn validate_description(description: Option<&str>) -> Result<()> {
    if description.is_some_and(|value| value.chars().count() > 256) {
        return Err(FabioError::new(
            ErrorCode::InvalidInput,
            "Managed identity description must not exceed 256 characters",
        )
        .into());
    }
    Ok(())
}

fn read_optional_json(content: Option<&str>, file: Option<&str>) -> Result<Option<Value>> {
    let raw = match (content, file) {
        (Some(value), None) => Some(value.to_owned()),
        (None, Some(path)) => Some(
            std::fs::read_to_string(path)
                .map_err(|e| anyhow::anyhow!("Failed to read file '{path}': {e}"))?,
        ),
        (None, None) => None,
        (Some(_), Some(_)) => unreachable!("clap prevents conflicting definition inputs"),
    };
    raw.map(|value| {
        serde_json::from_str(&value)
            .map_err(|e| anyhow::anyhow!("Invalid managed identity definition JSON: {e}"))
    })
    .transpose()
}

fn validate_ids(command: &ManagedIdentityCommand) -> Result<()> {
    match command {
        ManagedIdentityCommand::List {
            workspace,
            root_folder_id,
            ..
        } => {
            validate_uuid(workspace, "--workspace")?;
            if let Some(id) = root_folder_id {
                validate_uuid(id, "--root-folder-id")?;
            }
        }
        ManagedIdentityCommand::Create {
            workspace,
            folder_id,
            sensitivity_label,
            ..
        } => {
            validate_uuid(workspace, "--workspace")?;
            if let Some(id) = folder_id {
                validate_uuid(id, "--folder-id")?;
            }
            if let Some(id) = sensitivity_label {
                validate_uuid(id, "--sensitivity-label")?;
            }
        }
        ManagedIdentityCommand::Show { workspace, id }
        | ManagedIdentityCommand::Update { workspace, id, .. }
        | ManagedIdentityCommand::Delete { workspace, id }
        | ManagedIdentityCommand::GetDefinition { workspace, id, .. }
        | ManagedIdentityCommand::UpdateDefinition { workspace, id, .. }
        | ManagedIdentityCommand::ListBindings { workspace, id } => {
            validate_uuid(workspace, "--workspace")?;
            validate_uuid(id, "--id")?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn definition_format_uses_pascal_case_wire_value() {
        assert_eq!(
            ManagedIdentityDefinitionFormat::FabricManagedIdentity.as_str(),
            "FabricManagedIdentity"
        );
    }

    #[test]
    fn optional_definition_accepts_response_envelope() {
        let value = read_optional_json(
            Some(r#"{"definition":{"format":"FabricManagedIdentity","parts":[]}}"#),
            None,
        )
        .unwrap()
        .unwrap();
        assert_eq!(value["definition"]["format"], "FabricManagedIdentity");
    }

    #[test]
    fn description_limit_counts_characters() {
        assert!(validate_description(Some(&"a".repeat(256))).is_ok());
        assert!(validate_description(Some(&"é".repeat(257))).is_err());
    }
}
