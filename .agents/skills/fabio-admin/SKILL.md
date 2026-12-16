---
name: fabio-admin
description: >-
  Intent-scoped fabio skill for Fabric administration and workspace management: workspace lifecycle/roles/folders/networking/encryption, capacity lifecycle and overage, tenant-wide inventory and settings, PolicySet governance, domains, gateways, connections, managed private endpoints, and sensitivity labels. Use for governance, connectivity, capacity, and workspace-level administration. Triggers: "workspace", "assign capacity", "workspace roles", "network policy", "capacity", "overage", "resume capacity", "suspend capacity", "policy set", "tenant settings", "domain", "gateway", "connection", "private endpoint", "sensitivity label".
license: MIT
---

# fabio-admin — Administration — workspaces, capacity, tenant governance, connectivity, labels

> **Generated file — do not edit by hand.** This intent-scoped sub-skill of the `fabio` skill is generated from fabio's command schema plus authored judgment. Regenerate with `cargo test generate_subskills -- --ignored`. For install, auth, output envelope, global flags, and agent-safety rules, see the root `fabio` skill.

> **Prefer runtime introspection.** This index is a snapshot; the installed binary is always authoritative. Use `fabio context agent --group <group>` and `fabio context describe <group> <command>` for exact flags and output shapes.

## When to use
- Bounded admin connection review: explicit IDs or opt-in inventory, historical recency, complete ownership evidence and target similarity, with guarded previews but no cleanup executor.
- Connection/identity triage: connection diagnostics inspects one explicit connection or only one item's references, never stored credentials or tenant inventories.
- Read-only workspace/capacity triage: workspace diagnostics checks assignment/state; opt in to capacity-admin surge and actor evidence with --include-surge-protection.
- Workspace lifecycle and governance: create/assign-capacity, recover or permanently delete soft-deleted items, role assignments, folders, domains, networking/firewall/encryption policies, git outbound policy, OneLake settings.
- Capacity lifecycle: list, resume, suspend, create, delete (ARM-scoped), plus Fabric surge-protection and overage configuration.
- PolicySet governance: define ItemCreation or WorkspaceSettingsEditing rules, then activate a tenant-scoped set as a Fabric admin or a capacity-scoped set as a capacity admin. `admin activate-policy-set` requires `--workspace` even though other tenant-scoped admin commands do not.
- Tenant-wide inventory and settings (requires Fabric admin role).
- Governance: domains (group workspaces), sensitivity labels.
- Connectivity: gateways, connections, managed private endpoints.
- Fabric managed identity items: create identities for outbound authentication, inspect Microsoft Entra application/service-principal IDs, round-trip definitions, and list bound Fabric items.

## When NOT to use (route elsewhere)
- Building or transforming data -> use the data-engineer persona.
- Workspace-scoped item CRUD -> use the specific workload skill.

## Command index

Generated from fabio's command schema. For full flag details use `fabio context agent --group <group>` or `fabio context describe <group> <command>`.

### fabio workspace
Manage workspaces

| Command | Mutates | Description |
|---|---|---|
| `fabio workspace add-role-assignment` | yes | Add a role assignment to a workspace |
| `fabio workspace apply-tags` | yes | Apply tags to a workspace |
| `fabio workspace assign-capacity` | yes | Assign a workspace to a capacity |
| `fabio workspace assign-encryption` | yes | Assign a Customer-Managed Key (CMK) to a workspace, enabling or rotating encryption |
| `fabio workspace assign-to-domain` | yes | Assign workspace to a domain |
| `fabio workspace bulk-create-outbound-ip-firewall-rules` | yes | Create multiple outbound IP firewall rules as an all-or-nothing batch |
| `fabio workspace clone` | yes | Clone workspace items from one workspace to another using bulk APIs |
| `fabio workspace create` | yes | Create a new workspace |
| `fabio workspace create-folder` | yes | Create a folder in a workspace |
| `fabio workspace create-outbound-ip-firewall-rule` | yes | Create an outbound IP firewall rule |
| `fabio workspace delete` | yes | Delete a workspace |
| `fabio workspace delete-folder` | yes | Delete a workspace folder |
| `fabio workspace delete-outbound-ip-firewall-rule` | yes | Delete an outbound IP firewall rule |
| `fabio workspace delete-recoverable-item` | yes | Permanently delete a recoverable item |
| `fabio workspace delete-role-assignment` | yes | Delete a workspace role assignment |
| `fabio workspace deprovision-identity` | yes | Deprovision a workspace identity |
| `fabio workspace diagnostics` | no | Diagnose workspace/capacity configuration using bounded read-only checks |
| `fabio workspace export-lifecycle-policy` | no | Export `OneLake` lifecycle policy |
| `fabio workspace get-dataset-storage-format` | no | Get default dataset storage format via Power BI API |
| `fabio workspace get-encryption` | no | Get workspace Customer-Managed Key (CMK) encryption settings |
| `fabio workspace get-firewall-rules` | no | Get workspace IP firewall rules |
| `fabio workspace get-git-outbound-policy` | no | Get workspace git outbound policy |
| `fabio workspace get-inbound-azure-resource-rules` | no | Get workspace inbound Azure resource instance rules |
| `fabio workspace get-inbound-external-data-shares-policy` | no | Get workspace inbound External Data Shares bypass policy |
| `fabio workspace get-network-policy` | no | Get workspace network communication policy |
| `fabio workspace get-onelake-settings` | no | Get `OneLake` settings for a workspace |
| `fabio workspace get-outbound-cloud-connection-rules` | no | Get workspace outbound cloud connection rules (requires OAP enabled) |
| `fabio workspace get-outbound-gateway-rules` | no | Get workspace outbound gateway rules (requires OAP enabled) |
| `fabio workspace get-settings` | no | Get workspace settings (properties including `automaticMetadataSync`) |
| `fabio workspace import-lifecycle-policy` | yes | Import `OneLake` lifecycle policy |
| `fabio workspace list` | no | List all workspaces |
| `fabio workspace list-folders` | no | List workspace folders |
| `fabio workspace list-outbound-ip-firewall-rules` | no | List outbound IP firewall rules (preview; requires outbound access protection) |
| `fabio workspace list-recoverable-items` | no | List soft-deleted items that are still within their retention period |
| `fabio workspace list-role-assignments` | no | List workspace role assignments |
| `fabio workspace modify-access-time-tracking` | yes | Enable or disable `OneLake` file access-time tracking |
| `fabio workspace modify-default-tier` | yes | Modify `OneLake` default tier (Hot, Cool, or Cold) |
| `fabio workspace modify-diagnostics` | yes | Modify `OneLake` diagnostics configuration |
| `fabio workspace modify-file-soft-delete` | yes | Modify `OneLake` file soft-delete settings |
| `fabio workspace modify-immutability-policy` | yes | Modify `OneLake` immutability policy |
| `fabio workspace move-folder` | yes | Move a folder to another parent (or root) |
| `fabio workspace provision-identity` | yes | Provision a workspace identity (managed identity) |
| `fabio workspace recover-item` | yes | Recover a soft-deleted item and its recoverable descendants |
| `fabio workspace reset-encryption` | yes | Reset workspace encryption by removing the CMK configuration (reverts to Microsoft-managed keys) |
| `fabio workspace reset-shortcut-cache` | yes | Reset `OneLake` shortcut cache for a workspace |
| `fabio workspace set-dataset-storage-format` | yes | Set default dataset storage format (Small or Large) via Power BI API |
| `fabio workspace set-firewall-rules` | yes | Set workspace IP firewall rules (replaces all existing rules) |
| `fabio workspace set-git-outbound-policy` | yes | Set workspace git outbound policy (requires Outbound Access Protection enabled) |
| `fabio workspace set-inbound-azure-resource-rules` | yes | Set workspace inbound Azure resource instance rules |
| `fabio workspace set-inbound-external-data-shares-policy` | yes | Set workspace inbound External Data Shares bypass policy (preview API, requires *admin* role) |
| `fabio workspace set-network-policy` | yes | Set workspace network communication policy |
| `fabio workspace set-outbound-cloud-connection-rules` | yes | Set workspace outbound cloud connection rules (requires OAP enabled) |
| `fabio workspace set-outbound-gateway-rules` | yes | Set workspace outbound gateway rules (requires OAP enabled) |
| `fabio workspace show` | no | Show details of a workspace |
| `fabio workspace show-folder` | no | Show details of a workspace folder |
| `fabio workspace show-outbound-ip-firewall-rule` | no | Show an outbound IP firewall rule |
| `fabio workspace show-role-assignment` | no | Show a specific workspace role assignment |
| `fabio workspace unapply-tags` | yes | Remove tags from a workspace |
| `fabio workspace unassign-capacity` | yes | Unassign a workspace from its capacity |
| `fabio workspace unassign-from-domain` | yes | Unassign workspace from its domain |
| `fabio workspace update` | yes | Update workspace properties (name and/or description) |
| `fabio workspace update-folder` | yes | Update a workspace folder |
| `fabio workspace update-outbound-ip-firewall-rule` | yes | Update an outbound IP firewall rule |
| `fabio workspace update-role-assignment` | yes | Update a workspace role assignment |
| `fabio workspace update-settings` | yes | Update workspace settings (e.g. enable automatic metadata sync) |
| `fabio workspace url` | no | Get the Fabric portal URL for a workspace |

### fabio admin
Fabric tenant administration (settings, tags, workloads, users)

| Command | Mutates | Description |
|---|---|---|
| `fabio admin activate-policy-set` | yes | Activate a tenant-scoped policy set |
| `fabio admin add-connection-role-assignment` | yes | Assign ownership of a tenant connection (admin preview) |
| `fabio admin assign-domain-workspaces` | yes | Assign workspaces to a domain |
| `fabio admin assign-domain-workspaces-by-capacities` | yes | Assign workspaces to a domain by capacities |
| `fabio admin assign-domain-workspaces-by-principals` | yes | Assign workspaces to a domain by principals |
| `fabio admin bulk-assign-domain-roles` | yes | Bulk-assign roles to a domain |
| `fabio admin bulk-remove-labels` | yes | Bulk-remove sensitivity labels from items |
| `fabio admin bulk-remove-sharing-links` | yes | Bulk-remove sharing links |
| `fabio admin bulk-set-labels` | yes | Bulk-set sensitivity labels on items |
| `fabio admin bulk-unassign-domain-roles` | yes | Bulk-unassign roles from a domain |
| `fabio admin connection-hygiene` | no | Review bounded admin connection recency, ownership and target similarity without applying cleanup |
| `fabio admin create-domain` | yes | Create a domain |
| `fabio admin create-tags` | yes | Bulk-create tags |
| `fabio admin create-workload-assignment` | yes | Create a workload assignment |
| `fabio admin deactivate-policy-set` | yes | Deactivate the active tenant-scoped policy set |
| `fabio admin delete-capacity-tenant-override` | yes | Delete a capacity delegated tenant setting override |
| `fabio admin delete-connection` | yes | Delete a connection in the tenant (admin preview) |
| `fabio admin delete-connection-role-assignment` | yes | Delete a tenant connection role assignment (admin preview) |
| `fabio admin delete-domain` | yes | Delete a domain |
| `fabio admin delete-tag` | yes | Delete a tag |
| `fabio admin delete-workload-assignment` | yes | Delete a workload assignment |
| `fabio admin get-active-policy-set` | no | Get the active tenant-scoped policy set and its rules (beta) |
| `fabio admin grant-admin-access` | yes | Grant temporary admin access to a workspace |
| `fabio admin list-capacities-tenant-overrides` | no | List all capacities' delegated tenant setting overrides |
| `fabio admin list-capacity-tenant-overrides` | no | List delegated tenant setting overrides for a capacity |
| `fabio admin list-connection-role-assignments` | no | List role assignments for a tenant connection (admin preview) |
| `fabio admin list-connections` | no | List connections in the tenant (admin preview) |
| `fabio admin list-domain-role-assignments` | no | List role assignments for a domain |
| `fabio admin list-domain-workspaces` | no | List workspaces in a domain |
| `fabio admin list-domains` | no | List domains (admin view) |
| `fabio admin list-domains-tenant-overrides` | no | List all domains' delegated tenant setting overrides |
| `fabio admin list-external-data-shares` | no | List external data shares |
| `fabio admin list-git-connections` | no | List git connections across workspaces |
| `fabio admin list-item-users` | no | List users with access to an item (admin view) |
| `fabio admin list-items` | no | List items (admin view) |
| `fabio admin list-network-policies` | no | List network communication policies for all workspaces in the tenant. Returns per-workspace inbound access protection (public access default action + IP firewall rules) and outbound access protection (public access, cloud connection rules, gateway rules, Git policy, and managed private endpoints) — tenant-wide OAP/networking visibility for security auditing and compliance. Requires Fabric admin (Tenant.Read.All) |
| `fabio admin list-tags` | no | List tags |
| `fabio admin list-tenant-settings` | no | List all tenant settings |
| `fabio admin list-user-access` | no | List access details for a user |
| `fabio admin list-workload-assignments` | no | List workload assignments |
| `fabio admin list-workloads` | no | List workloads |
| `fabio admin list-workspace-users` | no | List users in a workspace (admin view) |
| `fabio admin list-workspaces` | no | List workspaces (admin view) |
| `fabio admin list-workspaces-tenant-overrides` | no | List all workspaces' delegated tenant setting overrides |
| `fabio admin remove-admin-access` | yes | Remove temporary admin access from a workspace |
| `fabio admin remove-all-sharing-links` | yes | Remove all sharing links for specified items |
| `fabio admin restore-workspace` | yes | Restore a deleted workspace |
| `fabio admin revoke-external-data-share` | yes | Revoke an external data share |
| `fabio admin show-connection` | no | Show a connection in the tenant (admin preview) |
| `fabio admin show-connection-role-assignment` | no | Show a tenant connection role assignment (admin preview) |
| `fabio admin show-domain` | no | Show domain details |
| `fabio admin show-item` | no | Show item details (admin view) |
| `fabio admin show-workspace` | no | Show workspace details (admin view) |
| `fabio admin sync-domain-roles-to-subdomains` | yes | Sync domain role assignments to subdomains |
| `fabio admin unassign-all-domain-workspaces` | yes | Unassign all workspaces from a domain |
| `fabio admin unassign-domain-workspaces` | yes | Unassign workspaces from a domain |
| `fabio admin update-capacity-tenant-override` | yes | Update a capacity delegated tenant setting override |
| `fabio admin update-connection-role-assignment` | yes | Update a tenant connection role assignment to Owner (admin preview) |
| `fabio admin update-domain` | yes | Update a domain |
| `fabio admin update-tag` | yes | Update a tag |
| `fabio admin update-tenant-setting` | yes | Update a tenant setting |

### fabio capacity
List and inspect Fabric capacities

| Command | Mutates | Description |
|---|---|---|
| `fabio capacity check-name` | no | Check if a capacity name is available (ARM API) |
| `fabio capacity create` | yes | Create a new Fabric capacity (ARM API) |
| `fabio capacity create-actor-auto-detection-rule` | yes | Create an all-workspaces actor auto-detection rule |
| `fabio capacity create-blocked-actor` | yes | Create or update a blocked workspace actor on a capacity |
| `fabio capacity create-mission-critical-actor` | yes | Create a mission-critical workspace actor on a capacity |
| `fabio capacity delete` | yes | Delete a Fabric capacity (ARM API) |
| `fabio capacity delete-actor-auto-detection-rule` | yes | Delete an actor auto-detection rule |
| `fabio capacity delete-blocked-actor` | yes | Delete a blocked actor |
| `fabio capacity delete-mission-critical-actor` | yes | Delete a mission-critical actor |
| `fabio capacity get-overage-configuration` | no | Get a capacity's overage configuration |
| `fabio capacity get-surge-protection` | no | Get a capacity's background-operation surge protection configuration |
| `fabio capacity list` | no | List capacities available to the caller (Fabric API) |
| `fabio capacity list-actor-auto-detection-rules` | no | List actor auto-detection rules |
| `fabio capacity list-blocked-actors` | no | List blocked actors on a capacity |
| `fabio capacity list-mission-critical-actors` | no | List mission-critical actors on a capacity |
| `fabio capacity list-skus` | no | List available SKUs for Fabric capacities (ARM API) |
| `fabio capacity resume` | yes | Resume a suspended capacity (ARM API) |
| `fabio capacity show` | no | Show details of a specific capacity (Fabric API) |
| `fabio capacity show-actor-auto-detection-rule` | no | Show an actor auto-detection rule |
| `fabio capacity show-blocked-actor` | no | Show a blocked actor |
| `fabio capacity show-mission-critical-actor` | no | Show a mission-critical actor |
| `fabio capacity suspend` | yes | Suspend (pause) a capacity (ARM API) |
| `fabio capacity update` | yes | Update an existing Fabric capacity (ARM API) |
| `fabio capacity update-actor-auto-detection-rule` | yes | Update an actor auto-detection rule |
| `fabio capacity update-blocked-actor` | yes | Update a blocked actor expiration policy |
| `fabio capacity update-overage-configuration` | yes | Update a capacity's overage configuration |
| `fabio capacity update-surge-protection` | yes | Update a capacity's background-operation surge protection configuration |

### fabio domain
Manage domains (organize workspaces into business domains)

| Command | Mutates | Description |
|---|---|---|
| `fabio domain assign-by-capacity` | yes | Bulk-assign all workspaces by capacity to a domain |
| `fabio domain assign-by-principal` | yes | Bulk-assign all workspaces by principal to a domain |
| `fabio domain assign-workspaces` | yes | Assign workspaces to a domain |
| `fabio domain create` | yes | Create a new domain |
| `fabio domain delete` | yes | Delete a domain |
| `fabio domain list` | no | List domains in the tenant |
| `fabio domain list-workspaces` | no | List workspaces assigned to a domain |
| `fabio domain show` | no | Show details of a domain |
| `fabio domain unassign-workspaces` | yes | Unassign workspaces from a domain |
| `fabio domain update` | yes | Update domain properties |

### fabio gateway
Manage gateways (on-premises, `VNet`, members, role assignments)

| Command | Mutates | Description |
|---|---|---|
| `fabio gateway add-role-assignment` | yes | Add a role assignment to a gateway |
| `fabio gateway check-member-status` | no | Check the status of a gateway member (on-premises only) |
| `fabio gateway check-status` | no | Check the status of a gateway (`VNet` only) |
| `fabio gateway create` | yes | Create a new gateway (`VirtualNetwork` type) |
| `fabio gateway create-streaming` | yes | Create a new streaming virtual network gateway |
| `fabio gateway delete` | yes | Delete a gateway |
| `fabio gateway delete-member` | yes | Delete a gateway member |
| `fabio gateway delete-role-assignment` | yes | Delete a role assignment |
| `fabio gateway list` | no | List all gateways |
| `fabio gateway list-members` | no | List members of a gateway |
| `fabio gateway list-role-assignments` | no | List role assignments for a gateway |
| `fabio gateway restart` | yes | Restart a gateway (`VNet` only, LRO) |
| `fabio gateway show` | no | Show details of a gateway |
| `fabio gateway show-role-assignment` | no | Show a specific role assignment |
| `fabio gateway shutdown` | yes | Shut down a gateway (`VNet` only, LRO) |
| `fabio gateway update` | yes | Update gateway properties |
| `fabio gateway update-member` | yes | Update a gateway member |
| `fabio gateway update-role-assignment` | yes | Update a role assignment |

### fabio connection
Manage connections (cloud, on-premises, virtual network)

| Command | Mutates | Description |
|---|---|---|
| `fabio connection add-role-assignment` | yes | Add a role assignment to a connection |
| `fabio connection create` | yes | Create a new connection |
| `fabio connection delete` | yes | Delete a connection |
| `fabio connection delete-role-assignment` | yes | Delete a role assignment from a connection |
| `fabio connection diagnostics` | no | Diagnose one connection or the references of one item using bounded GET-only checks |
| `fabio connection find-duplicates` | no | Find duplicate connections — multiple connections that reach the same target (same type, path, connectivity type, and gateway). Reports the redundant connections (keeping the most-recently-used one) as candidates for consolidation. Read-only |
| `fabio connection find-single-owner` | no | Find connections whose only Owner is a single individual user — an orphan risk if that user leaves the organization. Prefer adding a Microsoft Entra group as a second owner. Read-only |
| `fabio connection find-stale` | no | Find stale connections (never bound to an item, or whose credentials haven't been used recently) — a governance aid for reducing connection sprawl. Read-only: reports candidates for review, does not delete |
| `fabio connection list` | no | List all connections you have permission to access |
| `fabio connection list-role-assignments` | no | List role assignments for a connection |
| `fabio connection list-supported-types` | no | List supported connection types (gateway types catalog) |
| `fabio connection show` | no | Show details of a specific connection |
| `fabio connection show-role-assignment` | no | Show a specific role assignment for a connection |
| `fabio connection test-connection` | no | Test a connection (not supported for `StreamingVirtualNetworkGateway` connections) |
| `fabio connection update` | yes | Update a connection's name, credentials, or privacy level |
| `fabio connection update-role-assignment` | yes | Update a role assignment for a connection |

### fabio managed-private-endpoint
Manage workspace managed private endpoints

| Command | Mutates | Description |
|---|---|---|
| `fabio managed-private-endpoint create` | yes | Create a managed private endpoint |
| `fabio managed-private-endpoint delete` | yes | Delete a managed private endpoint |
| `fabio managed-private-endpoint list` | no | List managed private endpoints in a workspace |
| `fabio managed-private-endpoint show` | no | Show details of a managed private endpoint |

### fabio managed-identity
Manage Fabric managed identity items

| Command | Mutates | Description |
|---|---|---|
| `fabio managed-identity create` | yes | Create a Fabric managed identity |
| `fabio managed-identity delete` | yes | Delete a Fabric managed identity |
| `fabio managed-identity get-definition` | no | Get the Fabric managed identity public definition |
| `fabio managed-identity list` | no | List Fabric managed identities in a workspace |
| `fabio managed-identity list-bindings` | no | List items bound to a Fabric managed identity |
| `fabio managed-identity show` | no | Show a Fabric managed identity |
| `fabio managed-identity update` | yes | Update Fabric managed identity metadata |
| `fabio managed-identity update-definition` | yes | Replace the Fabric managed identity public definition |

### fabio label
List and resolve sensitivity labels (from Microsoft Purview via Graph API)

| Command | Mutates | Description |
|---|---|---|
| `fabio label list` | no | List available sensitivity labels (from Microsoft Purview via Graph API) |

### fabio policy-set
Manage governance policy sets and policy rules

| Command | Mutates | Description |
|---|---|---|
| `fabio policy-set activate` | yes | Activate a capacity-scoped policy set |
| `fabio policy-set create` | yes | Create a policy set |
| `fabio policy-set create-rule` | yes | Create a policy rule (beta) |
| `fabio policy-set deactivate` | yes | Deactivate a capacity-scoped policy set |
| `fabio policy-set delete` | yes | Delete a policy set |
| `fabio policy-set delete-rule` | yes | Delete a policy rule (beta) |
| `fabio policy-set get-active-for-capacity` | no | Show the active policy set on a capacity |
| `fabio policy-set get-definition` | no | Get a policy-set definition |
| `fabio policy-set list` | no | List policy sets in a workspace |
| `fabio policy-set list-rules` | no | List policy rules (beta) |
| `fabio policy-set replace-rules-by-policy` | yes | Replace every rule for one policy (beta) |
| `fabio policy-set show` | no | Show a policy set |
| `fabio policy-set show-rule` | no | Show a policy rule (beta) |
| `fabio policy-set update` | yes | Update policy-set properties |
| `fabio policy-set update-definition` | yes | Replace a policy-set definition |
| `fabio policy-set update-rule` | yes | Update a policy rule (beta) |

### fabio share
Manage producer-side Fabric shares

| Command | Mutates | Description |
|---|---|---|
| `fabio share bulk-add-assets` | yes | Add assets to a share |
| `fabio share bulk-add-policies` | yes | Add policies to a share |
| `fabio share bulk-add-recipients` | yes | Add recipients to a share |
| `fabio share bulk-remove-assets` | yes | Remove assets from a share |
| `fabio share bulk-remove-policies` | yes | Remove policies from a share |
| `fabio share bulk-remove-recipients` | yes | Remove recipients from a share |
| `fabio share create` | yes | Create a share |
| `fabio share delete` | yes | Delete a share |
| `fabio share get-definition` | no | Get a share definition |
| `fabio share initialize` | yes | Initialize a share with assets, recipients, and optional policies |
| `fabio share list` | no | List shares in a workspace |
| `fabio share list-assets` | no | List assets in a share |
| `fabio share list-policies` | no | List policies attached to a share |
| `fabio share list-recipients` | no | List recipients of a share |
| `fabio share preview` | yes | Preview a producer share before accepting it |
| `fabio share show` | no | Show a share |
| `fabio share update` | yes | Update share properties |
| `fabio share update-definition` | yes | Replace a share definition |
| `fabio share update-policy` | yes | Replace the mutable fields of a share policy |

### fabio share-subscription
Manage consumer-side Fabric Share Subscriptions

| Command | Mutates | Description |
|---|---|---|
| `fabio share-subscription create` | yes | Create a Share Subscription from an invitation |
| `fabio share-subscription delete` | yes | Delete a Share Subscription |
| `fabio share-subscription list` | no | List Share Subscriptions in a workspace |
| `fabio share-subscription list-assets` | no | List assets provisioned by a Share Subscription |
| `fabio share-subscription list-policies` | no | List policies provisioned by a Share Subscription |
| `fabio share-subscription show` | no | Show a Share Subscription |
| `fabio share-subscription synchronize` | yes | Synchronize a Share Subscription with its producer |
| `fabio share-subscription update` | yes | Update Share Subscription properties |

## Must / Prefer / Avoid
### MUST
- Run admin connection-hygiene metadata reads with --readonly as defense in depth, even though the command itself is GET-only. Use repeatable --id flags (for example --id CONN_A --id CONN_B) OR explicit --inventory, not both. Respect --connection-limit, --page-limit, --role-limit and the total --timeout even with --all/--force. Discover exact bounds via context describe admin connection-hygiene if needed; local offline introspection needs no tenant guard. Never substitute an unbounded list or an automatic admin fallback.
- Use --workspace only when the subcommand accepts a workspace resource or reference. Tenant-scoped list/show operations in capacity, connection, gateway, domain, deployment-pipeline, and admin normally omit it. Exceptions: admin activate-policy-set requires the policy-set workspace; capacity create-blocked-actor and create-mission-critical-actor require the target workspace as the actor reference, not as the API scope; connection diagnostics accepts workspace identity context or requires --workspace with --item.
- Have a Fabric admin role before using admin commands (they FORBIDDEN otherwise).

### PREFER
- Batch operations (workspace batch-assign-roles, domain batch-assign) over N single calls to reduce throttling.
- list APIs + client-side filter over repeated individual show calls.
- --dry-run before any destructive tenant change.

### AVOID
- Adding --workspace to tenant-scoped operations that do not accept it, or omitting the required workspace reference from admin activate-policy-set or capacity create-blocked-actor/create-mission-critical-actor.
- Suspending capacity during business hours without warning users about interrupted jobs.
- Bulk tenant-setting changes without confirming the scope with the user.

## Key gotchas
- share bulk-add-assets and share bulk-remove-assets use beta producer endpoints with nonempty explicit item references. Add requests use assets with item.referenceType ById and optional shareAs Self/MirroredOneLake; removal uses items, not assets. Verify exact source scope before granting/removing access; a successful item list does not prove sharing is enabled or assets are query-ready.
- share bulk-add-recipients and share bulk-remove-recipients accept a nonempty recipients union: User needs exactly one of email/userPrincipalName, while ServicePrincipal needs principalId and tenantId. Invitations and access changes require explicit recipient/scope approval; never invent a recipient, send an external invitation, or replay an uncertain batch automatically.
- share bulk-add-policies uses sharePolicies with discriminated ShareExpiration properties; share bulk-remove-policies uses explicit sharePolicyIds. share update-policy requires the body's id to match --policy-id. Review expiration and destructive removal/replacement previews; use runtime context describe for the full input schema rather than copying a list-response envelope into a write request.
- Share and Share Subscription item lists can succeed while creation is feature-disabled. Do not infer write readiness or a specific tenant setting from an empty list. Enabling sharing or adding recipients is a separately approved access change; never send invitations or synchronize as an automatic repair.
- DMTS_BlockedByAuthenticationKindPolicies or an inter-tenant data-loss-prevention block needs tenant-admin Data connection policies review, not new workspace roles or credential/identity switching. Authentication/Tenant allowlists are distinct from outbound networking rules and PolicySet. Never weaken policy or replay automatically; no allowlist management endpoint is assumed. See connection-policies.
- admin connection-hygiene --id <CONNECTION_ID> (repeatable) OR --inventory uses only bounded admin metadata/roles. No --workspace is accepted and no regular-connection fallback or permission elevation occurs. Explicit IDs must fit --connection-limit (default 10, maximum 20); --page-limit applies per list, --role-limit per connection, --timeout to ALL reads. --dry-run validates and previews scope offline. --all/--force do not bypass bounds or apply actions.
- Admin hygiene treats missing/malformed/old/future/conflicting recency and partial/unknown role data as unknown, not unused/deleted/healthy. PendingOwner is not effective ownership and suppresses mutation previews. Single individual ownership is continuity risk, not principal departure or failed credentials. Similar targets are not equivalent authentication/permissions; no winner/keepId is selected.
- Admin hygiene reviewPlan is always readyToApply:false/applied:false with requiresApproval and blockers. Retirement previews require full dependency/owner/approval review. Admin add-connection-role-assignment supports User/ServicePrincipal, NOT Group; the continuity example uses --principal-type ServicePrincipal with an explicitly missing durableOwnerServicePrincipalId, not an automatically chosen identity or credential mode. Review handoff. All previews keep BOTH --readonly and --dry-run. No deletion, grant, transfer, rebinding, credential test/write or principal lookup occurs. See admin-connection-hygiene.
- Workspace/capacity configuration readiness does not establish Spark pool/session readiness. Route explicit environment/session triage to environment diagnostics; it never starts Spark work or changes pools. See spark-diagnostics and the data-engineering skill.
- Connection diagnostic limits are explicit and never overridden by --all. Partial/forbidden/malformed reference evidence stays unknown, not no-connections or readiness. --timeout covers the whole diagnostic read budget. Read exact bounds with context describe connection diagnostics.
- connection diagnostics --id <CONNECTION_ID> optionally accepts --workspace for identity context, not binding proof. --workspace <WS> --item <ITEM> inspects only item-referenced IDs. PendingOwner is not usable ownership; missing roles, implicit Automatic/SSO IDs, partial scans and unavailable metadata stay unknown. credentialHealth/source authorization remain not_checked even when configuration is ready. See connection-diagnostics.
- Diagnostic nextSteps and strict error hints reuse evidence-based recovery builders. kind separates inspection/review/remediation; concrete fixes are --readonly --dry-run previews with requiresApproval:true and verifyAfter. Missing inputs stay in commandTemplate/missingInputs, never guessed. See remediation-hints.
- workspace diagnostics --id <WS> is a scoped, GET-only configuration report, not a workload execution guarantee. --include-surge-protection is opt-in. Permission failures, partial actor scans, and enabled surge settings without live telemetry remain unknown; --strict exits non-zero unless all requested checks are ready. See workspace-diagnostics.
- capacity suspend/resume/create/delete use the ARM scope (management.azure.com), not the Fabric scope.
- capacity get-surge-protection/update-surge-protection use the Fabric scope and require capacity administrator permissions. Enabling an unconfigured capacity needs rejection and recovery thresholds; disabling clears persisted thresholds.
- Do not assume create-blocked-actor is an idempotent upsert: although the REST spec describes a 200 update response, live duplicate POSTs returned BadRequest, even with a changed expiration policy. List/show to find the actor, then use update-blocked-actor for an existing entry.
- capacity get-overage-configuration/update-overage-configuration are preview Fabric APIs requiring capacity admin. Thresholds are 0-240000 CU-hours; zero disables overage, and Disabled resets the threshold to zero.
- PolicySet rule APIs and tenant active lookup require beta=true; fabio supplies it. PolicySet definitions require format Beta and policySet.json. A set supports at most 50 rules per policy type. Use admin deactivate-policy-set for the tenant-active set; policy-set deactivate is for a capacity-scoped activation.
- Fabric managed identity definitions use format FabricManagedIdentity with exportedDefinition.json containing an empty JSON object. list-bindings requires preview=true, returns all cross-workspace bindings without continuation fields (including workspaces the caller cannot otherwise read), and itemDisplayName can briefly lag an item rename.
- managed-identity list can succeed when creation is blocked. If creation returns a feature-disabled error, check the Users can create Fabric managed identities (preview) tenant setting with a Fabric administrator; an empty list is not proof of write access.
- Workspace outbound IP firewall rules require Outbound Access Protection. OutboundAccessProtectionSettingsDisabled means the workspace policy is off; OutboundRestrictionNotEligible means Fabric refused to enable it. Check tenant and capacity eligibility. Do not retry rule writes as a permissions workaround.
- workspace bulk-create-outbound-ip-firewall-rules submits one all-or-nothing request with a nonempty rules array; each rule needs type (Fqdn or Ipv4), host, and a string ports field. Use --include-status on list/show to inspect enforcement. Updates need --host or --ports, and a host change also needs --type.
- label list resolves UUIDs to names via Microsoft Graph (needs M365 E5 + InformationProtection.Read).
- workspace recover-item can partially succeed: a failed child and its descendants remain soft-deleted while independent branches may recover.
- Customer-Managed Key (CMK) governance: enable/rotate per workspace with 'workspace assign-encryption --key-identifier <versionless Key Vault key URI>' (rotation reuses assign since the URI is versionless), inspect with 'workspace get-encryption', revert to Microsoft-managed keys with 'workspace reset-encryption'. For a tenant-wide audit, 'admin list-workspaces --include encryption' returns each workspace's encryption state and accepts '--encryption-status' (Active/EnableInProgress/DisableInProgress/Failed/Disabled) and '--capacity-id' to scope the view (e.g. find workspaces mid-enablement on one capacity).
- OneLake access-time tracking is workspace-scoped and requires Admin: 'workspace modify-access-time-tracking --status Enabled|Disabled'. Reads and writes update LastAccessTime when enabled; metadata-only operations do not.
- OneLake file soft-delete is workspace-scoped and requires Admin. Enabling requires --retention-days 1-365. Disabling discards the configured retention for future use and makes new deletions permanent, but already soft-deleted files keep their original expiry; mirrored items are unaffected.
- Capacity actor auto-detection currently supports actorsSubjectToRule.type=AllWorkspaces only. The threshold is 1-100 percent of capacity units over a rolling 24-hour window. Block duration is Hours (at least 1) or Indefinite; deleting a rule does not unblock actors already blocked by it.

## Troubleshooting
| Symptom | Fix |
|---|---|
| Admin connection reads return AUTH_REQUIRED despite an authenticated Fabric-audience token or directory-role activation | An authorized delegated admin read context also needs Tenant.Read.All or Tenant.ReadWrite.All (or supported service-principal authorization). Workspace/capacity roles and audience alone are insufficient. Ask for an already-authorized context; do not request consent, grant roles or switch identities automatically. Hygiene reports unknown selection and never applies actions. |
| admin commands return FORBIDDEN | You need the Fabric administrator role; these are tenant-scoped operations. |
| Operations fail with CAPACITY_INACTIVE | Diagnose scoped availability first. A resumable F-series capacity needs subscription/resourceGroup/capacityName for an ARM capacity resume preview, not --id. Review missing inputs, permissions and approval; see remediation-hints. |
| label list shows UUIDs instead of names | Name resolution needs M365 E5 + InformationProtection.Read via Microsoft Graph. |
| capacity suspend/resume fails | These use the ARM scope (management.azure.com); ensure your identity has rights on the capacity resource. |

## Safety
- Admin connection hygiene is review-only. NEVER choose a winner/keepId, rebind, delete or grant owners from recency/target similarity, even when the user asks for automatic cleanup without dependency/security review. All plans are applied:false/readyToApply:false; unknown/partial/pending evidence cannot authorize mutation. Keep both --readonly and --dry-run on any separate preview.
- Diagnostic blockers do not authorize executing remediation. Hints can offer guarded previews, but workspace diagnostics never resumes capacity, deletes blocks, grants access, or changes policy. Review requiresApproval/destructive/verifyAfter, keep both preview guards, and read notChecked for readiness gaps.
- capacity suspend interrupts ALL running workloads (notebooks, pipelines, Spark jobs) on that capacity — warn about in-flight jobs.
- Disabling capacity surge protection clears its persisted thresholds; preview update-surge-protection with --dry-run.
- PolicySet update-definition and replace-rules-by-policy overwrite governance configuration. An empty replacement removes every rule for that policy and requires --force.
- --allow-replace on PolicySet activation replaces the currently active set; preview it with --dry-run and confirm the governance change.
- Tenant setting changes are broad — confirm scope before applying.
- Deleting a workspace is permanent and removes ALL items inside — warn and suggest --dry-run.
- workspace delete-recoverable-item permanently removes a soft-deleted item; always inspect list-recoverable-items and use --dry-run first.

## Shared references
Cross-cutting operational guidance (the "common" layer) — consult the relevant topic before non-trivial work:

| Reference | Covers |
|---|---|
| `fabio context best-practices connection-policies` | Recognize DMTS_BlockedByAuthenticationKindPolicies and inter-tenant data-loss-prevention blocks as tenant-admin cloud connection allowlist issues, not bad passwords, missing workspace roles or workspace outbound rules. Never weaken policy or change authentication automatically. |
| `fabio context best-practices admin-connection-hygiene` | Admin connection-hygiene inspects explicit IDs or an opt-in bounded tenant inventory, historical recency, complete owner-role projections and target metadata similarity. Missing/partial evidence stays unknown; cleanup/grant previews require review and approval, never execute or certify unused connections. |
| `fabio context best-practices spark-diagnostics` | GET-only environment diagnostics connects publishing, published/staging compute, bounded pool activation history, resource breakdown, and an explicitly selected monitoring session/application. Telemetry is application-scoped and not attempt-pinned; raw logs, causal claims, automatic restarts/publishing, and invented IDs are excluded. Typed state filters and bounded activation follow distinguish lifecycle completion from success. |
| `fabio context best-practices connection-diagnostics` | GET-only connection diagnostics separates visible metadata, caller effective role, credential configuration, and workspace identity identifiers from untested credential health/source authorization. Inspect one explicit connection or only the references of one selected item; respect bounded scans, Automatic/SSO bindings, PendingOwner, unknown evidence, and strict configuration-only status. |
| `fabio context best-practices remediation-hints` | Use existing error hint/hintType/verifyAfter and diagnostic nextSteps to distinguish inspection, review, and approved remediation. Concrete commands are guarded previews, missing inputs stay explicit, metadata is preserved, and hints never execute actions or trigger hidden probes. |
| `fabio context best-practices workspace-diagnostics` | Diagnose capacity assignment, capacity state, and optional capacity-admin surge-protection evidence without remediation. Interpret ready/blocked/needs_action/unknown, partial scans, expired blocks, conflicting classifications, bounded requests, and strict exit behavior. |
| `fabio context best-practices admin-apis` | fabio has both workspace-scoped commands (for regular users) and admin commands (for Fabric administrators). Use admin commands only when explicitly needed. |
| `fabio context best-practices throttling` | Fabio bounds known rejection retries and retries safe GET/explicit read-only POST gateway failures. Mutating Fabric POSTs never replay ambiguous 5xx/network failures; accepted/unknown submission evidence and retriable:false forbid automatic resubmission. |
| `fabio context best-practices pagination` | fabio handles pagination via --all (auto-fetch all pages), --continuation-token (resume), and --limit (truncate). Agents rarely need to paginate manually. |
| `fabio context best-practices sensitivity-labels` | Sensitivity labels from Microsoft Purview Information Protection are now returned inline by the Fabric Items API. Use them for governance automation, AI agent guardrails, and compliance inventory. |
| `fabio context best-practices tags` | Fabric organizational tags enable multi-dimensional classification of workspaces and items. Tags are returned inline in item/workspace responses and can be used for governance, inventory, and agent-based filtering. |
| `fabio context best-practices tenant-feature-gates` | Many Fabric features are gated by a tenant setting an admin can toggle. When a setting is disabled the API returns an opaque 403 FeatureNotAvailable; fabio turns this into an admin-aware teaching error that names the exact setting and (for admins) the command to enable it. Do NOT blindly retry a feature-disabled error. |
| `fabio context best-practices workspace-oap` | Outbound Access Protection is a workspace 'default deny' model for outbound connections from workspace items. It now (preview) governs Operations Agent actions and Fabric Maps data sources (Lakehouse, KQL, Ontology, and external WMS/WMTS/WFS geospatial services). Configure allow-lists with fabio workspace set-outbound-* rules + connection create; audit tenant-wide with admin list-network-policies. |
| `fabio context best-practices connection-hygiene` | Use the connection-recency signals (createdDateTime, lastBoundDateTime, lastCredentialUsedDateTime) exposed by 'connection list' plus the derived 'connection find-stale / find-duplicates / find-single-owner' commands to find and safely retire stale/duplicate connections and fix single-owner orphan risk. Gateways cap at 1,000 connections, so hygiene keeps you under the limit. |

## See also
- fabio context persona fabric-admin
- fabio context best-practices admin-apis
- fabio context best-practices throttling
- fabio context blueprint sensitive-data-insights
- fabio context persona data-solution-architect
