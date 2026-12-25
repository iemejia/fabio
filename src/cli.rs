use clap::{Parser, Subcommand, ValueEnum};

use crate::commands::{
    admin, anomaly_detector, apache_airflow_job, app_backend, auth, azure_databricks_storage,
    capacity, catalog, connection, context, copy_job, cosmos_db_database, custom_stream_connector,
    dashboard, data_build_tool_job, data_pipeline, dataagent, dataflow, datamart, deploy,
    deployment_pipeline, deployment_plan, digital_twin_builder, digital_twin_builder_flow, domain,
    environment, event_schema_set, eventhouse, eventstream, feedback, gateway, git, graph_model,
    graph_query_set, graphql_api, item, job_scheduler, jobs, kql_dashboard, kql_database,
    kql_queryset, label, lakehouse, lro, managed_identity, managed_private_endpoint, map,
    microsoft_iq, mirrored_catalog, mirrored_database, mirrored_databricks_catalog,
    mirrored_google_lakehouse_catalog, mirrored_warehouse, ml_experiment, ml_model, monitoring,
    mounted_data_factory, notebook, onelake_security, ontology, operations_agent, org_app,
    org_app_audience, paginated_report, plan, playbook, policy_set, postgresql_database, profile,
    reflex, report, rest, rti, scorecard, semantic_model, share, share_subscription,
    snowflake_database, spark, spark_job_definition, sql_database, sql_endpoint,
    user_data_function, variable_library, warehouse, warehouse_snapshot, workspace,
};

/// Agent-native CLI for managing Microsoft Fabric artifacts and data.
///
/// Structured JSON output by default. Designed for composability via stdin/stdout.
#[derive(Parser, Debug)]
#[command(name = "fabio", version, about, long_about = None)]
#[command(propagate_version = true)]
#[command(
    after_help = "\x1b[1mFOR AI AGENTS — read before writing commands:\x1b[0m
  fabio context agent              Compact index of all command groups (default)
  fabio context agent --group <G>  Full flags/types for one group (e.g. lakehouse, deploy)
  fabio context describe <G> <C>   Deep-dive on one command with output example
  fabio context find \"<query>\"     Search commands by keyword
  fabio context agent --format mcp MCP tool definitions (JSON Schema inputSchema)
  fabio mcp serve                  Start MCP server (JSON-RPC 2.0 over stdio)
  fabio context workflow <NAME>    Step-by-step recipes: rti-pipeline, data-agent-setup, cicd-deploy
  fabio context schema <TYPE>      Item definition templates for 22 types"
)]
#[allow(clippy::struct_excessive_bools)]
pub struct Cli {
    /// Output format
    #[arg(
        short,
        long,
        global = true,
        default_value = "json",
        env = "FABIO_OUTPUT"
    )]
    pub output: OutputFormat,

    /// Shorthand for --output json (agent-native convention)
    #[arg(long, global = true)]
    pub json: bool,

    /// `JMESPath` query expression — like Azure CLI's `--query`, NOT jq. Runs on the
    /// value under `data` (e.g. `[].displayName`, `[?type=='Lakehouse'].id`, `length([])`).
    /// See <https://jmespath.org/>.
    #[arg(short, long, global = true)]
    pub query: Option<String>,

    /// Suppress all output
    #[arg(long, global = true)]
    pub quiet: bool,

    /// Force the operation past safety guards. Skips confirmations and enables
    /// each command's force behavior (e.g. apply a stale `deploy` plan, overwrite
    /// on `lakehouse sync`, reinstall on `upgrade`).
    #[arg(long, global = true)]
    pub force: bool,

    /// Preview what would happen without making changes
    #[arg(long, global = true)]
    pub dry_run: bool,

    /// Maximum number of items to return in list commands
    #[arg(long, global = true)]
    pub limit: Option<usize>,

    /// Fetch all pages (auto-paginate). Without this, only the first page is returned.
    #[arg(long, global = true)]
    pub all: bool,

    /// Resume pagination from a specific continuation token (returned by a previous list call)
    #[arg(long, global = true)]
    pub continuation_token: Option<String>,

    /// Use a named profile for default settings
    #[arg(long, global = true)]
    pub profile: Option<String>,

    /// Enable verbose HTTP diagnostics on stderr (request/response tracing)
    #[arg(long, short = 'v', global = true)]
    pub verbose: bool,

    /// Maximum seconds to wait for long-running operations (default: 120)
    #[arg(long, global = true)]
    pub lro_timeout: Option<u64>,

    /// Block all mutating operations (POST/PUT/PATCH/DELETE) before network dispatch.
    /// GET/HEAD and explicit semantically read-only query POSTs (including DAX executeQueries) are unaffected. Use for agent safety.
    #[arg(long, global = true, env = "FABIO_READONLY")]
    pub readonly: bool,

    /// Wrap API-returned free-text fields with untrusted content markers.
    /// Prevents prompt injection when agent processes fabio output containing user-authored text.
    /// Wraps: displayName, description, message fields.
    #[arg(long, global = true, env = "FABIO_WRAP_UNTRUSTED")]
    pub wrap_untrusted: bool,

    /// Allow only these command paths (comma-separated). Parent paths allow children:
    /// e.g. "workspace" allows all workspace subcommands. Unlisted commands are blocked.
    #[arg(
        long,
        global = true,
        env = "FABIO_ENABLE_COMMANDS",
        value_delimiter = ','
    )]
    pub enable_commands: Option<Vec<String>>,

    /// Block these command paths (comma-separated). Deny rules override allow rules.
    /// e.g. "workspace.delete,lakehouse.delete" blocks those specific subcommands.
    #[arg(
        long,
        global = true,
        env = "FABIO_DISABLE_COMMANDS",
        value_delimiter = ','
    )]
    pub disable_commands: Option<Vec<String>>,

    #[command(subcommand)]
    pub command: Command,
}

impl Cli {
    /// Returns the effective output format, considering --json shorthand.
    pub const fn effective_output(&self) -> &OutputFormat {
        if self.json {
            &OutputFormat::Json
        } else {
            &self.output
        }
    }
}

#[derive(Debug, Clone, ValueEnum)]
pub enum OutputFormat {
    Json,
    Table,
    Plain,
    Csv,
    Tsv,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    // ── Admin ────────────────────────────────────────────────────────────
    /// Fabric tenant administration (settings, tags, workloads, users)
    #[command(display_order = 55)]
    Admin {
        #[command(subcommand)]
        command: admin::AdminCommand,
    },

    // ── Core ─────────────────────────────────────────────────────────────
    /// Manage workspaces
    #[command(display_order = 1)]
    Workspace {
        #[command(subcommand)]
        command: workspace::WorkspaceCommand,
    },
    /// Manage items (datasets, reports, notebooks, etc.)
    #[command(display_order = 2)]
    Item {
        #[command(subcommand)]
        command: item::ItemCommand,
    },
    /// Manage lakehouses (tables, files, shortcuts)
    #[command(display_order = 3)]
    Lakehouse {
        #[command(subcommand)]
        command: lakehouse::LakehouseCommand,
    },
    /// List and inspect Fabric capacities
    #[command(display_order = 4)]
    Capacity {
        #[command(subcommand)]
        command: capacity::CapacityCommand,
    },
    /// Search the Fabric catalog
    #[command(display_order = 5)]
    Catalog {
        #[command(subcommand)]
        command: catalog::CatalogCommand,
    },
    /// Agent introspection, offline docs, and workspace graph extraction
    #[command(display_order = 6)]
    Context {
        #[command(subcommand)]
        command: context::ContextCommand,
    },

    // ── Data & Compute ───────────────────────────────────────────────────
    /// Manage notebooks
    #[command(display_order = 10)]
    Notebook {
        #[command(subcommand)]
        command: notebook::NotebookCommand,
    },
    /// Manage warehouses and run SQL queries
    #[command(display_order = 11)]
    Warehouse {
        #[command(subcommand)]
        command: warehouse::WarehouseCommand,
    },
    /// Manage SQL databases (Fabric-native transactional databases)
    #[command(display_order = 12)]
    SqlDatabase {
        #[command(subcommand)]
        command: sql_database::SqlDatabaseCommand,
    },
    /// Manage PostgreSQL databases
    #[command(name = "postgresql-database", display_order = 13)]
    PostgreSqlDatabase {
        #[command(subcommand)]
        command: postgresql_database::PostgreSqlDatabaseCommand,
    },
    /// Manage SQL endpoints (analytics endpoints for lakehouses)
    #[command(display_order = 13)]
    SqlEndpoint {
        #[command(subcommand)]
        command: sql_endpoint::SqlEndpointCommand,
    },
    /// Manage data agents (create, query, and interact with AI agents)
    #[command(display_order = 12)]
    DataAgent {
        #[command(subcommand)]
        command: dataagent::DataAgentCommand,
    },
    /// Manage ontologies (entity types, data bindings)
    #[command(display_order = 13)]
    Ontology {
        #[command(subcommand)]
        command: ontology::OntologyCommand,
    },
    /// Manage environments (Spark compute, libraries, publish)
    #[command(display_order = 14)]
    Environment {
        #[command(subcommand)]
        command: environment::EnvironmentCommand,
    },
    /// Manage data pipelines (orchestration, scheduling)
    #[command(display_order = 15)]
    DataPipeline {
        #[command(subcommand)]
        command: data_pipeline::DataPipelineCommand,
    },
    /// Manage copy jobs (data movement)
    #[command(display_order = 16)]
    CopyJob {
        #[command(subcommand)]
        command: copy_job::CopyJobCommand,
    },
    /// Manage dataflows (Power BI data transformation)
    #[command(display_order = 17)]
    Dataflow {
        #[command(subcommand)]
        command: dataflow::DataflowCommand,
    },
    /// Manage reports (Power BI)
    #[command(display_order = 18)]
    Report {
        #[command(subcommand)]
        command: report::ReportCommand,
    },
    /// Manage semantic models (Power BI datasets)
    #[command(display_order = 19)]
    SemanticModel {
        #[command(subcommand)]
        command: semantic_model::SemanticModelCommand,
    },
    /// Manage eventhouses (real-time analytics)
    #[command(display_order = 20)]
    Eventhouse {
        #[command(subcommand)]
        command: eventhouse::EventhouseCommand,
    },
    /// Manage eventstreams (real-time data ingestion)
    #[command(display_order = 21)]
    Eventstream {
        #[command(subcommand)]
        command: eventstream::EventstreamCommand,
    },
    /// Manage KQL databases (within eventhouses)
    #[command(display_order = 22)]
    KqlDatabase {
        #[command(subcommand)]
        command: kql_database::KqlDatabaseCommand,
    },
    /// Manage KQL querysets (saved KQL queries)
    #[command(display_order = 23)]
    KqlQueryset {
        #[command(subcommand)]
        command: kql_queryset::KqlQuerysetCommand,
    },
    /// Manage KQL dashboards (real-time dashboards)
    #[command(display_order = 24)]
    KqlDashboard {
        #[command(subcommand)]
        command: kql_dashboard::KqlDashboardCommand,
    },
    /// Real-Time Intelligence copilot (NL-to-KQL)
    #[command(display_order = 24)]
    Rti {
        #[command(subcommand)]
        command: rti::RtiCommand,
    },
    /// Manage mirrored databases (real-time replication)
    #[command(display_order = 25)]
    MirroredDatabase {
        #[command(subcommand)]
        command: mirrored_database::MirroredDatabaseCommand,
    },
    /// Manage Reflex items (Data Activator triggers and alerts)
    #[command(
        visible_alias = "activator",
        visible_alias = "data-activator",
        display_order = 26
    )]
    Reflex {
        #[command(subcommand)]
        command: reflex::ReflexCommand,
    },
    /// Manage ML models (data science)
    #[command(display_order = 27)]
    MlModel {
        #[command(subcommand)]
        command: ml_model::MlModelCommand,
    },
    /// Manage ML experiments (data science)
    #[command(display_order = 28)]
    MlExperiment {
        #[command(subcommand)]
        command: ml_experiment::MlExperimentCommand,
    },
    /// Manage Spark compute (settings, custom pools)
    #[command(display_order = 29)]
    Spark {
        #[command(subcommand)]
        command: spark::SparkCommand,
    },
    /// Manage Spark job definitions (batch Spark jobs)
    #[command(display_order = 30)]
    SparkJobDefinition {
        #[command(subcommand)]
        command: spark_job_definition::SparkJobDefinitionCommand,
    },
    /// Manage GraphQL APIs
    #[command(display_order = 31)]
    GraphqlApi {
        #[command(subcommand)]
        command: graphql_api::GraphqlApiCommand,
    },
    /// Manage Cosmos DB databases (mirrored from Azure Cosmos DB)
    #[command(display_order = 32)]
    CosmosDbDatabase {
        #[command(subcommand)]
        command: cosmos_db_database::CosmosDbDatabaseCommand,
    },
    /// Manage Snowflake databases (mirrored from Snowflake)
    #[command(display_order = 33)]
    SnowflakeDatabase {
        #[command(subcommand)]
        command: snowflake_database::SnowflakeDatabaseCommand,
    },
    /// Manage Digital Twin Builder models
    #[command(display_order = 34)]
    DigitalTwinBuilder {
        #[command(subcommand)]
        command: digital_twin_builder::DigitalTwinBuilderCommand,
    },
    /// Manage Digital Twin Builder flows
    #[command(display_order = 35)]
    DigitalTwinBuilderFlow {
        #[command(subcommand)]
        command: digital_twin_builder_flow::DigitalTwinBuilderFlowCommand,
    },
    /// Manage event schema sets (real-time intelligence)
    #[command(display_order = 36)]
    EventSchemaSet {
        #[command(subcommand)]
        command: event_schema_set::EventSchemaSetCommand,
    },
    /// Manage operations agents (AI-powered operations)
    #[command(display_order = 37)]
    OperationsAgent {
        #[command(subcommand)]
        command: operations_agent::OperationsAgentCommand,
    },
    /// Manage Custom Stream Connectors
    #[command(name = "custom-stream-connector", display_order = 38)]
    CustomStreamConnector {
        #[command(subcommand)]
        command: custom_stream_connector::CustomStreamConnectorCommand,
    },
    /// Manage producer-side Fabric shares
    #[command(display_order = 38)]
    Share {
        #[command(subcommand)]
        command: share::ShareCommand,
    },
    /// Manage consumer-side Fabric Share Subscriptions
    #[command(name = "share-subscription", display_order = 38)]
    ShareSubscription {
        #[command(subcommand)]
        command: share_subscription::ShareSubscriptionCommand,
    },
    /// Retrieve organizational knowledge through Microsoft IQ
    #[command(name = "microsoft-iq", display_order = 38)]
    MicrosoftIq {
        #[command(subcommand)]
        command: microsoft_iq::MicrosoftIqCommand,
    },
    /// Manage Fabric Playbooks
    #[command(display_order = 38)]
    Playbook {
        #[command(subcommand)]
        command: playbook::PlaybookCommand,
    },
    /// Manage Mounted Data Factories (ADF integration)
    #[command(display_order = 38)]
    MountedDataFactory {
        #[command(subcommand)]
        command: mounted_data_factory::MountedDataFactoryCommand,
    },
    /// Manage user data functions
    #[command(display_order = 39)]
    UserDataFunction {
        #[command(subcommand)]
        command: user_data_function::UserDataFunctionCommand,
    },
    /// Manage variable libraries (shared variables)
    #[command(visible_alias = "var-lib", display_order = 46)]
    VariableLibrary {
        #[command(subcommand)]
        command: variable_library::VariableLibraryCommand,
    },
    /// Manage maps (geospatial)
    #[command(display_order = 47)]
    Map {
        #[command(subcommand)]
        command: map::MapCommand,
    },
    /// Manage plans (connected planning)
    #[command(display_order = 69)]
    Plan {
        #[command(subcommand)]
        command: plan::PlanCommand,
    },
    /// Manage workspace Monitoring items and Fabric data collection
    #[command(display_order = 69)]
    Monitoring {
        #[command(subcommand)]
        command: monitoring::MonitoringCommand,
    },
    /// Manage governance policy sets and policy rules
    #[command(display_order = 71)]
    PolicySet {
        #[command(subcommand)]
        command: policy_set::PolicySetCommand,
    },
    /// Manage Fabric managed identity items
    #[command(display_order = 72)]
    ManagedIdentity {
        #[command(subcommand)]
        command: managed_identity::ManagedIdentityCommand,
    },
    /// Manage Power BI Goals scorecards (Power BI Metrics, not a Fabric item)
    #[command(display_order = 70)]
    Scorecard {
        #[command(subcommand)]
        command: scorecard::ScorecardCommand,
    },
    /// Manage graph query sets
    #[command(display_order = 48)]
    GraphQuerySet {
        #[command(subcommand)]
        command: graph_query_set::GraphQuerySetCommand,
    },
    /// Manage graph models (knowledge graph)
    #[command(display_order = 49)]
    GraphModel {
        #[command(subcommand)]
        command: graph_model::GraphModelCommand,
    },
    /// Manage mirrored catalogs (Unity Catalog mirroring)
    #[command(display_order = 52)]
    MirroredCatalog {
        #[command(subcommand)]
        command: mirrored_catalog::MirroredCatalogCommand,
    },
    /// Manage mirrored Azure Databricks catalogs
    #[command(display_order = 53)]
    MirroredDatabricksCatalog {
        #[command(subcommand)]
        command: mirrored_databricks_catalog::MirroredDatabricksCatalogCommand,
    },
    /// Manage mirrored Google Lakehouse runtime catalogs (Google BigLake/Iceberg mirroring)
    #[command(display_order = 53)]
    MirroredGoogleLakehouseCatalog {
        #[command(subcommand)]
        command: mirrored_google_lakehouse_catalog::MirroredGoogleLakehouseCatalogCommand,
    },
    /// Manage warehouse snapshots
    #[command(display_order = 54)]
    WarehouseSnapshot {
        #[command(subcommand)]
        command: warehouse_snapshot::WarehouseSnapshotCommand,
    },
    /// Manage paginated reports
    #[command(display_order = 55)]
    PaginatedReport {
        #[command(subcommand)]
        command: paginated_report::PaginatedReportCommand,
    },
    /// Manage dashboards (Power BI)
    #[command(display_order = 56)]
    Dashboard {
        #[command(subcommand)]
        command: dashboard::DashboardCommand,
    },
    /// Manage datamarts (Power BI)
    #[command(display_order = 57)]
    Datamart {
        #[command(subcommand)]
        command: datamart::DatamartCommand,
    },
    /// Manage mirrored warehouses
    #[command(display_order = 58)]
    MirroredWarehouse {
        #[command(subcommand)]
        command: mirrored_warehouse::MirroredWarehouseCommand,
    },
    /// Manage anomaly detectors
    #[command(display_order = 59)]
    AnomalyDetector {
        #[command(subcommand)]
        command: anomaly_detector::AnomalyDetectorCommand,
    },
    /// Manage Apache Airflow jobs (DAGs, environments, pools)
    #[command(display_order = 60)]
    ApacheAirflowJob {
        #[command(subcommand)]
        command: apache_airflow_job::ApacheAirflowJobCommand,
    },
    /// Manage app backends (Power Apps backend services) [preview]
    #[command(
        name = "app-backend",
        visible_alias = "rayfin-app",
        visible_alias = "data-app",
        display_order = 61
    )]
    AppBackend {
        #[command(subcommand)]
        command: app_backend::AppBackendCommand,
    },
    /// Manage Azure Databricks storage items (Fabric integration with Azure Databricks)
    #[command(name = "azure-databricks-storage", display_order = 62)]
    AzureDatabricksStorage {
        #[command(subcommand)]
        command: azure_databricks_storage::AzureDatabricksStorageCommand,
    },
    /// Manage data build tool jobs (dbt-style transformations) [preview]
    #[command(
        name = "data-build-tool-job",
        visible_alias = "dbt-job",
        visible_alias = "dbt",
        display_order = 63
    )]
    DataBuildToolJob {
        #[command(subcommand)]
        command: data_build_tool_job::DataBuildToolJobCommand,
    },
    /// Manage org apps (organizational Power Apps)
    #[command(name = "org-app", display_order = 64)]
    OrgApp {
        #[command(subcommand)]
        command: org_app::OrgAppCommand,
    },
    /// Manage org app audiences (audience definitions for org apps)
    #[command(name = "org-app-audience", display_order = 65)]
    OrgAppAudience {
        #[command(subcommand)]
        command: org_app_audience::OrgAppAudienceCommand,
    },

    // ── Integration ──────────────────────────────────────────────────────
    /// Manage gateways (on-premises, `VNet`, members, role assignments)
    #[command(display_order = 45)]
    Gateway {
        #[command(subcommand)]
        command: gateway::GatewayCommand,
    },
    /// Manage Git integration (connect, commit, pull, status)
    #[command(display_order = 40)]
    Git {
        #[command(subcommand)]
        command: git::GitCommand,
    },
    /// Manage connections (cloud, on-premises, virtual network)
    #[command(display_order = 41)]
    Connection {
        #[command(subcommand)]
        command: connection::ConnectionCommand,
    },
    /// Manage deployment plan items (ordered CI/CD orchestration)
    #[command(name = "deployment-plan", display_order = 42)]
    DeploymentPlan {
        #[command(subcommand)]
        command: deployment_plan::DeploymentPlanCommand,
    },
    /// Manage deployment pipelines (CI/CD stages, deploy items)
    #[command(display_order = 43)]
    DeploymentPipeline {
        #[command(subcommand)]
        command: deployment_pipeline::DeploymentPipelineCommand,
    },
    /// Manage domains (organize workspaces into business domains)
    #[command(display_order = 43)]
    Domain {
        #[command(subcommand)]
        command: domain::DomainCommand,
    },
    /// Deploy item definitions from a local directory to a workspace
    #[command(display_order = 44)]
    Deploy {
        #[command(subcommand)]
        command: deploy::DeployCommand,
    },
    /// Manage item job scheduling (run, cancel, schedules)
    #[command(display_order = 45)]
    JobScheduler {
        #[command(subcommand)]
        command: job_scheduler::JobSchedulerCommand,
    },

    // ── Security & Governance ────────────────────────────────────────────
    /// List and resolve sensitivity labels (from Microsoft Purview via Graph API)
    #[command(display_order = 49)]
    Label {
        #[command(subcommand)]
        command: label::LabelCommand,
    },
    /// Manage `OneLake` data access roles (row/column-level security)
    #[command(display_order = 50)]
    OnelakeSecurity {
        #[command(subcommand)]
        command: onelake_security::OnelakeSecurityCommand,
    },
    /// Manage workspace managed private endpoints
    #[command(display_order = 51)]
    ManagedPrivateEndpoint {
        #[command(subcommand)]
        command: managed_private_endpoint::ManagedPrivateEndpointCommand,
    },

    // ── Configuration ────────────────────────────────────────────────────
    /// Manage authentication
    #[command(display_order = 60)]
    Auth {
        #[command(subcommand)]
        command: auth::AuthCommand,
    },
    /// Manage saved configuration profiles
    #[command(display_order = 61)]
    Profile {
        #[command(subcommand)]
        command: profile::ProfileCommand,
    },
    /// Manage local job receipts
    #[command(display_order = 62)]
    Jobs {
        #[command(subcommand)]
        command: jobs::JobsCommand,
    },
    /// Report CLI friction or issues for improvement
    #[command(display_order = 63)]
    Feedback {
        #[command(subcommand)]
        command: feedback::FeedbackCommand,
    },
    /// Check long-running operation status and results
    #[command(name = "operation", display_order = 63)]
    Lro {
        #[command(subcommand)]
        command: lro::LroCommand,
    },
    /// Send raw REST requests to the Fabric API (like `az rest`)
    #[command(display_order = 64)]
    Rest {
        #[command(subcommand)]
        command: rest::RestCommand,
    },
    /// Upgrade fabio to the latest release from GitHub
    #[command(display_order = 66)]
    Upgrade {
        /// Only check if an update is available (don't install)
        #[arg(long)]
        check: bool,
        /// Install a specific version (e.g., 0.24.0)
        #[arg(long = "target-version")]
        target_version: Option<String>,
    },
    /// Generate shell completion scripts
    #[command(display_order = 67)]
    Completions {
        /// Shell to generate completions for
        #[arg(value_enum)]
        shell: clap_complete::Shell,
    },
    /// MCP (Model Context Protocol) server for native agent integration
    #[command(display_order = 68)]
    Mcp {
        #[command(subcommand)]
        command: crate::commands::mcp::McpCommand,
    },
}

#[cfg(test)]
mod collision_tests {
    use std::collections::{BTreeSet, HashSet};

    use clap::CommandFactory;

    use super::Cli;

    /// Collect the long and short names of every GLOBAL argument on the root command.
    fn global_names(cmd: &clap::Command) -> (HashSet<String>, HashSet<char>) {
        let mut longs = HashSet::new();
        let mut shorts = HashSet::new();
        for a in cmd.get_arguments() {
            if a.is_global_set() {
                if let Some(l) = a.get_long() {
                    longs.insert(l.to_string());
                }
                if let Some(s) = a.get_short() {
                    shorts.insert(s);
                }
            }
        }
        (longs, shorts)
    }

    /// Walk subcommands iteratively; record any NON-global argument whose long or
    /// short name collides with a global flag. Such a flag makes the global
    /// silently capture the value (e.g. `--query` fed the GQL string into the
    /// global `JMESPath` projection), corrupting output.
    fn find_collisions(
        root: &clap::Command,
        glongs: &HashSet<String>,
        gshorts: &HashSet<char>,
    ) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        // Iterative worklist (path, command) with a depth guard to avoid any
        // pathological recursion in the auto-generated command tree.
        let mut stack: Vec<(String, &clap::Command, u32)> = vec![("fabio".to_string(), root, 0)];
        while let Some((path, cmd, depth)) = stack.pop() {
            if depth > 8 {
                continue;
            }
            for sub in cmd.get_subcommands() {
                let name = sub.get_name();
                if name == "help" {
                    continue; // auto-generated, mirrors siblings
                }
                let subpath = format!("{path} {name}");
                for a in sub.get_arguments() {
                    if a.is_global_set() {
                        continue;
                    }
                    if let Some(l) = a.get_long()
                        && glongs.contains(l)
                    {
                        out.insert(format!("`{subpath}`: --{l} collides with the global --{l}"));
                    }
                    if let Some(s) = a.get_short()
                        && gshorts.contains(&s)
                    {
                        out.insert(format!("`{subpath}`: -{s} collides with the global -{s}"));
                    }
                }
                stack.push((subpath, sub, depth + 1));
            }
        }
        out
    }

    /// No subcommand may define a flag whose long/short name shadows a global
    /// flag. Regression guard for the `graph-model execute-query --query` bug.
    #[test]
    fn no_subcommand_flag_collides_with_global() {
        // Build the full command tree on a large-stack thread: the derived
        // `Cli::command()` for 77 groups is deep enough to overflow the default
        // 2 MB test-thread stack.
        let collisions = std::thread::Builder::new()
            .stack_size(32 * 1024 * 1024)
            .spawn(|| {
                let cmd = Cli::command();
                let (glongs, gshorts) = global_names(&cmd);
                find_collisions(&cmd, &glongs, &gshorts)
            })
            .expect("spawn audit thread")
            .join()
            .expect("audit thread panicked");
        assert!(
            collisions.is_empty(),
            "Flag collisions with global flags found ({} total):\n{}",
            collisions.len(),
            collisions.into_iter().collect::<Vec<_>>().join("\n")
        );
    }
}
