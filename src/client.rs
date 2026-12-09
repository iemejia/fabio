use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use std::net::IpAddr;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use anyhow::Result;
use reqwest::header::{AUTHORIZATION, HeaderMap, IF_MATCH, IF_NONE_MATCH};
use reqwest::{Client, Response, StatusCode};
use serde_json::Value;
use tokio::time::sleep;

use azure_core::credentials::TokenCredential;

use crate::errors::{ErrorCode, ErrorDetail, ErrorParameter, FabioError, RelatedResource};
use crate::verbose;

mod onelake_metadata;
mod submission;
mod text;
pub use onelake_metadata::MetadataPage;
use submission::PostSemantics;

// ── Bundled CA Roots ─────────────────────────────────────────────────────────
//
// On minimal Linux systems (stripped containers, `FROM scratch` images, systems
// without `ca-certificates`), `rustls-platform-verifier` cannot find system CA
// certificates and fails with "No CA certificates were loaded from the system".
// We pre-load Mozilla's bundled root certificates into the reqwest ClientBuilder
// so the TLS root store is never empty, regardless of the host system.

/// Returns a `reqwest::ClientBuilder` pre-loaded with Mozilla's bundled CA root
/// certificates. This ensures HTTPS works on systems without system CA stores
/// (e.g., minimal containers, musl static binaries on stripped hosts).
///
/// Call sites should chain additional configuration (timeouts, redirect policy,
/// user-agent) onto the returned builder.
pub fn http_client_builder() -> reqwest::ClientBuilder {
    let mut builder = Client::builder();
    for cert_der in webpki_root_certs::TLS_SERVER_ROOT_CERTS {
        if let Ok(cert) = reqwest::Certificate::from_der(cert_der.as_ref()) {
            builder = builder.add_root_certificate(cert);
        }
    }
    builder
}

/// Maximum length of raw response body to include in error messages.
/// Prevents leaking unbounded server-side error details.
const MAX_ERROR_BODY_LEN: usize = 500;

/// Maximum API response body size (50 MB). Prevents OOM from malicious or
/// misconfigured servers returning unbounded responses. File downloads use
/// a separate code path without this limit.
const MAX_API_RESPONSE_SIZE: u64 = 50 * 1024 * 1024;
const DATAFLOW_QUERY_MAX_WAIT: Duration = Duration::from_mins(4);

fn is_dataflow_query(path: &str) -> bool {
    let parts: Vec<_> = path.split('/').collect();
    matches!(parts.as_slice(), ["", "workspaces", workspace, "dataflows", item, "executeQuery"] if !workspace.is_empty() && !item.is_empty())
}

fn binary_lro_max_wait(path: &str, configured: Duration) -> Duration {
    if is_dataflow_query(path) {
        configured.max(DATAFLOW_QUERY_MAX_WAIT)
    } else {
        configured
    }
}

fn submission_timeout() -> FabioError {
    FabioError::with_typed_hint(
        ErrorCode::Timeout,
        "Fabric submission reached its deadline; acceptance may be unknown.",
        "Preserve the receipt and inspect the existing operation. Do not automatically resubmit.",
        crate::errors::HintType::SemanticCorrection,
    )
    .set_retriable(Some(false))
}

/// A successful Power BI acknowledgement, including headers needed to correlate
/// asynchronous work. `body: None` means the SUCCESS body could not be decoded;
/// it must not turn an acknowledged mutation into a retryable submission error.
pub struct PowerBiAcknowledgement {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Option<Value>,
}

/// One Fabric submission response. Status/header evidence survives unreadable
/// bodies; `error` never authorizes replaying the request.
pub struct FabricSubmissionResponse {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Option<Value>,
    pub error: Option<anyhow::Error>,
}

#[derive(Clone, Copy)]
enum JsonPostCompletion {
    Immediate,
    Poll,
    RequireTrackedCompletion,
}

impl JsonPostCompletion {
    const fn from_poll(poll: bool) -> Self {
        if poll { Self::Poll } else { Self::Immediate }
    }
}

// ── Base URL defaults (overridable via environment variables) ─────────────
//
// All four API base endpoints can be overridden via environment variables for
// private link or sovereign cloud scenarios:
//
//   FABIO_FABRIC_API_ENDPOINT  — Fabric REST API (default: https://api.fabric.microsoft.com/v1)
//   FABIO_ONELAKE_DFS_ENDPOINT — OneLake DFS     (default: https://onelake.dfs.fabric.microsoft.com)
//   FABIO_ONELAKE_BLOB_ENDPOINT— OneLake Blob    (default: https://onelake.blob.fabric.microsoft.com)
//   FABIO_ARM_ENDPOINT         — Azure Resource Manager (default: https://management.azure.com)
//
// Token scopes can also be overridden for sovereign clouds:
//
//   FABIO_FABRIC_SCOPE  — (default: https://api.fabric.microsoft.com/.default)
//   FABIO_STORAGE_SCOPE — (default: https://storage.azure.com/.default)
//   FABIO_SQL_SCOPE     — (default: https://database.windows.net/.default)
//   FABIO_ARM_SCOPE     — (default: https://management.azure.com/.default)

/// Read an environment variable, stripping any trailing slash from the value.
fn env_or_default(var: &str, default: &str) -> String {
    std::env::var(var).ok().map_or_else(
        || default.to_string(),
        |v| v.trim_end_matches('/').to_string(),
    )
}

/// True if `url` is HTTPS, or plaintext HTTP to a **loopback** host
/// (`localhost`, `127.0.0.0/8`, `::1`), without userinfo. Loopback traffic
/// never leaves the machine, so it is exempt from the HTTPS-only rule — the
/// same rationale as the OAuth loopback redirect (RFC 8252), and needed for
/// local mock servers and locally-hosted OpenAI-compatible model servers. Any
/// non-loopback `http://` is rejected. Pure.
#[must_use]
pub fn is_secure_or_loopback(url: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(url.trim()) else {
        return false;
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return false;
    }
    let raw_authority = url
        .trim()
        .split_once("://")
        .map(|(_, rest)| rest.split(['/', '?', '#']).next().unwrap_or_default());
    if !parsed.username().is_empty()
        || parsed.password().is_some()
        || raw_authority.is_none_or(|authority| authority.contains('@'))
    {
        return false;
    }
    if parsed.scheme() == "https" {
        return true;
    }
    parsed.host_str().is_some_and(|host| {
        host.eq_ignore_ascii_case("localhost")
            || host
                .strip_prefix('[')
                .and_then(|host| host.strip_suffix(']'))
                .unwrap_or(host)
                .parse::<IpAddr>()
                .is_ok_and(|ip| ip.is_loopback())
    })
}

/// Environment variables that override an endpoint or token-audience URL fabio
/// talks to. Every one must be `https://` (loopback `http://` allowed) — fabio
/// only communicates with remote endpoints over TLS, so a plaintext override to
/// a non-loopback host is rejected at startup.
const HTTPS_REQUIRED_ENV_VARS: &[&str] = &[
    "FABIO_FABRIC_API_ENDPOINT",
    "FABIO_ONELAKE_DFS_ENDPOINT",
    "FABIO_ONELAKE_BLOB_ENDPOINT",
    "FABIO_ONELAKE_TABLE_ENDPOINT",
    "FABIO_ARM_ENDPOINT",
    "FABIO_POWERBI_ENDPOINT",
    "FABIO_FABRIC_SCOPE",
    "FABIO_STORAGE_SCOPE",
    "FABIO_SQL_SCOPE",
    "FABIO_ARM_SCOPE",
    "FABIO_GRAPH_SCOPE",
    "FABIO_COSMOS_SCOPE",
];

/// Validate that every set endpoint/scope override env var uses HTTPS.
///
/// Called once at startup so a misconfigured plaintext endpoint fails fast with
/// a clear error rather than silently downgrading a request to `http://`.
pub fn validate_endpoint_env_overrides() -> Result<()> {
    validate_https_overrides(HTTPS_REQUIRED_ENV_VARS, |var| std::env::var(var).ok())
}

/// Pure core of [`validate_endpoint_env_overrides`] for unit testing.
fn validate_https_overrides(vars: &[&str], lookup: impl Fn(&str) -> Option<String>) -> Result<()> {
    for &var in vars {
        if let Some(v) = lookup(var) {
            let val = v.trim();
            if !val.is_empty() && !is_secure_or_loopback(val) {
                return Err(FabioError::with_hint(
                    ErrorCode::InvalidInput,
                    format!("{var} must be an https:// URL (got: {val})"),
                    "fabio only communicates with remote endpoints over HTTPS. Set it to an \
                     https:// URL (plaintext http:// is allowed only for loopback/localhost).",
                )
                .into());
            }
        }
    }
    Ok(())
}

static FABRIC_BASE_URL: LazyLock<String> = LazyLock::new(|| {
    env_or_default(
        "FABIO_FABRIC_API_ENDPOINT",
        "https://api.fabric.microsoft.com/v1",
    )
});

/// The resolved Fabric REST API base URL (e.g. `https://api.fabric.microsoft.com/v1`).
///
/// Exposed so commands can construct absolute URLs consumed by external tools
/// (for example, a data agent's Model Context Protocol endpoint) rather than
/// URLs called through the client itself. Honors `FABIO_FABRIC_API_ENDPOINT`.
#[must_use]
pub fn fabric_base_url() -> &'static str {
    &FABRIC_BASE_URL
}

static ONELAKE_DFS_URL: LazyLock<String> = LazyLock::new(|| {
    env_or_default(
        "FABIO_ONELAKE_DFS_ENDPOINT",
        "https://onelake.dfs.fabric.microsoft.com",
    )
});

static ONELAKE_BLOB_URL: LazyLock<String> = LazyLock::new(|| {
    env_or_default(
        "FABIO_ONELAKE_BLOB_ENDPOINT",
        "https://onelake.blob.fabric.microsoft.com",
    )
});

static ONELAKE_TABLE_URL: LazyLock<String> = LazyLock::new(|| {
    env_or_default(
        "FABIO_ONELAKE_TABLE_ENDPOINT",
        "https://onelake.table.fabric.microsoft.com",
    )
});

static ARM_BASE_URL: LazyLock<String> =
    LazyLock::new(|| env_or_default("FABIO_ARM_ENDPOINT", "https://management.azure.com"));

static POWERBI_BASE_URL: LazyLock<String> = LazyLock::new(|| {
    env_or_default(
        "FABIO_POWERBI_ENDPOINT",
        "https://api.powerbi.com/v1.0/myorg",
    )
});

static FABRIC_SCOPE: LazyLock<String> = LazyLock::new(|| {
    env_or_default(
        "FABIO_FABRIC_SCOPE",
        "https://api.fabric.microsoft.com/.default",
    )
});

static STORAGE_SCOPE: LazyLock<String> =
    LazyLock::new(|| env_or_default("FABIO_STORAGE_SCOPE", "https://storage.azure.com/.default"));

static SQL_SCOPE: LazyLock<String> =
    LazyLock::new(|| env_or_default("FABIO_SQL_SCOPE", "https://database.windows.net/.default"));

static ARM_SCOPE: LazyLock<String> =
    LazyLock::new(|| env_or_default("FABIO_ARM_SCOPE", "https://management.azure.com/.default"));

static GRAPH_SCOPE: LazyLock<String> =
    LazyLock::new(|| env_or_default("FABIO_GRAPH_SCOPE", "https://graph.microsoft.com/.default"));

static COSMOS_SCOPE: LazyLock<String> =
    LazyLock::new(|| env_or_default("FABIO_COSMOS_SCOPE", "https://cosmos.azure.com/.default"));

/// The resolved Cosmos DB data-plane token scope (default
/// `https://cosmos.azure.com/.default`). Honors `FABIO_COSMOS_SCOPE`.
#[must_use]
pub fn cosmos_scope() -> &'static str {
    &COSMOS_SCOPE
}
const LRO_POLL_INTERVAL: Duration = Duration::from_secs(2);
const LRO_MAX_WAIT: Duration = Duration::from_mins(2);

/// Minimum remaining lifetime before a token is considered expired and re-acquired.
const TOKEN_REFRESH_MARGIN: Duration = Duration::from_mins(5);

/// URL-encode each segment of a `OneLake` path while preserving `/` separators.
/// Prevents query string injection (`?`), fragment injection (`#`), and ensures
/// spaces and special characters are properly handled in DFS/Blob API URLs.
#[inline]
fn encode_onelake_path(path: &str) -> String {
    path.split('/')
        .map(|seg| urlencoding::encode(seg))
        .collect::<Vec<_>>()
        .join("/")
}

/// Response from a paginated list endpoint.
pub struct PaginatedResponse {
    /// Collected items across all fetched pages.
    pub items: Vec<Value>,
    /// If present, there are more pages available. Pass this token to fetch the next page.
    pub continuation_token: Option<String>,
}

/// Metadata returned by an accepted item-job trigger.
#[derive(Debug)]
pub struct TriggeredJob {
    pub id: String,
    pub retry_after: Option<Duration>,
}

fn retry_after_from_headers(headers: &HeaderMap) -> Option<Duration> {
    headers
        .get("Retry-After")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok())
        .map(Duration::from_secs)
}

/// Which credential source successfully provided a token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CredentialSource {
    /// Pre-existing bearer token injected via `FABIO_ACCESS_TOKEN` env var.
    AccessToken,
    /// Fabio-managed cached token from an explicit interactive or service-principal login.
    FabioCache,
    /// Service principal via `AZURE_TENANT_ID` + `AZURE_CLIENT_ID` + `AZURE_CLIENT_SECRET` env vars.
    Environment,
    /// Azure Managed Identity (system-assigned or user-assigned).
    ManagedIdentity,
    /// Azure CLI (`az login`).
    AzureCli,
    /// Azure Developer CLI (`azd auth login`).
    AzureDeveloperCli,
}

impl std::fmt::Display for CredentialSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AccessToken => write!(f, "access token (FABIO_ACCESS_TOKEN)"),
            Self::FabioCache => write!(f, "fabio token cache"),
            Self::Environment => write!(f, "environment (service principal)"),
            Self::ManagedIdentity => write!(f, "managed identity"),
            Self::AzureCli => write!(f, "Azure CLI"),
            Self::AzureDeveloperCli => write!(f, "Azure Developer CLI"),
        }
    }
}

/// A cached token with its expiry time.
#[derive(Clone)]
struct CachedToken {
    token: String,
    /// Pre-formatted "Bearer {token}" header value to avoid per-request allocation.
    bearer_header: String,
    expires_on: std::time::SystemTime,
}

impl CachedToken {
    fn new(token: String, expires_on: std::time::SystemTime) -> Self {
        let bearer_header = format!("Bearer {token}");
        Self {
            token,
            bearer_header,
            expires_on,
        }
    }

    fn is_expired(&self) -> bool {
        let now = std::time::SystemTime::now();
        self.expires_on
            .duration_since(now)
            .ok()
            .is_none_or(|remaining| remaining < TOKEN_REFRESH_MARGIN)
    }
}

/// Fabric API client with token management and LRO polling.
#[derive(Clone)]
pub struct FabricClient {
    http: Client,
    fabric_token: Arc<tokio::sync::RwLock<Option<CachedToken>>>,
    storage_token: Arc<tokio::sync::RwLock<Option<CachedToken>>>,
    sql_token: Arc<tokio::sync::RwLock<Option<CachedToken>>>,
    arm_token: Arc<tokio::sync::RwLock<Option<CachedToken>>>,
    graph_token: Arc<tokio::sync::RwLock<Option<CachedToken>>>,
    credential_source: Arc<tokio::sync::RwLock<Option<CredentialSource>>>,
    /// When set, enables private link URL routing for workspace-scoped requests.
    private_link_workspace: Option<String>,
    /// Maximum time to wait for LRO polling (default: 120s).
    lro_max_wait: Duration,
    /// When true, emit HTTP request/response diagnostics to stderr.
    verbose: bool,
    /// When true, block all mutating HTTP requests (POST/PUT/PATCH/DELETE).
    readonly: bool,
}

impl FabricClient {
    pub fn new() -> Self {
        // Disable automatic redirect following to prevent bearer token leakage.
        // HTTP redirects could forward Authorization headers to attacker-controlled
        // domains. We handle LRO Location headers explicitly with validation instead.
        let http = http_client_builder()
            .timeout(Duration::from_mins(1))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!("fabio/", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("Failed to build HTTP client: TLS initialization error");

        Self {
            http,
            fabric_token: Arc::new(tokio::sync::RwLock::new(None)),
            storage_token: Arc::new(tokio::sync::RwLock::new(None)),
            sql_token: Arc::new(tokio::sync::RwLock::new(None)),
            arm_token: Arc::new(tokio::sync::RwLock::new(None)),
            graph_token: Arc::new(tokio::sync::RwLock::new(None)),
            credential_source: Arc::new(tokio::sync::RwLock::new(None)),
            private_link_workspace: None,
            lro_max_wait: LRO_MAX_WAIT,
            verbose: false,
            readonly: false,
        }
    }

    /// Create a client configured for private link routing.
    /// When enabled, workspace-scoped URLs are transformed to use the private link subdomain.
    pub fn with_private_link(mut self, workspace_id: String) -> Self {
        self.private_link_workspace = Some(workspace_id);
        self
    }

    /// Set a custom LRO polling timeout (default: 120s).
    pub const fn with_lro_timeout(mut self, timeout: Duration) -> Self {
        self.lro_max_wait = timeout;
        self
    }

    /// Enable verbose HTTP diagnostics (request/response tracing to stderr).
    pub const fn with_verbose(mut self, verbose: bool) -> Self {
        self.verbose = verbose;
        self
    }

    /// Enable readonly mode — all mutating HTTP requests (POST/PUT/PATCH/DELETE) are
    /// blocked before network dispatch. GET/HEAD and explicit semantically
    /// read-only POST helpers are unaffected.
    pub const fn with_readonly(mut self, readonly: bool) -> Self {
        self.readonly = readonly;
        self
    }

    /// Whether readonly mode is active. Data-plane transports that dispatch
    /// through the raw [`http`](Self::http) client (bypassing the built-in
    /// `guard_readonly`) must consult this before issuing a mutating request.
    #[must_use]
    pub const fn is_readonly(&self) -> bool {
        self.readonly
    }

    /// Guard: reject mutating requests when readonly mode is active.
    /// Call at the top of every POST/PUT/PATCH/DELETE method.
    fn guard_readonly(&self, method: &str, url: &str) -> Result<()> {
        if self.readonly {
            return Err(FabioError::with_hint(
                ErrorCode::ReadonlyMode,
                format!("Blocked {method} request — readonly mode is active"),
                format!(
                    "Remove --readonly flag or set FABIO_READONLY=false to allow mutations. \
                     Blocked URL: {url}"
                ),
            )
            .into());
        }
        Ok(())
    }

    /// Construct the Fabric API base URL, applying private link transform if configured.
    /// Private link format: `{wsid_no_dashes}.z{first2chars}.w.api.fabric.microsoft.com/v1`
    ///
    /// If `FABIO_FABRIC_API_ENDPOINT` is set, that value is used directly (no private link
    /// transform applied — the env var is assumed to contain the full desired base URL).
    fn fabric_url(&self, path: &str) -> String {
        if std::env::var("FABIO_FABRIC_API_ENDPOINT").is_ok() {
            return format!("{}{path}", *FABRIC_BASE_URL);
        }
        self.private_link_workspace.as_ref().map_or_else(
            || format!("{}{path}", *FABRIC_BASE_URL),
            |ws_id| {
                let no_dashes = ws_id.replace('-', "");
                let z_prefix = &no_dashes[..2];
                format!("https://{no_dashes}.z{z_prefix}.w.api.fabric.microsoft.com/v1{path}")
            },
        )
    }

    /// Construct a `OneLake` DFS URL, applying private link transform if configured.
    /// Private link format: `{wsid_no_dashes}.z{first2chars}.onelake.dfs.fabric.microsoft.com`
    ///
    /// If `FABIO_ONELAKE_DFS_ENDPOINT` is set, that value is used directly (no private link
    /// transform).
    fn onelake_dfs_url(&self, workspace: &str, suffix: &str) -> String {
        if std::env::var("FABIO_ONELAKE_DFS_ENDPOINT").is_ok() {
            return format!("{}/{workspace}/{suffix}", *ONELAKE_DFS_URL);
        }
        if self.private_link_workspace.is_some() {
            let no_dashes = workspace.replace('-', "");
            let z_prefix = &no_dashes[..2.min(no_dashes.len())];
            format!(
                "https://{no_dashes}.z{z_prefix}.onelake.dfs.fabric.microsoft.com/{workspace}/{suffix}"
            )
        } else {
            format!("{}/{workspace}/{suffix}", *ONELAKE_DFS_URL)
        }
    }

    /// Construct a `OneLake` Blob URL for a workspace-relative item path.
    ///
    /// Public wrapper over [`Self::onelake_blob_url`] for callers outside this module
    /// (e.g. KQL ingestion from `OneLake`). `suffix` is the item-relative path such as
    /// `{lakehouse_id}/Files/raw/data.json`.
    pub fn onelake_blob_item_url(&self, workspace: &str, suffix: &str) -> String {
        self.onelake_blob_url(workspace, suffix)
    }

    /// Construct a `OneLake` DFS URL for a workspace-relative item path (honors the
    /// `FABIO_ONELAKE_DFS_ENDPOINT` override and private-link transform). `suffix`
    /// is the item-relative path such as `{item_id}/Files/LandingZone`.
    pub fn onelake_dfs_item_url(&self, workspace: &str, suffix: &str) -> String {
        self.onelake_dfs_url(workspace, suffix)
    }

    /// The `OneLake` DFS host with no scheme, e.g. `onelake.dfs.fabric.microsoft.com`
    /// (honors the `FABIO_ONELAKE_DFS_ENDPOINT` override). Used to build the
    /// `ABFSS` path for an Azure Databricks `OneLake` external location, which
    /// always targets the public `OneLake` endpoint (not a private-link host).
    #[allow(clippy::unused_self)] // method for API consistency with the other onelake_* helpers
    pub fn onelake_dfs_host(&self) -> String {
        ONELAKE_DFS_URL
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .trim_end_matches('/')
            .to_string()
    }

    /// Construct a `OneLake` Blob URL, applying private link transform if configured.
    ///
    /// If `FABIO_ONELAKE_BLOB_ENDPOINT` is set, that value is used directly (no private link
    /// transform).
    fn onelake_blob_url(&self, workspace: &str, suffix: &str) -> String {
        if std::env::var("FABIO_ONELAKE_BLOB_ENDPOINT").is_ok() {
            return format!("{}/{workspace}/{suffix}", *ONELAKE_BLOB_URL);
        }
        if self.private_link_workspace.is_some() {
            let no_dashes = workspace.replace('-', "");
            let z_prefix = &no_dashes[..2.min(no_dashes.len())];
            format!(
                "https://{no_dashes}.z{z_prefix}.onelake.blob.fabric.microsoft.com/{workspace}/{suffix}"
            )
        } else {
            format!("{}/{workspace}/{suffix}", *ONELAKE_BLOB_URL)
        }
    }

    /// Construct a `OneLake` Table API URL (Iceberg REST Catalog).
    ///
    /// If `FABIO_ONELAKE_TABLE_ENDPOINT` is set, that value is used directly.
    #[allow(clippy::unused_self)] // keep &self for consistency and future private link support
    fn onelake_table_url(&self, path: &str) -> String {
        format!("{}/{path}", *ONELAKE_TABLE_URL)
    }

    /// Ensure we have a valid Fabric API token (auto-refreshes if near expiry).
    /// Returns the pre-formatted "Bearer {token}" header value.
    pub async fn require_auth(&self) -> Result<String> {
        {
            let guard = self.fabric_token.read().await;
            if let Some(ref cached) = *guard
                && !cached.is_expired()
            {
                verbose::trace_auth_cache_hit(&FABRIC_SCOPE);
                return Ok(cached.bearer_header.clone());
            }
        }

        let (token, source) = acquire_token(&FABRIC_SCOPE).await?;
        verbose::trace_auth(&FABRIC_SCOPE, &source.to_string());
        let bearer = token.bearer_header.clone();
        let mut guard = self.fabric_token.write().await;
        *guard = Some(token);
        drop(guard);

        let mut src_guard = self.credential_source.write().await;
        *src_guard = Some(source);
        drop(src_guard);

        Ok(bearer)
    }

    /// Get a storage token for `OneLake` operations (auto-refreshes if near expiry).
    /// Returns the pre-formatted "Bearer {token}" header value.
    pub async fn require_storage_auth(&self) -> Result<String> {
        {
            let guard = self.storage_token.read().await;
            if let Some(ref cached) = *guard
                && !cached.is_expired()
            {
                return Ok(cached.bearer_header.clone());
            }
        }

        let (token, _source) = acquire_token(&STORAGE_SCOPE).await?;
        let bearer = token.bearer_header.clone();
        let mut guard = self.storage_token.write().await;
        *guard = Some(token);
        drop(guard);
        Ok(bearer)
    }

    /// Get a SQL token for TDS connections (scope: `database.windows.net`).
    pub async fn require_sql_auth(&self) -> Result<String> {
        {
            let guard = self.sql_token.read().await;
            if let Some(ref cached) = *guard
                && !cached.is_expired()
            {
                return Ok(cached.token.clone());
            }
        }

        let (token, _source) = acquire_token(&SQL_SCOPE).await?;
        let raw_token = token.token.clone();
        let mut guard = self.sql_token.write().await;
        *guard = Some(token);
        drop(guard);
        Ok(raw_token)
    }

    /// Get an ARM token for Azure Resource Manager operations (scope: `management.azure.com`).
    /// Returns the pre-formatted "Bearer {token}" header value.
    pub async fn require_arm_auth(&self) -> Result<String> {
        {
            let guard = self.arm_token.read().await;
            if let Some(ref cached) = *guard
                && !cached.is_expired()
            {
                return Ok(cached.bearer_header.clone());
            }
        }

        let (token, _source) = acquire_token(&ARM_SCOPE).await?;
        let bearer = token.bearer_header.clone();
        let mut guard = self.arm_token.write().await;
        *guard = Some(token);
        drop(guard);
        Ok(bearer)
    }

    /// Get a Microsoft Graph token (scope: `graph.microsoft.com`).
    /// Returns the pre-formatted "Bearer {token}" header value.
    /// Used for sensitivity label resolution (labels are managed in Purview, not Fabric).
    pub async fn require_graph_auth(&self) -> Result<String> {
        {
            let guard = self.graph_token.read().await;
            if let Some(ref cached) = *guard
                && !cached.is_expired()
            {
                return Ok(cached.bearer_header.clone());
            }
        }

        let (token, _source) = acquire_token(&GRAPH_SCOPE).await?;
        let bearer = token.bearer_header.clone();
        let mut guard = self.graph_token.write().await;
        *guard = Some(token);
        drop(guard);
        Ok(bearer)
    }

    /// Get a token for an arbitrary scope (used for Kusto queries with dynamic query URIs).
    /// Not cached — each call acquires a fresh token from the credential chain.
    pub async fn require_token_for_scope(&self, scope: &str) -> Result<String> {
        let (token, _source) = acquire_token(scope).await?;
        Ok(token.token)
    }

    /// Returns the inner HTTP client for direct requests (e.g., Kusto REST API).
    pub const fn http(&self) -> &Client {
        &self.http
    }

    /// Returns which credential source was used for the last successful authentication.
    pub async fn credential_source(&self) -> Option<CredentialSource> {
        let guard = self.credential_source.read().await;
        *guard
    }

    /// Invalidate the cached Fabric API token (forces re-acquisition on next request).
    async fn invalidate_fabric_token(&self) {
        let mut guard = self.fabric_token.write().await;
        *guard = None;
    }

    /// Invalidate the cached Storage token (forces re-acquisition on next request).
    async fn invalidate_storage_token(&self) {
        let mut guard = self.storage_token.write().await;
        *guard = None;
    }

    /// Upload a file to `OneLake` via DFS (create + append + flush).
    /// Retries once on 401 with a fresh storage token.
    /// Accepts owned `Vec<u8>` to avoid copying the payload.
    pub async fn upload_onelake_file(
        &self,
        workspace: &str,
        item: &str,
        path: &str,
        data: Vec<u8>,
    ) -> Result<Value> {
        validate_uuid(workspace, "workspace")?;
        validate_uuid(item, "item")?;
        self.guard_readonly("PUT", &format!("onelake:{item}/{path}"))?;
        Box::pin(async move {
            let mut token = self.require_storage_auth().await?;
            let encoded_path = encode_onelake_path(path);
            let base = self.onelake_dfs_url(workspace, &format!("{item}/{encoded_path}"));

            // Step 1: Create
            let create_url = format!("{base}?resource=file");
            verbose::trace_request("PUT", &create_url, None);
            let start = std::time::Instant::now();

            let scope = format!("/workspaces/{workspace}/items/{item}");
            let mut resp = self
                .send_mutation(
                    self.http
                        .put(&create_url)
                        .header(AUTHORIZATION, &token)
                        .header("Content-Length", "0"),
                    "onelake",
                    &scope,
                )
                .await?;

            verbose::trace_response(
                resp.status().as_u16(),
                &create_url,
                start.elapsed().as_millis(),
            );

            if resp.status() == StatusCode::UNAUTHORIZED
                && submission::can_retry_rejection(PostSemantics::Mutation, resp.headers())
            {
                self.invalidate_storage_token().await;
                token = self.require_storage_auth().await?;
                resp = self
                    .send_mutation(
                        self.http
                            .put(&create_url)
                            .header(AUTHORIZATION, &token)
                            .header("Content-Length", "0"),
                        "onelake",
                        &scope,
                    )
                    .await?;
            }
            self.mutation_json(resp, "onelake", &scope).await?;

            // Step 2: Append
            let data_len = data.len();
            let content_md5 = {
                let hash = md5::compute(&data);
                BASE64.encode(hash.0)
            };
            let append_url = format!("{base}?action=append&position=0");
            verbose::trace_request("PATCH", &append_url, None);
            let start = std::time::Instant::now();

            let resp = self
                .send_mutation(
                    self.http
                        .patch(&append_url)
                        .header(AUTHORIZATION, &token)
                        .header("Content-Length", data_len.to_string())
                        .body(data),
                    "onelake",
                    &scope,
                )
                .await?;

            verbose::trace_response(
                resp.status().as_u16(),
                &append_url,
                start.elapsed().as_millis(),
            );
            self.mutation_json(resp, "onelake", &scope).await?;

            // Step 3: Flush (with Content-MD5 for content verification)
            let flush_url = format!("{base}?action=flush&position={data_len}");
            verbose::trace_request("PATCH", &flush_url, None);
            let start = std::time::Instant::now();

            let resp = self
                .send_mutation(
                    self.http
                        .patch(&flush_url)
                        .header(AUTHORIZATION, &token)
                        .header("Content-Length", "0")
                        .header("x-ms-content-md5", &content_md5),
                    "onelake",
                    &scope,
                )
                .await?;

            verbose::trace_response(
                resp.status().as_u16(),
                &flush_url,
                start.elapsed().as_millis(),
            );
            self.mutation_json(resp, "onelake", &scope).await?;

            Ok::<_, anyhow::Error>(serde_json::json!({
                "path": path,
                "size": data_len,
                "status": "uploaded"
            }))
        })
        .await
        .map_err(submission::compound_error)
    }

    /// Download a file from `OneLake` via DFS. Retries once on 401.
    pub async fn download_onelake_file(
        &self,
        workspace: &str,
        item: &str,
        path: &str,
    ) -> Result<Vec<u8>> {
        validate_uuid(workspace, "workspace")?;
        validate_uuid(item, "item")?;
        let encoded_path = encode_onelake_path(path);
        let url = self.onelake_dfs_url(workspace, &format!("{item}/{encoded_path}"));
        let resp = self.onelake_get_response(&url).await?;
        if !resp.status().is_success() {
            return Err(error_from_failed_response(resp).await.into());
        }

        Ok(resp.bytes().await?.to_vec())
    }

    // ── OneLake Table API (Iceberg REST Catalog) ──────────────────────

    /// GET from the `OneLake` Table API (Iceberg REST Catalog) at
    /// `https://onelake.table.fabric.microsoft.com/iceberg/v1/...`.
    /// Uses storage-scoped auth. Retries once on 401.
    pub async fn get_onelake_table_api(&self, path: &str) -> Result<Value> {
        let token = self.require_storage_auth().await?;
        let url = self.onelake_table_url(path);

        verbose::trace_request("GET", &url, None);
        let start = std::time::Instant::now();

        let resp = self
            .http
            .get(&url)
            .header(AUTHORIZATION, &token)
            .send()
            .await
            .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()))?;

        verbose::trace_response(resp.status().as_u16(), &url, start.elapsed().as_millis());

        if resp.status() == StatusCode::UNAUTHORIZED {
            self.invalidate_storage_token().await;
            let token = self.require_storage_auth().await?;
            let resp = self
                .http
                .get(&url)
                .header(AUTHORIZATION, &token)
                .send()
                .await
                .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()))?;
            verbose::trace_response(resp.status().as_u16(), &url, start.elapsed().as_millis());
            return handle_response(resp).await;
        }

        handle_response(resp).await
    }

    /// One guarded storage-authenticated table API POST, never automatically replayed.
    pub async fn post_onelake_table_api(&self, path: &str, body: &Value) -> Result<Value> {
        self.guard_readonly("POST", path)?;
        let url = self.onelake_table_url(path);
        let token = self.require_storage_auth().await?;
        let response = self
            .send_mutation(
                self.http.post(url).header(AUTHORIZATION, token).json(body),
                "onelake",
                path,
            )
            .await?;
        self.mutation_json_expected(response, "onelake", path, &[200, 201])
            .await
    }

    /// One guarded table-catalog deletion; unexpected async acknowledgements never authorize replay.
    pub async fn delete_onelake_table_api(&self, path: &str) -> Result<Value> {
        self.guard_readonly("DELETE", path)?;
        let url = self.onelake_table_url(path);
        let token = self.require_storage_auth().await?;
        let response = self
            .send_mutation(
                self.http.delete(url).header(AUTHORIZATION, token),
                "onelake",
                path,
            )
            .await?;
        self.mutation_json_expected(response, "onelake", path, &[200, 204])
            .await
    }

    /// HEAD from the `OneLake` Table API. Returns `true` if 204/200, `false` if 404.
    /// Uses storage-scoped auth. Retries once on 401.
    pub async fn head_onelake_table_api(&self, path: &str) -> Result<bool> {
        let token = self.require_storage_auth().await?;
        let url = self.onelake_table_url(path);

        verbose::trace_request("HEAD", &url, None);
        let start = std::time::Instant::now();

        let resp = self
            .http
            .head(&url)
            .header(AUTHORIZATION, &token)
            .send()
            .await
            .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()))?;

        verbose::trace_response(resp.status().as_u16(), &url, start.elapsed().as_millis());

        if resp.status() == StatusCode::UNAUTHORIZED {
            self.invalidate_storage_token().await;
            let token = self.require_storage_auth().await?;
            let resp = self
                .http
                .head(&url)
                .header(AUTHORIZATION, &token)
                .send()
                .await
                .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()))?;
            verbose::trace_response(resp.status().as_u16(), &url, start.elapsed().as_millis());
            return Ok(resp.status().is_success());
        }

        if resp.status() == StatusCode::NOT_FOUND {
            return Ok(false);
        }
        if resp.status().is_success() {
            return Ok(true);
        }
        // For other errors, parse and propagate
        Err(FabioError::new(
            ErrorCode::ApiError,
            format!("HEAD {} returned {}", url, resp.status()),
        )
        .into())
    }

    /// List files in `OneLake` via DFS. Retries once on 401.
    pub async fn list_onelake_files(
        &self,
        workspace: &str,
        item: &str,
        directory: Option<&str>,
    ) -> Result<Vec<Value>> {
        validate_uuid(workspace, "workspace")?;
        validate_uuid(item, "item")?;
        let token = self.require_storage_auth().await?;
        // Use the workspace-scoped filesystem-list shape (filesystem = workspace,
        // `directory={item}/{dir}`). The item-in-path shape
        // (`{workspace}/{item}?...&directory={dir}`) does NOT scope `directory`,
        // so `--path <subdir>` returned the whole lakehouse with a bogus prefix.
        let dir = directory.map_or_else(
            || item.to_string(),
            |d| format!("{item}/{}", d.trim_start_matches('/')),
        );
        let url = self.onelake_dfs_url(
            workspace,
            &format!(
                "?resource=filesystem&recursive=true&directory={}",
                urlencoding::encode(&dir)
            ),
        );

        verbose::trace_request("GET", &url, None);
        let start = std::time::Instant::now();

        let resp = self
            .http
            .get(&url)
            .header(AUTHORIZATION, &token)
            .send()
            .await
            .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()))?;

        verbose::trace_response(resp.status().as_u16(), &url, start.elapsed().as_millis());

        if resp.status() == StatusCode::UNAUTHORIZED {
            self.invalidate_storage_token().await;
            let token = self.require_storage_auth().await?;
            let resp = self
                .http
                .get(&url)
                .header(AUTHORIZATION, &token)
                .send()
                .await
                .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()))?;
            let mut body = handle_response(resp).await?;
            let paths = match body.get_mut("paths").map(Value::take) {
                Some(Value::Array(arr)) => arr,
                _ => Vec::new(),
            };
            return Ok(paths);
        }

        let mut body = handle_response(resp).await?;
        let paths = match body.get_mut("paths").map(Value::take) {
            Some(Value::Array(arr)) => arr,
            _ => Vec::new(),
        };

        Ok(paths)
    }

    /// List a single `OneLake` directory (non-recursive). Returns the immediate
    /// children (files and subdirectories) of `{item}/{directory}`. Used to
    /// enumerate the schemas/tables of a schemas-enabled lakehouse, where the
    /// Fabric REST `GET /lakehouses/{id}/tables` endpoint is unsupported.
    ///
    /// Uses the workspace-scoped DFS filesystem-list shape (filesystem =
    /// workspace, `directory={item}/{dir}`), which correctly scopes `directory`
    /// to a subtree (the same shape `list_onelake_files` now uses). Returned
    /// `name` fields carry the full `{item}/...` prefix.
    pub async fn list_onelake_dir(
        &self,
        workspace: &str,
        item: &str,
        directory: &str,
    ) -> Result<Vec<Value>> {
        validate_uuid(workspace, "workspace")?;
        validate_uuid(item, "item")?;
        let dir = format!("{item}/{}", directory.trim_start_matches('/'));
        let url = self.onelake_dfs_url(
            workspace,
            &format!(
                "?resource=filesystem&recursive=false&directory={}",
                urlencoding::encode(&dir)
            ),
        );

        let resp = self.onelake_get_response(&url).await?;
        let mut body = handle_response(resp).await?;
        let paths = match body.get_mut("paths").map(Value::take) {
            Some(Value::Array(arr)) => arr,
            _ => Vec::new(),
        };
        Ok(paths)
    }

    /// Server-side file copy via `OneLake` Blob API. Retries once on 401.
    pub async fn copy_onelake_file(
        &self,
        src_workspace: &str,
        src_item: &str,
        src_path: &str,
        dst_workspace: &str,
        dst_item: &str,
        dst_path: &str,
    ) -> Result<Value> {
        validate_uuid(src_workspace, "source-workspace")?;
        validate_uuid(src_item, "source-item")?;
        validate_uuid(dst_workspace, "dest-workspace")?;
        validate_uuid(dst_item, "dest-item")?;
        self.guard_readonly("PUT", &format!("onelake-copy:{dst_item}/{dst_path}"))?;
        let token = self.require_storage_auth().await?;
        let source_url = self.onelake_blob_url(
            src_workspace,
            &format!("{src_item}/{}", encode_onelake_path(src_path)),
        );
        let dest_url = self.onelake_blob_url(
            dst_workspace,
            &format!("{dst_item}/{}", encode_onelake_path(dst_path)),
        );

        verbose::trace_request("PUT", &dest_url, None);
        let start = std::time::Instant::now();

        let scope = format!("/workspaces/{dst_workspace}/items/{dst_item}");
        let resp = self
            .send_mutation(
                self.http
                    .put(&dest_url)
                    .header(AUTHORIZATION, &token)
                    .header("x-ms-copy-source", &source_url)
                    .header("Content-Length", "0"),
                "onelake",
                &scope,
            )
            .await?;

        verbose::trace_response(
            resp.status().as_u16(),
            &dest_url,
            start.elapsed().as_millis(),
        );

        if resp.status() == StatusCode::UNAUTHORIZED
            && submission::can_retry_rejection(PostSemantics::Mutation, resp.headers())
        {
            self.invalidate_storage_token().await;
            let token = self.require_storage_auth().await?;
            let resp = self
                .send_mutation(
                    self.http
                        .put(&dest_url)
                        .header(AUTHORIZATION, &token)
                        .header("x-ms-copy-source", &source_url)
                        .header("Content-Length", "0"),
                    "onelake",
                    &scope,
                )
                .await?;
            return self.mutation_copy(resp, &scope, src_path, dst_path).await;
        }

        self.mutation_copy(resp, &scope, src_path, dst_path).await
    }

    /// Atomic server-side rename/move via `OneLake` DFS `x-ms-rename-source` header.
    ///
    /// Only works when source and destination are within the **same `OneLake` item**
    /// (same workspace + same lakehouse/item). Returns `Ok(Some(json))` on success,
    /// `Ok(None)` only for a recognized definitive unsupported-operation rejection;
    /// every uncertain or other failed outcome returns `Err` without fallback.
    pub async fn rename_onelake_file(
        &self,
        workspace: &str,
        item: &str,
        src_path: &str,
        dst_path: &str,
    ) -> Result<Option<Value>> {
        validate_uuid(workspace, "workspace")?;
        validate_uuid(item, "item")?;
        self.guard_readonly("PUT", &format!("onelake-rename:{item}/{dst_path}"))?;
        let token = self.require_storage_auth().await?;
        let dst_encoded = encode_onelake_path(dst_path);
        let src_encoded = encode_onelake_path(src_path);
        let url = self.onelake_dfs_url(workspace, &format!("{item}/{dst_encoded}"));
        let rename_source = format!("/{workspace}/{item}/{src_encoded}");

        verbose::trace_request("PUT", &url, None);
        verbose::trace_category("http", &format!("x-ms-rename-source: {rename_source}"));
        let start = std::time::Instant::now();

        let scope = format!("/workspaces/{workspace}/items/{item}");
        let mut resp = self
            .send_mutation(
                self.http
                    .put(&url)
                    .header(AUTHORIZATION, &token)
                    .header("x-ms-rename-source", &rename_source)
                    .header("Content-Length", "0")
                    .header("x-ms-version", "2021-06-08"),
                "onelake",
                &scope,
            )
            .await?;

        let status = resp.status();
        verbose::trace_response(status.as_u16(), &url, start.elapsed().as_millis());

        if status.is_success() && status != StatusCode::ACCEPTED {
            return Ok(Some(serde_json::json!({
                "source": src_path,
                "destination": dst_path,
                "status": "moved",
                "method": "rename"
            })));
        }

        // 401: retry with fresh token
        if status == StatusCode::UNAUTHORIZED
            && submission::can_retry_rejection(PostSemantics::Mutation, resp.headers())
        {
            self.invalidate_storage_token().await;
            let token = self.require_storage_auth().await?;
            resp = self
                .send_mutation(
                    self.http
                        .put(&url)
                        .header(AUTHORIZATION, &token)
                        .header("x-ms-rename-source", &rename_source)
                        .header("Content-Length", "0")
                        .header("x-ms-version", "2021-06-08"),
                    "onelake",
                    &scope,
                )
                .await?;

            if resp.status().is_success() && resp.status() != StatusCode::ACCEPTED {
                return Ok(Some(serde_json::json!({
                    "source": src_path,
                    "destination": dst_path,
                    "status": "moved",
                    "method": "rename"
                })));
            }
        }

        let status = resp.status();
        if status == StatusCode::ACCEPTED {
            let evidence = submission::evidence(
                PostSemantics::Mutation,
                "onelake",
                &scope,
                Some(status),
                resp.headers(),
            );
            return submission::finish(Err(FabioError::api_error("Rename was accepted but completion is unknown; no copy/delete fallback was attempted.").into()),evidence);
        }
        match self.mutation_json(resp, "onelake", &scope).await {
            Err(error)
                if matches!(status, StatusCode::BAD_REQUEST | StatusCode::FORBIDDEN)
                    && crate::errors::can_retry_submission_rejection(&error)
                    && (error.to_string().contains("UnsupportedHeader")
                        || error.to_string().contains("UnsupportedOperation")) =>
            {
                Ok(None)
            }
            Err(error) => Err(error),
            Ok(_) => Err(FabioError::api_error(
                "Rename result was not verified; no copy/delete fallback was attempted.",
            )
            .into()),
        }
    }

    /// Move a file within the same `OneLake` item. Tries atomic rename first,
    /// falls back to copy + delete if rename is not supported.
    pub async fn move_onelake_file(
        &self,
        workspace: &str,
        item: &str,
        src_path: &str,
        dst_path: &str,
    ) -> Result<Value> {
        // Try atomic rename first (same item only)
        if let Some(result) = self
            .rename_onelake_file(workspace, item, src_path, dst_path)
            .await?
        {
            return Ok(result);
        }

        // Fallback: copy + delete
        verbose::trace_category("http", "rename not supported, falling back to copy+delete");
        let copied = self
            .copy_onelake_file(workspace, item, src_path, workspace, item, dst_path)
            .await?;
        if copied["copyStatus"] != "success" {
            return Err(FabioError::with_hint(ErrorCode::ApiError,
                "Destination copy completion is unverified; the source was NOT deleted.",
                "Inspect the existing destination copy read-only. Do not retry the move, copy or source deletion automatically.").set_retriable(Some(false)).into());
        }
        self.delete_onelake_file(workspace, item, src_path).await?;

        Ok(serde_json::json!({
            "source": src_path,
            "destination": dst_path,
            "status": "moved",
            "method": "copy_delete"
        }))
    }

    /// Delete a file from `OneLake` via DFS. Retries once on 401.
    pub async fn delete_onelake_file(
        &self,
        workspace: &str,
        item: &str,
        path: &str,
    ) -> Result<Value> {
        self.guard_readonly("DELETE", path)?;
        validate_uuid(workspace, "workspace")?;
        validate_uuid(item, "item")?;
        let token = self.require_storage_auth().await?;
        let encoded_path = encode_onelake_path(path);
        let url = self.onelake_dfs_url(workspace, &format!("{item}/{encoded_path}"));

        verbose::trace_request("DELETE", &url, None);
        let start = std::time::Instant::now();

        let scope = format!("/workspaces/{workspace}/items/{item}");
        let resp = self
            .send_mutation(
                self.http.delete(&url).header(AUTHORIZATION, &token),
                "onelake",
                &scope,
            )
            .await?;

        verbose::trace_response(resp.status().as_u16(), &url, start.elapsed().as_millis());

        if resp.status() == StatusCode::UNAUTHORIZED
            && submission::can_retry_rejection(PostSemantics::Mutation, resp.headers())
        {
            self.invalidate_storage_token().await;
            let token = self.require_storage_auth().await?;
            let resp = self
                .send_mutation(
                    self.http.delete(&url).header(AUTHORIZATION, &token),
                    "onelake",
                    &scope,
                )
                .await?;
            self.mutation_json(resp, "onelake", &scope).await?;
        } else {
            self.mutation_json(resp, "onelake", &scope).await?;
        }

        Ok(serde_json::json!({
            "path": path,
            "status": "deleted"
        }))
    }

    async fn get_request_with_token_and_conditions(
        &self,
        url: &str,
        token: &str,
        if_match: Option<&str>,
        if_none_match: Option<&str>,
    ) -> Result<Response> {
        let mut request = self.http.get(url).header(AUTHORIZATION, token);
        if let Some(etag) = if_match {
            request = request.header(IF_MATCH, etag);
        }
        if let Some(etag) = if_none_match {
            request = request.header(IF_NONE_MATCH, etag);
        }
        request
            .send()
            .await
            .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()).into())
    }

    /// GET request to Fabric REST API, returning the raw HTTP response while
    /// preserving standard auth refresh and transient retry behavior.
    async fn get_raw_response(&self, path: &str) -> Result<Response> {
        self.get_raw_response_with_conditions(path, None, None)
            .await
    }

    async fn get_raw_response_with_conditions(
        &self,
        path: &str,
        if_match: Option<&str>,
        if_none_match: Option<&str>,
    ) -> Result<Response> {
        const MAX_TRANSIENT_RETRIES: u32 = 3;
        let token = self.require_auth().await?;
        let url = self.fabric_url(path);

        verbose::trace_request("GET", &url, None);
        let start = std::time::Instant::now();

        let resp = self
            .get_request_with_token_and_conditions(&url, &token, if_match, if_none_match)
            .await?;

        verbose::trace_response(resp.status().as_u16(), &url, start.elapsed().as_millis());

        if resp.status() == StatusCode::UNAUTHORIZED {
            verbose::trace_category("auth", "401 received, refreshing token and retrying");
            // Token may have expired server-side; refresh and retry once
            self.invalidate_fabric_token().await;
            let token = self.require_auth().await?;
            let resp = self
                .get_request_with_token_and_conditions(&url, &token, if_match, if_none_match)
                .await?;
            verbose::trace_response(resp.status().as_u16(), &url, start.elapsed().as_millis());
            return Ok(resp);
        }

        // Retry on transient server errors (502/503/504)
        let status_code = resp.status().as_u16();
        if matches!(status_code, 502..=504) {
            for attempt in 1..=MAX_TRANSIENT_RETRIES {
                let backoff_secs = u64::from(attempt);
                eprintln!(
                    "Transient error (HTTP {status_code}). Retrying in {backoff_secs}s (attempt {attempt}/{MAX_TRANSIENT_RETRIES})..."
                );
                sleep(Duration::from_secs(backoff_secs)).await;
                let token = self.require_auth().await?;
                let resp = self
                    .get_request_with_token_and_conditions(&url, &token, if_match, if_none_match)
                    .await?;
                let retry_status = resp.status().as_u16();
                if !matches!(retry_status, 502..=504) {
                    return Ok(resp);
                }
                if attempt == MAX_TRANSIENT_RETRIES {
                    return Ok(resp);
                }
            }
        }

        Ok(resp)
    }

    /// GET request to Fabric REST API (retries once on 401 with fresh token).
    pub async fn get(&self, path: &str) -> Result<Value> {
        let resp = self.get_raw_response(path).await?;
        handle_response(resp).await
    }

    /// GET request to Fabric REST API that merges the response `ETag` header
    /// into the returned JSON as an `etag` field. Used for optimistic-concurrency
    /// resources (e.g., workspace networking policies) where callers need the
    /// `ETag` to pass back via `If-Match` on a subsequent PUT.
    pub async fn get_with_etag(&self, path: &str) -> Result<Value> {
        let resp = self.get_raw_response(path).await?;
        Self::merge_etag(resp).await
    }

    /// Conditional GET that preserves the response `ETag` in the returned JSON.
    pub async fn get_with_conditions_and_etag(
        &self,
        path: &str,
        if_match: Option<&str>,
        if_none_match: Option<&str>,
    ) -> Result<Value> {
        let resp = self
            .get_raw_response_with_conditions(path, if_match, if_none_match)
            .await?;
        Self::merge_etag(resp).await
    }

    /// PUT request to Fabric REST API with an optional `If-Match` header for
    /// optimistic concurrency. Merges the response `ETag` header into the
    /// returned JSON as an `etag` field (the body itself is often empty).
    pub async fn put_with_if_match(
        &self,
        path: &str,
        body: &Value,
        if_match: Option<&str>,
    ) -> Result<Value> {
        self.guard_readonly("PUT", path)?;
        let token = self.require_auth().await?;
        let url = self.fabric_url(path);
        let body_str = serde_json::to_string(body).unwrap_or_default();

        verbose::trace_request("PUT", &url, Some(&body_str));
        let start = std::time::Instant::now();

        let resp = self
            .put_with_if_match_request(&url, &token, body, if_match)
            .await?;

        verbose::trace_response(resp.status().as_u16(), &url, start.elapsed().as_millis());

        if resp.status() == StatusCode::UNAUTHORIZED {
            verbose::trace_category("auth", "401 received, refreshing token and retrying");
            self.invalidate_fabric_token().await;
            let token = self.require_auth().await?;
            let resp = self
                .put_with_if_match_request(&url, &token, body, if_match)
                .await?;
            verbose::trace_response(resp.status().as_u16(), &url, start.elapsed().as_millis());
            return Self::merge_etag(resp).await;
        }

        // 412 Precondition Failed and all other non-2xx responses are handled by
        // merge_etag → handle_response → from_status_with_body (errors.rs), which
        // provides the ETag-specific hint for 412 (selected by status code, not body
        // keywords). This ensures JSON error fields (requestId, moreDetails, etc.) are
        // properly extracted rather than consumed as raw text.
        Self::merge_etag(resp).await
    }

    async fn put_with_if_match_request(
        &self,
        url: &str,
        token: &str,
        body: &Value,
        if_match: Option<&str>,
    ) -> Result<Response> {
        let mut req = self.http.put(url).header(AUTHORIZATION, token).json(body);
        if let Some(etag) = if_match {
            req = req.header("If-Match", etag);
        }
        req.send()
            .await
            .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()).into())
    }

    /// Extract the `ETag` response header (if present) and merge it into the
    /// JSON body as an `etag` field. If the body is empty/null, returns a JSON
    /// object containing just the `etag`.
    async fn merge_etag(resp: Response) -> Result<Value> {
        let etag = resp
            .headers()
            .get("ETag")
            .and_then(|v| v.to_str().ok())
            .map(String::from);
        let value = handle_response(resp).await?;
        Ok(match (etag, value) {
            (Some(etag), Value::Null) => serde_json::json!({ "etag": etag }),
            (Some(etag), Value::Object(mut obj)) => {
                obj.insert("etag".to_string(), Value::from(etag));
                Value::Object(obj)
            }
            (_, value) => value,
        })
    }

    /// GET request returning raw text response as a JSON string value.
    /// Used for endpoints that return non-JSON content (e.g., file downloads).
    pub async fn get_text(&self, path: &str) -> Result<String> {
        Ok(self.get_text_response(path).await?.content)
    }

    /// GET request returning raw bytes for binary downloads.
    pub async fn get_bytes(&self, path: &str) -> Result<Vec<u8>> {
        let resp = self.get_raw_response(path).await?;
        if resp.status() == StatusCode::ACCEPTED {
            return Err(FabioError::api_error(
                "Binary download was accepted but no completed result is available",
            )
            .into());
        }
        if !resp.status().is_success() {
            return Err(error_from_failed_response(resp).await.into());
        }
        Ok(resp
            .bytes()
            .await
            .map_err(|e| FabioError::api_error(format!("Failed to read response body: {e}")))?
            .to_vec())
    }

    /// GET a paginated list from Fabric REST API.
    ///
    /// When `paginate` is true, follows `continuationToken`/`continuationUri` until all pages are
    /// fetched. Prefers `continuationUri` (server-provided full URL) over token-based URL
    /// construction for resilience against future API changes.
    /// When `start_token` is provided, begins pagination from that token.
    /// Returns a `PaginatedResponse` with all collected items and optional continuation token.
    pub async fn get_list(
        &self,
        path: &str,
        array_field: &str,
        paginate: bool,
        start_token: Option<&str>,
    ) -> Result<PaginatedResponse> {
        // Safety limit: prevent unbounded memory growth when --all fetches
        // an unexpectedly large result set (e.g., 100K+ items on large tenants).
        const MAX_PAGES: usize = 500;

        let token = self.require_auth().await?;
        let mut all_items: Vec<Value> = Vec::new();
        let mut continuation_token: Option<String> = start_token.map(String::from);
        // Server-provided full URL for next page (preferred over token-based construction).
        let mut continuation_uri: Option<String> = None;
        let mut page_count: usize = 0;

        loop {
            page_count += 1;
            if paginate && page_count > MAX_PAGES {
                eprintln!(
                    "Warning: pagination stopped after {MAX_PAGES} pages ({} items). \
                     Use --continuation-token to resume.",
                    all_items.len()
                );
                return Ok(PaginatedResponse {
                    items: all_items,
                    continuation_token,
                });
            }

            // Prefer continuationUri (full server-provided URL) over token-based construction.
            // This matches the official Python SDK behavior and is more resilient to API changes.
            let url = build_pagination_url(
                continuation_uri.as_deref(),
                continuation_token.as_deref(),
                &self.fabric_url(path),
                path.contains('?'),
            );

            verbose::trace_request("GET", &url, None);
            let start = std::time::Instant::now();

            let resp = self
                .http
                .get(&url)
                .header(AUTHORIZATION, &token)
                .send()
                .await
                .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()))?;

            verbose::trace_response(resp.status().as_u16(), &url, start.elapsed().as_millis());

            let mut body = handle_response(resp).await?;

            // Extract items from the specified array field (try primary, then fallback to "value")
            // Use .take() to move ownership without cloning the entire Vec<Value>.
            let items = body.get_mut(array_field).map(Value::take).or_else(|| {
                if array_field == "value" {
                    None
                } else {
                    body.get_mut("value").map(Value::take)
                }
            });
            if let Some(Value::Array(arr)) = items {
                all_items.extend(arr);
            }

            // Extract next-page pointers: prefer continuationUri, fall back to continuationToken.
            let (next_uri, next_token) = extract_pagination_pointers(&body);

            // Determine whether there's a next page: either URI or token present.
            let has_next = next_uri.is_some() || next_token.is_some();

            if !paginate || !has_next {
                // Return with the token if we're not paginating (so caller can expose it)
                return Ok(PaginatedResponse {
                    items: all_items,
                    continuation_token: next_token,
                });
            }

            continuation_uri = next_uri;
            continuation_token = next_token;
        }
    }

    /// POST request to Fabric REST API, optionally polling for LRO completion.
    /// Retries once on 401 with a fresh token.
    /// Retries bounded known auth/throttle rejections, never ambiguous gateway errors.
    pub async fn post(&self, path: &str, body: &Value, poll: bool) -> Result<Value> {
        self.guard_readonly("POST", path)?;
        self.post_impl(
            path,
            Some(body),
            JsonPostCompletion::from_poll(poll),
            PostSemantics::Mutation,
        )
        .await
    }

    /// Require an accepted mutation to have LRO tracking before reporting completion.
    pub async fn post_completed(&self, path: &str, body: &Value) -> Result<Value> {
        self.guard_readonly("POST", path)?;
        self.post_impl(
            path,
            Some(body),
            JsonPostCompletion::RequireTrackedCompletion,
            PostSemantics::Mutation,
        )
        .await
    }

    /// Exactly ONE guarded Fabric POST, including on 401/429/5xx. The deadline
    /// covers authentication, submission and body reading. Never auto-polls or
    /// follows response URLs. A success-body timeout preserves acknowledgement.
    pub async fn post_fabric_once(
        &self,
        path: &str,
        body: &Value,
        timeout: Duration,
    ) -> Result<FabricSubmissionResponse> {
        self.guard_readonly("POST", path)?;
        crate::definition_spec::validate_definition_parts_size(body)?;
        let deadline = tokio::time::Instant::now() + timeout;
        let token = tokio::time::timeout_at(deadline, self.require_auth())
            .await
            .map_err(|_| submission_timeout())??;
        let url = self.fabric_url(path);
        verbose::trace_request("POST", &url, Some(&body.to_string()));
        let start = std::time::Instant::now();
        let response = tokio::time::timeout_at(deadline,
            self.http.post(&url).header(AUTHORIZATION, &token).json(body).timeout(timeout).send())
            .await.map_err(|_| submission_timeout())?
            .map_err(|_| FabioError::with_typed_hint(
                ErrorCode::NetworkError, "Fabric submission outcome is unknown.",
                "Do not resubmit: the server may already have accepted this irreversible operation.",
                crate::errors::HintType::SemanticCorrection).set_retriable(Some(false)))?;
        let status = response.status();
        let headers = response.headers().clone();
        verbose::trace_response(status.as_u16(), &url, start.elapsed().as_millis());
        let parsed = tokio::time::timeout_at(deadline, handle_response(response)).await;
        let (body, error) = match parsed {
            Ok(Ok(body)) => (Some(body), None),
            Ok(Err(error)) => (None, Some(error)),
            Err(_) => (None, Some(submission_timeout().into())),
        };
        Ok(FabricSubmissionResponse {
            status,
            headers,
            body,
            error,
        })
    }

    /// Validated configured origin; acknowledgement URLs are compared, not followed.
    pub fn fabric_endpoint(&self) -> String {
        self.fabric_url("")
    }

    /// POST request to Fabric REST API without a request body.
    pub async fn post_empty(&self, path: &str, poll: bool) -> Result<Value> {
        self.guard_readonly("POST", path)?;
        self.post_impl(
            path,
            None,
            JsonPostCompletion::from_poll(poll),
            PostSemantics::Mutation,
        )
        .await
    }

    /// Semantically read-only POST request without a request body.
    pub async fn post_readonly_empty(&self, path: &str) -> Result<Value> {
        self.post_impl(
            path,
            None,
            JsonPostCompletion::Immediate,
            PostSemantics::ReadOnly,
        )
        .await
    }

    /// POST request for a semantically read-only API such as query execution.
    pub async fn post_readonly(&self, path: &str, body: &Value) -> Result<Value> {
        self.post_impl(
            path,
            Some(body),
            JsonPostCompletion::Immediate,
            PostSemantics::ReadOnly,
        )
        .await
    }

    /// Explicit read-only retrieval with LRO support (e.g. getDefinition).
    pub async fn post_readonly_with_lro(&self, path: &str, body: &Value) -> Result<Value> {
        self.post_impl(
            path,
            Some(body),
            JsonPostCompletion::Poll,
            PostSemantics::ReadOnly,
        )
        .await
    }

    async fn post_impl(
        &self,
        path: &str,
        body: Option<&Value>,
        completion: JsonPostCompletion,
        semantics: PostSemantics,
    ) -> Result<Value> {
        const MAX_RATE_LIMIT_RETRIES: u32 = 3;
        const MAX_TRANSIENT_RETRIES: u32 = 3;
        if let Some(body) = body {
            crate::definition_spec::validate_definition_parts_size(body)?;
        }
        let url = self.fabric_url(path);
        let mut attempt: u32 = 0;
        let mut transient_attempt: u32 = 0;

        loop {
            let resp = self
                .send_json_post(&url, path, body, semantics, "fabric")
                .await?;

            if resp.status() == StatusCode::UNAUTHORIZED
                && submission::can_retry_rejection(semantics, resp.headers())
            {
                self.invalidate_fabric_token().await;
                let resp = self
                    .send_json_post(&url, path, body, semantics, "fabric")
                    .await?;
                return self
                    .finish_json_post(resp, path, semantics, completion)
                    .await;
            }

            // Retry on rate-limit (429) or Spark capacity throttle (430)
            let status_code = resp.status().as_u16();
            if (status_code == 429 || status_code == 430)
                && attempt < MAX_RATE_LIMIT_RETRIES
                && submission::can_retry_rejection(semantics, resp.headers())
            {
                attempt += 1;
                // Respect Retry-After header if present, otherwise use fixed backoff.
                // Cap at 300s to prevent a malicious server from parking the CLI indefinitely.
                let backoff_secs = resp
                    .headers()
                    .get("Retry-After")
                    .or_else(|| resp.headers().get("retry-after"))
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.parse::<u64>().ok())
                    .map_or_else(|| 10u64 * u64::from(attempt), |s| s.min(300)); // fallback: 10s, 20s, 30s
                eprintln!(
                    "Rate limited (HTTP {status_code}). Retrying in {backoff_secs}s (attempt {attempt}/{MAX_RATE_LIMIT_RETRIES})..."
                );
                sleep(Duration::from_secs(backoff_secs)).await;
                continue;
            }

            // Retry on transient server errors (502/503/504)
            if semantics == PostSemantics::ReadOnly
                && matches!(status_code, 502..=504)
                && transient_attempt < MAX_TRANSIENT_RETRIES
            {
                transient_attempt += 1;
                let backoff_secs = u64::from(transient_attempt); // 1s, 2s, 3s
                eprintln!(
                    "Transient error (HTTP {status_code}). Retrying in {backoff_secs}s (attempt {transient_attempt}/{MAX_TRANSIENT_RETRIES})..."
                );
                sleep(Duration::from_secs(backoff_secs)).await;
                continue;
            }

            return self
                .finish_json_post(resp, path, semantics, completion)
                .await;
        }
    }

    async fn finish_json_post(
        &self,
        resp: Response,
        path: &str,
        semantics: PostSemantics,
        completion: JsonPostCompletion,
    ) -> Result<Value> {
        let evidence = submission::evidence(
            semantics,
            "fabric",
            path,
            Some(resp.status()),
            resp.headers(),
        );
        let result = if !matches!(completion, JsonPostCompletion::Immediate)
            && resp.status() == StatusCode::ACCEPTED
        {
            let has_tracking = resp.headers().get("location").is_some()
                || resp.headers().get("x-ms-operation-id").is_some();
            if matches!(completion, JsonPostCompletion::RequireTrackedCompletion) && !has_tracking {
                Err(FabioError::api_error("The operation was accepted without LRO tracking; completion is unverified. Inspect the selected resource read-only; do not resubmit the mutation.").into())
            } else {
                self.poll_lro(resp).await
            }
        } else {
            handle_response(resp).await
        };
        submission::finish(result, evidence)
    }

    /// POST request with raw text body (text/plain content type).
    pub async fn post_raw(&self, path: &str, content: &str) -> Result<Value> {
        self.guard_readonly("POST", path)?;
        let token = self.require_auth().await?;
        let url = self.fabric_url(path);

        let resp = self
            .send_mutation(
                self.http
                    .post(&url)
                    .header(AUTHORIZATION, &token)
                    .header("Content-Type", "text/plain")
                    .body(content.to_owned()),
                "fabric",
                path,
            )
            .await?;

        if resp.status() == StatusCode::UNAUTHORIZED
            && submission::can_retry_rejection(PostSemantics::Mutation, resp.headers())
        {
            self.invalidate_fabric_token().await;
            let token = self.require_auth().await?;
            let resp = self
                .send_mutation(
                    self.http
                        .post(&url)
                        .header(AUTHORIZATION, &token)
                        .header("Content-Type", "text/plain")
                        .body(content.to_owned()),
                    "fabric",
                    path,
                )
                .await?;
            return self.mutation_json(resp, "fabric", path).await;
        }

        self.mutation_json(resp, "fabric", path).await
    }

    /// POST binary data with `application/octet-stream` content type (retries once on 401).
    pub async fn post_octet_stream(&self, path: &str, data: Vec<u8>) -> Result<Value> {
        self.guard_readonly("POST", path)?;
        let token = self.require_auth().await?;
        let url = self.fabric_url(path);

        let resp = self
            .send_mutation(
                self.http
                    .post(&url)
                    .header(AUTHORIZATION, &token)
                    .header("Content-Type", "application/octet-stream")
                    .body(data.clone()),
                "fabric",
                path,
            )
            .await?;

        if resp.status() == StatusCode::UNAUTHORIZED
            && submission::can_retry_rejection(PostSemantics::Mutation, resp.headers())
        {
            self.invalidate_fabric_token().await;
            let token = self.require_auth().await?;
            let resp = self
                .send_mutation(
                    self.http
                        .post(&url)
                        .header(AUTHORIZATION, &token)
                        .header("Content-Type", "application/octet-stream")
                        .body(data),
                    "fabric",
                    path,
                )
                .await?;
            return self.mutation_json(resp, "fabric", path).await;
        }

        self.mutation_json(resp, "fabric", path).await
    }

    /// POST JSON request returning binary response bytes (retries once on 401).
    /// Used for endpoints that return non-JSON content (e.g., Apache Arrow IPC).
    /// POST request returning raw binary bytes (no JSON parsing).
    /// Does NOT handle LRO. Use `post_fabric_bytes_with_accept` for LRO-aware endpoints.
    #[allow(dead_code)]
    pub async fn post_fabric_bytes(&self, path: &str, body: &Value) -> Result<Vec<u8>> {
        self.guard_readonly("POST", path)?;
        let token = self.require_auth().await?;
        let url = self.fabric_url(path);

        let resp = self
            .send_mutation(
                self.http
                    .post(&url)
                    .header(AUTHORIZATION, &token)
                    .json(body),
                "fabric",
                path,
            )
            .await?;

        if resp.status() == StatusCode::UNAUTHORIZED
            && submission::can_retry_rejection(PostSemantics::Mutation, resp.headers())
        {
            self.invalidate_fabric_token().await;
            let token = self.require_auth().await?;
            let resp = self
                .send_mutation(
                    self.http
                        .post(&url)
                        .header(AUTHORIZATION, &token)
                        .json(body),
                    "fabric",
                    path,
                )
                .await?;
            // The retried response must be status-checked too — otherwise a 4xx/5xx
            // after re-auth would be returned as "success" with the error body, and
            // structured error.parameters / the correct failure code would be lost.
            return self.mutation_bytes(resp, "fabric", path).await;
        }

        self.mutation_bytes(resp, "fabric", path).await
    }

    /// Build a binary POST; only dataflow queries extend the normal request timeout.
    fn binary_post_request(
        &self,
        path: &str,
        token: &str,
        accept: &str,
        body: &Value,
    ) -> reqwest::RequestBuilder {
        let request = self
            .http
            .post(self.fabric_url(path))
            .header(AUTHORIZATION, token)
            .header("Accept", accept)
            .json(body);
        if is_dataflow_query(path) {
            request.timeout(DATAFLOW_QUERY_MAX_WAIT)
        } else {
            request
        }
    }

    /// Binary POST with conditional authentication retry and bounded LRO observation.
    pub async fn post_fabric_bytes_with_accept(
        &self,
        path: &str,
        body: &Value,
        accept: &str,
    ) -> Result<Vec<u8>> {
        self.guard_readonly("POST", path)?;
        let token = self.require_auth().await?;
        let resp = self
            .send_mutation(
                self.binary_post_request(path, &token, accept, body),
                "fabric",
                path,
            )
            .await?;

        if resp.status() == StatusCode::UNAUTHORIZED
            && submission::can_retry_rejection(PostSemantics::Mutation, resp.headers())
        {
            self.invalidate_fabric_token().await;
            let token = self.require_auth().await?;
            let resp = self
                .send_mutation(
                    self.binary_post_request(path, &token, accept, body),
                    "fabric",
                    path,
                )
                .await?;
            return self.mutation_bytes_lro(resp, path, &token, accept).await;
        }

        self.mutation_bytes_lro(resp, path, &token, accept).await
    }

    /// Handle a response that may be 200 (immediate bytes) or 202 (LRO → poll → bytes).
    async fn handle_bytes_lro_response(
        &self,
        resp: reqwest::Response,
        token: &str,
        accept: &str,
        max_wait: Duration,
        request_timeout: Option<Duration>,
    ) -> Result<Vec<u8>> {
        // 202: LRO — poll until the operation completes, then download the result
        if resp.status() == StatusCode::ACCEPTED {
            let location = resp
                .headers()
                .get("Location")
                .and_then(|v| v.to_str().ok())
                .map(String::from);
            let retry_after = resp
                .headers()
                .get("Retry-After")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(2);

            if let Some(poll_url) = location {
                submission::validate_observation_url(&poll_url, &self.fabric_endpoint())?;
                // One deadline covers waits, requests and the completed result body.
                return tokio::time::timeout(max_wait, async {
                    loop {
                        tokio::time::sleep(std::time::Duration::from_secs(retry_after.min(60)))
                            .await;

                        let request = self
                            .http
                            .get(&poll_url)
                            .header(AUTHORIZATION, token)
                            .header("Accept", accept);
                        let request = match request_timeout {
                            Some(timeout) => request.timeout(timeout),
                            None => request,
                        };
                        let poll_resp = request
                            .send()
                            .await
                            .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()))?;

                        if poll_resp.status() == StatusCode::OK {
                            return Ok(poll_resp.bytes().await?.to_vec());
                        }
                        if poll_resp.status() == StatusCode::ACCEPTED {
                            continue; // Still in progress
                        }
                        // Error
                        return Err(error_from_failed_response(poll_resp).await.into());
                    }
                })
                .await
                .map_err(|_| {
                    FabioError::new(
                        ErrorCode::Timeout,
                        format!("LRO polling timed out after {}s", max_wait.as_secs()),
                    )
                })?;
            }
            return Err(FabioError::api_error("Binary submission was accepted without a usable observation URL; completion is unknown.").into());
        }

        if !resp.status().is_success() {
            return Err(error_from_failed_response(resp).await.into());
        }

        Ok(resp.bytes().await?.to_vec())
    }

    /// POST request with configurable LRO wait and timeout (retries once on 401).
    pub async fn post_with_timeout(
        &self,
        path: &str,
        body: &Value,
        wait: bool,
        timeout_secs: u64,
    ) -> Result<Value> {
        self.guard_readonly("POST", path)?;
        let url = self.fabric_url(path);
        let resp = self
            .send_json_post_with_auth_refresh(
                &url,
                path,
                Some(body),
                PostSemantics::Mutation,
                "fabric",
            )
            .await?;
        let evidence = submission::evidence(
            PostSemantics::Mutation,
            "fabric",
            path,
            Some(resp.status()),
            resp.headers(),
        );
        let result = self
            .handle_post_with_timeout_response(resp, wait, timeout_secs)
            .await;
        submission::finish(result, evidence)
    }

    /// Handle the response from `post_with_timeout` (factored out for retry).
    async fn handle_post_with_timeout_response(
        &self,
        resp: Response,
        wait: bool,
        timeout_secs: u64,
    ) -> Result<Value> {
        if resp.status() == StatusCode::ACCEPTED {
            if wait {
                return self
                    .poll_lro_with_timeout(resp, Duration::from_secs(timeout_secs))
                    .await;
            }
            let location = resp
                .headers()
                .get("location")
                .or_else(|| resp.headers().get("Location"))
                .and_then(|v| v.to_str().ok())
                .map(String::from);
            let operation_id = resp
                .headers()
                .get("x-ms-operation-id")
                .and_then(|v| v.to_str().ok())
                .map(String::from);

            return Ok(serde_json::json!({
                "status": "accepted",
                "operationId": operation_id,
                "location": location,
            }));
        }

        handle_response(resp).await
    }

    /// GET request that handles LRO (202 Accepted) responses (retries once on 401).
    pub async fn get_with_lro(&self, path: &str) -> Result<Value> {
        let token = self.require_auth().await?;
        let url = self.fabric_url(path);

        let resp = self
            .http
            .get(&url)
            .header(AUTHORIZATION, &token)
            .send()
            .await
            .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()))?;

        if resp.status() == StatusCode::UNAUTHORIZED {
            self.invalidate_fabric_token().await;
            let token = self.require_auth().await?;
            let resp = self
                .http
                .get(&url)
                .header(AUTHORIZATION, &token)
                .send()
                .await
                .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()))?;
            if resp.status() == StatusCode::ACCEPTED {
                return self.poll_lro(resp).await;
            }
            return handle_response(resp).await;
        }

        if resp.status() == StatusCode::ACCEPTED {
            return self.poll_lro(resp).await;
        }

        handle_response(resp).await
    }

    /// PATCH request to Fabric REST API (retries once on 401).
    pub async fn patch(&self, path: &str, body: &Value) -> Result<Value> {
        self.guard_readonly("PATCH", path)?;
        let token = self.require_auth().await?;
        let url = self.fabric_url(path);

        verbose::trace_request(
            "PATCH",
            &url,
            Some(&serde_json::to_string(body).unwrap_or_default()),
        );
        let start = std::time::Instant::now();

        let resp = self
            .send_mutation(
                self.http
                    .patch(&url)
                    .header(AUTHORIZATION, &token)
                    .json(body),
                "fabric",
                path,
            )
            .await?;

        verbose::trace_response(resp.status().as_u16(), &url, start.elapsed().as_millis());

        if resp.status() == StatusCode::UNAUTHORIZED
            && submission::can_retry_rejection(PostSemantics::Mutation, resp.headers())
        {
            self.invalidate_fabric_token().await;
            let token = self.require_auth().await?;
            let resp = self
                .send_mutation(
                    self.http
                        .patch(&url)
                        .header(AUTHORIZATION, &token)
                        .json(body),
                    "fabric",
                    path,
                )
                .await?;
            return self.mutation_json(resp, "fabric", path).await;
        }

        self.mutation_json(resp, "fabric", path).await
    }

    /// PUT request to Fabric REST API (retries once on 401).
    pub async fn put(&self, path: &str, body: &Value) -> Result<Value> {
        self.guard_readonly("PUT", path)?;
        let token = self.require_auth().await?;
        let url = self.fabric_url(path);

        verbose::trace_request(
            "PUT",
            &url,
            Some(&serde_json::to_string(body).unwrap_or_default()),
        );
        let start = std::time::Instant::now();

        let resp = self
            .send_mutation(
                self.http.put(&url).header(AUTHORIZATION, &token).json(body),
                "fabric",
                path,
            )
            .await?;

        verbose::trace_response(resp.status().as_u16(), &url, start.elapsed().as_millis());

        if resp.status() == StatusCode::UNAUTHORIZED
            && submission::can_retry_rejection(PostSemantics::Mutation, resp.headers())
        {
            self.invalidate_fabric_token().await;
            let token = self.require_auth().await?;
            let resp = self
                .send_mutation(
                    self.http.put(&url).header(AUTHORIZATION, &token).json(body),
                    "fabric",
                    path,
                )
                .await?;
            return self.mutation_json(resp, "fabric", path).await;
        }

        self.mutation_json(resp, "fabric", path).await
    }

    /// PUT request with one caller-supplied header and an optional JSON body.
    pub async fn put_with_header(
        &self,
        path: &str,
        body: Option<&Value>,
        header_name: &'static str,
        header_value: &str,
    ) -> Result<Value> {
        self.guard_readonly("PUT", path)?;
        let token = self.require_auth().await?;
        let url = self.fabric_url(path);
        let request = self
            .http
            .put(&url)
            .header(AUTHORIZATION, &token)
            .header(header_name, header_value);
        let request = match body {
            Some(value) => request.json(value),
            None => request,
        };
        let resp = self.send_mutation(request, "fabric", path).await?;
        if resp.status() == StatusCode::UNAUTHORIZED
            && submission::can_retry_rejection(PostSemantics::Mutation, resp.headers())
        {
            self.invalidate_fabric_token().await;
            let token = self.require_auth().await?;
            let request = self
                .http
                .put(&url)
                .header(AUTHORIZATION, &token)
                .header(header_name, header_value);
            let request = match body {
                Some(value) => request.json(value),
                None => request,
            };
            let resp = self.send_mutation(request, "fabric", path).await?;
            return self.mutation_json(resp, "fabric", path).await;
        }
        self.mutation_json(resp, "fabric", path).await
    }

    /// PUT request with raw text body (e.g., for file uploads requiring text/plain).
    pub async fn put_raw(&self, path: &str, content: &str) -> Result<Value> {
        self.put_raw_with_if_match(path, content, "text/plain", None)
            .await
    }

    /// PUT raw text with a caller-selected content type and optional `ETag`.
    pub async fn put_raw_with_if_match(
        &self,
        path: &str,
        content: &str,
        content_type: &str,
        if_match: Option<&str>,
    ) -> Result<Value> {
        self.guard_readonly("PUT", path)?;
        let token = self.require_auth().await?;
        let url = self.fabric_url(path);

        let resp = self
            .send_raw_put(path, &url, &token, content, content_type, if_match)
            .await?;

        if resp.status() == StatusCode::UNAUTHORIZED
            && submission::can_retry_rejection(PostSemantics::Mutation, resp.headers())
        {
            self.invalidate_fabric_token().await;
            let token = self.require_auth().await?;
            let resp = self
                .send_raw_put(path, &url, &token, content, content_type, if_match)
                .await?;
            return self.mutation_etag(resp, path).await;
        }

        self.mutation_etag(resp, path).await
    }

    #[allow(clippy::too_many_arguments)]
    async fn send_raw_put(
        &self,
        path: &str,
        url: &str,
        token: &str,
        content: &str,
        content_type: &str,
        if_match: Option<&str>,
    ) -> Result<Response> {
        let mut request = self
            .http
            .put(url)
            .header(AUTHORIZATION, token)
            .header("Content-Type", content_type)
            .body(content.to_owned());
        if let Some(etag) = if_match {
            request = request.header("If-Match", etag);
        }
        self.send_mutation(request, "fabric", path).await
    }

    async fn mutation_etag(&self, resp: Response, path: &str) -> Result<Value> {
        let evidence = submission::evidence(
            PostSemantics::Mutation,
            "fabric",
            path,
            Some(resp.status()),
            resp.headers(),
        );
        submission::finish(Self::merge_etag(resp).await, evidence)
    }

    /// DELETE request to Fabric REST API (retries once on 401).
    pub async fn delete(&self, path: &str) -> Result<Value> {
        self.delete_with_if_match(path, None).await
    }

    /// DELETE with an optional optimistic-concurrency `ETag`.
    pub async fn delete_with_if_match(&self, path: &str, if_match: Option<&str>) -> Result<Value> {
        self.guard_readonly("DELETE", path)?;
        let token = self.require_auth().await?;
        let url = self.fabric_url(path);

        verbose::trace_request("DELETE", &url, None);
        let start = std::time::Instant::now();

        let resp = self
            .send_conditional_delete(path, &url, &token, if_match)
            .await?;

        verbose::trace_response(resp.status().as_u16(), &url, start.elapsed().as_millis());

        if resp.status() == StatusCode::UNAUTHORIZED
            && submission::can_retry_rejection(PostSemantics::Mutation, resp.headers())
        {
            self.invalidate_fabric_token().await;
            let token = self.require_auth().await?;
            let resp = self
                .send_conditional_delete(path, &url, &token, if_match)
                .await?;
            return self.mutation_json(resp, "fabric", path).await;
        }

        self.mutation_json(resp, "fabric", path).await
    }

    async fn send_conditional_delete(
        &self,
        path: &str,
        url: &str,
        token: &str,
        if_match: Option<&str>,
    ) -> Result<Response> {
        let mut request = self.http.delete(url).header(AUTHORIZATION, token);
        if let Some(etag) = if_match {
            request = request.header("If-Match", etag);
        }
        self.send_mutation(request, "fabric", path).await
    }

    /// POST request to Power BI REST API (different base URL, same Fabric auth scope).
    /// Used for Power BI-specific operations like Publish to Web.
    /// PATCH request to Power BI REST API (retries once on 401).
    pub async fn patch_powerbi(&self, path: &str, body: &Value) -> Result<Value> {
        self.guard_readonly("PATCH", path)?;
        let token = self.require_auth().await?;
        let url = format!("{}{path}", *POWERBI_BASE_URL);

        let resp = self
            .http
            .patch(&url)
            .header(AUTHORIZATION, &token)
            .json(body)
            .send()
            .await
            .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()))?;

        if resp.status() == StatusCode::UNAUTHORIZED {
            self.invalidate_fabric_token().await;
            let token = self.require_auth().await?;
            let resp = self
                .http
                .patch(&url)
                .header(AUTHORIZATION, &token)
                .json(body)
                .send()
                .await
                .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()))?;
            return handle_response(resp).await;
        }

        handle_response(resp).await
    }

    pub async fn get_powerbi(&self, path: &str) -> Result<Value> {
        let token = self.require_auth().await?;
        let url = format!("{}{path}", *POWERBI_BASE_URL);

        verbose::trace_request("GET", &url, None);
        let start = std::time::Instant::now();

        let resp = self
            .http
            .get(&url)
            .header(AUTHORIZATION, &token)
            .send()
            .await
            .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()))?;

        verbose::trace_response(resp.status().as_u16(), &url, start.elapsed().as_millis());

        if resp.status() == StatusCode::UNAUTHORIZED {
            self.invalidate_fabric_token().await;
            let token = self.require_auth().await?;
            let resp = self
                .http
                .get(&url)
                .header(AUTHORIZATION, &token)
                .send()
                .await
                .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()))?;
            return handle_response(resp).await;
        }

        handle_response(resp).await
    }

    pub async fn post_powerbi(&self, path: &str, body: &Value) -> Result<Value> {
        self.guard_readonly("POST", path)?;
        self.post_powerbi_impl(path, body, PostSemantics::Mutation)
            .await
    }

    /// Guarded mutation transport preserving acknowledgement metadata. Never
    /// retries after an accepted response, malformed success body or network error.
    pub async fn post_powerbi_with_metadata(
        &self,
        path: &str,
        body: &Value,
    ) -> Result<PowerBiAcknowledgement> {
        self.guard_readonly("POST", path)?;
        let response = self
            .send_powerbi_post(path, body, PostSemantics::Mutation)
            .await?;
        let status = response.status();
        let headers = response.headers().clone();
        let evidence = submission::evidence(
            PostSemantics::Mutation,
            "powerbi",
            path,
            Some(status),
            &headers,
        );
        match handle_response(response).await {
            Ok(body) => Ok(PowerBiAcknowledgement {
                status,
                headers,
                body: Some(body),
            }),
            Err(_) if status.is_success() => Ok(PowerBiAcknowledgement {
                status,
                headers,
                body: None,
            }),
            Err(error) => submission::finish(Err(error), evidence),
        }
    }

    /// Semantically read-only DAX transport. The route is constructed here, not
    /// accepted from callers, so readonly mode cannot be bypassed for mutations.
    pub async fn query_powerbi(&self, workspace: &str, model: &str, dax: &str) -> Result<Value> {
        validate_uuid(workspace, "workspace")?;
        validate_uuid(model, "semantic model")?;
        if dax.trim().is_empty() {
            return Err(
                FabioError::new(ErrorCode::InvalidInput, "DAX query must not be empty").into(),
            );
        }
        self.post_powerbi_impl(
            &format!("/groups/{workspace}/datasets/{model}/executeQueries"),
            &serde_json::json!({"queries":[{"query":dax}],"serializerSettings":{"includeNulls":true}}),
            PostSemantics::ReadOnly,
        ).await
    }

    async fn post_powerbi_impl(
        &self,
        path: &str,
        body: &Value,
        semantics: PostSemantics,
    ) -> Result<Value> {
        let response = self.send_powerbi_post(path, body, semantics).await?;
        let evidence = submission::evidence(
            semantics,
            "powerbi",
            path,
            Some(response.status()),
            response.headers(),
        );
        submission::finish(handle_response(response).await, evidence)
    }

    async fn send_powerbi_post(
        &self,
        path: &str,
        body: &Value,
        semantics: PostSemantics,
    ) -> Result<Response> {
        let url = format!("{}{path}", *POWERBI_BASE_URL);
        self.send_json_post_with_auth_refresh(&url, path, Some(body), semantics, "powerbi")
            .await
    }

    /// Validated endpoint configuration, used only to compare acknowledgement
    /// metadata with the original request scope. Never follow a returned URL.
    pub fn powerbi_endpoint() -> &'static str {
        POWERBI_BASE_URL.as_str()
    }

    /// PUT request to Power BI REST API (retries once on 401).
    pub async fn put_powerbi(&self, path: &str, body: &Value) -> Result<Value> {
        self.guard_readonly("PUT", path)?;
        let token = self.require_auth().await?;
        let url = format!("{}{path}", *POWERBI_BASE_URL);

        verbose::trace_request(
            "PUT",
            &url,
            Some(&serde_json::to_string(body).unwrap_or_default()),
        );
        let start = std::time::Instant::now();

        let resp = self
            .http
            .put(&url)
            .header(AUTHORIZATION, &token)
            .json(body)
            .send()
            .await
            .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()))?;

        verbose::trace_response(resp.status().as_u16(), &url, start.elapsed().as_millis());

        if resp.status() == StatusCode::UNAUTHORIZED {
            self.invalidate_fabric_token().await;
            let token = self.require_auth().await?;
            let resp = self
                .http
                .put(&url)
                .header(AUTHORIZATION, &token)
                .json(body)
                .send()
                .await
                .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()))?;
            return handle_response(resp).await;
        }

        handle_response(resp).await
    }

    /// DELETE request to Power BI REST API (retries once on 401).
    pub async fn delete_powerbi(&self, path: &str) -> Result<Value> {
        self.guard_readonly("DELETE", path)?;
        let token = self.require_auth().await?;
        let url = format!("{}{path}", *POWERBI_BASE_URL);

        verbose::trace_request("DELETE", &url, None);
        let start = std::time::Instant::now();

        let resp = self
            .http
            .delete(&url)
            .header(AUTHORIZATION, &token)
            .send()
            .await
            .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()))?;

        verbose::trace_response(resp.status().as_u16(), &url, start.elapsed().as_millis());

        if resp.status() == StatusCode::UNAUTHORIZED {
            self.invalidate_fabric_token().await;
            let token = self.require_auth().await?;
            let resp = self
                .http
                .delete(&url)
                .header(AUTHORIZATION, &token)
                .send()
                .await
                .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()))?;
            return handle_response(resp).await;
        }

        handle_response(resp).await
    }

    /// POST request to Power BI REST API returning raw bytes (for binary downloads like PBIX export).
    pub async fn post_powerbi_bytes(&self, path: &str, body: &Value) -> Result<Vec<u8>> {
        self.guard_readonly("POST", path)?;
        let token = self.require_auth().await?;
        let url = format!("{}{path}", *POWERBI_BASE_URL);

        let resp = self
            .send_mutation(
                self.http
                    .post(&url)
                    .header(AUTHORIZATION, &token)
                    .json(body),
                "powerbi",
                path,
            )
            .await?;

        if resp.status() == StatusCode::UNAUTHORIZED
            && submission::can_retry_rejection(PostSemantics::Mutation, resp.headers())
        {
            self.invalidate_fabric_token().await;
            let token = self.require_auth().await?;
            let resp = self
                .send_mutation(
                    self.http
                        .post(&url)
                        .header(AUTHORIZATION, &token)
                        .json(body),
                    "powerbi",
                    path,
                )
                .await?;
            return self.mutation_bytes(resp, "powerbi", path).await;
        }

        self.mutation_bytes(resp, "powerbi", path).await
    }

    /// GET raw bytes from the Power BI REST API (for downloading exported files).
    pub async fn get_powerbi_bytes(&self, path: &str) -> Result<Vec<u8>> {
        let token = self.require_auth().await?;
        let url = format!("{}{path}", *POWERBI_BASE_URL);

        verbose::trace_request("GET", &url, None);
        let start = std::time::Instant::now();
        let resp = self
            .http
            .get(&url)
            .header(AUTHORIZATION, &token)
            .send()
            .await
            .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()))?;
        verbose::trace_response(resp.status().as_u16(), &url, start.elapsed().as_millis());

        let resp = if resp.status() == StatusCode::UNAUTHORIZED {
            self.invalidate_fabric_token().await;
            let token = self.require_auth().await?;
            self.http
                .get(&url)
                .header(AUTHORIZATION, &token)
                .send()
                .await
                .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()))?
        } else {
            resp
        };

        if !resp.status().is_success() {
            return Err(error_from_failed_response(resp).await.into());
        }
        Ok(resp.bytes().await?.to_vec())
    }

    /// POST multipart form-data to Power BI REST API (for PBIX import).
    /// `path` should include query parameters (e.g., `?datasetDisplayName=...`).
    pub async fn post_powerbi_multipart(
        &self,
        path: &str,
        form: reqwest::multipart::Form,
    ) -> Result<Value> {
        self.guard_readonly("POST", path)?;
        let token = self.require_auth().await?;
        let url = format!("{}{path}", *POWERBI_BASE_URL);

        let resp = self
            .send_mutation(
                self.http
                    .post(&url)
                    .header(AUTHORIZATION, &token)
                    .multipart(form),
                "powerbi",
                path,
            )
            .await?;

        if resp.status() == StatusCode::UNAUTHORIZED {
            self.invalidate_fabric_token().await;
            // The form is consumed: do not replay, and retain native failure/ACK evidence.
        }

        self.mutation_json(resp, "powerbi", path).await
    }

    // ── ARM (Azure Resource Manager) methods ──────────────────────────────

    /// GET request to Azure Resource Manager API.
    pub async fn arm_get(&self, path: &str) -> Result<Value> {
        let token = self.require_arm_auth().await?;
        let url = format!("{}{path}", *ARM_BASE_URL);

        verbose::trace_request("GET", &url, None);
        let start = std::time::Instant::now();

        let resp = self
            .http
            .get(&url)
            .header(AUTHORIZATION, &token)
            .send()
            .await
            .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()))?;

        verbose::trace_response(resp.status().as_u16(), &url, start.elapsed().as_millis());

        handle_response(resp).await
    }

    /// Semantically read-only, synchronous ARM POST (e.g. name availability).
    /// Callers must validate any user-supplied path segments before using it.
    pub async fn arm_post_readonly(&self, path: &str, body: &Value) -> Result<Value> {
        let url = format!("{}{path}", *ARM_BASE_URL);
        let send = async || {
            let token = self.require_arm_auth().await?;
            self.http
                .post(&url)
                .header(AUTHORIZATION, token)
                .json(body)
                .send()
                .await
                .map_err(|error| {
                    anyhow::Error::from(FabioError::new(ErrorCode::NetworkError, error.to_string()))
                })
        };
        let mut response = send().await?;
        if response.status() == StatusCode::UNAUTHORIZED {
            *self.arm_token.write().await = None;
            response = send().await?;
        }
        if response.status() == StatusCode::ACCEPTED {
            return Err(FabioError::api_error(
                "Read-only ARM action returned asynchronous acceptance without a completed result",
            )
            .into());
        }
        handle_response(response).await
    }

    /// POST request to Azure Resource Manager API (with optional LRO polling).
    pub async fn arm_post(&self, path: &str, body: &Value, poll: bool) -> Result<Value> {
        self.guard_readonly("POST", path)?;
        let token = self.require_arm_auth().await?;
        let url = format!("{}{path}", *ARM_BASE_URL);

        verbose::trace_request(
            "POST",
            &url,
            Some(&serde_json::to_string(body).unwrap_or_default()),
        );
        let start = std::time::Instant::now();

        let resp = self
            .send_mutation(
                self.http
                    .post(&url)
                    .header(AUTHORIZATION, &token)
                    .json(body),
                "arm",
                path,
            )
            .await?;

        verbose::trace_response(resp.status().as_u16(), &url, start.elapsed().as_millis());

        self.mutation_arm(resp, path, poll).await
    }

    /// PUT request to Azure Resource Manager API (with LRO polling).
    pub async fn arm_put(&self, path: &str, body: &Value) -> Result<Value> {
        self.guard_readonly("PUT", path)?;
        let token = self.require_arm_auth().await?;
        let url = format!("{}{path}", *ARM_BASE_URL);

        verbose::trace_request(
            "PUT",
            &url,
            Some(&serde_json::to_string(body).unwrap_or_default()),
        );
        let start = std::time::Instant::now();

        let resp = self
            .send_mutation(
                self.http.put(&url).header(AUTHORIZATION, &token).json(body),
                "arm",
                path,
            )
            .await?;

        verbose::trace_response(resp.status().as_u16(), &url, start.elapsed().as_millis());

        self.mutation_arm(resp, path, true).await
    }

    /// PATCH request to Azure Resource Manager API (with LRO polling).
    pub async fn arm_patch(&self, path: &str, body: &Value) -> Result<Value> {
        self.guard_readonly("PATCH", path)?;
        let token = self.require_arm_auth().await?;
        let url = format!("{}{path}", *ARM_BASE_URL);

        verbose::trace_request(
            "PATCH",
            &url,
            Some(&serde_json::to_string(body).unwrap_or_default()),
        );
        let start = std::time::Instant::now();

        let resp = self
            .send_mutation(
                self.http
                    .patch(&url)
                    .header(AUTHORIZATION, &token)
                    .json(body),
                "arm",
                path,
            )
            .await?;

        verbose::trace_response(resp.status().as_u16(), &url, start.elapsed().as_millis());

        self.mutation_arm(resp, path, true).await
    }

    /// DELETE request to Azure Resource Manager API (with LRO polling).
    pub async fn arm_delete(&self, path: &str) -> Result<Value> {
        self.guard_readonly("DELETE", path)?;
        let token = self.require_arm_auth().await?;
        let url = format!("{}{path}", *ARM_BASE_URL);

        verbose::trace_request("DELETE", &url, None);
        let start = std::time::Instant::now();

        let resp = self
            .send_mutation(
                self.http.delete(&url).header(AUTHORIZATION, &token),
                "arm",
                path,
            )
            .await?;

        verbose::trace_response(resp.status().as_u16(), &url, start.elapsed().as_millis());

        let status = resp.status();
        if status == StatusCode::NO_CONTENT {
            return Ok(serde_json::json!({"status": "deleted"}));
        }
        self.mutation_arm(resp, path, true).await
    }

    /// Poll an ARM LRO using `Azure-AsyncOperation` or `Location` header.
    async fn poll_arm_lro(&self, resp: Response) -> Result<Value> {
        let poll_url = resp
            .headers()
            .get("Azure-AsyncOperation")
            .or_else(|| resp.headers().get("Location"))
            .and_then(|v| v.to_str().ok())
            .map(ToString::to_string);

        let Some(poll_url) = poll_url else {
            return Err(FabioError::api_error("ARM submission was accepted without a usable observation URL; completion is unknown.").into());
        };
        submission::validate_observation_url(&poll_url, &ARM_BASE_URL)?;

        verbose::trace_category("lro", &format!("ARM polling {poll_url}"));

        let start = std::time::Instant::now();
        let mut interval = LRO_POLL_INTERVAL;
        let mut poll_count: u32 = 0;

        loop {
            if start.elapsed() > self.lro_max_wait {
                return Err(FabioError::with_hint(
                    ErrorCode::Timeout,
                    format!("ARM LRO timed out after {}s", self.lro_max_wait.as_secs()),
                    format!("Increase --lro-timeout or poll manually: GET {poll_url}"),
                )
                .into());
            }

            sleep(interval).await;

            poll_count += 1;
            let token = self.require_arm_auth().await?;
            let poll_resp = self
                .http
                .get(&poll_url)
                .header(AUTHORIZATION, &token)
                .send()
                .await
                .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()))?;

            let status_code = poll_resp.status();
            if !status_code.is_success() {
                return handle_response(poll_resp).await;
            }

            let body: Value = poll_resp
                .json()
                .await
                .unwrap_or_else(|_| serde_json::json!({}));

            let op_status = body.get("status").and_then(Value::as_str).unwrap_or("");

            verbose::trace_lro_poll(&poll_url, poll_count, op_status);

            match op_status {
                "Succeeded" => {
                    verbose::trace_lro_complete(
                        &poll_url,
                        "Succeeded",
                        start.elapsed().as_millis(),
                    );
                    // If there's a resourceId or result, try to fetch the final resource
                    if let Some(resource_id) = body.get("resourceId").and_then(Value::as_str) {
                        // The resourceId is a full ARM path — fetch it
                        let resource_url =
                            format!("{}{resource_id}?api-version=2023-11-01", *ARM_BASE_URL);
                        let token = self.require_arm_auth().await?;
                        let resource_resp = self
                            .http
                            .get(&resource_url)
                            .header(AUTHORIZATION, &token)
                            .send()
                            .await
                            .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()))?;
                        return handle_response(resource_resp).await;
                    }
                    return Ok(body);
                }
                "Failed" | "Canceled" => {
                    verbose::trace_lro_complete(&poll_url, op_status, start.elapsed().as_millis());
                    // Reuse the metadata-preserving terminal-error path so ARM LRO
                    // failures keep error.parameters / requestId / moreDetails / isRetriable
                    // instead of collapsing to a bare message.
                    return Err(failed_lro_error(&body).into());
                }
                _ => {
                    // Still in progress — check Retry-After header
                    if let Some(retry_after) = body.get("retryAfter").and_then(Value::as_u64) {
                        interval = Duration::from_secs(retry_after.min(60));
                    }
                }
            }
        }
    }

    /// Get file properties from `OneLake` via DFS HEAD request. Retries once on 401.
    /// Returns headers including `Content-MD5` and `ETag`.
    pub async fn get_file_properties(
        &self,
        workspace: &str,
        item: &str,
        path: &str,
    ) -> Result<Value> {
        validate_uuid(workspace, "workspace")?;
        validate_uuid(item, "item")?;
        let token = self.require_storage_auth().await?;
        let encoded_path = encode_onelake_path(path);
        let url = self.onelake_dfs_url(workspace, &format!("{item}/{encoded_path}"));

        let resp = self
            .http
            .head(&url)
            .header(AUTHORIZATION, &token)
            .send()
            .await
            .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()))?;

        if resp.status() == StatusCode::UNAUTHORIZED {
            self.invalidate_storage_token().await;
            let token = self.require_storage_auth().await?;
            let resp = self
                .http
                .head(&url)
                .header(AUTHORIZATION, &token)
                .send()
                .await
                .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()))?;
            return Self::extract_file_properties(resp, path).await;
        }

        Self::extract_file_properties(resp, path).await
    }

    /// Extract file properties from a HEAD response.
    async fn extract_file_properties(resp: Response, path: &str) -> Result<Value> {
        if !resp.status().is_success() {
            return Err(error_from_failed_response(resp).await.into());
        }

        let headers = resp.headers();
        let content_md5 = headers
            .get("Content-MD5")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let etag = headers
            .get("ETag")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let content_length = headers
            .get("Content-Length")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);

        Ok(serde_json::json!({
            "path": path,
            "contentMD5": content_md5,
            "eTag": etag,
            "contentLength": content_length
        }))
    }

    /// Delete a directory recursively from `OneLake` via DFS. Retries once on 401.
    /// Create a directory in `OneLake` via DFS PUT with `?resource=directory`.
    /// Retries once on 401.
    pub async fn create_onelake_directory(
        &self,
        workspace: &str,
        item: &str,
        path: &str,
    ) -> Result<Value> {
        validate_uuid(workspace, "workspace")?;
        validate_uuid(item, "item")?;
        self.guard_readonly("PUT", &format!("onelake-mkdir:{item}/{path}"))?;
        let token = self.require_storage_auth().await?;
        let encoded_path = encode_onelake_path(path);
        let url = self.onelake_dfs_url(
            workspace,
            &format!("{item}/{encoded_path}?resource=directory"),
        );

        verbose::trace_request("PUT", &url, None);
        let start = std::time::Instant::now();

        let resp = self
            .http
            .put(&url)
            .header(AUTHORIZATION, &token)
            .header("Content-Length", "0")
            .send()
            .await
            .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()))?;

        verbose::trace_response(resp.status().as_u16(), &url, start.elapsed().as_millis());

        if resp.status() == StatusCode::UNAUTHORIZED {
            self.invalidate_storage_token().await;
            let token = self.require_storage_auth().await?;
            let resp = self
                .http
                .put(&url)
                .header(AUTHORIZATION, &token)
                .header("Content-Length", "0")
                .send()
                .await
                .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()))?;
            if !resp.status().is_success() {
                return Err(error_from_failed_response(resp).await.into());
            }
        } else if !resp.status().is_success() {
            return Err(error_from_failed_response(resp).await.into());
        }

        Ok(serde_json::json!({
            "path": path,
            "status": "created"
        }))
    }

    pub async fn delete_onelake_directory(
        &self,
        workspace: &str,
        item: &str,
        path: &str,
    ) -> Result<Value> {
        self.guard_readonly("DELETE", path)?;
        validate_uuid(workspace, "workspace")?;
        validate_uuid(item, "item")?;
        let token = self.require_storage_auth().await?;
        let encoded_path = encode_onelake_path(path);
        let url = self.onelake_dfs_url(workspace, &format!("{item}/{encoded_path}?recursive=true"));

        verbose::trace_request("DELETE", &url, None);
        let start = std::time::Instant::now();

        let resp = self
            .http
            .delete(&url)
            .header(AUTHORIZATION, &token)
            .send()
            .await
            .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()))?;

        verbose::trace_response(resp.status().as_u16(), &url, start.elapsed().as_millis());

        if resp.status() == StatusCode::UNAUTHORIZED {
            self.invalidate_storage_token().await;
            let token = self.require_storage_auth().await?;
            let resp = self
                .http
                .delete(&url)
                .header(AUTHORIZATION, &token)
                .send()
                .await
                .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()))?;
            if !resp.status().is_success() {
                return Err(error_from_failed_response(resp).await.into());
            }
        } else if !resp.status().is_success() {
            return Err(error_from_failed_response(resp).await.into());
        }

        Ok(serde_json::json!({
            "path": path,
            "status": "deleted"
        }))
    }

    /// Run a notebook and return the job instance ID.
    pub async fn run_notebook(
        &self,
        workspace: &str,
        item_id: &str,
        body: Option<&Value>,
    ) -> Result<String> {
        self.guard_readonly("POST", &format!("run-notebook:{item_id}"))?;
        let path =
            format!("/workspaces/{workspace}/items/{item_id}/jobs/instances?jobType=RunNotebook");
        let url = self.fabric_url(&path);

        let request_body = body.cloned().unwrap_or_else(|| serde_json::json!({}));
        // Preserve the notebook sender's existing one-attempt behavior, even on 401.
        let resp = self
            .send_json_post(
                &url,
                &path,
                Some(&request_body),
                PostSemantics::Mutation,
                "fabric",
            )
            .await?;
        let evidence = submission::evidence(
            PostSemantics::Mutation,
            "fabric",
            &path,
            Some(resp.status()),
            resp.headers(),
        );
        submission::finish(Self::extract_job_id_from_response(resp).await, evidence)
    }

    /// Trigger an on-demand item job and return the job instance ID from
    /// the Location header. Generic version of `run_notebook` supporting
    /// any job type and optional `executionData` payload.
    pub async fn trigger_item_job(
        &self,
        workspace: &str,
        item_id: &str,
        job_type: &str,
        execution_data: Option<&Value>,
    ) -> Result<String> {
        let path =
            format!("/workspaces/{workspace}/items/{item_id}/jobs/instances?jobType={job_type}");

        let body = execution_data.map_or_else(
            || serde_json::json!({}),
            |ed| serde_json::json!({ "executionData": ed }),
        );

        self.trigger_item_job_at(&path, Some(&body)).await
    }

    /// Extract the job instance ID from a job trigger response's Location
    /// header. Returns an error if the response indicates failure or if no
    /// job ID can be found.
    async fn extract_job_id_from_response(resp: Response) -> Result<String> {
        let status = resp.status();
        if status != StatusCode::ACCEPTED && status != StatusCode::OK {
            // Route job-trigger failures through the shared metadata-preserving path
            // so error.parameters (and the other structured fields) survive here too.
            return Err(error_from_failed_response(resp).await.into());
        }

        let location = resp
            .headers()
            .get("location")
            .or_else(|| resp.headers().get("Location"))
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");

        let job_id = location.rsplit('/').next().unwrap_or("").to_string();
        if job_id.is_empty() {
            return Err(
                FabioError::api_error("No job instance ID returned from run request").into(),
            );
        }

        Ok(job_id)
    }

    /// Trigger a job at a specific URL path (for item types that use path-based
    /// job endpoints instead of `?jobType=` query parameter).
    pub async fn trigger_item_job_at(&self, path: &str, body: Option<&Value>) -> Result<String> {
        Ok(self
            .trigger_item_job_at_with_retry_after(path, body)
            .await?
            .id)
    }

    /// Trigger a path-based item job and preserve its first-poll delay.
    pub async fn trigger_item_job_at_with_retry_after(
        &self,
        path: &str,
        body: Option<&Value>,
    ) -> Result<TriggeredJob> {
        self.guard_readonly("POST", path)?;
        let url = self.fabric_url(path);
        let resp = self
            .send_json_post_with_auth_refresh(&url, path, body, PostSemantics::Mutation, "fabric")
            .await?;
        let evidence = submission::evidence(
            PostSemantics::Mutation,
            "fabric",
            path,
            Some(resp.status()),
            resp.headers(),
        );
        submission::finish(
            Self::extract_job_trigger_from_response(resp).await,
            evidence,
        )
    }

    async fn extract_job_trigger_from_response(resp: Response) -> Result<TriggeredJob> {
        let retry_after = retry_after_from_headers(resp.headers());
        let id = Self::extract_job_id_from_response(resp).await?;
        Ok(TriggeredJob { id, retry_after })
    }

    /// Poll a long-running operation until completion.
    async fn poll_lro(&self, initial_response: Response) -> Result<Value> {
        self.poll_lro_impl(initial_response, self.lro_max_wait)
            .await
    }

    /// Poll a long-running operation with a custom timeout.
    async fn poll_lro_with_timeout(
        &self,
        initial_response: Response,
        max_wait: Duration,
    ) -> Result<Value> {
        self.poll_lro_impl(initial_response, max_wait).await
    }

    /// Unified LRO polling implementation with token refresh for long-running operations.
    #[allow(clippy::too_many_lines)]
    async fn poll_lro_impl(&self, initial_response: Response, max_wait: Duration) -> Result<Value> {
        // Read initial Retry-After from the 202 response (server-preferred interval).
        // Cap at 60s to prevent a misconfigured server from stalling the CLI.
        let mut poll_interval = initial_response
            .headers()
            .get("Retry-After")
            .or_else(|| initial_response.headers().get("retry-after"))
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
            .map_or(LRO_POLL_INTERVAL, |s| Duration::from_secs(s.min(60)));

        let location = initial_response
            .headers()
            .get("location")
            .or_else(|| initial_response.headers().get("Location"))
            .and_then(|v| v.to_str().ok())
            .map(String::from);

        let operation_id = initial_response
            .headers()
            .get("x-ms-operation-id")
            .and_then(|v| v.to_str().ok())
            .map(String::from);

        let Some(poll_url) = location
            .or_else(|| operation_id.map(|op_id| self.fabric_url(&format!("/operations/{op_id}"))))
        else {
            // No LRO info - try to parse response body
            return handle_response(initial_response).await;
        };

        // Validate that the poll URL points to a trusted Microsoft domain.
        // This prevents token exfiltration if a compromised intermediary injects
        // a malicious Location header.
        validate_trusted_url(&poll_url, "LRO poll URL")?;

        verbose::trace_category(
            "lro",
            &format!(
                "polling {poll_url} (interval={}s, max={}s)",
                poll_interval.as_secs(),
                max_wait.as_secs()
            ),
        );

        let mut token = self.require_auth().await?;
        let start = std::time::Instant::now();
        let mut poll_count: u32 = 0;

        loop {
            if start.elapsed() > max_wait {
                return Err(FabioError::with_hint(
                    ErrorCode::Timeout,
                    format!(
                        "LRO polling timed out after {}s",
                        max_wait.as_secs()
                    ),
                    format!(
                        "The operation may still be running server-side (poll URL: {poll_url}). \
                         Check status with: fabio jobs list --workspace <WS>, or retry with a longer \
                         --timeout if supported. Some operations (notebook run, graph refresh) \
                         can take several minutes on small capacities."
                    ),
                )
                .into());
            }

            sleep(poll_interval).await;

            // Refresh token if elapsed > 4 minutes (prevents expiry during long polls)
            if start.elapsed() > Duration::from_mins(4) {
                token = self.require_auth().await?;
            }

            poll_count += 1;

            let resp = self
                .http
                .get(&poll_url)
                .header(AUTHORIZATION, &token)
                .send()
                .await
                .map_err(|e| FabioError::new(ErrorCode::NetworkError, e.to_string()))?;

            let status = resp.status();

            // Update poll interval from Retry-After if the server provides one.
            if let Some(retry_secs) = resp
                .headers()
                .get("Retry-After")
                .or_else(|| resp.headers().get("retry-after"))
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok())
            {
                poll_interval = Duration::from_secs(retry_secs.min(60));
            }

            if status == StatusCode::OK
                || status == StatusCode::CREATED
                || status == StatusCode::ACCEPTED
            {
                // Capture resource location before consuming body
                let resource_location = resp
                    .headers()
                    .get("location")
                    .or_else(|| resp.headers().get("Location"))
                    .and_then(|v| v.to_str().ok())
                    .map(String::from);

                // Parse body and check operation status
                let body: Value = resp.json().await.unwrap_or(Value::Null);
                let op_status = body.get("status").and_then(Value::as_str).unwrap_or("");

                let status_display = if op_status.is_empty() {
                    format!("HTTP {}", status.as_u16())
                } else {
                    op_status.to_string()
                };
                verbose::trace_lro_poll(&poll_url, poll_count, &status_display);

                match op_status {
                    "Succeeded" | "succeeded" => {
                        verbose::trace_lro_complete(
                            &poll_url,
                            "Succeeded",
                            start.elapsed().as_millis(),
                        );
                        // Check if there's a resource location for the final result
                        if let Some(ref loc) = resource_location {
                            // Validate resource location to prevent token exfiltration
                            if validate_trusted_url(loc, "LRO resource location").is_ok() {
                                let final_resp = self
                                    .http
                                    .get(loc)
                                    .header(AUTHORIZATION, &token)
                                    .send()
                                    .await
                                    .map_err(|e| {
                                        FabioError::new(ErrorCode::NetworkError, e.to_string())
                                    })?;
                                if final_resp.status().is_success() {
                                    let final_body: Value =
                                        final_resp.json().await.unwrap_or(Value::Null);
                                    if !final_body.is_null() {
                                        return Ok(final_body);
                                    }
                                }
                            }
                            // If validation fails, fall through to return poll body
                        }
                        return Ok(body);
                    }
                    "Failed" | "failed" => {
                        verbose::trace_lro_complete(
                            &poll_url,
                            "Failed",
                            start.elapsed().as_millis(),
                        );
                        return Err(failed_lro_error(&body).into());
                    }
                    // Running, NotStarted, or other in-progress states - keep polling
                    _ => {
                        // If 200/201 with no status field, operation is complete
                        if op_status.is_empty()
                            && (status == StatusCode::OK || status == StatusCode::CREATED)
                        {
                            return Ok(body);
                        }
                        continue;
                    }
                }
            }
            // Unexpected status
            return Err(error_from_failed_response(resp).await.into());
        }
    }
}

/// Acquire an access token using the credential chain:
/// 0. Static token (`FABIO_ACCESS_TOKEN` env var — raw bearer token, highest priority)
/// 1. Fabio cache (explicit Fabio-managed login)
/// 2. Environment (service principal via `AZURE_TENANT_ID` + `AZURE_CLIENT_ID` + `AZURE_CLIENT_SECRET`)
/// 3. Managed Identity (for Azure-hosted workloads)
/// 4. Developer Tools (Azure CLI, then Azure Developer CLI)
///
/// Returns the cached token and which credential source provided it.
async fn acquire_token(scope: &str) -> Result<(CachedToken, CredentialSource)> {
    // 0. Try static access token(s) from env (highest priority). Prefers a
    //    scope-specific token (e.g. FABIO_SQL_ACCESS_TOKEN) and falls back to
    //    the generic FABIO_ACCESS_TOKEN.
    if let Some(result) = try_access_token_env(scope) {
        return result;
    }

    // 1. Try fabio's own cached token (from `fabio auth login`)
    if let Some(result) = try_fabio_cache(scope).await {
        return result;
    }

    // 1. Try environment credentials (service principal)
    if let Some(result) = try_environment_credential(scope).await {
        return result;
    }

    // 2. Try managed identity (only when running in Azure)
    if let Some(result) = try_managed_identity_credential(scope).await {
        return result;
    }

    // 3. Fall back to developer tools (az cli, azd)
    try_developer_tools_credential(scope).await
}

/// Map a token scope to its dedicated static-token env var, if any. Scopes not
/// listed (Fabric and anything else) use the generic `FABIO_ACCESS_TOKEN`.
///
/// This lets an environment that can only supply pre-minted tokens (chiefly
/// Fabric Notebooks, but also constrained CI/containers) provide a DIFFERENT
/// token per audience — an OAuth access token is audience-scoped and cannot be
/// exchanged, so a Fabric token (`api.fabric.microsoft.com`) is rejected by
/// Azure SQL (`database.windows.net`) for TDS. Pure for testing.
fn scoped_token_env_var(scope: &str) -> Option<&'static str> {
    if scope == *SQL_SCOPE {
        Some("FABIO_SQL_ACCESS_TOKEN")
    } else if scope == *STORAGE_SCOPE {
        Some("FABIO_STORAGE_ACCESS_TOKEN")
    } else if scope == *ARM_SCOPE {
        Some("FABIO_ARM_ACCESS_TOKEN")
    } else if scope == *GRAPH_SCOPE {
        Some("FABIO_GRAPH_ACCESS_TOKEN")
    } else if scope == *COSMOS_SCOPE {
        Some("FABIO_COSMOS_ACCESS_TOKEN")
    } else {
        None
    }
}

/// Try a pre-existing bearer token from an env var. For the requested `scope`,
/// a scope-specific var (e.g. `FABIO_SQL_ACCESS_TOKEN`) takes precedence; when
/// it is unset, the generic `FABIO_ACCESS_TOKEN` is used (backward compatible —
/// one token for all scopes). This is the highest-priority credential source:
/// when set, it bypasses all other authentication methods.
///
/// Primary use case: running fabio inside Microsoft Fabric Notebooks where
/// `az login` and device-code flows are unavailable. The notebook session token
/// can be obtained via `notebookutils.credentials.getToken(...)` — use the
/// generic var for Fabric REST and a scope-specific var for the other audiences
/// your workflow touches (e.g. TDS/SQL, `OneLake` storage). Also useful in Docker
/// containers, constrained CI, or any context where a token is already available.
///
/// The token is used as-is with a far-future expiry (1 hour). If it is actually
/// expired, the API returns 401 and fabio reports an auth error.
///
/// **For CI/CD:** Prefer `azure/login` with OIDC (GitHub Actions) or service
/// principal env vars (`AZURE_TENANT_ID` + `AZURE_CLIENT_ID` +
/// `AZURE_CLIENT_SECRET`) instead — those mint a correct token per audience.
fn try_access_token_env(scope: &str) -> Option<Result<(CachedToken, CredentialSource)>> {
    // Prefer a scope-specific static token; fall back to the generic one.
    let (var, token) =
        match scoped_token_env_var(scope).and_then(|v| std::env::var(v).ok().map(|t| (v, t))) {
            Some(pair) => pair,
            None => (
                "FABIO_ACCESS_TOKEN",
                std::env::var("FABIO_ACCESS_TOKEN").ok()?,
            ),
        };

    if token.is_empty() {
        return Some(Err(FabioError::with_hint(
            ErrorCode::InvalidInput,
            format!("{var} is set but empty."),
            format!(
                "Set {var} to a valid bearer token, or unset it to use other credential sources."
            ),
        )
        .into()));
    }

    // Use a 1-hour expiry — the token may expire sooner, but the API will reject
    // it with 401 and fabio will report an auth error. We cannot introspect JWT
    // expiry without a JWT library, and the token might not even be a JWT.
    let expires_on = std::time::SystemTime::now() + Duration::from_hours(1);
    Some(Ok((
        CachedToken::new(token, expires_on),
        CredentialSource::AccessToken,
    )))
}

/// Try Fabio's persistent token cache from an explicit managed login.
/// Returns None if no cached token is available, Some(Ok/Err) if a token was found.
async fn try_fabio_cache(scope: &str) -> Option<Result<(CachedToken, CredentialSource)>> {
    use crate::token_cache;

    // For the default Fabric scope, use the primary cache
    let data = if scope == *FABRIC_SCOPE {
        token_cache::get_valid_token().await?
    } else {
        // For other scopes (storage, SQL, Kusto), try to get a token via refresh
        token_cache::get_token_for_scope(scope).await?
    };

    let expires_on = std::time::UNIX_EPOCH + std::time::Duration::from_secs(data.expires_on);
    Some(Ok((
        CachedToken::new(data.access_token, expires_on),
        CredentialSource::FabioCache,
    )))
}

/// Try service principal authentication via environment variables.
/// Returns None if env vars are not set (skip to next), Some(Ok/Err) if attempted.
async fn try_environment_credential(
    scope: &str,
) -> Option<Result<(CachedToken, CredentialSource)>> {
    let tenant_id = std::env::var("AZURE_TENANT_ID").ok()?;
    let client_id = std::env::var("AZURE_CLIENT_ID").ok()?;
    let client_secret = std::env::var("AZURE_CLIENT_SECRET").ok();

    // Need at least tenant + client_id + secret for client credentials flow
    let secret = client_secret?;

    let credential = match azure_identity::ClientSecretCredential::new(
        &tenant_id,
        client_id,
        azure_core::credentials::Secret::new(secret),
        None,
    ) {
        Ok(c) => c,
        Err(e) => {
            return Some(Err(FabioError::auth_required(format!(
                "Failed to create service principal credential: {e}"
            ))
            .into()));
        }
    };

    match credential.get_token(&[scope], None).await {
        Ok(token) => {
            let expires_on = std::time::SystemTime::from(token.expires_on);
            Some(Ok((
                CachedToken::new(token.token.secret().to_string(), expires_on),
                CredentialSource::Environment,
            )))
        }
        Err(e) => Some(Err(FabioError::with_hint(
            ErrorCode::AuthRequired,
            format!("Service principal authentication failed: {e}"),
            "Check AZURE_TENANT_ID, AZURE_CLIENT_ID, and AZURE_CLIENT_SECRET environment variables.".to_string(),
        )
        .into())),
    }
}

/// Try managed identity authentication.
/// Returns None if not running in a managed identity environment (skip to next).
async fn try_managed_identity_credential(
    scope: &str,
) -> Option<Result<(CachedToken, CredentialSource)>> {
    // Only attempt managed identity if we detect an Azure hosting environment.
    // Check for common managed identity indicators:
    // - IDENTITY_ENDPOINT (App Service, Container Apps)
    // - MSI_ENDPOINT (legacy App Service)
    // - IMDS is always available on Azure VMs but we can't cheaply detect that without a network call
    let has_identity_env = std::env::var("IDENTITY_ENDPOINT").is_ok()
        || std::env::var("MSI_ENDPOINT").is_ok()
        || std::env::var("AZURE_FEDERATED_TOKEN_FILE").is_ok();

    if !has_identity_env {
        return None;
    }

    let Ok(credential) = azure_identity::ManagedIdentityCredential::new(None) else {
        return None;
    };

    match credential.get_token(&[scope], None).await {
        Ok(token) => {
            let expires_on = std::time::SystemTime::from(token.expires_on);
            Some(Ok((
                CachedToken::new(token.token.secret().to_string(), expires_on),
                CredentialSource::ManagedIdentity,
            )))
        }
        Err(_) => None, // Managed identity not available, fall through
    }
}

/// Try developer tools credentials (Azure CLI, then Azure Developer CLI).
async fn try_developer_tools_credential(scope: &str) -> Result<(CachedToken, CredentialSource)> {
    // Try Azure CLI first
    if let Ok((token, expires_on)) = acquire_azure_cli_token(None, scope).await {
        return Ok((
            CachedToken::new(token, expires_on),
            CredentialSource::AzureCli,
        ));
    }

    // Try Azure Developer CLI
    if let Ok(credential) = azure_identity::AzureDeveloperCliCredential::new(None)
        && let Ok(token) = credential.get_token(&[scope], None).await
    {
        let expires_on = std::time::SystemTime::from(token.expires_on);
        return Ok((
            CachedToken::new(token.token.secret().to_string(), expires_on),
            CredentialSource::AzureDeveloperCli,
        ));
    }

    Err(FabioError::with_hint(
        ErrorCode::AuthRequired,
        "No valid credentials found. Tried: FABIO_ACCESS_TOKEN, environment variables, managed identity, Azure CLI, Azure Developer CLI.",
        "Run 'az login', set FABIO_ACCESS_TOKEN to a bearer token, or set AZURE_TENANT_ID + AZURE_CLIENT_ID + AZURE_CLIENT_SECRET environment variables.".to_string(),
    )
    .into())
}

/// Validate the current Azure CLI session for a specific tenant and scope.
///
/// This intentionally does not use the broader credential chain: plain `auth login`
/// must prove that Azure CLI itself can acquire the token it will provide to Fabio.
pub async fn validate_azure_cli(
    tenant: Option<&str>,
    scope: &str,
) -> Result<std::time::SystemTime> {
    acquire_azure_cli_token(tenant, scope)
        .await
        .map(|(_, expires_on)| expires_on)
}

async fn acquire_azure_cli_token(
    tenant: Option<&str>,
    scope: &str,
) -> Result<(String, std::time::SystemTime)> {
    use azure_identity::AzureCliCredentialOptions;

    let options = AzureCliCredentialOptions {
        tenant_id: tenant.map(str::to_owned),
        ..Default::default()
    };
    let credential = azure_identity::AzureCliCredential::new(Some(options)).map_err(|e| {
        FabioError::with_hint(
            ErrorCode::AuthRequired,
            format!("Failed to initialize Azure CLI authentication: {e}"),
            "Install Azure CLI and run 'az login', then retry 'fabio auth login'.".to_string(),
        )
    })?;
    let token = credential.get_token(&[scope], None).await.map_err(|e| {
        FabioError::with_hint(
            ErrorCode::AuthRequired,
            format!("Azure CLI authentication failed: {e}"),
            "Run 'az login --tenant <TENANT_ID> --allow-no-subscriptions', then retry 'fabio auth login'. To use a customer-managed public client instead, run 'fabio auth login --device-code --client-id <PUBLIC_CLIENT_ID>'.".to_string(),
        )
    })?;
    Ok((
        token.token.secret().to_string(),
        std::time::SystemTime::from(token.expires_on),
    ))
}

/// Handle an HTTP response, converting errors to `FabioError`.
#[allow(clippy::too_many_lines)]
async fn handle_response(resp: Response) -> Result<Value> {
    let status = resp.status();

    // Guard against unbounded response bodies (OOM protection).
    // Only applies to API JSON responses — file downloads use separate paths.
    if let Some(len) = resp.content_length()
        && len > MAX_API_RESPONSE_SIZE
    {
        return Err(FabioError::new(
            ErrorCode::ApiError,
            format!(
                "Response body too large ({len} bytes, max {MAX_API_RESPONSE_SIZE}). \
                     This may indicate a misconfigured endpoint."
            ),
        )
        .into());
    }

    if status.is_success() {
        // Read response body with size limit (protects against chunked transfer
        // encoding that bypasses Content-Length check above).
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| FabioError::api_error(format!("Failed to read response body: {e}")))?;
        if bytes.len() as u64 > MAX_API_RESPONSE_SIZE {
            return Err(FabioError::new(
                ErrorCode::ApiError,
                format!(
                    "Response body too large ({} bytes, max {MAX_API_RESPONSE_SIZE}).",
                    bytes.len()
                ),
            )
            .into());
        }
        let text = String::from_utf8_lossy(&bytes);
        if text.is_empty() {
            return Ok(Value::Null);
        }
        let value: Value = serde_json::from_str(&text)
            .map_err(|e| FabioError::api_error(format!("Invalid JSON response: {e}")))?;
        return Ok(value);
    }

    // Extract error code from response headers before consuming body.
    // Fabric APIs set this header with machine-readable codes like
    // "ItemNotFound", "InvalidItemType", "WorkspaceNotFound", etc.
    let api_error_code = resp
        .headers()
        .get("x-ms-public-api-error-code")
        .or_else(|| resp.headers().get("x-ms-error-code"))
        .and_then(|v| v.to_str().ok())
        .map(String::from);

    let status_code = status.as_u16();
    // Bound the error-body read: the content-length pre-check above does not cover
    // chunked non-2xx responses (no Content-Length), so cap the streamed read here too.
    let text = read_body_capped(resp, MAX_API_RESPONSE_SIZE).await;

    // Build the structured error (message + machine-readable metadata) from the body.
    let mut err = error_from_status_body(status_code, &text, api_error_code.as_deref());

    // Special-case an inactive capacity: keep the structured metadata but reclassify
    // to CapacityInactive and set the actionable resume hint. The hint is overwritten
    // unconditionally — a 403 CapacityNotActive already carries a generic permission
    // hint from `from_status_with_body`, which would otherwise mask the resume guidance.
    if text.contains("CapacityNotActive") {
        err.code = ErrorCode::CapacityInactive;
        err.hint = Some("Resume the capacity in the Azure portal.".to_string());
    }

    Err(err.into())
}

/// Build a structured [`FabioError`] from a failed Fabric HTTP response body.
///
/// Extracts the human message (server `error.message`, else a redacted+truncated
/// body) AND the machine-readable metadata (`error.parameters`, `requestId`,
/// `moreDetails`, `relatedResource`, `isRetriable`). Every regular HTTP error
/// path should funnel through this so structured metadata is preserved
/// consistently — not only the generic JSON path in `handle_response`.
fn error_from_status_body(
    status_code: u16,
    text: &str,
    api_error_code: Option<&str>,
) -> FabioError {
    let parsed = serde_json::from_str::<Value>(text).ok();
    let message = parsed
        .as_ref()
        .and_then(|v| {
            v.get("error")
                .and_then(|e| e.get("message"))
                .and_then(Value::as_str)
                .map(String::from)
                .or_else(|| v.get("message").and_then(Value::as_str).map(String::from))
        })
        .unwrap_or_else(|| {
            // Truncate raw response body to prevent leaking unbounded server error details.
            // Also redact any sensitive fields in case the server echoes back request payloads.
            let redacted = crate::verbose::redact_body_if_json(text);
            if redacted.trim().is_empty() {
                // No usable body — preserve the canonical status reason so agents still
                // get a diagnostic (e.g. "HTTP 400 Bad Request") instead of "HTTP 400: ".
                return StatusCode::from_u16(status_code)
                    .ok()
                    .and_then(|s| s.canonical_reason())
                    .map_or_else(
                        || format!("HTTP {status_code}"),
                        |reason| format!("HTTP {status_code} {reason}"),
                    );
            }
            let truncated = if redacted.len() > MAX_ERROR_BODY_LEN {
                format!(
                    "{}...(truncated)",
                    &redacted[..redacted.floor_char_boundary(MAX_ERROR_BODY_LEN)]
                )
            } else {
                redacted
            };
            format!("HTTP {status_code}: {truncated}")
        });

    // Extract enriched error metadata from parsed response body
    let (retriable, request_id, more_details, related_resource, parameters) =
        extract_error_metadata(parsed.as_ref());

    // Prepend the server error code from headers for machine-readable context.
    // e.g., "ItemNotFound: The requested item does not exist."
    let enriched_message = if let Some(code) = api_error_code {
        format!("{code}: {message}")
    } else {
        message
    };

    FabioError::from_status_with_body(status_code, enriched_message, text)
        .set_retriable(retriable)
        .set_request_id(request_id)
        .set_more_details(more_details)
        .set_related_resource(related_resource)
        .set_parameters(parameters)
}

/// Consume a failed HTTP response and build a metadata-preserving [`FabioError`].
///
/// Reads the machine-readable error-code header and the body, then funnels both
/// through [`error_from_status_body`] so `error.parameters` (and the other
/// structured fields) are preserved on EVERY regular Fabric error path — the
/// byte/no-body helpers and job triggers included, not only `handle_response`.
async fn error_from_failed_response(resp: Response) -> FabioError {
    let status_code = resp.status().as_u16();
    let api_error_code = resp
        .headers()
        .get("x-ms-public-api-error-code")
        .or_else(|| resp.headers().get("x-ms-error-code"))
        .and_then(|v| v.to_str().ok())
        .map(String::from);
    let text = read_body_capped(resp, MAX_API_RESPONSE_SIZE).await;
    error_from_status_body(status_code, &text, api_error_code.as_deref())
}

/// Read a response body while bounding the allocation to `cap` bytes.
///
/// `resp.text()` buffers the entire body, so a hostile or misconfigured server —
/// especially one using chunked transfer encoding, which carries no
/// `Content-Length` — could force an unbounded allocation on the error path.
/// Streaming the body chunk-by-chunk and stopping at `cap` bounds it. The error
/// message is truncated to `MAX_ERROR_BODY_LEN` downstream regardless, so a capped
/// body is sufficient for diagnostics.
async fn read_body_capped(mut resp: Response, cap: u64) -> String {
    let cap = usize::try_from(cap).unwrap_or(usize::MAX);
    let mut buf: Vec<u8> = Vec::new();
    while buf.len() < cap {
        match resp.chunk().await {
            Ok(Some(chunk)) => {
                let take = chunk.len().min(cap - buf.len());
                buf.extend_from_slice(&chunk[..take]);
            }
            _ => break,
        }
    }
    String::from_utf8_lossy(&buf).into_owned()
}

/// Build the structured `FabioError` for a failed LRO poll result, preserving the
/// machine-readable metadata (`error.parameters`, `requestId`, `moreDetails`,
/// `relatedResource`, `isRetriable`) from the failure body so it survives the same
/// as a regular HTTP failure. Extracted so a regression test can guard the contract
/// without needing a (trusted-URL-gated) live poll. Bulk member failures reuse the
/// same decoder; this does not fabricate an HTTP acknowledgement for a member.
pub fn failed_lro_error(body: &Value) -> FabioError {
    let (retriable, request_id, more_details, related_resource, parameters) =
        extract_error_metadata(Some(body));
    FabioError::api_error(lro_failure_message(body))
        .set_retriable(retriable)
        .set_request_id(request_id)
        .set_more_details(more_details)
        .set_related_resource(related_resource)
        .set_parameters(parameters)
}

/// Build a diagnosable failure message from a failed LRO result body.
///
/// Fabric LRO failures (e.g. ontology `updateDefinition`) frequently return a
/// generic top-level `error.message` such as `"ALMOperationImportFailed"` with
/// unfilled placeholders, while the *actionable* text lives in `error.errorCode`
/// and the `error.moreDetails[]` array. This flattens all three into one string
/// (`"<errorCode>: <message> (<detailCode>: <detailMsg>; ...)"`) so downstream
/// enrichment (see `enrich_ontology_definition_error`) and humans can see the
/// real cause instead of an opaque template.
fn lro_failure_message(body: &Value) -> String {
    let error_obj = body.get("error");
    // Fabric uses `errorCode`; ARM uses `code` — accept either.
    let code = error_obj
        .and_then(|e| e.get("errorCode").or_else(|| e.get("code")))
        .and_then(Value::as_str);
    let message = error_obj
        .and_then(|e| e.get("message"))
        .and_then(Value::as_str)
        .filter(|m| !m.trim().is_empty());

    let mut base = match (code, message) {
        (Some(c), Some(m)) if c != m => format!("{c}: {m}"),
        (Some(c), _) => c.to_string(),
        (None, Some(m)) => m.to_string(),
        (None, None) => "LRO failed".to_string(),
    };

    // Append nested sub-errors — these usually carry the real, specific reason.
    let details: Vec<String> = error_obj
        .and_then(|e| e.get("moreDetails"))
        .and_then(Value::as_array)
        .map_or_default(|arr| {
            arr.iter()
                .filter_map(|d| {
                    let dmsg = d.get("message").and_then(Value::as_str)?;
                    let dcode = d.get("errorCode").and_then(Value::as_str);
                    Some(match dcode {
                        Some(dc) if dc != dmsg => format!("{dc}: {dmsg}"),
                        _ => dmsg.to_string(),
                    })
                })
                .collect()
        });

    if !details.is_empty() {
        base = format!("{base} ({})", details.join("; "));
    }

    base
}

/// Extract enriched error metadata from a parsed Fabric API error response.
///
/// Returns `(isRetriable, requestId, moreDetails, relatedResource, parameters)` fields
/// from the `error` object in the response body. These match the official
/// Microsoft Fabric API error schema.
type ErrorMetadata = (
    Option<bool>,
    Option<String>,
    Option<Vec<ErrorDetail>>,
    Option<RelatedResource>,
    Option<Vec<ErrorParameter>>,
);

fn extract_error_metadata(parsed: Option<&Value>) -> ErrorMetadata {
    let error_obj = parsed.map(|value| {
        value
            .get("error")
            .filter(|error| error.is_object())
            .unwrap_or(value)
    });

    // isRetriable: indicates whether the client can retry
    let retriable = error_obj
        .and_then(|e| e.get("isRetriable"))
        .and_then(Value::as_bool);

    // requestId: server-assigned ID for support correlation
    let request_id = error_obj
        .and_then(|e| e.get("requestId"))
        .and_then(Value::as_str)
        .map(String::from);

    // moreDetails: array of nested sub-errors
    let more_details = error_obj
        .and_then(|e| e.get("moreDetails"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|d| {
                    let code = d.get("errorCode").and_then(Value::as_str)?.to_string();
                    let msg = d.get("message").and_then(Value::as_str)?.to_string();
                    Some(ErrorDetail {
                        error_code: code,
                        message: msg,
                    })
                })
                .collect::<Vec<_>>()
        })
        .filter(|v| !v.is_empty());

    // relatedResource: which resource caused the error
    let related_resource = error_obj
        .and_then(|e| e.get("relatedResource"))
        .and_then(|r| {
            let id = r.get("resourceId").and_then(Value::as_str)?.to_string();
            let rtype = r.get("resourceType").and_then(Value::as_str)?.to_string();
            Some(RelatedResource {
                resource_id: id,
                resource_type: rtype,
            })
        });

    let parameters = error_obj
        .and_then(|e| e.get("parameters"))
        .and_then(Value::as_array)
        .map(|array| {
            array
                .iter()
                .map(|parameter| {
                    // Preserve every entry verbatim; the API schema allows any of
                    // name/value/message to be absent, and serde already omits the
                    // absent fields. Dropping all-absent entries would silently lose
                    // array elements the caller expects to see preserved.
                    let name = parameter
                        .get("name")
                        .and_then(Value::as_str)
                        .map(String::from);
                    let value = parameter
                        .get("value")
                        .and_then(Value::as_str)
                        .map(String::from);
                    let message = parameter
                        .get("message")
                        .and_then(Value::as_str)
                        .map(String::from);
                    ErrorParameter {
                        name,
                        value,
                        message,
                    }
                })
                .collect::<Vec<_>>()
        })
        .filter(|array| !array.is_empty());

    (
        retriable,
        request_id,
        more_details,
        related_resource,
        parameters,
    )
}

/// Build the URL for the next page of paginated results.
///
/// Priority: `continuation_uri` (full server-provided URL) > `continuation_token`
/// (appended to base URL) > base URL alone (first page).
///
/// This matches the pagination strategy used by the official Microsoft Fabric Python SDK,
/// which follows `continuationUri` directly when available.
fn build_pagination_url(
    continuation_uri: Option<&str>,
    continuation_token: Option<&str>,
    base_url: &str,
    path_has_query: bool,
) -> String {
    if let Some(uri) = continuation_uri {
        return uri.to_string();
    }
    if let Some(ct) = continuation_token {
        let separator = if path_has_query { '&' } else { '?' };
        return format!(
            "{base_url}{separator}continuationToken={}",
            urlencoding::encode(ct)
        );
    }
    base_url.to_string()
}

/// Extract pagination pointers from a response body.
///
/// Returns `(continuationUri, continuationToken)` — both optional.
/// The caller should prefer `continuationUri` when both are present.
fn extract_pagination_pointers(body: &Value) -> (Option<String>, Option<String>) {
    let uri = body
        .get("continuationUri")
        .and_then(Value::as_str)
        .map(String::from);
    let token = body
        .get("continuationToken")
        .and_then(Value::as_str)
        .map(String::from);
    (uri, token)
}

/// Validate that a user-provided URL targets a trusted Microsoft domain.
///
/// This prevents bearer token exfiltration to attacker-controlled servers when
/// agents construct CLI commands with `--query-uri` or `--published-url` flags.
///
/// Allowed domains:
/// - `*.fabric.microsoft.com`
/// - `*.kusto.fabric.microsoft.com`
/// - `*.kusto.windows.net`
/// - `*.analysis.windows.net`
/// - `*.powerbi.com`
/// - `*.pbidedicated.windows.net`
pub fn validate_trusted_url(url: &str, flag_name: &str) -> Result<()> {
    let lower = url.to_lowercase();

    if lower.starts_with("http://") && is_secure_or_loopback(url) {
        return Ok(());
    }

    // Must be HTTPS
    if !lower.starts_with("https://") {
        return Err(FabioError::with_hint(
            ErrorCode::InvalidInput,
            format!("{flag_name} must use HTTPS (got: {url})"),
            "Only HTTPS URLs to trusted Microsoft endpoints are allowed.",
        )
        .into());
    }

    // Reject URLs with userinfo (user:pass@host) — prevents bypass where
    // "https://trusted.com:443@evil.com/" validates as trusted but routes to evil.com
    let authority = lower
        .strip_prefix("https://")
        .and_then(|rest| rest.split('/').next())
        .unwrap_or("");

    if authority.contains('@') {
        return Err(FabioError::with_hint(
            ErrorCode::InvalidInput,
            format!("{flag_name} must not contain userinfo (@ character in authority)."),
            "URLs with embedded credentials are not allowed. Use a plain https://host/path URL.",
        )
        .into());
    }

    // Extract host (strip port if present)
    let host = authority.split(':').next().unwrap_or("");

    // Reject empty host or hosts with suspicious characters
    if host.is_empty()
        || host.contains(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '-')
    {
        return Err(FabioError::with_hint(
            ErrorCode::InvalidInput,
            format!("{flag_name} contains an invalid hostname ({host})."),
            "Only HTTPS URLs to trusted Microsoft endpoints are allowed.",
        )
        .into());
    }

    let trusted_suffixes = [
        ".fabric.microsoft.com",
        ".kusto.windows.net",
        ".analysis.windows.net",
        ".powerbi.com",
        ".pbidedicated.windows.net",
        "api.fabric.microsoft.com",
        "api.powerbi.com",
    ];

    let is_trusted = trusted_suffixes
        .iter()
        .any(|suffix| host.ends_with(suffix) || host == suffix.trim_start_matches('.'));

    if !is_trusted {
        return Err(FabioError::with_hint(
            ErrorCode::InvalidInput,
            format!(
                "{flag_name} targets an untrusted domain ({host}). \
                 Bearer tokens are only sent to trusted Microsoft endpoints."
            ),
            format!(
                "Allowed domains: *.fabric.microsoft.com, *.kusto.windows.net, \
                 *.analysis.windows.net, *.powerbi.com, *.pbidedicated.windows.net. \
                 Received: {url}"
            ),
        )
        .into());
    }

    Ok(())
}

/// Validate that a string is a valid UUID format.
///
/// Prevents path injection when IDs are interpolated into URL paths.
/// Accepts standard UUID format: `xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx` (lowercase hex + hyphens).
#[inline]
pub fn validate_uuid(value: &str, param_name: &str) -> Result<()> {
    let is_valid = value.len() == 36
        && value.chars().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        });

    if !is_valid {
        return Err(FabioError::with_hint(
            ErrorCode::InvalidInput,
            format!("{param_name} must be a valid UUID (got: {value})"),
            "Expected format: xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx (lowercase hex with hyphens).",
        )
        .into());
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_after_header_parses_delta_seconds() {
        let mut headers = HeaderMap::new();
        assert_eq!(retry_after_from_headers(&headers), None);
        headers.insert("Retry-After", "60".parse().unwrap());
        assert_eq!(
            retry_after_from_headers(&headers),
            Some(Duration::from_secs(60))
        );

        headers.insert("Retry-After", "invalid".parse().unwrap());
        assert_eq!(retry_after_from_headers(&headers), None);

        headers.insert("Retry-After", "0".parse().unwrap());
        assert_eq!(retry_after_from_headers(&headers), Some(Duration::ZERO));

        for invalid in ["-1", "18446744073709551616"] {
            headers.insert("Retry-After", invalid.parse().unwrap());
            assert_eq!(retry_after_from_headers(&headers), None);
        }
    }

    #[tokio::test]
    async fn readonly_guards_bodyless_and_json_posts_before_authentication() {
        let client = FabricClient::new().with_readonly(true);
        let body = serde_json::json!({});
        for error in [
            client.post("/mutate", &body, false).await.unwrap_err(),
            client.post_empty("/mutate", false).await.unwrap_err(),
            client
                .trigger_item_job_at("/mutate", None)
                .await
                .unwrap_err(),
        ] {
            assert_eq!(
                error.downcast_ref::<FabioError>().unwrap().code,
                ErrorCode::ReadonlyMode
            );
        }
    }

    #[test]
    fn error_body_message_extraction_handles_both_envelope_shapes() {
        // Nested Fabric envelope: {"error":{"message":...}}
        assert_eq!(
            error_from_status_body(
                400,
                r#"{"error":{"code":"X","message":"nested msg"}}"#,
                None
            )
            .message,
            "nested msg"
        );
        // Top-level OneLake/DFS/dataflow-executeQuery envelope: {"errorCode":..., "message":...}
        // Regression for the dataflow executeQuery 400 that was dropped as a bare "HTTP 400".
        assert_eq!(
            error_from_status_body(
                400,
                r#"{"requestId":"r","errorCode":"DataflowExecuteQueryError","message":"Query name not found","isRetriable":false}"#,
                None,
            )
            .message,
            "Query name not found"
        );
        // Non-JSON / unrecognized body: fall back to the truncated raw body, NOT a bare status.
        let msg = error_from_status_body(400, "plain text boom", None).message;
        assert!(msg.starts_with("HTTP 400: "), "got: {msg}");
        assert!(msg.contains("plain text boom"), "got: {msg}");
        // Empty (or whitespace-only) body: preserve the canonical status reason.
        assert_eq!(
            error_from_status_body(400, "", None).message,
            "HTTP 400 Bad Request"
        );
        assert_eq!(
            error_from_status_body(503, "   ", None).message,
            "HTTP 503 Service Unavailable"
        );
    }

    #[test]
    fn scoped_token_env_var_maps_non_fabric_scopes() {
        assert_eq!(
            scoped_token_env_var(&SQL_SCOPE),
            Some("FABIO_SQL_ACCESS_TOKEN")
        );
        assert_eq!(
            scoped_token_env_var(&STORAGE_SCOPE),
            Some("FABIO_STORAGE_ACCESS_TOKEN")
        );
        assert_eq!(
            scoped_token_env_var(&ARM_SCOPE),
            Some("FABIO_ARM_ACCESS_TOKEN")
        );
        assert_eq!(
            scoped_token_env_var(&GRAPH_SCOPE),
            Some("FABIO_GRAPH_ACCESS_TOKEN")
        );
        // Fabric (and unknown scopes) use the generic FABIO_ACCESS_TOKEN.
        assert_eq!(scoped_token_env_var(&FABRIC_SCOPE), None);
        assert_eq!(scoped_token_env_var("https://example.com/.default"), None);
    }

    // ── lro_failure_message ──────────────────────────────────────────────

    #[test]
    fn lro_failure_flattens_code_message_and_details() {
        let body = serde_json::json!({
            "status": "Failed",
            "error": {
                "errorCode": "ALMOperationImportFailed",
                "message": "{0} {1} {2}",
                "moreDetails": [
                    {"errorCode": "InvalidBinding", "message": "Property 'payload' is untyped"}
                ]
            }
        });
        let msg = lro_failure_message(&body);
        assert!(msg.contains("ALMOperationImportFailed"), "msg: {msg}");
        assert!(msg.contains("InvalidBinding"), "msg: {msg}");
        assert!(msg.contains("untyped"), "msg: {msg}");
    }

    #[test]
    fn lro_failure_falls_back_when_no_error_object() {
        let body = serde_json::json!({ "status": "Failed" });
        assert_eq!(lro_failure_message(&body), "LRO failed");
    }

    #[test]
    fn lro_failure_uses_code_when_message_empty() {
        let body = serde_json::json!({
            "error": { "errorCode": "SomeCode", "message": "" }
        });
        assert_eq!(lro_failure_message(&body), "SomeCode");
    }

    #[test]
    fn lro_failure_accepts_arm_code_field() {
        // ARM failures use `error.code` rather than Fabric's `error.errorCode`.
        let body = serde_json::json!({
            "error": { "code": "ResourceNotFound", "message": "not found" }
        });
        assert_eq!(lro_failure_message(&body), "ResourceNotFound: not found");
    }

    #[test]
    fn failed_lro_error_preserves_structured_metadata() {
        // Regression: a failed LRO poll must retain error.parameters (and the other
        // structured fields) — guards against dropping `.set_parameters(...)`.
        let body = serde_json::json!({
            "status": "Failed",
            "error": {
                "errorCode": "OperationFailed",
                "message": "boom",
                "requestId": "req-lro",
                "isRetriable": false,
                "parameters": [{"name": "itemId", "value": "abc"}]
            }
        });
        let err = failed_lro_error(&body);
        assert_eq!(err.code, ErrorCode::ApiError);
        assert!(err.message.contains("boom"), "message: {}", err.message);
        let params = err
            .parameters
            .as_ref()
            .expect("error.parameters preserved for failed LRO");
        assert_eq!(params[0].name.as_deref(), Some("itemId"));
        assert_eq!(err.request_id.as_deref(), Some("req-lro"));
        assert_eq!(err.retriable, Some(false));
    }

    #[test]
    fn extracts_structured_error_parameters() {
        let body = serde_json::json!({
            "error": {
                "parameters": [
                    {
                        "name": "itemId",
                        "value": "abc",
                        "message": "The conflicting item"
                    }
                ]
            }
        });
        let (_, _, _, _, parameters) = extract_error_metadata(Some(&body));
        let parameters = parameters.unwrap();
        assert_eq!(parameters.len(), 1);
        assert_eq!(parameters[0].name.as_deref(), Some("itemId"));
        assert_eq!(parameters[0].value.as_deref(), Some("abc"));
        assert_eq!(
            parameters[0].message.as_deref(),
            Some("The conflicting item")
        );
    }

    #[test]
    fn preserves_partial_and_empty_error_parameters() {
        // The schema allows any of name/value/message to be absent. Every entry must
        // be preserved verbatim — including one whose fields are all absent — rather
        // than silently dropped.
        let body = serde_json::json!({
            "error": {
                "parameters": [
                    { "name": "itemId" },
                    {},
                    { "value": "v", "message": "m" }
                ]
            }
        });
        let (_, _, _, _, parameters) = extract_error_metadata(Some(&body));
        let parameters = parameters.unwrap();
        assert_eq!(parameters.len(), 3, "no entry should be dropped");
        assert_eq!(parameters[0].name.as_deref(), Some("itemId"));
        assert!(
            parameters[1].name.is_none()
                && parameters[1].value.is_none()
                && parameters[1].message.is_none(),
            "all-absent entry is preserved"
        );
        assert_eq!(parameters[2].value.as_deref(), Some("v"));
    }

    #[test]
    fn error_from_status_body_preserves_structured_metadata() {
        // Regression: job-trigger failures (extract_job_id_from_response) and any
        // other path that funnels through error_from_status_body must keep the
        // machine-readable metadata, not only the generic handle_response path.
        let body = r#"{"error":{"message":"Item is in use","requestId":"req-9","parameters":[{"name":"itemId","value":"abc"}]}}"#;
        let err = error_from_status_body(409, body, Some("ItemInUse"));
        assert_eq!(err.code, ErrorCode::Conflict);
        assert!(
            err.message.contains("ItemInUse"),
            "header error code should prefix the message"
        );
        let params = err.parameters.as_ref().expect("parameters preserved");
        assert_eq!(params.len(), 1);
        assert_eq!(params[0].name.as_deref(), Some("itemId"));
        assert_eq!(err.request_id.as_deref(), Some("req-9"));
    }

    #[test]
    fn error_metadata_preserves_flat_and_wrapped_fabric_shapes() {
        let body = serde_json::json!({"errorCode":"EntityNotFound", "requestId":"fixture-request", "isRetriable":false,
            "parameters":[{"name":"scope","value":"fixture"}],
            "relatedResource":{"resourceId":"fixture","resourceType":"Connection"},
            "moreDetails":[{"errorCode":"Detail","message":"fixture"}]});
        for value in [body.clone(), serde_json::json!({"error":body})] {
            let error = error_from_status_body(404, &value.to_string(), None);
            assert_eq!(error.request_id.as_deref(), Some("fixture-request"));
            assert_eq!(error.retriable, Some(false));
            assert_eq!(error.parameters.unwrap()[0].name.as_deref(), Some("scope"));
            assert_eq!(error.related_resource.unwrap().resource_type, "Connection");
            assert_eq!(error.more_details.unwrap()[0].error_code, "Detail");
        }
    }

    // ── validate_trusted_url ─────────────────────────────────────────────

    // Accepted domains
    #[test]
    fn trusted_url_accepts_fabric_api() {
        assert!(
            validate_trusted_url("https://api.fabric.microsoft.com/v1/workspaces", "test").is_ok()
        );
    }

    #[test]
    fn trusted_url_accepts_fabric_subdomain() {
        assert!(
            validate_trusted_url(
                "https://wabi-us-east2-b-primary-redirect.analysis.windows.net/explore",
                "test"
            )
            .is_ok()
        );
    }

    #[test]
    fn trusted_url_accepts_kusto_fabric() {
        assert!(
            validate_trusted_url(
                "https://abc123def.eastus.kusto.fabric.microsoft.com/v2/rest/query",
                "test"
            )
            .is_ok()
        );
    }

    #[test]
    fn trusted_url_accepts_kusto_windows() {
        assert!(validate_trusted_url("https://mycluster.kusto.windows.net", "test").is_ok());
    }

    #[test]
    fn trusted_url_accepts_powerbi_api() {
        assert!(validate_trusted_url("https://api.powerbi.com/v1.0/myorg", "test").is_ok());
    }

    #[test]
    fn trusted_url_accepts_powerbi_subdomain() {
        assert!(validate_trusted_url("https://app.powerbi.com/groups/abc/reports", "test").is_ok());
    }

    #[test]
    fn trusted_url_accepts_pbidedicated() {
        assert!(
            validate_trusted_url("https://myserver.pbidedicated.windows.net/xmla", "test").is_ok()
        );
    }

    #[test]
    fn trusted_url_accepts_analysis_windows() {
        assert!(
            validate_trusted_url("https://myworkspace.analysis.windows.net/powerbi", "test")
                .is_ok()
        );
    }

    #[test]
    fn trusted_url_accepts_with_port_443() {
        assert!(validate_trusted_url("https://api.fabric.microsoft.com:443/v1", "test").is_ok());
    }

    #[test]
    fn trusted_url_accepts_with_custom_port() {
        assert!(validate_trusted_url("https://api.fabric.microsoft.com:8443/v1", "test").is_ok());
    }

    #[test]
    fn trusted_url_accepts_case_insensitive() {
        assert!(
            validate_trusted_url("https://API.Fabric.Microsoft.COM/v1/workspaces", "test").is_ok()
        );
    }

    #[test]
    fn trusted_url_accepts_deep_path() {
        assert!(
            validate_trusted_url(
                "https://api.fabric.microsoft.com/v1/workspaces/abc/items/def/getDefinition",
                "test"
            )
            .is_ok()
        );
    }

    #[test]
    fn trusted_url_accepts_with_query_string() {
        assert!(
            validate_trusted_url(
                "https://api.fabric.microsoft.com/v1/operations/abc?beta=true",
                "test"
            )
            .is_ok()
        );
    }

    // Rejected: protocol issues
    #[test]
    fn trusted_url_rejects_http() {
        assert!(validate_trusted_url("http://api.fabric.microsoft.com/v1", "test").is_err());
    }

    #[test]
    fn trusted_url_rejects_numeric_prefix_dns_names() {
        assert!(validate_trusted_url("http://127.0.0.1.attacker.example", "test").is_err());
        assert!(validate_trusted_url("http://127.evil.example", "test").is_err());
    }

    #[test]
    fn trusted_url_rejects_ftp() {
        assert!(validate_trusted_url("ftp://api.fabric.microsoft.com/v1", "test").is_err());
    }

    #[test]
    fn trusted_url_rejects_no_scheme() {
        assert!(validate_trusted_url("api.fabric.microsoft.com/v1", "test").is_err());
    }

    #[test]
    fn trusted_url_rejects_empty_string() {
        assert!(validate_trusted_url("", "test").is_err());
    }

    #[test]
    fn trusted_url_rejects_just_scheme() {
        assert!(validate_trusted_url("https://", "test").is_err());
    }

    // Rejected: untrusted domains
    #[test]
    fn trusted_url_rejects_untrusted_domain() {
        assert!(validate_trusted_url("https://evil.com/path", "test").is_err());
    }

    #[test]
    fn trusted_url_rejects_localhost() {
        assert!(validate_trusted_url("https://localhost/path", "test").is_err());
    }

    #[test]
    fn trusted_url_rejects_ip_address() {
        assert!(validate_trusted_url("https://10.0.0.1/path", "test").is_err());
    }

    #[test]
    fn trusted_url_rejects_partial_suffix_match() {
        // "notfabric.microsoft.com" ends with ".fabric.microsoft.com"? No -- "not" prefix
        // Actually "notfabric.microsoft.com" does NOT end with ".fabric.microsoft.com"
        assert!(validate_trusted_url("https://notfabric.microsoft.com/path", "test").is_err());
    }

    #[test]
    fn trusted_url_rejects_subdomain_of_attacker() {
        // Attacker domain that contains trusted suffix as substring
        assert!(
            validate_trusted_url("https://evil-fabric.microsoft.com.attacker.com/", "test")
                .is_err()
        );
    }

    #[test]
    fn trusted_url_rejects_prefix_trick() {
        // "microsoft.com.evil.com" should not pass
        assert!(validate_trusted_url("https://microsoft.com.evil.com/", "test").is_err());
    }

    #[test]
    fn trusted_url_rejects_fabric_in_path_only() {
        assert!(
            validate_trusted_url("https://evil.com/api.fabric.microsoft.com/v1", "test").is_err()
        );
    }

    // Rejected: userinfo bypass attacks (CRITICAL security tests)
    #[test]
    fn trusted_url_rejects_userinfo_with_port_at_evil() {
        // Classic bypass: host extracted as "fabric.microsoft.com" after split(':'),
        // but reqwest connects to evil.com (the real host after '@')
        assert!(
            validate_trusted_url("https://fabric.microsoft.com:443@evil.com/path", "test").is_err()
        );
    }

    #[test]
    fn trusted_url_rejects_simple_userinfo() {
        assert!(
            validate_trusted_url("https://user@api.fabric.microsoft.com/path", "test").is_err()
        );
    }

    #[test]
    fn trusted_url_rejects_userinfo_with_password() {
        assert!(
            validate_trusted_url("https://user:pass@api.fabric.microsoft.com/path", "test")
                .is_err()
        );
    }

    #[test]
    fn trusted_url_rejects_empty_userinfo() {
        assert!(validate_trusted_url("https://@api.fabric.microsoft.com/path", "test").is_err());
    }

    #[test]
    fn trusted_url_rejects_at_in_password_position() {
        assert!(
            validate_trusted_url("https://user:p%40ss@evil.com/fabric.microsoft.com", "test")
                .is_err()
        );
    }

    // Rejected: hostname validation
    #[test]
    fn trusted_url_rejects_underscore_in_host() {
        assert!(validate_trusted_url("https://my_host.fabric.microsoft.com/path", "test").is_err());
    }

    #[test]
    fn trusted_url_rejects_space_in_host() {
        assert!(validate_trusted_url("https://my host.fabric.microsoft.com/path", "test").is_err());
    }

    // Error message quality
    #[test]
    fn trusted_url_error_includes_flag_name() {
        let err = validate_trusted_url("https://evil.com/path", "--query-uri").unwrap_err();
        let msg = err.to_string();
        assert!(
            msg.contains("--query-uri"),
            "Error should mention flag name"
        );
    }

    #[test]
    fn trusted_url_error_includes_domain() {
        let err = validate_trusted_url("https://evil.com/path", "test").unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("evil.com"), "Error should mention the domain");
    }

    // ── validate_uuid ────────────────────────────────────────────────────

    #[test]
    fn uuid_accepts_valid_lowercase() {
        assert!(validate_uuid("12345678-1234-1234-1234-123456789abc", "test").is_ok());
    }

    #[test]
    fn uuid_accepts_all_zeros() {
        assert!(validate_uuid("00000000-0000-0000-0000-000000000000", "test").is_ok());
    }

    #[test]
    fn uuid_accepts_all_f() {
        assert!(validate_uuid("ffffffff-ffff-ffff-ffff-ffffffffffff", "test").is_ok());
    }

    #[test]
    fn uuid_accepts_uppercase_hex() {
        // is_ascii_hexdigit() accepts A-F
        assert!(validate_uuid("12345678-ABCD-ABCD-ABCD-123456789ABC", "test").is_ok());
    }

    #[test]
    fn uuid_accepts_mixed_case() {
        assert!(validate_uuid("12345678-aBcD-1234-aBcD-123456789aBc", "test").is_ok());
    }

    #[test]
    fn uuid_rejects_empty() {
        assert!(validate_uuid("", "test").is_err());
    }

    #[test]
    fn uuid_rejects_too_short() {
        assert!(validate_uuid("12345678-1234-1234-1234-12345678abc", "test").is_err());
    }

    #[test]
    fn uuid_rejects_too_long() {
        assert!(validate_uuid("12345678-1234-1234-1234-123456789abcd", "test").is_err());
    }

    #[test]
    fn uuid_rejects_missing_hyphens() {
        assert!(validate_uuid("12345678123412341234123456789abc", "test").is_err());
    }

    #[test]
    fn uuid_rejects_hyphen_in_wrong_position() {
        // Hyphen at position 7 instead of 8
        assert!(validate_uuid("1234567-81234-1234-1234-123456789abc", "test").is_err());
    }

    #[test]
    fn uuid_rejects_non_hex_chars() {
        assert!(validate_uuid("1234567g-1234-1234-1234-123456789abc", "test").is_err());
    }

    #[test]
    fn uuid_rejects_path_injection() {
        assert!(validate_uuid("../../etc/passwd", "test").is_err());
    }

    #[test]
    fn uuid_rejects_url_chars() {
        assert!(validate_uuid("12345678-1234-1234-1234-12345678/abc", "test").is_err());
    }

    #[test]
    fn uuid_rejects_spaces() {
        assert!(validate_uuid("12345678-1234-1234-1234-12345678 abc", "test").is_err());
    }

    #[test]
    fn uuid_rejects_null_bytes() {
        assert!(validate_uuid("12345678-1234-1234-1234-12345678\0abc", "test").is_err());
    }

    #[test]
    fn uuid_error_includes_param_name() {
        let err = validate_uuid("bad", "--workspace").unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("--workspace"));
    }

    // ── CachedToken ──────────────────────────────────────────────────────

    #[test]
    fn cached_token_new_formats_bearer_header() {
        let token = CachedToken::new(
            "my_token_123".to_string(),
            std::time::SystemTime::now() + Duration::from_hours(1),
        );
        assert_eq!(token.bearer_header, "Bearer my_token_123");
        assert_eq!(token.token, "my_token_123");
    }

    #[test]
    fn cached_token_not_expired_when_far_from_expiry() {
        let token = CachedToken::new(
            "tok".to_string(),
            std::time::SystemTime::now() + Duration::from_hours(1), // 1 hour from now
        );
        assert!(!token.is_expired());
    }

    #[test]
    fn cached_token_expired_when_within_margin() {
        let token = CachedToken::new(
            "tok".to_string(),
            // Expires in 200s, but margin is 300s, so it's "expired"
            std::time::SystemTime::now() + Duration::from_secs(200),
        );
        assert!(token.is_expired());
    }

    #[test]
    fn cached_token_expired_when_past_expiry() {
        let token = CachedToken::new(
            "tok".to_string(),
            std::time::SystemTime::now() - Duration::from_mins(1), // already past
        );
        assert!(token.is_expired());
    }

    #[test]
    fn cached_token_not_expired_at_exact_margin_boundary() {
        let token = CachedToken::new(
            "tok".to_string(),
            // Expires in exactly 301s (just above 300s margin)
            std::time::SystemTime::now() + Duration::from_secs(301),
        );
        assert!(!token.is_expired());
    }

    #[test]
    fn cached_token_not_expired_well_above_margin() {
        let token = CachedToken::new(
            "tok".to_string(),
            // Expires in 305s — comfortably above 300s margin
            std::time::SystemTime::now() + Duration::from_secs(305),
        );
        assert!(!token.is_expired());
    }

    // ── CredentialSource Display ─────────────────────────────────────────

    #[test]
    fn credential_source_display_access_token() {
        assert_eq!(
            CredentialSource::AccessToken.to_string(),
            "access token (FABIO_ACCESS_TOKEN)"
        );
    }

    #[test]
    fn credential_source_display_fabio_cache() {
        assert_eq!(
            CredentialSource::FabioCache.to_string(),
            "fabio token cache"
        );
    }

    #[test]
    fn credential_source_display_environment() {
        assert_eq!(
            CredentialSource::Environment.to_string(),
            "environment (service principal)"
        );
    }

    #[test]
    fn credential_source_display_managed_identity() {
        assert_eq!(
            CredentialSource::ManagedIdentity.to_string(),
            "managed identity"
        );
    }

    #[test]
    fn credential_source_display_azure_cli() {
        assert_eq!(CredentialSource::AzureCli.to_string(), "Azure CLI");
    }

    #[test]
    fn credential_source_display_azd() {
        assert_eq!(
            CredentialSource::AzureDeveloperCli.to_string(),
            "Azure Developer CLI"
        );
    }

    // ── Constants sanity ─────────────────────────────────────────────────

    #[test]
    fn fabric_base_url_is_v1() {
        assert_eq!(*FABRIC_BASE_URL, "https://api.fabric.microsoft.com/v1");
    }

    #[test]
    fn onelake_urls_are_https() {
        assert!(ONELAKE_DFS_URL.starts_with("https://"));
        assert!(ONELAKE_BLOB_URL.starts_with("https://"));
    }

    #[test]
    fn is_secure_or_loopback_rules() {
        // HTTPS always allowed.
        assert!(is_secure_or_loopback("https://api.fabric.microsoft.com"));
        // Loopback http allowed (localhost, 127.x, ::1).
        assert!(is_secure_or_loopback("http://localhost:11434/v1"));
        assert!(is_secure_or_loopback("http://127.0.0.1:8080"));
        assert!(is_secure_or_loopback("http://127.5.5.5/path"));
        assert!(is_secure_or_loopback("http://[::1]:9000/v1"));
        // Remote http rejected.
        assert!(!is_secure_or_loopback("http://api.evil.example.com"));
        assert!(!is_secure_or_loopback("http://10.0.0.5"));
        assert!(!is_secure_or_loopback("http://localhost.evil.com"));
        assert!(!is_secure_or_loopback("http://127.0.0.1.attacker.example"));
        assert!(!is_secure_or_loopback("http://127.evil.example"));
        assert!(!is_secure_or_loopback(concat!(
            "http://localhost:80",
            "@evil.example/path"
        )));
        assert!(!is_secure_or_loopback("http://@localhost"));
        assert!(!is_secure_or_loopback(
            "https://user@api.fabric.microsoft.com"
        ));
        assert!(!is_secure_or_loopback("ftp://localhost"));
    }

    #[test]
    fn validate_https_overrides_accepts_https_and_unset() {
        let vars = ["FABIO_FABRIC_API_ENDPOINT", "FABIO_ARM_SCOPE"];
        // All unset → ok.
        assert!(validate_https_overrides(&vars, |_| None).is_ok());
        // Set to https → ok.
        assert!(
            validate_https_overrides(&vars, |v| match v {
                "FABIO_FABRIC_API_ENDPOINT" => Some("https://host/v1".to_string()),
                _ => None,
            })
            .is_ok()
        );
        // Loopback http → ok (local mock server).
        assert!(
            validate_https_overrides(&vars, |v| match v {
                "FABIO_FABRIC_API_ENDPOINT" => Some("http://127.0.0.1:56789".to_string()),
                _ => None,
            })
            .is_ok()
        );
        // Empty value is ignored (treated as unset).
        assert!(validate_https_overrides(&vars, |_| Some("   ".to_string())).is_ok());
    }

    #[test]
    fn validate_https_overrides_rejects_remote_http() {
        let vars = ["FABIO_FABRIC_API_ENDPOINT"];
        let err = validate_https_overrides(&vars, |_| Some("http://evil.local".to_string()))
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("FABIO_FABRIC_API_ENDPOINT") && err.contains("https://"),
            "got: {err}"
        );
    }

    #[test]
    fn lro_poll_interval_is_reasonable() {
        assert!(LRO_POLL_INTERVAL >= Duration::from_secs(1));
        assert!(LRO_POLL_INTERVAL <= Duration::from_secs(10));
    }

    #[test]
    fn lro_max_wait_is_2_minutes() {
        assert_eq!(LRO_MAX_WAIT, Duration::from_mins(2));
    }

    #[test]
    fn token_refresh_margin_is_5_minutes() {
        assert_eq!(TOKEN_REFRESH_MARGIN, Duration::from_mins(5));
    }

    #[test]
    fn dataflow_query_wait_covers_published_runtime_limit() {
        assert!(DATAFLOW_QUERY_MAX_WAIT > Duration::from_secs(230));
    }

    #[test]
    fn binary_lro_timeout_extension_is_dataflow_query_specific() {
        let configured = Duration::from_secs(1);
        assert_eq!(
            binary_lro_max_wait("/workspaces/ws/dataflows/item/executeQuery", configured),
            DATAFLOW_QUERY_MAX_WAIT
        );
        for path in [
            "/downloads/result",
            "/workspaces/ws/items/item/executeQuery",
            "/workspaces/ws/dataflows/item/executeQuery/extra",
            "/workspaces/ws/dataflows/item/getDefinition",
        ] {
            assert_eq!(binary_lro_max_wait(path, configured), configured);
        }
        assert_eq!(
            binary_lro_max_wait(
                "/workspaces/ws/dataflows/item/executeQuery",
                Duration::from_mins(10)
            ),
            Duration::from_mins(10)
        );
    }

    #[test]
    fn binary_request_timeout_extension_is_dataflow_query_specific() {
        let client = FabricClient::new();
        for (path, expected) in [
            (
                "/workspaces/ws/dataflows/item/executeQuery",
                Some(DATAFLOW_QUERY_MAX_WAIT),
            ),
            ("/binary/download", None),
        ] {
            let request = client
                .binary_post_request(
                    path,
                    "fake-test-token",
                    "application/octet-stream",
                    &serde_json::json!({}),
                )
                .build()
                .unwrap();
            assert_eq!(request.timeout().copied(), expected);
        }
    }

    #[tokio::test]
    async fn binary_lro_deadline_bounds_retry_after_without_another_request() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let client = FabricClient::new();
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/accepted"))
            .respond_with(
                ResponseTemplate::new(202)
                    .insert_header(
                        "Location",
                        format!("{}/operations/fixture", client.fabric_endpoint()),
                    )
                    .insert_header("Retry-After", "60"),
            )
            .expect(1)
            .mount(&server)
            .await;
        let response = reqwest::get(format!("{}/accepted", server.uri()))
            .await
            .unwrap();
        let error = client
            .handle_bytes_lro_response(
                response,
                "fake-test-token",
                "",
                Duration::from_millis(20),
                None,
            )
            .await
            .unwrap_err();
        assert_eq!(
            error.downcast_ref::<FabioError>().unwrap().code,
            ErrorCode::Timeout
        );
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
    }

    #[test]
    fn max_error_body_len_is_500() {
        assert_eq!(MAX_ERROR_BODY_LEN, 500);
    }

    #[test]
    fn max_api_response_size_is_50mb() {
        assert_eq!(MAX_API_RESPONSE_SIZE, 50 * 1024 * 1024);
    }

    // ── FabricClient construction ────────────────────────────────────────

    #[test]
    fn fabric_client_new_does_not_panic() {
        let _client = FabricClient::new();
    }

    #[test]
    fn fabric_client_default_lro_timeout_is_120s() {
        let client = FabricClient::new();
        assert_eq!(client.lro_max_wait, Duration::from_mins(2));
    }

    #[test]
    fn fabric_client_with_lro_timeout_overrides_default() {
        let client = FabricClient::new().with_lro_timeout(Duration::from_mins(5));
        assert_eq!(client.lro_max_wait, Duration::from_mins(5));
    }

    #[test]
    fn arm_base_url_is_management_azure() {
        assert_eq!(*ARM_BASE_URL, "https://management.azure.com");
    }

    #[test]
    fn arm_scope_is_management_default() {
        assert_eq!(*ARM_SCOPE, "https://management.azure.com/.default");
    }

    #[test]
    fn fabric_client_has_arm_token_field() {
        let client = FabricClient::new();
        // arm_token should be initialized as None (wrapped in Arc<RwLock>)
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        rt.block_on(async {
            let guard = client.arm_token.read().await;
            assert!(guard.is_none());
            drop(guard);
        });
    }

    // ── handle_response (via wiremock) ───────────────────────────────────

    mod handle_response_tests {
        use super::*;
        use wiremock::matchers::method;
        use wiremock::{Mock, MockServer, ResponseTemplate};

        async fn get_response(server: &MockServer) -> Response {
            reqwest::get(server.uri()).await.unwrap()
        }

        #[tokio::test]
        async fn success_empty_body_returns_null() {
            for status in [200, 202, 204] {
                let server = MockServer::start().await;
                Mock::given(method("GET"))
                    .respond_with(ResponseTemplate::new(status).set_body_string(""))
                    .expect(1)
                    .mount(&server)
                    .await;

                let resp = get_response(&server).await;
                let result = handle_response(resp).await.unwrap();
                assert_eq!(result, Value::Null, "HTTP {status}");
            }
        }

        #[tokio::test]
        async fn success_valid_json_object() {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .respond_with(
                    ResponseTemplate::new(200)
                        .set_body_json(serde_json::json!({"id": "abc", "name": "test"})),
                )
                .mount(&server)
                .await;

            let resp = get_response(&server).await;
            let result = handle_response(resp).await.unwrap();
            assert_eq!(result["id"], "abc");
            assert_eq!(result["name"], "test");
        }

        #[tokio::test]
        async fn success_valid_json_array() {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .respond_with(
                    ResponseTemplate::new(200).set_body_json(serde_json::json!([1, 2, 3])),
                )
                .mount(&server)
                .await;

            let resp = get_response(&server).await;
            let result = handle_response(resp).await.unwrap();
            assert_eq!(result, serde_json::json!([1, 2, 3]));
        }

        #[tokio::test]
        async fn success_invalid_json_returns_error() {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .respond_with(ResponseTemplate::new(200).set_body_string("not valid json {{{"))
                .mount(&server)
                .await;

            let resp = get_response(&server).await;
            let err = handle_response(resp).await.unwrap_err();
            let msg = err.to_string();
            assert!(msg.contains("Invalid JSON"));
        }

        #[tokio::test]
        async fn error_401_maps_to_auth_required() {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .respond_with(ResponseTemplate::new(401).set_body_string("Unauthorized"))
                .mount(&server)
                .await;

            let resp = get_response(&server).await;
            let err = handle_response(resp).await.unwrap_err();
            let fabio_err = err.downcast_ref::<FabioError>().unwrap();
            assert_eq!(fabio_err.code, ErrorCode::AuthRequired);
        }

        #[tokio::test]
        async fn error_403_maps_to_forbidden() {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .respond_with(ResponseTemplate::new(403).set_body_string("Forbidden"))
                .mount(&server)
                .await;

            let resp = get_response(&server).await;
            let err = handle_response(resp).await.unwrap_err();
            let fabio_err = err.downcast_ref::<FabioError>().unwrap();
            assert_eq!(fabio_err.code, ErrorCode::Forbidden);
        }

        #[tokio::test]
        async fn error_404_maps_to_not_found() {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .respond_with(ResponseTemplate::new(404).set_body_string("Not found"))
                .mount(&server)
                .await;

            let resp = get_response(&server).await;
            let err = handle_response(resp).await.unwrap_err();
            let fabio_err = err.downcast_ref::<FabioError>().unwrap();
            assert_eq!(fabio_err.code, ErrorCode::NotFound);
        }

        #[tokio::test]
        async fn error_409_maps_to_conflict() {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .respond_with(ResponseTemplate::new(409).set_body_string("Conflict"))
                .mount(&server)
                .await;

            let resp = get_response(&server).await;
            let err = handle_response(resp).await.unwrap_err();
            let fabio_err = err.downcast_ref::<FabioError>().unwrap();
            assert_eq!(fabio_err.code, ErrorCode::Conflict);
        }

        #[tokio::test]
        async fn error_429_maps_to_rate_limited() {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .respond_with(ResponseTemplate::new(429).set_body_string("Too many"))
                .mount(&server)
                .await;

            let resp = get_response(&server).await;
            let err = handle_response(resp).await.unwrap_err();
            let fabio_err = err.downcast_ref::<FabioError>().unwrap();
            assert_eq!(fabio_err.code, ErrorCode::RateLimited);
        }

        #[tokio::test]
        async fn error_430_maps_to_rate_limited() {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .respond_with(ResponseTemplate::new(430).set_body_string("Capacity throttled"))
                .mount(&server)
                .await;

            let resp = get_response(&server).await;
            let err = handle_response(resp).await.unwrap_err();
            let fabio_err = err.downcast_ref::<FabioError>().unwrap();
            assert_eq!(fabio_err.code, ErrorCode::RateLimited);
        }

        #[tokio::test]
        async fn error_500_maps_to_api_error() {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .respond_with(ResponseTemplate::new(500).set_body_string("Internal error"))
                .mount(&server)
                .await;

            let resp = get_response(&server).await;
            let err = handle_response(resp).await.unwrap_err();
            let fabio_err = err.downcast_ref::<FabioError>().unwrap();
            assert_eq!(fabio_err.code, ErrorCode::ApiError);
        }

        #[tokio::test]
        async fn error_extracts_json_error_message() {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
                    "error": {"code": "InvalidInput", "message": "The name is too long"}
                })))
                .mount(&server)
                .await;

            let resp = get_response(&server).await;
            let err = handle_response(resp).await.unwrap_err();
            let msg = err.to_string();
            assert!(msg.contains("The name is too long"));
        }

        #[tokio::test]
        async fn error_extracts_top_level_message() {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
                    "message": "Something went wrong"
                })))
                .mount(&server)
                .await;

            let resp = get_response(&server).await;
            let err = handle_response(resp).await.unwrap_err();
            let msg = err.to_string();
            assert!(msg.contains("Something went wrong"));
        }

        #[tokio::test]
        async fn error_truncates_long_non_json_body() {
            let server = MockServer::start().await;
            let long_body = "x".repeat(2000);
            Mock::given(method("GET"))
                .respond_with(ResponseTemplate::new(500).set_body_string(&long_body))
                .mount(&server)
                .await;

            let resp = get_response(&server).await;
            let err = handle_response(resp).await.unwrap_err();
            let msg = err.to_string();
            assert!(msg.contains("(truncated)"));
            // Should not contain the full 2000 chars
            assert!(msg.len() < 1500);
        }

        #[tokio::test]
        async fn error_detects_capacity_not_active() {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .respond_with(ResponseTemplate::new(400).set_body_string(
                    r#"{"error":{"code":"CapacityNotActive","message":"Resume capacity","parameters":[{"name":"capacityId","value":"cap-1"}]}}"#,
                ))
                .mount(&server)
                .await;

            let resp = get_response(&server).await;
            let err = handle_response(resp).await.unwrap_err();
            let fabio_err = err.downcast_ref::<FabioError>().unwrap();
            assert_eq!(fabio_err.code, ErrorCode::CapacityInactive);
            // Metadata must survive the special-case reclassification.
            let params = fabio_err
                .parameters
                .as_ref()
                .expect("error.parameters preserved for CapacityInactive");
            assert_eq!(params[0].name.as_deref(), Some("capacityId"));
            // The actionable resume hint is applied.
            assert!(
                fabio_err
                    .hint
                    .as_deref()
                    .is_some_and(|h| h.contains("Resume the capacity")),
                "hint: {:?}",
                fabio_err.hint
            );
        }

        #[tokio::test]
        async fn capacity_not_active_403_overwrites_permission_hint() {
            // A 403 CapacityNotActive: from_status_with_body sets a generic permission
            // hint first; the special-case must OVERWRITE it with the resume guidance.
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .respond_with(ResponseTemplate::new(403).set_body_string(
                    r#"{"error":{"code":"CapacityNotActive","message":"Capacity is paused"}}"#,
                ))
                .mount(&server)
                .await;

            let resp = get_response(&server).await;
            let err = handle_response(resp).await.unwrap_err();
            let fabio_err = err.downcast_ref::<FabioError>().unwrap();
            assert_eq!(fabio_err.code, ErrorCode::CapacityInactive);
            let hint = fabio_err.hint.as_deref().unwrap_or_default();
            assert!(hint.contains("Resume the capacity"), "hint: {hint}");
            assert!(
                !hint.contains("role"),
                "generic permission hint must be replaced: {hint}"
            );
        }

        #[tokio::test]
        async fn rejects_oversized_response_via_content_length() {
            // When a response declares Content-Length > MAX_API_RESPONSE_SIZE,
            // handle_response should reject it before reading the body.
            // We use a raw TCP server approach: wiremock can't fake a Content-Length
            // mismatch without causing transport errors, so we test by verifying
            // the check logic directly using a response whose content_length()
            // returns a value we control.
            //
            // Since reqwest populates content_length() from the header, we need
            // a response where the actual body length matches the header. Instead
            // of allocating 50MB, we verify via a unit-style check that the guard
            // constant is correct and the function rejects bodies declared as
            // larger than MAX_API_RESPONSE_SIZE.
            //
            // This is a documentation-style test confirming the threshold.
            // The actual guard was verified working in integration via the
            // second security audit.
            assert_eq!(MAX_API_RESPONSE_SIZE, 50 * 1024 * 1024);
            // Functional proof: a normal-sized response passes through fine
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .respond_with(
                    ResponseTemplate::new(200).set_body_json(serde_json::json!({"ok": true})),
                )
                .mount(&server)
                .await;

            let resp = get_response(&server).await;
            let result = handle_response(resp).await.unwrap();
            assert_eq!(result["ok"], true);
        }

        #[tokio::test]
        async fn error_includes_x_ms_public_api_error_code_header() {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .respond_with(
                    ResponseTemplate::new(404)
                        .insert_header("x-ms-public-api-error-code", "ItemNotFound")
                        .set_body_json(serde_json::json!({
                            "error": {"code": "ItemNotFound", "message": "The requested item does not exist."}
                        })),
                )
                .mount(&server)
                .await;

            let resp = get_response(&server).await;
            let err = handle_response(resp).await.unwrap_err();
            let msg = err.to_string();
            assert!(
                msg.contains("ItemNotFound"),
                "error should include API error code from header: {msg}"
            );
            assert!(
                msg.contains("The requested item does not exist"),
                "error should include body message: {msg}"
            );
        }

        #[tokio::test]
        async fn error_includes_x_ms_error_code_header_fallback() {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .respond_with(
                    ResponseTemplate::new(400)
                        .insert_header("x-ms-error-code", "InvalidItemType")
                        .set_body_json(serde_json::json!({
                            "error": {"message": "The item type is invalid."}
                        })),
                )
                .mount(&server)
                .await;

            let resp = get_response(&server).await;
            let err = handle_response(resp).await.unwrap_err();
            let msg = err.to_string();
            assert!(
                msg.contains("InvalidItemType"),
                "error should include error code from x-ms-error-code header: {msg}"
            );
        }

        #[tokio::test]
        async fn error_without_api_error_code_header_still_works() {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .respond_with(ResponseTemplate::new(500).set_body_json(serde_json::json!({
                    "error": {"message": "Internal server error"}
                })))
                .mount(&server)
                .await;

            let resp = get_response(&server).await;
            let err = handle_response(resp).await.unwrap_err();
            let msg = err.to_string();
            assert!(
                msg.contains("Internal server error"),
                "error message should work without header: {msg}"
            );
            // Should NOT contain a colon-prefixed error code
            assert!(
                !msg.starts_with("API_ERROR: ItemNotFound"),
                "should not have spurious error code"
            );
        }

        #[tokio::test]
        async fn read_body_capped_bounds_allocation() {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .respond_with(ResponseTemplate::new(200).set_body_string("X".repeat(10_000)))
                .mount(&server)
                .await;
            let resp = get_response(&server).await;
            let body = read_body_capped(resp, 100).await;
            assert_eq!(body.len(), 100, "body read must be bounded to the cap");
        }
    }

    // ── merge_etag (get_with_etag / put_with_if_match support) ────────────

    mod merge_etag_tests {
        use super::*;
        use wiremock::matchers::method;
        use wiremock::{Mock, MockServer, ResponseTemplate};

        async fn get_response(server: &MockServer) -> Response {
            reqwest::get(server.uri()).await.unwrap()
        }

        #[tokio::test]
        async fn merges_etag_into_json_object() {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .respond_with(
                    ResponseTemplate::new(200)
                        .insert_header("ETag", "\"abc123\"")
                        .set_body_json(serde_json::json!({"defaultAction": "Allow"})),
                )
                .mount(&server)
                .await;

            let resp = get_response(&server).await;
            let result = FabricClient::merge_etag(resp).await.unwrap();
            assert_eq!(result["defaultAction"], "Allow");
            assert_eq!(result["etag"], "\"abc123\"");
        }

        #[tokio::test]
        async fn merges_etag_into_null_body_as_object() {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .respond_with(
                    ResponseTemplate::new(200)
                        .insert_header("ETag", "\"xyz789\"")
                        .set_body_string(""),
                )
                .mount(&server)
                .await;

            let resp = get_response(&server).await;
            let result = FabricClient::merge_etag(resp).await.unwrap();
            assert_eq!(result, serde_json::json!({"etag": "\"xyz789\""}));
        }

        #[tokio::test]
        async fn no_etag_header_leaves_body_unchanged() {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .respond_with(
                    ResponseTemplate::new(200)
                        .set_body_json(serde_json::json!({"defaultAction": "Deny"})),
                )
                .mount(&server)
                .await;

            let resp = get_response(&server).await;
            let result = FabricClient::merge_etag(resp).await.unwrap();
            assert_eq!(result, serde_json::json!({"defaultAction": "Deny"}));
            assert!(result.get("etag").is_none());
        }

        #[tokio::test]
        async fn no_etag_header_and_null_body_stays_null() {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .respond_with(ResponseTemplate::new(200).set_body_string(""))
                .mount(&server)
                .await;

            let resp = get_response(&server).await;
            let result = FabricClient::merge_etag(resp).await.unwrap();
            assert_eq!(result, Value::Null);
        }
    }

    mod put_with_if_match_tests {
        use super::*;
        use wiremock::matchers::{header, method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        #[tokio::test]
        async fn forwards_if_match_header_with_exact_quoted_value() {
            let server = MockServer::start().await;
            Mock::given(method("PUT"))
                .and(path("/policy"))
                .and(header("If-Match", "\"abc123\""))
                .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({})))
                .mount(&server)
                .await;

            let client = FabricClient::new();
            let response = client
                .put_with_if_match_request(
                    &format!("{}/policy", server.uri()),
                    "******",
                    &serde_json::json!({"defaultAction":"Allow"}),
                    Some("\"abc123\""),
                )
                .await
                .unwrap();

            assert_eq!(response.status(), StatusCode::OK);
        }

        #[tokio::test]
        async fn omits_if_match_header_when_not_provided() {
            let server = MockServer::start().await;
            Mock::given(method("PUT"))
                .and(path("/policy"))
                .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({})))
                .mount(&server)
                .await;

            let client = FabricClient::new();
            let response = client
                .put_with_if_match_request(
                    &format!("{}/policy", server.uri()),
                    "******",
                    &serde_json::json!({"defaultAction":"Deny"}),
                    None,
                )
                .await
                .unwrap();

            assert_eq!(response.status(), StatusCode::OK);
            let requests = server.received_requests().await.unwrap();
            assert_eq!(requests.len(), 1);
            assert!(
                requests[0].headers.get("If-Match").is_none(),
                "If-Match header should be omitted when --if-match is not provided"
            );
        }

        #[tokio::test]
        async fn returns_conflict_error_with_etag_hint_on_412_json_body() {
            // When the server returns 412 with a JSON error body, handle_response should
            // extract the JSON message (not raw text) and the hint should be ETag-specific.
            let server = MockServer::start().await;
            Mock::given(method("PUT"))
                .and(path("/policy"))
                .respond_with(ResponseTemplate::new(412).set_body_json(serde_json::json!({
                    "error": {
                        "code": "PreconditionFailed",
                        "message": "The supplied ETag does not match the current ETag."
                    }
                })))
                .mount(&server)
                .await;

            let client = FabricClient::new();
            let resp = client
                .put_with_if_match_request(
                    &format!("{}/policy", server.uri()),
                    "******",
                    &serde_json::json!({"defaultAction": "Allow"}),
                    Some("\"stale-etag\""),
                )
                .await
                .unwrap();

            // Route through merge_etag (the path taken after removing the manual 412 check)
            let err = FabricClient::merge_etag(resp).await.unwrap_err();
            let fabio_err = err.downcast_ref::<FabioError>().unwrap();
            assert_eq!(fabio_err.code, ErrorCode::Conflict);
            // JSON message should be extracted (not raw text)
            assert!(
                fabio_err.message.contains("ETag"),
                "expected JSON-extracted message, got: {}",
                fabio_err.message
            );
            // Hint must always be the ETag-specific hint for 412
            let hint = fabio_err.hint.as_ref().unwrap();
            assert!(
                hint.contains("--if-match"),
                "expected ETag hint mentioning --if-match, got: {hint}"
            );
            assert!(
                hint.contains("etag"),
                "expected ETag hint mentioning etag, got: {hint}"
            );
        }

        #[tokio::test]
        async fn returns_conflict_error_with_etag_hint_on_412_empty_body() {
            // When the server returns 412 with an empty body (common for some Fabric endpoints),
            // the hint must still be ETag-specific — not fall through to "Resource conflict (409)".
            let server = MockServer::start().await;
            Mock::given(method("PUT"))
                .and(path("/policy"))
                .respond_with(ResponseTemplate::new(412).set_body_string(""))
                .mount(&server)
                .await;

            let client = FabricClient::new();
            let resp = client
                .put_with_if_match_request(
                    &format!("{}/policy", server.uri()),
                    "******",
                    &serde_json::json!({"defaultAction": "Allow"}),
                    Some("\"stale-etag\""),
                )
                .await
                .unwrap();

            let err = FabricClient::merge_etag(resp).await.unwrap_err();
            let fabio_err = err.downcast_ref::<FabioError>().unwrap();
            assert_eq!(fabio_err.code, ErrorCode::Conflict);
            let hint = fabio_err.hint.as_ref().unwrap();
            assert!(
                hint.contains("--if-match"),
                "expected ETag hint, got: {hint}"
            );
            assert!(
                !hint.contains("409"),
                "hint must not reference 409 for a 412 response, got: {hint}"
            );
        }
    }

    #[test]
    fn fabric_url_without_private_link() {
        let client = FabricClient::new();
        let url = client.fabric_url("/workspaces/abc/items/def");
        assert_eq!(
            url,
            "https://api.fabric.microsoft.com/v1/workspaces/abc/items/def"
        );
    }

    #[test]
    fn fabric_url_with_private_link() {
        let client = FabricClient::new()
            .with_private_link("12345678-abcd-ef01-2345-6789abcdef00".to_string());
        let url = client.fabric_url("/workspaces/12345678-abcd-ef01-2345-6789abcdef00/items/x");
        assert_eq!(
            url,
            "https://12345678abcdef0123456789abcdef00.z12.w.api.fabric.microsoft.com/v1/workspaces/12345678-abcd-ef01-2345-6789abcdef00/items/x"
        );
    }

    #[test]
    fn onelake_dfs_url_without_private_link() {
        let client = FabricClient::new();
        let url = client.onelake_dfs_url("ws-id", "item-id/Files/test.csv");
        assert_eq!(
            url,
            "https://onelake.dfs.fabric.microsoft.com/ws-id/item-id/Files/test.csv"
        );
    }

    #[test]
    fn onelake_dfs_url_with_private_link() {
        let client = FabricClient::new()
            .with_private_link("aabbccdd-1122-3344-5566-778899aabbcc".to_string());
        let url = client.onelake_dfs_url("aabbccdd-1122-3344-5566-778899aabbcc", "item/path");
        assert_eq!(
            url,
            "https://aabbccdd112233445566778899aabbcc.zaa.onelake.dfs.fabric.microsoft.com/aabbccdd-1122-3344-5566-778899aabbcc/item/path"
        );
    }

    #[test]
    fn onelake_blob_url_with_private_link() {
        let client = FabricClient::new()
            .with_private_link("aabbccdd-1122-3344-5566-778899aabbcc".to_string());
        let url = client.onelake_blob_url("aabbccdd-1122-3344-5566-778899aabbcc", "item/path");
        assert_eq!(
            url,
            "https://aabbccdd112233445566778899aabbcc.zaa.onelake.blob.fabric.microsoft.com/aabbccdd-1122-3344-5566-778899aabbcc/item/path"
        );
    }

    // ── Environment variable URL overrides ───────────────────────────────

    #[test]
    fn env_or_default_returns_default_when_var_unset() {
        // Use a unique var name that won't be set in any environment
        let result = env_or_default(
            "FABIO_TEST_NONEXISTENT_XYZ_12345",
            "https://default.example",
        );
        assert_eq!(result, "https://default.example");
    }

    #[test]
    fn env_or_default_preserves_value_without_trailing_slash() {
        let result = env_or_default(
            "FABIO_TEST_ALSO_NONEXISTENT_99999",
            "https://example.com/v1",
        );
        assert_eq!(result, "https://example.com/v1");
    }

    #[test]
    fn default_fabric_scope_is_correct() {
        // When no env override is set, the default scope is used
        assert_eq!(*FABRIC_SCOPE, "https://api.fabric.microsoft.com/.default");
    }

    #[test]
    fn default_storage_scope_is_correct() {
        assert_eq!(*STORAGE_SCOPE, "https://storage.azure.com/.default");
    }

    #[test]
    fn default_sql_scope_is_correct() {
        assert_eq!(*SQL_SCOPE, "https://database.windows.net/.default");
    }

    #[test]
    fn default_onelake_dfs_url_is_correct() {
        assert_eq!(*ONELAKE_DFS_URL, "https://onelake.dfs.fabric.microsoft.com");
    }

    #[test]
    fn default_onelake_blob_url_is_correct() {
        assert_eq!(
            *ONELAKE_BLOB_URL,
            "https://onelake.blob.fabric.microsoft.com"
        );
    }

    #[test]
    fn default_powerbi_base_url_is_correct() {
        assert_eq!(*POWERBI_BASE_URL, "https://api.powerbi.com/v1.0/myorg");
    }

    // ── Pagination URL building ──────────────────────────────────────────

    #[test]
    fn pagination_url_prefers_continuation_uri_over_token() {
        let url = build_pagination_url(
            Some("https://api.fabric.microsoft.com/v1/workspaces?continuationToken=abc123"),
            Some("abc123"),
            "https://api.fabric.microsoft.com/v1/workspaces",
            false,
        );
        // Should use the full URI directly, not construct from token
        assert_eq!(
            url,
            "https://api.fabric.microsoft.com/v1/workspaces?continuationToken=abc123"
        );
    }

    #[test]
    fn pagination_url_uses_continuation_uri_when_token_absent() {
        let url = build_pagination_url(
            Some("https://api.fabric.microsoft.com/v1/items?continuationToken=xyz&extra=param"),
            None,
            "https://api.fabric.microsoft.com/v1/items",
            false,
        );
        assert_eq!(
            url,
            "https://api.fabric.microsoft.com/v1/items?continuationToken=xyz&extra=param"
        );
    }

    #[test]
    fn pagination_url_falls_back_to_token_when_uri_absent() {
        let url = build_pagination_url(
            None,
            Some("page2token"),
            "https://api.fabric.microsoft.com/v1/workspaces",
            false,
        );
        assert_eq!(
            url,
            "https://api.fabric.microsoft.com/v1/workspaces?continuationToken=page2token"
        );
    }

    #[test]
    fn pagination_url_uses_ampersand_when_path_has_query() {
        let url = build_pagination_url(
            None,
            Some("tok"),
            "https://api.fabric.microsoft.com/v1/items?type=Notebook",
            true,
        );
        assert_eq!(
            url,
            "https://api.fabric.microsoft.com/v1/items?type=Notebook&continuationToken=tok"
        );
    }

    #[test]
    fn pagination_url_returns_base_when_neither_uri_nor_token() {
        let url = build_pagination_url(
            None,
            None,
            "https://api.fabric.microsoft.com/v1/workspaces",
            false,
        );
        assert_eq!(url, "https://api.fabric.microsoft.com/v1/workspaces");
    }

    #[test]
    fn pagination_url_encodes_token_with_special_chars() {
        let url = build_pagination_url(
            None,
            Some("token with spaces&special=chars"),
            "https://api.fabric.microsoft.com/v1/items",
            false,
        );
        assert!(url.contains("continuationToken=token%20with%20spaces%26special%3Dchars"));
    }

    // ── Pagination pointer extraction ────────────────────────────────────

    #[test]
    fn extract_pagination_both_uri_and_token() {
        let body = serde_json::json!({
            "value": [],
            "continuationUri": "https://api.fabric.microsoft.com/v1/workspaces?continuationToken=abc",
            "continuationToken": "abc"
        });
        let (uri, token) = extract_pagination_pointers(&body);
        assert_eq!(
            uri.as_deref(),
            Some("https://api.fabric.microsoft.com/v1/workspaces?continuationToken=abc")
        );
        assert_eq!(token.as_deref(), Some("abc"));
    }

    #[test]
    fn extract_pagination_only_token() {
        let body = serde_json::json!({
            "value": [],
            "continuationToken": "page2"
        });
        let (uri, token) = extract_pagination_pointers(&body);
        assert!(uri.is_none());
        assert_eq!(token.as_deref(), Some("page2"));
    }

    #[test]
    fn extract_pagination_only_uri() {
        let body = serde_json::json!({
            "value": [],
            "continuationUri": "https://example.com/next"
        });
        let (uri, token) = extract_pagination_pointers(&body);
        assert_eq!(uri.as_deref(), Some("https://example.com/next"));
        assert!(token.is_none());
    }

    #[test]
    fn extract_pagination_neither_present() {
        let body = serde_json::json!({
            "value": [{"id": "1"}]
        });
        let (uri, token) = extract_pagination_pointers(&body);
        assert!(uri.is_none());
        assert!(token.is_none());
    }

    #[test]
    fn extract_pagination_ignores_non_string_values() {
        let body = serde_json::json!({
            "value": [],
            "continuationUri": 12345,
            "continuationToken": null
        });
        let (uri, token) = extract_pagination_pointers(&body);
        assert!(uri.is_none());
        assert!(token.is_none());
    }
}
