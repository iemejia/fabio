# API Behaviors Discovered
> Extracted from AGENTS.md to reduce context size for coding agents.
> This file contains runtime behaviors, quirks, and undocumented API details
> discovered during fabio development. Reference this file when working on
> specific command groups — do NOT load the entire file into context.

## GitHub API Sync Workflow Behaviors

- **Re-runs preserve the original event revision (November 2026, observed live)**: an API-sync re-run checked out its original commit even after the default branch advanced. The generated commit did not edit workflow files, but its older workflow versions still caused GitHub's push permission check to reject `.github/workflows/ci.yml`.
- **`GH_TOKEN` does not replace checkout's Git credentials (observed live)**: setting the PAT for `gh pr create` left `git push` authenticated by the checkout action's persisted GitHub App token. The rejection specifically required Workflows permission. Disable persisted checkout credentials and configure the GitHub CLI Git credential helper under the publishing token; do not solve stale generated branches by broadening permissions.

## Authentication Behaviors Discovered
- **Fabio has no stable publisher-owned Entra registration, so Azure CLI is the default local-user broker (Oct 2026)**: direct device-code, browser-PKCE, and WAM flows always require an Entra public-client application ID; there is no registration-free native flow. Fabio therefore removed its compiled default client ID and plain `fabio auth login` validates `AzureCliCredential`. Live validation confirmed Azure CLI can mint Fabio's Fabric, Storage, SQL, ARM, Graph, Cosmos, and Kusto audience tokens, and a live Fabric workspace request succeeded. Explicit native flows require a customer-owned app via `--client-id` or `FABIO_CLIENT_ID`. Refresh tokens are client-bound, so cache entries store auth method + issuing client ID and legacy entries without provenance are never refreshed. Logout clears only Fabio's cache. The customer-app helper provisions all seven audiences; the Cosmos data-plane resource is the live-verified Dataverse service principal `00000007-0000-0000-c000-000000000000`, whose delegated scope is `user_impersonation`.

- **Tenant-setting override APIs are GA (September 2026)**: tenant-setting update plus capacity/domain/workspace delegated-override list, update, and delete endpoints no longer carry Preview warnings. Existing permissions, pagination limits, and 25/100-requests-per-minute constraints are unchanged.

## PolicySet, Overage, and Git Connection Settings API Behaviors (Oct 2026 spec)
- **PolicySet is a Preview Fabric item with a mandatory `Beta` definition format**: the canonical definition part is `policySet.json`; optional `.platform` metadata is honored by `updateDefinition?updateMetadata=true`. Scopes are exactly `Tenant` and `Capacity`; item responses add `properties.scope` and `properties.status` (`Active`/`Inactive`).
- **Every policy-rule request requires `beta=true`**. Policies are `ItemCreation` and `WorkspaceSettingsEditing`; conditions are discriminated by `type` (`Static.value`, or `Dynamic.targetProperty` + an `AnyOf`/`NoneOf` predicate with 1-50 string values); the only current effect is `Allow`. `replaceByPolicy` overwrites the complete rule collection for one policy, with a maximum of 50 rules. An empty collection removes all rules for that policy.
- **Activation differs by scope despite sharing item action paths**: capacity activation sends `{"scopeType":"Capacity","capacityId":"<uuid>"}` and requires capacity admin; capacity deactivation sends `{"scopeType":"Capacity"}`. Tenant activation/deactivation sends no schema-defined body and requires Fabric admin. `allowReplace=true` can replace the one active set on that scope. Tenant active lookup is `/policySets/active?beta=true` and includes `policyRules`; capacity active lookup returns item/workspace identity only.
- **Capacity overage is Preview and capacity-admin-only**: PATCH accepts at least one of `state` (`Enabled`/`Disabled`) and `thresholdCapacityUnitHours` (0-240000). `Disabled` resets the threshold to zero; threshold zero disables overage; enabling requires a positive supplied or already-configured threshold.
- **Git connection settings are Preview**: `connectionSettings.additionalRolesAuthorizedToChangeBranch` accepts `None` or `MemberAndContributor`, may be supplied on connect, and has dedicated GET/PATCH endpoints. PATCH is partial. Fabio preserves settings across checkout's disconnect/reconnect and rollback.
- **Environment preview-default transition was postponed to March 31, 2027**: the beta Spark compute, library-list, and publish shapes currently default to beta but will default stable on that date. Fabio explicitly sends `beta=true` for handlers built around the preview shapes instead of relying on the changing default.
- **Materialized Lake View mutation descriptions are no longer Preview**: create/update/delete schedule and on-demand refresh explicitly require Contributor or higher; delegated scope requirements are unchanged.
- **Bulk item definition bodies are required**: both bulk export and bulk import now explicitly mark their JSON body required. Fabio already enforces exactly one of `--file`/`--content` before any request.

## Workspace Recoverable Items API Behaviors
- **Soft-deleted item lifecycle (Aug 2026 spec)**: `GET /workspaces/{workspaceId}/recoverableItems` returns a paginated `value` list with optional `type` and `recoverableByMe` query filters. Each recoverable item requires `id`, `type`, and `retentionExpirationDateTime`; it may also include `displayName`, `description`, `workspaceId`, `parentItemId`, and `tags`. `recoverableByMe=true` limits results to items the caller can recover immediately.
- **Recovery is an LRO with partial success**: `POST /workspaces/{workspaceId}/recoverableItems/{itemId}/recover` takes an empty JSON body, returns an `Items` collection on synchronous success, and may return 202 with standard `Location`, `x-ms-operation-id`, and `Retry-After` headers. Recovery includes child items, but if one child fails, that child and its descendants remain soft-deleted while independent branches may still recover. Service-principal and managed-identity support depends on the item type.
- **Recoverable-item deletion is permanent**: `DELETE /workspaces/{workspaceId}/recoverableItems/{itemId}` permanently removes the soft-deleted item and returns an empty 200 response. The API can report `InvalidTargetItemStateForSoftDeletion`; recovery additionally reports `InvalidParentItemStateForRecovery` and `InvalidTargetItemStateForRecovery`.
- **Gated by the `ConfigureArtifactRetentionPeriod` tenant setting ("Fabric item recovery") — a FUNCTIONAL gate, not an API gate (live-verified Aug 2026)**: The recycle bin only exists when an admin enables `ConfigureArtifactRetentionPeriod` and sets its `ArtifactRetentionPeriod` (days). When it is DISABLED, `item delete` (soft delete) is effectively permanent — the item NEVER enters `recoverableItems`. Crucially, `list-recoverable-items` does NOT return a `403 FeatureNotAvailable` in that state — it returns an empty list (`{"data":[],"count":0}`). Because there is no feature-disabled 403, this does NOT belong in `src/commands/tenant_gate.rs` (the generic gate keys off a 403); an agent must instead recognize "delete succeeded but the item never appears in `list-recoverable-items`" as the disabled-recycle-bin signal and, if recovery is needed, ask an admin to enable `ConfigureArtifactRetentionPeriod`. Enabling body: `{"enabled": true, "properties": [{"name": "ArtifactRetentionPeriod", "value": "7", "type": "Integer"}]}` (value = retention days). Live-proven: with the setting OFF a soft-deleted Lakehouse never appeared after 60s of polling; immediately after enabling (propagation was near-instant in this tenant, though Fabric documents up to ~15 min), the same soft-delete appeared with `retentionExpirationDateTime` set, recovered successfully (recover is an LRO taking ~20-30s), and `delete-recoverable-item` purged it permanently. The live lifecycle e2e tests (`workspace_recover_item_live_lifecycle`, `workspace_delete_recoverable_item_live_lifecycle`) therefore REQUIRE this setting enabled on the target tenant.

## Ontology API Behaviors Discovered
- **Selected-version TMDL recovery live acceptance (November 2026):** On an owned generation-2 ontology, authored a baseline namespace, saved a version, added a second namespace, and restored the selected version without override options. Independent readonly definition readback matched the complete baseline TMDL part map (line-ending normalized, `.platform` excluded); the version ID remained stable. The restore response is bodyless on this path and now renders explicit scoped status with definition/dependency verification false. This proves model-part restoration, not bindings, source data or dependent-item readiness. The opt-in `ontology_snapshot_restores_changed_model_live` test also verifies legacy JSON editing fails closed on that actual TMDL fixture.
- **Generation-2 definition boundary (November 2026 QoL validation):** Bare-created ontologies export TMDL (`database.tmdl`, `model.tmdl`, `namespaces/default.tmdl`, `.platform`), not legacy `EntityTypes/*/definition.json`. A legacy JSON granular add could report success while a subsequent generation-2 export had no authored JSON entity; never equate that acknowledgement with model content. Legacy JSON editors/listing now reject TMDL instead of silently treating it as empty. The current public [new-experience definition contract](https://learn.microsoft.com/rest/api/fabric/articles/item-management/definitions/ontology-definition) includes namespace/entity/rule TMDL parts, unlike generation-1 JSON. Exported `ref namespace` declarations are top-level, not indented model properties; the latter is rejected as unsupported context. No automatic generation conversion is justified.
- **Ontology generation is now explicit in item responses (Sep 2026 spec)**: list/show/update responses include read-only `properties.generation` (`1` or `2`). A bare create with no `definition` now defaults to generation 2; when `definition` is supplied, Fabric resolves the generation from the definition parts. Generation is response metadata, not a writable create/update field.
- **`ontology import` silently dropped self-closing OWL elements (bug fixed, live-verified Aug 2026)**: fabio's RDF/XML parser (`parse_rdf_xml`, quick_xml) only PUSHED a class/property to the model on `Event::End`, but a self-closing element — `<owl:Class rdf:about="X"/>` (a class with no inline `rdfs:label`/`subClassOf`, which is perfectly valid and COMMON RDF/XML) — fires `Event::Empty`, NOT `Start`+`End`. So such classes/properties were parsed as a start (fields set) but never finalized → the import reported `status: imported, entity_types: 0` with NO error, silently dropping the whole ontology. Live-repro: a hand-written OWL with `<owl:Class .../>` self-closing classes imported 0; the SAME OWL with non-self-closing `<owl:Class>…</owl:Class>` imported 2 entities + 1 relationship. (`ontology generate`'s `build_owl` always emits a child `<rdfs:label>`, so its classes are never self-closing — which is why generate worked and hid the bug.) Fixed by finalizing self-closing elements in the `Event::Empty` branch (shared `finalize_owl_class`/`_datatype_property`/`_object_property` helpers, reused by the `End` arm). A label-less class correctly falls back to the IRI local name. ALSO: `import` now emits a teaching `hint` when it extracts 0 entity types (was a silent success) — pointing out that **Turtle/.ttl is NOT supported by `ontology import`** (only RDF/XML `.rdf`/`.owl`/`.xml` and JSON-LD `.jsonld`/`.json`; convert first). NOTE a format-support INCONSISTENCY remains: `ontology update-definition`'s error hint claims `.ttl`/`.nt`/`.n3`/`.trig` are supported while `ontology import` rejects them — the two OWL-ingestion paths advertise different format sets (candidate for future alignment). Unit-tested (`test_parse_rdf_xml_self_closing_elements`); live-validated end-to-end.
- **`valueType` enum is EXACTLY `String`/`Boolean`/`DateTime`/`Object`/`BigInt`/`Double` — `Long`/`Decimal`/`Any` are INVALID for a typed property (bug fixed, live-verified Aug 2026)**: The published `entityType/1.0.0` schema's `EntityTypeProperty.valueType` enum is `['String','Boolean','DateTime','Object','BigInt','Double']`. An entity type whose `properties[].valueType` is `Long`, `Decimal`, or `Any` is REJECTED by `updateDefinition` with a generic `ALMOperationImportFailed: Import of the {0} artifact '{1}' threw an exception with this message: {2}` (Fabric's error template ships with UNFILLED `{0}{1}{2}` placeholders — an opaque Fabric-side bug that hides the real cause). Live-proven per-type: `String`/`BigInt`/`Double`/`Boolean`/`DateTime` are accepted (as non-key properties); `Long`/`Decimal`/`Any` are rejected. `Any` is valid ONLY inside `untypedProperties` (a separate sub-schema), never in the typed `properties[]` array. **This broke `ontology add-entity-type` for EVERY integer/decimal property**: fabio's `normalize_value_type` mapped `long`/`int`/`integer`→`"Long"`, `decimal`/`currency`→`"Decimal"`, `any`→`"Any"` (all invalid) and listed `Long`/`Decimal`/`Any` in `VALUE_TYPES` while OMITTING valid `Object`. Fixed: `long`/`int`/`integer`/`bigint`→`BigInt`, `double`/`float`/`number`/`decimal`/`currency`→`Double`, `object`/`any`→`Object`, so every reasonable input maps to a schema-valid type. The `import`/`generate` paths were already correct (`playground_type_to_fabric` maps `long`→`BigInt`, `decimal`→`Double`), which is why `ontology generate` worked and hid the bug; the `add-entity-type` e2e used only `String`/`Double` so it never exercised the broken aliases. NOTE also: a KEY property (`entityIdParts`) must be `String` or `BigInt` — a `Double`/`Boolean`/`DateTime` key is rejected with `ALMOperationImportFailed: Entity keys[0] reference...` (distinct error). And an entity-type `id`/property `id` may be a ~19-digit nanosecond `InternalIdentifier` (fabio's `gen_unique_id`) — the ID length/format is NOT the issue (live-proven both 13- and 19-digit ids are accepted).
- **Definition format**: Fabric ontology uses a proprietary JSON definition format (NOT RDF). Structure: `definition.json` (root, usually `{}`), `EntityTypes/{ID}/definition.json`, `EntityTypes/{ID}/DataBindings/{UUID}.json`, `RelationshipTypes/{ID}/definition.json`.
- **Schema URLs**: Entity types use `https://developer.microsoft.com/json-schemas/fabric/item/ontology/entityType/1.0.0/schema.json`, data bindings use `.../dataBinding/1.0.0/schema.json`, relationship types use `.../relationshipType/1.0.0/schema.json`.
- **Data binding format**: Requires `dataBindingConfiguration` wrapper (NOT flat fields). Structure: `{"id":"<uuid>","dataBindingConfiguration":{"dataBindingType":"NonTimeSeries","sourceTableProperties":{...},"propertyBindings":[...]}}`. The `sourceTableProperties` uses `itemId` (not `lakehouseId`) and `sourceTableName` (not `tableName`).
- **Data binding ID must be UUID format**: The `id` field in data bindings must be a valid UUID (e.g., `c0000001-0001-0001-0001-000000000001`). Non-UUID values (e.g., `db-equipment-001`) are silently dropped.
- **Property bindings use `targetPropertyId`**: Each entry in `propertyBindings` requires `sourceColumnName` and `targetPropertyId` (NOT `propertyId`). The `targetPropertyId` must match a property `id` in the entity type definition.
- **`sourceSchema` field in `sourceTableProperties`**: Include `"sourceSchema": "dbo"` alongside `sourceType`, `workspaceId`, `itemId`, `sourceTableName`. Required for lakehouse table bindings.
- **Data binding type enum**: `NonTimeSeries` (for lakehouse tables) or `TimeSeries` (requires `timestampColumnName`).
- **Source type enum in sourceTableProperties**: `LakehouseTable` or `KustoTable` (for Eventhouse).
- **CRITICAL: JSON key ordering sensitivity**: The Fabric Ontology API uses ordered JSON deserialization for data bindings. The `sourceType` field MUST be the first key in `sourceTableProperties`. If other keys (like `itemId`) come before `sourceType` (e.g., alphabetical order from serde_json without `preserve_order`), the API throws: `"Import of the {0} artifact '{1}' threw an exception with this message: {2}"`. The CLI normalizes key order automatically via `normalize_data_binding()`.
- **Entity type required fields**: `id`, `namespace` (must be `"usertypes"`), `name`, `namespaceType` (must be `"Custom"`). Optional: `baseEntityTypeId`, `entityIdParts`, `displayNamePropertyId`, `visibility` (must be `"Visible"`), `properties`, `timeseriesProperties`.
- **Property value types**: `String`, `Boolean`, `DateTime`, `Object`, `BigInt`, `Double`.
- **Relationship type required fields**: `id`, `namespace`, `name`, `namespaceType`, `source.entityTypeId`, `target.entityTypeId`.
- **Server auto-adds `$schema` URLs**: When you upload definitions, the server adds the appropriate `$schema` URL to the response. You don't need to include it in your upload.
- **Server adds `untypedProperties: []`**: Entity types returned by `getDefinition` include an extra `untypedProperties` array not present in the upload.
- **getDefinition/updateDefinition are LRO**: Both use the standard Fabric LRO polling pattern (202 + Location header).
- **`--decode` flag**: Adds `decodedPayload` field alongside original `payload` (JSON objects or text strings). Preserves backward compatibility.
- **`--dir` flag**: Reads Fabric ontology directory structure (`EntityTypes/`, `RelationshipTypes/` with `definition.json`, `DataBindings/`, `Documents/`, `Overviews/`, `ResourceLinks/`).
- **`preserve_order` feature (LOAD-BEARING — release-only regression, fixed in 0.49.1)**: `normalize_data_binding()` round-trips each DataBinding through `serde_json::Value` to force `sourceType` first in `sourceTableProperties`. This depends on `serde_json`'s `preserve_order` feature. In 0.49.0 the feature was declared ONLY in `[dev-dependencies]`, so `cargo test` had it (unit tests passed) but the SHIPPED release binary did NOT — `Value` fell back to a `BTreeMap` that alphabetized keys, pushing `sourceType` into 4th position (`itemId, sourceSchema, sourceTableName, sourceType, workspaceId`). Result: EVERY `ontology create/update-definition/import` carrying DataBindings failed live with the generic `ALMOperationImportFailed`, while a byte-identical raw `updateDefinition` POST succeeded. Root-caused by bisecting the definition (entities-only ✓, +relationships ✓, +any DataBinding ✗) and reproducing with an alphabetized binding. Fix (0.49.1): move `preserve_order` into `[dependencies]` so release builds match tests; added a byte-level wire-order regression test (`normalize_data_binding_wire_order_puts_source_type_first`) and load-bearing comments in `Cargo.toml` + `normalize_data_binding`. Lesson: a feature enabled only via dev-dependencies is invisible to `cargo test` failures — never rely on dev-dep feature unification for shipped behavior.
- **`ontology create --dir` diagnostic parity (0.49.1)**: `create` now also runs `enrich_ontology_definition_error` (previously only `import`/`bind`/`update-definition` did), so a definition rejected at create time surfaces the ranked self-correction checklist instead of the raw `{0} {1} {2}` template.
- **Failed ontology `create` leaks backing items (live-confirmed)**: Fabric auto-provisions a backing Lakehouse (`<name>_lh_<hash>`), its SQLEndpoint, and a GraphModel (`<name>_graph_<hash>`) for each ontology. When the definition import fails, the Ontology item itself is rolled back (it does NOT appear in `ontology list`) but these child items are left behind as orphans. Deleting a SUCCESSFULLY created ontology cascades and removes them; a failed create requires manual cleanup of the `_lh_*`/`_graph_*` items.
- **UNTYPED properties are NOT bindable (live-confirmed)**: A `DataBinding` whose `propertyBindings` targets an untyped property (`valueType: "Any"`, i.e. an `untypedProperties[]` entry) is rejected at `updateDefinition` with the generic `ALMOperationImportFailed`. Untyped properties must appear ONLY under `entityType.untypedProperties` and never in a binding. `fabio import` excludes them from `binding_props` automatically (`generate_fabric_parts`); hand-authored parts must do the same. Isolated by elimination — it is NOT caused by `.platform`, part ordering, `$schema`, Documents, or a missing table.
- **`ALMOperationImportFailed` is a generic, low-signal error**: The top-level `error.message` is frequently an unfilled template (`"{0} {1} {2}"`). The actionable detail lives in `error.errorCode` and the `error.moreDetails[]` array. fabio now flattens all three into one message (`lro_failure_message` in `client.rs`) and `enrich_ontology_definition_error` attaches a ranked self-correction checklist. Likely causes, in order: (1) an untyped property in a binding, (2) a binding/contextualization referencing an `entityTypeId`/`propertyId`/`relationshipTypeId` not defined in the same push (IDs are case-sensitive), (3) a TimeSeries binding missing `timestampColumn`, (4) a malformed part (bad `$schema`, missing required field, or a Contextualization whose `sourceEntityTypeId`/`targetEntityTypeId` don't match the relationship's endpoints).
- **No table/column existence validation at `updateDefinition` (live-confirmed)**: The server does NOT verify that a bound Lakehouse/Kusto table or its columns exist when the definition is pushed — validation is deferred to query time. A binding to a non-existent table imports successfully. Therefore a missing table is NEVER the cause of `ALMOperationImportFailed`, and import success does not imply the ontology is queryable.
- **`.platform` and cross-part ordering are not required (live-confirmed)**: `updateDefinition` accepts a definition with no `.platform` part, and parts may be in any order relative to each other (entity defs interleaved with bindings, or all defs first — both work). Only key order WITHIN a single DataBinding's `sourceTableProperties` matters (`sourceType` first).
- **`updateMetadata=true` REQUIRES a `.platform` part (live-confirmed)**: While a plain `updateDefinition` needs no `.platform` (above), passing it with `?updateMetadata=true` (fabio's `--update-metadata`) is rejected with `InvalidInput: UpdateMetadata is true but .platform file was not provided` when the definition has no `.platform` part. Since `fabio ontology import` never generates a `.platform`, an import-generated directory must be pushed WITHOUT `--update-metadata`. fabio now fails fast locally (`ensure_platform_when_updating_metadata`) with an actionable hint instead of round-tripping the whole upload to discover this server-side.
- **TimeSeries binding requires `timestampColumn` (live-confirmed)**: Convention bind-all (`import`/`bind` with no per-entity timestamp) fails for any time-series entity: `"Entity 'X' has a TimeSeries binding but no timestampColumn"`. Supply `timestampColumn` via the `--entities` map / bind config, or model the entity as non-time-series.
- **Multiple DataBindings per entity are supported (live-confirmed)**: One entity type can carry several bindings (e.g. a static `NonTimeSeries` Lakehouse table plus a telemetry `TimeSeries` Eventhouse/Kusto table); each round-trips through `getDefinition`.
- **KustoTable/Eventhouse TimeSeries bindings work end-to-end (live-confirmed)**: A `TimeSeries` binding with `sourceType: KustoTable` (Eventhouse `itemId` + `clusterUri` + `databaseName` + `timestampColumnName`) is accepted and round-trips.
- **Capacity + preview requirement**: Ontology items need a capacity with the Ontology / Digital Twin Builder preview enabled. Each `create`/`import`/`getDefinition`/`updateDefinition` is an LRO taking ~60-100s in practice — budget accordingly in tests (the e2e suite is `#[ignore] + #[serial]`).
- **Export is a lossy subset of import (verified in source)**: `ontology export` (`fabric_definition_to_model` → `serialize_to_rdf_xml`/`serialize_to_jsonld`) emits entity types, datatype properties, relationships, and the property annotations `ont:isIdentifier` / `ont:isTimeSeries` / `ont:isUntyped` / `ont:propertyType`. It does NOT emit entity inheritance (`baseEntityTypeId` → `rdfs:subClassOf`), entity Documents/Overviews/ResourceLinks, or data bindings/contextualizations — the `OwlClass` model only carries uri+label and the exporter never reads those parts. Import is the richer direction (it parses `rdfs:subClassOf` into `baseEntityTypeId` and generates Documents/ResourceLinks/bindings), so a Fabric→RDF→Fabric round-trip drops inheritance and metadata unless the original RDF (or the binding map's `baseEntityType`) resupplies them.

## Project Osmos Feasibility
- **Project Osmos read-only feasibility (November 2026):** owned-fixture workspace/lakehouse reads and capacity assignment were confirmed. A Power BI bearer exchanged for an MWC token using the upstream flow; the narrow cluster-authorization condition required retrying on the trusted home cluster observed in metadata. Returned workload-host routing then accepted a task collection GET with `mwctoken` authorization. All these reads/exchange succeeded with redirects disabled; no task contents, credentials or tenant routes were published. No task was created/messaged/run/cancelled/deleted. This does not establish a versioned Fabio lifecycle contract or autonomous execution eligibility.

## OneLake API Behaviors Discovered

- **Principal-access live acceptance is still blocked (November 2026):** the exact published `principalDataAccessRecords` route returned `EntityNotFound` on both an accessible existing lakehouse and a fresh test-owned lakehouse, while the corresponding `dataAccessRoles` list succeeded. Tables/Files and expanded-table probes did not establish endpoint availability. The specification lists no beta query parameter. Do not label this successful acceptance or invent a tenant-setting mapping from a 404; the actual rollout/eligibility cause remains unverified. The fresh fixture was deleted.

- **Effective principal access records preview (Nov 2026 spec):** `GET /workspaces/{workspaceId}/items/{itemId}/principalDataAccessRecords` returns paginated computed access for one principal with response `ETag`. Optional `principalId` defaults to the caller; Admin/Member can inspect any principal while Viewer/Contributor can inspect only themselves. `rootPath` accepts only `Tables` or `Files`; `expandTables=true` is valid only for the Tables root. Entries are discriminated by `type`: `Folder`; grouped `Table` with `rows:[{tablePath,rowsConstraint}]` and `columns:[{tablePath,columnConstraints}]`; or `ExpandedTable` with direct `rowsConstraint` and `columnConstraints`. Effects are `Permit|Deny`; returned column effects/actions are currently `Permit`/`Read`. Page size defaults to 500 and is capped at 1000. `If-Match` and `If-None-Match` require the quoted ETag value. Documented errors include `FolderPathNotFound`, `InputPathInvalid`, `PreconditionFailed`, and `InsufficientPermissions`.
- **Data-access-role tenant policy error (Nov 2026 spec):** create/update-all/delete role operations can return `DataAccessRoleChangeRestrictedByPolicy` when the tenant's Manage OneLake data access roles policy disallows the caller from changing roles on the item. This is a policy decision, not a transient workspace-role failure; fabio preserves the API error and adds a tenant-policy hint instead of encouraging retries.
- **Native Iceberg writes (November 2026, live):** catalog config advertised POST/DELETE and an exact workspace/item prefix. Native create allocated a format-v2 table with no snapshots or `XTABLE_METADATA` marker. Property commit/readback succeeded; an intentionally stale current-schema assertion returned a non-retriable conflict and did not add its property. DELETE acknowledgement was followed by catalog absence; physical file purge was not independently verified. A virtual Delta table's conversion marker triggered the native-only guard without mutation. The native fixture was deleted by the passing lifecycle test.
- **Additional metadata through an internal shortcut can fail before writes (November 2026):** an isolated OneLake-to-OneLake table shortcut's initial common metadata GET failed with a missing Iceberg metadata-directory/files message, while direct metadata access to its Delta source worked. No metadata POST was attempted through the shortcut. Treat documented shortcut-target semantics as conditional on backend resolution; inspect the source/shortcut read-only, not by manufacturing metadata files or toggling conversion. The CLI adds this teaching hint and a one-GET/no-repair e2e regression.
- **Additional column metadata identifier conflict (November 2026):** common table metadata GET can return `columnName` together with resolved `columnId`. Reposting that unchanged fails with `RequestBodyValidationFailed` (both identifiers specified), even for a table-description-only change. Preserve descriptions/tags but omit resolved IDs from the writable snapshot; compare readback after the same normalization. Fabio requires columnName-only caller input instead of silently choosing between possibly conflicting user-supplied identifiers. Description-only, tag-only and column-only writes succeeded on the isolated synthetic table; combined round-trip acceptance is tracked in the blog follow-up ledger.
- **Endpoint discovery (November 2026):** storage-authenticated `GET /api/v2/{workspaceId}/{itemId}/endpoints` succeeded live for both a Warehouse and a Lakehouse. The lakehouse returned three engines and two MCP connections, including hosted OneLake with a storage audience. Discovery was read-only; no returned service or skill was contacted. Public `platformType` and OneLake `type` need not match; retain returned engine data and route/auth metadata rather than constructing connection URLs.
- **Shortcut transformations (CSV→Delta only via REST; Parquet/JSON/Excel + AI are portal-only) — live-confirmed**: [Shortcut transformations](https://learn.microsoft.com/en-us/fabric/onelake/shortcuts/transformations) convert structured source files referenced by a shortcut into a queryable Delta table (Fabric Spark polls the source ~every 2 min and keeps it in sync). The docs describe a portal flow, but the shortcut **create** REST body accepts an optional top-level `transform` object — live-verified: `POST .../shortcuts` with `transform` returns 200/201 and echoes it back. **Only `csvToDelta` is in the public API** — the [Create Shortcut REST reference](https://learn.microsoft.com/en-us/rest/api/fabric/core/onelake-shortcuts/create-shortcut) defines exactly one transform (`CsvToDeltaTransform`); Parquet/JSON/Excel and the AI-powered transforms (summarization/translation/sentiment/PII/name-recognition) are portal-only (no REST surface). Exact shape (live-confirmed, a **type-discriminated flat object**, NOT keyed like `target`): `transform: {"type": "csvToDelta", "includeSubfolders": <bool, default false>, "properties": {"delimiter": <"," default; one of , ; \t | & space>, "useFirstRowAsHeader": <bool, default true>, "skipFilesWithErrors": <bool, default true>}}`. `fabio lakehouse create-shortcut` gained `--transform csvToDelta` + `--csv-delimiter`/`--csv-no-header`/`--csv-keep-error-files`/`--transform-include-subfolders`, plus a raw `--transform-json` escape hatch (future-proofs for new transform types). A portal-only type (`--transform parquet|json|excel|...`) is rejected client-side with a "not available via the REST API" hint. Pure `build_transformation`/`normalize_transform_type` in `src/commands/lakehouse/shortcuts.rs` are unit-tested; the create-echo + rejection paths are live-validated (`lakehouse_create_shortcut_with_csv_transform`, `lakehouse_create_shortcut_transform_parquet_rejected`). NOTE: `GET .../shortcuts/{path}/{name}` and the list endpoint do NOT project the `transform` field back (it only appears in the create response); create the shortcut under `Tables` for a table shortcut. Materialization is an async Fabric Spark job whose documented sources are EXTERNAL (ADLS/S3/…); a OneLake→OneLake transform is accepted by the API but did not materialize a Delta table in testing (the source of the shortcut for a transform is normally an external file folder).
- **OneLake Shortcuts (list + typed targets, live-confirmed against MS Fabric MCP)**: `GET /v1/workspaces/{ws}/items/{id}/shortcuts` lists shortcuts (paginated `value`/`continuationToken`, optional `?parentPath=` to scope under a folder) — `fabio lakehouse list-shortcuts`. The list can be flooded by **DW-managed shortcuts** (internal OneLake→OneLake references that Warehouse/SQL endpoints auto-create under `Tables/…`), so fabio hides them by default (heuristic: path is/starts-with `Tables` AND target is `oneLake`) and shows them with `--include-managed`, matching Microsoft's Fabric MCP server. Shortcut **create** (`POST .../shortcuts`) takes a `target` object keyed by a discriminator (NOT a `type` field — the `type` field is only present in GET responses and must NOT be sent). The nine discriminators and their exact bodies (from the MCP's `ShortcutModels.cs`, live-confirmed for OneLake): `oneLake` `{workspaceId,itemId,path,connectionId?}`; `adlsGen2`/`amazonS3`/`azureBlobStorage`/`googleCloudStorage` `{location,subpath?,connectionId}`; `s3Compatible` `{location,subpath?,connectionId,bucket}`; `dataverse` `{environmentDomain,deltaLakeFolder?,connectionId}`; `externalDataShare` `{connectionId}`; `oneDriveSharePoint` `{location,subpath?,connectionId,updateFabricItemSensitivity?}`. `fabio lakehouse create-shortcut` builds these from typed flags (validating required fields per type) and normalizes/validates `--target-type` (aliases + any case), with a raw `--target` JSON escape hatch, plus an optional `transform` (see the shortcut-transformations note above). Shortcut-cache reset is workspace-scoped (`POST /workspaces/{ws}/onelake/resetShortcutCache` = `fabio workspace reset-shortcut-cache`); there is no per-shortcut reset endpoint.

- Blob API copy (`x-ms-copy-source`): works for server-side file copy, async (202 with pending status)
- DFS rename (`x-ms-rename-source`): SUPPORTED within same item (returns 201). Works for files AND directories. Fails with 403 for cross-item/cross-workspace. Requires `x-ms-version: 2021-06-08` header.
- DFS recursive delete (`?recursive=true`): works for directories
- DFS listing with `directory` param on a table path shows virtual lakehouse structure (not real files)
- Root listing (no `directory` param): returns real paths prefixed with item ID
- Table files live at `Tables/{name}/_delta_log/` and `Tables/{name}/*.parquet`
- **DFS directory scoping — `list-files --path` was broken, now fixed (verified live)**: The OneLake DFS filesystem-list with the ITEM-IN-PATH shape (`/{ws}/{item}?resource=filesystem&recursive=true&directory=<subdir>`) does NOT scope `directory` to a subtree — with `directory=Files/data` it returned the ENTIRE lakehouse with a bogus `Files/data/` prefix on every path (including the root `Tables`/`Functions` dirs). So `lakehouse list-files --path <subdir>` (via `client::list_onelake_files`) ignored the filter. Fixed to the WORKSPACE-SCOPED shape (filesystem = workspace, `/{ws}?resource=filesystem&recursive=true&directory={item}/<subdir>`), which correctly scopes to the subtree — the same shape `list_onelake_dir` uses. Now `list-files --path Files/data` returns only `{item}/Files/data/...`; root (no `--path`) is `directory={item}` → the full `{item}/...` tree (unchanged). Live-verified before/after.
- **DFS upload Content-MD5**: Including `x-ms-content-md5` header on the flush call (Step 3) stores the MD5 as a file property. OneLake does NOT compute hashes server-side — the client must provide the hash. Without it, `Content-MD5` is absent from HEAD responses.
- **Content-MD5 preserved on DFS rename**: When `x-ms-content-md5` was set at upload time, DFS rename preserves both the `Content-MD5` property AND the `ETag`. OneLake treats files with stored MD5 as having "sealed" content — rename is a pure path operation.
- **Content-MD5 preserved on server-side blob copy**: The `Content-MD5` property (if set) is preserved when a file is copied via Blob API `x-ms-copy-source`, including cross-lakehouse/cross-workspace copies.
- **ETag format**: ETags in OneLake are .NET DateTime ticks (100-nanosecond intervals since 0001-01-01) encoded in hex (e.g., `"0x8DEC5A604A12DD4"`). They represent the last-modified timestamp, NOT a content hash.
- **ETag behavior on DFS rename**: Without `x-ms-content-md5` stored, DFS rename generates a new ETag (new modification timestamp). With `x-ms-content-md5` stored, the ETag is preserved (file treated as immutable content).
- **ETag preserved on server-side blob copy**: Blob API copy preserves the source file's ETag at the destination.
- **x-ms-content-crc64**: Always returns `AAAAAAAAAAA=` (all zeros) in HEAD responses. The field exists but OneLake does not compute CRC64 checksums.
- **Fabric-generated files lack content hashes**: Files written by Spark, data pipelines, and load-table operations (via Hadoop ABFS driver) do NOT include `x-ms-content-md5` on flush. These files have no Content-MD5 in HEAD responses and their ETags change on rename.
- **DFS listing fields**: Returns `name`, `contentLength`, `etag`, `lastModified`, `creationTime` (Windows FILETIME ticks), `owner`, `group`, `permissions`, `expiryTime`. Does NOT include Content-MD5 — requires per-file HEAD requests.
- **Notebook Jobs API**: `POST /workspaces/{ws}/items/{id}/jobs/instances?jobType=RunNotebook` returns 202 + Location header with job instance URL. Status endpoint returns `NotStarted`, `InProgress`, `Completed`, `Failed`, `Cancelled`. Cancel via `POST .../cancel`.
- **Spark cold start on small capacity**: First notebook run can take 2-5 minutes to transition from `NotStarted` to `InProgress` due to Spark session allocation.
- **OneLake Table API (Iceberg REST Catalog)**: Available at `https://onelake.table.fabric.microsoft.com/iceberg/v1/...`. Uses storage-scoped auth (`https://storage.azure.com/.default`). Standard Apache Iceberg REST Catalog v1 protocol.
- **Table API warehouse identifier**: `{workspaceId}/{itemId}` (both URI-encoded). Used in URL path segments and as `?warehouse=` query parameter.
- **Table API config response**: Returns `endpoints` array listing available operations (13 endpoints including CRUD for tables and namespaces), plus `overrides.prefix` matching the workspace/item path.
- **Table API namespaces**: Standard lakehouses expose a single `dbo` namespace. Multi-schema lakehouses may expose additional namespaces. Response: `{"namespaces": [["dbo"]], "next-page-token": null}`.
- **Table API namespace properties**: Each namespace has a `location` property pointing to the OneLake storage path (e.g., `{wsId}/{itemId}/Tables/dbo`).
- **Table API table listing**: Response: `{"identifiers": [{"name": "tableName", "namespace": ["dbo"]}], "next-page-token": null}`. Lists all Delta tables that OneLake exposes as Iceberg.
- **Table API table metadata**: Returns full Apache Iceberg `TableMetadata` (format-version 2): `schemas` (full column definitions with id/name/type/required), `partition-specs`, `sort-orders`, `snapshots` (with manifest lists), `properties` (compression codec, write paths), `metadata-location` (abfss:// path to metadata JSON).
- **Delta-to-Iceberg via UniForm/XTable**: Table properties include `XTABLE_METADATA` with `sourceTableFormat: "DELTA"`, confirming Delta tables are exposed as Iceberg via Microsoft's XTable (formerly OneTable) integration. The `iceberg-version` in snapshot summary shows `Apache Iceberg 1.10.1`.
- **Table API is read-only for now**: The config endpoint lists POST/DELETE endpoints in `endpoints` array, but write operations may not be available in all tenants (preview feature). Read operations (GET) work universally.
- **Table API env override**: `FABIO_ONELAKE_TABLE_ENDPOINT` overrides the base URL (for sovereign clouds or testing environments).
- **Table API HEAD for existence checks**: `HEAD /iceberg/v1/{prefix}/namespaces/{ns}` and `HEAD .../tables/{table}` return 204 (exists) or 404 (not found). No response body. Lightweight alternative to GET.
- **Table API credentials endpoint**: `GET /iceberg/v1/{prefix}/namespaces/{ns}/tables/{table}/credentials` returns vended storage credentials scoped to a specific table's location. Enables external tools (DuckDB, Polars) to read table data directly.
- **Table API snapshot summary fields**: Each snapshot's `summary` object contains: `operation` (append/overwrite/delete), `added-records`, `total-records`, `added-data-files`, `total-data-files`, `total-files-size`, `iceberg-version`. These enable client-side stats extraction without additional API calls.

## Data Agent API Behaviors Discovered
- **`update-datasource --description` was silently ignored — wrong field name (bug fixed)**: fabio's `update-datasource` sent the datasource description as `userDescription`, but the runtime `PATCH /workspaces/{ws}/dataAgents/{id}/staging/datasources/{dsId}` endpoint uses `description` (matching both `UpdateDataAgentDatasourceRequest` and `DataAgentDatasourceResponse` in the spec — `userDescription` appears NOWHERE in the dataAgent API spec). Like the catalog bug, the API SILENTLY IGNORES the unknown `userDescription` field, so `--description` did nothing. Live-proven via raw `rest call` PATCH: `{userDescription:"AAA"}` → not persisted (GET shows no description); `{description:"BBB"}` → GET shows `description:"BBB"`. Also confirmed `instructions` (not `dataSourceInstructions`) is the correct field for `--instructions` (both persist per the spec). Fixed `userDescription`→`description`; live-verified `update-datasource --description "FIXED-desc"` now persists (GET → `description:"FIXED-desc"`). NOTE the agent's STORED DEFINITION format (the `Files/Config/.../datasource.json` part) uses different field names (`userDescription`/`dataSourceInstructions`) — a separate schema layer from the runtime PATCH API; the e2e definition fixtures correctly keep those.
- **Datasource schema is fetched at `add-datasource` time — add it AFTER the source's tables are queryable, or the agent has no data (tutorial-reproduction finding)**: When adding a Lakehouse (or Warehouse/SQL) datasource, the agent fetches the source's schema immediately. If the lakehouse SQL analytics endpoint hasn't yet SYNCED newly-loaded Delta tables, the datasource is created with an EMPTY schema — the staging `elements` tree returns a single degenerate `Schemas` node with `hasSubElements: false` (and, in that empty state, a placeholder `{path, name, selected}` element shape instead of the normal `{id, isSelected, displayName, hasSubElements}`), so `select-tables --all-tables` finds nothing (`modified: 0`) and the PUBLISHED agent answers "the query tool was not found or unavailable" (it can even DESCRIBE tables it read from the `instructions` text while having none actually selected — a hallucination, not grounding). Fix: wait for the SQL endpoint to sync (a direct `lakehouse query "SELECT COUNT(*)…"` succeeding confirms readiness), or `remove-datasource` + re-`add-datasource`, THEN `select-tables` (now `modified: N`) + re-`publish`. Reproduced live end-to-end with the AdventureWorks tutorial: after re-adding the synced datasource, `data-agent query "how many rows in dimcustomer?"` returned the grounded `18,484` (matching the direct SQL). This is a TIMING property of the Fabric API, not a fabio bug.
- **Fewshot example-query flag accepts the source-language aliases**: `data-agent add-fewshot`/`update-fewshot` carry the example QUERY in the `--answer` flag (a fewshot is a question→query pair; a `--query` flag would collide with the global JMESPath `--query`). To match the uniform query-language convention, the flag has visible aliases `--sql`/`--kql`/`--dax`/`--gql` — use the one matching the datasource (SQL for lakehouse/warehouse, KQL for a KQL database, GQL for graph/ontology). Semantic-model datasources do NOT support fewshots (Fabric limitation).
- **Public staging management API (Jun 2026)**: The Fabric REST API now exposes 31 dedicated endpoints for data agent configuration management at `/workspaces/{ws}/dataAgents/{id}/staging/...`. This eliminates the need for the previous `getDefinition`/`updateDefinition` read-modify-write approach for management operations.
- **Two-stage model (staging/published)**: All configuration changes go to staging (draft). `POST .../staging/publish` promotes to production. `POST .../staging/reset` reverts staging to published state. Read commands accept `--stage staging|published` to inspect either state.
- **Staging Settings**: `GET/PATCH .../staging/settings` manages `aiInstructions` field. Published settings at `GET .../settings` (official, no longer V3-experimental).
- **Preview runtime toggle (Advanced NL2SQL for SQL sources) (live-confirmed)**: The runtime a data agent uses for its built-in NL2SQL/NL2KQL/NL2DAX tools is a nested boolean in staging settings: `experimental.enableExperimentalFeatures`. Absent `experimental`/empty object/flag absent = standard runtime (GA NL2SQL); `true` = preview runtime (Advanced NL2SQL, multi-step reasoning over the SAME SQL-source config — schema selection, data source instructions, example queries). It is toggled by `PATCH .../staging/settings` with `{"experimental": {"enableExperimentalFeatures": true|false}}` — `fabio data-agent update-config --enable-preview-runtime|--disable-preview-runtime`. **The flag is NESTED under `experimental`** — a top-level `{"enableExperimentalFeatures": true}` is silently accepted (200) but ignored (not persisted, not echoed). `GET .../staging/settings` echoes the `experimental` object back once set (a fresh agent's settings return only `{"aiInstructions": null}` — no `experimental` key). fabio does a read-modify-write on toggle so it preserves sibling keys the server owns under `experimental` (e.g. `mcpServers`); only the one flag flips. This mirrors the Fabric data agent Python SDK's `update_configuration(enable_preview_runtime=...)` (formerly `enable_preview_features`/`enable_experimental_features`) which writes the identical JSON key `experimental.enableExperimentalFeatures`. The runtime a *published* agent uses is fixed at publish time (republish to change it). `fabio data-agent get-config` surfaces it as a top-level `previewRuntime` boolean; `update-config` echoes the effective value back as `previewRuntime`. Runtime selection does NOT change which LLM the agent uses (model upgrades apply to both runtimes) and does NOT gate which data sources you can add.
 - **SQL sources (Lakehouse, Warehouse, SQL Database, Mirrored Database) are the `fabricItemType` values `Lakehouse`/`Warehouse`/`SQLDatabase`/`MirroredDatabase`**: all four are added with `add-datasource` and configured identically — schema selection via `select-tables` (Tables/Views/Functions via `--elements`), data source instructions via `update-datasource --instructions`, data source description via `update-datasource --description`, and example queries via the fewshots commands. Both NL2SQL (standard runtime) and Advanced NL2SQL (preview runtime) consume this same per-source config; no reconfiguration is needed to switch runtimes.
 - **NL2DAX over a Semantic Model works, but the source's TABLES are NOT auto-selected (live-validated)**: Adding a `SemanticModel` source (`add-datasource --artifact-type SemanticModel`) enables the agent's built-in NL2DAX tool, and querying a published agent grounded on it generates + executes real DAX. Live-verified end-to-end: a question like "count stores per region" produced a run step `analyze.database.nl2code` (`datasource_type: "SemanticModel"`) emitting `EVALUATE SUMMARIZECOLUMNS('DimStore'[Region], "Store Count", COUNTROWS('DimStore')) ORDER BY 'DimStore'[Region]`, executed via `analyze.database.execute`, returning the real per-region counts. **CRITICAL gotcha**: `add-datasource` auto-selects the semantic model's COLUMNS but leaves each TABLE `"selected": false`. With no selected table the agent has no schema in scope and **HALLUCINATES** a plausible-but-fake answer (observed: it invented US retail stores instead of the model's real EU data) — it does NOT do NL2DAX. You MUST `select-tables --datasource <modelId> --tables <TableName>` (then re-`publish`, since published config is a snapshot) for the agent to generate DAX. `list-elements --datasource <modelId>` shows `type:"Table"`/`"Column"` with `selected` state. Validated by `dataagent_semantic_model_nl2dax_lifecycle` (gated on `FABIO_TEST_SEMANTIC_MODEL`, a model WITH data). Same select-tables requirement likely applies to all sources, but is most impactful for semantic models (bare columns aren't enough).
 - **NL2KQL over a KQL database works; `select-tables` was BROKEN for KQL sources (bug fixed + live-validated)**: Adding a `KQLDatabase` source (`add-datasource --artifact-type KQLDatabase`) enables the agent's NL2KQL tool. Live-verified end-to-end: "total Amount per Region" produced a run step `analyze.database.nl2code` emitting `Sales | summarize TotalAmount=sum(Amount) by Region`, executed (`analyze.database.execute` / `trace.analyze_kusto_database`), returning the real per-region totals. **Bug found & fixed**: a KQL database's staging elements are NOT flat — the tables are nested under grouping containers whose `type` is `"Tables"` (and siblings `"Functions"`/`"Shortcuts"`/`"MaterializedViews"`), unlike Lakehouse/Warehouse (`"Schema"`) or SemanticModel (flat). `select-tables` only drilled into `"Schema"`/`"Schemas"` containers, so `--tables Sales` returned "No matching elements found" and the table stayed unselected → the agent hallucinated. Fixed by recognizing the KQL grouping containers in `is_grouping_container` (`select_tables`) AND by walking the element tree breadth-first through EVERY container level (not just one) to reach the nested `Table` leaves — see the multi-level select-tables fix below. Unit-tested (`is_grouping_container_recognizes_schema_and_kql_containers`) + self-seeding live e2e `dataagent_kql_database_nl2kql_lifecycle` (creates an eventhouse + KQL DB + table, runs the full NL2KQL flow). **NL2 language matrix (all live-validated now)**: NL2SQL (`Lakehouse`/`Warehouse`/`SQLDatabase`/`MirroredDatabase`), NL2KQL (`KQLDatabase`), NL2DAX (`SemanticModel`); the source `fabricItemType` picks the language and the agent generates the query (`analyze.database.nl2code`). Graph sources (`Ontology`/`GraphModel`) ground via Fabric IQ, not NL2SQL/KQL/DAX.
  - **NL2SQL over a Lakehouse: `add-datasource` discriminator is source-specific — Lakehouse needs `LakehouseTables`, NOT `FabricItem` (bug fixed + live-validated)**: This CORRECTS the earlier "IDENTICAL FabricItem body for every source" claim. The datasource API's `type` discriminator is source-specific: a **Lakehouse** MUST be sent as `{type:"LakehouseTables", lakehouseReference:{itemId,workspaceId}}` — sending it as a `FabricItem` (fabio's old behavior for ALL sources) fails schema discovery with `BadRequest: Failed to fetch schema for the data source`, because a Lakehouse *item* is not itself the SQL database (its tables live on a separate auto-provisioned SQL analytics endpoint). Every OTHER source — `Warehouse`, `SQLDatabase`, `MirroredDatabase`, `KQLDatabase`, `SemanticModel`, `GraphModel`, `Ontology` — is correctly `{type:"FabricItem", itemReference:{itemId,workspaceId}, fabricItemType:<Type>}` (the item IS the queryable surface). Fixed in `build_add_datasource_body` (`src/commands/dataagent/datasources.rs`, unit-tested: `build_add_datasource_body_uses_lakehousetables_for_lakehouse`, `..._uses_fabricitem_for_non_lakehouse`). A `LakehouseTables` datasource's response reports `fabricItemType: null`, `type: 1`, and a populated `lakehouseReference` (so success is asserted via `status: datasource_added`, not `fabricItemType`). Live-validated end-to-end (`dataagent_lakehouse_nl2sql_lifecycle`, gated on `FABIO_TEST_LOADED_LAKEHOUSE`): add-datasource → `select-tables --all-tables` (modified:3) → publish → query "how many rows in factsales" → grounded "6 rows". All four NL2SQL sources share ONE parameterized e2e (`run_nl2sql_source_lifecycle` + wrappers `dataagent_{lakehouse,warehouse,sql_database,mirrored_database}_nl2sql_lifecycle`, each gated on `FABIO_TEST_LOADED_{LAKEHOUSE,WAREHOUSE,SQLDATABASE,MIRRORED_DATABASE}`): **Lakehouse, Warehouse, and SQLDatabase are all live-validated end-to-end** (Warehouse grounded per-Region totals; SQLDatabase grounded Products). Two provisioning caveats: a freshly-created Warehouse's schema-discovery LRO is timing-sensitive (~60-180 s), so the fixture must be a pre-provisioned warehouse; and **MirroredDatabase could not be live-validated — the test tenant has zero mirrored databases** (one requires an external mirror source — Snowflake/Cosmos/Azure SQL — actively replicating), so its wrapper skips (its `FabricItem` body is byte-identical to the validated Warehouse/SQLDatabase, differing only by the `fabricItemType` string, and is covered by the unit test). **Update (Aug 2026) — an OPEN (GenericMirror/push) mirror does NOT satisfy this case (live-proven, isolation-tested)**: with the open-mirroring reproduction (`mirrored-database create --open-mirroring` → push a `<20-digit>.parquet` + `_metadata.json` to `Files/LandingZone/<Table>/` → `start` → replicate) we CAN now stand up a POPULATED `MirroredDatabase` via PURE fabio (no external source), and it is fully functional — `mirrored-database status` → `Running`, `table-status` → `Replicating`/processedRows, SQL endpoint `provisioningStatus: Success`, `warehouse query --id <mirroredDb>` returns the rows, and `INFORMATION_SCHEMA.COLUMNS` lists the exact table schema to the caller's identity. BUT the data-agent NL2SQL `add-datasource --artifact-type MirroredDatabase` STILL fails `BadRequest: Failed to fetch schema for the data source` DETERMINISTICALLY for an open mirror (retried over minutes, mirror settled to `Running`, using the working az Fabric token). **Isolation-proven mirror-specific, NOT a token/OBO issue and NOT fabio**: a `Warehouse` datasource added to the SAME data agent in the SAME session with the SAME az token SUCCEEDS, and the mirror's `INFORMATION_SCHEMA` is fully readable by the caller — so the data-agent server's on-behalf-of schema fetch simply does not support OPEN/push mirrors. Conclusion: the `dataagent_mirrored_database_nl2sql_lifecycle` fixture (`FABIO_TEST_LOADED_MIRRORED_DATABASE`) genuinely requires a **connection-based** mirror (Snowflake/CosmosDB/Azure SQL), which an open mirror cannot substitute for. fabio's `warehouse query`-of-a-mirror fix (resolving the mirror's SQL endpoint) is unrelated to this — the data agent does its own server-side fetch.
  - **`select-tables` drills ONLY one level → misses schema-nested tables (bug fixed + live-validated)**: A Lakehouse/Warehouse SQL source nests its tables THREE containers deep — `Schemas` (container) → `Schema` e.g. `dbo` (container) → `Tables` (container) → `factsales` (`Table` leaf). fabio's `select-tables` drilled only ONE level, so it reached `Schema:dbo` (still a container) and stopped — `--tables factsales` returned "No matching elements found" and NL2SQL had no table in scope (the agent hallucinated). Fixed by rewriting the drill as a breadth-first walk (`VecDeque` worklist, `MAX_DEPTH` guard) that expands EVERY container level until the selectable leaves are reached. This also improves `--all-tables`/`--all-elements` (now selects leaves at any depth). Live-verified: `select-tables --all-tables` on OntoCompareLH selected all 3 dbo tables (`modified:3`).
  - **Data-agent SQL-source schema fetch is on-behalf-of the caller's token — some public-client tokens are rejected (auth gap, NOT a fabio code bug)**: When `add-datasource` targets a SQL-endpoint-backed source (Lakehouse/Warehouse/SQLDatabase/MirroredDatabase), the data-agent SERVICE fetches the source's SQL schema *on-behalf-of (OBO) the caller's Fabric token*. This exchange succeeds for an **Azure-CLI-issued** Fabric token but was deterministically rejected for the former Fabio public-client registration, returning `BadRequest: Failed to fetch schema for the data source`. Customer-owned public clients can hit the same service-side trust/pre-authorization gap. It does NOT affect non-SQL sources. **Workaround for NL2SQL today**: use the default Azure CLI path (`az login`, then plain `fabio auth login`).
 - **NL2GQL (graph sources): generation WORKS; the data-agent's own GQL execution currently fails server-side (live-validated, NOT a Fabric IQ issue)**: Adding a `GraphModel` source enables the agent's NL2GQL tool. Live-verified on a portal-LOADED graph: the source adds cleanly (`fabricItemType: GraphModel`), its **node types AUTO-select** (`selected: true` — unlike SQL/semantic-model tables which start unselected), and a query routes to `trace.analyze_graph`, which **translates NL into valid GQL** — e.g. "list DimStore StoreName values" produced `MATCH (node_DimStore:\`DimStore\`) RETURN node_DimStore.\`StoreName\` AS \`StoreName\``. So NL2GQL GENERATION is real and works (validated by `dataagent_graph_model_nl2gql_generation_lifecycle`, gated on `FABIO_TEST_LOADED_GRAPH_ID`). The current blocker is the data agent's server-side GQL EXECUTION: it reports `Failed to execute GQL: Unable to process the request`, even though the SAME generated query executes perfectly via fabio's direct `graph-model execute-query` (`executeQuery?preview=true`, status `00000`, returns the store names). This is a server-side data-agent execution gap, NOT Fabric IQ and NOT fabio (a corrected earlier note that wrongly attributed it to Fabric IQ; the earlier `UnableToGenerateGQL` was a prompt-specific generation miss, not a provisioning gate). Node-type scoping uses `select-tables --elements`.
- **Staging Datasources**: Full CRUD at `.../staging/datasources`. `POST` is LRO (triggers async schema discovery, 1-5 minutes). `PATCH` updates `instructions`/`description`. Datasource types: `FabricItem` (generic + `fabricItemType`) or `LakehouseTables`.
- **Supported fabricItemType values**: `Report`, `SemanticModel`, `Lakehouse`, `KQLDatabase`, `Warehouse`, `MirroredDatabase`, `MirroredAzureDatabricksCatalog`, `GraphModel`, `SQLDatabase`, `Ontology`.
- **Staging Elements**: `GET .../staging/datasources/{dsId}/elements` returns schema tree level-by-level via `?rootId=` parameter. `PATCH ...?id={elemId}` updates `isSelected`/`description`. `DELETE ...?id={elemId}` removes stale elements.
- **Element types**: `Root`, `Files`, `Directory`, `Schemas`, `Tables`, `Views`, `Functions`, `Schema`, `Table`, `ExternalTable`, `MaterializedView`, `View`, `Column`, `Measure`, `Function`, `NodeType`, `EdgeType`, `Entity`.
- **Element states**: `Available`, `NotAvailable`, `AccessDenied`, `AccessDeniedOap`, `DatasourceNotFound`, `SchemaUnavailable`.
- **Element index states**: `Indexed`, `Indexing`, `NotIndexed`.
- **Staging Fewshots**: Full CRUD at `.../staging/datasources/{dsId}/fewshots`. `POST .../fewshots/deleteAll` for bulk clear. Server-side validation returns `validationStatus` (`Validating`, `Valid`, `Invalid` + `reason`). NOT supported for SemanticModel/Ontology datasources.
- **Datasource creation is LRO**: `POST .../staging/datasources` returns 202 and triggers async schema discovery. Can take 1-5 minutes on cold lakehouses. Use `--lro-timeout 300` for reliable completion.
- **Published URL resolution**: `GET /workspaces/{ws}/dataAgents/{id}/settings` is the published-state probe (200 vs 404) but in practice does NOT return a `publishedUrl` field, nor does `properties.publishedUrl` on the item GET. fabio therefore constructs the canonical consumption URL as a fallback (see "Constructed published consumption URL" below).
- **Query protocol**: OpenAI Assistants API at the published URL (`{publishedUrl}/assistants`, `/threads`, `/messages`, `/runs`). Uses `?api-version=2024-05-01-preview`. Standard Fabric bearer token for auth.
- **M365 Copilot Agent Store publishing**: NOT available via public REST API. Only accessible through Fabric portal or `fabric-data-agent-sdk` Python package (internal workload endpoint).
- **Datasource ID resolution**: The staging API uses its own UUID for datasources. fabio resolves by matching `displayName`, datasource `id`, or `itemReference.itemId` (artifact ID) — all three work as `--datasource` input.
- **Schema discovery is asynchronous**: After `add-datasource`, schema elements may be empty for 1-5 minutes. The `list-elements` command will show elements once indexing completes (`indexState: "Indexed"`).
- **New scopes**: `DataAgent.Read.All` and `DataAgent.ReadWrite.All` (in addition to generic `Item.*` scopes).
- **Max 5 datasources per agent**: Official limit.
- **Max 100 fewshot examples per datasource**: Official limit.
- **Response cap**: Agent responses are capped at 25 rows and 25 columns maximum.
- **add-datasource server response is PascalCase; fabio normalizes it (live-confirmed)**: The staging `POST .../datasources` response object uses PascalCase keys (`FabricItemType`, `Id`, `DisplayName`, `ItemReference`) — unlike the camelCase `fabricItemType` used in the REQUEST body, the `list-datasources` response, and fabio's empty-LRO fallback. Because the shape otherwise depended on LRO timing (empty 202 → fabio's camelCase fallback; populated body → server's PascalCase), fabio now recursively lower-cases the first letter of every key (`camel_case_keys`) so the output contract is stable: agents always read `data.fabricItemType`.
 - **Ontology as a data-agent datasource (live-confirmed)**: `add-datasource --artifact-type Ontology` grounds an agent on an ontology; `select-tables --all-elements` (or `--elements`) selects its entity/relationship elements. Fewshots are NOT supported for Ontology (or SemanticModel) datasources.
 - **MCP endpoint is the canonical runtime/consumption surface (SDK-documented)**: A *published* data agent is consumed through its Model Context Protocol endpoint — `{fabricBase}/mcp/workspaces/{ws}/dataagents/{id}/agent` (note lowercase `dataagents`). External MCP clients (Claude, Copilot Studio, Azure AI Foundry, custom tools) connect there to ask questions. `fabio data-agent mcp-url` constructs this URL deterministically (honoring `FABIO_FABRIC_API_ENDPOINT`) and reports published state. The URL is distinct from the older OpenAI-Assistants endpoint (`.../aiassistant/openai`) still used by `data-agent query`.
 - **Reliable published-state detection (live-confirmed)**: The published-stage settings endpoint `GET /workspaces/{ws}/dataAgents/{id}/settings` returns `200` for a published agent and `404 DataAgentNotPublished` for a draft one. This status is the reliable "is published" signal — the response body does NOT contain a `publishedUrl` field (an earlier assumption), so detection must be by request success, not by field presence. `data-agent mcp-url` uses this and emits `published: false` + a publish hint when the agent is still a draft. The MCP endpoint only works after publishing.
 - **Constructed published consumption URL (live-confirmed)**: Because `GET .../settings` returns NO `publishedUrl` (verified: a published agent's settings body is just `{"aiInstructions": ...}`), fabio constructs the canonical OpenAI-Assistants consumption URL `{fabricBase}/workspaces/{ws}/dataagents/{id}/aiassistant/openai` (note the lowercase `dataagents`) as a last resort in `get_published_url`. This URL — on `api.fabric.microsoft.com`, NOT the SDK's internal workload host — serves the full Assistants API (`/assistants`, `/threads`, `/messages`, `/runs`, `/files`) for a *published* agent and was live-confirmed to answer queries. Previously `query` errored ("Published URL not found") unless the user passed `--published-url` manually; now `query`/`evaluate` work with just `--workspace`/`--id`. If the agent is not actually published, the first Assistants call 404s and `enrich_query_error` surfaces a publish hint.
 - **Multi-turn conversations via thread reuse (live-confirmed)**: The Assistants `thread` persists across calls. `data-agent query` now always returns the `threadId`; `--keep-thread` skips the best-effort thread deletion so the id can be reused, and `--thread-id <id>` posts the next message to that existing thread instead of creating a new one. Live-confirmed that a second, separate `fabio` invocation on the same thread recalls prior context (it correctly answered "7" to "what number did I ask you to remember?"). fabio only deletes a thread it created and only when `--keep-thread` was not set — a caller-supplied `--thread-id` is never deleted.
 - **Answer-attached files via the OpenAI files API (endpoint on the published base)**: When an answer attaches generated files, the file IDs appear in the assistant message under text-content `annotations` (type `file_path`/`file_citation`, `.file_id`), `image_file` content items (`.file_id`), and/or message-level `attachments` (`.file_id`). `data-agent query --download-files <dir>` extracts these, then downloads each via `GET {base}/files/{id}/content?api-version=2024-05-01-preview` (filename resolved best-effort from `GET {base}/files/{id}` `filename`, sanitized to a safe basename), writing them to `<dir>` and adding a `files` array to the output. Plumbing is live-validated (empty `files` array when no file is generated); the download path mirrors the SDK's `client.files.content(file_id)`.
  - **Query stage is production-only via the public API**: Only a *published* agent is reachable through the public `aiassistant/openai` endpoint. `data-agent query`/`evaluate` accept `--stage production|published` (default `production`); `--stage sandbox|staging` (draft) now fails fast with `INVALID_INPUT` + a publish-first hint (previously the flag was a silent no-op that queried production regardless). Querying the true draft/sandbox stage requires the SDK's internal workload host (`x-ms-ai-aiskill-stage: sandbox`), which has no public endpoint.
  - **Visual/chart responses ARE reachable via the run steps (`data-agent query --visuals`) — the docs' "portal-only" is only about the RENDERED image, not the spec (live-confirmed)**: The [data-agent visuals](https://learn.microsoft.com/en-us/fabric/data-science/data-agent-visuals) feature docs say visuals are "currently only supported in the data agent experience in Fabric and not in other clients like SDK, M365 Copilot, Teams, or Foundry". That is true for the RENDERED chart image and for the `report_specs_*.json` file the answer references — that file id (a `file_path` annotation on the assistant message) is a dangling reference: `GET {published}/files/{id}[/content]` returns `404 EntityNotFound` for it on the published Assistants base (every api-version tried: 2024-05-01/2024-07-01/2025-01-01-preview), so `--download-files` cannot fetch it (records `download failed with HTTP 404`). **HOWEVER**, the COMPLETE chart specification is reachable another way: when the agent decides to chart, it invokes an internal function tool named `*.VisualizeDataset` (both a `trace.VisualizeDataset` mirror AND the canonical `AIFunction.VisualizeDataset`), whose JSON-encoded `arguments` carry the entire spec — `chart_type` (one of the supported set: line/multi-line/column/multi-column/stacked-column/pie/scatter/area/stacked-area `_chart`), `title`, `x_column`, `y_columns[]`, `x_axis_title`, `y_axis_title`, `sort_by`, `sort_order`, AND the aggregated data as `inline_csv_data`. That tool call IS exposed by the run-steps endpoint (`GET {base}/threads/{tid}/runs/{rid}/steps`), which fabio already reads for `--show-steps`. `data-agent query --visuals` fetches the steps, extracts every `VisualizeDataset` call, de-duplicates the trace/canonical pair by content, attaches the referenced `reportSpecFile` name (parsed from the tool `output` text), and emits a `visuals[]` array of chart specs — so a client CAN reconstruct the chart (or hand the spec to a renderer) without the portal. The tool `output` itself confirms the intent: *"The file contains the JSON specifications for the requested visualization. Client will be able to render UI from this specification."* Live-validated end-to-end against a published Lakehouse-grounded agent: a bar-chart prompt → `chart_type: column_chart` + inline CSV; a trend prompt → `chart_type: line_chart` + `sort_by`/`sort_order`; a text-only prompt → empty `visuals[]`. Pure `extract_visuals`/`parse_report_spec_filename` in `src/commands/dataagent/query.rs` are unit-tested against the captured step shape; the full publish→query→extract loop is `dataagent_query_visuals_lifecycle` (gated on `FABIO_TEST_LOADED_LAKEHOUSE` + `az`). NOTE the run-steps shape fabio extracts from is the SIMPLIFIED one `retrieve_run_steps` produces (a flat array of `{type, name, arguments, output}` tool calls), not the raw OpenAI `{data:[{step_details:{tool_calls:[{function:{…}}]}}]}`.
 - **`data-agent evaluate` is a batch primitive, not a judge**: Runs a questions file (JSON array of strings or `{question,expected}` objects, or CSV/TSV with a `question` column and optional `expected`) against the published agent — each question on its own throwaway thread, `--repeats N` times — and emits the answers (`--show-steps` adds run steps). It deliberately does NOT perform semantic/LLM grading by default; when a question carries `expected`, it adds only a NAIVE case/whitespace-insensitive `match.exact`/`match.contains` signal, leaving real judgment to the calling agent. Fails only if EVERY run errors; otherwise returns partial results with `failedRuns > 0`. **Optional LLM grading**: pass `--llm-endpoint`/`--llm-key`/`--llm-model` (or `FABIO_LLM_*`) to grade each answer with a judge model — each answer then carries a `grade` (`{correct,score,rationale}`) and the summary adds `gradedRuns`/`passedRuns`/`passRate`. Grading is non-fatal: a judge error (e.g. Azure content-filter 400) is recorded as a per-answer `grade.error`.
 - **Responses API and M365 publishing are NOT on the public API (live 404 evidence)**: The SDK's data-plane OpenAI *Responses* client and its M365 Copilot Agent Store publishing both target the internal Fabric **workload host** (discovered via `synapse.ml.fabric.service_discovery` inside a notebook), not `api.fabric.microsoft.com`. Verified live against a published agent: `POST {published}/aiassistant/openai/responses` → `404 EntityNotFound` (the public endpoint serves the Assistants API — `/assistants`,`/threads`,`/runs` — but not `/responses`), and every candidate public path for the M365 package (`.../metaosapppackage`, `.../staging/publishToM365`, `.../publishToM365`, `.../staging/m365`) → `404 EntityNotFound`. Both are therefore unimplementable from an external CLI. `data-agent publish --to-m365` reports `m365Status: "unsupported"` with a message pointing to the portal or the notebook SDK; Responses adds nothing over fabio's existing thread-based multi-turn `query`.
 - **External LLM judge for agent-quality features (`validate-fewshots`, `evaluate --llm-*`)**: Fabio hosts no model — the caller supplies one via `--llm-endpoint`/`--llm-key`/`--llm-model` (env `FABIO_LLM_ENDPOINT`/`FABIO_LLM_KEY`/`FABIO_LLM_MODEL`; `--llm-api-version` / `FABIO_LLM_API_VERSION` defaults to `2024-10-21`). Flavor auto-detects from the endpoint host: a `*.azure.com` host → **Azure OpenAI** (`{endpoint}/openai/deployments/{model}/chat/completions?api-version=…` with the `api-key` header; `--llm-model` is the *deployment* name, not the base model), anything else → **OpenAI-compatible** (`{endpoint}/chat/completions` with `Authorization: Bearer`, model in the body). Live-validated against an Azure AI Foundry resource (`*.cognitiveservices.azure.com`, `gpt-5-mini` deployment, `api-version=2024-10-21`). NOTE: Azure OpenAI's content-management policy can 400-reject even benign grading/validation prompts (`code: content_filter`) — fabio treats this as a non-fatal per-item error rather than aborting.
 - **`validate-fewshots` supported/unsupported sources**: Reads the few-shots of a data source (`--stage staging|published`) and reviews them with the judge. Few-shots exist only for datasource types that support them (Lakehouse/Warehouse/SQL/KQL/Mirrored — NOT SemanticModel/Ontology), so validate-fewshots is only meaningful for those. It is read-only (never mutates the agent).


## Semantic Model API Behaviors Discovered
- **Source protocol declarations are not just a writer-version check (Nov 2026):** the owned live lakehouse fixture exposed reader-v3/writer-v7 with deletion-vector reader declarations plus writer-only features. Direct Lake documents applying deletion vectors during transcoding. Source preflight recognizes the explicit declaration/descriptor metadata profile without reading vector files or evaluating row masks; unsupported reader features remain unknown. Column-mapping profiles separately require consistent metadata IDs/physical names. Treating every writer-v7 table as reader-incompatible (or treating all reader-v3 features as implemented) would both be wrong; use Delta's separate reader/writer requirements.
- **Source checks gate both creation paths, verified live (Nov 2026):** standalone source inspection and `--check-source` native creation passed over an isolated schema-enabled Delta fixture; checked generation preserved the explicitly selected OneLake storage mode and passed exact-refresh/schema/data readiness. Source reads stayed metadata-only, every gate ran before model creation, and the owned reports/models/source/workspace were cleaned up. No runtime/pool policy, grants, source schema or Delta protocol was changed to obtain this coverage.
- **Refresh acknowledgement Location uses a regional service origin (Nov 2026):** a request to the public Power BI API returned an HTTPS `*.analysis.windows.net` Location with the canonical `/v1.0/myorg/groups/{workspace}/datasets/{model}/refreshes/{request}` path. Its request segment agreed with `x-ms-request-id`. A strict public-origin-only check therefore loses legitimate receipt correlation. Fabio recognizes this one observed trusted regional alias on port 443, still validates the entire exact workspace/model route and UUID, rejects conflicting/unsafe metadata, and never follows the URL. A transport trace without a validated Location remains insufficient operation identity.
- **Receipt identity verified through native and generated BI lifecycles (Nov 2026):** an isolated native model refresh exposed a verified receipt UUID that matched history and an exact detail read. A second explicitly generated OneLake model over the same owned Delta source exposed the same framing receipt shape, retained its chosen storage mode, and passed bounded exact-request/schema/data readiness. Each intended framing request was submitted once, SQL-schema warmup used only dry-run generation plans, and test-owned reports/models/source/workspace cleanup completed. Acknowledgement/correlation still does not by itself establish completion.
- **Read-only BI readiness verified live (Nov 2026):** an isolated schema-enabled Delta/native-model/empty-bound-report lifecycle passed schema visibility, opt-in table counts, exact newly correlated refresh detail, and Power BI dataset-binding checks under `--readonly`. An empty DAX filter result contained a valid empty `rows` array and returned an empty list; malformed/missing/error-bearing envelopes remain failures. Test-owned report/model/source/workspace cleanup completed. The report GET exposed the dataset reference without `getDefinition`; this proves binding, not rendering. If refresh submission exposes no request identity, baseline/new-history correlation remains necessary; readiness never guesses a latest refresh or resubmits work.
- **Direct Lake on OneLake vs on SQL — the ONLY TMDL differences (live-verified, Power BI GA March 2026)**: `semantic-model generate --storage-mode onelake` produces a **Direct Lake on OneLake** model instead of the default **Direct Lake on SQL**. The two definitions are byte-identical EXCEPT (1) `definition/expressions.tmdl` — SQL mode emits `DatabaseQuery = Sql.Database("<server>","<sqlEndpointId>")`; OneLake mode emits `DatabaseQuery = AzureStorage.DataLake("https://onelake.dfs.fabric.microsoft.com/<workspaceId>/<itemId>")` (the lakehouse/warehouse item ROOT — NOT `/Tables`, NOT the SQL-endpoint GUID) — and (2) the per-table `directLake` entity partition: OneLake mode DROPS the `schemaName:` line for a **schema-less lakehouse** while keeping `entityName:` + `expressionSource: DatabaseQuery`; SQL mode always keeps `schemaName`. This exactly matches Fabric's documented DL-on-SQL→DL-on-OneLake TMDL-view migration (`fabric/fundamentals/direct-lake-power-bi-desktop`: "Change `Sql.Database(...)` to `AzureStorage.DataLake(...)`; if the source is a Lakehouse without schemas, remove all `schemaName` references"). Schema-enablement is read from the lakehouse GET: `properties.defaultSchema` present/non-empty ⇒ schema-enabled (keep `schemaName`); absent ⇒ schema-less (drop it). A **warehouse** is always schema-enabled (keeps `schemaName: dbo`). `compatibilityLevel` stays 1604 and `model.tmdl` (`defaultMode: directLake`) is unchanged — the framing `Full` refresh and DAX-query path are identical. **Live-verified end-to-end against the tenant**: (a) schema-less lakehouse `BiLake` (table `Sales`) → definition confirmed `AzureStorage.DataLake(".../<ws>/<lakehouseId>")`, partition had `entityName: Sales` + `expressionSource: DatabaseQuery` and **NO** `schemaName`, `EVALUATE ROW("rows", COUNTROWS('Sales'), "total", SUM('Sales'[Amount]))` returned `{rows:4, total:580}`; (b) warehouse `fabio_nl2sql_wh_fixture` (table `Orders`) → partition KEPT `schemaName: dbo`, query returned 3 rows. Both models framed on create (`framed:true`) and were queryable without extra config. The `storageMode` field in `generate`'s output/dry-run is now `directLakeOnSql`/`directLakeOnOneLake` (was the flat `directLake`). Prefer OneLake (OneLake security, more modeling features, faster queries, multiple sources); use SQL only for SQL-endpoint security rules or DirectQuery fallback.
- **Remote Power BI MCP server (`{fabricBase}/mcp/powerbi`) — fabio as an MCP client for Copilot-powered tools**: The remote Power BI MCP server (streamable HTTP, Entra OAuth, `serverInfo: PowerBIMCPServer v1.0.0`) is NOT a REST API — it is consumed over MCP. A live `initialize` + `tools/list` (with the standard Fabric bearer token) returns FOUR tools: **`ExecuteQuery`** `{artifactId, daxQueries[], maxRows?}` (duplicates fabio's `semantic-model query --dax`), **`GenerateQuery`** `{artifactId, userInput, schemaSelection?, chatHistory?, valueSearchResults?}` (Copilot NL→DAX — returns `{daxQuery, semanticModel}`), **`GetSemanticModelSchema`** `{artifactId}` (serialized schema + author custom instructions + AI-optimized metadata), **`GetReportMetadata`** `{reportObjectId}` (synthesized report schema: `{Workspace, SemanticModel, ReportMetadata:{Pages:[{Title,Visuals:[{Projections,Sort}]}]}, PromptInstructions}`). `artifactId` is the model OR report GUID (global; no workspace param). **Response shape gotcha**: each tool returns MULTIPLE MCP text content blocks (e.g. `GetSemanticModelSchema` → a `{schema,semanticModel}` block AND a separate `{artifact_citation}` block); concatenating them and parsing as one JSON fails with serde "Extra data" — parse each block and merge the objects (fabio's `powerbi_mcp::tool_text_as_json`). **Prerequisite**: the tenant setting `PowerBIMCP` ("Users can use the Power BI Model Context Protocol server endpoint (preview)") must be enabled; `GenerateQuery` additionally needs a Copilot license (the org's Copilot capacity). Live-validated end-to-end: `GenerateQuery("total revenue by region")` on `RetailSalesModel` produced a clean `DEFINE MEASURE … EVALUATE SUMMARIZECOLUMNS('dimstore'[Region], "Total Revenue", [Total Revenue]) ORDER BY …`; executing a generated query against a STALE Direct Lake model surfaces `DatasetExecuteQueriesError … relationship … does not hold any data because it needs to be recalculated` (a model-refresh state issue, correctly surfaced by fabio's `--execute`), while a framed model returned real rows (France 309.83 / Germany 879.47 / USA 1089.44). fabio wraps the 3 non-redundant tools as `semantic-model generate-dax`/`copilot-schema` and `report copilot-metadata`.
- **Power BI MCP feature-disabled signature (`FeatureNotAvailable` at initialize)**: When the `PowerBIMCP` tenant setting is OFF, the MCP `initialize` handshake returns **HTTP 403** with the JSON-RPC error `{"code":-32003,"message":"The feature is not available","data":{"errorCode":"FeatureNotAvailable"}}` — i.e. the failure is at CONNECT, before any tool call. (A model/report *permission* problem, by contrast, surfaces later at `call_tool`.) This is one instance of a GENERAL pattern: a disabled tenant setting yields an opaque `403 FeatureNotAvailable`. fabio handles it GENERICALLY via `commands::tenant_gate::enrich` (wired into `commands::execute`) — a marker-based `is_feature_disabled` check turns it into a teaching `FORBIDDEN` (`hintType: semantic_correction`) that names the setting (from a command→setting registry), gives an admin-aware enable command (probing `GET /admin/tenantsettings`), and appends feature-specific fallbacks. The PowerBI-specific mapping that used to live in `powerbi_mcp.rs` was REMOVED in favor of this generic path (DRY). Live-verified across two settings: disabling `PowerBIMCP` (subcommand-mapped: `semantic-model generate-dax`) AND `ArtifactDatabricksStoragePreview` (group-mapped: `azure-databricks-storage create`) each yields the precise named-setting admin-aware error; a normal `NOT_FOUND` is NOT tenant-enriched; re-enabling restores the happy path.
- **Calculated columns are NOT supported on Direct Lake tables (platform restriction, not a fabio bug)**: `semantic-model add-calculated-column` on a table in a **Direct Lake** model is rejected server-side by `updateDefinition` with `Dataset_Import_FailedToImportDataset: … Standard expression context may not be used for calculated columns in Direct Lake tables, set for column '<name>' in table '<table>'`. This is a Fabric/AS Direct Lake limitation (a Direct Lake table's columns are backed directly by the OneLake Delta files; a standard-context calculated column would require import-mode evaluation). fabio surfaces the server message faithfully — the command itself is correct and works on Import/DirectQuery models. Discovered validating the semantic-model granular-authoring surface against a `semantic-model generate`-produced Direct Lake model, where `add-measure`, `add-relationship`, `add-role`/`set-rls`, and `add-hierarchy` all succeed and `evaluate-measure "Total Amount" --group-by dimstore.Region` returns the joined result (`EU:150, US:80`) — only calculated columns are blocked by Direct Lake.
- **`bind-connection`/`unbind-connection` need a full `connectionBinding` object, not a flat `{connectionId}` — the commands were broken (found & fixed live)**: `POST .../semanticModels/{id}/bindConnection` takes a `BindSemanticModelConnectionRequest` = `{"connectionBinding": {...}}`, where `ConnectionBinding` is `{id?, connectivityType, connectionDetails:{type, path}}` (`connectionDetails` REQUIRED — it's the `{type, path}` that matches the model's data-source reference). fabio sent a flat `{"connectionId":<id>}` for bind and `{"connectionId":null}` for unbind — both rejected with `InvalidInput: Semantic model bind request cannot be null in the request body`. Fixed: `bind-connection` now GETs `/connections/{id}` (whose response already carries `connectivityType` + `connectionDetails:{type,path}`) and builds `{connectionBinding:{id, connectivityType, connectionDetails}}`; `unbind-connection` gained a required `--connection-id` and sends `{connectionBinding:{connectivityType:"None", connectionDetails}}` (no `id`, per the unbind example). Live-verified the shape end-to-end: OLD `{connectionId}` → `InvalidInput` (rejected); NEW `connectionBinding` → `BindModelHasNoBindableConnections` (a SEMANTIC response — the shape is accepted and processed; that particular Direct Lake model simply has no gateway-reboundable cloud data source). The full happy-path bind needs an import/DirectQuery model whose data-source `path` matches the connection's `connectionDetails.path`. Pure `build_bind_connection_body(connection_id, conn_json)` (bind vs unbind, requires `connectionDetails`) is unit-tested; the bind/unbind dry-run e2e are live-gated because the body is built from a live connection GET.
- **`semantic-model evaluate-measure` (the fabio equivalent of semantic-link's `fabric.evaluate_measure`) — live-confirmed**: Evaluates one or more measures over the Power BI `executeQueries` endpoint WITHOUT the caller hand-writing DAX. `build_evaluate_measure_dax(measures, group_by, top)` (pure, unit-tested): no group-by → `EVALUATE ROW("<m>", [<m>], …)` (single-row total); with group-by → `EVALUATE SUMMARIZECOLUMNS(<cols>, "<m>", [<m>], …)`; `--top <n>` → `EVALUATE TOPN(<n>, SUMMARIZECOLUMNS(…), [<first measure>], DESC)`. Group-by column specs are qualified by `qualify_column`: `Table.Column` → `'Table'[Column]` (single quotes in the table name doubled), an already-bracketed `'T'[C]`/`T[C]` passed through. The result rows come back with DAX-bracketed keys (`Sales[Region]`, `[Total Amount]`) — same shape as `query`. Read-only (`mutates:false`, `returns:list`). The DAX execution was refactored out of `query` into a shared `execute_dax_and_render` reused by both. Live-verified on a generated Direct Lake model over a Sales(Region,Amount) table with a `Total Amount = SUM(Sales[Amount])` measure: grouped → `[{Sales[Region]:"EU", [Total Amount]:130}, {…"US"…:50}]`, no group-by → `[{[Total Amount]:180}]`, `--top 1` → EU only. `--measure` is `required` (clap rejects a missing measure before the handler).
- **`semantic-model add-perspective` / `delete-perspective` / `add-perspective-member` / `remove-perspective-member` / `list-perspectives` (perspectives via definition read-modify-write) — live-confirmed**: Perspectives (filtered model views for different audiences) live in `definition/perspectives/<name>.tmdl` and are `ref`-ed from `model.tmdl` (`ref perspective <name>`). The file is a nested tree: `perspective <name>` → `perspectiveTable <T>` → `perspectiveColumn <C>` / `perspectiveMeasure <M>` / `perspectiveHierarchy <H>` (ground-truthed). fabio parses that tree into a small model, edits, and re-renders (like translations/cultures). `add-perspective --name` creates the file + the `ref perspective` line; `delete-perspective` removes both. `add-perspective-member --perspective --table [--column|--measure|--hierarchy]` adds a whole table (no member flag) or one of its members; `remove-perspective-member` removes a member or the whole table. `list-perspectives` is READ-ONLY (`mutates:false`) → `[{name, tableCount}]`. In `model.bim` it's `model.perspectives[].tables[].{columns,measures,hierarchies}[]`. All mutations OVERWRITE the definition → `mutates:true`/`destructive:true`, `--dry-run` guarded; duplicate → `CONFLICT`, missing perspective → `NOT_FOUND`, more than one of `--column`/`--measure`/`--hierarchy` → `INVALID_INPUT`. Pure helpers (`parse_perspective`, `render_perspective`, `remove_member`, plus the `model.bim` variants) in `src/commands/semantic_model/perspectives.rs` are unit-tested; the add → add-member → list → verify → remove-member → delete loop is live-validated (`semantic_model_perspective_lifecycle`).
- **`semantic-model add-function` / `update-function` / `delete-function` / `list-functions` (DAX user-defined functions / UDFs via definition read-modify-write) — live-confirmed**: DAX UDFs (a preview feature) live in `definition/functions.tmdl` as top-level `function <name> = <DAX>` blocks (ground-truthed; the UDF DAX uses the new `(x: INT64) => RETURN x + 1` lambda syntax). Like `expressions.tmdl`, the file is NOT `ref`-ed in `model.tmdl` (auto-discovered), created on the first add / removed when empty. **UDFs REQUIRE model `compatibilityLevel` ≥ 1702** (the current default fabio models are 1604) — `add-function` therefore BUMPS `database.tmdl`'s `compatibilityLevel` to 1702 when it is lower (`ensure_compat_level`; the `model.bim` path bumps the top-level `compatibilityLevel`), live-verified that `updateDefinition` accepts the raised level. `add-`/`update-function --name --expression <DAX UDF>`; `list-functions` is READ-ONLY (`mutates:false`) → `[{name}]`. In `model.bim` it's `model.functions[].{name, expression}`. **`decl_name` in `tmdl.rs` had to learn `function`** (inline `= <DAX>`). All mutations OVERWRITE the definition → `mutates:true`/`destructive:true`, `--dry-run` guarded; duplicate → `CONFLICT`, unknown → `NOT_FOUND`. Pure helpers (`render_function_block`, `ensure_compat_level`, `function_span`, `parse_functions`, `remove_/replace_function_block`, plus the `model.bim` variants) in `src/commands/semantic_model/functions.rs` are unit-tested; the create(1702) → add → list → verify → delete loop is live-validated (`semantic_model_function_lifecycle`, gated on the DAX-UDF preview).
- **`semantic-model add-expression` / `update-expression` / `delete-expression` / `list-expressions` (named expressions / Power Query parameters via definition read-modify-write) — live-confirmed**: Named expressions (shared M queries and Power Query PARAMETERS) live in `definition/expressions.tmdl` as top-level `expression <name> = <M>` blocks (ground-truthed). Like `relationships.tmdl`, the file is NOT `ref`-ed in `model.tmdl` (auto-discovered), and is created on the first add / removed when the last expression is deleted (`upsert_part`/`remove_part`). A Power Query PARAMETER is a named expression whose M is `"<value>" meta [IsParameterQuery=true, Type="<Text|Number|Logical|DateTime>", IsParameterQueryRequired=true]` — fabio's `add-`/`update-expression` accept EITHER `--expression <raw M>` (full control) OR `--parameter-value <val> [--parameter-type]` (builds the parameter M via `build_parameter_m`). `list-expressions` is READ-ONLY (`mutates:false`) and flags each as `isParameter` by scanning for the `IsParameterQuery=true` marker → `[{name, isParameter}]`. In `model.bim` it's `model.expressions[].{name, kind:"m", expression}`. **`decl_name` in `tmdl.rs` had to learn `expression`** (its top-level decl carries an inline `= <M>`, so the name is split on `=`). All mutations OVERWRITE the definition → `mutates:true`/`destructive:true`, `--dry-run` guarded; duplicate → `CONFLICT`, unknown → `NOT_FOUND`. Pure helpers (`build_parameter_m`, `resolve_m`, `render_expression_block`, `expression_span`, `parse_expressions`, `remove_/replace_expression_block`, plus the `model.bim` variants) in `src/commands/semantic_model/expressions.rs` are unit-tested; the create → add(parameter) → list → update-value → verify → delete loop is live-validated (`semantic_model_expression_lifecycle`). NOTE this is DISTINCT from the existing `update-parameters` (a Power BI API call that sets a deployed model's datasource parameter VALUES at runtime) — `add-expression` authors the parameter DEFINITION.
- **`semantic-model add-calculation-group` / `delete-calculation-group` / `add-calculation-item` / `update-calculation-item` / `delete-calculation-item` / `list-calculation-groups` (calculation groups via definition read-modify-write) — live-confirmed**: A calculation group is a SPECIAL table: a `calculationGroup` block (indent 1, NO name — the group name IS the table name) of `calculationItem <name> = <DAX>` entries (indent 2), a single string column (`sourceColumn: Name`), and a `partition <name> = calculationGroup`. THREE model-level prerequisites were ground-truthed live: (1) the calc-group table MUST have a partition whose source type is `calculationGroup` (not `m`/`calculated`); (2) the model MUST set `discourageImplicitMeasures` (TMDL: a bare `discourageImplicitMeasures` line at indent 1 in `model.tmdl`; `add-calculation-group` inserts it via `ensure_model_flag`) — without it the API rejects with "property DiscourageImplicitMeasures must be set to true"; (3) the table is `ref`-ed in `model.tmdl` like any table. `add-calculation-group --name [--column-name]` synthesizes the whole table + the flag + the ref. `add-calculation-item --group --name --expression [--ordinal]` inserts a `calculationItem` INSIDE the `calculationGroup` block (via `calc_group_span`, not `insert_table_child_lines` — items are grandchildren, indent 2); `update-calculation-item --group --name --expression [--ordinal]` replaces an item's DAX in place (preserving scalar props like `ordinal:`); `delete-calculation-item` removes it; `delete-calculation-group` deletes the whole table + ref. `list-calculation-groups` is READ-ONLY (`mutates:false`) → `[{name, itemCount, items}]`. In `model.bim` it's `table.calculationGroup.calculationItems[]` + `model.discourageImplicitMeasures`. **`decl_name` in `tmdl.rs` had to learn `calculationItem`** (its decl carries an inline `= <DAX>`, so the name must be split on `=` like measure/column/partition). All mutations OVERWRITE the definition → `mutates:true`/`destructive:true`, `--dry-run` guarded; duplicate → `CONFLICT`, unknown → `NOT_FOUND`. Pure helpers (`render_calc_group_table`, `ensure_model_flag`, `calc_group_span`, `add_calc_item_tmdl`, `delete_calc_item_tmdl`, `calc_item_names`, plus the `model.bim` variants) in `src/commands/semantic_model/calc_groups.rs` are unit-tested; the create → add-group → add-item×2 → list → verify → delete-item → delete-group loop is live-validated (`semantic_model_calculation_group_lifecycle`).
- **Calc-group partition MUST be `mode: import` on a Direct Lake model (bug fix)**: `add-calculation-group` was completely broken on any **Direct Lake** model (`defaultMode: directLake`, e.g. every `semantic-model generate`-produced model). The calc-group table inherits the model default mode, and its `= calculationGroup` partition is NOT a Direct Lake source-entity partition, so `updateDefinition` rejected it with `Dataset_Import_FailedToImportDataset … Direct Lake Table '<name>' must have an exactly one partition of source entity`. Fix: `render_calc_group_table` now emits the partition as `partition <name> = calculationGroup` + `mode: import`, which overrides the model default so the metadata-only calc-group table is accepted. On an import model `import` is already the default, so the explicit mode is a harmless no-op — the same code path works on both. Found reproducing the calculation-group tutorial against a generated Direct Lake model; before the fix `add-calculation-group` failed on it 100% of the time, after the fix the full add-group → add-item → list loop succeeds live (`[{name:"TimeIntel2", itemCount:1, items:["Current"]}]`). Regression-guarded by the `render_group_table_shape` unit test (asserts `mode: import`).
- **`semantic-model add-partition` / `update-partition` / `delete-partition` / `list-partitions` (table partitions via definition read-modify-write) — live-confirmed**: Partitions define a table's data source and live inside `definition/tables/<T>.tmdl` as `partition <name> = <mode>` blocks (`= m` with a Power Query `source = <M>`; `= calculated` with `mode: import` + `source = <DAX>`; `= calculationGroup`/`= entity` for special tables). A table can carry SEVERAL partitions (e.g. incremental-refresh ranges). `add-partition --table --name (--m <M> | --dax <DAX>)` inserts the block via the shared `insert_table_child_lines`; `update-partition` replaces the partition's `source` (and mode) in place, preserving other property lines; `delete-partition` removes it but REFUSES to delete the last partition (`INVALID_INPUT` — a table must keep ≥1 partition, else `updateDefinition` rejects the table); `list-partitions [--table]` is READ-ONLY (`mutates:false`) → `[{table, name, mode}]`. A single-line source is emitted inline (`source = <expr>`); a multi-line source becomes an indented block (`source =` then indent-3 lines). In `model.bim` the same data is `table.partitions[].source.{type,expression}`. All mutations OVERWRITE the definition → `mutates:true`/`destructive:true`, `--dry-run` guarded; duplicate → `CONFLICT`, unknown → `NOT_FOUND`. Pure helpers (`build_partition_lines`, `update_partition_tmdl`, `delete_partition_tmdl`, `parse_partitions_tmdl`, plus the `model.bim` variants) in `src/commands/semantic_model/partitions.rs` are unit-tested; the create → add(2nd) → list → update-source → verify → delete → last-partition-guard loop is live-validated (`semantic_model_partition_lifecycle`).
- **`semantic-model add-hierarchy` / `delete-hierarchy` / `list-hierarchies` (user drill-down hierarchies via definition read-modify-write) — live-confirmed**: User hierarchies live INSIDE a table's `definition/tables/<T>.tmdl` as a `hierarchy <name>` child block (indent 1) with ordered `level <name>` (indent 2) / `column: <col>` (indent 3) entries (ground-truthed). `add-hierarchy --table --name --level ... [--level ...]` inserts the block via the shared `insert_table_child_lines` (after the table's scalar properties; `hierarchy ` is already a recognized child-object keyword). Each `--level` accepts `Column`, `Name=Column`, or `Name:Column` (level name defaults to the column name). `delete-hierarchy` removes the block via the shared `child_span`; `list-hierarchies [--table]` is READ-ONLY (`mutates:false`) and returns `[{table, name, levelCount, levels}]`. In `model.bim` the same data lives under `table.hierarchies[].levels[]` (with `ordinal`). All mutations OVERWRITE the definition → `mutates:true`/`destructive:true`, `--dry-run` guarded; duplicate → `CONFLICT`, unknown → `NOT_FOUND`. Pure helpers (`parse_level_spec`, `build_hierarchy_lines`, `parse_hierarchies_tmdl`, `delete_hierarchy_tmdl`, plus the `model.bim` variants) in `src/commands/semantic_model/hierarchies.rs` are unit-tested; the create → add → list → verify → delete loop is live-validated (`semantic_model_hierarchy_lifecycle`). **NOTE**: adding these pushed the `semantic-model` dispatch `match` over clippy's `large_stack_frames` threshold (~512 KB) — the granular-authoring arms were split into a second `execute_authoring` function that `execute` delegates to via a catch-all arm (each function's frame is now well under the limit).
- **`semantic-model add-culture` / `delete-culture` / `set-translation` / `list-cultures` (translations / cultures via definition read-modify-write) — live-confirmed**: Multi-language translations live in `definition/cultures/<culture>.tmdl` and are `ref`-ed from `model.tmdl` — but the ref kind is **`ref cultureInfo <culture>`** (NOT `ref culture`), and the file's root object is **`cultureInfo <culture>`** (ground-truthed). The file is a nested translation TREE: `cultureInfo <c>` → `translations` → `model <ModelName>` → `table <T>` (`caption: <text>` directly under it) → `column <C>`/`measure <M>` (each with a nested `caption: <text>`). fabio parses that tree into a small in-memory model (`Culture`/`TableTr`), edits it, and RE-RENDERS the whole file — far more robust than line-editing the 4-to-5-level indentation. `add-culture --culture <name>` creates the file (reading the model name from `model.tmdl` via `model_name`) + the `ref cultureInfo` line; `delete-culture` removes both. `set-translation --culture --table [--column | --measure] --caption` sets/updates a translated caption (creating the table/column/measure node as needed; `--column` + `--measure` together → `INVALID_INPUT`; the culture must already exist → `NOT_FOUND` otherwise). `list-cultures` is READ-ONLY (`mutates:false`) and returns `[{culture, translationCount}]`. In `model.bim` the same data lives under `model.cultures[].translations.model.tables[].{translatedCaption, columns[], measures[]}` (the TMDL `caption:` == the TMSL `translatedCaption`). All mutations OVERWRITE the definition → `mutates:true`/`destructive:true`, `--dry-run` guarded; duplicate culture → `CONFLICT`. Pure helpers (`parse_culture`, `render_culture`, `apply_translation`, plus the `model.bim` variants) in `src/commands/semantic_model/translations.rs` are unit-tested (incl. a parse→render→re-parse round-trip); the create → add-culture → set-translation×2 → list → verify → delete loop is live-validated (`semantic_model_translation_lifecycle`). This realizes the MCP's "translate my model to French" scenario. `model_name` was added to the shared `tmdl.rs`.
- **`semantic-model add-table` / `delete-table` / `rename-table` (table lifecycle via definition read-modify-write, with cascade) — live-confirmed**: Tables are `definition/tables/<name>.tmdl` files, each `ref`-ed from `model.tmdl` (`ref table <name>`). `add-table --name --expression <DAX>` creates a CALCULATED table — `table <name>` + `partition <name> = calculated` / `mode: import` / `source = <DAX>` — plus the `ref table` line. It needs NO explicit columns: **Fabric AUTO-INFERS a calculated table's columns** (ground-truthed — a calculated table pushed with no columns came back from getDefinition with an inferred `column n` carrying `isNameInferred` + `sourceColumn: [n]`). `rename-table --new-name` does THREE things: rewrites the `table <old>` declaration, MOVES the part to the new file path (`tables/<old>.tmdl` → `tables/<new>.tmdl`), and updates the `ref table` in `model.tmdl` (DAX/relationship references are NOT rewritten — documented). `delete-table --name` removes the table file + its ref AND **CASCADES**: it removes every relationship in `relationships.tmdl` referencing the table (`remove_relationships_referencing_table` in relationships.rs) and strips `tablePermission <table>` lines from all role files (`cascade_remove_table_from_roles` in roles.rs) — this cascade is REQUIRED because `updateDefinition` rejects a model with a relationship pointing at a deleted table. The removed relationship ids + affected roles are reported in the output (and previewable via `--dry-run`). All three OVERWRITE the definition → `mutates:true`/`destructive:true`, `--dry-run` guarded; duplicate name → `CONFLICT`, unknown table → `NOT_FOUND`. Pure helpers (`render_calculated_table`, `rename_table_decl`, plus the `model.bim` variants which cascade `model.relationships[]`) in `src/commands/semantic_model/tables.rs` are unit-tested; the seed-relationship → add(calculated) → rename(file+ref) → verify → delete(+cascade) loop is live-validated (`semantic_model_table_lifecycle`). **`update-table --name [--hidden|--data-category|--description]`** (added later) sets a table's scalar properties in place — `isHidden` (a bare indent-1 line; `--hidden false` removes it), `dataCategory: <cat>` (e.g. `Time` to mark a date table), and the `///` description (indent 0) — dropping and re-inserting the managed scalar props right after the `table` declaration (before its child objects); in `model.bim` it sets `isHidden`/`dataCategory`/`description`. No-op (no flags) → `INVALID_INPUT`. Live-validated (`semantic_model_update_table_lifecycle`).
- **`semantic-model add-calculated-column` / `delete-column` / `rename-column` / `update-column` (column authoring via definition read-modify-write) — live-confirmed**: Columns are `column <name>` blocks inside a table's `definition/tables/<T>.tmdl` — a DATA column has `dataType:`/`sourceColumn:` (indent 2); a CALCULATED column carries `= <DAX>` on its declaration line (`column 'Full Name' = [First] & " " & [Last]`) plus a `dataType:` (fabio requires/defaults it). `add-calculated-column --table --name --expression [--data-type/--format-string/--summarize-by/--display-folder/--description/--hidden]` inserts the block via the shared `insert_table_child_lines` (after the table's scalar properties — same indentation-safety rule as measures; `--data-type` normalized string/int64/double/decimal/dateTime/boolean, `--summarize-by` none/sum/count/min/max/average/distinctCount). `delete-column` removes the block (via the shared `child_span`); `rename-column --new-name` rewrites ONLY the declaration, preserving a calculated column's ` = expr` remainder (DAX/relationship references are NOT rewritten — documented); `update-column` sets properties in place (replacing an existing `dataType:`/`formatString:`/`summarizeBy:`/`displayFolder:`/`isHidden`, appending if absent). All OVERWRITE the definition → `mutates:true`/`destructive:true`, `--dry-run` guarded; duplicate column → `CONFLICT`, unknown column → `NOT_FOUND` (the handlers return a typed `FabioError::not_found`, NOT a generic `bail!`, since the TABLE exists — the missing COLUMN must still map to a NOT_FOUND code; a `bail!` would surface a generic code and fail an agent's error-code check). The reusable TMDL helpers (`is_child_object_decl`, `insert_table_child_lines`, `child_span`, `join_preserving_trailing_newline`) were promoted from `authoring.rs` to the shared `tmdl.rs` so measures and columns share one implementation. Pure editors (`build_calculated_column_lines`, `delete_column_tmdl`, `rename_column_tmdl`, `update_column_tmdl`, plus `model.bim` variants) in `src/commands/semantic_model/columns.rs` are unit-tested (6 tests); the add → duplicate(CONFLICT) → update → rename → verify → delete → missing(NOT_FOUND) loop is live-validated (`semantic_model_column_lifecycle`).
- **`semantic-model add-role` / `delete-role` / `set-rls` / `delete-rls` / `list-roles` (security roles + row-level security via definition read-modify-write) — live-confirmed**: Security roles live in `definition/roles/<name>.tmdl` (ONE file per role) and MUST be `ref`-ed from `model.tmdl` (`ref role <name>`) — unlike relationships (auto-discovered). A role file is `role <name>` + `modelPermission: read` (or none/readRefresh/refresh) + zero or more `tablePermission <Table> = <DAX predicate>` lines — the DAX predicate is the RLS filter. `add-role --name [--model-permission]` creates the role file AND adds the `ref role` line (via the shared `add_model_ref`); `delete-role` removes BOTH the file and the ref (via `remove_model_ref`). `set-rls --role --table --filter` adds/replaces a `tablePermission` line in the role file (an existing filter for that table is replaced, not duplicated); `delete-rls --role --table` removes it. `list-roles` is READ-ONLY (`mutates:false`) and returns `[{name, modelPermission, tablePermissions:[{table, filter}]}]`. This is DISTINCT from `add-user`/`list-users`, which grant dataset *permissions* to a principal (a Power BI API concept) — RLS roles are a MODEL concept (definition parts). All mutations OVERWRITE the definition → `mutates:true`/`destructive:true`, `--dry-run` guarded; duplicate role → `CONFLICT`, unknown role → `NOT_FOUND`. The `model.tmdl` `ref role` requirement was ground-truthed by creating a model.bim with a role and reading back the getDefinition TMDL (Fabric emitted `ref role WestOnly`). Pure helpers (`parse_role_tmdl`, `set_table_permission`, `remove_table_permission`, `collect_roles`, plus the `model.bim` variants) in `src/commands/semantic_model/roles.rs` are unit-tested; the create → add-role → set-rls → list → delete-rls → delete-role loop is live-validated (`semantic_model_role_lifecycle`). `add_model_ref`/`remove_model_ref` were added to the shared `tmdl.rs`.
- **`semantic-model add-relationship` / `delete-relationship` / `update-relationship` (relationship authoring via definition read-modify-write) — live-confirmed**: Relationships live in `definition/relationships.tmdl` as top-level `relationship <guid>` blocks — `fromColumn: Table.Column` + `toColumn: Table.Column`, with only NON-DEFAULT properties serialized (`isActive` default true, `crossFilteringBehavior` default `oneDirection`, `fromCardinality` default `many`, `toCardinality` default `one`). Crucially, the relationships file is **NOT `ref`-ed in `model.tmdl`** (unlike tables/roles) — it is auto-discovered, and it does not exist until the first relationship is added (fabio `upsert_part`s it, and `remove_part`s it when the last relationship is deleted). `add-relationship --from-table/--from-column/--to-table/--to-column [--cross-filter oneDirection|bothDirections|automatic] [--inactive] [--from-cardinality] [--to-cardinality]` generates a fresh v4 GUID id and appends a block. `delete-`/`update-relationship` match a block EITHER by `--relationship-id <guid>` OR by the full four-column tuple (`build_rel_spec` enforces "all four or an id"; a partial tuple → `INVALID_INPUT` offline); update sets `isActive`/`crossFilteringBehavior` in place (re-inserting after `toColumn:`). Column refs are quoted only when needed (`'Sales Fact'.'Net Amount'`; `parse_column_ref` handles the doubled-`''` escape). All three OVERWRITE the definition → `mutates:true`/`destructive:true`, `--dry-run` guarded; `updateDefinition` validates (a dangling column ref is rejected). Referenced tables are existence-checked before mutating (nice error). Pure helpers (`render_relationship_block`, `parse_relationship_blocks`, `parse_column_ref`, `remove_relationship_block`, `update_relationship_block`, `add_relationship_bim`) in `src/commands/semantic_model/relationships.rs` are unit-tested (8 tests); the create → add×2 → update(inactive) → verify → delete loop is live-validated (`semantic_model_relationship_lifecycle`). The shared definition plumbing was factored into `src/commands/semantic_model/tmdl.rs` (fetch/push/upsert/remove parts, `quote_tmdl_name`, `column_ref`, `find_table_file`).
- **`semantic-model delete-measure` / `rename-measure` / `move-measure` (measure lifecycle via definition read-modify-write) — live-confirmed**: Complete the measure CRUD started by `add-`/`update-measure`. `delete-measure --measure` removes the whole measure block — its leading contiguous `///` description comments, the `measure 'X' = …` decl, and its trailing indent≥2 property/expression lines (`measure_span` computes the line range). `rename-measure --measure --new-name` rewrites ONLY the declaration name (DAX references in OTHER measures are NOT rewritten — documented; matches the "rename the object, not its refs" scope), rejecting a collision with an existing measure (`CONFLICT`). `move-measure --measure --to-table` extracts the full block from its current table file and re-inserts it into the destination table (via the shared `insert_measure_lines`, so it lands after the destination table's scalar properties — canonical "measures first" — never breaking indentation); same-table move → `INVALID_INPUT`. All three OVERWRITE the definition → `mutates:true`/`destructive:true`, `--dry-run` guarded. Pure helpers (`measure_span`, `delete_measure_tmdl`, `rename_measure_tmdl`, `extract_measure_block`, `insert_measure_lines`, plus the `model.bim` variants `delete_/rename_/move_measure_bim`) are unit-tested; the create → seed → rename → move(Sales→Customer) → verify → delete loop is live-validated (`semantic_model_measure_lifecycle`).
- **`semantic-model set-description` / `add-measure` / `update-measure` (granular object authoring via definition read-modify-write, no XMLA/TOM) — live-confirmed**: Microsoft's `powerbi-modeling-mcp` server edits model objects live over XMLA/TOM; fabio is a REST CLI with NO XMLA/TOM, so it achieves the SAME authoring tasks through a definition read-modify-write — `getDefinition` → edit the TMDL `definition/tables/*.tmdl` (or `model.bim`) in place → `updateDefinition` (LRO). Handles BOTH storage forms (a model authored from `model.bim` is stored by Fabric AS TMDL, so the TMDL path is the common case; the `model.bim` path is still handled for models that keep that form). **`set-description --table T [--column C] [--measure M] --description "…"`** sets the object's `///` description comment (table at indent 0, column/measure at indent 1) — replacing any existing `///` block. **`add-measure --table T --name N --expression DAX [--format-string] [--display-folder] [--description]`** inserts a new measure; **`update-measure --measure N [--expression] [--format-string] [--display-folder] [--description]`** edits an existing one in place (replacing its expression while preserving other properties). All three OVERWRITE the definition (irreversible) → `mutates:true`/`destructive:true`, `--dry-run` guarded; the Fabric `updateDefinition` API VALIDATES the result (a malformed TMDL edit is rejected, never silently corrupts the model). **Key TMDL-ordering gotcha (live-caught)**: a table-level child object (`measure`/`column`/…) MUST come AFTER the table's own scalar properties (`lineageTag:`, …) — inserting a measure BETWEEN the `table X` declaration and its `lineageTag` produces `Workload_FailedToParseFile: TMDL Format Error … Invalid indentation`. So `add_measure_tmdl` inserts the measure before the FIRST child-object declaration (or its leading `///` comment) at indent 1 — i.e. after the table's scalar properties — yielding the canonical "measures first" layout. **Measure DAX must be read from the definition, not `INFO.VIEW.MEASURES`** (that view's `Expression` is null over `executeQueries` — the same limitation `measure-dependencies` hit). **LRO latency**: `updateDefinition` after an expression change can take >120s to reframe (an inline `set-description`/property change returns in a few seconds; a SUMX expression change exceeded 120s live). Duplicate measure name → `CONFLICT` (checked client-side after fetch); unknown table/measure → `NOT_FOUND`; no target on `set-description` → `INVALID_INPUT` (resolved offline, before any network call). Pure editors (`tmdl_set_description`, `add_measure_tmdl`, `update_measure_tmdl`, `render_measure_expr`, `is_child_object_decl`, `is_measure_property_line`, plus the `model.bim` variants) in `src/commands/semantic_model/authoring.rs` are unit-tested (11 tests, incl. the lineageTag-ordering regression); the full create → set-description → add-measure → update-measure → get-definition verify → delete loop is live-validated (`semantic_model_authoring_lifecycle`). This closes the "fabio can't edit individual model objects" gap without adding an XMLA/TOM dependency.
- **`semantic-model analyze` + `measure-dependencies` (Best Practice Analyzer / Memory Analyzer over DAX introspection) — live-confirmed**: Both are read-only model-quality tools built entirely on the DAX `INFO.VIEW.*` surface fabio already uses (`executeQueries`), inspired by the Fabric "Semantic model best practices for data agent" guidance. **`analyze`** fetches `INFO.VIEW.{TABLES,COLUMNS,MEASURES,RELATIONSHIPS}` and runs pure best-practice rules → `{issueCount, summary:{error,warning,info}, issues:[{rule,severity,objectType,object,message,fix}]}`. Rules: `missing-description`, `non-descriptive-name` (cryptic `TR_AMT`/`DIM_GEO_01` heuristic), `implicit-aggregation` (a numeric identifier column whose `SummarizeBy` is not `None` — live-verified it flags `FactSales[SaleId]` with `SummarizeBy='Default'`), `duplicate-measure`, `ambiguous-dates`, `inactive-/bidirectional-/many-to-many` relationships, `flat-schema`/`no-relationships` (non-star), `calculated-column`, and `high-cardinality` (opt-in `--with-cardinality`). `--severity` filters to a minimum level; `--strict` exits non-zero for CI. **`analyze --fix` auto-fixes ONLY the safe, mechanical class**: `implicit-aggregation` → set the column's default summarization to `None`, via a read-modify-write on the model **definition** (`getDefinition` → set `summarizeBy: none` on the flagged columns in the TMDL `tables/*.tmdl` or `model.bim` → `updateDefinition`). It is `--dry-run` guarded (shows `wouldFix`) and reports `{fixApplied, fixed:[...]}`. When run WITHOUT `--fix` and auto-fixable issues exist, the output adds `autoFixable: N` + a `hint` with the exact `analyze … --fix` command (so a coding agent discovers the remediation). Live-verified end-to-end: `Sales[StoreId]` `SummarizeBy` went `Default`→`None`, an untargeted `Amount` was left `Default`, and re-`analyze` showed the issue resolved. Because `--fix` OVERWRITES the definition (irreversible), `analyze` is marked `mutates:true`/`destructive:true`. Deliberately NOT auto-fixed (would break DAX/relationships or need human judgment): renaming, duplicate consolidation, schema restructuring, relationship direction/cardinality, materializing calculated columns, cardinality reduction, and descriptions (content is model-specific). **`measure-dependencies`** lists each measure's dependent measures/columns/tables (the get_measure_dependencies equivalent). **Key limitation discovered**: `INFO.VIEW.MEASURES().Expression` comes back **null** over `executeQueries` (redacted), and the raw `INFO.MEASURES()` DMV is **rejected** (HTTP 400, `DatasetExecuteQueriesError`) — so measure DAX is NOT reachable via DAX introspection. fabio therefore reads measure expressions from the model **definition** (`getDefinition`), parsing both TMDL `tables/*.tmdl` (`measure X = <expr>`, single- and multi-line) and `model.bim` (`model.tables[].measures[].expression`). Live-verified: `Avg Price = DIVIDE([Total Amount],[Total Qty])` → `dependsOnMeasures: [Total Amount, Total Qty]`; base measures → their `Sales[Amount]` columns + `Sales` table. **Cardinality** is probed in ONE `EVALUATE ROW("c0", DISTINCTCOUNT('T'[C]), ...)` batch query (best-effort; empty map on failure). Pure helpers (`is_non_descriptive`, `run_rules`, `parse_measure_refs`, `extract_measures`/`extract_measures_tmdl`/`extract_measures_bim`, `apply_summarization_fix`/`fix_summarize_by_tmdl`/`fix_summarize_by_bim`, `parse_object_ref`) in `src/commands/semantic_model/analyze.rs` are unit-tested; the create→analyze→fix→re-analyze→measure-dependencies loop is live-validated (`semantic_model_analyze_and_measure_dependencies`). The three "Prep for AI" components (AI data schema, verified answers, AI instructions) are portal/Desktop-only (no public REST API) — documented in `context best-practices semantic-model-optimization`, not implemented.
- **`semantic-model generate` (Direct Lake from a data source, portal-EXACT TMDL, no REST API) — live-confirmed & diff-verified**: The Fabric portal's "New semantic model" on a lakehouse/warehouse/SQL analytics endpoint (open item → pick tables → Direct Lake model) has NO public REST API. fabio reproduces it CLIENT-SIDE and emits **byte-shape-identical TMDL** to the portal: resolve the source's SQL analytics endpoint `(server, database, sqlEndpointId)` → read `INFORMATION_SCHEMA.COLUMNS` for BASE TABLEs over TDS (optionally `--tables`, `--schema` default `dbo`) → map each SQL type to a Power BI `dataType`, **dropping unmappable columns** (varbinary/geography/geometry/hierarchyid/sql_variant/xml/… → dropped, matching Fabric's own sync rule) → synthesize the portal's exact TMDL definition folder → create → frame with a `Full` refresh. **Verified against a real portal-generated Direct Lake model over the SAME lakehouse** (`scripts/compare-semantic-models.py` diffs the two definitions): fabio matches the portal on format (TMDL), `definition.pbism` (`version: "4.2"`, `settings: {}`), `model.tmdl` (`defaultMode: directLake`, `culture: en-US`, `defaultPowerBIDataSourceVersion: powerBI_V3`, `ref table` per table), `database.tmdl` (`compatibilityLevel: 1604`), per-table files (columns are `dataType` + `sourceColumn` ONLY — no `summarizeBy`; a `directLake` **entity** partition with `entityName`=physical table, `schemaName`, `expressionSource: DatabaseQuery`), and `expressions.tmdl` (`DatabaseQuery = Sql.Database("<server>", "<sqlEndpointId>")`). The comparator reported ZERO column/type/partition/setting gaps. The only residual difference vs the specific reference model is that it had 2 relationships + `isKey` (that model was ontology-derived; the PLAIN portal pick-tables flow creates NEITHER relationships NOR keys — so fabio's 0-relationships/0-keys MATCHES the plain flow). Relationships/measures remain a manual follow-up (`update-definition`), exactly as in the portal. Reads the schema over TDS, so it needs a **SQL-scoped token from the ambient credential chain** (az/device-code cache), NOT a Fabric-only static `FABIO_ACCESS_TOKEN`. Mirrors `ontology generate`. Pure helpers (`map_sql_type_to_powerbi`, `plan_tables`, `build_schema_query`, `build_tmdl_parts`/`tmdl_model`/`tmdl_database`/`tmdl_expression`/`tmdl_table`, `summarize`) in `src/commands/semantic_model/generate.rs` are unit-tested against the captured portal shape; the full generate→frame→DAX loop is `semantic_model_generate_direct_lake_lifecycle` (gated on `FABIO_TEST_LOADED_LAKEHOUSE`).
- **The portal's Direct Lake `Sql.Database(server, catalog)` catalog is the SQL ANALYTICS ENDPOINT ITEM ID (a GUID), not the lakehouse/warehouse id and not the display name — live-verified**: For a lakehouse the catalog GUID is `properties.sqlEndpointProperties.id` (distinct from the lakehouse item id); for a warehouse it is the warehouse item id (a warehouse IS its own SQL endpoint). A GUID is rename-stable, which is why the portal uses it. fabio's `generate` now uses this GUID (an earlier version used the lakehouse display name, which also works but is not what the portal emits). NOTE: the display name still works reliably as the TDS *connection catalog* for READING the schema (`execute_sql_rows`), so fabio uses the display name for the schema read and the SQL endpoint GUID for the model's `Sql.Database` expression — two different values by design.
- **model.bim CAN express Direct Lake at compat 1604 (fabio uses TMDL for portal parity, but the model.bim form also works) — live-confirmed**: A `model.bim` (TMSL JSON) with `compatibilityLevel: 1604`, `model.defaultPowerBIDataSourceVersion: "powerBI_V3"`, `model.defaultMode: "directLake"`, one `directLake` **entity** partition per table, and a shared `DatabaseQuery` M expression IS accepted by the Fabric Items API and produces a queryable Direct Lake model (fabio's `generate` originally emitted this and it returned live DAX results). So Direct Lake does NOT strictly require TMDL — the earlier "Direct Lake REQUIRES TMDL" was true only for the OLD `model.bim` at compat **1550**. fabio switched `generate` to TMDL purely to match the portal byte-for-byte (`create --file model.bim` still accepts a hand-authored 1604 model.bim).
- **Default semantic models are sunset (not a fabio gap)**: Fabric no longer auto-creates a "default" semantic model when a lakehouse/warehouse/mirrored item is created (since 2025-09-05), and existing defaults were decoupled to independent items (2025-11-30). So there is no "default dataset attached to a lakehouse" to manage — new models are explicitly created (via `semantic-model generate`/`create`). Ref: Fabric blog "Sunsetting Default Semantic Models" / "Decoupling Default Semantic Models".
- **TMDL vs model.bim**: Direct Lake works in BOTH TMDL (v4.0/4.2 pbism) AND model.bim at compat 1604/powerBI_V3 (see the corrected note above). The OLD model.bim at compat level 1550 does NOT support Direct Lake mode partitions.
- **model.bim requires V3 (compat 1604)**: Import-mode models created via the Fabric Items API MUST use `compatibilityLevel: 1604` and `"defaultPowerBIDataSourceVersion": "powerBI_V3"`. Compat level 1550 returns "Import from JSON supported for V3 models only".
- **TMDL enum value for data source version**: Must be `powerBI_V3` (not `powerBIDataSourceVersion3`). The latter returns `InvalidValueFormat` parsing error.
- **definition.pbism is always required**: Fabric Items API for semantic model creation always requires a `definition.pbism` file in the definition parts. Without it, creation fails silently or produces a broken model.
- **TMDL definition.pbism format**: `{"$schema":"https://developer.microsoft.com/json-schemas/fabric/item/semanticModel/definitionProperties/1.0.0/schema.json","version":"4.2","settings":{}}` — v4.2 with the Fabric schema URL.
- **model.bim definition.pbism format**: `{"version": "3.0"}` — no `datasetReference` property (rejected by schema validator).
- **TMDL file structure**: A Direct Lake TMDL semantic model requires: `definition.pbism`, `model.tmdl` (model-level settings + expressions), and `definition/tables/{TableName}.tmdl` (one per table). The expression in `model.tmdl` provides the lakehouse connection via `DatabaseQuery` with a placeholder connection string.
- **Direct Lake partition annotation**: Each table partition needs `mode: directLake` in the TMDL source definition. Without it, the model defaults to Import mode.
- **Connection flag**: `semantic-model create --connection <lakehouse-sql-endpoint-id>` wires the Direct Lake connection. The connection ID is the SQL Analytics Endpoint ID (not the lakehouse ID itself).
- **Creation is LRO**: Semantic model creation uses the standard Fabric LRO pattern (202 + Location header polling).
- **Format auto-detection**: `.tmdl` files → TMDL format (v4.0 pbism); `.bim` file → model.bim format (v3.0 pbism). The CLI auto-detects from the file extension.
- **DirectQuery requires interactive credential binding**: DirectQuery models to Fabric warehouses need OAuth2 credentials configured via portal "Manage connections and gateways". The Power BI REST API `GetBoundGatewayDataSources` returns empty for API-created models. `BindToGateway` with virtual gateway `00000000-...` succeeds but doesn't configure credentials. OAuth2 credential type is "not supported for this API" when creating connections. The `executeQueries` DAX API works (uses caller's token directly), but report viewers fail (service needs stored credentials for the double-hop).
- **Direct Lake avoids credential issues**: Direct Lake models read directly from OneLake Delta files — no SQL connection credentials needed. The framing refresh uses the workspace identity automatically. Prefer Direct Lake over DirectQuery for programmatically-created reports.
- **Direct Lake Sql.Database() second parameter must be SQL endpoint ID**: The M expression `Sql.Database("<server>", "<database>")` must use the SQL Analytics Endpoint ID (not the lakehouse ID). Using the lakehouse ID causes `DM_InvalidRequest_DatamartNotFound` with `artifactType: 2000`.
- **Direct Lake needs refresh to frame**: After creation or updateDefinition, a `POST /refreshes` with `{"type": "Full"}` is required. Without framing, DAX queries fail with error code `3242524690`.
- **Direct Lake entity partition format**: `partition 'Name' = entity` with `mode: directLake`, `source` block containing `entityName: <table_name>`, `schemaName: dbo`, `expressionSource: DatabaseQuery`.
- **TMDL models are "definition-managed" (read-only in portal web editor)**: Models created via Fabric Items API with a `definition` are marked as definition-managed. The portal web modeler shows "This dataset is read-only" and blocks schema editing. Fix: call `POST /v1.0/myorg/groups/{ws}/datasets/{id}/Default.TakeOver` (with empty `{}` body) after creation. This converts the model to "service-managed" while preserving Direct Lake functionality, DAX queries, and refresh capability. The model keeps `targetStorageMode: Abf` (required for Direct Lake).
- **Do NOT change targetStorageMode to PremiumFiles for Direct Lake**: Switching to `PremiumFiles` breaks Direct Lake refresh ("cannot access source column" errors). Direct Lake REQUIRES `Abf` storage mode. The `PATCH /datasets/{id}` with `{"targetStorageMode": "PremiumFiles"}` only works for Import-mode models.
- **TakeOver preserves full functionality**: After TakeOver, `updateDefinition` still works (can redeploy TMDL), `refreshes` still work, DAX queries still work. TakeOver + refresh is the correct post-creation step for editable Direct Lake models.
- **definition.pbism v4.2 schema**: The correct pbism for TMDL models deployed via Fabric Items API is `{"$schema":"https://developer.microsoft.com/json-schemas/fabric/item/semanticModel/definitionProperties/1.0.0/schema.json","version":"4.2","settings":{}}` — NOT the older `{"version":"3.0","datasetReference":{...}}` format (which fails with schema validation error).
- **model.bim pbism format**: For model.bim, use just `{"version": "3.0"}` (no `datasetReference` — that property is rejected by schema validator).

## Report API Behaviors Discovered
- **definition.pbir is the report definition entry point**: Not `report.json`. The report definition file at `definition.pbir` references the semantic model binding.
- **definition.pbir format**: `{"version": "4.0", "datasetReference": {"byConnection": {"connectionString": null, "pbiServiceModelId": null, "pbiModelVirtualServerName": "sobe_wowvirtualserver", "pbiModelDatabaseName": "<semantic-model-id>", "name": "EntityDataSource", "connectionType": "pbiServiceXmlaStyleLive"}}}` — the `pbiModelDatabaseName` is the semantic model ID.
- **Blank report.json**: A minimal valid report is `{"config": "{\"version\":\"5.56\"}", "layoutOptimization": 0, "pods": [{"config": "{\"name\":\"Page 1\"}"}]}`
- **report create --dataset**: Generates both `definition.pbir` (with semantic model binding) and `report.json` (blank page) automatically. No definition file needed from the user.
- **Definition path changed**: The report definition entry point is `definition.pbir` (not `report.json`). Both `create` and `update-definition` use this path.
- **updateDefinition ALWAYS requires definition.pbir**: The API rejects requests missing the `definition.pbir` part, even if only updating `report.json`. Always include both parts when updating visuals.
- **updateDefinition CAN switch formats**: Format conversion works in both directions — send PBIR parts to convert to PBIR; send report.json to convert to PBIR-Legacy. Invalid schema fields cause silent rejection.
- **PBIR-Legacy reliably renders programmatically-authored visuals (empirical)**: In fabio's hand-authoring experiments, PBIR-Legacy `report.json` with `prototypeQuery` produced visuals that display data, and it is a safe pre-GA path. This does NOT mean PBIR can't be authored programmatically — Microsoft documents PBIR (per-visual `visual.json`) as the format for programmatic generation; the correct PBIR path is to conform to the published `visualContainer` schema (see the reconciled note below). Use `report.json` with `sections[].visualContainers[]` for the PBIR-Legacy route.
- **PBIR version.json requires semver**: The `version` field must match `^[1-9][0-9]*\.(0|[1-9][0-9]*)\.0$` (e.g., `"4.0.0"`, NOT `"4.0"`).
- **PBIR report.json requires layoutOptimization as string**: Must be `"None"` (string), not `0` (integer). Unlike PBIR-Legacy which uses integer 0.
- **PBIR-Legacy visual containers**: Reports use `report.json` with `sections[].visualContainers[]` array. Each visual container has `x`, `y`, `z`, `width`, `height`, `config` (JSON string), `filters`, and `tabOrder`.
- **Visual config structure**: The `config` JSON string contains `name`, `layouts[]`, and `singleVisual` with `visualType`, `projections`, `properties`, `objects`, and `dataTransforms`.
- **Supported visualType values**: `card` (KPI cards), `barChart` (bar charts), `tableEx` (data tables), `columnChart`, `lineChart`, `pieChart`, `donutChart`, etc.
- **Projections role names**: Card: `Values`; Bar/Column chart: `Category` + `Y`; Table: `Values`; Line chart: `Category` + `Y`.
- **queryRef format**: `TableName.ColumnName` for columns, `TableName.MeasureName` for measures. Must match the semantic model's exact table and field names.
- **dataTransforms for field binding**: Include `projectionOrdering`, `queryMetadata.Select[]` (with `Restatement`, `Name`, `Type`), and `selects[]` (with `displayName`, `queryName`, `roles`, `type`). Type values: 1=text, 2=numeric/measure, 260=aggregate.
- **Server preserves dataTransforms**: The API correctly stores and returns `dataTransforms` in visual configs, confirming programmatic visual creation is supported.
- **prototypeQuery is REQUIRED for visuals to render data**: Without `prototypeQuery` in `singleVisual`, the visual container appears but shows NO data. The `prototypeQuery` is a semantic query that tells the Power BI renderer how to construct the DAX query for the visual. Format: `{"Version": 2, "From": [{"Name": "<alias>", "Entity": "<TableName>", "Type": 0}], "Select": [...]}`. Each `Select` entry uses `Column` or `Measure` with `SourceRef.Source` referencing the `From` alias. The `dataTransforms.selects[].expr` must also use `SourceRef.Source` (not `SourceRef.Entity`).
- **PBIR visual rendering is encoding-sensitive (reconciled)**: fabio's earlier hand-built PBIR visual used `query.queryState` and stored but rendered no data, and a `prototypeQuery` was rejected by the PBIR schema — leading to an earlier (too-strong) "PBIR does NOT support programmatic visual data rendering" conclusion. Microsoft's PBIP docs document PBIR as THE programmatic authoring format: each `visual.json` has a published `$schema` under `report/definition/visualContainer/**`. The takeaway is to conform PBIR visuals to that published schema (not the ad-hoc `query.queryState` shape), validate offline with `fabio report validate`, then `fabio report create --definition <folder>`. A full portal-authored PBIR report round-trips and renders (live-verified). PBIR-Legacy with `prototypeQuery` remains a working alternative until PBIR GA. (This bullet supersedes the removed absolute claim.)
- **Server preserves original binding**: When `updateDefinition` is called with a new `definition.pbir` that has null values, the server uses the connection string from the original creation. The binding is stable.
- **publish-to-web**: `POST https://api.powerbi.com/v1.0/myorg/groups/{groupId}/reports/{reportId}/publishtoweb` returns 404 for Fabric reports. Attempted with various body formats (`{"accessLevel":"View","allowFullScreen":true}`). Likely requires: (1) tenant admin to enable "Publish to web" in admin portal, AND (2) may only work with classic Power BI reports (not Fabric-native reports created via Items API).
- **PowerBI API scope**: Report publish-to-web uses `api.powerbi.com` (not `api.fabric.microsoft.com`). Requires the same bearer token (`https://api.fabric.microsoft.com/.default` scope).

## Power BI File Formats Overview

Power BI has multiple file formats spanning different eras and use cases. Understanding these is critical for choosing the right approach when creating or managing semantic models and reports via the Fabric REST API.

| File Format | Purpose | Human Readable? | Fabric REST API Support | Era |
|---|---|---|---|---|
| `.pbix` | Standard Power BI report (binary) | No | Not directly (import only) | Original |
| `.pbit` | Power BI template (no data) | Partially | Not directly | Early |
| `.pbip` | Power BI Project (folder structure) | Yes | Maps to definition parts | 2023+ |
| `.pbir` | Report definition entry point | Yes | Required for all report ops | 2024+ |
| `model.bim` | Tabular model definition (JSON) | Yes | Supported via Items API | Legacy + supported |
| `TMDL` | Tabular Model Definition Language | Yes | Supported via Items API | Current |
| `.rdl` | Paginated report (XML) | XML | Limited | SSRS heritage |

### Format Selection for Fabric REST API

| Scenario | Format | Notes |
|---|---|---|
| Direct Lake semantic model | TMDL | Required for `mode: directLake` partitions |
| Import-mode semantic model | `model.bim` | Must use `compatibilityLevel: 1604` + `powerBI_V3` |
| Report with working visuals | PBIR-Legacy (`report.json`) | Only format supporting `prototypeQuery` for data rendering |
| Report for source control | PBIR (`definition/` folder) | Better diffs but limited programmatic visual support |
| Semantic model source control | TMDL (folder-based) | One `.tmdl` file per table, better Git diffs |

### Evolution Timeline

| Era | Main Formats | Fabric CLI Relevance |
|---|---|---|
| Early Power BI | `.pbix`, `.pbit` | Import-only, not definition-managed |
| Enterprise tabular | `model.bim` | `fabio semantic-model create --file model.bim` |
| Modern DevOps/Git | `.pbip`, `.pbir`, TMDL | `fabio semantic-model create --file *.tmdl`, `fabio report create/update-definition` |
| Paginated reporting | `.rdl` | `fabio paginated-report create/get-definition/update-definition` (full CRUD) |

### Key Constraints

- **Direct Lake requires TMDL**: `model.bim` cannot express `mode: directLake` partitions. Always use TMDL for Direct Lake.
- **model.bim requires V3**: `compatibilityLevel: 1604` and `defaultPowerBIDataSourceVersion: powerBI_V3` are mandatory.
- **PBIR visual rendering — encoding-sensitive (earlier blanket claim was too strong)**: An early fabio experiment found a hand-built PBIR visual using `query.queryState` stored but showed no data, and concluded "PBIR cannot render data programmatically." Microsoft's PBIP docs contradict the blanket claim: PBIR (the enhanced per-file `definition/` folder) is the DOCUMENTED format for programmatic authoring — each `visual.json`/`page.json` has its own published `$schema`. The earlier symptom reflects a specific incorrect visual-query encoding, not a format limitation. Guidance: author PBIR visuals against the published `visualContainer` schema (`microsoft/json-schemas/fabric/item/report/definition/visualContainer/**`), run `fabio report validate` offline, then `fabio report create --definition <folder>`. A full portal-authored PBIR report round-trips and renders (live-verified: export → create-from-folder → byte-identical PDF). (PBIR-Legacy `report.json` with `prototypeQuery` remains a working alternative but is retired at PBIR GA.)
- **PBIR is the future**: PBIR becomes the only supported report format at GA; PBIR-Legacy is deprecated. Prefer PBIR for new agent-generated reports and conform to the published per-file schemas.
- **definition.pbir is always required**: Both PBIR and PBIR-Legacy reports need this file for semantic model binding.

## Power BI Report Definition Formats Reference

Power BI reports use one of two definition formats: **PBIR-Legacy** (single `report.json` file) or **PBIR** (individual files per visual/page in a `definition/` folder). Both formats use `definition.pbir` as the entry point for semantic model binding.

### Format Detection

The Fabric Items API returns the format in `getDefinition` response:
- `"format": "PBIR-Legacy"` → Single `report.json` contains all pages and visuals
- `"format": "PBIR"` → `definition/` folder with structured files per visual

New reports created in the Fabric Service default to PBIR. Existing reports are auto-converted to PBIR when edited in the Service (unless opted out via tenant setting). PBIR will become the only supported format at GA.

### definition.pbir (Common to Both Formats)

The `definition.pbir` file is **always required** and defines the semantic model binding. Two schema versions exist:

**Version 2 (Recommended for Fabric REST API deployments):**
```json
{
  "$schema": "https://developer.microsoft.com/json-schemas/fabric/item/report/definitionProperties/2.0.0/schema.json",
  "version": "4.0",
  "datasetReference": {
    "byConnection": {
      "connectionString": "semanticmodelid=<SEMANTIC-MODEL-UUID>"
    }
  }
}
```
When deploying via Fabric REST API, only `semanticmodelid=<UUID>` is needed in `connectionString`. The server auto-resolves workspace/name.

**Version 1 (Legacy, full connection details):**
```json
{
  "$schema": "https://developer.microsoft.com/json-schemas/fabric/item/report/definitionProperties/1.0.0/schema.json",
  "version": "4.0",
  "datasetReference": {
    "byConnection": {
      "connectionString": "Data Source=powerbi://api.powerbi.com/v1.0/myorg/<WorkspaceName>;initial catalog=\"<ModelName>\";integrated security=ClaimsToken;semanticmodelid=<UUID>",
      "pbiServiceModelId": null,
      "pbiModelVirtualServerName": "sobe_wowvirtualserver",
      "pbiModelDatabaseName": "<SEMANTIC-MODEL-UUID>",
      "connectionType": "pbiServiceXmlaStyleLive",
      "name": "EntityDataSource"
    }
  }
}
```

**Local path reference (PBIP only, not for API deployment):**
```json
{
  "version": "4.0",
  "datasetReference": {
    "byPath": {
      "path": "../Sales.Dataset"
    }
  }
}
```

| Version | Supported formats |
|---------|-------------------|
| 1.0     | PBIR-Legacy only (`report.json`) |
| 4.0+    | PBIR-Legacy (`report.json`) or PBIR (`definition/` folder) |

### PBIR-Legacy Format (`report.json`)

A single JSON file containing ALL report pages, visuals, filters, and formatting. Not publicly documented for editing — modifications may break on Desktop reload. Used by `fabio report update-definition --file <pbir> --report-json <report.json>`.

#### File Structure (API parts)
```
definition.pbir          # Semantic model binding (always required)
report.json              # All pages + visuals in one file
.platform                # Git integration metadata
```

#### report.json Top-Level Structure
```json
{
  "config": "<JSON-string: version, theme, activeSectionIndex>",
  "layoutOptimization": 0,
  "resourcePackages": [],
  "sections": [
    {
      "name": "ReportSection",
      "displayName": "Page Title",
      "displayOption": 1,
      "width": 1280.0,
      "height": 720.0,
      "ordinal": 0,
      "config": "<JSON-string: name, layouts>",
      "filters": "[]",
      "visualContainers": [ ... ]
    }
  ]
}
```

#### visualContainers[] Entry (PBIR-Legacy)
```json
{
  "x": 30.0,
  "y": 20.0,
  "z": 1000,
  "width": 250.0,
  "height": 110.0,
  "config": "<JSON-string: see Visual Config below>",
  "filters": "[]",
  "tabOrder": 0
}
```
- `x`, `y`: position on page canvas (pixels)
- `z`: stacking order (higher = on top)
- `width`, `height`: visual dimensions
- `config`: JSON-encoded string containing the visual definition
- `filters`: JSON-encoded array of visual-level filters
- `tabOrder`: keyboard navigation order

#### Visual Config Structure (PBIR-Legacy, inside `config` string)
```json
{
  "name": "unique_visual_name",
  "layouts": [{"id": 0, "position": {"x": 30, "y": 20, "z": 1000, "width": 250, "height": 110, "tabOrder": 0}}],
  "singleVisual": {
    "visualType": "barChart",
    "projections": {
      "Category": [{"queryRef": "TableName.columnName"}],
      "Y": [{"queryRef": "TableName.MeasureName"}]
    },
    "objects": {},
    "dataTransforms": {
      "projectionOrdering": {"Category": [0], "Y": [1]},
      "queryMetadata": {
        "Select": [
          {"Restatement": "columnName", "Name": "TableName.columnName", "Type": 1},
          {"Restatement": "MeasureName", "Name": "TableName.MeasureName", "Type": 2}
        ]
      },
      "selects": [
        {"displayName": "columnName", "queryName": "TableName.columnName", "roles": {"Category": true}, "type": {"category": null, "underlyingType": 1}},
        {"displayName": "MeasureName", "queryName": "TableName.MeasureName", "roles": {"Y": true}, "type": {"category": null, "underlyingType": 260}}
      ]
    }
  }
}
```

#### queryRef Format
- Columns: `TableName.columnName` (e.g., `Sales Summary.country`)
- Measures: `TableName.MeasureName` (e.g., `Sales Summary.Total Revenue`)
- Must match semantic model table/column/measure names exactly (case-sensitive)

#### dataTransforms Type Values
| Type | underlyingType | Description |
|------|---------------|-------------|
| 1    | 1             | Text/categorical (columns) |
| 2    | 260           | Numeric/measure/aggregate |

#### Projection Role Names by Visual Type
| visualType | Roles |
|------------|-------|
| `card` | `Values` (single measure or column) |
| `multiRowCard` | `Values` (multiple fields) |
| `barChart` | `Category` + `Y` |
| `columnChart` | `Category` + `Y` |
| `lineChart` | `Category` + `Y` (+ optional `Series`) |
| `pieChart` | `Category` + `Y` |
| `donutChart` | `Category` + `Y` |
| `tableEx` | `Values` (array of columns) |
| `matrix` | `Rows` + `Columns` + `Values` |
| `map` | `Category` (location) + `Size` + `Color` |
| `scatterChart` | `Category` + `X` + `Y` + `Size` |
| `slicer` | `Values` |
| `kpi` | `Indicator` + `TrendAxis` + `Goal` |

### PBIR Format (`definition/` folder)

A structured folder with individual JSON files per visual, page, and bookmark. Publicly documented with JSON schemas. Supports external editing and merge-friendly diffs.

#### File Structure (API parts)
```
definition.pbir                              # Semantic model binding
definition/
├── version.json                             # Required: PBIR version
├── report.json                              # Required: report-level settings
├── reportExtensions.json                    # Optional: report-level measures
├── pages/
│   ├── pages.json                           # Page ordering and active page
│   └── <pageName>/
│       ├── page.json                        # Required: page settings
│       └── visuals/
│           └── <visualName>/
│               ├── visual.json              # Required: visual definition
│               └── mobile.json              # Optional: mobile layout
└── bookmarks/
    ├── bookmarks.json                       # Bookmark ordering/groups
    └── <bookmarkName>.bookmark.json         # Individual bookmark state
.platform                                    # Git integration metadata
```

#### definition/version.json
```json
{
  "$schema": "https://developer.microsoft.com/json-schemas/fabric/item/report/definition/versionMetadata/1.0.0/schema.json",
  "version": "4.0.0"
}
```
Note: `version` must match `^[1-9][0-9]*\.(0|[1-9][0-9]*)\.0$` (semver with trailing `.0`).

#### definition/report.json (PBIR — NOT the same as PBIR-Legacy report.json)
```json
{
  "$schema": "https://developer.microsoft.com/json-schemas/fabric/item/report/definition/report/1.0.0/schema.json",
  "layoutOptimization": "None",
  "themeCollection": {
    "baseTheme": {
      "name": "CY24SU06",
      "reportVersionAtImport": "5.55",
      "type": "SharedResources"
    }
  },
  "annotations": [
    {"name": "defaultPage", "value": "<pageName>"}
  ]
}
```

#### definition/pages/pages.json
```json
{
  "$schema": "https://developer.microsoft.com/json-schemas/fabric/item/report/definition/pagesMetadata/1.0.0/schema.json",
  "pageOrder": ["page1Name", "page2Name"],
  "activePageName": "page1Name"
}
```

#### definition/pages/<pageName>/page.json
```json
{
  "$schema": "https://developer.microsoft.com/json-schemas/fabric/item/report/definition/page/1.2.0/schema.json",
  "name": "salesOverview",
  "displayName": "Sales Overview",
  "displayOption": "FitToPage",
  "height": 720,
  "width": 1280
}
```

**displayOption values**: `FitToPage`, `FitToWidth`, `ActualSize`

#### definition/pages/<pageName>/visuals/<visualName>/visual.json
```json
{
  "$schema": "https://developer.microsoft.com/json-schemas/fabric/item/report/definition/visualContainer/2.0.0/schema.json",
  "name": "barByCountry",
  "position": {
    "x": 30,
    "y": 150,
    "z": 3000,
    "width": 580,
    "height": 380,
    "tabOrder": 2000
  },
  "visual": {
    "visualType": "barChart",
    "query": {
      "queryState": {
        "Category": {
          "projections": [
            {
              "field": {
                "Column": {"Expression": {"SourceRef": {"Entity": "Sales Summary"}}, "Property": "country"}
              },
              "queryRef": "Sales Summary.country"
            }
          ]
        },
        "Y": {
          "projections": [
            {
              "field": {
                "Measure": {"Expression": {"SourceRef": {"Entity": "Sales Summary"}}, "Property": "Total Revenue"}
              },
              "queryRef": "Sales Summary.Total Revenue"
            }
          ]
        }
      }
    }
  }
}
```

#### PBIR Field Expression Types (in `field` property)

**Column reference:**
```json
{"Column": {"Expression": {"SourceRef": {"Entity": "TableName"}}, "Property": "columnName"}}
```

**Measure reference:**
```json
{"Measure": {"Expression": {"SourceRef": {"Entity": "TableName"}}, "Property": "measureName"}}
```

**Aggregation (e.g., SUM of a column):**
```json
{"Aggregation": {"Expression": {"Column": {"Expression": {"SourceRef": {"Entity": "TableName"}}, "Property": "columnName"}}, "Function": 0}}
```
Aggregation Function values: 0=Sum, 1=Avg, 2=Count, 3=Min, 4=Max, 5=CountNonNull, 6=Median, 7=StandardDeviation, 8=Variance

#### PBIR Naming Convention
- Page/visual/bookmark folder names default to 20-char unique IDs (e.g., `90c2e07d8e84e7d5c026`)
- Can be renamed to human-friendly names (letters, digits, underscores, hyphens)
- The `name` property inside each JSON must match the folder name and be unique

#### PBIR Annotations
Custom name-value pairs for external tools (ignored by Power BI Desktop):
```json
"annotations": [{"name": "myCustomKey", "value": "myCustomValue"}]
```
Supported on `visual.json`, `page.json`, and `report.json`.

### Key Differences Between Formats

| Aspect | PBIR-Legacy | PBIR |
|--------|-------------|------|
| File structure | Single `report.json` | `definition/` folder tree |
| Visual definition | JSON string in `visualContainers[].config` | `visual.json` per visual |
| Field binding | `projections` + `dataTransforms` | `query.queryState` with semantic expressions |
| Schema validation | No public schema | Full JSON schemas with IntelliSense |
| External editing | Not supported (may break) | Officially supported |
| Merge conflicts | Entire report in one file | Per-visual file diffs |
| Size limits | N/A | 1000 pages, 1000 visuals/page, 300MB total |
| Future | Deprecated at GA | Only supported format at GA |
| API export format | Matches what's stored in service | Matches what's stored in service |

### Fabric REST API Usage

**Creating a report (both formats):**
```
POST /workspaces/{ws}/reports
Body: {"displayName": "My Report", "definition": {"parts": [...]}}
```

**Updating definition (both formats):**
```
POST /workspaces/{ws}/reports/{id}/updateDefinition
Body: {"definition": {"parts": [...]}}
```

Required parts depend on format:
- **PBIR-Legacy**: `definition.pbir` (always required) + `report.json`
- **PBIR**: `definition.pbir` + `definition/version.json` + `definition/report.json` + `definition/pages/pages.json` + page/visual files

**fabio CLI commands:**
```bash
# Create report bound to semantic model (auto-generates blank definition)
fabio report create --workspace $WS --name "My Report" --dataset $SEMANTIC_MODEL_ID

# Update with visuals (PBIR-Legacy)
fabio report update-definition --workspace $WS --id $REPORT_ID \
  --file definition.pbir --report-json report.json

# Get definition (returns format + all parts base64-encoded)
fabio report get-definition --workspace $WS --id $REPORT_ID
```

### JSON Schema URLs (PBIR)
- Visual container: `https://developer.microsoft.com/json-schemas/fabric/item/report/definition/visualContainer/2.0.0/schema.json`
- Visual configuration: `https://developer.microsoft.com/json-schemas/fabric/item/report/definition/visualConfiguration/2.0.0/schema-embedded.json`
- Page: `https://developer.microsoft.com/json-schemas/fabric/item/report/definition/page/1.2.0/schema.json`
- Semantic query: `https://developer.microsoft.com/json-schemas/fabric/item/report/definition/semanticQuery/1.2.0/schema.json`
- Report: `https://developer.microsoft.com/json-schemas/fabric/item/report/definition/report/1.0.0/schema.json`
- definition.pbir: `https://developer.microsoft.com/json-schemas/fabric/item/report/definitionProperties/2.0.0/schema.json`
- All schemas: `https://github.com/microsoft/json-schemas/tree/main/fabric/item/report/definition`

## Git Integration API Behaviors Discovered

- **Update-from-Git accepts per-item definition options keyed by logical ID**: `POST /workspaces/{ws}/git/updateFromGit` accepts `options.itemOptionsByLogicalId`, an array of `{"logicalId":"<uuid>","options":{...}}`; each logical ID may appear at most once. `fabio git pull --item-options <JSON|@file>` validates the UUIDs, object-valued options, and uniqueness before sending. This composes with `options.allowOverrideItems`.
- **File-detail status and file-level commits**: `GET /workspaces/{ws}/git/status?includeFilesDetails=true` adds optional `fileChanges` arrays to item changes. Each file has a root-relative forward-slash `path`, optional `workspaceChange`/`remoteChange`, and required `conflictType`. `POST .../git/commitToGit` now supports `mode: "FileLevelSelective"` with `itemsWithFileSelection`. Each entry identifies the item by `objectId` or `logicalId` and has optional `selectedFiles`; null/empty commits every file in that item. Selected paths cannot start with `/` or a drive prefix such as `C:`, use backslashes, name directories, contain wildcards or empty/whitespace-only segments, or end a segment with dot/whitespace.
- **GitHub provider REQUIRES credentials**: `fabio git connect --provider github` ALWAYS requires `--connection-id` pointing to a pre-configured `GitHubSourceControl` connection. Without it, returns: `"The property myGitCredentials is required for the GitProviderType GitHub."`. Azure DevOps can use "Automatic" credentials without a connection ID.
- **Fabric Git does NOT track table data**: Delta tables created via `load-table` are NOT version-controlled. Only item definitions (`.platform`, metadata files, notebook code) are tracked. `git status` shows NO changes after creating a table. CI/CD best practice: version-control the Notebook/Pipeline that creates the table.
- **Lakehouse definition does NOT include table schema**: `lakehouse.metadata.json` remains `{}` even after tables are created. The definition only tracks: `.platform` (type metadata), `alm.settings.json` (shortcuts/data access roles config), `shortcuts.metadata.json`.
- **Git status API is LRO-aware**: `GET /workspaces/{ws}/git/status` uses the LRO pattern. Returns `{"changes": [...], "workspaceHead": "<sha>", "remoteCommitHash": "<sha>"}`.
- **Initialize strategy for new workspaces**: Use `prefer-workspace` when connecting a workspace with existing items to an empty repo. Use `prefer-remote` when the repo already has content to pull into the workspace.
- **Commit auto-fetches workspaceHead**: The commit API requires `workspaceHead` but fabio auto-fetches it from `git status` if not provided. Agents don't need to track it manually.
- **Item naming in git**: Folders use `{DisplayName}.{ItemType}` convention: `SalesLakehouse.Lakehouse`, `CreateSalesTable.Notebook`.
- **Notebook format in git**: `{Name}.Notebook/.platform` + `{Name}.Notebook/notebook-content.py`. Cell separators: `# CELL ********************`.
- **ObjectId vs LogicalId**: First commit assigns only `objectId`. After commit, items gain a `logicalId` (stored in `.platform`) for cross-workspace portability.
- **remoteChange is null**: When there's no remote change, the field is `null` (not `"None"`), but `workspaceChange` uses string values like `"Added"`, `"Modified"`, `"None"`.
- **Git connection state**: `fabio git connection-show` returns `gitConnectionState: "ConnectedAndInitialized"` with `gitSyncDetails.head` and `lastSyncTime`.
- **Commit is LRO**: Returns 202 with operation ID. With `--wait`, polls until `Succeeded`/`Failed`. Returns `percentComplete: 100` on success.
- **Full CI/CD workflow via fabio**: Validated complete flow: `workspace create` → `workspace assign-capacity` → `lakehouse create` → `git connect` → `git init` → `git commit` → (create items) → `git commit`.
- **Azure DevOps cross-service identity requirement**: Fabric's git integration uses the authenticated user's identity to access Azure DevOps. The user (OID from the Fabric token) must be a member of the Azure DevOps organization AND have at least Contributor access to the project/repo. Without this, `git connect` returns `InsufficientPrivileges` (403) — the error looks like a workspace permission issue but is actually Azure DevOps rejecting the identity.
- **Azure DevOps org must share the same AAD tenant**: The Azure DevOps organization must be backed by (connected to) the same Azure AD tenant as the Fabric workspace. Cross-tenant git integration is not supported with "Automatic" credentials.
- **`directoryName` is required in the connect body**: The Fabric API rejects `git connect` without a `directoryName` field in `gitProviderDetails`. The CLI defaults to `"/"` (repo root). Omitting it returns `InvalidInput: The DirectoryName field is required.`
- **Azure DevOps "Automatic" credentials work without connection ID**: Unlike GitHub (which always requires `--connection-id`), Azure DevOps uses the caller's OAuth token directly to access repos. No pre-configured Fabric connection is needed. The Fabric service requests Azure DevOps access on behalf of the user transparently.
- **Azure DevOps permission propagation delay**: After adding a user to an Azure DevOps org/project, it may take 5-10 seconds for permissions to propagate. Fabric's git connect can fail with 403 immediately after granting access.
- **One repo can be connected to multiple workspaces**: Different Fabric workspaces can connect to the same Azure DevOps repo and branch (same `directoryName`). Each workspace maintains independent sync state. Useful for CI/CD workspace per environment pattern.

## Cross-Database Query Behaviors Discovered
- **Lakehouse SQL endpoint supports three-part naming**: From a lakehouse SQL endpoint, you can query other databases in the same workspace using `[DatabaseName].[schema].[table]` syntax. Example: `SELECT * FROM SalesDB.dbo.orders` works from the ProductCatalog lakehouse SQL endpoint.
- **SQL Database does NOT support three-part naming**: Fabric SQL Database (`.database.fabric.microsoft.com`) rejects cross-database references with error 40515: "Reference to database and/or server name is not supported in this version of SQL Server."
- **Cross-database direction is one-way**: Lakehouse/Warehouse SQL endpoint → SQL Database works. SQL Database → Lakehouse/Warehouse does NOT work.
- **Warehouse and Lakehouse can cross-query each other**: Both share the same `.datawarehouse.fabric.microsoft.com` TDS endpoint and can query any database visible in `sys.databases` (all lakehouses, warehouses, and SQL Databases in the same workspace).
- **Practical pattern for cross-database analytics**: Use the lakehouse SQL endpoint as the query hub. It can JOIN local Delta tables with SQL Database tables in a single query: `SELECT l.col FROM dbo.local_table l JOIN SqlDb.dbo.remote_table r ON l.id = r.id`.
- **Date columns from cross-DB queries**: TDS returns date columns as "N days since 0001-01-01" format when crossing database boundaries. May need client-side conversion.
- **SQL Database requires F4+ capacity**: On F2 capacity, SQL Database TDS connections fail with error 18456 State 240 ("Validation of user's permissions failed"). This is not a permissions issue — it's insufficient compute to serve the TDS endpoint. F4 resolves the issue completely.
- **SQL Database auto-creates a SQLEndpoint item**: Creating a SQL Database automatically creates a companion SQLEndpoint item with the same display name. This is the mirrored read-only analytics endpoint.
- **Initial catalog must be set explicitly**: Fabric TDS connection strings from the REST API contain only the server hostname (no `database=` or `Initial Catalog=`). The TDS client must set the initial catalog to the item's `displayName` to connect to the correct database context. Without it, the server defaults to an arbitrary database in the workspace.

## KQL Queryset API Behaviors Discovered
- **Definition uses `RealTimeQueryset.json`** (NOT `RawQueryset.kql`): The definition part path is `RealTimeQueryset.json` containing a JSON object with `queryset.version`, `queryset.dataSources[]`, and `queryset.tabs[]`.
- **Empty queryset returns `{}`**: A newly created queryset has `RealTimeQueryset.json` with payload `e30=` (base64 for `{}`). Must check for empty object before attempting to run.
- **Data source type: `Fabric` for a Fabric-hosted KQL database (NOT `AzureDataExplorer`)**: An earlier note claimed the `type` field is always `"AzureDataExplorer"`. That is WRONG for a Fabric Eventhouse KQL database — the portal (and a working authored definition) uses `type:"Fabric"` with `databaseItemId` (the KQL DB's item GUID) + `databaseItemName` (its display name), NOT `databaseName`. Authoring a data source as `type:"AzureDataExplorer"`/`type:"KustoDatabase"` with a `databaseName` is rejected by `updateDefinition` with `InvalidArtifactDefinitionFormat` for a Fabric-hosted KQL database. `type:"AzureDataExplorer"` + `databaseName` remains valid only for an external Azure Data Explorer cluster.
- **Database name is `databaseItemName` on a Fabric data source (run bug)**: `kql-queryset run` originally read only `dataSource.databaseName`; a `type:"Fabric"` data source has no `databaseName` (the name is `databaseItemName`), so the name resolved to empty and Kusto silently fell back to `NetDefaultDB`, failing every run with `BadRequest_EntityNotFound: Entity ID 'NetDefaultDB'`. Fixed to read `databaseName` OR `databaseItemName`.
- **clusterUri for Fabric Eventhouse**: Uses the Kusto query URI format `https://<id>.<region>.kusto.fabric.microsoft.com`. This is the same URI used for direct KQL database queries. For `add-tab`, fabio resolves it from the KQL DB's `properties.queryServiceUri` (GET `/kqlDatabases/{id}`).
- **Tab content uses literal `\n`**: In the JSON definition, KQL query newlines are stored as literal `\n` characters within the string (not `\\n` escape sequences). Multi-line queries work correctly.
- **Tab selection is case-insensitive by title**: The portal stores tab titles as-is, but `kql-queryset run` matches case-insensitively for agent ergonomics.
- **No server-side run API exists**: KQL Querysets have no Jobs API or `/run` endpoint. Execution requires client-side: get definition → extract tab content → POST to Kusto REST API.
- **getDefinition is LRO**: Like other Fabric definition APIs, `POST .../getDefinition` returns 202 and requires polling.
- **updateDefinition is LRO**: Returns 202 with empty body on success (after polling). The response body from LRO completion is empty/null.
- **Server normalizes CRLF**: If you upload a definition with LF line endings, the server may return it with CRLF (`\r\n`). Decode must handle both.
- **Multiple data sources supported**: A queryset can reference multiple clusters/databases. Each tab has a `dataSourceId` field linking to a specific data source.
- **`add-tab` authoring helper (read-modify-write)**: `kql-queryset add-tab` builds a query tab bound to a Fabric KQL database without hand-crafting `RealTimeQueryset.json`. It GETs the KQL DB for `queryServiceUri`/`displayName`, decodes the current definition (empty `{}` → fresh `queryset` skeleton with `version:"1.0.0"`), reuses an existing `type:"Fabric"` data source matching the `databaseItemId` (else appends one with a new UUID), appends `{id, title, content, dataSourceId}` to `tabs[]`, and pushes the whole definition back via `updateDefinition`. Additive (existing tabs preserved), so `mutates:true`/`destructive:false`; the dry-run guard fires before any network call.

## GraphQL API Behaviors Discovered
- **Wiring to a WAREHOUSE source (`sourceType:"DataWarehouse"`, verified live)**: In addition to the SQL-Database path (which binds to the DB's sibling SQL analytics endpoint with `sourceType:"SqlAnalyticsEndpoint"`), a GraphQL API can bind directly to a **Warehouse**: the `graphql-definition.json` datasource uses `sourceType:"DataWarehouse"` with `sourceItemId` = the WAREHOUSE item id itself (a warehouse IS its own SQL endpoint — no sibling item). Live-validated end-to-end: `graphql-api create` → `update-definition` with `{datasources:[{sourceItemId:<warehouseId>, sourceWorkspaceId, sourceType:"DataWarehouse", objects:[{graphqlType:"Products", sourceObject:"dbo.Products", sourceObjectType:"Table"}]}]}` → the server auto-generates the schema → `graphql-api query --gql '{ products { items { ProductId Name Price } } }'` returns the rows. The bound object still MUST have a primary key (else `DataSourceMetadataNotFoundKeyFieldsEmpty`), and the generated query field is a **Connection** type: `products { items { … } }`, NOT `products { … }` (which errors `The field 'ProductId' does not exist on the type 'ProductsConnection'`). NOTE Fabric Warehouse rejects an inline `PRIMARY KEY` in `CREATE TABLE` (`24584: The PRIMARY KEY keyword is not supported in the CREATE TABLE statement in this edition`) — add it with a separate `ALTER TABLE … ADD CONSTRAINT … PRIMARY KEY NONCLUSTERED (col) NOT ENFORCED`.
- **Query endpoint**: `POST /workspaces/{ws}/graphqlApis/{id}/graphql` with body `{"query": "...", "variables": {...}, "operationName": "..."}`.
- **Scope is standard Fabric scope**: Uses `https://api.fabric.microsoft.com/.default` (same as all Fabric APIs, NOT a GraphQL-specific scope).
- **Response envelope**: Returns `{"data": {...}}` on success, `{"errors": [...]}` on failure, or both for partial results.
- **Introspection blocked by default**: `__schema` and `__type` introspection queries return a security error unless explicitly enabled in tenant settings.
- **Definition format**: `graphql-definition.json` with `datasources[]` array. Each datasource has `sourceItemId`, `sourceWorkspaceId`, `sourceType` (e.g., `SqlAnalyticsEndpoint`, `Warehouse`), and `objects[]` with field mappings.
- **updateDefinition is LRO**: Returns 202 and must be polled. Creating a GraphQL API with a datasource requires the LRO pattern.
- **sourceType values**: `SqlAnalyticsEndpoint` (for lakehouses), `Warehouse`, `SqlDatabase`. The source item ID is the SQL analytics endpoint ID (not the lakehouse/warehouse item ID directly).
- **Object field mappings**: Each object in `objects[]` maps GraphQL types to source table columns. Field names are auto-generated from table column names.
- **No schema.graphql in initial definition**: Newly created GraphQL APIs have no `schema.graphql` part until a datasource is configured and the schema is generated.
- **Wiring a GraphQL API to a SQL source (reverse-engineered live reproducing the SQL DB E2E tutorial, Aug 2026)**: To connect the API to data you push a `graphql-definition.json` part (the datasource BINDING) — the server then AUTO-GENERATES `schema.graphql` from the bound objects. Pushing a lone `schema.graphql` fails `ALM.MissingDefinitionParts: Missing ALM definition file graphql-definition.json`. Exact object shape (each `datasources[].objects[]` entry): `{graphqlType, sourceObject:"schema.table", sourceObjectType:"Table"|"View"}` — omitting these fails `ALM.InvalidDefinitionMissingRequiredProperties: … 'graphqlType', 'sourceObject', 'sourceObjectType'`. **`sourceType` accepts `SqlAnalyticsEndpoint`** (verified) for a lakehouse SQL endpoint, a warehouse, AND a Fabric SQL database — for a SQL database, `sourceItemId` is the DB's AUTO-CREATED SQL analytics endpoint item id (the sibling `SQLEndpoint` item, provisioned asynchronously a minute after the DB), NOT the `SQLDatabase` item id; **`sourceType:"SqlDatabase"` is REJECTED** (`ALM.InvalidDefinitionInvalidPropertyType` on `sourceType`). **The bound object MUST have a primary key** — a keyless view fails `DataSourceMetadataNotFoundKeyFieldsEmpty` (the tutorial's aggregate view can't be exposed; a keyed table can). The object's SCHEMA must already be mirrored to the SQL analytics endpoint (Fabric SQL DB → SQL analytics endpoint mirroring; schema syncs in ~1 min, data shortly after). The generated query field is the pluralized/camelCased type (`Widget` → `query { widgets { items { WidgetID Name Qty } } }`). fabio's `graphql-api update-definition --file` was FIXED to accept a full definition envelope (via `definition_spec::build_update_definition_body`) — previously it always wrapped the file as a single `schema.graphql`, so it could NOT push a `graphql-definition.json` binding and thus could not wire an API to a source. Live-validated end-to-end: create SQL DB → keyed table → mirror → wire → `graphql-api query` returns the rows (`graphql_api_wire_to_sql_database_and_query`).

## Warehouse API Behaviors Discovered
- **Workspace-wide warehouse connection mode (Dec 2026 spec, Preview)**: `GET /workspaces/{workspaceId}/warehouses/settings` returns `{"connectionMode":"Proxy|Direct"}` and works even when the workspace contains no warehouse or SQL analytics endpoint. `POST .../warehouses/settings/setConnectionMode` with `{"connectionMode":"Proxy|Direct"}` changes the mode synchronously and idempotently; existing SQL connections keep their current route and only newly opened connections use the new mode. For `Direct`, the spec documents a Warehouse prerequisite (`NoWarehouseInWorkspace`; a SQL analytics endpoint alone is insufficient), followed by workspace private link (`WorkspacePrivateLinkRequired`). Switching to `Proxy` has no prerequisites. Fabio exposes `warehouse get-settings` and `warehouse set-connection-mode`.
  - **Live rollout difference**: A disposable workspace without a warehouse or configured private link accepted `Direct`, GET returned `Direct`, and restoring `Proxy` was also confirmed by GET. This verifies the setting only. The documented prerequisites still apply when establishing a Direct SQL connection; a successful settings write does not prove routing or connectivity.
- **A zero-row TDS SELECT is a result set, not "no result set" (rendering bug fixed)**: `queries-history --label X` (and every TDS list/insight command) misrendered a legitimately-empty result as the scalar `{"data":{"rows_affected":0,"message":"…no result set returned."}}` instead of `{"data":[],"count":0}`, because `execute_and_render_sql` branched on `all_rows.is_empty()`. The correct discriminator is **whether the driver returned a result set at all**: `get_current_resultset()` returns `Some(rs)` with column metadata for ANY `SELECT` (even 0-row), and `None` for DDL/DML (`CREATE`/`INSERT`/`UPDATE`) — so `columns` is non-empty for a SELECT and empty for DDL/DML. Fixed via `tds_utils::produced_result_set(&columns)`. Verified live reproducing the Data Warehouse "data clustering" tutorial: `CLUSTER BY` CTAS + `OPTION (LABEL='Regular'|'Clustered')` labeled queries, then `queries-history --label Regular` → `{"data":[],"count":0}` (was the scalar message); a non-empty SELECT is unchanged; `UPDATE … WHERE 1=0` still returns the no-result-set message. Note: `queryinsights.exec_requests_history` populates asynchronously (up to ~15 min after the first queries on a fresh warehouse) — it briefly returns `Invalid object name 'queryinsights.exec_requests_history'`, which is initialization lag, not a fabio bug.
- **`create --collation` sets the warehouse collation (verified live)**: `CreateWarehouseRequest.creationPayload.collationType` sets the database collation at create time. Valid values: `Latin1_General_100_BIN2_UTF8` (case-sensitive/binary, the default) and `Latin1_General_100_CI_AS_KS_WS_SC_UTF8` (case-insensitive, accent-sensitive). `warehouse create --collation Latin1_General_100_CI_AS_KS_WS_SC_UTF8` → live-verified via `SELECT DATABASEPROPERTYEX(DB_NAME(),'Collation')` that the new warehouse's DB collation is the requested value. Create-time only (collation can't be changed after). Optional; omitting it uses the default case-sensitive collation.
- **`statistics-update`/`statistics-delete` were completely broken — they ignored the OWNING table (found & fixed live)**: A statistic is a per-TABLE object, so `UPDATE STATISTICS <table> (<stat>)` and `DROP STATISTICS <schema>.<table>.<stat>` BOTH require the owning table name — but `warehouse statistics-update`/`statistics-delete` (and the identical `sql-database` pair) emitted `UPDATE STATISTICS [<name>]` / `DROP STATISTICS [<name>]`, treating the STATISTIC name as a TABLE name. Live result: `statistics-update --name stat_id` → `Table 'stat_id' does not exist`; `statistics-delete --name stat_id` → a syntax error (DROP needs `object.statistic`). Both commands take only `--name` (no `--table`), so the fix resolves the owning table at runtime the same way `statistics-show` already did — via `sys.stats s JOIN sys.tables t ON s.object_id = t.object_id WHERE s.name = N'<name>'` — then runs the DDL through `sp_executesql` (the object name can't be a variable in `UPDATE`/`DROP STATISTICS`), with `RAISERROR` when the statistic isn't found. Shared builders `tds_utils::build_update_statistics_sql`/`build_drop_statistics_sql` (unit-tested for table-resolution + `'`→`''` escaping) back all four commands. Live-verified end-to-end on a warehouse: create `stat_id2` on `t.id` → `statistics-update` → `updated` → `statistics-delete` → `deleted` → gone from `statistics-list`. (`sql-database` uses the byte-identical shared builder.)
- **Restore points — request-body + rendering bugs found & fixed (verified live against the spec + tenant)**: (1) `create-restore-point` AND `update-restore-point` sent `{restorePointLabel}`, but the API's `Create`/`UpdateRestorePointRequest` is `{displayName, description}` — the label field is NOT in the schema and was silently ignored, so `--name` did nothing (every restore point was named the default "Restore point", live-confirmed). Both fixed to send `displayName` (+ a new `--description`). The create returns `201` with the `RestorePoint` OR `202` (async) with an EMPTY body; fabio now uses `poll:true` and, if the result lacks an `id`, re-fetches the list and returns the newest restore point (max id — ids are creation-time epochs) so an agent always gets an id back (previously it returned `{"data":null}`). (2) `restore-to-point` (`POST /restorePoints/{id}/restore`) takes **NO request body** — only the restore-point id in the path (restore is IN-PLACE). fabio was REQUIRING a bogus `--name` and sending `{restoreToWarehouseName}` the server ignores; removed `--name`, now sends an empty body and reports `{status:"restored"}` on the empty async response. (3) `list-restore-points` rendered a `restorePointLabel`/`createdDateTime` column pair that don't exist in the response (always empty) — fixed to the real fields `displayName`/`creationMode`/`description`. The restore-point object shape is `{id (epoch-ms string), displayName, description, creationMode ("UserDefined"), creationDetails:{eventDateTime, eventInitiator}}`. NOTE the restore operation itself needs an elevated tenant scope (a device-code token can hit `FORBIDDEN: InsufficientScopes`), but the create/update/label/list/response fixes are fully live-verified.
- **Configurable data retention (verified live)**: the warehouse time-travel/data-retention window is set via T-SQL (NOT a REST API): `ALTER DATABASE CURRENT SET TIME_TRAVEL_RETENTION_PERIOD = <N> DAYS` (valid 1–120; default 30). Read it back with `SELECT time_travel_retention_period_days FROM sys.databases WHERE name = DB_NAME()`. This window governs time travel (`FOR TIMESTAMP AS OF`), table clones, restore points, and warehouse snapshots. Verified live end-to-end (set 45 → read 45 → restore 30). DECREASING is irreversible — a background GC permanently removes history older than the new window (increasing again can't recover it). `fabio warehouse get-retention`/`set-retention --days <N>` wrap this over the existing warehouse TDS path. Warehouse-only: the Lakehouse SQL analytics endpoint is read-only (can't `ALTER DATABASE`), and SQL Database is a different engine.
- **Connection string format**: `<unique-id>.datawarehouse.fabric.microsoft.com` — no port, no protocol prefix. TDS client connects via port 1433 (default).
- **Views appear in INFORMATION_SCHEMA.TABLES**: Both tables and views show up. Distinguish via `TABLE_TYPE` column (`BASE TABLE` vs `VIEW`).
- **System views are visible**: `queryinsights.*` and `sys.*` views appear alongside user objects. Filter with `WHERE TABLE_SCHEMA = 'dbo'` for user objects only.
- **Date/time columns via TDS render as proper ISO-8601 (fixed — was "N days since 0001-01-01")**: TDS temporal columns arrive from the mssql-rs crate as raw internal representations (a DATE is a day-count since 0001-01-01; the crate's `time_nanoseconds` field is actually **100-ns ticks**, not nanoseconds; DATETIMEOFFSET stores the datetime2 in UTC + a separate offset). fabio previously emitted these raw (`DATE` → `"739630 days since 0001-01-01"`; legacy `DATETIME` used a naive `1900 + days/365` approximation that produced WRONG dates; `DATETIME2`/`DATETIMEOFFSET`/`SMALLDATETIME`/`TIME` all showed raw day counts or 100×-too-small times). Now `column_value_to_json` (`tds_utils.rs`) converts every temporal type with chrono to readable ISO-8601: DATE → `2026-01-15`; DATETIME2 → `2026-01-15T14:30:45.123456700` (multiplies the 100-ns ticks by 100); DATETIME/SMALLDATETIME base off 1900-01-01; DATETIMEOFFSET adds the offset back to show the LOCAL time (`2026-01-15T14:30:45.000000000+05:30`). Pure helpers `ce_date`/`date_1900`/`time_from_nanos`/`fmt_datetime2`/`fmt_datetimeoffset` are unit-tested; all types live-validated over `warehouse query`. Affects EVERY TDS result (warehouse/sql-database/sql-endpoint/lakehouse). NOTE chrono's fractional-second format supports only `%.3f`/`%.6f`/`%.9f` — `%.7f` panics.
- **Date columns via TDS (legacy note, superseded above)**: historically came through as "N days since 0001-01-01"; now converted client-side.
- **Time-travel `FOR TIMESTAMP AS OF` literal needs 3 fractional-second digits (tutorial-reproduction finding)**: Warehouse time travel (`SELECT … FROM t OPTION (FOR TIMESTAMP AS OF '<datetime>')`) requires the datetime literal to use millisecond (3-digit fractional) precision, e.g. `'2026-08-07T19:03:00.770'`. A full 7-digit ISO-8601 literal (T-SQL `CONVERT(..., 126)`, `SYSUTCDATETIME()`) fails with `Sql Error 241: Conversion failed when converting date and/or time from character string`. Agents composing a time-travel query via `warehouse query` should truncate the captured timestamp to milliseconds. RLS + time travel are otherwise fully reproducible over `warehouse query` (live-validated: RLS filter policy ON→caller's rows only, OFF→all rows; time travel returns the pre-DELETE row count).
- **Cross-workspace queries NOT supported**: Three-part naming only works within the same workspace. Cross-workspace requires explicit data copy or shortcuts.
- **SHOWPLAN_XML via TDS**: `SET SHOWPLAN_XML ON` followed by the query returns the estimated execution plan as an XML result set instead of executing the query. Works on Warehouse, Lakehouse SQL Endpoint, and SQL Database. Safe for DDL/DML (never executed). Must execute `SET SHOWPLAN_XML ON` as a separate batch before the query, then `SET SHOWPLAN_XML OFF` afterward for cleanup.
- **sys.dm_exec_requests columns on Fabric**: Does NOT have `login_name` column — that's in `sys.dm_exec_sessions`. Available columns include: `session_id`, `status`, `command`, `start_time`, `total_elapsed_time`, `sql_handle`, `plan_handle`. Filter `WHERE status != 'background'` to exclude internal TASK MANAGER sessions.
  - **queryinsights schema views**: `queryinsights.frequently_run_queries` (columns: `last_run_command`, `number_of_runs`, `avg_total_elapsed_time_ms`, `min_run_total_elapsed_time_ms`, `max_run_total_elapsed_time_ms`, `number_of_successful_runs`, `query_hash`), `queryinsights.long_running_queries` (columns: `last_run_command`, `number_of_runs`, `median_total_elapsed_time_ms`, `last_run_total_elapsed_time_ms`, `last_run_start_time`, `query_hash`), `queryinsights.exec_requests_history` (columns include `command`, `status`, `label`, `total_elapsed_time_ms`, `allocated_cpu_time_ms`, `data_scanned_remote_storage_mb`, `data_scanned_memory_mb`, `data_scanned_disk_mb`, `login_name`, `start_time`, `end_time`, `row_count`, `query_hash`, `distributed_statement_id`). All views work on Warehouse, Lakehouse SQL Endpoint, AND Fabric SQL Database (same `queryinsights` schema).
  - **`queries-history` surfaces `label` + data-scanned/CPU columns and supports a `--label` filter (verified live)**: `queries-history` (warehouse/sql-endpoint/lakehouse/sql-database) selects the query `label` and performance columns (`allocated_cpu_time_ms`, `data_scanned_remote_storage_mb/_memory_mb/_disk_mb`) and filters `WHERE label = N'...'` when `--label` is passed. Reproduces the Data Warehouse "data clustering" tutorial's effectiveness check: a query on a plain table tagged `OPTION (LABEL = 'Regular')` vs the `CLUSTER BY` table tagged `OPTION (LABEL = 'Clustered')`, then `queries-history --label Clustered` / `--label Regular` compares them. Live-verified the clustered query used less CPU (87 ms vs 151 ms) and the filter returned exactly the tagged rows. **Query Insights lag**: `queryinsights.*` views are provisioned ASYNCHRONOUSLY — on a brand-new warehouse they don't exist for up to ~10-15 min after the first queries, so `queries-history` (old and new alike) returns `Invalid object name 'queryinsights.exec_requests_history'` until then; not a fabio bug.
 - **`queryinsights.sql_pool_insights` view (verified live)**: SQL Pool Insights logs pool state changes + sustained pressure events for the two built-in SQL pools. Columns (verified via `INFORMATION_SCHEMA.COLUMNS`): `sql_pool_name` (`varchar`, values `SELECT` / `NONSELECT`), `timestamp` (`datetime2`), `max_resource_percentage` (`int`), `is_optimized_for_reads` (`bit`), `is_pool_under_pressure` (`bit`), `cache_cooldown_minutes` (`int`, nullable), `current_workspace_capacity` (`varchar`, e.g. `F8`). Present and queryable on BOTH the Warehouse and the Lakehouse SQL analytics endpoint (confirmed live on both). Surfaced by `warehouse pool-insights` / `sql-endpoint pool-insights` / `lakehouse pool-insights` (each reuses that group's existing insights connection resolver; SQL built by the shared pure `tds_utils::pool_insights_sql`).
- **sys.dm_db_stats_properties NOT supported on Lakehouse SQL Endpoints**: The DMV `sys.dm_db_stats_properties` is NOT available on Lakehouse SQL Endpoints (fails with "DMV not supported"). Use `sys.stats` + `sys.stats_columns` + `sys.tables` for statistics listing instead (works on both surfaces).
- **DBCC SHOW_STATISTICS requires two-argument form**: Syntax is `DBCC SHOW_STATISTICS (table_name, statistics_name)` — the first argument must be the table name (not the statistic name alone). Use a `sys.stats` lookup to resolve the owning table from the statistic name. Returns three result sets (header, density vector, histogram) — TDS returns the first result set (STAT_HEADER) with: `Name`, `Updated`, `Rows`, `Rows Sampled`, `Steps`, `Density`, `Average key length`, `String Index`, `Filter Expression`, `Unfiltered Rows`, `Persisted Sample Percent`.
- **Statistics on Lakehouse SQL Endpoint**: Both `auto_created` and system `ClusteredIndex` statistics exist. User-created statistics require Warehouse (DDL not supported on SQL endpoints). `CREATE STATISTICS`, `UPDATE STATISTICS`, and `DROP STATISTICS` are DW-only operations.

## Semantic Model + Report Creation Workflow
- **DirectQuery to warehouse**: model.bim with `compatibilityLevel: 1604`, partition `mode: "directQuery"`, M expression using `Sql.Database("<connectionInfo>", "<displayName>")`.
- **M expression pattern for warehouse**: `let Source = Sql.Database("server.datawarehouse.fabric.microsoft.com", "WarehouseName"), table = Source{[Schema="dbo",Item="table_name"]}[Data] in table`.
- **Measures in model.bim**: Defined at table level in `measures[]` array with `name` and `expression` (DAX). Works for both Import and DirectQuery models.
- **Report creation with `--dataset`**: Simplest path — generates `definition.pbir` + blank `report.json` automatically. No need to craft definition files manually.
- **Report visuals are fully programmable**: CLI-created reports can include working visuals (cards, bar charts, tables) that render data — no portal interaction needed. The key requirement is including `prototypeQuery` in each visual's `singleVisual` config.
- **Semantic model ID links report to data**: The `definition.pbir` file's `pbiModelDatabaseName` field is the semantic model ID (UUID), not the display name.
- **End-to-end creation order**: Warehouse (data source) → Semantic Model (definition + connection) → Report (bound to semantic model). Each step depends on the previous item's ID.

## EventStream API Behaviors Discovered
- **Lakehouse change-feed source + Business Events destination (Sep 2026 spec)**: `LakehouseChangeFeed` is a new source discriminator with required `workspaceId`, Lakehouse `itemId`, and `tableNames`. The preview currently accepts only `tableNames:["*"]`; individual tables are not supported yet. `BusinessEvents` is a new destination discriminator with required `workspaceId`, Event Schema Set `itemId`, and `businessEventTypeId`, plus optional `inputSerialization`.
- **Eventstream TLS/CDC schema changes (Sep 2026 spec)**: TLS trust/client certificate objects renamed their resource field from `certificate` to `certificateResource` (old definitions using `certificate` must be updated), and `SolacePubSub` now accepts `tlsSettings`. SQL Server-family CDC properties gained `heartbeatIntervalMs`, `heartbeatActionQuery`, and `storeOnlyCapturedTablesDdl`; PostgreSQL gained `heartbeatIntervalMs`; MySQL and Oracle gained `storeOnlyCapturedTablesDdl`.
- **Definition format**: `eventstream.json` contains the topology with `sources`, `destinations`, `streams`, `operators`, and `compatibilityLevel` fields. Separate `eventstreamProperties.json` controls retention and throughput.
- **Definition update is LRO**: `POST .../updateDefinition` returns 202 and requires polling. The response body after LRO completion is empty/null.
- **Source types**: `CustomEndpoint`, `AzureEventHub`, `AzureIoTHub`, `SampleData`, `AmazonKinesis`, `ApacheKafka`, `ConfluentCloud`, `GooglePubSub`, `LakehouseChangeFeed`, plus CDC types (`AzureSQLDBCDC`, `MySQLCDC`, `PostgreSQLCDC`) and Fabric events (`FabricWorkspaceItemEvents`, `FabricJobEvents`, `FabricOneLakeEvents`, `FabricAnomalyDetectionEvents`).
- **`FabricAnomalyDetectionEvents` source properties**: `workspaceId`, `itemId` (the anomaly-detection-capable item, e.g. Eventhouse), `configurationId` (the anomaly detection configuration), `includedEventTypes` (array, currently only `Microsoft.Fabric.AnomalyDetection.AnomalyDetected` is defined but more may be added), `filters` (Azure Event Grid advanced filter objects for server-side event filtering).
- **CDC source snapshot controls**: `snapshotMode` (`Initial` | `InitialOnly` | `NoData`) is defined on the shared `BaseSQLCDCSourceProperties` and applies to ALL SQL CDC source types (`AzureSQLDBCDC`, `AzureSQLMIDBCDC`, `SQLServerOnVMDBCDC`, `MySQLCDC`, `PostgreSQLCDC`). `excludedColumns` (comma-separated column list), `databaseApplicationIntent` (`ReadWrite` | `ReadOnly`), and `snapshotSelectStatementOverrides` (array of `{tableName, selectStatement}` to override the initial-snapshot SELECT per table) are SQL Server-family-only, defined on `BaseSQLServerCDCSourceProperties` (`AzureSQLDBCDC`/`AzureSQLMIDBCDC`/`SQLServerOnVMDBCDC` only — not `MySQLCDC`/`PostgreSQLCDC`).
- **PostgreSQL CDC additions**: `snapshotLockingMode` gained a new `None` value (alongside `Minimal`/`Extended`) meaning no lock is taken during the initial snapshot. Also added `heartbeatActionQuery` (a SQL statement executed periodically to keep the replication slot active) and `snapshotSelectStatementOverrides` (same shape as the SQL Server family).
- **TLS settings for Kafka/MQTT sources**: `ApacheKafka`/`ConfluentCloud` and `MQTT`-family sources gained an optional `tlsSettings` object: `{"trustCACertificate": {"certificateResource": <CertificateResource>, "verifyHostname": bool, "cipherSuites": "<str>"}, "clientCertificate": {"certificateResource": <CertificateResource>, "revocationMode": "Off"|"CRL"|"OCSP"|"CRLAndOCSP"}}`. `CertificateResource` is a discriminator (`type`) union; currently only `KeyVault` is supported (`KeyVaultCertificateResource`: `azureKeyVaultResourceId` (full ARM resource ID, not a UUID) + `certificateName`). These are passthrough JSON fields in fabio (no client-side validation) — pass them via the raw definition JSON in `update-definition`/`add-source`.
- **Destination types**: `Eventhouse`, `Lakehouse`, `BusinessEvents`, `CustomEndpoint`, `Activator`, `Notebook`.
- **CustomEndpoint source exposes Event Hub-compatible interface**: Creates an Azure Event Hub-compatible endpoint. Connection info retrieved via `GET .../sources/{sourceId}/connection` returns `fullyQualifiedNamespace`, `eventHubName`, and `accessKeys` with SAS connection strings.
- **Eventhouse destination `itemId` is the KQL Database ID**: Despite documentation examples showing Eventhouse ID, the topology `itemId` field must be the **KQL Database item ID** (not the Eventhouse ID). Using the Eventhouse ID causes errors ("Unable to extract cluster URL from the Eventhouse KQL database item ID").
- **Two ingestion modes for Eventhouse destination**:
  - `ProcessedIngestion`: Auto-creates the destination table with extra system columns (`EventEnqueuedUtcTime`, `EventProcessedUtcTime`, `PartitionId`). Does NOT require pre-created table or mapping. Requires `inputSerialization` in properties.
  - `DirectIngestion`: Uses a pre-created KQL table and JSON mapping rule. Requires `connectionName` (arbitrary unique string) and `mappingRuleName`. Only maps fields defined in the mapping — no extra system columns.
- **DirectIngestion requires pre-created table + mapping**: Use `.create-merge table` and `.create-or-alter table ... ingestion json mapping` via `kql-database query` BEFORE configuring the destination.
- **Destination status transitions**: `Creating` → `Running` (or `Warning`). The `Warning` state appears when the Eventhouse ID is used instead of KQL Database ID. With correct KQL Database ID, destination transitions to `Running` within ~90 seconds.
- **Source status transitions**: `Creating` → `Running`. Custom Endpoint sources become Running quickly (~15-30 seconds).
- **Stream status**: Always shows `Created` (not `Running`). This is expected — streams are routing constructs, not active processes.
- **Graph-like topology**: Nodes reference each other by `name` via `inputNodes` arrays. A source feeds into a stream, which feeds into a destination or operator. The `name` field must be unique across all nodes (sources, destinations, streams, operators).
- **Default stream naming convention**: `{eventstream-name}-stream` for the default stream fed by the primary source.
- **No REST API for individual source/destination CRUD**: Sources and destinations can only be created/deleted via `update-definition` (full definition replacement). The individual `GET .../sources/{id}` and `GET .../destinations/{id}` endpoints are read-only.
- **`databaseName` field is optional in topology properties**: The server stores it but it's not required for either DirectIngestion or ProcessedIngestion. The `itemId` (KQL Database ID) is sufficient for routing.
- **`connectionName` for DirectIngestion**: Any unique string up to 40 characters. Recommended pattern: `es-eh-conn-{random4}`.
- **ProcessedIngestion auto-creates table**: When using ProcessedIngestion mode, the destination table (e.g., `SensorEvents2`) is automatically created in the KQL database when the first events flow through. No need to pre-create it.
- **Ingestion latency**: ProcessedIngestion: ~60 seconds from event send to queryable. DirectIngestion: ~60-90 seconds. Both modes batch events for efficiency.
- **Event Hub SDK for sending**: Use `azure-eventhub` Python SDK (or equivalent) with the SAS connection string from `get-source-connection`. Standard Event Hub producer pattern works.
- **Pause/Resume for stream control**: `POST .../pause` and `POST .../resume` control the entire eventstream. Individual sources/destinations can be paused/resumed independently.
- **`eventstreamProperties.json`**: Controls `retentionTimeInDays` (1-90, default 1) and `eventThroughputLevel` (`Low`, `Medium`, `High`). Optional in definition updates.
- **Compatibility level**: Current version is `"1.1"`. Always include it in the definition.
- **New commands added**: `fabio eventstream add-source` and `fabio eventstream add-destination` — high-level helpers that fetch current definition, merge in the new node, auto-create default streams, and push the updated definition. Simplifies agent workflow vs. manually crafting full definition JSON.
 - **`resume`/`resume-source`/`resume-destination` require a `startType` body — the commands were broken (found & fixed live)**: `POST .../resume` (and the source/destination variants) take a `DataSourceStartRequest` body that REQUIRES `startType` (enum `Now`/`WhenLastStopped`/`CustomTime`, with an optional `customStartDateTime` for `CustomTime`). All three fabio resume commands posted an EMPTY `{}` body, so every call failed — live-confirmed: `EventStreamBadWebRequest … Required property 'startType' not found in JSON`. Fixed: each resume now sends `{"startType":<type>}` via a new `--start-type` flag (default `Now`) + `--custom-start-time` (required for `CustomTime`), built by the shared pure `build_start_request` (validates the enum case-insensitively, requires the timestamp for `CustomTime`). Live-verified `eventstream resume` (default Now) now returns `{"status":"resumed"}` (was the `startType` error). `pause`/`pause-source`/`pause-destination` take NO body (unaffected). Pure `build_start_request` is unit-tested; offline dry-run e2e assert the `startType` body + the `CustomTime` guard.
 - **Sample-data source + event-processor operators (reverse-engineered live reproducing the Eventstream transform tutorial, Aug 2026)**: (1) The `SampleData` source's `properties` MUST carry a `type` naming the dataset — `{name, type:"SampleData", properties:{type:"StockMarket"}}`. `add-sample-source` previously sent `properties:{}` and the API rejected it (`EventStreamBadWebRequest … Required property 'type' not found … Path 'properties'`); it now takes `--sample-type` (Bicycles|YellowTaxi|StockMarket|Buses, normalized). (2) The topology's `operators[]` array (the event-processor transform layer — Filter/ManageFields/Aggregate/GroupBy/Join/Union/Expand) had NO fabio authoring path (`list-components` didn't even enumerate operators, and `add-derived-stream` writes to `streams[]`, not `operators[]`). Added `eventstream add-operator --name --type --input-node --properties` (type-validated against the 7) which appends `{name, type, inputNodes:[{name}], properties}` to `operators[]`, plus operators in `list-components --category operator`. (3) The **Filter** operator's condition uses `operatorType` (NOT `operator` as the REST-API doc example shows): `{conditions:[{column:{node, columnName, columnPath:[]}, operatorType:"Equals", value:{dataType:"nvarchar(max)", value:"MSFT"}}]}` — live-verified a Filter operator lands (`operators:[("KeepMSFT","Filter")]`, eventstream status `Running`). Pure `normalize_sample_type` + the `OPERATOR_TYPES` list are unit-tested; the add-sample-source→add-operator loop was live-validated end-to-end.
 - **Eventstream `add-operator` gotchas (input-node = the source's DEFAULT STREAM, not the source; DataType enum) — confirmed live**: Two non-obvious requirements an agent hits when adding an operator, both server-validated (fabio passes `--properties` through faithfully and surfaces the exact server error — dry-run shows the built body is correct). (1) **`--input-node` must reference a STREAM node, not a source.** A source (e.g. `add-sample-source --name bikes`) auto-creates a default stream named `<source>-stream` (`get-topology` → `streams:[{name:"bikes-stream", type:"DefaultStream"}]`). Passing `--input-node bikes` fails with `WorkloadUserException: The operator '…' contains invalid input node(s): bikes. Input node names must be valid stream…`; use `--input-node bikes-stream` (and the Filter condition's `column.node` must also be `bikes-stream`). (2) **The Filter condition `value.dataType` enum is `BigInt | Float | Nvarchar(max) | DateTime | Bit | Record | Array | Any`** (from `operatorCommon.json#/definitions/DataType`) — NOT `Number`/`Int`/`String` (`Error converting value "Number" to type '…Operators.DataType'`). For a numeric column use `BigInt` (integers) or `Float`. Live-validated: `add-operator --type Filter --input-node bikes-stream --properties '{"conditions":[{"column":{"node":"bikes-stream","columnName":"No_Bikes","columnPath":[]},"operatorType":"GreaterThan","value":{"dataType":"BigInt","value":"5"}}]}'` → the Filter lands, `get-topology` → `operators:[("filterBikes","Filter", inputNodes:[{name:"bikes-stream"}])]`.
  - **Eventhouse destination: the two `dataIngestionMode` values have DISJOINT property shapes, and the wrong shape fails SILENTLY (live-diagnosed Aug 2026)**: `add-destination --destination-type Eventhouse` is a `--properties` passthrough, and the Eventhouse destination has two modes with completely different required fields (from `GetEventstreamTopology` example): **`ProcessedIngestion`** (the eventstream provisions ingestion itself — the self-contained, REST-authorable path) needs `{dataIngestionMode:"ProcessedIngestion", workspaceId, itemId, databaseName, tableName, inputSerialization}` and goes to `status:"Running"`; **`DirectIngestion`** needs `{dataIngestionMode:"DirectIngestion", workspaceId, itemId, connectionName, mappingRuleName}` — it references a **pre-existing** Kusto data connection + ingestion mapping you must create on the Eventhouse first, and its steady state is `status:"External"`. The trap: supplying `DirectIngestion` with the ProcessedIngestion fields (`tableName`/`inputSerialization`) but no `connectionName`/`mappingRuleName` is accepted by `updateDefinition` and then sits FOREVER in `status:"Warning"` (`connectionName:null, mappingRuleName:null`), ingests **0 rows**, and logs no `.show ingestion failures` — a silent failure. **A purely REST-authored eventstream→eventhouse pipeline DOES ingest** when you use `ProcessedIngestion`: live-verified end-to-end (sample Bicycles source → ProcessedIngestion Eventhouse destination → the eventstream auto-created the `bikes` table and streamed 1110→3120+ real rows with no portal step). This corrected an earlier WRONG "portal-gated" conclusion — it was a mode/property mistake, not a platform limitation. fabio now validates the Eventhouse destination `--properties` per mode BEFORE any network call (`validate_eventhouse_destination` in `eventstream/builder.rs`, unit-tested): a missing/invalid `dataIngestionMode` or a mode's missing required fields → a teaching `INVALID_INPUT` (`hintType: semantic_correction`) with the exact per-mode example, instead of the silent `Warning`. NOTE `get-destination-connection` returning `Connection is not available for the type 'Kusto'` for an Eventhouse destination is EXPECTED (that endpoint returns an Event-Hub-compatible endpoint, only meaningful for `CustomEndpoint`) and is NOT the ingestion signal. **The silent-failure trap is Eventhouse-SPECIFIC** — the `Lakehouse` destination validates its required fields SERVER-side (a missing `deltaTable` → `EventStreamBadWebRequest: Required property 'deltaTable' not found`; an unsupported `schema` on a non-schema lakehouse → `Cannot specify schema name dbo because schema is not supported by the Lakehouse artifact`), so a wrong Lakehouse shape errors loudly at `add-destination` time and needs no client guard. That is why `validate_eventhouse_destination` is scoped to the Eventhouse destination only. (Lakehouse destination shape, live-verified end-to-end streaming 780 rows: `{workspaceId, itemId, deltaTable, inputSerialization}` + optional `schema`/`minimumRows`/`maximumDurationInSeconds`; omit `schema` for a non-schema lakehouse.)

## RTI (Real-Time Intelligence) End-to-End Workflow
- **Creation order**: Workspace → Eventhouse → KQL Database (with `--eventhouse-id`) → EventStream → Configure topology (add-source + add-destination) → Send events → Query via KQL.
- **Required items**: Workspace (with Fabric capacity assigned), Eventhouse, KQL Database, EventStream.
- **Pre-requisites for DirectIngestion**: Create table schema and JSON ingestion mapping in KQL database BEFORE configuring the EventStream destination.
- **Querying EventStream data**: Query the KQL database directly using `fabio kql-database query`. The EventStream itself is not queryable — it's a routing/processing layer.
- **fabio commands for full RTI pipeline**:
  ```
  fabio workspace create --name "my-rti-workspace"
  fabio workspace assign-capacity --id <ws-id> --capacity <cap-id>
  fabio eventhouse create --workspace <ws-id> --name "MyEventhouse"
  fabio kql-database create --workspace <ws-id> --name "MyDB" --eventhouse-id <eh-id>
  fabio kql-database query --workspace <ws-id> --id <db-id> --kql ".create-merge table ..."
  fabio kql-database query --workspace <ws-id> --id <db-id> --kql ".create-or-alter table ... ingestion json mapping ..."
  fabio eventstream create --workspace <ws-id> --name "MyStream"
  fabio eventstream add-source --workspace <ws-id> --id <es-id> --name "app-source" --source-type CustomEndpoint
  fabio eventstream add-destination --workspace <ws-id> --id <es-id> --name "kql-dest" --destination-type Eventhouse --input-node "app-source-stream" --properties '{"dataIngestionMode":"DirectIngestion","workspaceId":"<ws-id>","itemId":"<kql-db-id>","tableName":"<table>","connectionName":"es-conn-1","mappingRuleName":"<mapping>"}'
  # Send events via Event Hub SDK using connection from:
  fabio eventstream get-source-connection --workspace <ws-id> --id <es-id> --source-id <src-id>
  # Query data:
  fabio kql-database query --workspace <ws-id> --id <db-id> --kql "MyTable | take 10"
  ```

## RTI NL-to-KQL API Behaviors Discovered
- **Endpoint**: `POST /workspaces/{ws}/realTimeIntelligence/nltokql?beta=true` (workspace-scoped, requires `beta=true` query param).
- **Request body (required fields)**: `{"itemIdForBilling": "<item-uuid>", "clusterUrl": "<kusto-uri>", "databaseName": "<db-name>", "naturalLanguage": "<question>"}`. The `itemIdForBilling` is any KQL Database or Eventhouse item ID used for capacity billing.
- **Request body (optional fields)**: `"userShots"` (JSON array of `{"naturalLanguage":"...","kqlQuery":"..."}` examples), `"chatMessages"` (JSON array of `{"role":"User|Assistant","content":"..."}` for multi-turn context).
- **Response**: Returns JSON with `"kqlQuery"` field containing the generated KQL, plus `"explanation"` and other metadata.
- **Authentication**: Uses standard Fabric scope (`https://api.fabric.microsoft.com/.default`).
- **Error on invalid item**: Returns standard Fabric API error if item ID is not found or user lacks permissions.

## Eventhouse API Behaviors Discovered
- **`create --min-consumption-units` sets always-on minimum consumption (verified live)**: `CreateEventhouseRequest.creationPayload.minimumConsumptionUnits` (a number) keeps the eventhouse always-on at a minimum capacity. Create-time only. `eventhouse create --min-consumption-units 2.25` → the created eventhouse reports `properties.minimumConsumptionUnits: 2.25` (live-verified via `eventhouse show`). Optional; omitting it uses the default (auto-suspend) behavior.
- **Standard CRUD**: list, show, create, update, delete at `/workspaces/{ws}/eventhouses/{id}`.
- **Definition file**: `EventhouseProperties.json` (PascalCase, NOT `eventhouse.json`).
- **Create is LRO**: Returns 202, requires polling. Creation can take 30-60 seconds.
- **getDefinition is LRO**: Returns 202, requires polling.
- **Endpoint pattern**: `/workspaces/{ws}/eventhouses/{id}`.
- **Remote MCP server URL is per-KQL-DATABASE, not per-eventhouse (verified live)**: The Fabric Eventhouse remote MCP server (preview) is addressed by a KQL-database item id, not the eventhouse id. The per-database URL is `{base}/mcp/dataPlane/workspaces/{ws}/items/{kqlDatabaseId}/kqlEndpoint`, and there is a workspace/item-agnostic global endpoint `{base}/mcp/dataPlane/kqlEndpoint` (client passes `workspaceId` + `itemId`, and optional `clusterUrl`/`databaseName`, per tool call). `eventhouse mcp-url` resolves `properties.databasesItemIds` and emits one URL per database; the URL for a database matches `kql-database mcp-url` for that same database id exactly (both call the shared `kql_utils::build_kql_mcp_url`). Creating an eventhouse auto-creates a default KQL database with the same display name, so a freshly-created eventhouse already has one database id (live: eventhouse `d3bbcce1…` → database `bacbf3e7…`). Docs: real-time-intelligence/mcp-remote-eventhouse.

## Graph Model API Behaviors Discovered
- **Job type for refresh is `RefreshGraph` (PascalCase), and submission is async-only**: The Jobs API uses `?jobType=RefreshGraph` query parameter. The legacy path-based format (`/jobs/refreshGraph/instances`) returns `InvalidJobType`. Must use `POST /workspaces/{ws}/graphModels/{id}/jobs/instances?jobType=RefreshGraph`. The Dec 2026 spec removed the synchronous 200 response; successful submission returns 202.
- **Execute query requires `?preview=true`**: The `executeQuery` endpoint requires `?preview=true` query parameter (NOT `?beta=true`). Without it, returns "InvalidParameter: 'preview' is a required parameter".
- **`getQueryableGraphType` also requires `?preview=true`**: Same pattern as executeQuery. Returns 204 No Content when graph has no queryable type (not yet loaded).
- **Fresh graph model only has `.platform` in definition**: A newly created graph model's `getDefinition` only returns the `.platform` metadata file. No `GraphModel.json` part exists until an ontology is linked.
- **Ontology linking via definition on creation**: Pass `GraphModel.json` part in the `definition` at creation time with `{"ontologyId": "<ontology-id>"}`. The API accepts this via LRO (202) but does NOT return the `GraphModel.json` part in subsequent `getDefinition` calls — the link is stored internally.
- **`updateDefinition` with `GraphModel.json` is silently accepted but not persisted**: The server accepts `updateDefinition` with arbitrary content in `GraphModel.json` but doesn't persist it in `getDefinition`. Ontology linking appears to be a creation-time-only operation through the definition.
- **`queryReadiness` field values**: `None` (no graph loaded), potentially `Ready` after successful refresh. Observed in `properties.queryReadiness`.
- **`lastDataLoadingStatus` field**: Contains `status` (`NotStarted`, `InProgress`, `Completed`, `Failed`), `lastUpdateTime`, and `jobInstanceId`. Null before first refresh.
- **Graph must be loaded before queries**: `executeQuery` on an unloaded graph returns error `GraphNotQueryable` with message `GraphIsNotLoaded`.
- **Graph model `show` includes properties**: Unlike many other item types, `GET /graphModels/{id}` returns `properties` with `queryReadiness` and `lastDataLoadingStatus`.
- **`--ontology` flag on create**: fabio wraps the ontology ID in a `GraphModel.json` definition part with `{"ontologyId":"<id>"}` and includes it in the creation request body.
- **Creation with definition is LRO**: When `definition` is included in the creation body, the API returns 202 and requires polling (unlike simple creation without definition which returns the object directly).
- **Refresh requires portal initialization (VersionConfig)**: Graph model refresh via REST API fails with `InternalError: "Job failed to start: VersionConfig does not exist or failed to retrieve ETag."` when the graph model has NOT been initialized through the Fabric portal. The REST API can create a graph model and link an ontology, but the internal loading infrastructure (`VersionConfig`) is only provisioned by the portal's graph editor. This is similar to Data Agent publishing being portal-only.
- **Refresh fails regardless of ontology state**: Even with a properly configured ontology (entity types + data bindings to lakehouse tables), the refresh fails if the graph has never been opened in the portal. Creating fresh graph models with `--ontology` pointing to a fully-bound ontology still produces the `VersionConfig` error.
- **UPDATE (Jun 2026): VersionConfig error resolved, but loading still doesn't complete**: With the new 4-part CI/CD definition format (`graphType.json`, `graphDefinition.json`, `dataSources.json`, `stylingConfiguration.json`), `refresh-graph` now triggers without the VersionConfig error. However, data loading status stays at `NotStarted` indefinitely — the graph never becomes queryable. The definition parts are accepted by `updateDefinition` (LRO Succeeded) but `getDefinition` only returns `.platform` (parts not persisted in the expected format). Creating with definition at creation time returns 202 LRO but the item gets cleaned up (creation fails silently). Conclusion: the new format is documented but not fully operational on all tenants yet (Jun 2026).
- **Jobs API reveals actual failure**: The `show` command shows `lastDataLoadingStatus.status: "NotStarted"` even when the job has already `Failed`. Must check the Jobs API directly (`GET /jobs/instances/{jobId}`) to see the real status with `failureReason`.
- **UPDATE (Aug 2026): exact 5-part definition schema reverse-engineered + load remains portal-gated (reproducing the Graph E2E tutorial)**: A graph model's `getDefinition` returns FIVE JSON parts (+ `.platform`), each carrying a `$schema` under `.../item/graphIndex/definition/` (NOTE: `graphIndex`, not the `graphInstance` that stored graphs echo): (1) **graphType.json** = the graph SCHEMA — `nodeTypes[{alias, labels[], primaryKeyProperties[], properties[{name,type}]}]` and `edgeTypes[{alias, labels[], sourceNodeType:{alias}, destinationNodeType:{alias}, properties?[]}]`; property `type` ∈ `STRING|INT|UINT|BOOL|DOUBLE` (aliases INT64/FLOAT/FLOAT64/BOOLEAN; temporal/date NOT supported as a property type). (2) **dataSources.json** = `dataSources[{name, type:"DeltaTable", properties:{path:"abfss://<ws>@onelake.dfs.fabric.microsoft.com/<lakehouseId>/Tables/<table>"}}]` (stored graphs echo the internal `onelake.pbidedicated.windows.net` host; either is accepted). (3) **graphDefinition.json** = the MAPPING — `nodeTables[{nodeTypeAlias, id:<guid>, dataSourceName, propertyMappings[{propertyName, sourceColumn}]}]` and `edgeTables[{edgeTypeAlias, id:<guid>, dataSourceName, sourceNodeKeyColumns[], destinationNodeKeyColumns[], propertyMappings?[]}]` — an edge's `sourceNodeKeyColumns`/`destinationNodeKeyColumns` are the FK columns IN THE EDGE'S SOURCE TABLE that match the origin/target node's `primaryKeyProperties`. (4) **stylingConfiguration.json** + (5) **graphSettings.json** = portal visual/settings state. `alias` = numeric-string InternalIdentifier; `id` = GUID. The published JSON schemas are at `github.com/microsoft/json-schemas` under `fabric/item/graphIndex/definition/{graphType,dataSources,graphDefinition,stylingConfiguration}` (the `graphInstance` path 404s). **`updateDefinition` ACCEPTS a full, schema-valid nodes+edges definition** (LRO Succeeded, parts persisted) — so fabio CAN author the complete model over REST. BUT the **LOAD is portal-gated**: `refresh-graph` on a REST-authored graph fails IMMEDIATELY (`lastDataLoadingStatus.status: Failed`, queryReadiness stays `None`) — the internal loading infra is only provisioned when the graph is opened/initialized once in the Fabric portal (`graph-model initialize` returns this as a teaching error: "portal-only operation … VersionConfig does not exist until the portal provisions the internal loading infrastructure"). So a graph built entirely via REST is schema-complete but not queryable until a one-time portal init — a Fabric platform limitation, NOT a fabio bug (mirrors the ontology reasoning gate and data-agent publish gate). GQL `execute-query` DOES work against a portal-loaded graph (verified: `MATCH (n) RETURN count(n)` → `{cnt:6}`). fabio's `context schema GraphModel` / `definition_requirements.json` were CORRECTED from the bogus single `GraphModel.json` part to this real 5-part format.

## Graph Query Set API Behaviors Discovered
- **Definition file is `exportedDefinition.json`**: NOT `definition.json`. The definition uses `exportedDefinition.json` path with structure: `{"dependencies":[],"indirectDependencies":[],"ArtifactContents":[],"ConfigurationCategories":[]}`.
- **`exportedDefinition.json` is read-only (export only)**: The server accepts `updateDefinition` but consistently strips `ArtifactContents`, `dependencies`, and `ConfigurationCategories` values. The content always returns as empty arrays. Query set content is managed only through the portal UI.
- **PATCH update fails on empty query sets**: `PATCH /graphQuerySets/{id}` with `displayName` change returns `GraphQuerySetUpdate.UserError.GraphQuerySetEmpty: Query set payload is empty, cannot update artifact`. This is a server-side limitation — must have content before renaming.
- **Create returns item immediately**: Unlike graph models with definition, graph query set creation returns the item object directly (not LRO).
- **Delete works regardless of content**: Even empty query sets can be deleted successfully.
- **`getDefinition` is LRO**: Returns 202 and requires polling, same as other Fabric definition APIs.

## Map API Behaviors Discovered
- **Definition file is `map.json`**: NOT `definition.json`. The definition part path is `map.json` containing the full map configuration (basemap, data sources, layers).
- **Schema URL**: `https://developer.microsoft.com/json-schemas/fabric/item/map/definition/2.0.0/schema.json` — the current version is 2.0.0.
- **Definition structure**: `{"$schema":"...","basemap":{},"dataSources":[],"iconSources":[],"layerSources":[],"layerSettings":[]}`. A newly created map has all arrays empty and `basemap: {}`.
- **getDefinition is LRO**: Returns 202 and requires polling. Returns `map.json` + `.platform` parts.
- **updateDefinition returns item object**: Unlike other items that return null/empty on update, map `updateDefinition` returns the full item object (id, type, displayName, description, workspaceId).
- **Server adds `refreshIntervalMs: 0`**: Layer sources automatically get `refreshIntervalMs: 0` added if not specified.
- **Data source types**: `Lakehouse`, `KqlDatabase`, `Ontology` (workspace items with `itemType`, `workspaceId`, `itemId`) or `Connection` (with `connectionId`).
- **Layer source types**: `table` (for lakehouse Delta tables). References a data source via `itemId` and uses `relativePath` (e.g., `Tables/my_table`).
- **Layer settings options**: `type` (`vector` or `raster`), `pointLayerType` (`bubble`, `heatmap`, `marker`), with corresponding sub-options (`bubbleOptions`, `heatmapOptions`, `markerOptions`, `lineOptions`, `polygonOptions`, `polygonExtrusionOptions`).
- **Geospatial columns**: Layers reference geographic data via `latitudeColumnName`/`longitudeColumnName` (for point data) or `geometryColumnName` (for GeoJSON/WKT geometry columns). These appear at both the `layerSettings` level and inside `options`.
- **Bubble options for data-driven sizing**: Use `sizeType: "data-driven"` with `sizeProperty: "<column_name>"` to size bubbles proportional to a numeric column. `sizeType: "fixed"` with `fixedSize` for uniform sizing.
- **Basemap styles**: `road`, `satellite_road_labels`, `grayscale_light`, `grayscale_dark`, `night`, `road_shaded_relief`, `high_contrast_dark`, `high_contrast_light`.
- **Controls**: `zoom`, `pitch`, `compass`, `scale`, `traffic`, `style` — each boolean to enable/disable.
- **Filters support**: Layer settings support `filters` array with types: `text`, `boolean`, `number`, `datetime`. Each filter has an `id` (UUID), `field`, `locked` flag, and type-specific value fields.
- **Map visual IDs must be UUID format**: `layerSources[].id` and `layerSettings[].id` must be valid UUIDs.
- **Create is LRO**: Returns 202 and requires polling (item returned after LRO completes).
- **Conflict on duplicate names**: Creating a map with an existing name returns `409 Conflict` with message "Requested '<name>' is already in use".

## Reflex (Activator) API Behaviors Discovered
- **`create-rule` KQL source: `--eventhouse-id` is actually the KQL DATABASE item id, NOT the eventhouse (tutorial-reproduction finding)**: The MCP `create_rule` tool's `eventhouseItem` source is `{itemId, workspaceId, itemType:"KustoDatabase"}` — so the `itemId` MUST be the KQL DATABASE item id (the database inside the eventhouse), not the eventhouse item id. Passing the eventhouse id fails with the cryptic MCP error `Rule creation failed … Getting cluster for kql database failed` (HTTP 400). Reproduced live while reproducing the Activator tutorial (a "temperature > 20 for medicine packages, email action" rule): `--eventhouse-id <eventhouse>` → cluster-resolution failure; `--eventhouse-id <kqlDatabase>` OR the explicit `--cluster <eventhouse queryServiceUri> + --database <name>` → rule created. Fixes: the flag now carries a `--kql-database-id` visible alias and a corrected help string ("KQL DATABASE item id, NOT the eventhouse id"), and the cryptic "Getting cluster for kql database failed" MCP error is caught and re-emitted with a teaching hint. The tutorial's **property filter** ("only medicine packages") is expressed in the monitored-stream KQL itself (`--kql "DeliveryEvents | where SpecialCareContents == 'Medicine'"`), so a single-condition rule can carry an arbitrary pre-filter — no separate filter flag needed. Full loop live-validated: create-rule → list-rules (`isRunning:true`) → start-rule → stop-rule.
- **Definition file is `ReflexEntities.json`**: Contains a JSON array of entity objects. Empty reflex = `[]`.
- **Entity structure**: Each entity has `uniqueIdentifier` (GUID, required), `payload` (object, required), and `type` (string, required). Entities reference each other by `uniqueIdentifier`.
- **Entity types**: `container-v1`, `simulatorSource-v1`, `kqlSource-v1`, `realTimeHubSource-v1`, `eventstreamSource-v1`, `fabricItemAction-v1`, `timeSeriesView-v1`.
- **`timeSeriesView-v1` subtypes**: Determined by `payload.definition.type`: `Event`, `Object`, `Attribute`, `Rule`. This single entity type covers events, objects, attributes, and rules.
- **Processing pipeline hierarchy**: Container → Data Source → Event View → Object View → Attribute Views + Rule Views. Each entity references its parent via `payload.parentContainer.targetUniqueIdentifier` and (for attributes/rules) `payload.parentObject.targetUniqueIdentifier`.
- **`definition.instance` is a JSON-encoded string**: The `instance` field contains a stringified JSON template definition (not a nested object). Must be escaped when building the definition file.
- **Template structure**: `{"templateId":"<name>","templateVersion":"1.1","steps":[{"name":"<step>","id":"<guid>","rows":[{"name":"<row>","kind":"<kind>","arguments":[...]}]}]}`.
- **Template IDs for events**: `SourceEvent` (selects from data source), `SplitEvent` (splits by object identity).
- **Template IDs for attributes**: `IdentityPartAttribute` (object identity field), `IdentityTupleAttribute` (composite identity), `BasicEventAttribute` (extracts field value).
- **Template IDs for rules**: `EventTrigger` (fires on event occurrence), `AttributeTrigger` (fires on threshold condition).
- **Rule action types (in ActStep)**: `TeamsMessage` (Teams notification), `EmailMessage` (email notification), `FabricItemInvocation` (runs a Pipeline/Notebook).
- **TeamsMessage action arguments**: `messageLocale`, `recipients` (array), `headline` (array), `optionalMessage` (array), `additionalInformation` (array). All array values use `{"type":"string","value":"..."}` format.
- **EmailMessage action arguments**: `messageLocale`, `sentTo` (array), `copyTo` (array), `bCCTo` (array), `subject` (array), `headline` (array), `optionalMessage` (array), `additionalInformation` (array).
- **FabricItemInvocation action**: References a `fabricItemAction-v1` entity by `uniqueIdentifier`. The action entity defines `fabricItem.itemId`, `fabricItem.workspaceId`, `fabricItem.itemType`, and `jobType`.
- **Rule settings**: `definition.settings.shouldRun` (boolean, enables/disables rule), `definition.settings.shouldApplyRuleOnUpdate` (boolean, apply to historical data).
- **Simulator source types**: `PackageShipment` (with `version: "V2_0"`). Supports `runSettings.startTime` and `runSettings.stopTime` (ISO 8601).
- **KQL source**: Requires `query.queryString` (KQL), `eventhouseItem.targetUniqueIdentifier` (references Eventhouse item), and `runSettings.executionIntervalInSeconds`.
- **Real-time Hub source**: Requires `connection.scope`, `connection.tenantId`, `connection.workspaceId`, `connection.eventGroupType`, and `filterSettings.eventTypes[]`.
- **Eventstream source**: Requires `metadata.eventstreamArtifactId`.
- **updateDefinition does NOT accept `format` field**: Unlike `createItem` which accepts `"format": "json"` in the definition, `updateDefinition` rejects it with `InvalidDefinitionFormat`. Only send `{"definition":{"parts":[...]}}`.
- **updateDefinition returns 200 (not 202 LRO)**: For valid definitions, the API returns 200 immediately. Invalid content returns 400 with `Activator_Alm_GenericError` (500 from internal service).
- **`.platform` part is optional for updateDefinition**: Only `ReflexEntities.json` is required. `.platform` is accepted if `?updateMetadata=true` is set.
- **Container `type` field values**: `samples` (for simulator-based), `kqlQueries` (for KQL-based), and likely others for Real-time Hub and Eventstream containers.
- **AttributeTrigger rule steps**: `ScalarSelectStep` (selects attribute + summary), `ScalarDetectStep` (condition check), optional `DimensionalFilterStep` (filter by another attribute), `ActStep` (action to execute).
- **NumberBecomes operators**: `BecomesGreaterThan`, `BecomesLessThan`, `BecomesGreaterThanOrEqualTo`, `BecomesLessThanOrEqualTo`.
- **NumberSummary operators**: `Average`, `Min`, `Max`, `Sum`, `Count`.
- **TimeDrivenWindowSpec**: `width` and `hop` in milliseconds (e.g., 600000 = 10 minutes).
- **EventTrigger template step structure is undocumented**: The `EventTrigger` template requires an `EventSelector` row, but the correct step/row placement is not documented. Attempts with `EventDetectStep` + `EventSelector` (kind: `Event` or `EventSelector`) all fail with "Expected at least 1 occurrences of EventSelector, but got: 0". Microsoft docs recommend: "configure a Reflex in the Fabric UI, then use Get Item Definition to retrieve the definition." Use `AttributeTrigger` for programmatic rule creation (fully validated).
- **KQL source (`kqlSource-v1`) requires portal initialization**: Always fails via REST API. Previously returned `Activator_Alm_UserError: "The importArtifactRequest field is required"`. As of Jun 2026, the error changed to `"Invalid definition"` (400 Bad Request). Despite being officially documented with full schema (Mar 2026), the `updateDefinition` endpoint does not accept `kqlSource-v1` entities in practice. Configure KQL sources through the Fabric portal, then manage definitions programmatically afterward.
- **Real-time Hub event subscriptions create server-side state**: When a `realTimeHubSource-v1` is pushed via `updateDefinition`, the server creates an event subscription. If the Reflex is later updated without the same source (or with incorrect UUIDs), subsequent `updateDefinition` calls fail with "eventSubscriptions/{id} not found". Fix: delete the Reflex and create a fresh one.
- **Duplicate entity UUID tracking**: The server tracks entity UUIDs across definition updates. Reusing a UUID from a previously-deleted entity in the same Reflex causes "duplicate" errors. Always use fresh UUIDs when replacing entities.
- **Real-time Hub filter immutability**: Once an RTH source is created with specific `filterSettings.eventTypes`, the filters cannot be updated. The server returns: "Updating event subscription filters is not supported yet. Please create a new source." Must use a completely new `uniqueIdentifier` and fresh subscription.
- **Validated working pipeline patterns**:
  - Simulator source + AttributeTrigger + EmailMessage action (HTTP 200)
  - Simulator source + AttributeTrigger + TeamsMessage action (HTTP 200)
  - Real-time Hub source with workspace events (HTTP 200, creates subscription)
  - `updateDefinition` replaces entire entity set atomically (not incremental)

### Activator remote MCP server (rule management, live-verified)
- **URL & transport**: `{fabricBase}/mcp/workspaces/{ws}/reflexes/{artifactId}` — server identifies as `"Reflex Mcp Server" v0.0.1`, OAuth (Fabric bearer token), streamable-HTTP with `text/event-stream` (SSE) responses, **stateless** (no `Mcp-Session-Id`). The URL follows the data-agent shape (`/mcp/workspaces/{ws}/dataagents/{id}/...`), NOT the ontology/kql `dataPlane/.../items/...` shape.
- **Six tools** (`tools/list`) — the docs list only four; `delete_rule` and `get_activations_for_rule` are UNDOCUMENTED but present:
  - `list_rules` — `{listRulesParams:{artifactId, workspaceId}}` → `{"rules":[...]}` (both as a JSON `text` content block and `structuredContent`). Empty reflex → `{"rules":[]}`.
  - `start_rule` / `stop_rule` / `delete_rule` — `{<name>Params:{artifactId, workspaceId, ruleId}}`. Mutating.
  - `get_activations_for_rule` — `{getActivationsParams:{artifactId, workspaceId, ruleId, startTime?, endTime?, objectIds?, maxResults?}}`. Fired-alert history; `maxResults` default 100 / max 2000; window defaults to last 24h. A bad `ruleId` returns an MCP tool error (`isError`) carrying the server's `FailedToResolveEntity` BadRequest.
  - `create_rule` — `{createRuleParams:{name, description, source, model}}`. NOT NL-only: a strict, deterministically-callable schema (live-verified by fabio driving it end-to-end). `source` is `oneOf` **KQL** (`{runSettings{executionIntervalInSeconds}, query{queryString}, eventhouseItem: oneOf[{databaseName, clusterHostName} (ADX) | {itemId, workspaceId, itemType:"KustoDatabase"} (Fabric eventhouse)], eventTimeSettings?, queryParameters?}`) or **Ontology** (`{..., connection:{itemId, workspaceId, itemType:"Ontology"|"DigitalTwinBuilder"}}`). `model` = `{stream{splitColumn, filters}, detection{condition, occurrence}, action}`. **Every function argument is `{name, isColumnReference, value:{type, value}}`** where `value.type` ∈ `string|boolean|number|array`. Verified catalog: a single-value condition (e.g. `isGreaterThan`, `increasesAbove`) has args `Column` (isColumnReference:true) + `Value`; `occurrence` defaults to `{occurrenceType:"everyTime", arguments:[]}`; **email** action = `actionType:"email"` with required args `messageLocale, to (array), subject, body, headline`; **Teams** = `actionType:"TeamsMessage"` with `messageLocale, recipientEmail (string), headline, message`. **CHANGE** functions (`increasesAbove`/`decreasesBelow`/…) require a non-empty `stream.splitColumn`; **STATE** functions (`isGreaterThan`/…) work with or without it (server-enforced). Creation does NOT validate KQL connectivity — a rule with a placeholder cluster still creates and returns `{ruleId, artifactId, message}`, then auto-starts (`isRunning:true`). fabio drives this via **`reflex create-rule`** (`--rule <json|@file|stdin>` passthrough or typed flags → `build_create_rule_params`, both live-verified).
- **fabio coverage**: `reflex mcp-url` (prints the URL + existence check), `reflex create-rule` (creates a rule — `--rule` JSON passthrough or typed flags), and native MCP-client commands `reflex list-rules` / `start-rule` / `stop-rule` / `delete-rule` / `rule-activations` (in `src/commands/reflex_mcp.rs`). Errors from a tool come back as HTTP-200 MCP responses with `isError:true`; fabio maps them to a non-zero `API_ERROR`.
- **Server limitations** (from the doc): KQL data sources only (ADX cluster URL, or Fabric eventhouse KQL DB item id + workspace); email/Teams actions only (no webhooks/Power Automate); one eventstream per rule (no cross-stream correlation); no aggregation/summarization (per-event detection only).

## Workspace API Behaviors Discovered
- **Endpoint scope**: All workspace operations are tenant-level at `/workspaces/{id}` (no parent scope).
- **Capacity assignment body**: `POST /workspaces/{id}/assignToCapacity` with `{"capacityId": "<id>"}`. Unassign uses empty body `{}` to `POST /workspaces/{id}/unassignFromCapacity`.
- **Create-on-capacity in one step (`capacityId` on `POST /workspaces`, verified live)**: the workspace create body accepts an optional `capacityId` (`{"displayName": "...", "capacityId": "<id>"}`), so a workspace can be created directly on a Fabric/Trial capacity without the separate `assignToCapacity` call — the response echoes `capacityId` + `capacityRegion`. `fabio workspace create --capacity-id <id>` (env `FABIO_CAPACITY`) uses this; on failure it reuses the `assign-capacity` error enrichment (teaches `az fabric capacity ...`). Every E2E tutorial starts by creating a workspace on a capacity, so this collapses the two-step create+assign into one.
- **Capacity assignment is idempotent**: Re-assigning the same capacity succeeds without error.
- **Identity provisioning is LRO**: `POST /workspaces/{id}/provisionIdentity` uses `poll: true` (may return 202). Deprovision is fire-and-forget.
- **Identity provisioning response**: Returns `{"applicationId": "<uuid>", "servicePrincipalId": "<uuid>"}`. Re-provisioning is idempotent — returns the same identity without error.
- **Deprovision identity response**: CLI synthesizes `{"workspaceId": "<id>", "status": "deprovisioned"}` (API returns empty 200).
- **Role assignment validation**: Roles are case-insensitive against `["Admin", "Member", "Contributor", "Viewer"]`. Principal types: `["User", "Group", "ServicePrincipal", "ServicePrincipalProfile"]`.
- **Role assignment body**: `{"principal": {"id": "<principal_id>", "type": "<principal_type>"}, "role": "<role>"}`.
- **Folder management**: Workspaces support folders via `/workspaces/{ws}/folders` (CRUD + move). Move body: `{"targetFolderId": "<id>" | null}` (null moves to root).
- **Tags**: `POST /workspaces/{ws}/applyTags` and `/unapplyTags` with body `{"tags": [...]}` (an array of tag ID UUIDs — the field is `tags`, NOT `tagIds`; see the bug note below).
- **Domain assignment**: `POST /workspaces/{ws}/assignToDomain` with `{"domainId": "<id>"}`. Unassign uses empty body.
- **OneLake settings and access-time tracking**: `GET /workspaces/{ws}/onelake/settings` returns tier, diagnostics, immutability, and read-only boolean `lifecycle.accessTimeTracking`. `true` means file reads and writes update Azure Storage `LastAccessTime`; `false` means they do not, while lifecycle management policies remain unchanged. The mutation contract remains enum-based: `POST .../settings/modifyAccessTimeTracking` requires `{"status":"Enabled|Disabled"}`, takes effect immediately, and requires workspace Admin plus `OneLake.ReadWrite.All`. The endpoint can return `OneLakeNotProvisioned` when the workspace has no items.
- **Lifecycle policies**: Export/import via `/workspaces/{ws}/onelake/lifecycle/exportPolicy` and `/importPolicy`.
- **Network policy**: `GET/PUT /workspaces/{ws}/networking/communicationPolicy`.
- **Firewall rules**: `GET/PUT /workspaces/{ws}/networking/communicationPolicy/inbound/firewall`. Body: `{"rules":[{"displayName":"<name>","value":"<CIDR>"}]}`. Max 256 rules. PUT replaces all rules.
- **Outbound IP firewall rules (Dec 2026 spec, Preview)**: CRUD is under `/workspaces/{ws}/networking/communicationPolicy/outbound/ipFirewallRules`, plus all-or-nothing `POST .../bulkCreate`. Outbound access protection must already be enabled (`outbound.publicAccessRules.defaultAction = Deny`). Rule types are PascalCase `Fqdn` or `Ipv4` (accepted case-insensitively); CIDR, IPv6, and wildcards are not supported for hosts. `ports` accepts a single port, range, `*`, or comma-separated combination; the service merges/sorts adjacent ranges and permits at most 20 merged items. GET/list omit `status` unless `include=Status`; writes always return it. Status values are `Pending`, `Active`, `Failed`, `Deleting`; failed rules may include `enforcementErrorCode`. Updating requires at least one of host/ports, and supplying host also requires type. Duplicate normalized hosts fail with `OutboundIpFirewallRuleAlreadyExists`. The tenant admin network-policy response now also includes `outbound.ipFirewall.rules`.
  - **Live prerequisite errors**: All six operations returned `403 OutboundAccessProtectionSettingsDisabled` on a workspace with outbound protection off. Setting the workspace's outbound policy to `Deny` returned `403 OutboundRestrictionNotEligible` even with workspace Admin access. Check [outbound protection prerequisites](https://learn.microsoft.com/en-us/fabric/security/workspace-outbound-access-protection-set-up), including the tenant setting and capacity eligibility, before interpreting either error as a workspace-role problem.

## Managed Identity API Behaviors Discovered

- **Fabric managed identity item (Dec 2026 spec, Preview)**: item CRUD is exposed at `/workspaces/{workspaceId}/managedIdentities`. Create is an LRO and requires a supported Fabric capacity. Responses expose server-assigned `properties.applicationId` and `properties.servicePrincipalId`. Public definitions use format `FabricManagedIdentity`; required `exportedDefinition.json` contains `{}`, `.platform` is optional, get-definition can require Purview usage rights for an encrypted sensitivity label, and updating the definition does not change the sensitivity label.
- **Bindings preview contract**: `GET .../managedIdentities/{id}/bindings` requires `preview=true` or returns `ApiPreviewOnly`. It returns every binding in one non-paginated response across all workspaces, including workspaces the caller cannot otherwise read. `itemDisplayName` can lag a rename. The API accepts identity/item read scopes; service principals are supported when the tenant setting allows them, while managed-identity callers are not claimed as supported.
- **Live tenant gate**: Listing managed identity items succeeded when creation returned `403` for a disabled feature. Microsoft documents **Users can create Fabric managed identities (preview)** as the creation prerequisite. A successful empty list does not establish that the account may create identities. Show, get definition, and list bindings returned `ItemNotFound` for an absent identity.
- **Git outbound policy**: `GET/PUT /workspaces/{ws}/networking/communicationPolicy/outbound/git`. Body: `{"defaultAction":"Allow|Deny","rules":[]}`. Requires Outbound Access Protection (OAP) enabled at tenant level.
- **Inbound Azure resource rules**: `GET/PUT /workspaces/{ws}/networking/communicationPolicy/inbound/azureResourceInstances`. Requires inbound network restriction enabled.
- **Outbound cloud connection rules**: `GET/PUT /workspaces/{ws}/networking/communicationPolicy/outbound/cloudConnections`. Requires OAP enabled.
- **Outbound gateway rules**: `GET/PUT /workspaces/{ws}/networking/communicationPolicy/outbound/gateways`. Requires OAP enabled.
- **Inbound External Data Shares bypass policy (new, July 2026 spec, Preview)**: `GET/PUT /workspaces/{ws}/networking/communicationPolicy/inbound/externalDataShares`. Body: `{"defaultAction":"Allow|Deny"}` — no `rules` array (unlike the other inbound/outbound policies). GET requires *viewer*+ role; PUT (`fabio workspace set-inbound-external-data-shares-policy`) requires *admin* role and is marked Preview by Microsoft. Both GET and PUT return an `ETag` response header (not present on the other networking policy endpoints) for optimistic concurrency — PUT accepts an optional `If-Match` request header. fabio surfaces the header as an `etag` field merged into the JSON body (`client.get_with_etag()` / `client.put_with_if_match()`); `fabio workspace get-inbound-external-data-shares-policy` returns `{"defaultAction":"...","etag":"\"...\""}` and `set-inbound-external-data-shares-policy --if-match "<etag>"` passes it back. The PUT response body itself is empty — fabio synthesizes `{"etag":"..."}` from the header alone.
- **Dataset storage format (Power BI API)**: `GET /v1.0/myorg/groups/{id}` returns `defaultDatasetStorageFormat` field (value: `"Small"` or `"Large"`). `PATCH /v1.0/myorg/groups/{id}` with `{"defaultDatasetStorageFormat":"Large"}` changes it. PATCH returns empty 200.
- **`modifyDefaultTier` uses query parameter**: `POST /workspaces/{ws}/onelake/modifyDefaultTier?defaultTier=Hot` with empty body `{}`. NOT a JSON body field. Supported values: `Hot`, `Cool`, `Cold`.
- **Default tier values (corrected)**: `"Hot"`, `"Cool"`, or `"Cold"` (PascalCase). All three tiers are supported.
- **List workspaces `roles` filter**: `GET /workspaces?roles=Admin,Member` supports server-side filtering by the caller's role in the workspace. Comma-separated values.
- **`capacityRegion` moved to `WorkspaceInfo`**: The spec relocated the read-only `capacityRegion` field from the create-workspace response definition to the shared `WorkspaceInfo` definition used by `list`/`show`/`update` responses (no field removed, just consolidated so it now consistently appears across all workspace read responses, including `list`). No fabio code change needed — fabio passes workspace JSON through untyped, and `capacityRegion` was already surfaced in `workspace show`/`list`/`create` output examples.
- **Reset shortcut cache is LRO**: `POST /workspaces/{ws}/onelake/resetShortcutCache` returns 200 or 202 (LRO). Requires `OneLake.ReadWrite.All` scope. Returns `API_ERROR` ("missing or invalid information") on workspaces that have no cached shortcut data — this is a no-op error, not a permission issue.
- **Folder create body**: `POST /workspaces/{ws}/folders` with `{"displayName": "<name>", "description"?: "<desc>", "parentFolderId"?: "<id>"}`. Returns created folder with `id`, `displayName`.
- **Folder move body**: `POST /workspaces/{ws}/folders/{id}/move` with `{"targetFolderId": "<id>"}`. Use `null` or omit to move to workspace root.
- **Folder update returns updated object**: `PATCH /workspaces/{ws}/folders/{id}` with `{"displayName"?: "...", "description"?: "..."}` returns the updated folder object.
- **Folder delete requires empty children**: Deleting a folder with items/subfolders inside returns an error. Delete children first.
- **Network policy GET returns full topology**: `GET /workspaces/{ws}/networking/communicationPolicy` returns an object with `inbound` and `outbound` sections showing all configured rules.
- **Create body**: `{"displayName": "<name>", "description"?: "<desc>"}` — minimal, no capacity needed at creation time.
- **Service principal workspace creation is gated by a separate tenant setting (returns 401, not 403)**: A service principal that is allowed to use Fabric APIs can `GET /workspaces` (list/read succeeds with 200), but `POST /workspaces` (create) returns **`401 Unauthorized`** with `errorCode: "Unauthorized"` and message `"The caller is not authenticated to access this resource"` unless the tenant setting **"Service principals can create workspaces, connections, and deployment pipelines"** (Admin Portal > Tenant settings > Developer settings) is enabled AND the SP (or a security group containing it) is in the allowed list. This is a DIFFERENT setting from "Service principals can use Fabric APIs" (the latter only enables read access). Note the surprising status code: Fabric returns 401 (looks like an auth failure) rather than 403 (permission) — the token is fully valid (correct `aud`, `tid`, `appid`, `idtyp: app`, not expired), so re-authenticating does NOT help. fabio's `auth_required_hint()` (`src/errors.rs`) detects the `"caller is not authenticated"` message and emits a hint pointing at this tenant setting instead of the generic "run fabio auth login".
- **`get-settings` response**: `GET /workspaces/{ws}` returns full workspace object including `id`, `displayName`, `description`, `type`, `capacityId`, `capacityRegion`, `oneLakeEndpoints` (with `blobEndpoint` and `dfsEndpoint`), and `capacityAssignmentProgress` (value: `"Completed"`). The CLI extracts a `properties` sub-object if present; otherwise returns full response.
- **`update-settings` is generic PATCH**: `PATCH /workspaces/{ws}` with free-form JSON body. Same endpoint as `workspace update` but accepts any JSON (vs. `--name`/`--description` flags). Only `displayName` and `description` fields are accepted by the API; unknown fields (e.g., `automaticMetadataSync`) are silently ignored — the response omits them without error.
- **`automaticMetadataSync` is NOT exposed in any REST API**: This setting is portal-only. Passing it in PATCH body is silently dropped. No known REST endpoint configures this property.
- **applyTags/unapplyTags used the WRONG body field `tagIds` — the "API_ERROR on some tenants" was actually a fabio bug (found & fixed live)**: `POST /workspaces/{ws}/applyTags`, `/unapplyTags`, and the item-level `POST /workspaces/{ws}/items/{id}/applyTags`/`unapplyTags` take an `ApplyTagsRequest`/`ApplyWorkspaceTagsRequest` whose ONLY (required) field is **`tags`** (an array of tag ID UUIDs) — NOT `tagIds`. fabio sent `{"tagIds":[...]}` for ALL FOUR commands, which the API rejects with `InvalidInput: The request has an invalid input`. This was previously mis-documented here as a mysterious "returns API_ERROR on some tenants, root cause unknown" tenant limitation, and an e2e test even SKIPPED on the error — it was a plain field-name bug all along. Live-confirmed: `{tagIds}` → InvalidInput; `{tags}` → success (`{}`/200, tag applied). Fixed all four commands to send `{"tags": [...]}`. Live-validated end-to-end (create tag via admin → `item apply-tags`/`unapply-tags` and `workspace apply-tags`/`unapply-tags` → `applied`/`unapplied`). Offline dry-run e2e assert the body carries `tags` (not `tagIds`), and the workspace e2e no longer skips on the error.
- **OAP outbound restriction requires paid capacity (F64+)**: `PUT /workspaces/{ws}/networking/communicationPolicy` with outbound `defaultAction: "Deny"` returns FORBIDDEN ("Enabling outbound restriction is not allowed") on Trial (FTL4) capacity. All outbound sub-rule SET commands (git-outbound, cloud-connections, gateways) depend on outbound restriction being enabled first.
- **OAP inbound restriction works on Trial**: `PUT /workspaces/{ws}/networking/communicationPolicy` with inbound `defaultAction: "Deny"` succeeds on Trial capacity. However, `GET .../inbound/azureResourceInstances` returns NOT_FOUND even with inbound restriction enabled — requires actual Azure Private Endpoint infrastructure to populate.
- **Git outbound policy GET works without outbound restriction**: `GET .../outbound/git` returns `{"defaultAction":"Deny"}` even when workspace-level outbound restriction is not enabled. Only the SET (PUT) operation requires OAP to be active.
- **Tenant settings for networking**: `WorkspaceBlockOutboundAccess` and `WorkspaceBlockInboundAccess` must be enabled at tenant level (via admin API) as prerequisites for workspace-level networking policies. `AllowAccessOverPrivateLinks` controls private link access but does not affect the tag or basic networking functionality.
- **CMK encryption endpoints (Generally Available as of August 2026)**: Three workspace-scoped encryption endpoints:
  - `GET /workspaces/{ws}/encryption` — Returns `WorkspaceEncryptionDetail` with `encryptionDetail.keyIdentifier`, `encryptionDetail.encryptionStatus`, optional `previousEncryptionDetail`, and optional `workspaceEncryptionItemsDetails`.
  - `POST /workspaces/{ws}/encryption/assign` — Body: `{"keyIdentifier": "<versionless-key-uri>"}`. Returns 200 or 202 (LRO). Assigns a customer-managed key to the workspace. Requires Admin role.
  - `POST /workspaces/{ws}/encryption/reset` — Body: `{}`. Returns 200. Removes CMK config and reverts to Microsoft-managed keys. Requires Admin role.
- **EncryptionStatus enum values**: `Disabled`, `Active`, `EnableInProgress`, `DisableInProgress`, `Failed`.
- **Versionless key identifier required**: The `keyIdentifier` for `assign-encryption` must be a versionless Azure Key Vault URI (e.g., `https://myvault.vault.azure.net/keys/mykey`), NOT a versioned URI with the version GUID appended.
- **Admin list-workspaces is Generally Available as of August 2026**: `GET /admin/workspaces` is no longer marked Preview. `?include=encryption` adds `encryption.status` and `encryption.keyIdentifier` fields to each workspace in the response. `?encryptionStatus=<status>` filters results — only valid when `include=encryption` is also specified.

## Item API Behaviors Discovered

- **Item logical IDs are now first-class metadata and mutable for conflict resolution**: Item create/get/update/list responses include nullable `logicalId`; `null` means no logical ID has been assigned. `PATCH /workspaces/{workspaceId}/items/{itemId}/logicalId` requires `{"logicalId":"<uuid>"}` and returns `{"logicalId":"<uuid>"}`. The GUID must be non-zero and unique within the workspace. The operation requires item read+write permission, supports users/service principals/managed identities, and fails with `ActiveCiCdOperationInProgress` while a workspace CI/CD operation is active. Changing it can break automations that use the old logical ID or create duplicate-name lookup failures, so review dependent automations first. Fabio exposes this as `item update-logical-id` with local UUID/empty-GUID validation and `--dry-run`.
- **Bulk definition and item-move APIs are GA**: `bulkExportDefinitions`, `bulkImportDefinitions`, `bulkMove`, and single-item folder `move` no longer carry Beta/Preview warnings. Bulk export/import no longer accept or require `?beta=true`; child items still move with their parent and cannot be moved independently.
- **Type filter on list**: `GET /workspaces/{ws}/items?type={ItemType}` filters server-side. Type values are PascalCase (e.g., `Lakehouse`, `Notebook`, `Warehouse`).
- **Valid item types for create**: `CopyJob`, `Dashboard`, `DataAgent`, `DataPipeline`, `Dataflow`, `Environment`, `Eventhouse`, `Eventstream`, `GraphQLApi`, `KQLDashboard`, `KQLDatabase`, `KQLQueryset`, `Lakehouse`, `MLExperiment`, `MLModel`, `MirroredDatabase`, `MirroredWarehouse`, `Notebook`, `Ontology`, `Paginated Report`, `Reflex`, `Report`, `SQLDatabase`, `SQLEndpoint`, `SemanticModel`, `SparkJobDefinition`, `Warehouse`. Sorted, PascalCase. Hinted on invalid type errors.
- **Copy pattern**: `getDefinition` (LRO) from source → `GET` source metadata → `POST /workspaces/{dest}/items` with definition (LRO). Result includes new item's `id`, `displayName`, `type`.
- **Move pattern**: Copy + `DELETE /workspaces/{source}/items/{id}`. Atomic: delete only after successful copy.
- **Definition format query param**: `POST /workspaces/{ws}/items/{id}/getDefinition?format={fmt}` supports format selection.
- **Update definition metadata**: `POST /workspaces/{ws}/items/{id}/updateDefinition?updateMetadata=true` updates `.platform` metadata alongside definition parts.
- **Create/update-definition item options**: Generic `POST /workspaces/{ws}/items` accepts top-level `options` only when a `definition` is also present; options without a definition return `BadRequest`. Generic `updateDefinition` accepts the same top-level options object beside `definition`. `item create --definition ... --options ...` and `item update-definition --options ...` accept inline JSON or `@file`.
- **Bulk operations (all LRO)**:
  - `bulkExportDefinitions` retains a 128 MB serialized request limit. As of the December 8, 2026 spec, `bulkImportDefinitions` instead limits the total size of all `definitionParts` in the request. Fabio counts decoded payload bytes across items before submission. Requests containing any Fabric item type require a workspace on Fabric capacity (F SKU, including Fabric Trial); Power BI Premium capacity is sufficient only when every item is a Power BI item.
  - **Live Bulk Import acceptance (December 2026)**: Small notebook imports succeeded through the direct item command, workspace clone, and bulk deploy. A 24-notebook request with approximately 102 MB of decoded parts and 136 MB of serialized JSON reached Fabric, which returned `UnknownError`. The same batch shape with 112 MB of serialized JSON also returned `UnknownError`; the result does not establish an HTTP request size limit.
  - `POST /workspaces/{ws}/items/bulkExportDefinitions` — exports multiple item definitions. Body: `{"mode":"All"}` (all items) or `{"mode":"Selective","items":[{"id":"<uuid>"},...]}`. The former required `?beta=True` parameter was removed when the API reached GA in September 2026. Response: `{"itemDefinitionsIndex":[{"id":"...","rootPath":"...","displayName":"...","type":"..."}],"definitionParts":[{"path":"...","payload":"...","payloadType":"InlineBase64"}]}`. Only exports items caller has read+write permissions for. Items with protected sensitivity labels are excluded.
  - `POST /workspaces/{ws}/items/bulkImportDefinitions` — imports flat `definitionParts`. `options.allowPairingByName` matches items by display name instead of logical ID; `options.itemOptionsByLogicalId` applies item-type-specific definition options to individual imported items. Each entry is `{"logicalId":"<uuid>","options":{...}}`, and a logical ID may appear at most once. The former required `?beta=True` parameter was removed at GA.
  - **Bulk import member result contract (documentation + mocks, not a new live validation)**: the [documented response](https://learn.microsoft.com/en-us/rest/api/fabric/core/items/bulk-import-item-definitions) uses `importItemDefinitionsDetails[]` with `itemDisplayName`, `itemType`, `itemId`, `operationStatus` and optional `errorDetails`. Status values include `Succeeded`, `Failed`, `SucceededDespiteFailures`; HTTP/LRO success is not success of every member. The older `displayName`/`type`/`id`/`status` parsing missed documented rows and counted missing rows as success. Deployment aggregation now requires a unique coherent complete success with nonzero UUID (and known update target identity agreement), accepts coherent legacy aliases and reports unusable results as `BULK_RESULT_UNVERIFIED`. Failed/partial rows retain native error metadata without fabricating HTTP submission evidence. Shared bulk-request errors cannot establish each member's remote outcome.
  - `POST /workspaces/{ws}/items/bulkMove` — moves multiple items between folders/workspaces
  - **Git integration blocker**: Both `bulkExportDefinitions` and `bulkImportDefinitions` fail with `ActiveCiCdOperationInProgress` error when the workspace has Git integration connected. Disconnect Git first (`fabio git disconnect --workspace <WS>`) or use `deploy export/apply` instead (which uses per-item `getDefinition`/`updateDefinition` and is not affected by Git).
  - **Workspace clone**: `fabio workspace clone --source <WS> --dest <WS>` orchestrates bulk export → transform → bulk import. Supports `--allow-pairing-by-name` and `--item-types` for selective cloning.
- **External data shares — recipient is a discriminated union; the old shape returns HTTP 500 (found & fixed live)**: CRUD at `/workspaces/{ws}/items/{id}/externalDataShares`. Create body: `{"paths":[...], "recipient":{...}}` where `paths` must start with `Files/` or `Tables/`. The `recipient` is a **discriminated union on `type`** (`CreateExternalDataShareRequest` → `BaseExternalDataShareRecipient`): a **User** recipient is `{"type":"User","userPrincipalName":"<email>","tenantId":"<id>"?}` (email required, tenantId optional); a **ServicePrincipal** recipient is `{"type":"ServicePrincipal","principalId":"<object-id>","tenantId":"<id>"}` (both required). fabio previously sent the OLD shape `{"tenantId","objectId","recipientType"}` (and a bare `{"tenantId"}` for "whole tenant") — **all three are rejected by the deployed API with `InternalServerError: An error occured` (HTTP 500)**, so `item create-external-data-share` was completely broken for every recipient. Live-verified: old User/SP/bare shapes → 500; new `{type,userPrincipalName}` and `{type,principalId,tenantId}` → success (`status: Pending`). There is no longer a "share with the entire tenant" mode — every share targets a specific User (by email) or ServicePrincipal (by id+tenant). Fixed: `create-external-data-share` now takes `--recipient-type User|ServicePrincipal` (default User), `--recipient-email` (User), `--recipient-id` (SP principalId), `--recipient-tenant-id` (required for SP, optional for User); the pure `build_eds_recipient` builds the correct union and enforces the per-type required fields before any network call. Response `recipient` echoes `type`+`userPrincipalName` (User) or `type`+`tenantId`+`principalId`+`recipientObjectId` (SP). Testing requires the tenant setting **`AllowExternalDataSharingSwitch`** ("External data sharing") enabled AND a FOREIGN recipient tenant id (same-tenant is rejected with `InvalidInput: External data sharing in the same tenant is not allowed`). Pure `build_eds_recipient` is unit-tested; both recipient types are live-validated end-to-end via the CLI + offline dry-run regression e2e.
- **External data shares (legacy note, superseded above)**: Accept invitations at `/externalDataShares/invitations/{id}/accept`.
- **`get-invitation` requires a `providerTenantId` query param — the command was broken (found & fixed live)**: `GET /externalDataShares/invitations/{invitationId}` REQUIRES `?providerTenantId=<id>` (the tenant that issued the invitation). fabio omitted it — the URL without the param does not match the route (`NOT_FOUND: The endpoint or resource could not be found`). Fixed: `item get-invitation` gained a required `--provider-tenant-id`. Live-verified: WITH it → the request routes correctly (returns `TenantSwitchDisabled` when the "Users can accept external data shares" tenant setting is off — a semantic gate), vs the old `NOT_FOUND`.
- **Move to folder**: `POST /workspaces/{ws}/items/{id}/move` with `{"targetFolderId": "<id>"}`. Omit `targetFolderId` or pass `null` to move to workspace root.
- **Identity assignment (`assign-identity`) needs `assignmentType` + `?beta=true` — the command was broken (found & fixed live)**: `POST /workspaces/{ws}/items/{id}/identities/default/assign` associates the caller as the item's managed identity. It has TWO hard requirements fabio was missing: (1) the body `UpdateItemIdentityRequest` REQUIRES `assignmentType` (enum, currently only `"Caller"`); (2) the endpoint is gated behind a REQUIRED `?beta=true` query param. fabio posted an EMPTY `{}` body to the URL WITHOUT `?beta=true`, so every call failed — live-confirmed: no beta → `BetaParameterRequired: The beta query parameter must be set to true`; beta but empty body → `InvalidInput`. Fixed: `assign-identity` now sends `{"assignmentType":"Caller"}` (via a new `--assignment-type` flag defaulting to `Caller`) to `.../assign?beta=true`. Live-verified the corrected shape is accepted (a Lakehouse returns the semantic `InvalidInput: The requesting user is already the identity of the artifact` — a business idempotency response, NOT a shape rejection — proving beta+assignmentType are parsed; a Notebook returns `OperationNotSupportedForItem`, i.e. not all item types support it). Offline dry-run e2e asserts the `assignmentType` body field.
- **Identity assignment (legacy note)**: `POST /workspaces/{ws}/items/{id}/identities/default/assign`.
- **Tags**: `POST /workspaces/{ws}/items/{id}/applyTags` and `/unapplyTags` with `{"tags": [...]}` (field is `tags`, not `tagIds` — see the applyTags bug note above).
- **Tags returned inline**: The `Item` response schema includes a `tags` array (`[{"id": "<uuid>", "displayName": "..."}]`) when tags are applied. Absent when no tags — same omission pattern as `sensitivityLabel`. This applies to both standard workspace-scoped endpoints and admin endpoints. No `include` parameter needed.
- **Tags cannot be set at creation**: The `CreateItemRequest` body does NOT support a `tags` field. Tags must be applied post-creation via `applyTags`.
- **No server-side tag filtering**: No query parameter exists to filter items/workspaces by tag. Client-side filtering via JMESPath: `--query "data[?tags[?displayName=='Production']]"`.
- **Tag names inline (no UUID resolution needed)**: Unlike sensitivity labels (which return only UUIDs), tags return `displayName` directly in the item response. No separate resolution step needed.
- **Hard delete query param**: `DELETE /workspaces/{ws}/items/{id}?hardDelete=true` permanently deletes (skips recycle bin). Supported on all workspace-scoped item types.
- **List server-side filtering**: `GET /workspaces/{ws}/items` supports query params: `type={ItemType}` (single type filter), `rootFolderId={folderId}` (items in a specific folder), `recursive={true|false}` (include items in subfolders), `include={type1,type2}` (additional metadata to include in response). The `--folder`, `--recursive`, and `--include` CLI flags map to these query params.
- **Relations (beta)**: `GET /workspaces/{ws}/items/{id}/relations/upstream?beta=true` and `.../relations/downstream?beta=true` return `{"items":[...],"relations":[...],"workspaces":[...]}` — a graph fragment, not a paginated list. `items` are related items (id/type/displayName/workspaceId), `relations` are edges (`itemId`, `dependentOnItemId`, `relationType`), `workspaces` resolves the workspace IDs referenced by cross-workspace relations. `relationType` values: `CascadeDelete`, `WeakAssociation`, `Datasource`, `PushData`, `Orchestration`, `Shortcut`, `HiddenInWorkspace`. Requires `?beta=true` query param — omitting it returns an error. Rendered via `render_object` (not `render_list_with_token`) since it is not paginated.

## Lakehouse API Behaviors Discovered

- **Materialized lake view refresh run inspection (Dec 2026 spec, Preview)**: `GET /workspaces/{ws}/lakehouses/{id}/jobs/refreshMaterializedLakeViews/instances` is paginated and adds optional run `properties`: `mlvExecutionDefinitionId`, submission-time `displayName`, submitter `owner`, executed `settings` (`environment`, `refreshMode`), and terminal-only `mlvSummary` counts. `POST .../instances/{jobInstanceId}/queryMaterializedLakeViewExecutionDetails` is semantically read-only and requires a `materializedLakeView` reference containing owning lakehouse `ById`, `schemaName`, and `name`; the owning lakehouse may differ from the lakehouse in the URL. Schema and view name are matched case-insensitively against the selected run, even after rename/drop. Responses are status-discriminated (`NotStarted`, `InProgress`, `Completed`, `Failed`, `Cancelled`, `Skipped`), omit unavailable properties rather than returning null, and report kind (`Sql|PySpark`), refresh type (`Optimal|Full`), optional Spark IDs, timing, all-or-none row metrics, and failed-run diagnostics (`User|System`, code, message).
  - **Live acceptance**: After a Spark-authored MLV was refreshed, job history progressed through `NotStarted`, `InProgress`, and `Completed`. The completed job had `properties.mlvSummary`, and querying the same view/run under `--readonly` returned `kind: Sql`, `refreshType: Optimal`, and `status: Completed`.
- **Materialized lake view job-instance lineage (Dec 22 2026 spec, Preview)**: `GET .../jobs/refreshMaterializedLakeViews/instances/{jobInstanceId}/lineage` returns the immutable dependency graph selected for that run as a flat, authorization-filtered `value` list. Nodes are discriminated by `nodeType` (`MaterializedLakeView`, `DeltaTable`, `Shortcut`); every node has `fullyQualifiedName`, immediate visible `upstream` references, `matchesFilter`, and status. MLV nodes additionally expose authoring language (`Sql|PySpark`), optional notebook reference, timing/duration, and `User|System` diagnostics. Source nodes always report `Completed`. Pagination is service-controlled with no page-size parameter: follow the token until omitted even after an empty page, keep filter/order fixed, and do not infer graph/execution order from the default order. Filters cover `fullyQualifiedName` and `status` (maximum 4096 characters/50 conditions); ordering is only `durationMs asc|desc`, with missing durations last. A queued unevaluated graph is an empty 200; unknown/retained-away lineage is 404; dependency outages are 503 with `Retry-After`, never stale or fabricated empty data.

- **CSV load fixtures need non-hidden filenames:** a dot-prefixed temporary CSV
  (such as the default `NamedTempFile` name) failed `upload-table` during live
  OneLake-model fixture setup, while an ordinary CSV filename loaded successfully.
  Use a temporary directory with an explicitly named `regression.csv`, not a
  dot-prefixed source file. The deployment/governance suite also waits for the
  newly created lakehouse's SQL endpoint provisioning status to become `Success`
  before loading its fixture.
- **Load table format validation**: Only `"Csv"` and `"Parquet"` are valid (PascalCase). JSON is NOT supported by the Fabric REST API. Mode values: `"Overwrite"`, `"Append"` (PascalCase).
- **Load table body (Csv)**: `{"relativePath": "<path>", "pathType": "File", "mode": "Overwrite", "formatOptions": {"format": "Csv", "header": true, "delimiter": ","}}`. The `format` key is INSIDE `formatOptions` (discriminated union pattern).
- **Load table body (Parquet)**: `{"relativePath": "<path>", "pathType": "File", "mode": "Overwrite", "formatOptions": {"format": "Parquet"}}`. Do NOT include `header`/`delimiter` with Parquet — API rejects mixed format options.
- **Load table with schema (multi-schema lakehouses)**: `POST /workspaces/{ws}/lakehouses/{id}/schemas/{schemaName}/tables/{table}/load?beta=true`. Uses same body format as standard load-table. Requires `?beta=true` query param. Falls back to standard path when `--schema` is not specified.
- **Upload-table workflow**: Upload file to `Files/.staging/{filename}` → POST load-table → delete staging file (best-effort cleanup).
- **Table health check — `sys.sp_get_table_health_metrics` (GA, verified live)**: `fabio lakehouse table-health --table <schema.table>` runs `EXEC sys.sp_get_table_health_metrics @table_name = N'<table>'` over TDS against the lakehouse SQL analytics endpoint (reuses `resolve_lakehouse_sql` + `execute_and_render_sql`). Read-only (no data mutation). Result is a **single row** with `PotentialAnomalyType` (int: `0`=None, `1`=Invalid file statistics, `3`=Many small files), `PotentialAnomalyDescription`, `PhysicalRowCount`, `DeletedRowCount`, `FileCount`, `FileSizeInBytes`, and histogram bins (`FileRowCount[…]`, `FileSize[…]`, `FileDeletedRowCount[…]`). Schema defaults to `dbo` if omitted (`--table FactSales` == `--table dbo.FactSales`). **A newly created/loaded table is NOT immediately visible** to the SQL endpoint — metadata sync lags ~30–60s after `upload-table`/`load-table`, returning SQL error 208 (`Invalid object name`) or 33268 until synced (the e2e test polls a `SELECT COUNT(*)` before running the health check). The table name is embedded as an escaped `N'…'` literal (single quotes doubled) so it is injection-safe; empty/whitespace names are rejected client-side.
- **Table listing uses `"data"` key**: Unlike other list endpoints that use `"value"`, `GET /workspaces/{ws}/lakehouses/{id}/tables` returns `{"data": [...]}`.: Unlike other list endpoints that use `"value"`, `GET /workspaces/{ws}/lakehouses/{id}/tables` returns `{"data": [...]}`.
- **Shortcut creation**: `POST /workspaces/{ws}/items/{id}/shortcuts` with body `{"name": "<name>", "path": "<target_path>", "target": {<target_type>: <target_config>}}`. Optional `?shortcutConflictPolicy={policy}` query param (`Abort` or `GenerateUniqueName`).
- **Bulk shortcut creation**: `POST /workspaces/{ws}/items/{id}/shortcuts/bulkCreate?shortcutConflictPolicy={policy}` with `{"createShortcutRequests": [...]}`. LRO.
- **Shortcut get/delete path**: `GET/DELETE /workspaces/{ws}/items/{id}/shortcuts/{path}/{name}` — path and name are URL path segments.
- **Enable schemas on create**: `{"displayName": "...", "creationPayload": {"enableSchemas": true}}` enables multi-schema lakehouse.
- **Schemas-enabled lakehouses reject the REST tables/load endpoints (`UnsupportedOperationForSchemasEnabledLakehouse`, verified live)**: For a lakehouse created with `--enable-schemas`, `GET /workspaces/{ws}/lakehouses/{id}/tables` AND `POST .../tables/{table}/load` (the NON-schema paths) both fail HTTP 400 `UnsupportedOperationForSchemasEnabledLakehouse: The operation is not supported for Lakehouse with schemas enabled.` Two fabio consequences: (1) **`lakehouse list-tables` falls back to OneLake enumeration** — it lists the schema directories under `Tables/` then the table directories under each `Tables/<schema>/` via a non-recursive OneLake DFS filesystem-list, returning `{name, schema, type:"Managed", format:"Delta", location}` rows (the `client::list_onelake_dir` helper; the REST path is used first and the fallback only fires on the schemas-enabled error, so non-schema lakehouses are unchanged). (2) **`load-table`/`upload-table` require `--schema`** → they route to `POST .../schemas/{schema}/tables/{table}/load?beta=true` (the schema-aware endpoint, which DOES work). `upload-table` gained `--schema` (parity with `load-table`); when `--schema` is omitted on a schemas-enabled lakehouse, fabio maps the raw API error to a teaching hint pointing at `--schema` (`map_schemas_enabled_error`). **OneLake DFS directory-scoping gotcha**: the item-in-path list shape (`/{ws}/{item}?resource=filesystem&directory=Tables`) does NOT scope `directory` to a subtree — it must be the workspace-scoped shape (`/{ws}?resource=filesystem&recursive=false&directory={item}/Tables`), which BOTH `list_onelake_dir` and (since the `list-files --path` fix) `list_onelake_files` use. **Fabric Spark reads a public/anonymous Azure blob directly** via `wasbs://<container>@<account>.blob.core.windows.net/<path>` with no credential config (used to reproduce the Lakehouse E2E tutorial ingestion from the public WWI sample blob into `Tables/<schema>/...`).
- **Sync algorithm**: Lists both source and destination from root (avoiding DFS virtual view doubling), builds file maps keyed by relative path, compares ETags (default) or Content-MD5 (`--checksum`), copies files with different/missing ETags, optionally deletes orphan files at destination (`--delete`).
- **Sync server-side dedup**: When a file needs copying, checks if any existing destination file has the same content hash (ETag in default mode, Content-MD5 in checksum mode). If so, performs a same-lakehouse copy (faster than cross-lakehouse). Output includes `"dedupCopied"` count.
- **Sync rename detection**: When `--delete` is active, detects files renamed at source by matching source-only files with dest-only files. Two-pass detection: (1) ETag match (zero-cost, works for files uploaded with MD5 stored), (2) Content-MD5/size match via HEAD requests when `--checksum` is active (works for all files including Fabric-generated). Detected renames use atomic O(1) DFS rename at the destination instead of copy + delete. Output includes `"renamed"` count.
- **Sync rename detection limitation**: OneLake DFS rename (`x-ms-rename-source`) changes the ETag when the file was NOT uploaded with `x-ms-content-md5`. Files uploaded with fabio (which stores MD5) preserve ETags on rename. Fabric-generated files (Spark, pipelines) do not have Content-MD5, so checksum mode falls back to unique-size matching.
- **Sync filtering**: `--include`/`--exclude` glob patterns (semicolon-separated); `--min-size`/`--max-size` with K/M/G suffixes; `--no-recursive` for top-level only. Filters apply to source map before comparison. With `--delete`, excluded files are also excluded from deletion scope.
- **Sync modes**: `--size-only` (compare by size only), `--no-overwrite` (only copy new files), `--force` (mirror mode, overwrite all), `--existing` (only update files already at dest).
- **Sync safety**: `--max-delete=NUM` skips ALL deletions if count exceeds NUM (prevents catastrophic mistakes). Output includes `"deletionsSkipped": true`.
- **Sync move semantics**: `--remove-source-files` deletes source files after successful transfer. Output includes `"sourceRemoved": N`.
- **Sync observability**: `--itemize` outputs per-file actions on stderr (`[copy]`, `[rename]`, `[delete]`, `[skip]`).
- **Sync command flag structure**: The `lakehouse sync` command uses explicit source/destination flags (NOT the standard `--workspace`/`--id` pattern used by other lakehouse commands). Source flags: `--source-workspace`, `--source-id`, `--source-path`. Destination flags: `--dest-workspace`, `--dest-id`, `--dest-path`. The `--local` flag replaces the source flags for local-to-remote sync.
- **Sync local-to-remote** (`--local`): Syncs a local directory to a remote lakehouse path. Builds file map from local filesystem, compares by size (default) or Content-MD5 (`--checksum`), uploads only new/changed files via parallel DFS upload (which stores Content-MD5). All filtering flags work (`--include`, `--exclude`, `--min-size`, `--max-size`, `--no-recursive`). Rename detection and server-side dedup are skipped (not applicable for local sources). `--remove-source-files` deletes local files after successful upload (move semantics). Mutually exclusive with `--source-workspace`/`--source-id`/`--source-path`.
- **Parallel execution**: All multi-file operations (upload, copy-file, move-file, delete-table, copy-table, move-table, sync) use concurrent execution with rate-limit retry.
- **Glob patterns**: Local globs via `glob::glob()`, remote globs via listing + pattern match, table globs via table list API + pattern match.
- **Materialized views**: `POST /workspaces/{ws}/lakehouses/{id}/jobs/refreshMaterializedLakeViews/instances` triggers refresh. Schedule management at `.../jobs/refreshMaterializedLakeViews/schedules`. Schedule request bodies (`CreateLakehouseRefreshMaterializedLakeViewsScheduleRequest`/`Update...`) may include an optional `executionData.mlvExecutionDefinitionId` field referencing a materialized lake view execution definition — pass it via `--file`/`--content` JSON body.
- **MLV execution definitions (new)**: CRUD at `/workspaces/{ws}/lakehouses/{id}/mlvexecutiondefinitions` (list/create) and `.../mlvexecutiondefinitions/{defId}` (show/update/delete). An execution definition groups: `currentLakehouseExecutionContext` (discriminated union, `mode`: `All` | `Selected` with `selectedMlvs: [<fqn>]`), `extendedLineageExecutionContext` (same discriminator shape but with `selectedLakehouses: [{id}]` for cross-lakehouse lineage), and optional `settings` (`environment`: Spark environment item reference, `refreshMode`: `Optimal` (default) | `Full`). `displayName` and `currentLakehouseExecutionContext` are required on create; all fields are optional (partial-update) on update. List response key is `"value"` (standard pagination via `continuationUri`/`continuationToken`).
- **Table maintenance**: `POST /workspaces/{ws}/items/{id}/jobs/instances?jobType=TableMaintenance` with `executionData` payload. NOT the legacy path-based endpoint.
- **Optimize-table payload**: `{"executionData": {"tableName": "X", "optimizeSettings": {"vOrder": true, "zOrderBy": ["col1","col2"]}}}`. The `vOrder` flag enables V-Order compaction. `zOrderBy` is optional — accepts an array of column names for Z-Order clustering.
- **Vacuum-table payload**: `{"executionData": {"tableName": "X", "vacuumSettings": {"retentionPeriod": "7:00:00:00"}}}`. Retention format is `D:HH:MM:SS` (days:hours:minutes:seconds). Example: 30 hours → `"1:06:00:00"`, 48 hours → `"2:00:00:00"`, 168 hours (default) → `"7:00:00:00"`.
- **Table maintenance schema support**: Both optimize and vacuum accept optional `"schemaName"` in `executionData` for multi-schema lakehouses.
- **Table maintenance response**: Returns 202 (accepted) with job instance details, or empty body on some capacity sizes. Fire-and-forget (no LRO polling needed — job runs asynchronously).
- **Table-schema via Delta log**: Read table schema without Spark/SQL by downloading `_delta_log/*.json` commit files from OneLake DFS. Delta commit files are NDJSON (newline-delimited JSON). The `metaData` action contains `schemaString` which is a JSON-encoded string of the Spark StructType schema.
- **Delta log path**: `Tables/{tableName}/_delta_log/` contains numbered JSON commit files (e.g., `00000000000000000000.json`). Schema may only exist in the first commit or in commits that change the schema — must iterate from newest to oldest.
- **Delta schemaString format**: `{"type":"struct","fields":[{"name":"col1","type":"string","nullable":true,"metadata":{}}]}`. Field types include: `string`, `integer`, `long`, `double`, `float`, `boolean`, `date`, `timestamp`, `binary`, `decimal(P,S)`, plus complex types (`array<T>`, `map<K,V>`, `struct<...>`).
- **DFS directory listing for Delta log**: Use `list_onelake_files(ws, id, Some("Tables/{name}/_delta_log"))`. Returns file paths that may include the item-id prefix (e.g., `{item_id}/Tables/...`). Strip prefix before downloading.
- **No checkpoint support**: Current implementation only reads `.json` commit files (matching Microsoft's `fab` CLI behavior). For tables with 10+ commits, the schema may exist only in a Parquet checkpoint — not yet handled.
- **Livy sessions**: `GET /workspaces/{ws}/lakehouses/{id}/livySessions` lists active sessions.
- **Get/Update definition**: LRO via `/workspaces/{ws}/lakehouses/{id}/getDefinition` and `/updateDefinition`.
- **ADLS Gen2 shortcut list-files limitation**: After creating an ADLS Gen2 shortcut, `list-files` on the shortcut path may not show the actual storage files. The OneLake DFS layer virtualizes the path and may return the lakehouse internal structure (Files/, Tables/, Functions/) instead of the blob contents. This is a Fabric platform behavior — the files ARE accessible for `load-table` operations. Agents should NOT waste time debugging list-files when shortcuts don't show expected files; instead proceed directly with load-table using the expected path (e.g., `Files/shortcutname/file.csv`).
- **Shortcut propagation delay**: After creating a shortcut, allow 5-10 seconds before accessing files through it. If `load-table` returns NOT_FOUND, retry after a short wait.

## Notebook API Behaviors Discovered
- **Creation uses generic items endpoint**: `POST /workspaces/{ws}/items` with `{"type": "Notebook", "displayName": "...", "definition": {...}}`. NOT `/notebooks`.
- **Delete uses generic items endpoint**: `DELETE /workspaces/{ws}/items/{id}` (not `/notebooks/{id}`).
- **ipynb format**: Definition uses `"format": "ipynb"` with part path `notebook-content.py`. The payload is a base64-encoded Jupyter notebook JSON.
- **Cell source must be list of strings**: Each cell's `source` field is an array of strings (one per line with `\n` suffix), NOT a single string.
- **Lakehouse binding via `trident` metadata**: `--lakehouse` flag injects `metadata.trident.lakehouse` into the ipynb JSON with `default_lakehouse`, `default_lakehouse_name`, `default_lakehouse_workspace_id`, `known_lakehouses`.
- **Run mechanism**: `client.run_notebook(workspace, id)` → `POST /workspaces/{ws}/items/{id}/jobs/instances?jobType=RunNotebook`. Returns 202 + Location header with job instance URL.
- **Status polling (--wait)**: Polls `GET /workspaces/{ws}/items/{id}/jobs/instances/{job_id}` every 5 seconds. Default timeout 600s.
- **Terminal statuses**: `Completed`, `Failed`, `Cancelled`. Continue polling on `NotStarted`, `InProgress`, `Deduped`.
- **Failure info**: Extracted from `failureReason.message` in job instance response.
- **Cancel**: `POST /workspaces/{ws}/items/{id}/jobs/instances/{job_id}/cancel`.
- **Get job instance (beta)**: `GET /workspaces/{ws}/notebooks/{id}/jobs/execute/instances/{job_id}?beta=true` — uses notebook-specific path with beta flag.
- **Livy sessions**: `GET /workspaces/{ws}/notebooks/{id}/livySessions` lists active Livy sessions for a notebook.
- **Spark cold start**: First notebook run on small capacity can take 2-5 minutes to transition from `NotStarted` to `InProgress`.
- **Run with parameters**: `POST /workspaces/{ws}/items/{id}/jobs/instances?jobType=RunNotebook` accepts optional body `{"parameters": [{"name":"p1","value":"v1","type":"Text"}], "executionData": {"computeType": "..."}}`. `--parameters` is a JSON array of name/value/type objects. `--compute-type` wraps in executionData. `--execution-data` provides full JSON override.
- **Parameter type values**: `Text`, `Int`, `Long`, `Double`, `Bool`, `DateTime` (match Fabric Notebook parameter types).
- **executionData fields**: `computeType` (e.g., `"Spark"`, `"DataFactory"`) plus other job-type-specific fields. `--execution-data` JSON is merged into the request body directly.

## Environment API Behaviors Discovered
- **Library upload/import request bodies are required binary content (December 2026 schema correction)**: `POST .../staging/libraries/{libraryName}` requires the library bytes as an `application/octet-stream` body, and `POST .../staging/libraries/importExternalLibraries` requires the raw `environment.yml` bytes the same way. These are not empty POSTs and not JSON/base64 wrappers; fabio sends file/inline content verbatim.
- **Custom live-pool receipt/wait acceptance (November 2026):** With explicit compute approval, published an owned Environment on an owned custom Spark pool, submitted exactly one hydration job, observed a bounded local timeout, requested cancellation of the accepted job and independently read that same job as `Cancelled`. The shared receipt-aware runner preserves job identity and never replays to recover bookkeeping/observation. This validates submission/observation/cancellation, not a fully hydrated or currently warm pool. Owned workspace cleanup was verified separately.
- **Custom live-pool compute contract boundary:** The release Spark compute routes require explicit `beta=false` and array `sparkProperties`; the `beta=true` preview uses dictionary properties and does not define hydration settings. An initial typed update against the initial pool selection was rejected as `SparkSettingsInvalidInstancePool`. An explicitly selected owned custom pool plus a reviewed release-shape PATCH succeeded and published with support `Enabled`. Pool choice and contract were both changed, so the first rejection alone does not isolate a cause. No implicit API fallback or tenant-setting change is justified. The CLI now supports explicit `--compute-api release` for these compute reads/updates, retaining beta as the default.
- **Explicit release compute live acceptance (November 2026):** On an owned Environment/custom Spark pool, exercised raw release configuration followed by typed array-property replacement/addition and a second typed update. Unchanged properties and hydration settings persisted, published readback matched the intended values with support `Disabled`, and a default read retained dictionary properties. No hydration activation was created. Bare environment runtime was 2.0. The exact opt-in `release_spark_compute_configuration_lifecycle_live` test does not submit a job; cleanup covers the Environment, custom pool and disposable workspace.
- **Staging/publish workflow**: Changes are staged first, then published as a separate step. All modifications go to staging area.
- **Publish is fire-and-forget**: `POST /workspaces/{ws}/environments/{id}/staging/publish` with empty body `{}`. Not LRO — returns immediately.
- **Cancel publish**: `POST /workspaces/{ws}/environments/{id}/staging/cancelPublish` with empty body.
- **Spark settings dual endpoints**: `GET .../sparkcompute` (published) vs `GET .../staging/sparkcompute` (pending changes). Update goes to staging: `PATCH .../staging/sparkcompute`.
- **Definition file**: Part path is `environment.metadata.json`.
- **Library management**: Published at `/libraries`, staging at `/staging/libraries`. Delete uses query param: `DELETE .../staging/libraries?libraryToDelete={name}`.
- **External libraries**: Export via `GET .../libraries/exportExternalLibraries`. Import via `POST .../staging/libraries/importExternalLibraries`. Remove via `POST .../staging/libraries/removeExternalLibrary` with `{"name":"<name>","version":"<version>"}` (see the removeExternalLibrary bug note below).
- **`remove-staging-library` requires `{name, version}` — the command was broken (found & fixed live)**: `POST .../staging/libraries/removeExternalLibrary` (`RemoveExternalLibrariesRequest`) REQUIRES BOTH `name` AND `version` (the exact library version). fabio sent `{"libraryToRemove":"<name>"}`, which the API rejects with `EnvironmentValidationFailed: Invalid request. Provide the name and version of external library to be deleted.` — and a `{name}`-only body fails the same way (version really is required). Fixed: `remove-staging-library` now sends `{"name":<library_name>,"version":<library_version>}` via a new REQUIRED `--library-version` flag. Live-verified end-to-end: import `fuzzywuzzy==0.18.0` (environment.yml, octet-stream) → `remove-staging-library --library-name fuzzywuzzy --library-version 0.18.0` → `{status:"removed"}`; the wrong/name-only bodies fail with the "Provide the name and version" error. Offline dry-run e2e assert the `name`+`version` body.
- **External-libraries import/export are RAW FILES, not JSON (verified live — fixes a fabio bug)**: `importExternalLibraries` requires `Content-Type: application/octet-stream` and the RAW `environment.yml` bytes (public-libraries / Azure Artifact Feed YAML). Sending JSON (or any other content type) fails with `EnvironmentValidationFailed: Invalid request. Expected content type application/octet-stream.`; a valid `environment.yml` returns `{}` (200). Symmetrically, `exportExternalLibraries` returns the RAW `environment.yml` TEXT (not JSON) — parsing it as JSON fails with "Invalid JSON response". fabio previously POSTed JSON on import (broken — couldn't even read a YAML file, failed at its own JSON parse) and JSON-parsed the export response (broken). Fixed: `environment import-staging-libraries` now reads the file/`--content` verbatim and posts it as octet-stream via `post_octet_stream`; `export-staging-libraries`/`export-libraries` fetch via `get_text` and wrap the raw text as `{"externalLibraries": "<yaml>"}`. The octet-stream body is always parsed by the server as `environment.yml`; the Maven **pom.xml** "Import pom.xml" path (Spark 4.0+/runtime 2.0, Full mode, no OAP) uses a DIFFERENT, not-yet-identified endpoint (posting a pom.xml to `importExternalLibraries` — even with `?fileName=pom.xml`/`?type=maven` — still errors "Missing 'dependencies' key in environment.yml").
- **Upload staging library**: `POST /workspaces/{ws}/environments/{id}/staging/libraries/{libraryName}` with `Content-Type: application/octet-stream` body. Library name defaults to the filename if `--library-name` not specified. Returns 200 on success.
- **Get/Update definition are LRO**: Both use `poll: true`.
- **Create is LRO**: Returns 202, requires polling.
- **Staging spark compute — `runtimeVersion` + `sparkProperties` (verified live)**: `GET/PATCH .../staging/sparkcompute` returns/accepts `{instancePool, driverCores, driverMemory, executorCores, executorMemory, dynamicExecutorAllocation, sparkProperties, runtimeVersion}`. `runtimeVersion` defaults to `"1.3"` (Spark 3.5); `"2.0"` (Spark 4.1 / Delta 4.2 preview) is accepted and persists. `sparkProperties` is a flat `{key: "value"}` string map (e.g. `spark.native.enabled`, `spark.remote.shuffle.enabled`, `spark.synapse.diagnostic.emitter.*`). **PATCH semantics**: top-level fields MERGE (omitted fields preserved), but a supplied `sparkProperties` object REPLACES the whole map. fabio's `--runtime-version`/`--spark-property KEY=VALUE` (repeatable) flags therefore do a **read-merge-write** (GET current staging compute → set `runtimeVersion`, merge properties → PATCH) so existing properties/fields survive. The typed flags conflict with `--file`/`--content` (raw full-body replace). `--spark-property` splits on the FIRST `=` (value may contain `=`); empty key is rejected.
- **Environment custom live pools**: the release (`beta=false`) staging Spark compute contract accepts optional `customLivePoolSupport` (`Enabled`/`Disabled`) and `customLivePoolSettings`. Settings contain `maxClustersToHydrate` (minimum 1), `clusterIdleTimeout` (ISO 8601 `PT20M` through `PT24H`), and `customLivePoolLifespan` (`PT30M` through `PT24H`). Disabling support retains settings; sending `customLivePoolSettings: null` removes them; omission leaves them unchanged. `instancePool.maxClustersToHydrateLimit` is a read-only, capacity-dependent upper bound. Typed hydration flags now require explicit release selection; see the boundary above.

## Mirrored Database API Behaviors Discovered
- **Definition file**: Part path is `mirroring.json`.
- **Open mirroring (push-based, reverse-engineered live reproducing the Open Mirroring tutorial, Aug 2026)**: An OPEN mirrored database (no source connection — you push data files) is created by giving `mirroring.json` the source type **`GenericMirror`** with empty `typeProperties` (target `MountedRelationalDatabase`, `format: Delta`, `defaultSchema`): `{properties:{source:{type:"GenericMirror",typeProperties:{}},target:{type:"MountedRelationalDatabase",typeProperties:{defaultSchema:"dbo",format:"Delta"}}}}` (verified the exact accepted source enum — `Generic`/`OpenMirroring`/`GenericMirroring` are all rejected). `POST /mirroredDatabases` with ONLY a `displayName` (fabio's old `create`) leaves the item with NO definition — `getDefinition` then fails `MirroringDefinitionMissing`, so `create --open-mirroring` posts the item then `updateDefinition`s the GenericMirror definition. A freshly-created item is briefly `MirroredDatabaseNotReady` ("being initialized, retry later"), so the definition push RETRIES (6× / 12 s). **Landing zone** = `https://onelake.dfs.fabric.microsoft.com/<ws>/<mirroredDbId>/Files/LandingZone/<TableName>/` — push a numbered `<n>.parquet` (20-digit zero-padded, `00000000000000000001.parquet` for the initial full snapshot) per table plus a `_metadata.json` (`{"keyColumns":[...]}`) in each table folder; `mirrored-database landing-zone` prints the URL (pure string construction, no API call, `mutates:false`). The landing-zone upload is reachable via fabio's item-generic OneLake uploader — `fabio lakehouse upload --id <mirroredDbId> --dest-path Files/LandingZone/<Table>/<file>` works against a mirrored-database item (verified). Then `mirrored-database start`; Fabric monitors the landing zone and replicates to OneLake Tables. Pure `open_mirroring_definition` is unit-tested; the create(`--open-mirroring`)→get-definition→landing-zone loop is live-validated (`mirrored_database_open_mirroring_lifecycle`).
- **Start/stop mirroring**: `POST /workspaces/{ws}/mirroredDatabases/{id}/startMirroring` and `/stopMirroring` with empty body `{}`. Fire-and-forget (no LRO).
- **Status endpoints are POST, NOT GET (bug fix, verified live)**: `POST .../getMirroringStatus` and `POST .../getTablesMirroringStatus` — both are POST actions (an earlier note here wrongly claimed GET; fabio's `status`/`table-status` used `.get()` and returned `EntityNotFound: The requested resource could not be found` for every call — completely broken). Fixed to POST with an empty body `{}`. `getMirroringStatus` returns `{status}` (`Initialized`/`Running`/`Stopped`/…); `getTablesMirroringStatus` returns a PAGINATED per-table list `{continuationToken, continuationUri, data:[{sourceSchemaName, sourceTableName, status (e.g. Replicating), metrics:{processedBytes, processedRows, lastSyncDateTime}}]}`. `table-status` now renders the `data` array as a proper list (`{data:[…], count}` + continuation token) so agents can filter (e.g. `--query "[?status!='Replicating']"`). Live-verified on an open mirrored database: GET → `EntityNotFound`, POST → `{"status":"Initialized"}`.
- **`warehouse query` resolves a MirroredDatabase SQL endpoint (bug fix, verified live)**: A `MirroredDatabase` exposes its read-only SQL analytics endpoint (over the replicated OneLake Delta tables) at `properties.sqlEndpointProperties.connectionString` (+ `.id` = the sibling SQLEndpoint item id) — the SAME shape as a lakehouse (`mirrored-database show` confirms it). But `warehouse::get_connection_string` only tried warehouse/lakehouse/warehouseSnapshot/mirroredAzureDatabricksCatalog, so `warehouse query --id <mirroredDb>` failed with `Could not determine SQL connection string` (0-copy queryability was unreachable via the smart resolver). Added the `mirroredDatabases` fallback (same precedent as the `MirroredAzureDatabricksCatalog` fix). Live-verified reproducing the open-mirroring tutorial end-to-end: push a Products snapshot parquet → `start` → `warehouse query --id <mirroredDb> --sql "SELECT id,name,amount FROM Products"` returned all 3 mirrored rows. NOTE `sql-endpoint query --id <mirroredDb>` is by design NOT the path — it resolves a SQLEndpoint item's OWN id via `/sqlEndpoints/{id}` and returns `ItemNotFound` for the parent mirrored-DB id; query the mirror via `warehouse query --id <mirroredDb>` (smart resolver) or `sql-endpoint query --id <sqlEndpointProperties.id>`. The resolver's per-shape extraction is now a pure, unit-tested `extract_connection(data, via_sql_endpoint)`.
- **Create uses type-specific endpoint**: `POST /workspaces/{ws}/mirroredDatabases` (not generic `/items`). No `"type"` field needed in body — endpoint implies type.
- **Create is LRO**: Returns 202, requires polling.
- **Get/Update definition are LRO**: Both use `poll: true`.

## Deployment Pipeline API Behaviors Discovered
- **`create` REQUIRES a `stages` array — the command was broken without it (found & fixed live)**: The modern `POST /deploymentPipelines` `CreateDeploymentPipelineRequest` requires BOTH `displayName` and `stages` (an array of `{displayName, description?, isPublic?}`) — a pipeline is created WITH its stages defined up front (the old "create empty pipeline, add stages later" model is gone; there is no add-stage endpoint). fabio's `create` sent only `{displayName, description}`, so EVERY create failed with `API_ERROR: InvalidInput: The request has an invalid input` (live-confirmed). Fixed: `create` now takes a repeatable `--stage NAME[:public]` (ordered stages; `:public` suffix sets `isPublic:true`, e.g. `--stage Development --stage Test --stage Production:public`) OR a full `--stages-json '[{...}]'` (inline/@file) for description/isPublic control; at least one stage is required (a clear `INVALID_INPUT` teaching error otherwise, BEFORE any network call). Live-verified end-to-end: create with 3 stages (Production public) → `list-stages` returns Development/Test/Production. Pure `build_stages` (flag→JSON, `:public` parsing, empty/non-array rejection) is unit-tested; offline e2e assert the `stages` land in the body + the empty-stages guard. NOTE: an empty `UpdateDeploymentPipelineRequest` (props `displayName`/`description` only) confirms stages are NOT editable via update — they are fixed at create time.
- **Tenant-level scope**: All endpoints use `/deploymentPipelines/{id}` (NO `/workspaces/` prefix). Pipelines are not workspace-scoped.
- **Deploy body**: `{"sourceStageId": "<id>", "targetStageId"?: "<id>", "items"?: [...], "note"?: "<text>"}`. `targetStageId` optional (defaults to next stage). `items` optional (defaults to all items).
- **Deploy options can be scoped per source item**: `options.itemOptionsBySourceItemId` is an array of `{"sourceItemId":"<uuid>","options":{...}}`; each source item ID may appear at most once. `deployment-pipeline deploy --item-options <JSON|@file>` validates this shape and composes it with `--allow-cross-region-deployment` under the same `options` object.
- **Deploy is LRO**: `POST /deploymentPipelines/{id}/deploy` with `poll: true`. May return empty/null response (treated as "accepted").
- **Items array format**: `[{"sourceItemId": "...", "itemType": "Notebook"}]` — the identifier is `sourceItemId`, and item types are PascalCase.
- **Stage management**: `GET .../stages` lists stages. `GET .../stages/{stageId}/items` lists items in stage. Items have `itemDisplayName`, `itemId`, `itemType` fields.
- **Workspace assignment**: `POST .../stages/{stageId}/assignWorkspace` with `{"workspaceId": "<id>"}`. Unassign uses empty body.
- **Operations history**: `GET .../operations` lists past deployments. `GET .../operations/{opId}` shows details.
- **Role assignments**: `GET/POST .../roleAssignments`. Delete uses principal ID: `DELETE .../roleAssignments/{principalId}`.
- **Role assignment body**: `{"principal": {"id": "<id>", "type": "<type>"}, "role": "<role>"}`.
- **Permissions**: Deploy requires "Contributor"; all other mutations require "Admin".

## Domain API Behaviors Discovered
- **Admin scope**: All domain endpoints use `/admin/domains/{id}` prefix. Requires admin privileges.
- **Batch workspace assignment**: `POST /admin/domains/{id}/assignWorkspaces` with `{"workspacesIds": [...]}`. Unassign uses same pattern at `/unassignWorkspaces`.
- **Assign by capacity**: `POST /admin/domains/{id}/assignWorkspacesByCapacities` with `{"capacitiesIds": [...]}`.
- **Assign by principal**: `POST /admin/domains/{id}/assignWorkspacesByPrincipals` with body containing principals array and `type` field.
- **List domain workspaces**: `GET /admin/domains/{id}/workspaces` returns workspaces associated with domain.
- **Create body**: `{"displayName": "<name>", "description"?: "<desc>"}`.
- **Update uses PATCH**: `PATCH /admin/domains/{id}` with `{"displayName"?: "...", "description"?: "..."}`.

## Connection API Behaviors Discovered
- **Cloud connection allowlists (November 2026 documentation review):** current Learn documentation names `DMTS_BlockedByAuthenticationKindPolicies` and the inter-tenant data-loss-prevention blocking phrase, describes tenant-admin portal management, existing/new cloud connection enforcement and up-to-one-hour propagation. The reviewed source does not establish a versioned allowlist management API. Fabio's failure branches are mock-tested; live bounded connection metadata listing passed without policy changes. No tenant-wide denial was induced and successful metadata reads do not verify allowlist compliance.
- **Admin ownership recipients are narrower than the shared principal schema:** the published Add Connection Role Assignment admin contract explicitly rejects `Group` (`UnsupportedPrincipalType`), and Fabio already restricts that command to `User`/`ServicePrincipal`. The generic response principal union may still contain groups. Hygiene must not turn a durable-group preference from ordinary ownership guidance into an invalid admin grant; its guarded service-principal example leaves the identity missing and never changes credentials or chooses an actual principal. This restriction was contract-checked and caught hermetically by parsing published preview/templates with the real clap tree; no live grant was attempted.
- **Admin hygiene live authorization boundary (Nov 2026):** the owned anonymous fixture was created and cleaned up, but the first admin snapshot returned `AUTH_REQUIRED`, so unchanged admin metadata/roles and positive hygiene behavior are NOT live-validated yet. A separate bounded inventory probe returned unknown selection evidence with `reviewPlan.applied:false`. Private claim inspection established a Fabric-audience Azure CLI token without `Tenant.Read.All`/`Tenant.ReadWrite.All`; directory-role claims alone did not establish usable admin API authorization. No consent, role/setting change, ownership transfer or identity switch was attempted. Positive admin coverage requires a separately approved authorized context.
- **Scoped diagnostics live validation (Nov 2026):** an owned anonymous connection reported Owner/configuration-ready while credential health stayed not_checked; its metadata was unchanged afterward, and diagnostics reported unknown after test-owned deletion. A native semantic-model/Delta fixture exposed Automatic item references through the selected workspace/item route; those bindings remained unknown without inventing/probing explicit connection resource IDs. Both tests cleaned up all created items/connections and preserved their starting inventories; no testConnection, role grant, ownership transfer, or identity provisioning was run.
- **Item connections are not necessarily explicit connection resources (Nov 2026):** the List Item Connections contract includes `Automatic`/SSO entries with no `id`, and `None` for an unbound connection. Do not fabricate an ID or try to match endpoint strings against a global inventory. This GET requires item ReadWrite permission and can be blocked by protected sensitivity labels; permission failures are unknown evidence, not proof of no dependencies. `connection diagnostics` preserves these distinctions and strips paths/credential-bearing metadata.
- **An absent workspace identity field is not an authoritative absence signal:** the live test workspace omitted `workspaceIdentity` entirely. Diagnostics keeps this unknown, distinct from an explicitly null identity. Valid identity identifiers likewise do not prove source grants; no workspace-identity token or stored credentials are exercised by the diagnostic.
- **Fabric error metadata can be flat or wrapped:** official core APIs use root-level `requestId`/`isRetriable`/details, while other paths use `error.{...}`. The transport metadata extractor now preserves either shape (preferring a nested object when present). Diagnostic evidence keeps only safe code/correlation/retriability fields, not messages, credential-bearing URLs, or arbitrary bodies. Both shapes have deterministic regression coverage.
- **`update` (PATCH) requires `connectivityType` as the discriminator — the command was broken without it (found & fixed live)**: `UpdateConnectionRequest` is a discriminated union on `connectivityType`, and that field is REQUIRED in the PATCH body (it selects which concrete update shape — `UpdateShareableCloudConnectionRequest`, `UpdateOnPremisesGatewayConnectionRequest`, … — applies). `connection update` built `{displayName?, privacyLevel?, credentialDetails?}` WITHOUT `connectivityType`, so every update failed with `API_ERROR: InvalidInput: The request has an invalid input` (live-confirmed on a `ShareableCloud` connection: PATCH without it → InvalidInput; PATCH with `{"connectivityType":"ShareableCloud","privacyLevel":"Organizational"}` → success). Fixed: `update` now GETs the connection first to read its current `connectivityType` and includes it in the PATCH body (the same pattern `gateway update` uses for its required `type` discriminator). The user does NOT pass the type — it's resolved automatically. Pure `build_connection_update_body(connectivity_type, name, privacy_level, credential_type, credentials)` is unit-tested (asserts `connectivityType` is always present); live-verified `connection update --privacy-level None` now succeeds.
- **Tenant-level scope**: All connection endpoints use `/connections/{id}` (no workspace prefix). Connections are shared across workspaces.
- **Connectivity types**: `ShareableCloud`, `OnPremises`, `VirtualNetworkGateway`, `StreamingVirtualNetworkGateway`, `PersonalCloud`.
- **Credential types**: `Basic`, `OAuth2`, `Key`, `Anonymous`, `ServicePrincipal`, `SharedAccessSignature`, `WorkspaceIdentity`, `KeyPair`.
- **Privacy levels**: `None`, `Public`, `Organizational`, `Private`.
- **Parameters format conversion**: User provides JSON object `{"key": "value"}` which is converted to array format `[{"dataType": "Text", "name": "key", "value": "value"}]` for the API.
- **Create body structure**: `{"displayName": "...", "connectivityType": "...", "connectionDetails": {"type": "...", "creationMethod": "...", "parameters": [...]}, "credentialDetails": {"singleSignOnType": "None", "connectionEncryption": "NotEncrypted", "skipTestConnection": bool, "credentials": {"credentialType": "..."}}, "privacyLevel": "..."}`.
- **`gatewayId` required for gateway-routed connections**: `VirtualNetworkGateway` and `StreamingVirtualNetworkGateway` connections both require a top-level `gatewayId` field (the object ID of the gateway the connection is created under) in the create request. `fabio connection create --gateway-id <ID>` maps to this field; the CLI rejects create requests for these two connectivity types when `--gateway-id` is omitted.
- **`StreamingVirtualNetworkGateway` connectivity type (new)**: Mirrors `VirtualNetworkGateway`'s create/update request shape exactly (`gatewayId` + `credentialDetails` on create; `displayName` + `credentialDetails` on update) but connects through a streaming virtual network gateway (`GatewayType` = `StreamingVirtualNetwork`) instead of a regular virtual network gateway.
- **`testConnection` not supported for `StreamingVirtualNetworkGateway`**: The Fabric API explicitly does not support `POST /connections/{id}/testConnection` for connections whose `connectivityType` is `StreamingVirtualNetworkGateway`.
- **Test connection**: `POST /connections/{id}/testConnection` with empty body `{}`.
- **Role assignments**: Full CRUD at `/connections/{id}/roleAssignments/{assignmentId}`. Roles: `Owner`, `User`, `UserWithReshare`.
- **Role assignment body**: `{"principal": {"id": "...", "type": "User|Group|ServicePrincipal"}, "role": "Owner|User|UserWithReshare"}`.
- **List supported types**: `GET /connections/supportedConnectionTypes` returns all available connection type definitions.
- **Code-first / gateway-usage top-level booleans (verified live)**: the create-connection body accepts two top-level booleans (siblings of `connectionDetails`/`credentialDetails`, present for `ShareableCloud`): `allowUsageInUserControlledCode` (default false) — "Allow this connection to be used by items that allow user-controlled code such as Notebook" (the portal "Allow Code-First Artifacts like Notebooks to access this connection" toggle) — and `allowConnectionUsageInGateway` (default false) — allow use with on-premises/VNet gateways. `allowUsageInUserControlledCode` is CREATE-TIME ONLY (the portal notes it can't be changed later). Verified live: creating a `Web`+`Anonymous` connection with `allowUsageInUserControlledCode: true` succeeds and `GET /connections/{id}` reports it back as `true` (and `allowConnectionUsageInGateway: false`). fabio exposes them as `connection create --allow-code-first-artifacts` and `--allow-gateway-usage`, only emitting each field when the flag is passed (server default false otherwise).
- **`creationMethod` frequently differs from the connection `type` (verified live)**: `connectionDetails.creationMethod` is NOT always equal to `connectionDetails.type`. `GET /connections/supportedConnectionTypes` (raw `data.value[]`) is the source of truth — each type carries a `creationMethods[]` array. Verified live: only ~12 of ~276 types have a method matching the type name (`Web`, `Oracle`, `MySql`, `Salesforce`, `AzureBlobs`, …); the rest differ (`SQL`→`Sql`, `PostgreSQL`→`PostgreSql`, `EventHub`→`EventHub.Contents`, `ConfluentCloud`→`ConfluentCloud.Contents`, `MQTT`→`MQTT.Contents`). Only 2 types expose MULTIPLE creation methods on the plain endpoint (`AzureDataExplorer`→`{Contents, KqlDatabase}`, `Spark`→`{AzureSpark.Tables, ApacheSpark.Tables}`). Sending the wrong method (e.g. `creationMethod: "EventHub"`) fails with `InvalidConnectionDetails: The ConnectionDetails input provided is not valid`; the correct `EventHub.Contents` is accepted and the API proceeds to test the credential (e.g. `WorkspaceIdentity` → `DMTS_UntrustedEndpointForWorkspaceIdentity` for an unreachable/fake endpoint). fabio previously HARDCODED `creationMethod = connection_type`, so `connection create` was broken for the ~264 differing types (only the ~12 matching ones worked — which is why the `Web`-based e2e test never caught it). **Fix**: `connection create --creation-method <METHOD>` (optional); when omitted, fabio AUTO-RESOLVES the method from `supportedConnectionTypes` (`resolve_creation_method`) — single method → use it; type-name match → use it; unknown type or catalog-fetch failure → fall back to the type name (non-blocking); multiple methods → a teaching error enumerating the valid values (`--creation-method` required). The connection is the auth carrier for Eventstream external sources; the eventstream side just references it.
- **Azure Event Hubs Workspace Identity connection**: `connection create --connection-type EventHub --credential-type WorkspaceIdentity --parameters '{"endpoint":"sb://<ns>.servicebus.windows.net","entityPath":"<hub>"}'` (no `--creation-method` needed — fabio auto-resolves `EventHub.Contents`). The workspace identity's service principal needs an Event Hubs data role (e.g. Azure Event Hubs Data Receiver) on the namespace. This is the connection an Eventstream `AzureEventHub` extended-features source uses for keyless (Workspace Identity) authentication.
- **Connection recency is historical governance evidence, not dependency coverage:** `GET /connections` may return `connectionRecency.{createdDateTime,lastBoundDateTime,lastCredentialUsedDateTime,myLastBoundDateTime,myLastCredentialUsedDateTime}` as RFC 3339 timestamps; the `my*` variants are caller-scoped. Binding events are not credential-use events, and use signals can lag by ~30 minutes. Null post-cutoff events mean no event was reported, NOT authoritative proof of no current bindings/external consumers. Pre-GA (~March 2026) connections may report null despite active use; Fabio's reliable review cutoff is `2026-05-01`. Missing/malformed/future/conflicting fields remain unknown in admin hygiene; legacy `find-stale` now rejects malformed timestamps instead of treating parse failures as never-bound/never-used. The legacy duplicate `keepId` is only a heuristic, not credential/security equivalence or a chosen retirement winner. Owner-account deletion likewise does not prove credential failure: that depends on the actual authentication identity. Caller-visible cloud/gateway inventories are not tenant-admin completeness. Canonical interpretation and review workflow live in `connection-hygiene` and `admin-connection-hygiene` best-practices; exact command mechanics remain in the generated schema.

- **`gatewayId` is now a base `Connection` response property (July 2026 spec update)**: Previously `gatewayId` only appeared on the `OnPremisesGatewayConnection`/`OnPremisesGatewayPersonalConnection`/`VirtualNetworkGatewayConnection` discriminated response subtypes. The spec moved it to the base `Connection` schema, so it can now appear on ANY connectivity type's response (e.g., a `ShareableCloud` connection can report a `gatewayId` if it routes through a gateway). No request-shape change — `fabio connection create --gateway-id` already sent the field unconditionally when provided. `fabio connection list` now shows a dynamic `GATEWAY ID` column when any returned connection has a non-null `gatewayId` (mirrors the sensitivity-label dynamic-column pattern).

## Spark API Behaviors Discovered
- **Read-only Spark/environment triage live validation (Nov 2026):** after the user approved one tiny notebook workload solely for fixture preparation, diagnostics successfully read environment configuration/staging/history and the explicitly selected session, advice, resource usage, driver stderr metadata and Livy metadata. No raw log content was fetched. Typed activation-state filtering and bounded unknown observations for a nonexistent activation also worked. The owned notebook/lakehouse/environment were previewed for cleanup, deleted, and the source item inventory returned to baseline. Successful activation detail/terminal-follow coverage still needs an existing pool-activation fixture; no activation policy was changed to manufacture one.
- **Spark monitoring current contract correction (Nov 2026; supersedes attempt/file-name assumptions in the historical monitoring note below):** on the approved tiny notebook fixture, application-scoped advice/resourceUsage returned successfully, while deriving a URL attempt segment from `attemptNumber` returned not-found. The counter is not a verified URL attempt identifier. Diagnostics uses the working application-scoped route, explicitly sets attemptPinned:false and claims no exact-attempt correlation or alternate-attempt retry. Driver log metadata returned HTTP 400 without `fileName`; `fileName=stderr` with meta=true succeeded. Livy log metadata still uses application id none without a file name. This is metadata-only validation, never log-content ingestion.
- **Monitoring identity/link enums can be lower-cased live:** scoped monitoring observations used lower-cased itemType values even though the public schema lists PascalCase. Diagnostics validates known item types and ById links case-insensitively while retaining UUID scope equality; arbitrary/future types and mismatched references are not treated as verified.
- **Workspace-level settings**: `GET/PATCH /workspaces/{ws}/spark/settings`.
- **Workspace pools**: CRUD at `/workspaces/{ws}/spark/pools/{poolId}`.
- **Capacity-level settings (beta)**: `GET/PATCH /capacities/{capId}/spark/settings?beta=true`.
- **Capacity pools (beta)**: CRUD at `/capacities/{capId}/spark/pools/{poolId}?beta=true`.
- **Livy sessions**: `GET /workspaces/{ws}/spark/livySessions` and `GET .../livySessions/{id}`.
- **Pool create body**: Accepts JSON from `--file` or `--content` with pool configuration (name, node size, auto-scale settings, dynamic executor allocation).
- **Settings update**: PATCH with JSON body from `--file` or `--content`.
- **Beta flag required for capacity-level operations**: All capacity-scoped Spark endpoints require `?beta=true` query parameter.
- **Workspace default runtime version — `environment.runtimeVersion` (verified live)**: `GET /workspaces/{ws}/spark/settings` returns `{automaticLog, highConcurrency, pool, environment: {runtimeVersion}, job}`. The workspace DEFAULT Spark runtime is the nested `environment.runtimeVersion` (`"1.3"` = Spark 3.5 default; `"2.0"` = Spark 4.1 / Delta 4.2 preview, accepted and persists). The PATCH MERGES top-level keys (omitted settings preserved), but a supplied `environment` object REPLACES it wholesale — so fabio's typed `spark update-settings --runtime-version <ver>` does a **read-merge-write** (GET → set `environment.runtimeVersion` → PATCH) to preserve any sibling `environment` keys, and conflicts with the raw `--settings` flag. This is the workspace counterpart to `environment update-staging-spark-compute --runtime-version` (which sets the runtime for a single Environment item). No `releaseChannel` field is exposed on this endpoint (Runtime Release Channels remain a portal-only preview with no observed REST surface).
- **Spark monitoring APIs for a Spark application (verified live)**: Per-application diagnostics live under `/workspaces/{ws}/{notebooks|sparkJobDefinitions|lakehouses}/{itemId}/livySessions/{livyId}/applications/{appId}[/{attemptId}]/…`. The `{appId}` (`sparkApplicationId`, e.g. `application_1786046819149_0001`) and `{attemptId}` (`attemptNumber`) come from the Livy session object (`GET .../livySessions/{livyId}`). Endpoints (all GET, read-only): `/advice` → Spark advisor recommendations (array of `{id, name, description, level, source, stageId, jobId, …}`; `[]` for a trivial run); `/resourceUsage` → a timeline object (`{resourceUsageApiVersion, duration, coreEfficiency, idleTime, capacityExceeded, data:{timestamps[], …}}`); `/logs?type=driver|executor|livy&meta=<bool>[&fileName=<f>]` → with `meta=true` returns log-file metadata JSON (driver: `{containerId, nodeId, containerLogMeta:{fileName, length, lastModified, …}}`; livy: `{fileName:"livy.log", length, …}`), with `meta=false` returns the RAW log text (not JSON). **Livy logs use application id `none` and no attemptId** (`.../applications/none/logs?type=livy`); driver/executor logs need a real `appId`. Surfaced by `spark get-advice` / `spark get-resource-usage` / `spark get-logs`.

## Spark Job Definition API Behaviors Discovered
- **Definition file**: Uses type-specific endpoint `/workspaces/{ws}/sparkJobDefinitions/{id}/getDefinition` and `/updateDefinition`.
- **Run job type**: `POST /workspaces/{ws}/items/{id}/jobs/instances?jobType=sparkjob` (lowercase `sparkjob`).
- **Create is LRO**: `POST /workspaces/{ws}/sparkJobDefinitions` with `poll: true`.
- **Get/Update definition are LRO**: Both use `poll: true`.
- **Definition format**: JSON content with Spark job configuration (main file path, arguments, language, etc.).
- **Livy sessions (spec-parity gap filled)**: `GET /workspaces/{ws}/sparkJobDefinitions/{id}/livySessions` and `GET .../livySessions/{livyId}` list/get the Spark (Livy) sessions for a SJD — the same shape as `notebook`/`lakehouse`/`spark` livy sessions (`{value:[{livyId, sparkApplicationId, state, jobType, attemptNumber, …}]}`). fabio's `spark-job-definition` group was missing these (present in the swagger and in the sibling groups), so an agent could not discover a SJD's `livyId`/`sparkApplicationId` to then call `spark get-advice`/`get-logs`/`get-resource-usage --item-type spark-job-definition`. Added `spark-job-definition list-livy-sessions`/`get-livy-session` (read-only). Endpoint reachability + list shape live-verified (empty list on a fresh SJD; `NOT_FOUND` for a bogus livy id).
- **Interactive Livy API — create sessions and run code (live-verified Sep 2026)**: DISTINCT from the read-only monitoring API above. The interactive Livy API is per-lakehouse: `…/workspaces/{ws}/lakehouses/{lh}/livyApi/versions/2023-12-01/sessions`. Verified contract: **create** `POST …/sessions {name?, conf?}` → `{id, artifactId}` (POST returns only id+artifactId; `name`/`conf` are reflected on a subsequent GET, but a body `tags`/`sessionTag` came back EMPTY — the HC session-tag mechanism is NOT a simple body field, so fabio exposes generic `--conf` instead of guessing it). **state** `GET …/sessions/{id}` → `{state}` progressing `not_started`→`starting`→`idle`→`busy`→`dead`; a cold session reaches `idle` in ~100s. **statement** `POST …/sessions/{id}/statements {code, kind}` (kind ∈ `pyspark`/`spark`(Scala)/`sql`/`sparkr`) → `{id, state:"waiting"}`, then `GET …/statements/{stmtId}` → `{state:"running"→"available", output}`. **Statement output shape**: `output.status` = `ok`/`error`; for pyspark/scala the result is `output.data["text/plain"]`; for **SQL** the result is NOT text/plain — it is `output.data["application/json"] = {schema:{fields:[…]}, data:[[…]], truncated}`. On error: `output.status="error"` with `ename`/`evalue`/`traceback[]`. **delete** `DELETE …/sessions/{id}` → null. Sessions consume Spark capacity until deleted. Surfaced by `spark create-livy-session`/`run-statement`/`delete-livy-session` and the one-shot `spark run` (create→wait idle→run→output→delete, always cleans up; all waits bounded by `--timeout`, default 300s). Live-proven end to end: `spark run --code "print(sum(range(10)))"` → `text:"45"`; SQL `SELECT 1 AS a,'hi' AS b` → `data["application/json"].data = [[1,"hi"]]`; `raise ValueError('boom')` → exit 1 with `ename:ValueError, evalue:boom`.
- **High-Concurrency (HC) Livy sessions (live-verified Sep 2026)**: A SEPARATE endpoint from the regular interactive sessions: `…/lakehouses/{lh}/livyApi/versions/2023-12-01/highConcurrencySessions`. **create** `POST …/highConcurrencySessions {sessionTag?}` → `{id, state:"NotStarted", sessionTag, …}` — here the `sessionTag` IS reflected (unlike the regular `/sessions` endpoint, where a body `tags`/`sessionTag` came back empty; that is WHY session-packing is not a `/sessions` conf). **poll** `GET …/highConcurrencySessions/{hcId}` → state `NotStarted`→`AcquiringHighConcurrencySession`→`Idle` (reached `Idle` in ~48s live); ONLY once `Idle` does it return the underlying `sessionId` (shared/packed when two HC sessions share a `sessionTag`) and `replId` (isolated per HC session). **statement** `POST …/highConcurrencySessions/{sessionId}/repls/{replId}/statements {code, kind}` — note statements route through the **underlying `sessionId` + `replId`**, NOT the HC id — then `GET …/repls/{replId}/statements/{stmtId}` (same output shape as regular). **delete** `DELETE …/highConcurrencySessions/{hcId}` — uses the **HC id**, not the underlying sessionId. States are Capitalized (`Idle`/`Dead`/`Failed`) vs the regular endpoint's lowercase, so state checks are case-insensitive. fabio exposes HC through the one-shot `spark run --high-concurrency [--session-tag <tag>]`, which hides the hc-id/sessionId/replId plumbing (create HC → wait Idle → run through the REPL → delete by HC id); output carries `highConcurrency: true`.

## Data Pipeline API Behaviors Discovered
- **ORCHESTRATION activities ARE REST-authorable and run end-to-end (live-verified Aug 2026)**: Unlike copy-job's data-MOVEMENT activities (portal-oriented — a hand-authored `Copy` activity is rejected `UnknownError`), a data pipeline's ORCHESTRATION activities can be authored via `update-definition` and executed. Live-proven: a `pipeline-content.json` with a **Notebook** activity — `{"properties":{"activities":[{"name":"RunNotebook","type":"TridentNotebook","dependsOn":[],"typeProperties":{"notebookId":"<nb>","workspaceId":"<ws>"}}]}}` — pushed via `data-pipeline update-definition`, then `data-pipeline run --wait` → `status: Completed` AND the notebook actually executed (it wrote its Delta table to the lakehouse). The Fabric notebook-activity type is **`TridentNotebook`** (not "Notebook"). So agents CAN build orchestration pipelines (invoke notebook / dataflow / child pipeline / etc.) purely via fabio; only the connector-based data-movement (Copy source/sink) needs the portal. `list-instances`/`get-instance` reflect the run (`status:Completed`, `jobType:execute`). **Schedule authoring shape**: `data-pipeline create-schedule --content '{"enabled":true,"configuration":{"type":"Cron","interval":<min>,"startDateTime","endDateTime","localTimeZoneId"}}'` (the config MUST be nested under `configuration`; `--content`/`--file`, NOT `--config`) — live-verified create→list→get→update→delete.
- **Run job type**: `POST /workspaces/{ws}/items/{id}/jobs/instances?jobType=Pipeline` (PascalCase `Pipeline`).
- **Definition file**: Uses `/workspaces/{ws}/dataPipelines/{id}/getDefinition` and `/updateDefinition`. Both LRO.
- **Schedule management**: `POST /workspaces/{ws}/dataPipelines/{id}/jobs/execute/schedules` creates a schedule. Note: uses `/jobs/execute/schedules` (not `/jobs/Pipeline/schedules`).
- **Schedule CRUD**: Full lifecycle at `/workspaces/{ws}/dataPipelines/{id}/jobs/execute/schedules/{scheduleId}`. GET (show), PATCH (update), DELETE (remove). List returns `{"value": [...]}` with `id`, `enabled`, `createdDateTime`, `configuration`, `owner` fields.
- **Schedule configuration types**: `Cron` (with `interval` in minutes), `Weekly` (with `weekdays` array + `times` array), `Daily`. All include `startDateTime`, `endDateTime`, `localTimeZoneId`.
- **Job instances**: `GET /workspaces/{ws}/dataPipelines/{id}/jobs/execute/instances` lists execution history. Individual instance at `.../instances/{instanceId}`. Fields: `id`, `itemId`, `jobType`, `invokeType` (Manual/Scheduled), `status`, `rootActivityId`, `startTimeUtc`, `endTimeUtc`, `failureReason`.
- **Create is LRO**: `POST /workspaces/{ws}/dataPipelines` with `poll: true`.

## KQL Database API Behaviors Discovered
- **KQL Database Table Shortcut Behaviors (`CreateTableShortcutRequest` REQUIRES `enableQueryAcceleration`; 6-target subset)**: A KQL database's table shortcuts live at `/workspaces/{ws}/kqlDatabases/{id}/shortcuts` (the `TableShortcuts` API: `GET`=list `{value:[…]}`, `POST`=create, `GET .../{name}`, `DELETE .../{name}`) — a SEPARATE resource from OneLake item shortcuts (`/items/{id}/shortcuts`). The `CreateTableShortcutRequest` body REQUIRES all three of `name`, `enableQueryAcceleration` (bool), and `target` — omitting `enableQueryAcceleration` is rejected by the server. The `target` is a `CreatableShortcutTarget`: a `{<discriminator>: {...}}` object (same shape as a lakehouse shortcut `Target` but WITHOUT the `type` field), and it supports only SIX storage discriminators — `oneLake`, `amazonS3`, `adlsGen2`, `googleCloudStorage`, `s3Compatible`, `azureBlobStorage` — NOT `dataverse`/`externalDataShare`/`oneDriveSharePoint` (those three are valid for lakehouse OneLake shortcuts but not for a KQL table shortcut). `fabio kql-database create-shortcut` builds this typed (reusing the shared `shortcut_target::build_shortcut_target`) and rejects the 3 unsupported types offline (`ensure_kql_target_supported`). Live-verified end-to-end: a typed `OneLake` target pointing at a lakehouse Delta table (`--target-path Tables/sales`) with `--enable-query-acceleration` creates a working shortcut — `GET .../{name}` reflects `enableQueryAcceleration:true`, and `<shortcut> | count` over the Kusto data plane returns the underlying table's rows (count==2). NOTE `list-shortcuts` may briefly show `enableQueryAcceleration:false` for a just-created shortcut while acceleration provisions asynchronously, even though the per-shortcut `GET` already reports the requested `true`. (The pre-existing `bulk-create-shortcuts` on kql-database targets the generic OneLake `/items/{id}/shortcuts/bulkCreate` — a different, item-level shortcut system — not the TableShortcuts API; left unchanged.)
- **T-SQL over a KQL database needs the SQL dialect option (verified live reproducing the RTI tutorial's "Query using T-SQL" step)**: A leading-`SELECT` T-SQL query is REJECTED by Kusto as invalid KQL (`SyntaxException: Expected: ;`) on BOTH `/v1/rest/query` and `/v2/rest/query` UNLESS the request body carries `properties.Options.query_language = "Sql"` AND is sent to `/v1/rest/query` (the T-SQL result comes back in the v1 `{"Tables":[...]}` shape, not the v2 frame array). `fabio kql-database query` now auto-detects a T-SQL query (the query's leading alphabetic run equals `select`, case-insensitively — KQL has no `SELECT` operator, so this is unambiguous; an identifier like `SelectedRows` is NOT misdetected) and routes it to `/v1/rest/query` with the SQL option + v1 parsing; `.`-prefixed management commands still use `/v1/rest/mgmt` and other KQL queries still use `/v2/rest/query` (no regression). Pure `is_tsql_query` in `kql_utils.rs` is unit-tested; live-validated (`kql_database_query_tsql`: `SELECT TOP 2 Region, Amount FROM SalesEvents ORDER BY Amount DESC` returns rows). This applies to every command that runs through `execute_kql` (kql-database query, kql-queryset run, …).
- **Remote MCP server URL (verified live)**: A KQL database (in an eventhouse) is consumable as a hosted remote MCP server at `{fabricBase}/mcp/dataPlane/workspaces/{ws}/items/{itemId}/kqlEndpoint`, where `itemId` is the KQL DATABASE item id (the portal's "Database details → MCP Server URI"), NOT the eventhouse id. Same generic `dataPlane/.../items/...` shape as the ontology MCP URL, with a `kqlEndpoint` suffix. `fabio kql-database mcp-url` constructs it (deterministic — agents cannot guess the suffix). Live-verified end-to-end: POSTing an MCP `initialize` to the constructed URL with a Fabric bearer token returns `{serverInfo:{name:"KustoMCP",version:"1.0.0"},capabilities:{tools:{...}}}` — a real, working MCP server exposing schema-discovery / NL→KQL / execute / sample tools. A global variant also exists (`{fabricBase}/mcp/dataPlane/kqlEndpoint`, with `workspaceId`+`itemId` supplied per tool call), and tools accept optional `clusterUrl`/`databaseName` params; fabio prints the deterministic per-item URL.
- **Eventhouse MCP server tools (verified live via `tools/list`)**: the KQL/eventhouse MCP server (`KustoMCP` v1.0.0) exposes exactly 4 tools. (1) `executeQuery(kqlQuery, maxRecords, [clusterUrl, databaseName])` — runs KQL, duplicates `kql-database query`. (2) `getSchema(referenceText)` — returns a rich, LLM-oriented schema bundle: tables/materialized-views/external-tables + functions + COLUMN VALUE SAMPLES + cardinality/distinct-value STATS + KQL-authoring guidance (richer than the raw schema from `describe`/`list-entities`). (3) `getGeneralKQLExamples(referenceText)` — curated PUBLIC NL→KQL example pairs relevant to the reference (markdown text). (4) `getSpecificKQLExamples(referenceText)` — examples curated/LEARNED from the specific database (empty on a fresh DB). All three grounding tools return an `isError` result with text "Database is empty" when the KQL database has no tables (they ground on schema/data). `fabio kql-database examples` drives tools (3) and (4) — the ones with no offline fabio equivalent; `fabio kql-database schema-context` drives (2) `getSchema` (grounding fabio can't produce offline — the samples come from real data); (1) `executeQuery` is not wrapped (it overlaps `query`).
- **Query endpoint routing**: Management commands (starting with `.`) use `/v1/rest/mgmt`; data queries use `/v2/rest/query`. Both at the Kusto query URI.
- **Query body**: `{"db": "<database_name>", "csl": "<kql_text>"}`.
- **Token scoping**: Acquires token scoped to `{kusto_uri}/.default` (not the standard Fabric scope).
- **Query URI resolution priority**: `properties.queryServiceUri` → `properties.queryUri` → `properties.databaseUrl` → `--query-uri` override. Falls back to error with hint.
- **Database name**: Uses `displayName` from the KQL database item metadata.
- **V1 response format**: `{"Tables": [{"TableName": "...", "Columns": [...], "Rows": [[...], ...]}]}`. Uses first table as primary result.
- **V2 response format**: Array of frames. Finds `DataTable` frame with `TableKind: "PrimaryResult"`. Checks `DataSetCompletion` frame for `HasErrors`.
- **Shortcuts**: `GET /workspaces/{ws}/items/{id}/shortcuts` lists shortcuts on KQL databases.
- **Create types**: `ReadWrite` and `ReadOnlyFollowing`. ReadWrite requires `--eventhouse-id` in creation payload. ReadOnlyFollowing requires source database reference.
- **Get/Update definition are LRO**: Both use `poll: true` at type-specific endpoints.
- **Schema discovery (`.show database schema as json`)**: Returns nested JSON: `{"Databases":{"<db-id>":{"Tables":{...},"Functions":{...},"MaterializedViews":{...},"ExternalTables":{...}}}}`. The top-level key is the database GUID (not display name). Tables include `OrderedColumns` with `Name`, `Type` (System.X), `CslType` (KQL type).
- **Inline ingestion (`.ingest inline into table`)**: Accepts CSV data after `<|` separator. Limited to ~4MB payload. Returns extent info on success. Requires management endpoint (v1/rest/mgmt).
- **Query plan (`.show queryplan <| query`)**: Returns execution plan rows with operator tree, estimated row counts, concurrency hints. Uses management endpoint.
- **Cluster diagnostics**: `.show capacity`, `.show cluster`, `.show diagnostics` are independent commands. Each may fail independently due to permissions (Fabric KQL databases may restrict some admin commands). The `diagnostics` command aggregates results gracefully, reporting errors per section.
- **Deeplink URL patterns**: Fabric KQL databases use `https://app.fabric.microsoft.com/groups/{ws}/kqlDatabases/{id}?query={encoded}&database={name}`. ADX clusters use `https://dataexplorer.azure.com/clusters/{uri}/databases/{db}?query={encoded}`. Auto-detection uses URI pattern: `.kusto.fabric.microsoft.com` → Fabric, `.kusto.windows.net` → ADX.
- **Query monitoring commands**: `.show running queries` returns currently executing queries (may return empty on idle clusters). `.show journal` returns operations history (schema changes, ingestion operations). `.show queries` returns recently completed queries with full detail (duration, CPU, memory peak, scanned extents, cache statistics). All use management endpoint (`/v1/rest/mgmt`). Verified live — `.show queries` includes `ClientRequestProperties` with user agent, timeout settings, and resource usage breakdown.

## OneLake Security API Behaviors Discovered
- **Upsert-all pattern**: `PUT /workspaces/{ws}/items/{id}/dataAccessRoles` replaces ALL roles atomically. There is no individual role create/update endpoint.
- **Delete pattern**: GET all roles → filter out target role → PUT remaining roles back. Errors if role not found.
- **Show pattern**: GET all roles → find by name (client-side filter). No server-side individual GET.
- **Body format**: PUT body is the complete array of role definitions. Each role has `name` and members/permissions.
- **No individual role endpoints**: All CRUD operations go through the same PUT endpoint with the full role set.
- **Create (POST) endpoint**: `POST /workspaces/{ws}/items/{id}/dataAccessRoles?dataAccessRoleConflictPolicy={policy}` creates a single role. Accepts the role JSON directly as body (not wrapped in array).
- **Conflict policy values**: `Abort` (default — fails if role exists) or `Overwrite` (replaces existing role with same name). Query parameter: `dataAccessRoleConflictPolicy`.
- **Native show by roleName**: `GET /workspaces/{ws}/items/{id}/dataAccessRoles/{roleName}` returns a single role directly (no client-side filtering needed).
- **Native delete by roleName**: `DELETE /workspaces/{ws}/items/{id}/dataAccessRoles/{roleName}` removes a single role without requiring GET-all + PUT-minus-one pattern.
- **Role JSON input**: `--role` accepts inline JSON or `@path/to/file.json` (file prefix). Validated client-side before sending.

## Managed Private Endpoint API Behaviors Discovered
- **Create body fields are `targetPrivateLinkResourceId` + `targetSubresourceType` (bug fix, verified live)**: The `CreateManagedPrivateEndpointRequest` is `{name, targetPrivateLinkResourceId (required), targetSubresourceType, requestMessage?, targetFQDNs?}`. fabio was sending `{name, privateLinkResourceId, groupId}` — the wrong field names (a stale note here documented `privateLinkResourceId`/`groupId`), so the REQUIRED `targetPrivateLinkResourceId` was missing and the create failed. Fixed. Live-verified: with the corrected fields the create is ACCEPTED (returns `{id, provisioningState:"Provisioning", name, targetPrivateLinkResourceId, targetSubresourceType, connectionState}` even against a bogus resource id — the field validation passes and provisioning begins).
- **Sub-resource type values**: `blob`, `sqlServer`, `dfs`, `queue`, etc. (the Azure resource sub-resource type; sent as `targetSubresourceType`).
- **Create is LRO**: Returns 202, requires polling.
- **No update**: Endpoints are immutable after creation. Only create and delete.
- **Response status fields**: `provisioningState` and `connectionState` track endpoint lifecycle.
- **Workspace delete is blocked while a managed endpoint exists**: deleting the workspace returns `WorkspaceContainsManagedEndpoints` — delete the managed private endpoint(s) first.
- **Requires Admin role**: All mutations require workspace Admin.

## Capacity API Behaviors Discovered
- **Fabric capacity responses expose their ARM identity (Dec 2026)**: `GET /capacities` and `GET /capacities/{id}` include optional read-only `azureResourceId`, the fully qualified `Microsoft.Fabric/capacities` Azure Resource Manager identifier. Fabio preserves it in JSON and displays it in `capacity list` table output.
- **Capacity surge protection (Sep 2026 spec)**: Fabric API `GET/PATCH /capacities/{capacityId}/surgeProtection` requires capacity administrator permission and `Capacity.Read.All|Capacity.ReadWrite.All` (GET) or `Capacity.ReadWrite.All` (PATCH). State is PascalCase `Enabled|Disabled`. Enabled responses carry `rejectionThreshold` (15-100) and `recoveryThreshold` (6-99, strictly lower than rejection); Disabled responses omit both. PATCH is partial, but enabling a previously unconfigured capacity requires both thresholds in the same request. Setting `state:"Disabled"` clears persisted thresholds. The endpoints document `UnknownError` and `InsufficientPrivileges`; PATCH also returns `InvalidParameter` for out-of-range or missing enable thresholds.
- **Dual API design**: Read operations (list/show) use Fabric API (`api.fabric.microsoft.com/v1/capacities`). Lifecycle operations (suspend/resume/create/update/delete) use ARM API (`management.azure.com`).
- **ARM API version**: `2023-11-01` for all capacity lifecycle operations.
- **ARM resource path**: `/subscriptions/{sub}/resourceGroups/{rg}/providers/Microsoft.Fabric/capacities/{name}`.
- **Capacity name constraints**: 3-63 chars, pattern `^[a-z][a-z0-9]*$` (lowercase only, starts with letter).
- **ARM auth scope**: `https://management.azure.com/.default` — separate from Fabric scope. Requires Azure RBAC (Contributor) on the capacity resource.
- **Create (PUT)**: Returns 200/201 directly or 202 with LRO. Body: `{"location": "...", "sku": {"name": "F2", "tier": "Fabric"}, "properties": {"administration": {"members": ["admin@..."]}}}`.
- **Update (PATCH)**: Supports partial updates — sku, admin, tags individually. Returns 200 or 202 with LRO.
- **Delete (DELETE)**: Returns 202 with LRO or 204 (no content).
- **Suspend/Resume (POST)**: `POST .../suspend` and `POST .../resume` with empty body. Returns 202 with LRO.
- **ARM LRO pattern**: Uses `Azure-AsyncOperation` header (preferred) or `Location` header. Poll body has `status` field: `Succeeded`, `Failed`, `Canceled`, or in-progress values.
- **List SKUs**: `GET /subscriptions/{sub}/providers/Microsoft.Fabric/skus?api-version=2023-11-01` returns available SKU names and regions.
- **Check name**: `POST /subscriptions/{sub}/providers/Microsoft.Fabric/locations/{location}/checkNameAvailability?api-version=2023-11-01` with `{"name": "...", "type": "Microsoft.Fabric/capacities"}`. Returns `{"nameAvailable": true/false}`.
- **SKU values**: F2, F4, F8, F16, F32, F64, F128, F256, F512, F1024, F2048 (Fabric tier).
- **State values**: Includes `Active`, `Inactive` (paused/suspended), `Provisioning`, `Deleting`.
- **Tenant-level scope (Fabric)**: `GET /capacities` (no workspace context). Individual: `GET /capacities/{id}`.
- **Response fields**: `displayName`, `id`, `sku`, `region`, `state`.

## Job Scheduler API Behaviors Discovered

- **Execute permission clarification (Dec 2026 spec)**: `job-scheduler run-on-demand` requires execute permission on the target item in addition to the generic or item-specific execute OAuth scope. The same permission requirement is now explicit for `graph-model refresh-graph` and `spark-job-definition run`.
- **Schedule date-times are local wall-clock values (December 2026 clarification)**: `startDateTime` and `endDateTime` are interpreted in `localTimeZoneId`. Send `YYYY-MM-DDTHH:mm:ss` without converting to UTC. A trailing `Z` does not override `localTimeZoneId`, and a nonzero UTC offset can shift the clock time before the named time zone is applied. A past start triggers immediately; the end must be later than the start.
- **`create-schedule`/`update-schedule` config must be NESTED under `configuration` — the commands were broken (found & fixed live)**: `CreateScheduleRequest`/`UpdateScheduleRequest` is `{enabled, configuration:{...}}`, where `configuration` (`ScheduleConfig`) REQUIRES `type` (Cron|Daily|Weekly|Monthly), `startDateTime`, `endDateTime`, `localTimeZoneId`, plus per-type fields (Cron→`interval`, Daily→`times[]`, Weekly→`times[]`+`weekdays[]`, Monthly→`recurrence`+`occurrence`+`times[]`). fabio SPREAD the `--config` object at the TOP LEVEL (`{enabled, type, …}`) instead of nesting it, and its help example used nonexistent fields (`expression`/`timezone`), so every schedule create/update failed with `InvalidInput` (live-confirmed: flat → InvalidInput; `{enabled, configuration:{type:"Cron", startDateTime, endDateTime, localTimeZoneId, interval:10}}` → 201 created). Fixed: both commands now set `body["configuration"] = <config>` via the shared pure `schedule_configuration_from` (accepts the bare configuration object OR unwraps a `{"configuration":{...}}` wrapper); the `--config` help documents the real fields. Live-verified end-to-end: `create-schedule` (Cron interval 30) → 201; `update-schedule --config` (Daily times) → updated. Pure `schedule_configuration_from` is unit-tested; offline e2e assert the body nests `configuration` (not a top-level spread).
- **Generic item-scoped**: All endpoints use `/workspaces/{ws}/items/{id}/jobs/...` pattern (works for any item type).
- **Job type required**: Most endpoints include `{job_type}` in path: `/jobs/{job_type}/schedules`.
- **Run on demand**: `POST /workspaces/{ws}/items/{id}/jobs/instances?jobType={job_type}` with optional body.
- **Run on demand response**: Returns 202 + `Location` header containing the job instance URL. Extract job ID from `Location` path segment.
- **Cancel**: `POST /workspaces/{ws}/items/{id}/jobs/instances/{instance_id}/cancel`.
- **Schedule CRUD**: At `/workspaces/{ws}/items/{id}/jobs/{job_type}/schedules/{schedule_id}`.
- **Create schedule body**: Includes `enabled`, `configuration` with cron or interval settings.
- **Known job types**: Vary by item type — `RunNotebook`, `Pipeline`, `sparkjob`, `RefreshGraph`, `refreshMaterializedLakeViews`, `TableMaintenance`, etc.
- **`--wait` polling**: Polls `GET /workspaces/{ws}/items/{id}/jobs/instances/{job_id}` every 5 seconds. Terminal statuses: `Completed`, `Failed`, `Cancelled`. Continue on: `NotStarted`, `InProgress`, `Deduped`.
- **`--timeout` default**: 600 seconds. On timeout without `--cancel-on-timeout`, returns TIMEOUT error with hint showing how to check status manually.
- **`--cancel-on-timeout`**: Fires `POST .../cancel` on the job instance, then returns TIMEOUT error. Cancel is best-effort.
- **Job ID extraction from Location header**: Pattern: `/workspaces/{ws}/items/{id}/jobs/instances/{job_id}`. Falls back to `x-ms-operation-id` header, then response body `id` field.
- **TableMaintenance cold start**: On small capacity (F2), table maintenance jobs can take 2-5 minutes to complete due to Spark session allocation. First run is always slowest.
- **Fire-and-forget mode**: Without `--wait`, returns immediately with `{"status":"accepted","jobId":"..."}` after recording in local job ledger.
- **Schedule response format**: `GET .../schedules` returns `{"value":[{"id":"uuid","enabled":true,"createdDateTime":"...","owner":{"id":"...","type":"User"},"configuration":{"type":"Cron","interval":5,"startDateTime":"...","endDateTime":"...","localTimeZoneId":"UTC"}}]}`.
- **Deploy schedule export**: `deploy export` queries schedules for item types: Notebook (DefaultJob), DataPipeline (Pipeline), SparkJobDefinition (SparkJob), Lakehouse (DefaultJob), SemanticModel (DefaultJob), Dataflow (DefaultJob), CopyJob (DefaultJob). Writes `schedules.metadata.json` per item (strips `id`, `createdDateTime`, `owner`; adds `jobType`).
- **Deploy schedule apply**: `deploy apply` creates schedules via `POST .../schedules` as a post-hook. Additive (doesn't delete existing schedules). Non-fatal (failures warn but don't block deploy).
- **Schedule export portability**: The `configuration` block varies by type — Cron uses `interval`/`startDateTime`/`endDateTime`/`localTimeZoneId`; other types may use different fields. The entire `configuration` object is preserved as-is for round-trip fidelity.
- **Max 20 schedules per item**: Fabric enforces a limit of 20 schedules per item. Deploy apply should be used carefully to avoid hitting this limit on repeated deploys.

## Copy Job API Behaviors Discovered
- **Definition file**: The canonical part path is `copyjob-content.json`; `CopyJobV1.json` is a tolerated alias.
- **Create is LRO**: `POST /workspaces/{ws}/copyJobs` with `poll: true`.
- **Get/Update definition are LRO**: Both use `poll: true`. Get Definition sends empty body `{}`.
- **Required roles**: Create/Delete require "Member"; Update/Definition require "Contributor".
- **Execute and schedule authorization is item-permission based (Dec 22 2026 spec)**: listing execute instances requires CopyJob read permission; running requires execute permission; creating, updating, and deleting execute schedules require read and write permissions for the CopyJob item. These are not accurately expressed as minimum workspace roles, so fabio's 403 hints name the granular item permissions.
- **Copy Job schedule update (live)**: a disabled disposable schedule was created, updated and deleted successfully. The tested PATCH containing only `enabled: false` returned `InvalidInput`; supplying the Cron configuration as well succeeded. This confirms the schedule lifecycle, not an authorization denial.
- **Copy Job now has dedicated execute-instance endpoints**: `POST /workspaces/{ws}/copyJobs/{id}/jobs/execute/instances` starts an on-demand execute job with no request body; `GET` on the same path lists instances with `continuationToken` pagination. List rows use the standard `ItemJobInstance` fields (`id`, `itemId`, `jobType: "execute"`, `invokeType`, `status`, `rootActivityId`, start/end times, and nullable `failureReason`). `copy-job run` and `copy-job list-runs` use these specialized endpoints.
- **The 202 run response is bodyless; `Location` and `Retry-After` drive waiting**: `Location` ends with the new instance id and `Retry-After` gives the minimum delay before the first status poll. `copy-job run --wait` preserves that delay, then polls every five seconds. A user timeout shorter than `Retry-After` expires without an early poll. Later status and cancellation use the shared item-job instance endpoints.
- **Bodyless POSTs require an explicit `Content-Length: 0` (live-verified Oct 2026)**: The dedicated Copy Job execute endpoint can return an HTML HTTP 411 Length Required when reqwest sends neither a body nor a content length. Keep the request body empty, but send `Content-Length: 0`; apply the same framing on 401 retries and through the shared bodyless POST helper. A mock that checks only an empty body does not catch this gateway requirement.
- **Lakehouse-to-Lakehouse definition authoring works over REST (live-verified Oct 2026; supersedes the earlier portal-only conclusion)**: Put `properties.source` and `destination` in `copyjob-content.json`, both with `type: "LakehouseTable"`, `connectionSettings.type: "Lakehouse"`, and `typeProperties: {workspaceId, artifactId, rootFolder: "Tables"}`. Each activity has `id` and `properties` containing source/destination `datasetSettings.table`, destination `writeBehavior: "Append"`, `translator: {type: "TabularTranslator"}`, and `typeConversionSettings.typeConversion`. No external connection is required for same-workspace lakehouses. `copy-job update-definition` preserves the activity and `run --wait` copies real rows: validated by a destination Delta commit with `stats.numRecords: 2` and `engineInfo: "DataFactoryCopy_3.0.2.565"`. An empty shell without source/destination can fail with `OperationNotSupported: Cannot build source connection of type '/'`; it is not a reliable runnable fixture.

## Monitoring API Behaviors Discovered
- **Monitoring is a new preview item type** at `/workspaces/{workspaceId}/monitoringItems`, with list/show/create/update/delete/getDefinition/updateDefinition plus enable/disable data-collection operations. List supports `recursive` (default true), `rootFolderId`, and continuation pagination. Create supports optional `folderId`, definition, and sensitivity-label settings; its name is unusually strict (2-128 ASCII letters/digits/underscore/period/hyphen, no spaces, and no leading/trailing `__`).
- **Definition contract and immutability**: format is `MonitoringV1`; the canonical part is `MonitoringProperties.json`. Optional `dataCollectionSettings` must contain exactly one complete source/destination mapping. Once configured, Eventhouse mode and a linked parent Monitoring reference cannot be changed or removed. `operationsAgent` requires dataCollectionSettings plus an explicit `enabled`; after it becomes enabled it cannot be disabled or removed. Invalid shape is `WSMAlmInvalidDefinition` (400); immutable changes are `WSMDefinitionImmutableProperty` (409).
- **Only one collector per workspace**: enable/disable take no body and are idempotent. Enabling while another Monitoring item is active returns `WSMDataCollectionAlreadyEnabledInWorkspace` (409); disable the existing collector before enabling the target. The read-only item property is `properties.dataCollectionState` with open enum values currently `Enabled` and `Disabled`.

## Reflex Activation Query API Behaviors Discovered
- **`queryActivations` is a REST KQL surface separate from the Activator MCP rule-history tool**: `POST /workspaces/{ws}/reflexes/{id}/queryActivations` accepts exactly `{"query":"..."}`; fabio exposes the value as `--kql` because `--query` is the global output-projection flag. It supports ordinary KQL data queries, explicit-table `union`, `.show tables`, and `.show table <name> cslschema`; wildcard `union *` and other management commands are rejected. Query text is capped at 1,048,576 characters and execution may time out after about 30 seconds.
- **Response rows are positional**: `{"tables":[{"tableName","columns":[{"columnName","columnType"}],"rows":[[...]]}]}` with one table per statement in source order. `columnType` is an open Kusto scalar enum currently Bool, DateTime, Decimal, Dynamic, Guid, Int, Long, Real, String, and TimeSpan. Agents must align each row cell with the same-index column.
- **CLI input and read-only semantics**: `--kql` accepts inline text or `@file`; omitting it reads stdin. The length guard counts Unicode characters, not UTF-8 bytes. `--dry-run` validates input without issuing the query. The query POST is semantically read-only and remains available under `--readonly`; ordinary JSON and bodyless mutation POSTs remain blocked. Typed table decoding preserves unknown response fields at every level.
- **An empty Reflex is sufficient for `.show tables` validation**: It returns one `PrimaryResult` table with `TableName`, `DatabaseName`, `Folder`, and `DocString` columns and no rows. A standalone `print` data query is rejected with `InvalidQuery: Query must reference at least one activation table.`
- **Documented query errors**: `InvalidQuery`, `MalformedRuleId`, `DisallowedQueryConstruct`, `QueryTooLong`, `RuleNotFound`, `QueryTimeout`, and `ResultTooLarge`.

## Warehouse SQL Pools Configuration API Behaviors Discovered
- **November 2026 follow-up:** a read-only pool configuration probe in an accessible warehouse workspace still returned the legacy optional boolean plus the pool array. The announced flag-less contract is mock-tested, not yet live-observed. Stale private test references can produce opaque unauthorized/unknown errors while bounded workspace inventory succeeds; use an explicitly selected accessible fixture without rewriting unrelated private configuration or changing roles.
- **SQL pools configuration graduated from beta**: GET/PATCH now use `/workspaces/{workspaceId}/warehouses/sqlPoolsConfiguration` with no `?beta=true` requirement or preview warning. Custom SQL-pool classifier type is an open enum and now includes `Statement Type` in addition to `Application Name` and `Application Name Regex`.
- **Permissions and writable shape (live-verified Oct 2026)**: GET/PATCH require workspace Admin. A pool uses singular `classifier: {type: "Statement Type", value: ["SELECT"]}`, not `classifiers[]` or a scalar `value`. Although `isDefault` is not marked required by the swagger model, PATCH rejects its omission with `ContentValidationError: Missing isDefault property.` A one-pool `{name, isDefault: true, maxResourcePercentage: 20, classifier: ...}` configuration round-trips; GET also returns `optimizeForReads: true`. A newly created workspace can transiently return InternalServerError before its warehouse is initialized.

## Definition Retrieval Sensitivity Labels
- **Encrypted labels are usage-right gated rather than categorically blocked**: getDefinition across the generic item API and definition-backed item types now documents that callers may retrieve a definition protected by an encrypted sensitivity label when they have sufficient Microsoft Purview usage rights to remove that label. Fabio sends the same getDefinition request; authorization remains server-enforced and the returned definition still omits the sensitivity label.

## Dataflow API Behaviors Discovered
- **Long-query live acceptance and registration (November 2026):** a test-owned Gen2 query with typed in-memory data and `Function.InvokeAfter` delaying evaluation by 130 seconds returned an Arrow IPC v2 stream after the previous two-minute observation boundary. The query must be registered in `queriesMetadata` with `queryId`/`queryName`: accepting an authored definition containing only mashup text does not make that query executable. See the existing dataflows skill troubleshooting entry for the registration shape. No refresh, data destination, external connection, or production query was used.
- **Gen2 staging survives dataflow-item deletion (observed during the long-query tests):** the service provisioned staging Lakehouse/Warehouse/SQL-endpoint items during fixture preparation, and deleting the dataflow did not remove them. The pre-test item inventory was restored by deleting only the newly introduced staging parents. Repeatable long-query tests now use a test-owned workspace so workspace cleanup removes the whole service-generated footprint; never delete pre-existing shared staging by a name-only match.
- **Execute-query runtime increased to 230 seconds (Nov 2026 spec):** `POST /workspaces/{workspaceId}/dataflows/{dataflowId}/executeQuery` can now run for up to 230 seconds (previously 90). Fabio gives the initial streaming request and any LRO observation up to four minutes so its transport does not terminate a valid server-side query before the published ceiling.
- **Gen1 execution live validation and cleanup (Nov 2026):** two DIFFERENT disposable fixtures were each submitted exactly once under separate explicit approvals. Both returned 202. The first exposed the overly strict Location-origin rule and lacked retained original header diagnostics; same-ID Gen2 metadata was visible, but exact operation completion remained unverified. The second retained a unique original operation header, and the corrected `follow-upgrade` recovered it without POST, verified the exact workspace/one-item IDs/counts and Succeeded outcome through the configured Fabric endpoint. Both isolated workspaces were deleted; cleanup of the first was separately approved without claiming receipt completion. No refresh, takeover, role/credential/consumer/storage-mode change, third submission or replay of accepted targets occurred. Partial-success and malformed/error/deadline cases remain hermetic coverage, not live-manufactured failures.
- **Gen1 accepted Location can differ from the configured Fabric origin (live, Nov 2026):** an approved disposable upgrade returned 202 with a UUID operation header but a different-origin Location. Rejecting that URL also incorrectly discarded the independently authoritative operation header. A second separately approved disposable upgrade retained bounded private header evidence; GET-only status/result requests through the configured Fabric origin using that original header verified Succeeded and the exact one-item workspace/ID/count scope, without another POST or following Location. The initial attempt's header evidence was not retained, so its same-ID Gen2 metadata does NOT establish exact operation completion. The corrected transport ignores a foreign Location when the unique operation header is valid; Location-only identity remains same-origin restricted. No accepted batch was replayed.
- **Gen1 migration error request IDs identify the upgrade operation (Nov 2026 contract check):** `migrationError.requestId`, when present, contains the upgrade operation ID, unlike a generic transport trace. Result validation checks it against verified operation-header identity; it is not used to invent an operation from unrelated error text. Assessment status in a migration row excludes `UpgradeUnavailable` (predicted failure is represented by `NeedsAttention` plus the actual failed migration). Per-row `isRetriable` must not override explicit approval, unknown acceptance or the published failed-upgrade cooldown.
- **Read-only Gen1 planning validated with an owned fixture (Nov 2026):** after explicit user approval for fixture creation, a minimal Gen1 was imported from a model.json with an in-memory `#table` definition into an isolated test-owned workspace. Bounded selected-ID assessment, guarded offline upgrade preview and unchanged original Gen1 definition were verified live, then the fixture/workspace were deleted. No upgrade, refresh submission, takeover, credential write or consumer rewrite was performed. The first incomplete model import was rejected with `InvalidRequest` and its owned workspace was cleaned up; the accepted fixture included query-group annotations and a per-entity refresh-policy shape. The exact necessity of each additional field was not isolated. Actual irreversible execution, acceptance/partial-success correlation and refreshed-consumer validation remain a separate increment, not live-validated by this planner.
- **Gen1 assessment scope and wizard limitations (contract-checked Nov 2026):** readiness evaluates all workspace Gen1 dataflows without ID filtering or ownership filtering; local selected-ID output is not an individual service read. The assessment checks the dataflow, not all consumers or every legacy connector/DirectQuery dependency. Published wizard guidance states that upgrades cannot be reverted, cached data is not carried over, the new Gen2 needs a first refresh, downstream connector/saving changes may be required, failed upgrades cannot be retried for 24 hours, and retained Gen1 can block OAP enablement for 30 days. These are review constraints, not authorization to switch modes, grant roles or rewrite consumers. The planner does not execute upgrades; a receipt-safe execute/follow phase remains separate.
- **Gen1-to-Gen2 in-place upgrade (Sep 2026 spec; preview designation removed Nov 2026)**: `GET /workspaces/{workspaceId}/dataflows/gen1UpgradeReadinessResults` evaluates every Gen1 dataflow (Gen2 excluded), supports pagination with `pageSize` 1-30, and returns `Unknown|ReadyToMigrate|NeedsAttention|UpgradeUnavailable`. Stable reason codes are `MightBeAccessedByDirectQuery`, `HasByolAsStorage`, `HasIncrementalRefresh`, `HasLinkedEntities`, `IsReferencedByLinkedEntities`, `ServiceThrottled`, `HasUnsupportedNameCharacters`, `DisplayNameAlreadyInUse`, `ExceedsGen2QueryLimit`, `HasUnresolvedConnections`, and `AssessmentUnavailable`; `reasons` is omitted for ready rows and always present for unknown rows. `POST .../dataflows/gen1Upgrade` accepts 1-50 `{id}` targets from the same workspace, preserves IDs on success, supports synchronous 200 or LRO 202, and can partially succeed. Per-row authorization requires the owner or workspace Admin; cancellation is unsupported. Migration status is `Unknown|Succeeded|Failed`; failed rows carry `migrationError.isRetriable` and can report `InsufficientPrivileges`, `DataflowNotFound`, `DataflowBusy`, `DataflowRequiresChanges`, `CapacityOrLicenseNotSupported`, or `UpgradeFailed`. Endpoint errors additionally include `InvalidItemsCount`, `InvalidParameter`, `InvalidContinuationToken`, and `FeatureNotAvailable`.
- **`run` requires a non-empty `queriesMetadata` in `queryMetadata.json` (live-verified Aug 2026)**: A REST-authored Dataflow Gen2 whose `queryMetadata.json` lacks a `queriesMetadata` object fails at `dataflow run` with `Dataflow run failed: Invalid QueriesMetadata for dataflow with id X. QueriesMetadata must not be empty` — even when `mashup.pq` has valid `shared` queries. Each `shared` query needs an entry: `"queriesMetadata": {"<QueryName>": {"queryId": "<uuid>", "queryName": "<QueryName>", "loadEnabled": true|false}}`. With that added, `run` completes (`status: Completed`; `loadEnabled:false` stages the query result without a destination — live-verified). fabio's `dataflow run` now enriches this specific failure with a teaching hint showing the exact `queriesMetadata` shape (`dataflow_run_failure_hint`, unit-tested + live-verified). `discover-parameters` on a non-parametric dataflow returns a clean `DataflowIsNotParametricError`.
- **Lakehouse data DESTINATION is portal-generated, NOT cleanly REST-authorable (live-observed)**: The Dataflow Gen2 tutorial's core step — writing the transformed query to a lakehouse table — could not be reproduced by hand-authoring the destination binding. A `queriesMetadata.<Query>.dataDestinations[]` entry (workspaceId/itemId/tableName/updateMethod) + a `shared <Query>_DataDestination = Lakehouse.Contents(...)` mashup query is ACCEPTED by `updateDefinition` and the subsequent `run` reports `status: Completed`, but NO table lands in the lakehouse (`list-tables` empty). The real destination binding (the generated M `Lakehouse.Contents` write pattern + the exact queriesMetadata `dataDestination` shape + a connection) is provisioned by the portal's "Add data destination" authoring flow — mirroring the copy-job data-movement portal-orientation. So a purely REST-authored Dataflow Gen2 can transform/stage but not reliably persist to a destination; the create/update-definition/run/discover-parameters/execute-query commands all work.
- **Definition file**: Part path is `dataflow.json`.
- **Create is LRO**: `POST /workspaces/{ws}/dataflows` with `poll: true`.
- **Get/Update definition are LRO**: Both use `poll: true`. Get Definition sends empty body `{}`.
- **Required roles**: Create/Delete require "Member"; Update/Definition require "Contributor".
- **Identical structure to Copy Job**: Same LRO patterns, same role requirements, different definition file name.
- **`execute-query` needs a portal-registered query, not just a `shared` mashup member (platform nuance, not a fabio bug)**: `POST /workspaces/{ws}/dataflows/{id}/executeQuery` with `{queryName}` returns `400 DataflowExecuteQueryError: "Query name not found"` for a query that IS present in `mashup.pq` as a bare `section Section1; shared MyQuery = …` (verified: the mashup round-trips through get-definition, the name is exact). The executeQuery runtime resolves queries from the dataflow's internal query-registration/entity metadata (query groups, staging entities) that the Fabric **portal** authoring experience provisions — a minimal REST-authored `mashup.pq` + `queryMetadata.json` is a valid, storable definition but does NOT register a query for the execution runtime. So `execute-query` (and `--mashup` override) is reliable only against a portal-authored/edited Dataflow Gen2. fabio's command shape is correct — the error is the platform's.
- **Bytes-endpoint error surfacing was dropping the real message (fabio diagnostics fix)**: `dataflow execute-query` returned a useless `HTTP 400 Bad Request` instead of the real `Query name not found`. Root cause: the Fabric *bytes* client helpers (`post_fabric_bytes`, `post_fabric_bytes_with_accept` → `handle_bytes_lro_response`, both the immediate-error and LRO-poll-error branches) parsed ONLY the nested `{"error":{"message"}}` envelope and fell back to a bare `HTTP {status}`, discarding the body. But `executeQuery` (like OneLake/DFS) returns a TOP-LEVEL `{"errorCode":…, "message":…}` envelope, so the message was dropped. Fixed by a shared `error_message_from_body(status, text)` free fn (mirrors `handle_response`: tries `error.message`, then top-level `message`, then a truncated+redacted raw body — never a bare status) now used by all three bytes-error sites. The PowerBI bytes helpers were already fine (they pass the raw body via `FabioError::from_status`). Unit-tested (`error_message_from_body_handles_both_envelope_shapes`, incl. the dataflow regression); live-verified `dataflow execute-query` now reports `Query name not found`.
- **Discover parameters**: `GET /workspaces/{ws}/dataflows/{id}/parameters` returns paginated list of M parameters. Uses standard `get_list()` with `"value"` key.
- **Run job types**: Two job types — `execute` (default, runs the dataflow) and `applyChanges` (applies pending definition changes). Endpoints: `POST /workspaces/{ws}/dataflows/{id}/jobs/execute/instances` and `.../jobs/applyChanges/instances`.
- **Run executionData**: Optional body with `executionOption` ("NoRefreshDuringSave", "AutomaticRefresh") and `parameters` (JSON object). Only applies to `execute` job type; `applyChanges` rejects `executionData` with API_ERROR.
- **Run with --wait**: Polls job status at `/workspaces/{ws}/items/{id}/jobs/instances/{job_id}` every 5s. Terminal states: `Completed`, `Failed`, `Cancelled`. Supports `--timeout` (default 600s) and `--cancel-on-timeout`.
- **Execute query endpoint**: `POST /workspaces/{ws}/dataflows/{id}/executeQuery` with body `{"queryName": "<name>", "customMashupDocument"?: "<M expression>"}`. Returns binary Apache Arrow IPC stream (NOT JSON).
- **Execute query response handling**: Binary response saved to `--file` path. If `--file` is not specified, reports metadata only (size in bytes). Uses `post_fabric_bytes()` method for binary response.
- **Execute query requires Contributor role**: Returns 403 without sufficient permissions.
- **Execute query is LRO-aware (Jun 2026; runtime revised Nov 2026)**: `POST .../executeQuery` returns 202 for long-running queries (up to 230s server-side, increased from 90s). Supports `Accept: application/vnd.apache.arrow.stream;pq-arrow-version=1|2` header for Arrow format version selection. fabio's `--arrow-version` flag (default 1) controls this.

## SQL Database API Behaviors Discovered
- **Compute resizing (preview, December 2026 spec)**: `GET /workspaces/{ws}/sqlDatabases/{id}/settings/compute` returns `{maxVCores, supportedMaxVCores}`. `maxVCores` is an enforced upper ceiling, not a guaranteed constant allocation. Resize with `POST .../settings/compute/resize` and `{"maxVCores": N}` where `N` is one of `supportedMaxVCores`; the operation is always asynchronous and idempotent by target, including when the target is already in effect. Service errors distinguish `UnsupportedMaxVCores`, `StorageExceedsTargetMaxVCores`, `ComputeResizeInProgress`, and `ItemNotFound`.
  Live acceptance changed the ceiling on an empty, disposable SQL database to a different advertised value. A separate read after completion returned the requested ceiling.
- **Creation modes**: `New` (fresh database), `Restore` (point-in-time restore from existing), `RestoreDeletedDatabase` (restore from deleted). Each mode has different `creationPayload` fields.
- **Create body (New)**: `{"displayName": "...", "creationPayload": {"creationMode": "New", "backupRetentionDays": 7, "collation": "..."}}`.
- **Restore body**: Requires `restorePointInTime` (ISO 8601) and `sourceDatabaseReference` with `workspaceId` + `id`.
- **Hard delete**: `DELETE /workspaces/{ws}/sqlDatabases/{id}?hardDelete=true` permanently removes (vs soft delete for restore).
- **List deleted**: `GET /workspaces/{ws}/sqlDatabases/restorableDeletedDatabases` lists soft-deleted databases available for restore.
- **TDS connection resolution**: `GET /workspaces/{ws}/sqlDatabases/{id}` → extracts `properties.serverFqdn` (may include port as `host,1433`) and `properties.databaseName` (falls back to `displayName`).
- **SQL auth token**: Uses `client.require_sql_auth()` for SQL-scoped AAD token.
- **Connection string output**: `Server=tcp:{server},{port};Initial Catalog={database};Encrypt=True;TrustServerCertificate=False;Authentication=ActiveDirectoryDefault`.
- **Import type inference**: `Unknown` → first non-empty observation sets type → subsequent observations widen (Int→BigInt→Float→NVarChar, never narrows). JSON number with i32 fit → Int, else BigInt. Strings try parse order: Int→BigInt→Float→Bit→Date→NVarChar(len).
- **Import SQL generation**: `CREATE TABLE [dbo].[{name}] (...)` with nullable columns. Batched `INSERT INTO ... VALUES` (default batch_size=100, 120s timeout per batch). Optional `DROP TABLE IF EXISTS`.
- **NVarChar length calculation**: `clamp(observed_max_len * 2, 50, 4000)` — doubles observed length with floor/ceiling.
- **Mirroring support**: `POST .../startMirroring` and `POST .../stopMirroring` (same pattern as Mirrored Database).
- **Audit settings**: `GET/PATCH .../settings/sqlAudit`. Body: `{"state": "Enabled|Disabled", "retentionDays": N, "auditActionsAndGroups": [...], "predicateExpression": "..."}`.
- **Definition formats**: Supports `dacpac` and `sqlproj` via `?format={fmt}` query parameter.
- **Revalidate CMK**: `POST .../revalidateCMK` (LRO) — revalidates customer-managed key encryption.
- **F4+ capacity requirement**: SQL Database TDS connections require F4+ capacity. F2 fails with error 18456 State 240.

## KQL Dashboard API Behaviors Discovered
- **Public blank scaffold (November 2026, live):** a canonical `RealTimeDashboard.json` part following the public schema-52 blank definition (one page/time parameter, empty tiles/queries/dataSources, refresh disabled) was accepted via updateDefinition on a disposable dashboard. Get Definition returned the expected page, title, no tiles and disabled refresh. This is definition persistence, not visual rendering or data authorization; new KPI/Multi Stat option serialization is deliberately not inferred from UI labels or mixed schema versions.
- **Definition file**: Part path is `RealTimeDashboard.json`.
- **Endpoint pattern**: Standard CRUD at `/workspaces/{ws}/kqlDashboards/{id}`.
- **Get/Update definition are LRO**: Both use `poll: true` at type-specific endpoints.
- **Create is LRO**: `POST /workspaces/{ws}/kqlDashboards` with `poll: true`.

## ML Model API Behaviors Discovered
- **CRUD only**: No definition support (no getDefinition/updateDefinition).
- **Endpoint pattern**: Standard at `/workspaces/{ws}/mlModels/{id}`.
- **Create body**: `{"displayName": "...", "description"?: "..."}`.
- **Create is LRO**: Returns 202, requires polling.
- **An ML Model item IS an MLflow registered model (verified live)**: Creating an `mlModels` item immediately registers a model in the workspace MLflow **model registry** whose `name` == the item's `displayName` and whose `artifact_id` == the item GUID (`GET /workspaces/{ws}/mlflow/api/2.0/mlflow/registered-models/get?name=<displayName>` returns it with `latest_versions:[]` for a fresh model). The registry is keyed by NAME, not GUID. **TWO distinct "version" concepts**: (1) the serving-ENDPOINT versions at `/mlModels/{id}/endpoint/versions` (`ml-model list-versions`/`get-version`), and (2) the MLflow model-registry TRAINED versions (`ml-model list-registry-versions`/`get-registry-version`). Registry reads: `GET .../mlflow/api/2.0/mlflow/model-versions/search?filter=name='<name>'` → `{model_versions:[{name, version, current_stage, status, run_id, source, creation_timestamp, …}]}`; `GET .../model-versions/get?name=<name>&version=<n>` → `{model_version:{…}}`. A model version can be seeded entirely over REST for testing: `POST .../registered-models/get` (or item create) → create a run (`POST .../runs/create` with `experiment_id`) → `POST .../model-versions/create` with `{name, source, run_id}` (the `run_id` MUST be a valid run GUID — `model-versions/create` rejects an empty/invalid run id with `BAD_REQUEST: Run Id should not be empty and needs to be a valid GUID`). New versions start `current_stage:"None"`, `status:"READY"`, and `source` is rewritten to an `abfss://…onelake…` OneLake URI. The MLflow model-registry endpoints require a **capacity-assigned** workspace (a capacity-less workspace returns `WorkspaceHasNoCapacityAssigned`, NOT `NotFound` — which is how their availability was confirmed). NOTE MLflow 2.0 `registered-models/list` is gone (returns `EntityNotFound`); use `registered-models/search`. **`get-registry-version` unwraps the `{model_version:{…}}` envelope (consistency fix)**: it previously rendered the raw MLflow wrapper (`{"data":{"model_version":{…}}}`), so `--query status` / `data.status` was null — inconsistent with `list-registry-versions` (flattened rows) and `ml-experiment get-run` (which unwraps `{run:{…}}`). Now unwraps to `{"data":{name, version, status, run_id, source, …}}`. Live-verified: `get-registry-version --version 1` → `{name:"SalesModel", version:"1", status:"READY", run_id:…}` at top level.

## ML Experiment API Behaviors Discovered
- **CRUD only**: No definition support (no getDefinition/updateDefinition).
- **Endpoint pattern**: Standard at `/workspaces/{ws}/mlExperiments/{id}`.
- **Create body**: `{"displayName": "...", "description"?: "..."}`.
- **Create is LRO**: Returns 202, requires polling.
- **Run tracking is via the Fabric-hosted MLflow REST API (live-confirmed)**: Each workspace hosts an MLflow tracking server. The MLflow tracking URI shown by the `synapseml-mlflow` plugin is `sds://api.fabric.microsoft.com/v1/workspaces/{ws}/mlflow`; the underlying REST API is at `https://api.fabric.microsoft.com/v1/workspaces/{ws}/mlflow/api/2.0/mlflow/...` and accepts the **standard Fabric bearer token** (no separate scope). **The experiment item's GUID doubles as the MLflow `experiment_id`.** `fabio ml-experiment list-runs` → `POST .../runs/search` (`{experiment_ids, max_results, filter, order_by}`); `get-run` → `GET .../runs/get?run_id=`; `get-metric-history` → `GET .../metrics/get-history?run_id=&metric_key=`. Runs can also be created/logged entirely over REST (`runs/create`, `runs/log-metric`, `runs/update` with `status:"FINISHED"`), which the e2e test uses to seed a run without a notebook. `runs/search` returns `{runs:[{info, data:{metrics,params,tags}}], next_page_token}`; empty experiments return `{"runs":[]}`. Fabric injects `synapseml.*` tags on runs. Artifact URIs use the OneLake `sds://onelake<region>.pbidedicated.windows.net/...` scheme.

## Anomaly Detector API Behaviors Discovered
- **Retirement (announced December 1, 2026)**: Microsoft Fabric Anomaly Detection was deprecated in December 2026 and retires in January 2027. After deprecation, create without a definition can return `ADPublicApiOperationDisabled`, create with a definition can return `UnsupportedItemType`, and get/update definition can return `OperationNotSupportedForItem`. Metadata updates (including rename) remain supported until retirement. After retirement, unsupported item operations return `OperationNotSupportedForItem`; existing scheduled detectors stop emitting events and remaining items are removed, without affecting underlying data.
- **Definition format**: `AnomalyDetectorV1`. Definition file path is `Configurations.json` (NOT `AnomalyDetector.json`).
- **Definition schema URL**: `https://developer.microsoft.com/json-schemas/fabric/item/anomalyDetector/definition/1.0.0/schema.json`
- **Definition structure**: `{"$id": "<schema_url>", "$schema": "https://json-schema.org/draft-07/schema#", "univariateConfigurations": []}`. The `univariateConfigurations` array holds the anomaly detection model configurations.
- **Create is LRO**: Returns via standard LRO polling.
- **getDefinition is LRO**: Returns 202, polled to completion. Returns `Configurations.json` + `.platform` parts.
- **Response includes `attributes` field**: Item responses include `"attributes": []` (empty array for new items).
- **Endpoint pattern**: Standard at `/workspaces/{ws}/anomalyDetectors/{id}`.
- **409 Conflict on duplicate name**: Creating with an existing name returns `"Requested '<name>' is already in use"`.

## Common API Patterns Across All Command Groups
- **Definition request size limit (December 2026 spec)**: For item create and update-definition requests, the combined decoded payload size of all `definition.parts` must not exceed 128 MB (128,000,000 bytes). Fabio validates this centrally before JSON POST submission so every item-specific and generic definition path follows the same limit. See the bulk definition API entry for the flat `definitionParts` import shape and the distinction from Bulk Export.
- **List pagination**: All list endpoints use `get_list()` with `"value"` key (except lakehouse tables which use `"data"`). Supports `--all` (fetches all pages), `--continuation-token` (resumes from token), `--limit` (client-side truncation).
- **Create responses**: Return the created object with at minimum `id`, `displayName`, `type`.
- **Delete responses**: Return `{"status": "deleted", "id": "<id>"}`.
- **Hard delete**: All 38 workspace-scoped item delete commands support `--hard-delete` flag. Appends `?hardDelete=true` to the DELETE URL. Permanently removes items (skips recycle bin). Non-item deletes (connection, deployment-pipeline, domain, gateway, managed-private-endpoint, onelake-security, profile, workspace) do NOT have this flag.
- **Update validation**: All update commands require at least one field (`--name` or `--description`). Fail with `INVALID_INPUT` if neither provided.
- **LRO standard pattern**: POST returns 202 + `Location` header. Poll every 2s, max 120s. Terminal: `status == "Succeeded"` or `"Failed"`.
- **Error enrichment**: All commands use `enrich_forbidden()` to add required role hints on 403 errors. Not-found errors include `fabio <group> list` suggestions.
- **Error `isRetriable` field**: API responses may include `error.isRetriable: bool`. When present, included in error output as `"retriable": true/false`. Omitted from output when not provided by the API (backward compatible — not present when null).
- **Error `requestId` field**: API error responses may include `error.requestId` (correlation ID for support tickets). When present, included in error output as `"requestId": "<uuid>"`. Omitted from output when not provided.
- **Error `moreDetails` field**: API error responses may include `error.moreDetails` (array of nested sub-errors with `code` and `message`). When present, included in error output as `"moreDetails": [{"code":"...","message":"..."}]`. Omitted from output when not provided.
- **Error `relatedResource` field**: API error responses may include `error.relatedResource` (object with `resourceType` and `resourceId`). When present, included in error output as `"relatedResource": {"resourceType":"...","resourceId":"..."}`. Omitted from output when not provided.
- **Error `parameters` field**: API error responses may include `error.parameters`, an array of structured `{name?, value?, message?}` context entries. fabio preserves it verbatim in the machine-readable error envelope and omits it when absent.
- **Dry-run guard**: All mutations support `--dry-run` which returns the planned request body without executing. Output: `{"status": "dry_run", "message": "Would <action>..."}`.
- **Definition operations pattern**: `POST .../getDefinition` (LRO, empty body `{}`) returns base64-encoded parts. `POST .../updateDefinition` (LRO) accepts `{"definition": {"parts": [{"path": "<file>", "payload": "<base64>", "payloadType": "InlineBase64"}]}, "options"?: {...}}`.
- **Tenant-level vs workspace-scoped resources**:
  - Tenant-level (no workspace prefix): `/capacities`, `/connections`, `/deploymentPipelines`, `/admin/domains`, `/externalDataShares/invitations`
  - Workspace-scoped: All other resources at `/workspaces/{ws}/<resource>`

## Variable Library API Behaviors Discovered
- **Eventstream ALM references and pre-publication activation (November 2026, live):** an `ItemReference` variable accepts structured `{workspaceId,itemId}` defaults and alternate `variableOverrides` values. A scoped deployment activated/read back the alternate set before updating an Eventstream. The authored `eventstream.json` retained literal `itemReference` and omitted non-null resolved workspace/item IDs; runtime topology returned the intended alternate lakehouse IDs. Lakehouse destinations use `schema`/`deltaTable` (not Eventhouse's `tableName`). This validated configuration/ordering, not event delivery; no events were sent. The isolated stream, library and alternate lakehouse were subsequently deleted and absence verified by scoped inventory.
- **`variable-library update-definition --file` accepts a full multi-part envelope (fixed, reproducing the Variable Library tutorial)**: The command previously ALWAYS wrapped the file bytes as a single `variables.json` part, so it could NOT author `settings.json` + `valueSets/*.json` (alternate value sets) — pushing a full envelope produced `InvalidContent (VariablesValidationErrorCode)` because the whole envelope JSON landed inside `variables.json`. It now routes through `definition_spec::build_update_definition_body(script, "variables.json")`, accepting EITHER a full `{definition:{parts:[…]}}`/`{parts:[…]}` envelope (passed through verbatim — the way to create value sets) OR a raw `variables.json` (wrapped, backward-compatible). Same class of fix as `graphql-api update-definition`. Live-validated: authored a library with variables + `Test`/`Prod` value sets and activated one (`variable_library_update_definition_multipart_via_cli`).
- **Definition format**: Three definition parts: `variables.json` (variable definitions) + `settings.json` (ordering/display) + `valueSets/<name>.json` (one per alternate value set). Path must use `valueSets/` (plural, forward slash).
- **variables.json schema**: `https://developer.microsoft.com/json-schemas/fabric/item/variableLibrary/definition/variables/1.0.0/schema.json`. Structure: `{"$schema":"...","variables":[{"name":"...","type":"String","value":"...","note":""}]}`. Each variable has `name` (required), `type` (required), `value` (required), `note` (optional). Supported types: String, Number, Integer, DateTime, Boolean, ItemReference.
- **settings.json schema**: `https://developer.microsoft.com/json-schemas/fabric/item/variableLibrary/definition/settings/1.0.0/schema.json`. Structure: `{"$schema":"...","valueSetsOrder":["setName1","setName2"]}`. The `valueSetsOrder` can be empty or partial; missing names are appended alphabetically.
- **Value set file schema**: `https://developer.microsoft.com/json-schemas/fabric/item/variableLibrary/definition/valueSet/1.0.0/schema.json`. Structure: `{"$schema":"...","name":"prod","variableOverrides":[{"name":"var1","value":"override_val"}]}`. Key field is `variableOverrides` (NOT `values`). Only variables that differ from the default need to be listed.
- **Value set path**: Must be `valueSets/<name>.json` (plural "valueSets", forward slash). NOT `valueSet/` (singular). The singular path causes "Item definition contains an unexpected definition part" error.
- **updateDefinition requires valid content structure**: The API validates variable definitions. Sending a well-formed JSON with incorrect variable structure returns "Item content cannot be used". All required parts (variables.json + settings.json) must be included for a successful update.
- **Active value set is a workspace-level setting**: NOT stored in the definition. Each workspace can have a different active set. Use `PATCH /workspaces/{ws}/variableLibraries/{id}` with `{"properties":{"activeValueSetName":"prod"}}` to switch.
- **Default active value set name**: Freshly created libraries report `activeValueSetName: "Default value set"` (not just `"Default"`). The API returns this full string.
- **Activating a non-existent value set**: Returns an API error (the API validates the name against defined value sets).
- **Deploy ordering**: VariableLibrary is FIRST in deploy order (tier 0), deployed before all other item types.
- **Deploy post-hook**: When `--env` is specified, fabio auto-activates the matching value set after deploying variable libraries. Non-fatal (failures warn but don't block).
- **fabric-cicd compatibility**: fabric-cicd auto-activates value sets when environment name matches value set name. fabio implements the same behavior.
- **Create is LRO**: Returns 202, requires polling.
- **getDefinition is LRO**: Returns 202, requires polling. Returns `variables.json` + `settings.json` + `.platform` + any `valueSets/*.json` parts.
- **409 Conflict on duplicate name**: Same pattern as all other items.
- **Endpoint pattern**: `/workspaces/{ws}/variableLibraries/{id}`.
- **Service principal support**: Full support (create, update, delete, get/update definition, activate value set).

## Event Schema Set API Behaviors Discovered
- **Definition file**: `EventSchemaSetDefinition.json` (NOT `definition.json`).
- **Definition structure**: `{"eventTypes":[],"schemas":[]}`. No `$schema` URL included (unlike most other items).
- **updateDefinition validates content**: Sending invalid event types returns "An error occurred while processing the operation". The `eventTypes` and `schemas` arrays have specific schema requirements.
- **Create is LRO**: Returns 202, requires polling.
- **getDefinition is LRO**: Returns `EventSchemaSetDefinition.json` + `.platform`.
- **Endpoint pattern**: `/workspaces/{ws}/eventSchemaSets/{id}`.
- **Item responses no longer expose `properties.oneLakeRootPath` (Dec 2026 spec)**: list/show responses now use the common item shape without an EventSchemaSet-specific `properties` object. Fabio renders raw response JSON and did not deserialize or query this removed field, so no transport change is required.

## User Data Function API Behaviors Discovered
- **Definition file**: `definition.json` (standard path).
- **Definition schema**: `https://developer.microsoft.com/json-schemas/fabric/item/userDataFunction/definition/1.1.0/schema.json` (version 1.1.0).
- **Definition structure**: `{"$schema":"...","runtime":"PYTHON","connectedDataSources":[],"functions":[],"libraries":{"public":[],"private":[]}}`.
- **Runtime values**: `"PYTHON"` (likely also supports other runtimes in future).
- **Functions array**: Defines the function code and metadata for the user data function.
- **Libraries**: Supports public (PyPI packages) and private (uploaded wheels/archives) libraries.
- **Create is LRO**: Returns 202, requires polling.
- **getDefinition is LRO**: Returns `definition.json` + `.platform`.
- **Endpoint pattern**: `/workspaces/{ws}/userDataFunctions/{id}`.
- **Invocation is portal-only for URL discovery (no public API)**: The public Fabric REST API for UserDataFunction is CRUD-only (7 ops). Each *published* function exposes its own unique public REST endpoint, but the URL is obtainable only from the portal (Run-only mode → Functions explorer → "Copy Function URL", with public access enabled) — there is no API to list functions or construct the URL. `fabio user-data-function invoke --url <public-url> [--parameter name=value]... [--body <json>]` therefore takes the URL directly (mirroring `data-agent query --published-url`), attaches the standard Fabric bearer token, and POSTs the JSON parameter body. The response schema is `{functionName, invocationId, status, output, errors}` where `status ∈ {Succeeded, BadRequest, Failed, Timeout, ResponseTooLarge}` (HTTP 200 even when `status != Succeeded`; agents inspect the field). HTTP codes: 400 bad/missing params or public access off, 422 `UserThrownError`, 401/403 auth. The URL is SSRF-guarded via `validate_trusted_url` (must be `*.fabric.microsoft.com` HTTPS). Live-validated plumbing only (auth + POST + error handling reach Fabric and surface a clean 404); the happy path needs a published function with public access, which cannot be provisioned via REST.

## Operations Agent API Behaviors Discovered
- **Definition file**: `Configurations.json` (same name as anomaly-detector, NOT `definition.json`).
- **Definition format**: `OperationsAgentV1` (reported in getDefinition response).
- **Definition schema**: `https://developer.microsoft.com/json-schemas/fabric/item/operationsAgents/definition/1.0.0/schema.json`.
- **Definition structure**: `{"$schema":"...","configuration":{"goals":"","instructions":"","dataSources":{},"actions":{}},"shouldRun":false}`.
- **Configuration fields**: `goals` (natural language objective), `instructions` (natural language instructions), `dataSources` (object mapping data source names to configs), `actions` (object mapping action names to configs).
- **`shouldRun` controls activation**: Boolean that determines if the agent is actively running.
- **Start/stop is definition-driven (no dedicated endpoint)**: Fabric has no `POST .../start` or `POST .../stop` route for operations agents. Activation is the top-level `shouldRun` boolean inside `Configurations.json`. `fabio operations-agent start`/`stop` implement this as a read-modify-write (`getDefinition` (LRO) → decode the `Configurations.json` part → set `shouldRun` true/false → `updateDefinition` (LRO) with just that part), then **re-read the definition** to report the persisted value. `fabio operations-agent status` reads `shouldRun` back and reports `running`/`stopped`. While running, Fabric evaluates the agent's rule queries every 5 minutes.
- **Fabric coerces `shouldRun` to false for unconfigured agents (verified live)**: `updateDefinition` accepts and persists other configuration changes (e.g. `configuration.instructions`), but the server silently forces `shouldRun` back to `false` if the agent has no configured data source (eventhouse/ontology) and generated playbook. The `updateDefinition` call still returns success — the coercion is silent. Because of this, `operations-agent start` re-reads the definition and reports the actual `shouldRun` (via a `requestedShouldRun` vs `shouldRun` split plus an explanatory `note` and an actionable `hint` when activation was refused) rather than optimistically claiming success. `operations-agent status` likewise emits a `hint` suggesting the exact `operations-agent start` command when the agent is stopped. A properly configured agent (data source + playbook, typically set up in the portal/Copilot) is required for `shouldRun: true` to stick.
- **Full configuration + activation is NOT achievable via the public REST/definition API (verified live)**: The definition schema (`operationsAgents/definition/1.0.0/schema.json`) requires three top-level keys — `configuration`, `playbook`, and `shouldRun` — where `configuration.dataSources` maps aliases to `{id, type: KustoDatabase|Ontology, workspaceId}` objects and `playbook` is an opaque `object`. Attempting to bind a real `KustoDatabase` data source via `updateDefinition` **persists the structure but zeroes the `id` to `00000000-0000-0000-0000-000000000000`** — Fabric does not accept data-source binding through raw definition writes. No `playbook` is generated either. Data-source binding and the "Generate Playbook" step are portal/Copilot-only operations with no public REST API, so an agent cannot be driven from unconfigured → running purely through the CLI. Consequently there is no E2E test that "fully starts on create"; the `operations_agent_start_stop_status_lifecycle` test asserts the documented unconfigured-path coercion behavior instead.
- **updateDefinition works with single part**: Unlike variable-library, operations-agent successfully updates with just the `Configurations.json` part.
- **Create is LRO**: Returns 202, requires polling.
- **getDefinition is LRO**: Returns `Configurations.json` + `.platform`.
- **Endpoint pattern**: `/workspaces/{ws}/operationsAgents/{id}`.

## Digital Twin Builder API Behaviors Discovered
- **Definition is ONLY a lakehouse pointer — the entity model/mappings are NOT in the item definition (live-confirmed Aug 2026)**: `get-definition` of a DTB returns exactly two parts — `definition.json` = `{"LakehouseId":"<dtdm-lh-uuid>"}` and `.platform`. The ontology model (namespaces, entity types, properties, relationship types) and the source→entity MAPPINGS live INSIDE the auto-provisioned `<name>dtdm` lakehouse (portal-managed Delta tables/views), NOT in the item definition — so there is NOTHING extra to author via `update-definition`, confirming modeling/mapping/contextualization is genuinely portal-only (no REST surface). A FRESH (unmodeled) DTB's dtdm lakehouse SQL endpoint has only the `dbo` + `sys` schemas and zero tables/views; the `dom` schema (the queryable **domain views** a modeled twin exposes) is created only after the portal modeling step. fabio's REST-addressable value is therefore the CRUD + data-access surface: `show-lakehouse` (resolves the dtdm lakehouse from `definition.json` `LakehouseId`) and `query` (T-SQL against the dtdm SQL endpoint — `dom.<Entity>` domain views once modeled) — both live-verified working; once a twin is modeled+materialized in the portal, `digital-twin-builder query --sql "SELECT … FROM dom.<Entity>"` reads it.
- **Definition file**: `definition.json` (standard path).
- **Definition structure**: `{"LakehouseId":"<uuid>"}`. Links the DTB to a lakehouse for data storage.
- **Naming constraint**: Item name must start with a letter, be less than 90 characters, and contain only letters, numbers, and underscores. Hyphens are NOT allowed (unlike most other item types).
- **Create is LRO**: Returns 202, requires polling.
- **getDefinition is LRO**: Returns `definition.json` + `.platform`.
- **Endpoint pattern**: `/workspaces/{ws}/digitalTwinBuilders/{id}`.
- **Public REST API is CRUD + definition ONLY**: The published DTB REST surface (`/rest/api/fabric/digitaltwinbuilder/items`) is exactly 7 operations — Create/Delete/Get/Get-Definition/List/Update/Update-Definition — which fabio fully covers. Ontology modeling (namespaces/entity types/properties/relationship types), data mapping, contextualization, and the Explorer are LOW-CODE PORTAL experiences with NO public API; the `definition.json` blob is authored by the portal.
- **Auto-provisioned data lakehouse (`<name>dtdm`)**: Creating a DTB auto-creates a linked lakehouse named `<item-name>dtdm` — even a brand-new, unmodeled DTB has `{"LakehouseId":"<uuid>"}` in its definition and a working SQL analytics endpoint. The lakehouse SQL endpoint exposes the **base layer** (`dbo` schema — delta tables, ~24 metamodel objects on a fresh DTB) and, once entity types are modeled, the **domain layer** (`dom` schema — normalized views, the RECOMMENDED query surface). fabio surfaces this via `digital-twin-builder show-lakehouse` (resolve `LakehouseId` → the dtdm lakehouse + SQL endpoint) and `digital-twin-builder query --sql` (resolve + run T-SQL against `dom`/`dbo`, reusing the TDS query path). Querying the SQL endpoint needs a SQL-scoped token (the credential chain / `az login`), NOT a Fabric-API-scoped static `FABIO_ACCESS_TOKEN` (that yields TDS login-failed 18456).
- **Deleting a DTB ORPHANS its `dtdm` lakehouse**: `DELETE /digitalTwinBuilders/{id}` removes the item (and cascades its child flows) but does NOT delete the associated `<name>dtdm` lakehouse — it is left behind. `fabio digital-twin-builder delete --delete-lakehouse` resolves the `LakehouseId` (via getDefinition, before deleting) and cascades the lakehouse deletion; the default delete emits a `note` warning about the orphan.
- **Flow execution is portal-gated**: The flow item accepts the Jobs API (`GET /items/{flowId}/jobs/instances` → 200) but no public/guessable job type triggers a run (every candidate → `InvalidJobType`). Flows run on-demand (portal Run button) or on a fabric-managed schedule; there is no reliable REST run.

## Digital Twin Builder Flow API Behaviors Discovered
- **Create requires parent DTB**: The create API requires a `creationPayload` referencing the parent Digital Twin Builder artifact ID. Without it, returns "Parent artifact is inaccessible or required fields are missing from request".
- **creationPayload format**: `{"digitalTwinBuilderItemReference": {"referenceType": "ById", "itemId": "<dtb-id>", "workspaceId": "<ws-id>"}}`. The `referenceType` must be `"ById"`.
- **Definition file**: `definition.json` containing `{"DigitalTwinBuilderId": "<parent-dtb-id>", "OperationIds": [], "IsOnDemand": false}`.
- **show returns properties**: `GET /digitalTwinBuilderFlows/{id}` includes `properties.digitalTwinBuilderItemReference` with the parent DTB reference.
- **Naming constraint**: Same as DTB — letters, numbers, underscores only, no hyphens. Must start with a letter, max 90 characters.
- **Endpoint pattern**: `/workspaces/{ws}/digitalTwinBuilderFlows/{id}`.
- **Create is LRO**: Returns 202, requires polling (when payload is correct).
- **getDefinition is LRO**: Returns `definition.json` + `.platform`.

## Mounted Data Factory API Behaviors Discovered
- **`create --adf-id` mounts a real Azure Data Factory (live-verified Aug 2026)**: `fabio mounted-data-factory create --workspace <ws> --name <n> --adf-id <ARM-resource-id>` builds the `mountedDataFactory-content.json` from the ADF ARM id and creates the mount — live-verified end-to-end against a real `az datafactory create` factory: `get-definition` round-trips `{"dataFactoryResourceId":"/subscriptions/…/factories/<name>"}`. No connection object is needed for the mount itself (the ARM id + the caller's Fabric identity suffice for creation).
- **Create requires ADF resource ID in definition**: Creation uses a `definition` body (NOT `creationPayload`) with a single part `mountedDataFactory-content.json` containing `{"dataFactoryResourceId": "<ARM-resource-id>"}`. The ARM ID format: `/subscriptions/<sub>/resourceGroups/<rg>/providers/Microsoft.DataFactory/factories/<name>`.
- **Do NOT include `format` field**: Including `"format": "MountedDataFactoryV1"` in the definition causes "Requested item definition format is invalid". Send definition without format field.
- **Definition file**: `mountedDataFactory-content.json` (NOT `definition.json`).
- **Create is LRO**: Returns 202, requires polling.
- **getDefinition is LRO**: Returns `mountedDataFactory-content.json` + `.platform`.
- **Endpoint pattern**: `/workspaces/{ws}/mountedDataFactories/{id}`.
- **Response includes `attributes: []`**: Same as other newer item types.

## Cosmos DB Database API Behaviors Discovered
- **Creates without external connection**: Unlike Snowflake Database, Cosmos DB Database items can be created as empty shells (no Azure Cosmos DB account required upfront).
- **Definition file**: `definition.json` (standard path).
- **Definition schema**: `https://developer.microsoft.com/json-schemas/fabric/item/CosmosDB/definition/CosmosDB/2.0.0/schema.json` (note: schema path uses `CosmosDB/CosmosDB`).
- **Definition structure**: `{"$schema":"...","containers":[]}`. The `containers` array defines mirrored Cosmos DB containers.
- **Create is LRO**: Returns 202, requires polling.
- **getDefinition is LRO**: Returns `definition.json` + `.platform`.
- **Endpoint pattern**: `/workspaces/{ws}/cosmosDbDatabases/{id}`.
- **Response includes `attributes` field**: Item responses include `"attributes": []`.

### Cosmos DB data-plane (NoSQL REST) — live-validated
Fabric's Cosmos DB uses the **same engine as Azure Cosmos DB for NoSQL**, so fabio speaks the documented NoSQL REST data-plane directly (transport: `src/commands/cosmos_db_database/data_plane.rs`). All of the following were validated live against the tenant (Aug 2026):
- **Endpoint discovery**: `GET /workspaces/{ws}/cosmosDbDatabases/{id}` returns `properties.serverFqdn` (e.g. `https://<id>.z64.sql.cosmos.fabric.microsoft.com`) and `properties.databaseName`. The Cosmos **database name = the Fabric item display name**. `serverFqdn` ends in `.fabric.microsoft.com` so it passes `validate_trusted_url` with no trust-list change. A `--endpoint` override is available as a fallback.
- **Auth scope**: `https://cosmos.azure.com/.default` (new scope `COSMOS_SCOPE`; `FABIO_COSMOS_SCOPE` override, `FABIO_COSMOS_ACCESS_TOKEN` static-token env). Entra-ID only.
- **AAD authorization header (no HMAC signing)**: the Cosmos REST `authorization` header for an AAD token is `type=aad&ver=1.0&sig=<jwt>`, **URL-encoded whole** (`%3D`/`%26` for `=`/`&`). This avoids the master-key HMAC-SHA256 signing entirely. Requires `x-ms-date` (RFC1123 GMT) and `x-ms-version` (fabio pins `2018-12-31`).
- **Autoscale-only throughput**: creating a container with a manual `offerThroughput` (or no throughput) fails `400 BadRequest "Offer Type is restricted to Autoscale for your account."`. A container MUST be created with the autoscale header `x-ms-cosmos-offer-autopilot-settings: {"maxThroughput":N}` (autoscale minimum is 1000 RU/s — fabio's `--autoscale-max` default). `create-container` body: `POST /dbs/{db}/colls` `{"id","partitionKey":{"paths":["/pk"],"kind":"Hash","version":2}}` + the autopilot header.
- **List containers**: `GET /dbs/{db}/colls` → `{"DocumentCollections":[...],"_count":N}`.
- **Query**: `POST /dbs/{db}/colls/{coll}/docs` with `Content-Type: application/query+json`, `x-ms-documentdb-isquery: true`, body `{"query","parameters":[{"name":"@p","value":...}]}` → `{"Documents":[...],"_count":N}`. **Cross-partition must be explicitly enabled** (`x-ms-documentdb-query-enablecrosspartition: true`) or the query fails `400 "Cross partition query is required but disabled"` — fabio enables it automatically whenever no `--partition-key` is given; a `--partition-key` scopes via `x-ms-documentdb-partitionkey: [<jsonvalue>]`. RU cost is in the `x-ms-request-charge` response header; page continuation is in `x-ms-continuation`.
- **Upsert document**: `POST /dbs/{db}/colls/{coll}/docs` with `x-ms-documentdb-is-upsert: true` + `x-ms-documentdb-partitionkey: [<jsonvalue>]`. The partition-key header value is a JSON array whose element must be the raw JSON value (string quoted, number bare) — fabio derives it from the container's `partitionKey.paths[0]` during `import`. There is NO native bulk REST endpoint; `import` does bounded parallel upserts (`parallel::execute_parallel` + `BatchSummary`), so it is idempotent and retry-safe.
- **Partition-key value typing**: numeric/boolean keys must NOT be quoted in the header (`[42]`, not `["42"]`); a leading-zero id like `"00123"` stays a string. fabio's `cli_partition_value` only treats bare number/bool/null as typed.
- **Single-document point ops need the partition key**: `get-document` (`GET .../docs/{id}`) and `delete-document` (`DELETE .../docs/{id}`) both require `x-ms-documentdb-partitionkey: [<value>]` — Cosmos has no cross-partition point read/delete. fabio surfaces this as a required `--partition-key`. `create-document` derives the key from the document via the container's partition-key path (like `import`) unless `--partition-key` is given.
- **Export strips system metadata**: a `SELECT * FROM c` returns each document with Cosmos server-generated fields `_rid`, `_self`, `_etag`, `_attachments`, `_ts`. `export` removes them so the JSONL is clean, re-importable user data (`export --output-file x.jsonl` → `import --source x.jsonl` roundtrips cleanly, live-verified). Without `--output-file`, export streams raw JSONL to stdout (no envelope) for piping.

## Snowflake Database API Behaviors Discovered
- **Create requires connection payload**: Unlike Cosmos DB, creating a Snowflake Database with just `displayName` returns "Invalid payload." A connection reference (Snowflake account credentials/connection ID) is required in the creation request.
- **Endpoint pattern**: `/workspaces/{ws}/snowflakeDatabases/{id}`.
- **Create is LRO**: Returns 202, requires polling (when payload is valid).
- **getDefinition is LRO**: Returns definition + `.platform`.

## SQL Endpoint API Behaviors Discovered
- **Read-only companion item**: SQL Endpoints are auto-created as companion items alongside Lakehouses (one per lakehouse). They cannot be created or deleted independently.
- **No getDefinition/updateDefinition**: SQL Endpoints do not support definition operations.
- **Available commands**: list, show, connection-string, query, refresh-metadata, get-audit-settings, update-audit-settings, set-audit-actions.
- **Query uses TDS via shared utilities**: `sql-endpoint query` fetches the connection string from `GET /workspaces/{ws}/sqlEndpoints/{id}/connectionString`, resolves the display name as the initial catalog, then delegates to `execute_and_render_sql()`. Supports `--sql` (inline text), `@file` path, or stdin piping.
- **Connection string format**: Returns the DW-style endpoint hostname (e.g., `*.datawarehouse.fabric.microsoft.com`).
- **refresh-metadata supports selective table sync**: The `POST /workspaces/{ws}/sqlEndpoints/{id}/refreshMetadata` LRO accepts optional `timeout`, `recreateTables`, and `tables` fields. `timeout` is a Duration object (`{"value":10,"timeUnit":"Minutes"}`), not an ISO-8601 string; timeUnit is PascalCase `Seconds|Minutes|Hours|Days`. `tables` is an array of `{"schema":"...","tableNames":["..."]}` groups with at most 25 total tables; omitting it or sending an empty array refreshes all tables. `recreateTables: true` scopes the sync-state reset to the selected tables when `tables` is present. Schema and table names are 1-128 characters; schema is required and cannot be a reserved system schema. Schema-enabled parent items resolve the supplied schema and return schema-qualified `tableName` values; non-schema-enabled items resolve under the default schema, and non-default schema selections report `DeltaTableNotFound`.
- **refresh-metadata returns table sync status**: The LRO returns `{"value":[{tableName, status, startDateTime, endDateTime, lastSuccessfulSyncDateTime, error?}]}` — a per-table sync-result list. `status` is `Success` (synced this run), `NotRun` (already up to date), or `Failure`; failures can include `error.errorCode` and `error.message`. `sql-endpoint refresh-metadata` renders the `value` array as a proper list (`{data:[…], count}` + table view) so agents can filter (e.g. `--query "[?status!='Success']"`). Live-verified: a freshly loaded table shows `Success` on the first refresh and `NotRun` on an immediate second refresh.
- **Audit settings structure**: `{"state":"Disabled|Enabled","retentionDays":N,"auditActionsAndGroups":["GROUP1","GROUP2",...]}`.
- **Default audit groups**: `SUCCESSFUL_DATABASE_AUTHENTICATION_GROUP`, `FAILED_DATABASE_AUTHENTICATION_GROUP`, `BATCH_COMPLETED_GROUP`.
- **Endpoint pattern**: `/workspaces/{ws}/sqlEndpoints/{id}`.
- **Query insights views available**: SQL Endpoints expose the same `queryinsights.*` schema views as warehouses (`frequently_run_queries`, `long_running_queries`, `exec_requests_history`). The `sys.dm_exec_requests` DMV is also available for running query monitoring. Verified live — all views return data successfully.
- **No queries-kill**: SQL Endpoints are read-only views, so `KILL <session_id>` is not appropriate (and would not work for user sessions).

## Apache Airflow Job API Behaviors Discovered
- **Definition format**: Main definition file is `apacheairflowjob-content.json` with a companion `dags/requirements.txt`.
- **Definition structure**: `{"properties":{"type":"Airflow","typeProperties":{"airflowProperties":{...},"computeProperties":{...}}}}`. Airflow properties include `airflowVersion`, `pythonVersion`, `enableAADIntegration`, `enableTriggerers`, `airflowConfigurationOverrides`, `airflowEnvironmentVariables`, `airflowRequirements`. Compute properties include `computePool`, `computeSize`, `enableAutoscale`, `enableAvailabilityZones`, `extraNodes`, `poolId`, `poolName`.
- **Environment lifecycle**: `start-environment` and `stop-environment` control the Airflow runtime. Environment has states: `Initial`, `Starting`, `Started`, `Stopping`, `Stopped`. Can only start from `Initial`/`Stopped` states.
- **File operations use `?beta=true`**: All file CRUD endpoints (`list-files`, `get-file`, `upload-file`, `delete-file`) require `?beta=true` query parameter.
- **File upload requires `text/plain` content type**: `PUT /workspaces/{ws}/apacheAirflowJobs/{id}/files/{path}?beta=true` with `Content-Type: text/plain` body. JSON content-type is rejected with "Please set the 'Content-Type' header to either 'text/plain' or 'application/octet-stream'".
- **File download returns raw text (not JSON)**: `GET /files/{path}?beta=true` returns the raw file content as text/plain. Must use `get_text()` instead of `get()` (which expects JSON parsing).
- **deploy-requirements requires `text/plain` content type**: `POST .../environment/deployRequirements?beta=true` with raw requirements text body (not JSON). Same content-type requirement as file upload.
- **deploy-requirements requires running environment**: Returns error if environment is in `Stopping`/`Stopped` state.
- **list-files returns directory structure**: `{"value":[{"filePath":"dags/","sizeInBytes":null},{"filePath":"plugins/","sizeInBytes":null}]}`. Directories have null `sizeInBytes`.
- **get-compute returns pool template details**: Includes `poolTemplateId`, `poolTemplateName`, `nodeSize`, `computeScalability.minNodeCount/maxNodeCount`, `apacheAirflowJobVersion`, `apacheAirflowJobVersionDetails.apacheAirflowVersion/pythonVersion`, `availabilityZones`, `shutdownPolicy`.
- **update-compute endpoint**: `POST /workspaces/{ws}/apacheAirflowJobs/{id}/environment/updateCompute?beta=true` with body `{"poolTemplateId": "<uuid>"}`. LRO (202 with `Retry-After: 30`). Updates which pool template is assigned to the environment. Requires `Contributor` role.
- **Pool templates available**: `StarterPool` (ID: `00000000-...-000000000000`, Auto Pausing) and `Starter Pool (Always On)` (ID: `...000000000001`). Both are Small size, 5 nodes, Airflow 2.10.5, Python 3.12.
- **get-workspace-settings**: Returns `{"defaultPoolTemplateId":"00000000-..."}`.
- **Shutdown policies**: `OneHourInactivity` (auto pausing) and `AlwaysOn`.
- **Availability zones**: `"Enabled"` or `"Disabled"` string values.
- **get-settings returns generic error**: `"An error occured"` (API-side bug/limitation, spelling is theirs).
- **get-environment response**: `{"status":"Started|Stopped|Starting|Stopping","airflowWebUrl":null}`. The `airflowWebUrl` may only populate once environment is fully started.
- **Create is LRO**: Returns 202, requires polling.
- **getDefinition is LRO**: Returns 202, requires polling.
- **Response includes `attributes: []`**: Item responses include empty attributes array.
- **Endpoint pattern**: `/workspaces/{ws}/apacheAirflowJobs/{id}`.

## App Backend API Behaviors Discovered
- **Preview item type**: App Backend is available as a dedicated workspace-scoped item type via `/appBackends` endpoints.
- **Available commands**: list, show, create, update, delete.
- **Create is LRO**: `POST /workspaces/{ws}/appBackends` returns asynchronous operation semantics and is polled by the CLI.
- **Update input guard**: Update requires at least one of `--name` or `--description`; otherwise returns `INVALID_INPUT` with a corrective hint.
- **Hard delete support**: Delete supports `--hard-delete`, which appends `?hardDelete=true` and bypasses recycle bin behavior.
- **Agent-context coverage**: `fabio context agent` now includes a full `app-backend` schema (mutability, async create, and `--hard-delete` bool flag metadata).
- **Endpoint patterns**: `/workspaces/{ws}/appBackends` and `/workspaces/{ws}/appBackends/{id}`.

## Azure Databricks Storage API Behaviors Discovered
- **Item type**: `AzureDatabricksStorage` (Fabric integration with Azure Databricks for storage management).
- **Endpoint pattern**: `/workspaces/{ws}/azureDatabricksStorages/{id}`.
- **Definition format**: `AzureDatabricksStorageV1`. Definition file path is `definition.json` (NOT `AzureDatabricksStorage.json` — the API spec examples explicitly use `definition.json`).
- **Create is LRO**: Returns 202, requires polling. Supports optional `definition`, `folderId`, `sensitivityLabelSettings` in request body.
- **getDefinition is LRO**: Returns 202 or 200. Response includes `definition.json` + `.platform` parts.
- **updateDefinition is LRO**: Supports `?updateMetadata=true` query parameter. Body: `{"definition":{"format":"AzureDatabricksStorageV1","parts":[{"path":"definition.json","payload":"<base64>","payloadType":"InlineBase64"}]}}`.
- **Delete returns 200**: Not LRO. Supports `?hardDelete=true`.
- **Feature availability is workspace-specific**: The feature may be enabled on some workspaces but not others within the same tenant. `FeatureNotAvailable` (403) is returned on workspaces where the feature is not active.
- **Registered in DEPLOY_ORDER**: Position after `MirroredAzureDatabricksCatalog`, before `Lakehouse` (position 6 in storage tier).
- **OneLake external location for Unity Catalog — the item is a shell; the value is its OneLake path (`external-location` helper)**: The June-2026 "Azure Databricks can store Unity Catalog managed tables directly in OneLake" (Beta) feature uses this item as the Fabric-side storage anchor. The item's create body is just `{displayName, description?, folderId?, definition?, sensitivityLabelSettings?}` (the `definition.json` part is an empty `{}`) and the Get response is bare metadata (`{id, displayName, description, type, workspaceId}`) — **it carries NO OneLake path**. But Azure Databricks REQUIRES the exact **ID-based ABFSS** path `abfss://<WorkspaceID>@onelake.dfs.fabric.microsoft.com/<DatabricksStorageID>/Files/` for its UC external-location URL: name-based paths are **rejected at creation time**, and the `/Files/` suffix is **mandatory** (the docs' troubleshooting explicitly flags a missing `/Files` folder). So fabio adds `azure-databricks-storage external-location --workspace <ws> --id <id>` (read-only) which validates the item type then constructs+prints that path plus the setup prerequisites. **Live-validated against real Azure Databricks**: the fabio path was accepted by Databricks as a valid OneLake path — creating the UC external location returned `Cannot create … because the path URL belongs to Fabric OneLake` (Databricks correctly identified the path; the create is then gated by the Databricks workspace's Beta OneLake-external-location support, which needs DBR 18.1+ or serverless — a Databricks-side prerequisite). Setup gotchas confirmed live: (a) the Access-Connector Managed Identity needs an Azure **Reader** role on itself AND the caller creating the UC storage credential needs **Contributor** on the access connector; (b) the MI needs an Admin/Member/Contributor **Fabric workspace role** (`workspace add-role-assignment --principal-type ServicePrincipal`); (c) the tenant setting `AllowOneLakeUDK` ("Authenticate with OneLake user-delegated SAS tokens") must be enabled (delegated to workspace) plus `ArtifactDatabricksStoragePreview`. **Any principal with a non-Viewer role in the workspace can read/write/delete the storage item's data** (a documented security caveat — use a dedicated, restricted workspace for these items). The reverse "Publish to Fabric" direction creates a `MirroredAzureDatabricksCatalog` (covered by that group).
- **Response fields**: Standard item fields (`id`, `displayName`, `description`, `type`, `workspaceId`). No `properties` or `attributes` observed.

## Gateway API Behaviors Discovered
- **Tenant-level scope**: `GET /gateways` (no workspace prefix). Individual: `GET /gateways/{id}`.
- **Create requires VNet infrastructure**: `POST /gateways` needs capacity ID, VNet subscription/resource group/name/subnet. Subnet must be delegated to `Microsoft.PowerPlatform/vnetaccesslinks`. The `Microsoft.PowerPlatform` resource provider must be registered on the Azure subscription.
- **Gateway type**: `VirtualNetwork` and `StreamingVirtualNetwork` types are supported via REST API (`fabio gateway create` / `fabio gateway create-streaming`, respectively). On-premises gateways are managed by the gateway application installer.
- **`StreamingVirtualNetworkGateway` type (new)**: `POST /gateways` with `"type": "StreamingVirtualNetwork"` only requires `displayName` and `virtualNetworkAzureResource` — no `capacityId`, `inactivityMinutesBeforeSleep`, or `numberOfMemberGateways` (unlike the regular `VirtualNetwork` type). Update (`UpdateStreamingVirtualNetworkGatewayRequest`) only supports the base `displayName`/`type` fields — no other mutable properties. `fabio gateway create-streaming` implements the create path; `fabio gateway update` (shared with all gateway types) covers the update path.
- **`virtualNetworkAzureResource` uses component fields**: The API expects separate `subscriptionId`, `resourceGroupName`, `virtualNetworkName`, `subnetName` fields — NOT a full ARM resource ID.
- **`inactivityMinutesBeforeSleep` is required**: Must be one of: 30, 60, 90, 120, 150, 240, 360, 480, 720, 1440. Default in CLI: 120. Not applicable to `StreamingVirtualNetwork` gateways.
- **`numberOfMemberGateways` is required**: Must be between 1 and 11. Default in CLI: 1. Not applicable to `StreamingVirtualNetwork` gateways.
- **Creation is slow**: Gateway creation takes 60-90 seconds to return. No LRO pattern (returns 201 directly, but response is delayed).
- **Update requires `type` field**: `PATCH /gateways/{id}` body MUST include `"type": "VirtualNetwork"` (or `"OnPremises"`/`"StreamingVirtualNetwork"` for other gateway types). Without it, returns "The request has an invalid input". The CLI auto-fetches the current type via GET before PATCH.
- **VNet gateways have no "members" endpoint**: `GET /gateways/{id}/members` returns NOT_FOUND for VNet gateways. Members are an on-premises gateway concept.
- **Role assignment uses nested principal object**: `POST /gateways/{id}/roleAssignments` body format: `{"principal": {"id": "<uuid>", "type": "User|Group|ServicePrincipal"}, "role": "Admin|ConnectionCreator|ConnectionCreatorWithResharing"}`. Flat `principalId`/`principalType` format is rejected.
- **Cannot demote last Admin**: Attempting to update the sole Admin's role to a lower level returns `DMTS_CannotDeleteLastGatewayPrincipalError`.
- **Duplicate role assignment returns CONFLICT**: Adding a role for a principal that already has one returns 409 with "Gateway role assignemnt already exists" (note: API has typo "assignemnt").
- **Non-existent principal returns 500**: Adding a role for a UUID that doesn't resolve to a real Entra ID principal returns "An unexpected error occurred" (internal server error, not a clean validation error).
- **Delete is immediate**: `DELETE /gateways/{id}` returns immediately. However, the Azure VNet's `serviceAssociationLinks/PowerPlatformSAL` persists for several minutes after deletion, blocking VNet/subnet removal until Power Platform cleans up.
- **Available commands**: list, show, create, create-streaming, update, delete, list-members, update-member, delete-member, list-role-assignments, add-role-assignment, show-role-assignment, update-role-assignment, delete-role-assignment.
- **Roles enum**: `Admin`, `ConnectionCreator`, `ConnectionCreatorWithResharing` (hierarchical, Admin is highest).
- **Load balancing settings**: `Failover` (default), `DistributeEvenly`. Only applicable to on-premises gateways with multiple members.

## Mirrored Catalog API Behaviors Discovered
- **Requires tenant-level feature flag (NOT capacity SKU)**: Creating mirrored catalogs returns `FeatureNotAvailable` (HTTP 403) even on F64 capacity. The error `"The feature is not available"` is controlled by a tenant admin setting (likely "Mirrored Catalog" or "Unity Catalog mirroring"), not capacity size. Both the type-specific endpoint (`POST /mirroredCatalogs`) and generic items endpoint (`POST /items` with `type: MirroredCatalog`) fail identically. The `?beta=true` query param does not help.
- **List works without the feature flag**: `GET /workspaces/{ws}/mirroredCatalogs` and `GET /workspaces/{ws}/items?type=MirroredCatalog` both return empty results successfully (HTTP 200). Only mutations (create) are blocked.
- **Definition file**: `mirroring.json` (same as Mirrored Database).
- **Endpoint pattern**: `/workspaces/{ws}/mirroredCatalogs/{id}`.
- **Additional endpoints (untestable)**: `refreshCatalogMetadata?beta=true` (POST, LRO), `mirroringStatus?beta=true` (GET), `tablesMirroringStatus?beta=true` (GET). Workspace-level: `catalogmirroring/scopes?beta=true` (GET), `catalogmirroring/tables?beta=true` (GET).
- **`list-scopes`/`list-tables` require a `connectionId` query param — the commands were broken (found & fixed live)**: `GET /workspaces/{ws}/catalogmirroring/scopes` and `.../tables` REQUIRE `?connectionId=<id>` (the catalog mirroring source connection) in addition to `?beta=true` (`scopes` also takes optional `?parent`/`?recursive`; `tables` takes optional `?scope`). fabio sent only `?beta=true`, so both failed with `InvalidInput: The request has an invalid input`. Fixed: both gained a required `--connection-id` (+ `--parent`/`--recursive` for scopes, `--scope` for tables). Live-verified the shape: WITHOUT `connectionId` → generic `InvalidInput`; WITH it (a probe id) → `InvalidInput: The connection '<id>' was not found or is not accessible` (a SEMANTIC response — the param is accepted and the connection resolver runs). Pure `build_scopes_url`/`build_tables_url` are unit-tested. A full happy path needs a real catalog-mirroring connection.
- **Cannot test without admin enabling feature**: All mutation commands (create/update/delete/update-definition) and item-specific read commands (show/get-definition/mirroring-status) require an existing item, which cannot be created without the tenant setting.
- **Distinct from MirroredAzureDatabricksCatalog**: `MirroredCatalog` is a separate, newer item type. `MirroredAzureDatabricksCatalog` creates successfully on F2 capacity without any Databricks account. `MirroredCatalog` (and `MirroredWarehouse`) are blocked by the same tenant feature flag — these are likely for generic/Snowflake catalog mirroring.
- **MirroredWarehouse has same blocker**: `POST /workspaces/{ws}/items` with `type: MirroredWarehouse` also returns `FeatureNotAvailable` (403). Same tenant setting controls both.

## Mirrored Google Lakehouse Runtime Catalog API Behaviors Discovered
- **New preview item type (Aug 2026)**: `MirroredGoogleLakehouseRuntimeCatalog` mirrors a Google Cloud "Lakehouse runtime catalog" (Google BigLake managed Apache Iceberg V2 tables — V1 unsupported) into OneLake. Only the catalog structure is mirrored (no data movement); the underlying Iceberg data stays in Google Cloud Storage and is read via auto-created shortcuts. Read-only in Fabric, queried via an auto-provisioned SQL analytics endpoint. Docs: `learn.microsoft.com/fabric/mirroring/catalog-mirroring/google-lakehouse-runtime[-tutorial|-limitations]`.
- **Item type string is `MirroredGoogleLakehouseRuntimeCatalog`** (authoritative — appears in the docs and in the Workload Identity Federation OIDC audience `https://analysis.windows.net/powerbi/connector/MirroredGoogleLakehouseRuntimeCatalog`).
- **Endpoint pattern (predicted, Fabric convention)**: `/workspaces/{ws}/mirroredGoogleLakehouseRuntimeCatalogs/{id}` + `getDefinition`/`updateDefinition`, `refreshCatalogMetadata?beta=true` (POST), `mirroringStatus?beta=true` (GET), `tablesMirroringStatus?beta=true` (GET). Workspace-level scope/table discovery reuses the shared `catalogmirroring/scopes|tables?beta=true&connectionId=<id>` endpoints (same as `mirrored-catalog`).
- **Definition file**: `mirroring.json` (same as Mirrored Database / Mirrored Catalog).
- **Tenant setting**: gated by `ArtifactMirroredCatalogPreview` ("Enable new mirrored catalog items (preview)") per the tutorial prerequisites — the SAME setting as `mirrored-catalog`. Verified enabled in the fabio test tenant.
- **Auth is Google Cloud Workload Identity Federation, NOT a service-account key**: Fabric presents a Microsoft Entra OIDC token to Google Cloud. Google-side config: a Workload Identity Pool + OIDC provider with Issuer `https://sts.windows.net/{TENANT_ID}/`, audience `https://analysis.windows.net/powerbi/connector/MirroredGoogleLakehouseRuntimeCatalog`, attribute mapping `google.subject = assertion.oid`; grant the federated principal `roles/biglake.viewer` + `roles/serviceusage.serviceUsageConsumer` (+ storage read via credential vending or end-user creds). Connection values: URL `https://biglake.googleapis.com/iceberg/v1/restcatalog`, Warehouse `bl://projects/{PROJECT_ID}/catalogs/{CATALOG_ID}` (multi-bucket) or `gs://{BUCKET}` (single-bucket), plus project number / pool ID / provider ID.
- **REST surface NOT yet rolled out to the fabio test tenant/region (verified live, Aug 2026)**: `GET /workspaces/{ws}/mirroredGoogleLakehouseRuntimeCatalogs` returns `NOT_FOUND` (unlike `mirroredCatalogs`/`mirroredAzureDatabricksCatalogs`, which return an empty `{value:[]}`), and `POST /workspaces/{ws}/items` with `type: MirroredGoogleLakehouseRuntimeCatalog` returns `InvalidItemType: Requested item type 'MirroredGoogleLakehouseRuntimeCatalog' is invalid` — even with `ArtifactMirroredCatalogPreview` enabled. So the typed CRUD endpoint isn't deployed here yet. fabio's command group is wired on the standard mirrored-catalog pattern (deterministic endpoint naming); dry-run + clap validation + the structured NOT_FOUND are validated live, but the typed happy path awaits Microsoft's API rollout. Re-run the live E2E once `list` returns `{value:[]}` instead of `NOT_FOUND`, and re-verify the `ArtifactMirroredCatalogPreview` gating (toggle off → expect a feature-disabled 403 on the REST path, then re-enable) per the Tenant-Feature Gates rule.
- **The CONNECTION type is rolled out AHEAD of the ITEM type (verified live, Aug 2026)**: `connection list-supported-types` DOES return a `MirroredGoogleLakehouseRuntimeCatalog` connection type in the fabio test tenant, even though the item type is still `InvalidItemType`. Its single creation method `MirroredGoogleLakehouseRuntimeCatalog.Contents` requires 5 Text params — `warehouse`, `billingProject`, `projectNumber`, `poolId`, `providerId` (exactly the tutorial's connection values: warehouse `bl://…`/`gs://…`, GCP billing project ID, numeric project number, Workload Identity Pool ID, OIDC provider ID) — with `supportedCredentialTypes: [OAuth2]`, `supportedConnectionEncryptionTypes: [NotEncrypted]`, `supportsSkipTestConnection: false`. fabio's `connection create --connection-type MirroredGoogleLakehouseRuntimeCatalog --creation-method MirroredGoogleLakehouseRuntimeCatalog.Contents --parameters '{…5 params…}' --credential-type OAuth2` builds a correctly-shaped body (verified via `-v`: `connectionDetails.type/creationMethod/parameters` all correct, `connectionEncryption: NotEncrypted`). A live create returns generic `InvalidInput` because the OAuth2 credential is the Microsoft-Entra→Google-WIF federated token, which is minted by an INTERACTIVE consent flow (browser) — it can't be supplied non-interactively without a real Google Cloud Workload Identity Pool/provider that trusts our tenant. `supportsSkipTestConnection: false` means the API always test-connects, so a dummy connection can't be created regardless.
- **Can the feature be enabled / e2e-tested in the fabio tenant? NO (verified live, Aug 2026)**: (1) There is NOTHING left to toggle — the documented gate `ArtifactMirroredCatalogPreview` is already ON; the only other Google-named settings are `GoogleBigQuerySSO` (a BigQuery-connection SSO toggle, unrelated) and `OneLakeCatalogSubItemDiscovery` (search). (2) The blocker is a REGION/RING rollout gap, not a setting: the item type is unregistered in the tenant's Fabric backend (`InvalidItemType`) across all our capacities (West Europe / Sweden Central / Central US), so the mirrored item cannot be created via REST or portal. (3) A real end-to-end ALSO needs external Google Cloud infrastructure we don't have — a GCP project with billing + the BigLake API, a Lakehouse runtime catalog with Apache Iceberg V2 tables, and a Workload Identity Pool + OIDC provider configured to trust our Entra tenant — plus the interactive OAuth2 consent. Conclusion: a happy-path e2e is impossible until BOTH the item type rolls out to our region AND a GCP BigLake source is provisioned. The offline/validation e2e suite (dry-run, destructive signal, clap validation, tolerant list-or-NOT_FOUND) passes live today; the item-type happy-path test stays `#[ignore]` pending rollout.



## Mirrored Databricks Catalog API Behaviors Discovered
- **A freshly created mirror never syncs until `autoSync` is Enabled — `update --auto-sync` is the missing activator (gap fixed, live-validated)**: After `create` with a valid creationPayload, the mirror sits at `autoSync: Disabled` / `mirrorStatus: NotMirrored` / `syncDetails.lastSyncDateTime: null` and NEVER replicates. The `creationPayload` has NO `autoSync` field (confirmed in the swagger — only `catalogName`/`databricksWorkspaceConnectionId`/`mirroringMode`/`storageConnectionId`), so activation is impossible at create time. The activator is the `MirroredAzureDatabricksCatalogUpdatePayload` (`{autoSync, mirroringMode, storageConnectionId}`) sent via `PATCH /workspaces/{ws}/mirroredAzureDatabricksCatalogs/{id}` under a `properties` object. fabio's `update` previously only handled name/description; added `--auto-sync Enabled|Disabled [--mirroring-mode] [--storage-connection-id]`, nested under `properties`. **The PATCH REQUIRES a top-level `displayName` whenever `properties` is present** — a properties-only body is rejected with `UnknownError: Invalid Display Name: ''`, so `update` GETs the current display name and includes it when `--name` is not supplied. Live-verified: `update --auto-sync Enabled` flipped the mirror to `mirrorStatus: Mirrored` / `lastSync: <ts>` / `errorInfo: None` and the Databricks schema replicated to OneLake (`Tables/default/` appeared). Pure `build_update_body` (nests `autoSync`/`mirroringMode`/`storageConnectionId` under `properties`, keeps `displayName`) is unit-tested; offline dry-run e2e + live-validated.
- **`warehouse query` now resolves a mirror's read-only SQL endpoint**: A `MirroredAzureDatabricksCatalog` exposes a SQL analytics endpoint at `properties.sqlEndpointProperties.connectionString` (same shape as a lakehouse). `warehouse/get_connection_string` only tried warehouse/lakehouse/warehouseSnapshot, so `warehouse query --id <mirror>` failed with `Could not determine SQL connection string`. Added the mirror fallback (GET `/mirroredAzureDatabricksCatalogs/{id}` → `sqlEndpointProperties.connectionString`), same pattern as the earlier WarehouseSnapshot fix. Live-verified: system tables + `INFORMATION_SCHEMA.TABLES` are queryable through the mirror endpoint.
- **A Databricks MANAGED table in Databricks-managed storage is NOT queryable via the mirror SQL endpoint — deletion vectors are a red herring (Databricks-Fabric interop limitation, NOT a fabio bug)**: The SQL-endpoint metadata sync for a mirrored table (`sql-endpoint refresh-metadata` → per-table `Failure`) returns a storage `BadRequest 400` (`x-ms-remote-data-destination-type`). It was FIRST hypothesized to be deletion vectors (the table shipped with the modern defaults `delta.enableDeletionVectors=true` + `minReaderVersion=3`). **Live-disproven end-to-end**: recreating the table with `TBLPROPERTIES ('delta.enableDeletionVectors' = false)` → `minReaderVersion=1` DID make the mirror re-sync cleanly (`mirror show`: `mirrorStatus: Mirrored`, a fresh `lastSyncDateTime`, `errorInfo: None`) — proving the DV fix works at the MIRROR level — yet `sql-endpoint refresh-metadata` STILL returns the same `BadRequest`. The REAL gate is the table's STORAGE: `DESCRIBE EXTENDED` shows `Type: MANAGED`, `Location: abfss://unity-catalog-storage@<dbstorage>.dfs.core.windows.net/…` (the Databricks-managed metastore storage account, in the `databricks-mrg-*` managed resource group). Fabric's SQL endpoint reads the mirrored table via a OneLake shortcut to that ADLS and has no credentials for it, and you cannot grant them (the managed RG has an Azure deny-assignment). So DV=false is NECESSARY (for the mirror re-sync) but NOT SUFFICIENT (for the SQL-endpoint read). To make a Databricks table queryable through the mirror it must NOT be a MANAGED table in Databricks-managed storage: (a) an **EXTERNAL table in a customer-controlled ADLS** + a Fabric ADLS connection set via `mirrored-databricks-catalog update --storage-connection-id`, or (b) a table STORED IN OneLake via the "Azure Databricks Storage" external-location flow (read natively, no credential vending). The fabio surface (`update --auto-sync` activation + `warehouse query` endpoint resolution) is complete; the remaining constraint is the platform's. NOTE the mirror re-replicates a recreated table on the autoSync interval (not instantly) — `lastSyncDateTime` must advance past the recreation first.
- **`mirrored-databricks-catalog update --storage-connection-id` is IGNORED by the per-table `DatabricksCatalog` shortcut — workaround (a) does NOT resolve the SQL-endpoint read (live-disproven end-to-end)**: Pursued the "EXTERNAL table in customer-controlled ADLS + `--storage-connection-id`" workaround fully and live: created an ADLS Gen2 account, granted the Databricks Access-Connector MI `Storage Blob Data Contributor`, created a Databricks external location on it, recreated `sales` as an EXTERNAL Delta table there (DV off), created a Fabric `AzureDataLakeStorage` ServicePrincipal connection (the mirror REJECTS a `Key`-credential storage connection: "Storage CredentialType 'Key' is not supported. Supported: OAuth2, ServicePrincipal, WorkspaceIdentity"), granted the SP `Storage Blob Data Reader` (verified the SP can read the ADLS directly), and set it as the mirror's `storageConnectionId` (confirmed on `show`). The mirror re-synced and the OneLake shortcut re-pointed to the customer ADLS (`abfss://ext@<sa>.dfs.core.windows.net/ext/sales…`). **But the SQL endpoint STILL returns the same `BadRequest 400` (`x-ms-remote-data-destination-type`)** — because the per-table shortcut is of type `DatabricksCatalog` and ALWAYS carries `connectionId = <the Databricks PAT connection>`, NOT the `storageConnectionId`. Even a FRESHLY-created shortcut (a brand-new external table created AFTER the storageConnectionId was set) still referenced the Databricks connection. So Fabric reads a mirrored Databricks table exclusively via **Databricks credential vending through the PAT connection**, and the `storageConnectionId` is not applied to `DatabricksCatalog` shortcuts — the credential-vending read fails with `BadRequest` in this setup regardless. Net: BOTH documented workarounds are blocked here — (a) storageConnectionId is ignored + PAT credential-vending fails, (b) OneLake external location needs the Databricks Beta (DBR 18.1+/serverless). This is a Databricks-Fabric platform limitation, NOT a fabio gap: every fabio command (create, `update --auto-sync`, `update --storage-connection-id`, `warehouse query` endpoint resolution, `sql-endpoint refresh-metadata`) works correctly and faithfully surfaces the platform error.
- **`create` couldn't actually mirror — no `creationPayload` flags (gap fixed, validated against a REAL Databricks workspace)**: `mirrored-databricks-catalog create` only sent `{displayName}`, so it created an EMPTY SHELL — `MirroredAzureDatabricksCatalogCreationPayload` requires `catalogName` + `databricksWorkspaceConnectionId` + `mirroringMode` (`Full`/`Partial`) to actually mirror a Unity Catalog, and fabio had no flags for them (same class as the snowflake-database gap). Added `--databricks-connection-id` + `--catalog-name` + `--mirroring-mode` (required together via clap `requires`) + optional `--storage-connection-id`, building `body.creationPayload`. **Live-validated end-to-end against a freshly-deployed Azure Databricks Premium workspace**: deployed the workspace (ARM), minted a Databricks PAT, created a Fabric `AzureDatabricksWorkspace` connection (Key credential = PAT, `url` = `https://adb-….azuredatabricks.net`), created a Unity Catalog table (`fabio_dbx_77986.default.sales`) via the Databricks Statement Execution API, then: `discover-catalogs` → `fabio_dbx_77986` (MANAGED_CATALOG), `discover-schemas --catalog-name` → `default`, `discover-tables --schema-name default` → `sales` (all three confirm the `--connection-id` fix against real Databricks), and `create --databricks-connection-id <conn> --catalog-name fabio_dbx_77986 --mirroring-mode Full` → a REAL mirror (`show` → `catalogName:fabio_dbx_77986, mirroringMode:Full, syncDetails.status:Success`, SQL endpoint provisioned). `mirrorStatus` stays `NotMirrored` until `autoSync` is Enabled (see the activation note above). The `discover-*` responses are a `{value:[…]}` envelope (Databricks Unity Catalog shapes: `{name, fullName, catalogType, storageLocation}`).
- **`discover-catalogs`/`discover-schemas`/`discover-tables` require a `databricksWorkspaceConnectionId` query param — the commands were broken (found & fixed live)**: `GET /workspaces/{ws}/azureDatabricks/catalogs[/{cat}/schemas[/{schema}/tables]]` REQUIRE `?databricksWorkspaceConnectionId=<id>` (the Databricks workspace connection). fabio sent none, so all three failed. Fixed: each gained a required `--connection-id`. Live-verified the shape: WITH a probe id → `BadRequest: PowerBINotAuthorizedException` (the request reached the Databricks discovery backend — the param is accepted), vs the old no-param 400. A full happy path needs a real Databricks workspace connection.
- **Creates without external connection**: Unlike Snowflake Database, MirroredAzureDatabricksCatalog items can be created as empty shells (no Databricks account/workspace required upfront). The item is created successfully but cannot perform mirroring operations without a configured Databricks connection.
- **Naming constraint**: Item names cannot contain hyphens. Names like `test-mdc-e2e` return "Invalid Display Name ... contains invalid characters". Must use alphanumeric characters and underscores only (similar to Digital Twin Builder).
- **Create is LRO**: Returns 202, requires polling.
- **Definition file**: `mirroring.json`.
- **get-definition returns empty definition**: Newly created items have no meaningful content in `mirroring.json`.
- **discover-catalogs requires connection**: Returns "The request has an invalid input" without a configured Databricks connection.
- **refresh-metadata requires catalog configuration**: Returns "Catalog configuration for Artifact with ID ... not found" on items without a configured Databricks source.
- **Response includes `attributes: []`**: Same as other newer item types.
- **Endpoint pattern**: `/workspaces/{ws}/mirroredAzureDatabricksCatalogs/{id}`.

## Graph Model API Behaviors Discovered (Additional)
- **execute-query uses `--gql` flag (was `--query`, which was BROKEN)**: The GQL query string is passed as `fabio graph-model execute-query --workspace <WS> --id <ID> --gql "<GQL>"`. It was originally `--query`, which **clashed with fabio's global `--query` JMESPath projection flag** (`cli.rs`, `global = true`): clap fed the same string into BOTH the GQL body AND `cli.query`, so `render_object` applied the GQL text as a JMESPath expression to the response. Any real query (`MATCH (n) RETURN ...`) is an invalid JMESPath → the command returned `{"data":null}` with exit 0 — all results silently dropped, and GQL errors never surfaced. The bug was invisible in e2e because the only query test ran against an *unloaded* graph (HTTP 4xx path, before the JMESPath projection). Fixed by renaming the flag to `--gql` (matching `graphql-api query --gql`). Live-verified against a portal-loaded graph: `--gql "MATCH (n:DimStore) RETURN n.StoreName LIMIT 2"` now returns the tabular result set.
- **executeQuery returns HTTP 200 even on failure — check `status.code`**: The GQL Query API (`POST .../graphModels/{id}/executeQuery?preview=true`) always responds HTTP 200; the outcome is in the response `status.code` (ISO/IEC 39075 GQL status code). Prefixes `00`/`01`/`02`/`03` = success/warning/no-data/info; anything else (e.g. `42000` syntax error) is an error, with a human-readable `description` and a nested `cause` chain. Success bodies carry `result.{kind,columns,data}` (`kind: "TABLE"` or `"NOTHING"`). fabio now parses this (`gql_status_error`) and maps an error status to a non-zero-exit `API_ERROR` instead of reporting success. A raw `fabio rest call --method post --path .../executeQuery?preview=true` returns the whole envelope unparsed.
- **Graph must be loaded before queries**: `execute-query` on an unloaded graph returns `GraphIsNotLoaded` error.
- **get-queryable-graph-type**: Returns `null` when graph has no queryable type (not yet loaded). Requires `?preview=true`.
- **refresh-graph returns immediately**: `{"id":"...","status":"refresh_triggered"}`. The actual refresh runs asynchronously.
- **Refresh requires portal initialization**: As documented previously, REST-only graph models fail refresh with `VersionConfig does not exist`.
- **Jobs API reveals actual failure**: The `show` command shows `lastDataLoadingStatus.status: "NotStarted"` even when the job has already `Failed`. Must check the Jobs API directly (`GET /jobs/instances/{jobId}`) to see the real status with `failureReason`.

## Graph Query Set API Behaviors Discovered (Additional)
- **Definition is read-only**: `exportedDefinition.json` content (`ArtifactContents`, `dependencies`, `ConfigurationCategories`) is always empty arrays when retrieved via API. Query content is portal-managed only.

## Warehouse Snapshot API Behaviors Discovered
- **Create field is `parentWarehouseId`, NOT `warehouseId` (bug fix, verified live)**: The `creationPayload` field is `parentWarehouseId` (`WarehouseSnapshotCreationPayload` in the swagger). fabio was sending `{"creationPayload":{"warehouseId":"…"}}` — the wrong field — so EVERY `warehouse-snapshot create` failed with `NotGenericWarehouseArtifact: Artifact must be a generic warehouse.` (the command was completely broken; a stale note here wrongly documented `warehouseId`). Fixed to `parentWarehouseId`. Live-proven side-by-side: `{parentWarehouseId}` → creates the snapshot; `{warehouseId}` → `NotGenericWarehouseArtifact`.
- **`snapshotDateTime` = point-in-time (added)**: The `creationPayload` also accepts an optional `snapshotDateTime` (UTC `YYYY-MM-DDTHH:mm:ssZ`) to snapshot the warehouse AS OF a past time (the whole point of a snapshot — governed by the warehouse's time-travel retention window); omitted = current time. Exposed as `warehouse-snapshot create --snapshot-datetime`. The created snapshot's `show` reflects `parentWarehouseId` + `snapshotDateTime`.
- **Create response**: `201` returns the snapshot item `{id, type:"WarehouseSnapshot", displayName, …}`; a `202` async create can return an empty body, so fabio falls back to `{displayName, status:"created"}`.
- **Requires existing warehouse**: Cannot test without a warehouse item in the workspace.
- **Endpoint pattern**: `/workspaces/{ws}/warehouseSnapshots/{id}`.
- **Available commands**: list, show, create (`--warehouse-id` + optional `--snapshot-datetime`), update, delete.
- **A WarehouseSnapshot is T-SQL-queryable via `warehouse query` (gap fixed)**: A snapshot's `show` carries `properties.connectionString` (its OWN read-only SQL endpoint, same shape as a warehouse — e.g. `xxx.datawarehouse.fabric.microsoft.com`), so `fabio warehouse query --id <snapshotId> --sql …` should work. But `warehouse::get_connection_string` only tried `/warehouses/{id}` then `/lakehouses/{id}` and errored (`Could not determine SQL connection string`) for a WarehouseSnapshot id. Added a third fallback: `/workspaces/{ws}/warehouseSnapshots/{id}` → `properties.connectionString` (database name = the snapshot's `displayName`). Live-verified: a snapshot taken AFTER 3 rows returns all 3 rows with data, while the parent warehouse (now modified) and the snapshot diverge — proving both the query path AND point-in-time isolation. NOTE the snapshot's point-in-time is exact: a snapshot created with an explicit `--snapshot-datetime` captured the instant before recent writes were durable at that timestamp returned 0 rows (Fabric point-in-time semantics governed by the warehouse time-travel retention window, not a fabio issue); a "now" snapshot (omit `--snapshot-datetime`) sees the current committed state. Live e2e `warehouse_snapshot_is_tsql_queryable` (gated on `FABIO_TEST_WAREHOUSE_SNAPSHOT_ID`).

## Dashboard/Datamart/Paginated Report API Behaviors Discovered
- **Paginated reports can be created directly in a folder (Sep 2026 spec)**: create accepts optional `folderId` (UUID). Omit it or send null to create at the workspace root; the earlier limitation requiring root creation followed by an update no longer applies.
- **Read-only list items**: Dashboard has only `list` command. Datamart has only `list`.
- **Paginated Report now supports full CRUD + definitions**: As of spec commit 49e5f16, the Fabric REST API exposes `create`, `show` (GET), `delete`, `getDefinition` (POST LRO), and `updateDefinition` (POST LRO) endpoints for paginated reports in addition to the existing `list` and `update` (PATCH) commands.
- **Create is LRO**: `POST /workspaces/{ws}/paginatedReports` returns 202, requires polling. Body requires `displayName` and `definition` (with a `parts` array — and NO `format` field, see below).
- **Definition must NOT include a `format` field (CORRECTED — root cause of the earlier "server-side block")**: The definition object is `{"parts": [...]}` ONLY. Sending `definition.format: "PaginatedReportDefinition"` is rejected with `InvalidDefinitionFormat`. This mirrors the working `report create` body (which also omits `format`). Each part: `{"path": "<displayName>.rdl", "payload": "<base64>", "payloadType": "InlineBase64"}`. The RDL part path MUST equal `<displayName>.rdl`; any other path fails with `MissingDefinitionParts: Definition for '<displayName>.rdl' is missing`. A `.platform` part is optional (the portal includes one, but create/updateDefinition succeed without it). `fabio paginated-report create` synthesizes the part path from `--name` (not the file basename); `update-definition` resolves it from the item's current display name via a GET.
- **getDefinition is LRO**: `POST .../getDefinition` with empty body `{}`. Returns 202, requires polling.
- **updateDefinition supports `?updateMetadata=true`**: Append to URL to propagate `.platform` metadata changes.
- **delete returns 200**: `DELETE /workspaces/{ws}/paginatedReports/{id}` returns immediately (not LRO). Supports `?hardDelete=true` for permanent deletion.
- **Endpoint patterns**: `/workspaces/{ws}/dashboards`, `/workspaces/{ws}/datamarts`, `/workspaces/{ws}/paginatedReports/{id}`.
- **Export to file (Power BI API, not Fabric REST) — live-confirmed**: Rendering a report or paginated report to a file uses the Power BI `exportToFile` flow, NOT the Fabric item API: `POST {powerbiBase}/groups/{ws}/reports/{id}/ExportTo` (202 + job `id`) → poll `GET .../reports/{id}/exports/{jobId}` until `status: Succeeded|Failed` → `GET .../reports/{id}/exports/{jobId}/file` (binary). `fabio report export` / `paginated-report export` implement this. Format enum: PDF/PPTX (both), PNG (Power BI reports only), IMAGE/XLSX/DOCX/CSV/XML/MHTML/ACCESSIBLEPDF (paginated only). Paginated parameters go in `paginatedReportConfiguration.parameterValues`. A bogus report id returns a clean `PowerBIEntityNotFound` (404), confirming the request path/auth.
 - **✅ Create with definition WORKS (earlier "capacity block" finding was WRONG — it was a fabio bug)**: A prior investigation concluded `POST /workspaces/{ws}/paginatedReports` was blocked server-side on this tenant/capacity because it failed both **with** `format:"PaginatedReportDefinition"` (→ `InvalidDefinitionFormat`) and **without** the `format` field (→ `UnknownError`). That conclusion was incorrect. Re-tested (2026-08) by exporting a **real portal-created** paginated report's definition and re-creating it: the create succeeds when the body sends `definition:{parts:[...]}` with **NO `format` field** AND the single RDL part is named `<displayName>.rdl`. Isolation matrix (real portal RDL, live tenant): `{no format, .rdl only}` → **created**; `{no format, .rdl + .platform}` → **created**; `{format present, either}` → `InvalidDefinitionFormat`. The earlier "`UnknownError` without format" almost certainly came from an additional malformed field (the earlier attempts also mismatched the part path). **Fix shipped**: `paginated_report.rs` `create`/`update_definition` now omit `format` and set the part path to `<displayName>.rdl` (create from `--name`, update from a GET of the item). Live-validated end-to-end: `fabio paginated-report create --file` (file basename intentionally ≠ display name) → created, exports byte-identical CSV to the portal original; `update-definition` round-trips; the `paginated_report_create_show_delete_lifecycle` E2E test now passes with a minimal valid textbox RDL. Pure helpers `single_rdl_part`/`definition_object` are unit-tested (regression guard: `definition_object` must not emit `format`).

## Catalog API Behaviors Discovered
- **Workspace apps, governance metadata, highlights, and relevance (Dec 22 2026 spec)**: catalog results now include `WorkspaceApp` entries and app-published items may carry `hierarchy.workspaceApp`. Fabric-item/workspace-app entries can include `endorsement.status` (`Promoted|Certified|MasterData`) and `sensitivityLabel` (`id`, optional display name and parent). Text searches return relative, unbounded `@search.score` values that are comparable only within the same search. `highlight:true` adds field-specific `@search.highlights` snippets with matched terms wrapped in `<em>` tags. The optional first-page `@search.approxCount` is exact only when that page is also the last; with more pages it is a pre-permission estimate and may exceed accessible results. Catalog discovery evaluates control-plane Read access, not OneLake/data-plane security; however, semantic-model tables protected by object-level security are omitted regardless of the caller's effective OLS access.
- **Catalog filter grammar changed/expanded (Dec 22 2026 spec; clarified Dec 29)**: workspace filtering is now `Hierarchy/Workspace/Id` (not `WorkspaceId`). Object entries can be filtered by `Hierarchy/Item/Type`; governance filters are `SensitivityLabel/Id` (maximum 12 values) and `Endorsement` (maximum 5 values, with `None` for unendorsed entries). `Type` now includes `WorkspaceApp`. A continuation token carries `highlight` in addition to search/filter/page size and must not be combined with a new `highlight` value. Search matches workspace display names only for Fabric items and workspace apps. Object search matches object names/descriptions, column names/descriptions, and paths within the owning item, but NOT the workspace display name; object entries therefore do not return `@search.highlights.workspaceName`. Use `Hierarchy/Workspace/Id` (fabio `--workspace`) to find objects in a specific workspace. The invalid-body error name changed from `InvalidRequest` to `InvalidInput`.
  - **Live acceptance**: text search returned scores, `<em>` highlights and an approximate count; workspace and owner filters returned matching rows, and a highlighted browse token resumed without repeating the original options. Sensitivity-label and WorkspaceApp filters were accepted but returned no matches in the test tenant.
- **Nonempty object-table results confirmed live (November 2026):** bounded tenant catalog search returned Object/Table rows with opaque IDs and owning-item/workspace hierarchy. The live E2E test now requires a real row rather than passing on an empty result; all tenant-specific values stayed in private validation output.
- **Catalog object entries and table discovery (Nov 2026 spec):** `catalog search` can now return `catalogEntryType:"Object"` entries. The initial object kind is `type:"Table"`; matching a table name, column name, or description can produce a table hit whose `id` is an opaque non-GUID identifier. Object hierarchy is `hierarchy.workspace`, `hierarchy.item:{id,type}`, and optional `hierarchy.object:{id,displayName,type}` for an intermediate parent such as a schema. Current table owners are Lakehouse, SemanticModel, or MirroredDatabase items. Object hits carry no endorsement or sensitivity label; governance metadata remains on the owning item. Read permission is evaluated on that parent item. Use `--type Table` to filter table hits.
- **Workspace catalog entries and richer query grammar (Sep 2026 spec)**: search can return `catalogEntryType:"Workspace"` rows (their `type` is also `Workspace`) in addition to Fabric items. `filter` supports workspace and `Type` constraints with at most 12 workspace GUIDs and 500 type values (50 chars each), combined with `and`/`or`/`eq`/`ne`/parentheses. Search text supports quoted exact phrases, `*`, `?`, and `&&`; underscores remain part of terms and other special characters are separators. `pageSize` defaults to 50 and remains constrained to 1-1000. Documented errors include `InvalidSearch`, `InvalidFilter`, `InvalidFilterProperty`, `FilterTooManyValues`, `ConflictingFilterParameters`, `InvalidPageSize`, `InvalidContinuationToken`, `ContinuationTokenTooLong`, and `TypeNotFound`.
- **`catalog search` never actually searched — wrong request field names (bug fixed)**: `CatalogQueryRequest` fields are `search` / `pageSize` / `filter` / `continuationToken`, but fabio's `build_search_body` sent `searchString` / `top` / `itemTypes` (+`excludeItemTypes`) — the API SILENTLY IGNORES unknown fields and returns a DEFAULT unfiltered listing (the first ~50 catalog entries), so `--search`, `--type`, `--top`, and `--exclude-type` all did NOTHING. Live-proven: `{searchString:"semantic", top:3}` → 50 unfiltered results (fabio_e2e_lh, …), while the correct `{search:"semantic", pageSize:3}` → 2 results that actually match "semantic". Fixed the builder to emit `search`/`pageSize`/`filter`. The `filter` is an OData-style string over the `Type` property (capital T), e.g. `Type eq 'Report' or Type eq 'Lakehouse'` (from `--type`), combined with `Type ne 'X'` clauses (from `--exclude-type`) via `and`; a lowercase `type`/`itemType` property is rejected (`Invalid filter: Property is not allowed`). fabio also now flattens the `{value:[...]}` response to the standard `{data:[...],count:N}` list envelope. Live-verified: `catalog search --search semantic --top 3` → count 2 real matches; `--type Lakehouse --top 4` → 4 Lakehouses. Pure `build_catalog_filter`/`build_search_body` unit-tested.
- **`catalog search` entry shape + WORKSPACE column + BODY pagination (completed)**: A search hit is an `ItemCatalogEntry` = `{id, displayName, description, catalogEntryType:"FabricItem", type:"<ItemType>", hierarchy:{workspace:{id, displayName}}}` — the owning workspace is NESTED under `hierarchy.workspace`, NOT a top-level `workspaceId` (fabio's table `WORKSPACE` column projects `hierarchy.workspace.displayName`). **Pagination lives in the BODY, not a query param**: the response carries `continuationToken`, and the next page must be requested with a body containing `continuationToken` and may include `pageSize`; repeating `search`/`filter` alongside it fails with `ConflictingFilterParameters` (the token ENCODES the original search/filter, e.g. base64 `{"Skip":2,"Filter":"Type eq 'W…'"}`). Two more quirks handled: on the LAST page the API returns `continuationToken: ""` (an EMPTY STRING, not null/absent) — treat empty as "no more pages" (else the next request sends an empty token → `InvalidContinuationToken`); and a page that consumes ALL remaining results emits no token. fabio now supports `--all` (auto-paginate: post `{continuationToken}` until the token is empty/absent, accumulating pages) and the global `--continuation-token` to resume a specific page (sends the token, with optional `pageSize` from `--top`). `/catalog/search` is the ONLY catalog operation, so `search` is the complete command surface.
- **Single command**: `search` is the only subcommand.
- **Convenience flags or raw body**: `fabio catalog search --search "..." --type Lakehouse --top N` (or `--content '{"search":"...","pageSize":N,"filter":"Type eq ..."}'` for full control).
- **Endpoint**: `POST /catalog/search` (tenant-level, no workspace prefix).

## Operation API Behaviors Discovered
- **Uses `--operation-id`** (not `--id`): Unique among all command groups. Matches the operation ID returned in LRO `Location` headers.
- **get-state**: Returns the current state of a long-running operation.
- **get-result**: Returns the final result after operation completes.
- **404 for nonexistent IDs**: Standard error handling for invalid operation IDs.
- **Endpoint pattern**: `/operations/{operationId}` (tenant-level).

## Admin API Behaviors Discovered
- **Requires Fabric admin role**: All admin endpoints require elevated tenant-level permissions. Standard workspace Member/Admin roles are insufficient.
- **Scope error message**: "The caller does not have sufficient scopes to perform this operation".
- **50 subcommands**: Covers tenant settings, workspace management, items, users, labels, tags, external data shares, domains — all at admin scope.
- **Required delegated scope**: `Tenant.Read.All` or `Tenant.ReadWrite.All` for most read endpoints. `Tenant.ReadWrite.All` for mutations.
- **Non-standard response array keys**: Unlike most Fabric APIs that use `"value"` as the array key, admin endpoints use varied keys:
  - `/admin/workspaces` → `"workspaces"` (NOT `"value"`)
  - `/admin/items` → `"itemEntities"` (NOT `"value"`)
  - `/admin/workspaces/{id}/users` → `"accessDetails"` (NOT `"value"`)
  - `/admin/workspaces/{ws}/items/{id}/users` → `"accessDetails"` (NOT `"value"`)
  - `/admin/users/{id}/access` → `"accessEntities"` (NOT `"value"`)
  - `/admin/domains` → `"domains"` (NOT `"value"`)
  - `/admin/tenantsettings` → `"tenantSettings"` (NOT `"value"`)
  - `/admin/tags` → `"value"` (standard)
  - `/admin/workloads` → `"value"` (standard)
  - `/admin/workloads/assignments` → `"value"` (standard)
  - `/admin/workspaces/discoverGitConnections` → `"value"` (standard)
  - `/admin/workspaces/networking/communicationpolicies` → `"value"` (standard)
- **Workspace response uses `name` not `displayName`**: The admin workspace endpoints return `name` field (not `displayName`). Fields: `id`, `name`, `state`, `type`, `capacityId`, `tags`.
- **Item response uses `name` not `displayName`**: The admin items endpoint returns `name` field. Fields: `id`, `type`, `name`, `state`, `lastUpdatedDate`, `creatorPrincipal`, `workspaceId`, `capacityId`.
- **Tag creation body format**: `POST /admin/tags/bulkCreateTags` requires `{"createTagsRequest": [{"displayName": "..."}]}`. Optional `"scope"` field: `{"type": "Tenant"}` or `{"type": "Domain", "domainId": "<uuid>"}`. Response: `{"tags": [{"id": "...", "displayName": "...", "scope": {...}}]}`. **The field name is `createTagsRequest` (an array) — NOT `createTagRequests`** (a natural-looking mistake that yields `InvalidInput: The request has an invalid input`). fabio's `admin create-tags` now offers a repeatable convenience flag `--name <displayName>` (build the body for you) alongside the raw `--file`/`--content`; the pure `build_create_tags_body` is unit-tested (asserts the `createTagsRequest` field, not `createTagRequests`). Live-verified `admin create-tags --name A --name B` creates both.
- **Tag update uses PATCH**: `PATCH /admin/tags/{tagId}` with `{"displayName": "...", "description": "..."}`.
- **Tag delete uses DELETE**: `DELETE /admin/tags/{tagId}` returns 200 on success.
- **External data shares requires tenant setting**: `GET /admin/items/externalDataShares` returns FORBIDDEN with message "The operation is not allowed since tenant setting 'External data sharing' is disabled" if the tenant setting is off.
- **Grant admin access may fail with NOT_FOUND**: `POST /admin/workspaces/{id}/grantAdminTemporaryAccess` returns `RequestFailed` (mapped to NOT_FOUND) for some workspaces despite the workspace being visible in the admin listing. Root cause unclear — may require specific tenant configuration.
- **Pagination uses `continuationToken` and `continuationUri`**: Admin endpoints that support pagination return these fields in the response alongside the array data.
- **Rate limits**: Tag operations limited to 25 requests/minute. User/item access details limited to 200 requests/hour.
- **Bulk assign/unassign domain roles**: `POST /admin/domains/{id}/roleAssignments/bulkAssign` and `/bulkUnassign` with body `{"type": "Contributors", "principals": [{"id": "<uuid>", "type": "User"}]}`. Type values: `"Contributors"` or `"Admins"`. Returns 200 with empty body (null) on success. Pass-through via `--content`.
- **Sync roles to subdomains**: `POST /admin/domains/{id}/roleAssignments/syncToSubdomains` with body `{"role": "Contributor"}`. Required field `role` (values: `"Contributor"`, `"Admin"`). Note: "Syncing admins to subdomains is not supported" — only Contributors can be synced.
- **Capacity tenant setting overrides**: Only settings with `"delegateToCapacity": true` in their tenant settings response can have capacity-level overrides. Attempting to override a non-delegatable setting returns "The request could not be processed due to missing or invalid information". Example delegatable setting: `PlatformMonitoringTenantSetting`.
- **Override update body**: `{"enabled": true/false, "delegateToWorkspace"?: bool, "enabledSecurityGroups"?: [...], "excludedSecurityGroups"?: [...]}`. Minimum required field: `enabled`.
- **Override update response**: Returns `{"overrides": [<CapacityTenantSetting>]}` with full setting details including `delegatedFrom`, `settingName`, `title`, `enabled`, `canSpecifySecurityGroups`, `tenantSettingGroup`.
- **Domain-level overrides**: Only settings with `"delegateToDomain": true` can have domain-level overrides. Same pattern as capacity overrides.
- **`update-tenant-setting` response**: Returns `{"tenantSettings": [...]}` — all settings in the SAME group (not just the updated one). Endpoint: `POST /admin/tenantsettings/{settingName}/update`. Body minimum: `{"enabled": true/false}`.
- **`grant-admin-access` / `remove-admin-access`**: Returns NOT_FOUND (404) when the caller already has permanent Admin access to the workspace. These endpoints manage TEMPORARY admin access only — they create/remove time-limited admin records for workspaces the caller doesn't own.
- **`show-item` response includes `defaultIdentity`**: Admin item detail returns extra fields not in standard item responses: `defaultIdentity`, `creatorPrincipal`, `workspaceId`, `capacityId`, `state`, `lastUpdatedDate`.
- **`list-external-data-shares` requires tenant setting**: Returns FORBIDDEN with message "The operation is not allowed since tenant setting 'External data sharing' is disabled" when the tenant setting is off.
- **50 E2E tests**: All passing — covers read-only listing, tag lifecycle (create→list→update→delete), domain lifecycle, workspace assignment, bulk role assign/unassign, sync roles, capacity override roundtrip, tenant setting update roundtrip, dry-run validations for all destructive commands.
- `tests/e2e_admin.rs`: 63 tests (50 original + 3 Phase B + 4 Phase C + 6 Phase D live tests)
- **`assign-domain-workspaces-by-capacities`**: `POST /admin/domains/{id}/assignWorkspacesByCapacities` with `{"capacitiesIds": ["<uuid>"]}`. Assigns ALL workspaces on that capacity to the domain. Returns 200 with empty body.
- **`assign-domain-workspaces-by-principals`**: `POST /admin/domains/{id}/assignWorkspacesByPrincipals` with `{"principals": [{"id": "<uuid>", "type": "User"}]}`. Requires `--principal-type` flag. Assigns all workspaces owned/administered by those principals.
- **`unassign-all-domain-workspaces`**: `POST /admin/domains/{id}/unassignAllWorkspaces` with empty body `{}`. Removes all workspace-domain associations atomically.
- **Workspace restore**: `POST /admin/workspaces/{id}/restore` with `{"restoredWorkspaceName": "<name>", "capacityId": "<uuid>"}`. Returns 200 with null body. The `restoredWorkspaceName` parameter appears to be IGNORED — workspace keeps its original name. The `capacityId` may also be overridden server-side.
- **Workload assignment body format**: Requires discriminated union with `type` field. Three shapes:
  - Tenant: `{"type": "Tenant", "workloadId": "<id>"}`
  - Capacity: `{"type": "Capacity", "workloadId": "<id>", "capacityId": "<uuid>"}`
  - Workspace: `{"type": "Workspace", "workloadId": "<id>", "workspaceId": "<uuid>"}`
- **Workload assignment response**: Returns 201 Created with `{"id": "<uuid>", "type": "Tenant|Capacity|Workspace", "workloadId": "..."}`. Capacity/workspace variants also include `capacityName`/`workspaceName`.
- **`delete-workload-assignment`**: `DELETE /admin/workloads/assignments/{assignmentId}`. Returns 200 on success.
- **Domain workspace assignment is additive but capped by existing domain membership**: `assign-domain-workspaces-by-principals` only assigns workspaces NOT already assigned to another domain. If all user's workspaces are already in other domains, count=0 is returned.
- **`remove-all-sharing-links` is LRO**: `POST /admin/items/removeAllSharingLinks` with `{"sharingLinkType":"OrgLink"}`. Returns 202, polls to completion. LRO response: `{"status":"Succeeded","percentComplete":100,"error":null}`. Safe no-op when no links exist.
- **`bulk-remove-sharing-links` is LRO**: `POST /admin/items/bulkRemoveSharingLinks`. Returns 202, polls to completion. Response includes `itemRemoveSharingLinksStatus` per-item array with `status` (`NotFound` for non-existent items). Only supports Report type — other types return "not supported for the requested item type".
- **`sharingLinkType` enum values**: `OrgLink`, `GuestLink`, `AnonymousLink`, `SpecificPeopleLink`.
- **`bulk-remove-labels` returns per-item status**: Response: `{"itemsChangeLabelStatus":[{"status":"NotFound"}]}` when item has no label set. Does not require Purview labels to execute (unlike `bulk-set-labels`).
- **`bulk-set-labels` requires Microsoft Purview**: Returns "Label is not assigned to user" when Purview sensitivity labels are not configured in the tenant. Requires M365 E5 licensing + Purview label policy.
- **`revoke-external-data-share`**: Returns NOT_FOUND for non-existent share IDs. Endpoint: `POST /admin/workspaces/{ws}/items/{item}/externalDataShares/{share}/revoke`.
- **`list-external-data-shares` requires tenant setting**: Only works after enabling "External data sharing" (`AllowExternalDataSharingSwitch`) in tenant admin settings. Returns FORBIDDEN otherwise.
- **`list-domains` gained `withAssignedWorkspacesOnly` filter (July 2026 spec update)**: `GET /admin/domains?preview=false` now accepts a second boolean query parameter, `withAssignedWorkspacesOnly` (default `false`), alongside the existing `nonEmptyOnly`. `withAssignedWorkspacesOnly=true` returns only domains that have at least one workspace assigned to them or to any subdomain (a superset condition vs. `nonEmptyOnly`, which additionally requires the caller to have read access to an item in one of those workspaces). `fabio admin list-domains` now supports both `--non-empty-only` and `--with-assigned-workspaces-only` boolean flags (previously neither filter was exposed); both are query-string append-only and default to omitted (server default `false`) when not passed.

## Power BI REST API Integration Behaviors Discovered
- **Single token for both APIs**: The Fabric token (`https://api.fabric.microsoft.com/.default` scope) is accepted by both `api.fabric.microsoft.com` and `api.powerbi.com`. No separate Power BI scope is needed.
- **Power BI API base URL**: `https://api.powerbi.com/v1.0/myorg`. Workspaces are referenced as "groups": `/groups/{workspace-id}/datasets/{dataset-id}`.
- **`datasets` = semantic models**: The Power BI REST API uses the legacy term "datasets" for what Fabric calls "semantic models". The ID is the same UUID.
- **`--api powerbi` flag on `fabio rest call`**: Routes requests to the Power BI API instead of Fabric. Dry-run output includes `"api": "powerbi"` field.
- **Env var override**: `FABIO_POWERBI_ENDPOINT` overrides the Power BI base URL (for sovereign clouds).
- **Auth reuse**: All Power BI methods (`get_powerbi`, `post_powerbi`, `put_powerbi`, `patch_powerbi`, `delete_powerbi`) share the same `require_auth()` token cache as Fabric methods.
- **list-parameters**: `GET /groups/{ws}/datasets/{id}/parameters` → returns `{"value": [...]}` with M parameters.
- **update-parameters**: `POST /groups/{ws}/datasets/{id}/Default.UpdateParameters` with `{"updateDetails": [...]}`.
- **list-datasources**: `GET /groups/{ws}/datasets/{id}/datasources` → returns `{"value": [...]}`.
- **update-datasources**: `POST /groups/{ws}/datasets/{id}/Default.UpdateDatasources` with `{"updateDetails": [...]}`.
- **list-users**: `GET /groups/{ws}/datasets/{id}/users` → returns `{"value": [...]}` with access rights per principal.
- **add-user**: `POST /groups/{ws}/datasets/{id}/users` with `{"identifier": "...", "principalType": "...", "datasetUserAccessRight": "..."}`.
- **delete-user**: `DELETE /groups/{ws}/datasets/{id}/users/{user}` where `user` is the email or object ID.
- **refresh-status**: `GET /groups/{ws}/datasets/{id}/refreshes?$top=N` returns refresh history (status, startTime, endTime).
- **list-upstream**: `GET /groups/{ws}/datasets/{id}/upstreamDatasets` returns upstream dataset dependencies.
- **clone**: `POST /groups/{ws}/datasets/{id}/Default.Clone` with `{"name": "...", "targetWorkspaceId"?: "..."}`. Returns new dataset ID.
- **export-pbix**: `POST /groups/{ws}/datasets/{id}/Default.Export` → returns binary .pbix stream. Uses `post_powerbi_bytes()` for binary download. Reports `size_bytes` in output.
- **import-pbix**: `POST /groups/{ws}/imports?datasetDisplayName={name}&nameConflict={policy}` with `multipart/form-data` file upload. Uses `post_powerbi_multipart()`. Validates file existence client-side before upload.
- **import-pbix cannot retry on 401**: The multipart form body is consumed on first send attempt. If auth expires mid-upload, returns auth error instead of retrying.
- **nameConflict values**: `Abort` (default, fails if exists), `Overwrite`, `CreateOrOverwrite`, `GenerateUniqueName`.
- **accessRight values for add-user**: `Read`, `ReadWrite`, `ReadWriteReshare`, `ReadWriteReshareExplore`, `ReadExplore`, `ReadReshareExplore`, `ReadWriteExplore`.
- **principalType values for add-user**: `User`, `Group`, `App` (service principal).
- **`--content` flag pattern**: Phase 2 mutation commands use `--content` for inline JSON (not `--file`). Validated with `parse_json_content()` which provides error hints showing expected format.

## Deploy Command Design & Behaviors

The `fabio deploy` command group is a CI/CD deployment engine for Fabric workspaces. It provides stateless, content-hash-based convergence similar to Terraform but without a state file — always queries the live workspace for the current state.

### Architecture

```
fabio deploy export   → getDefinition per item → write .platform + parts
fabio deploy plan     → parse source + list workspace → diff → changeset
fabio deploy apply    → execute changeset (create/update/rename/delete)
fabio deploy init-params → scan/diff definitions → generate parameters.json
```

### Source Directory Format

Each item is a directory named `{DisplayName}.{ItemType}/` containing:
- `.platform` (required) — metadata JSON with `$schema` URL, `metadata` block, `config` block
- Definition part files (e.g., `notebook-content.py`, `report.json`, `model.tmdl`) — base64-encoded when sent to API
- `creationPayload.json` (optional) — merged into item creation body as `creationPayload` field

**`.platform` structure:**
```json
{
  "$schema": "https://developer.microsoft.com/json-schemas/fabric/gitIntegration/platformProperties/2.0.0/schema.json",
  "metadata": {
    "type": "Notebook",
    "displayName": "MyNotebook",
    "description": "optional"
  },
  "config": {
    "version": "2.0",
    "logicalId": "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",
    "definitionFormat": "ipynb"
  }
}
```

**Reserved filenames** (excluded from definition parts, not hashed):
- `.platform` — metadata, generated on export
- `creationPayload.json` — creation-time configuration

**Directory scanning behavior:**
- Non-directory entries at source root are silently skipped
- Directories without `.platform` are silently skipped
- Subdirectories within item dirs are recursively traversed for definition parts
- Backslash paths normalized to forward slashes (Windows compatibility)

### Workspace Resolution

The `--workspace` parameter accepts either a GUID or a display name:
- **GUID detection**: 36 chars, all hex digits + dashes, exactly 4 dashes → used directly
- **Name resolution**: Lists all workspaces, matches by `displayName` (case-insensitive)
- Error if name not found (with workspace list hint)

### Changeset Actions

| Action | Trigger | Execution |
|--------|---------|-----------|
| `Create` | Source item has no match in workspace (by type+name) | POST `/items` with LRO |
| `Update` | Content hash differs between source and deployed | POST `updateDefinition` with LRO |
| `Rename` | Source logicalId matches deployed item but name differs | PATCH displayName + `updateDefinition` |
| `Delete` | Deployed item has no match in source (requires `--delete-orphans`) | DELETE `/items/{id}` |
| `Skip` | Content hash matches — item is already in sync | No-op |

**Change struct fields:** `name`, `item_type`, `action`, `reason`, `logical_id?`, `deployed_id?`, `source_hash?`, `previous_name?` (optional fields omitted from JSON when None).

### Content Hash Calculation

- **Algorithm**: SHA-256 over sorted `(path, payload)` pairs with `\x00` separators between fields
- **Format**: `"sha256:<64-hex-chars>"`
- **Source hash**: Computed from base64-encoded file contents (stable across runs)
- **Deployed hash**: Computed from API response parts via `getDefinition` (same algorithm)
- **Determinism**: Parts sorted by path before hashing — filesystem read order doesn't matter
- **Empty parts**: Valid case (Lakehouse, MLModel) — produces consistent empty-input hash
- **Items without definition support**: `getDefinition` returns NOT_FOUND/not supported → treated as "always changed" (Update, never Skip)
- **Hash recomputation**: After parameter substitution, content hash is recomputed to reflect substituted values

### Rename Detection (Two-Pass Matching)

1. **First pass**: Match source items to deployed items by `(type, displayName)` — standard create/update/skip
2. **Second pass**: For unmatched source items WITH a `logicalId`:
   - Find unmatched deployed items of the same type (case-insensitive type comparison)
   - Call `getDefinition` on each candidate
   - Extract `.platform` part, base64-decode, parse JSON, read `config.logicalId`
   - If logical IDs match → `Rename` action (with `previous_name` field set)
   - Any failure in extraction (invalid base64, non-UTF-8, no `.platform` part, parse error) → gracefully returns `None`, candidate skipped

**Graceful degradation**: `fetch_deployed_logical_id` never errors — all failures return `Ok(None)`.

### Logical ID Resolution

When items reference each other by logical ID (e.g., a notebook referencing a lakehouse), the deploy engine resolves these at apply time:

1. **`build_resolution_map()`**: Maps logical IDs → deployed item GUIDs. Sources:
   - Items already in workspace (via `type_name_index` + existing items)
   - Items created earlier in the same deploy session (via `created_ids` accumulator)
   - Only items WITH a `logical_id` produce mappings
2. **`resolve_logical_ids_in_payload()`**: For each definition part:
   - Base64-decodes the payload
   - Performs `String::replace` for each logical_id→deployed_id
   - Re-encodes to base64
   - Returns original unchanged if: map is empty, invalid base64, non-UTF-8, or no matches found
3. **Dependency ordering**: Items deployed via `DEPLOY_ORDER` so referenced items exist before referencing items

**Parallel batch resolution**: Each type-batch gets a snapshot of `created_ids` at batch start. Items within the same priority batch cannot resolve each other's logical IDs (they execute concurrently).

**Substring safety**: `String::replace` is used — if a logical ID is a substring of another string in the payload, it will be replaced within that longer string. Logical IDs should be UUID-format to minimize false matches.

### Parameter Substitution

The `--parameters <file> --env <name>` flags enable environment-aware value replacement. Both flags are required together (bail if one without the other).

**Application order**: find_replace → key_value_replace → spark_pool → semantic_model_binding (later rules can override earlier results).

#### 1. `find_replace`
Simple string replacement in definition payloads AND `creationPayload`.

```json
{
  "find_replace": [
    {
      "find_value": "source-workspace-guid",
      "replace_value": {"dev": "dev-guid", "prod": "prod-guid", "_ALL_": "fallback"},
      "is_regex": false,
      "item_type": "Notebook",
      "item_name": "MyNB",
      "file_path": "notebook-content.py"
    }
  ]
}
```

- `is_regex: true`: Only capture group 1 is replaced (surrounding match text preserved)
- `item_type`, `item_name`, `file_path`: Optional scoping filters (case-insensitive, `StringOrVec` supports single value or array)
- `_ALL_` key in `replace_value`: Universal fallback if specific env not found (case-insensitive lookup)

#### 2. `key_value_replace`
JSONPath-targeted replacement in specific files. Payloads parsed as JSON.

```json
{
  "key_value_replace": [
    {
      "find_key": "$.parentEventhouseItemId",
      "replace_value": {"dev": "dev-eh-id", "prod": "prod-eh-id"},
      "item_type": "KQLDatabase",
      "item_name": null,
      "file_path": null
    }
  ]
}
```

- Uses `jsonpath_rust` crate for JSONPath evaluation
- Replacement values can be any JSON type (string, number, object, array)
- Non-JSON payloads are silently skipped (graceful degradation)
- Also applies to `creationPayload` (virtual path `"creationPayload.json"` for filter matching)

#### 3. `spark_pool`
Replaces Spark pool references in notebook/SparkJobDefinition metadata.

```json
{
  "spark_pool": [
    {
      "instance_pool_id": "current-pool-guid",
      "replace_value": {
        "dev": {"pool_type": "Workspace", "name": "dev-pool"},
        "prod": {"pool_type": "Capacity", "name": "prod-pool"}
      },
      "item_name": null
    }
  ]
}
```

- Recursive JSON tree walk finds objects with `instancePoolId` or `instance_pool_id` matching the target
- Replaces `type` and `name` fields in the pool configuration
- Leaves `instancePoolId` unchanged (identifies the pool slot, not the target)

#### 4. `semantic_model_binding`
Replaces semantic model connection IDs for cross-environment binding.

```json
{
  "semantic_model_binding": {
    "default": {
      "connection_id": {"dev": "dev-sm-guid", "prod": "prod-sm-guid"}
    },
    "models": [
      {
        "semantic_model_name": "SalesModel",
        "connection_id": {"dev": "override-guid", "prod": "override-guid"}
      }
    ]
  }
}
```

- Only processes `SemanticModel` items
- Model-specific override checked first, then falls back to `default`
- Recursive JSON walk replaces GUID-shaped strings (36-char) in `connectionId`, `connection_id`, `pbiModelDatabaseName`
- Also replaces UUID within `connectionString` containing `semanticmodelid=`

#### Dynamic Variables in Replacement Values

String replacement values support dynamic variable expansion:
- `$workspace.id` → deployed workspace GUID
- `$workspace.name` → workspace display name (only available if resolved by name)
- `$ENV:VAR_NAME` → environment variable value (errors if not set)
- `$items.Type.Name.id` → deployed GUID of another item in the workspace
- Non-`$` strings pass through unchanged

### Init-Params (Scaffold Generation)

`fabio deploy init-params` helps bootstrap `parameters.json`:

**Scan mode** (`--source` only):
- Finds all GUIDs matching `[0-9a-fA-F]{8}-...-[0-9a-fA-F]{12}` in definition payloads
- Filters out well-known GUIDs: all-zeros, all-`f`s, near-zero (`00000000-0000-0000-0000-00000000000X`)
- Generates `find_replace` rules with `"_ALL_": "TODO_REPLACE_<first8chars>"`
- Scopes rules to `item_type`/`item_name` if all occurrences are in a single item
- Output: `{"status":"generated","mode":"scan","source_items":N,"rules_generated":N,"guids_found":N}`

**Diff mode** (`--source` + `--compare` + `--source-env` + `--compare-env`):
- Parses both directories, matches items by `(type, name)`
- Items only in one side are skipped (no diff possible)
- For matching items: compares each definition part's base64-decoded content
- Finds GUIDs unique to each side; positional pairing when counts are equal
- Also discovers non-GUID string differences via recursive JSON comparison (5-500 char filter)
- Generates rules with both environment values pre-filled
- Uses `BTreeMap`/`BTreeSet` for deterministic output ordering
- Deduplicates via `seen_pairs` (same diff won't produce multiple rules)

### Post-Deploy Hooks

After successful deployment, hooks fire automatically (opt-out via `--no-post-hooks`):
- **SemanticModel**: `POST /workspaces/{ws}/semanticModels/{id}/refreshes` with `{"type":"Full"}` — triggers Direct Lake framing
- **Environment**: `POST /workspaces/{ws}/environments/{id}/staging/publish` with `{}` — publishes staged changes

**Hook rules:**
- Only fire for Create/Update/Rename actions (not Skip/Delete)
- Only fire for changes with a `deployed_id` (must have succeeded)
- Never fire during `--dry-run`
- Failures are non-fatal: reported in `post_hooks` output array but don't fail the deploy
- Progress messages emitted to stderr: `[deploy] post-hook: refreshing semantic model "..."`

### Plan Staleness Detection

When using `--out` to save a plan file and later `--plan` to apply it:
1. At plan time: compute workspace fingerprint (SHA256 of sorted `(id, type, name)` tuples with `\x00` separators)
2. Plan file saved with: `version: 1`, `workspace_id`, `workspace_fingerprint`, `changeset`, `source_path`, `source_git`
3. At apply time: re-compute fingerprint from live workspace and compare to saved value
4. If mismatch → error with "workspace has changed since plan was created" (override with `--force`)

**Fingerprint scope**: Only considers `(id, type, name)` — definition content changes don't affect fingerprint. Adding/removing items DOES change it.

### Reference Validation

At plan time, `validate_references()` cross-checks logical ID references:
- Builds set of "resolvable" logical IDs from changeset (Create/Update/Skip actions all contribute)
- Delete actions do NOT contribute (those items will be gone)
- For each source item WITH a logical_id: base64-decodes each part's payload
- If payload contains another item's logical ID that is NOT in the resolvable set → warning added to `changeset.warnings`
- Skips self-references (uses `std::ptr::eq` pointer equality)
- Items without any `logical_id` are not scanned (no false positives)

### Export Behaviors

`fabio deploy export` fetches all item definitions from a workspace and writes them to disk:
- Uses generic items endpoint (`GET /workspaces/{ws}/items`) with full pagination
- For each item: calls `getDefinition` (LRO POST with empty body `{}`) **in parallel** (bounded by `--concurrency`, default 8)
- **Auto-provisioned types excluded by default**: SQLEndpoints are filtered out of the item list before processing — they don't appear in `total_items`, `exported`, or `skipped`. This avoids confusing count gaps for agents. They can still be explicitly inspected via `--item-types SQLEndpoint`.
- **Items that fail `getDefinition`**: Added to `skipped` list with reason (not fatal), UNLESS the item type is a "shell-only" type (see below)
- **Shell-only fallback types** (SQLDatabase, MLExperiment, MLModel): When `getDefinition` fails, these retain the `.platform`-only export fallback; `deploy apply` creates an empty container and skips absent definition content. Warehouse was removed from this fallback after its public definition API became available, so a failed Warehouse definition fetch is reported instead of silently exporting an empty shell.
- **SQLEndpoint is always skipped**: SQLEndpoints are auto-provisioned by Fabric when a Lakehouse, Warehouse, or SQL Database is created. They are NOT independently deployable — fabric-cicd doesn't even include them as a supported item type. Skipping them during export is correct behavior.
- **Legacy-format items fail `getDefinition`**: Some SemanticModel and Report items created through the portal UI or from Microsoft-provided templates use the older PBIX format internally. These do NOT support `getDefinition` — only items using newer definition formats (TMDL for SemanticModel, PBIR/PBIR-Legacy for Report) expose definitions through the API. Known examples: pre-installed "Microsoft Fabric Capacity Metrics" workspace items, Direct Lake semantic models created via the portal in legacy format. These appear in the `skipped` list with reason "getDefinition not supported" — this is a Fabric platform constraint, not a fabio bug.
- **Items without definition parts**: Skipped with reason "no definition parts" (unless shell-only type)
- **`.platform` part from API is discarded**: Export generates its own `.platform` from item metadata
- **Logical ID extracted from API's `.platform`** BEFORE filtering (read then discard)
- **`definition_format`**: Captured from `data.definition.format` if present in API response
- **`--concurrency`**: Max parallel `getDefinition` LRO requests (default 8). Higher values speed up large workspaces but risk throttling.
- **`--overwrite`**: Required if output directory is non-empty (checked via iterator peek)
- **`--dry-run`**: Counts items without writing to disk
- **`--item-types`**: Case-insensitive filter on item types. When specified, auto-provisioned types are NOT excluded (user explicitly asked for them).
- Items with empty `id`, `type`, or `displayName` are silently skipped

### Deploy Order (42 Types)

Items are deployed in dependency order to satisfy references:
```
VariableLibrary → Warehouse → WarehouseSnapshot → MirroredDatabase →
MirroredAzureDatabricksCatalog → Lakehouse → SQLDatabase → CosmosDbDatabase →
SnowflakeDatabase → Environment → UserDataFunction → Eventhouse → KQLDatabase →
SparkJobDefinition → Notebook → SemanticModel → Report → PaginatedReport →
Dashboard → CopyJob → KQLQueryset → KQLDashboard → Reflex → Eventstream →
EventSchemaSet → Dataflow → DataPipeline → GraphQLApi → ApacheAirflowJob →
MountedDataFactory → DataAgent → OperationsAgent → AnomalyDetector →
MLExperiment → MLModel → Ontology → GraphModel → GraphQuerySet →
DigitalTwinBuilder → DigitalTwinBuilderFlow → Map → Connection
```

**Priority rules:**
- Unknown item types get `DEPLOY_ORDER.len()` priority (deployed last, not an error)
- Case-insensitive matching via `eq_ignore_ascii_case`
- Delete priority is reversed: `DEPLOY_ORDER.len() - deploy_priority` (dependents deleted first)
- `topological_sort` (Kahn's algorithm) used within DataPipeline batch for `ExecutePipeline` references

### Empty Definition Handling

Some item types (Lakehouse, MLModel, MLExperiment) have no definition parts:
- On **Create**: Omit `definition` field entirely from request body (only send `displayName` + optional `creationPayload`)
- On **Update**: Skip `updateDefinition` call (nothing to update)
- Content hash is still computed (empty hash) for idempotency detection

### Concurrency & Rate Limiting

- **Default concurrency**: 8 parallel operations per type batch (`--concurrency N`)
- **Parallel execution**: Uses `tokio::spawn` + `tokio::sync::Semaphore` for bounded parallelism
- **Sequential fallback**: Used when `concurrency == 1` or batch has single item
- **DataPipeline special case**: Always deployed sequentially with topological sort by `ExecutePipeline` activity references
- **Delete operations**: Always execute sequentially in reverse dependency order
- **`fail_fast`**: In parallel mode, stops processing on first failure (in-flight tasks still complete)
- **Rate limit retry**: Inherited from `FabricClient` HTTP layer (exponential backoff on 429)
- **Progress messages**: `[deploy] <message>` emitted to stderr (respects `--quiet`)
- **Duration tracking**: Uses `u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)`

### DataPipeline Topological Sorting

Within the DataPipeline type batch, items are sorted by their `ExecutePipeline` activity references:
- `extract_pipeline_references()` scans base64-decoded definition parts for `ExecutePipeline` activities
- Only checks parts whose path contains "pipeline" or has `.json` extension
- Extracts `typeProperties.pipeline.referenceName` from each activity
- `order_pipelines()` builds dependency graph and runs Kahn's algorithm
- External references (pipelines not in the batch) are silently ignored
- Circular dependencies produce an error listing involved items
- Short-circuits if ≤1 pipeline in batch

### Create Item Details

When creating an item, the POST body is constructed as:
```json
{
  "displayName": "<name>",
  "type": "<ItemType>",
  "definition": {                          // OMITTED if no parts
    "format": "<definitionFormat>",        // OMITTED if not specified
    "parts": [{"path":"...","payload":"...","payloadType":"InlineBase64"}]
  },
  "creationPayload": {...},                // OMITTED if no creationPayload.json
  "description": "..."                     // OMITTED if not in .platform
}
```
- POST to `/workspaces/{ws}/items` with LRO (`poll: true`)
- Returns new item's `id` from response

### Rename Item Details

Rename is a two-step operation:
1. **PATCH displayName**: `PATCH /workspaces/{ws}/items/{id}` with `{"displayName":"<new>"}` (+ optional `description`)
2. **updateDefinition**: If parts exist, POST `updateDefinition` with LRO (same as Update)

### Plan File Format

Saved via `--out`:
```json
{
  "version": 1,
  "workspace_id": "<guid>",
  "workspace_fingerprint": "sha256:<64-hex>",
  "changeset": {"changes": [...], "warnings": [...], "errors": [...]},
  "source_path": "/absolute/path/to/source",
  "source_git": {"commit": "<sha>", "branch": "<name>", "dirty": false}
}
```

When applying from plan file:
- Source is re-parsed from `source_path` (must still exist on disk)
- Parameters are re-applied to the re-parsed source
- `--plan` is mutually exclusive with `--source`/`--workspace` (clap `conflicts_with_all`)

### CLI Flags Reference

```
fabio deploy plan --source <DIR> --workspace <ID|NAME>
  [--item-types <T1,T2>] [--delete-orphans] [--allow-unresolved]
  [--force-all] [--out <FILE>] [--parameters <FILE> --env <NAME>]

fabio deploy apply --source <DIR> --workspace <ID|NAME>
  [--plan <FILE>] [--item-types <T1,T2>] [--delete-orphans]
  [--allow-unresolved] [--fail-fast] [--force] [--force-all]
  [--concurrency <N>] [--parameters <FILE> --env <NAME>]
  [--no-post-hooks]

fabio deploy export --workspace <ID|NAME> --dir <DIR>
  [--item-types <T1,T2>] [--overwrite] [--dry-run]

fabio deploy init-params --source <DIR>
  [--compare <DIR>] [--source-env <NAME>] [--compare-env <NAME>]
  [--out <FILE>]
```

**Flag interactions:**
- `--plan` is mutually exclusive with `--source`/`--workspace` in `apply`
- `--parameters` requires `--env` (and vice versa)
- `--force` only relevant with `--plan` (overrides staleness check)
- `--force-all` skips content-hash comparison (all matched items become Update)
- `--dry-run` supported on all subcommands (returns planned actions without executing)

### Output Envelope

**Plan output (stdout):**
```json
{"data":{"workspace_id":"...","changes":[...],"warnings":[...],"errors":[...],"summary":{"create":N,"update":N,"rename":N,"delete":N,"skip":N},"source_git":{"commit":"...","branch":"...","dirty":false}}}
```

**Apply output (stdout):**
```json
{"data":{"status":"succeeded|partial_failure|no_changes","succeeded":N,"failed":N,"skipped":N,"duration_ms":N,"failures":[{"change":{...},"error":"...","code":"AUTH_REQUIRED"}],"post_hooks":[...]}}
```

**Export output (stdout):**
```json
{"data":{"status":"exported","workspace_id":"...","output_dir":"...","total_items":N,"exported":N,"skipped":["ItemName: reason"]}}
```

**Init-params output (stdout):**
```json
{"data":{"status":"generated","mode":"scan|diff","source_items":N,"compare_items":N,"rules_generated":N,"guids_found":N}}
```

**Error output (stderr, non-zero exit):**
- Empty source directory: "No items found in source directory"
- Nonexistent source: "Source directory does not exist"
- Workspace not found: "Workspace not found: <name>"
- Plan staleness: "workspace has changed since plan was created"
- Deployment failures: "N deployment(s) failed" (after outputting results)

### Git Metadata Capture

When deploying from a git repository, `get_git_metadata()` automatically captures:
- `branch`: current branch name (`git branch --show-current`; `None` on detached HEAD)
- `commit`: HEAD commit SHA (`git rev-parse HEAD`; `None` if not a git repo)
- `dirty`: whether working tree has uncommitted changes (`git status --porcelain` is non-empty)

Git commands are run with CWD set to source directory. Returns `None` entirely if `git rev-parse HEAD` fails (not a git repo).

### Error Handling Patterns

- **Per-item failures in apply**: Captured in `DeployFailure` with `error` string and `code` (extracted from `FabioError` via downcast, or `"UNKNOWN"`)
- **Post-hook failures**: Non-fatal, reported in output
- **Items without definition support**: Treated as "changed" during plan (Update, never Skip)
- **`getDefinition` failures during rename detection**: Gracefully return `None` (candidate skipped)
- **Invalid base64/non-UTF8 in payloads**: Original payload returned unchanged (no substitution)
- **API errors during apply**: Non-zero exit code with failure count in bail message
- **Partial failures**: Status is `"partial_failure"` (not `"failed"`); succeeded items are still reported

### Known Limitations

- **No incremental plan apply**: Applying a saved plan re-executes all actions (no "only do remaining" resume)
- **creationPayload not validated client-side**: Invalid payloads are rejected by the server at apply time
- **Rename requires logicalId in both source and deployed**: Items without logicalId cannot be rename-detected
- **Large workspaces**: getDefinition is called per-item for rename detection and hash comparison (can be slow with 100+ items)
- **No cross-workspace references**: Logical ID resolution only works within a single workspace deployment
- **Parallel batch isolation**: Items within the same priority batch cannot resolve each other's logical IDs (they execute concurrently with a snapshot)
- **Substring logical ID matches**: `String::replace` is used — a logical ID that appears as substring of longer text will be replaced within it
- **Plan source path must persist**: When applying from a plan file, the source directory at `source_path` must still exist on disk
- **No definition-managed items detection**: Items that don't support `getDefinition` are always marked as Update
- **`_ALL_` wildcard precedence**: Specific env name is checked first (case-insensitive); `_ALL_` is fallback only

## Data Build Tool Job API Behaviors Discovered
- **Item type**: `DataBuildToolJob` (preview item type for dbt integration).
- **Endpoint pattern**: `/workspaces/{ws}/dataBuildToolJobs/{id}`.
- **Item responses no longer expose `properties.oneLakeRootPath` (Dec 2026 spec)**: list/show responses now use the common item shape. Fabio's JSON passthrough had no dependency on this removed field.
- **Run uses item-specific path**: `POST /workspaces/{ws}/dataBuildToolJobs/{id}/jobs/execute/instances` (NOT the generic items job endpoint). Uses `trigger_item_job(workspace, id, "execute", None)` for proper job ID extraction from Location header.
- **Run supports --wait/--timeout/--cancel-on-timeout**: Polls `GET /workspaces/{ws}/items/{id}/jobs/instances/{job_id}` every 5 seconds. Default timeout 600s. Terminal statuses: `Completed`, `Failed`, `Cancelled`.
- **Create is LRO**: Returns 202, requires polling.
- **getDefinition/updateDefinition are LRO**: Both use standard Fabric LRO polling pattern.
- **Definition format**: Not yet documented (pending live tenant validation).
- **Added to DEPLOY_ORDER**: Position between existing items in dependency chain.

## OrgApp API Behaviors Discovered
- **`org-app-audience create` REQUIRES `parentAppId` inside a `definition.json` part (bug fixed, live-verified Aug 2026)**: An OrgAppAudience belongs to an OrgApp, and its create is rejected with `InvalidParentAppId: The ParentAppId is missing or empty` unless the parent org-app id is supplied — but ONLY inside a `definition.json` definition part; a TOP-LEVEL `parentAppId` in the create body is ALSO rejected (verified: top-level → `InvalidParentAppId`, definition part → accepted). The `CreateOrgAppAudienceRequest` swagger schema only marks `displayName` required and its examples ship dummy base64, so the requirement is invisible from the spec. fabio's `org-app-audience create` previously sent only `{displayName, description}` (no way to pass the parent), so it could NEVER succeed. Fixed: added a REQUIRED `--org-app-id` (alias `--parent-app-id`) flag; `build_create_body` now emits a `definition.json` part = `{"$schema":".../orgAppAudienceDefinition/1.0.0/schema.json","settings":null,"parentAppId":"<org-app-id>"}` (the exact shape confirmed via `get-definition` of a live-created audience). Unit-tested (parentAppId is in the decoded definition part, NOT top-level) + live-verified end-to-end.
- **Item type**: `OrgApp` (Organizational App — published app packages for workspace content distribution).
- **Endpoint pattern**: `/workspaces/{ws}/orgApps/{id}`.
- **Standard CRUD + definitions**: Full lifecycle via list/show/create/update/delete/get-definition/update-definition.
- **Create is LRO**: Returns 202, requires polling.
- **getDefinition/updateDefinition are LRO**: Both use standard Fabric LRO polling pattern.
- **Added to DEPLOY_ORDER**: Positioned after visualization items.
- **`format` field and part path renamed (July 2026 spec update)**: `OrgAppPublicDefinition.format` is no longer a constrained enum (`OrgAppV1` value + `x-ms-enum` removed) — it's now a free-form string. The create/get/update examples also changed the part path from `OrgAppV1.json` to `definition.json`. No fabio code change needed: `org_app.rs` already builds `update-definition` requests with `path: "definition.json"` and never hardcoded a `format` field.
- **Service principal / managed identity support added (July 2026 spec update)**: All OrgApp endpoints (list, create, get, update, delete, getDefinition, updateDefinition) now document `Service principal and Managed identities` support as `Yes` (previously `No`, user-only). No fabio code change needed — fabio's auth layer already supports service-principal tokens uniformly for every command; this was purely a permissions/documentation update on the Fabric side.
- **Item responses no longer expose `properties.oneLakeRootPath` (Dec 2026 spec)**: the OrgApp-specific response properties schema was removed. Fabio renders raw item JSON and did not depend on the removed field.

## OrgAppAudience API Behaviors Discovered
- **Item type**: `OrgAppAudience` (audience targeting for Organizational Apps).
- **Endpoint pattern**: `/workspaces/{ws}/orgAppAudiences/{id}`.
- **Standard CRUD + definitions**: Full lifecycle via list/show/create/update/delete/get-definition/update-definition.
- **Create is LRO**: Returns 202, requires polling.
- **getDefinition/updateDefinition are LRO**: Both use standard Fabric LRO polling pattern.
- **Added to DEPLOY_ORDER**: Positioned after OrgApp (dependent item).
- **`format` field and part path renamed (July 2026 spec update)**: Same change as `OrgApp` — `OrgAppAudiencePublicDefinition.format` (previously the `OrgAppAudienceV1` enum) is now a free-form string, and the `CreateOrgAppAudience` example changed the part path from `OrgAppAudienceV1.json` to `definition.json` (the `"format": "OrgAppAudienceV1"` field was also dropped). No fabio code change needed: `org_app_audience.rs` never sets a `format` field and already uses `definition.json` as the part path.
- **Service principal / managed identity support added (July 2026 spec update)**: All OrgAppAudience endpoints (list, create, get, update, delete, getDefinition, updateDefinition) now document `Service principal and Managed identities` support as `Yes` (previously `No`, user-only). No fabio code change needed — same rationale as OrgApp above.
- **Item responses no longer expose `properties.oneLakeRootPath` (Dec 2026 spec)**: the audience-specific response properties schema was removed. Fabio's raw JSON rendering remains compatible and has no field-specific projection to update.

## Copy Job Reset API Behaviors Discovered
- **Reset endpoint**: `POST /workspaces/{ws}/copyJobs/{id}/resetCopyJob` resets copy job entities to allow re-copying.
- **Reset all entities**: Body `{"resetAllCopyJobEntities": true}` resets everything.
- **Reset specific entities**: Body `{"copyJobEntityIds": ["uuid1", "uuid2"]}` resets selected entities by UUID.
- **Mutually exclusive flags**: `--all` and `--entity-ids` cannot be used together; omitting both is a client-side error.
- **No LRO**: Returns immediately (fire-and-forget).

## Gateway Lifecycle API Behaviors Discovered
- **Check status**: `GET /gateways/{id}/checkStatus` returns gateway connectivity status.
- **Check member status**: `GET /gateways/{id}/members/{memberId}/checkStatus` returns individual member connectivity status.
- **Restart**: `POST /gateways/{id}/restart` with empty body `{}`. LRO (polls until complete). Requires Admin permission.
- **Shutdown**: `POST /gateways/{id}/shutdown` with empty body `{}`. LRO (polls until complete). Requires Admin permission.
- **All require gateway Admin role**: Lifecycle operations restricted to gateway administrators.
- **`maxMemberGatewayCount`/`minMemberGatewayCount` supersede `numberOfMemberGateways`**: `CreateVirtualNetworkGatewayRequest`/`UpdateVirtualNetworkGatewayRequest`/`GatewayProperties` now support a range pair (`maxMemberGatewayCount`, `minMemberGatewayCount`) as an alternative to the legacy fixed `numberOfMemberGateways`. The two forms are **mutually exclusive** — sending both a fixed count and a range returns `400 ConflictingMemberGatewayCountProperties`. fabio enforces this client-side via clap `conflicts_with_all`/`requires` constraints (`--member-count` conflicts with `--max-member-gateway-count`/`--min-member-gateway-count`; the two range flags require each other).
- **Virtual-network gateway member counts allow 1-11**: `numberOfMemberGateways`, `maxMemberGatewayCount`, and `minMemberGatewayCount` were expanded from 1-9 to 1-11 for create, update, and response schemas. Fabio validates the range client-side and also rejects `max < min`.
- **`numberOfMemberGateways` no longer required on create**: The Fabric API removed it from `CreateVirtualNetworkGatewayRequest`'s `required` array (since the range pair is now a valid alternative). fabio's `gateway create` defaults to `numberOfMemberGateways: 1` only when neither the fixed count nor the range pair is supplied (preserves prior default behavior for existing scripts); `gateway update` does NOT apply this default — omitting all three flags leaves member count unchanged (partial PATCH semantics).

## Deploy Fabric-CICD Compatibility Behaviors Discovered
- **`.platform` is a definition part**: The Fabric API uses `.platform` in definition parts for metadata updates (`?updateMetadata=true`). fabio includes `.platform` in parts sent to API but excludes it from content hash (API modifies `logicalId`, breaking skip detection).
- **`.children/` discovery**: Eventhouses use `.children/` subdirectories to hold child items (KQL Databases). Discovered and deployed as independent items, not parts of the parent.
- **`.pbi/` exclusion**: Power BI Desktop creates `.pbi/` directories with local metadata. Always excluded from definition parts.
- **`creationPayload` in `.platform` metadata**: fabric-cicd stores `creationPayload` inside `.platform` JSON's `metadata` block. fabio reads this as fallback when no standalone `creationPayload.json` exists.
- **`SparkJobDefinitionV2` format auto-detection**: When `.platform` lacks `definitionFormat`, SparkJobDefinition items auto-use `"SparkJobDefinitionV2"`.
- **Notebook format auto-detection**: When `.platform` lacks `definitionFormat`, the format is inferred from the content file name: `notebook-content.ipynb` → `format: "ipynb"` (JSON ipynb), `notebook-content.py` → no format (server auto-detects the native Fabric `.py` format starting with `# Fabric notebook source`). This matches the behavior of repos using Fabric Git Integration (e.g., microsoft/fabric-toolbox).
- **fabric-toolbox deployment results (Jul 2026)**: Tested deploying all 6 workspace directories from `microsoft/fabric-toolbox`. Results: 85/115 items (74%) deploy successfully. Failures are Fabric API limitations: Reports (9) require SemanticModel refresh before import, DataPipelines (21) contain hardcoded workspace GUIDs needing parameter substitution, Other (9) have similar reference issues. These are the same limitations fabric-cicd faces — require `parameters.json` or manual post-deploy steps.
- **Report `byPath`→`byConnection` transform**: PBIP format `byPath` references (unsupported by API) are auto-converted to `byConnection` with the semantic model's resolved GUID.
- **Notebook part ordering**: Content files (`.py`, `.ipynb`) must precede settings (`.json`). fabio sorts at deploy time.
- **`ItemDisplayNameNotAvailableYet`**: After deletion, name may be reserved up to 5 minutes. fabio retries 10x at 30s intervals.
- **Binary payloads skipped**: Non-UTF-8 payloads silently skipped during parameter replacement and reference validation.
- **Lakehouse `enableSchemas`**: Inferred from `lakehouse.metadata.json` containing `"defaultSchema"`.
- **Workspace ID placeholder**: `00000000-0000-0000-0000-000000000000` is auto-replaced with target workspace UUID (regex-based, workspace-reference keys only, skips shortcuts).
- **Shortcut self-reference**: When shortcut `target.oneLake.itemId` is the default GUID, it means "this lakehouse itself" — replaced with the lakehouse's own deployed GUID (not the workspace ID).

## Context Extract Behaviors Discovered
- **Three-layer relationship discovery**: Layer 1 (properties) finds typed edges from item GET responses. Layer 2 (`--deep`) decodes base64 definition payloads and regex-scans for UUID references. Layer 3 (`--include-connections`) fetches `/items/{id}/connections`. Each layer is additive — deeper layers find significantly more edges.
- **Properties layer alone finds very few edges**: In a 154-item tenant, properties-only discovered 2 edges (both `has_endpoint`). Deep mode found 88 edges. Most relationships are embedded inside definitions, not exposed in the item's GET response.
- **GUID scanning discovers all cross-references generically**: By building a registry of known item/workspace IDs and regex-matching `[0-9a-fA-F]{8}-...-[0-9a-fA-F]{12}` in decoded definitions, all embedded references are found without type-specific parsing logic.
- **Items without definition support must be skipped**: SQLEndpoint, Dashboard, Datamart, MLModel, MLExperiment never support `getDefinition` (always return errors). Skipping them avoids wasted LRO calls in deep mode. **PaginatedReport is NOT in this list** — it DOES support `getDefinition` (verified live on the generic `/items/{id}/getDefinition` endpoint), and its `.rdl` embeds a `semanticmodelid=<uuid>`, so scanning it recovers report→semantic-model lineage.
- **Type-specific endpoints expose richer properties**: Items fetched via their type-specific GET (e.g., `/kqlDatabases/{id}` vs `/items/{id}`) include a `properties` object with parent references, connection strings, and status fields not available from the generic items endpoint.
- **Workspace IDs appear frequently in definitions**: ~30% of definition-discovered edges are `workspace_ref` — notebooks and agents embed their workspace ID in metadata (trident, datasource configs). These are informational rather than item-to-item edges.
- **Relationship classification by file path/content**: The definition file path and content context determine the semantic relationship type (e.g., `definition.pbir` → `bound_to_model`, `default_lakehouse` in content → `default_lakehouse`, `ExecutePipeline` → `executes`).
- **Well-known GUIDs must be excluded**: All-zeros, all-f's, and near-zero GUIDs (`00000000-0000-0000-0000-00000000000X`) are placeholder values that should not be treated as item references.
- **`bulkExportDefinitions` is documented but insufficient for context tenant**: Correct GA format: `POST /workspaces/{ws}/items/bulkExportDefinitions` with body `{"mode":"All"}` or `{"mode":"Selective","items":[{"id":"<uuid>"}]}`; the required `?beta=True` parameter was removed in September 2026. Response: `{"itemDefinitionsIndex":[{"id","rootPath"}],"definitionParts":[{"path","payload","payloadType"}]}`. However, it only exports items the caller has **read+write** permissions for (vs `getDefinition` which works with read-only). Benchmarked: bulk exported 14/154 items (55 edges) vs per-item 35/154 items (88 edges). The per-item approach is preferred for context tenant because completeness matters more than speed — missing `bound_to_model`, `queries`, `streams_to` edges means incomplete dependency graphs. The 2x speed gain (2m vs 4m) does not justify losing 38% of relationships.
- **Parallel workspace listing is safe**: Concurrent `GET /workspaces/{ws}/items` calls (one per workspace) do not trigger rate limiting on typical tenants (tested with 20 concurrent calls).
- **LRO polling is the deep mode bottleneck**: Each `getDefinition` LRO takes 2-6 seconds (POST → 202 → poll at 2s intervals). With 8 concurrent slots and 123 items: ~4 minutes total. Wall-clock time is dominated by server-side processing, not client overhead.
- **Performance benchmarks (20 workspaces, 154 items)**: Shallow mode: 7.7s. Deep + connections: 4 min 18s. Output size: 55-57 KB. Graph: 154 nodes, 88 edges, 10 relationship types.
- **`--no-properties` skips type-specific GETs**: Only calls `GET /workspaces/{ws}/items` (listing) — no per-item detail fetching. Nodes have `id`, `type`, `name`, `workspaceId`, `workspaceName` but no `properties`. Edges are limited to what can be discovered without properties. Useful for fast initial orientation (~3s for 20 workspaces).
- **`--output-file` writes JSON envelope to disk**: Writes `{"data": {...}}` envelope (pretty-printed) to the specified path. Reports `{"status":"written","file":"...","nodes":N,"edges":N,"workspaces":N}` to stdout. Parent directories must exist.
- **`--merge` enables incremental graph building**: Loads an existing graph JSON file, extracts the new workspace(s), and merges results. Merge semantics: nodes are deduped by ID (new overwrites old), edges are unioned (exact match dedup), workspaces are deduped by ID (new overwrites old). Summary is recomputed from the merged data. Supports both `{"data":{...}}` envelope format and bare graph object.
- **Incremental workflow pattern**: (1) `--no-properties --output-file g.json` for fast inventory, (2) `--deep --merge g.json --output-file g.json` to deepen a specific workspace, (3) repeat step 2 for additional workspaces. Re-extracting the same workspace with `--merge` updates it in place (idempotent).
- **Merge is idempotent**: Extracting the same workspace twice with `--merge` produces the same graph as extracting it once. New nodes overwrite old nodes with the same ID, so re-extraction captures any name/description/property changes.
- **`--format jsonld` produces RDF-compatible output**: JSON-LD format with `@context` vocabulary (`https://api.fabric.microsoft.com/ontology/`) and `@graph` array. Items become typed resources (`@id: urn:fabric:item:{uuid}`, `@type: fabric:{ItemType}`). Edges are inlined as typed link properties on source nodes (e.g., `fabric:defaultLakehouse: {"@id": "urn:fabric:item:{target}"}`). Workspaces are separate resources (`urn:fabric:workspace:{uuid}`). The output is simultaneously valid JSON (agents consume as-is) and valid RDF (importable into Neptune, Stardog, Jena, or any SPARQL endpoint via standard JSON-LD parsers). No external RDF crate needed — pure `serde_json` construction.

## Profile System

Named profiles store per-environment default settings, eliminating repetitive flags. Implements Agent-Native Principle 9 (persistent identity through profiles).

### Storage
- File: `~/.fabio/profiles.json`
- Unix permissions: directory `0700`, file `0600` (atomic write avoids TOCTOU)
- Windows: standard file write (DPAPI encryption is for token cache only, not profiles)

### Configurable Fields

| Field | CLI flag on `profile save` | Env var injected | Effect |
|-------|---------------------------|-----------------|--------|
| `workspace` | `--workspace <ID>` | `FABIO_WORKSPACE` | Default workspace for all workspace-scoped commands |
| `capacity` | `--capacity <ID>` | *(none)* | Default capacity ID for capacity operations |
| `output` | `--default-output <fmt>` | `FABIO_OUTPUT` | Default output format (json, table, plain, csv, tsv) |
| `private_link_workspace` | `--private-link-workspace <ID>` | *(none)* | Routes all Fabric/OneLake API calls through private link URLs |

### Precedence Chain

Defaults are injected at the **lowest priority** — any explicit source wins:

```
CLI flag (--workspace X)  >  env var (FABIO_WORKSPACE)  >  active profile value  >  clap default
```

Profile values are injected by setting env vars **before** clap parses arguments (in `main.rs`). Clap's `env = "FABIO_..."` attributes pick them up as fallbacks.

### Commands

```bash
fabio profile save --name <NAME> [--workspace <ID>] [--capacity <ID>] [--default-output <FMT>] [--private-link-workspace <ID>]
fabio profile use --name <NAME>       # Set active profile
fabio profile list                    # List all profiles (shows active marker)
fabio profile show --name <NAME>      # Show profile details
fabio profile delete --name <NAME>    # Delete a profile (supports --dry-run)
```

### Global Flag

`--profile <NAME>` on any command overrides the active profile for that single invocation:

```bash
# Active profile is "dev", but this command uses "prod" defaults
fabio lakehouse list --profile prod
```

### Private Link Routing

When `private_link_workspace` is set, the `FabricClient` transforms URLs:
- `https://api.fabric.microsoft.com/v1/...` → `https://<ws-id>-api.privatelink.analysis.windows.net/v1/...`
- `https://onelake.dfs.fabric.microsoft.com/...` → `https://<ws-id>-onelake.dfs.fabric.microsoft.com/...`
- `https://onelake.blob.fabric.microsoft.com/...` → `https://<ws-id>-onelake.blob.fabric.microsoft.com/...`

This enables fabio to work in environments where public Fabric endpoints are blocked and only private link access is permitted.

### Notes
- Profiles do NOT store credentials — authentication is managed separately via `fabio auth login`
- `save` overwrites all fields (not merge) — omitted fields become `null`
- `delete` removes the profile; if it was active, `active` is cleared
- Profiles are NOT authentication identities — switching profiles does not change the authenticated user/service principal

## Sensitivity Labels API Behaviors Discovered

### Read Behavior (Items API)

- **Inline in responses**: The `sensitivityLabel` field is returned on all items that have a label assigned, as part of the standard item response. No special `include` parameter is needed.
- **Field shape**: `"sensitivityLabel": {"id": "<uuid>"}` — only the label UUID is returned, never the human-readable name.
- **Absent when unset**: Items without a sensitivity label omit the `sensitivityLabel` field entirely (not `null`, just absent).
- **Works on all item endpoints**: Both `GET /workspaces/{ws}/items` (list) and `GET /workspaces/{ws}/items/{id}` (show) return the field. Type-specific endpoints (e.g., `/workspaces/{ws}/lakehouses`) also return it.
- **No admin required for reading**: Any workspace Viewer role can see sensitivity labels on items they have access to.
- **`ItemIncludeOption` does NOT include sensitivity labels**: The only valid `include` value is `DefaultIdentity`. Sensitivity labels are always returned by default — no opt-in needed.

### Write Behavior (Create)

- **Set at creation time**: The Create Item API accepts `sensitivityLabelSettings` in the request body: `{"sensitivityLabelSettings": {"sensitivityLabelId": "<uuid>"}}`. This works on all item types.
- **Cannot update via PATCH**: The Update Item API (`PATCH /workspaces/{ws}/items/{id}`) only accepts `displayName` and `description`. There is no way to change a sensitivity label on an existing item via the workspace-scoped API.
- **Requires Purview configuration**: Setting a label requires Microsoft Purview Information Protection configured in the tenant, M365 E5 licensing, and the label published to the calling user via label policy.
- **Error on invalid label**: If the label UUID doesn't exist or isn't in the user's label policy, the API returns a descriptive error (not a generic 400).

### Admin Bulk Operations

- **Bulk set**: `POST /admin/items/bulkSetLabels` — sets a label on up to 2,000 items per request. Returns per-item status (`Succeeded`, `Failed`, `NotFound`, `InsufficientUsageRights`, `FailedToGetUsageRights`).
- **Bulk remove**: `POST /admin/items/bulkRemoveLabels` — removes labels from up to 2,000 items per request. Same status response shape.
- **Rate limit**: Maximum 25 requests per hour for both bulk endpoints.
- **Admin role required**: Both require Fabric Administrator role. Service principals are NOT supported — only user principals.
- **Delegated principal**: `bulk-set-labels` supports a `delegatedPrincipal` field to set labels on behalf of another user (the delegated user is marked as the label issuer).
- **Assignment method**: `Standard` (automated/default) or `Priviledged` (manual assignment by admin). Note: the API misspells "Privileged" as "Priviledged" — use the misspelled value.
- **Auto-cascades to linked items**: Labels set on Lakehouse, Warehouse, Datamart, SQLDatabase, or MirroredDatabase automatically cascade to their auto-provisioned linked items (e.g., SQLEndpoint).

### Label Name Resolution (NOT in Fabric API)

- **Fabric API only returns UUIDs**: There is no Fabric REST API endpoint to list available sensitivity labels or resolve UUIDs to names.
- **Label definitions live in Microsoft Purview**: Names, descriptions, priority, and classification levels are managed in Purview Information Protection, not Fabric.
- **Resolution via `fabio label list`**: Queries Microsoft Graph (`GET /beta/security/informationProtection/sensitivityLabels`) and returns all labels with `id`, `name`, `description` fields. Uses a dedicated Graph token (scope: `https://graph.microsoft.com/.default`).
- **Alternative via `az rest`**: `az rest --method GET --url "https://graph.microsoft.com/beta/security/informationProtection/sensitivityLabels" --resource "https://graph.microsoft.com"` — equivalent but requires manual token handling.
- **No admin role needed for listing**: Reading label definitions from Graph only requires `InformationProtection.Read` scope — not a Fabric Administrator role.
- **Requires M365 E5 + Purview**: The Graph endpoint returns 403 if the tenant does not have Microsoft Purview Information Protection configured or the user lacks the appropriate license.
- **Labels change infrequently**: The UUID→name mapping is stable (labels are rarely added/removed). Agents should cache the output of `fabio label list` rather than querying on every invocation.
- **Beta endpoint**: Uses `/beta/security/informationProtection/sensitivityLabels` because the v1.0 segment is not yet GA. Env override: `FABIO_GRAPH_SCOPE`.

### Agent Guardrail Pattern

The complete workflow for an AI agent implementing sensitivity-label-based guardrails:

1. **Get label mapping** (one-time or periodic): `fabio label list --query "data[].{id:id, name:name}"` → cache the UUID→name map
2. **Read item labels** (per operation): `fabio item list -w $WS -o json --query "data[?sensitivityLabel]"` or `fabio <type> show --id $ID --query "data.sensitivityLabel.id"`
3. **Classify**: Cross-reference the label UUID with the cached map to determine classification level
4. **Decide**: Block, escalate, or proceed based on classification (e.g., block writes to "Highly Confidential" items)
5. **Audit unlabeled**: `fabio item list -w $WS -o json --query "data[?!sensitivityLabel]"` to find governance gaps
6. **Remediate** (admin only): `fabio admin bulk-set-labels --content '{"items":[...],"labelId":"<uuid>"}'`

### fabio CLI Support

- **Label resolution**: `fabio label list` resolves UUIDs to names via Microsoft Graph (no az rest needed)
- **All create commands**: `--sensitivity-label <uuid>` flag on every item-type create command (50 commands total)
- **All list commands**: Dynamic `SENSITIVITY LABEL` column in table output when any item in the response has a label
- **JSON output**: Full `sensitivityLabel` object passes through in all JSON responses
- **JMESPath queries**: Filter by label presence (`data[?sensitivityLabel]`) or absence (`data[?!sensitivityLabel]`)
- **Admin bulk operations**: `fabio admin bulk-set-labels` and `fabio admin bulk-remove-labels`
- **Best-practice guide**: `fabio context best-practices sensitivity-labels` provides governance patterns and agent guardrail guidance

## Git Workspace Relations API Behaviors Discovered (Preview)

- **New endpoints**: `GET/POST /workspaces/{workspaceId}/git/workspaceRelations` and `DELETE /workspaces/{workspaceId}/git/workspaceRelations/{workspaceRelationId}`. Tag `WorkspaceRelations` in the Fabric REST spec. Models the "Branch out to workspace" base/branch linkage as a first-class, independently manageable relation (previously only implicit via `git branch-out`).
- **List response envelope**: `GET .../workspaceRelations` returns `{"value": [...]}` (standard array-field key), paginated the same way as other list endpoints — fabio's generic `client.get_list(path, "value", ...)` handles it with no special-casing.
- **`WorkspaceRelationType` enum**: `Base` | `Branch` | `RelatedWorkspace`. Only `Base`/`Branch` are valid values for `CreateWorkspaceRelationRequest` — `RelatedWorkspace` is a read-only/derived type returned by the server (e.g., to describe the reciprocal side of a relation) and is rejected by the create endpoint with `WorkspaceRelationInvalidType`. fabio's `git relation create --relation-type` clap `value_parser` only accepts `base`/`branch` (lowercase), mapped to PascalCase for the request body.
- **Relation is directional and typed from the caller's perspective**: creating a relation with `relationType: "Base"` on workspace A pointing at workspace B means "B is the base of A" (i.e., A is the branch); `relationType: "Branch"` means the reverse. There is no separate "target relation type" field — the type describes what the *related* workspace is relative to the calling workspace.
- **Mutual-exclusivity / integrity error codes**: `WorkspaceRelationAlreadyExists`, `WorkspaceRelationBidirectionalExists` (can't create both directions between the same pair), `WorkspaceRelationSelfReferencing` (workspace can't relate to itself), `WorkspaceRelationBaseIsBranch`/`WorkspaceRelationTargetHasBranches`/`WorkspaceRelationDifferentBase`/`WorkspaceRelationTypeNotBranch` (branch-tree shape constraints — a workspace can only have one base, and a base's branches must share consistent lineage), `WorkspaceRelationRootDirectoryMismatch` (git-connected workspaces in a relation must point at the same root directory in the repo), `WorkspaceRelationNotFound`/`WorkspaceNotInvolvedInRelation` (delete/lookup misses), `WorkspaceRelationInvalidArgument`. All pass through fabio's generic HTTP-status→`ErrorCode` mapping (400→`InvalidInput`, 404→`NotFound`, 409→`Conflict`) with the server's raw code/message surfaced in the error body — no new `ErrorCode` variants were needed.
- **Preview status**: No `?preview=true`/`?beta=true` query flag observed in the spec's example requests for these endpoints (unlike some other preview features) — the preview designation is documentation-only in the spec at this time. fabio's `git relation` command doc comments note "(Preview)" for agent visibility, but no query-parameter gating was added; if Fabric later requires a preview flag, add it to `git/relation.rs`'s URL construction.
- **fabio implementation**: `fabio git relation list|create|delete` in `src/commands/git/relation.rs`, wired into `git/mod.rs` as a `Relation(RelationCommand)` subcommand via `mod relation;` (the `git` command is a directory module).

## Fabric JSON Schema Conformance

Microsoft publishes authoritative JSON Schemas for Fabric item definitions and the
git-integration `.platform` file at **https://github.com/microsoft/json-schemas/tree/main/fabric**
(served publicly at `https://developer.microsoft.com/json-schemas/fabric/...`). Any
definition part fabio synthesizes that the schema marks `$schema`-required MUST include
a `$schema` URL at the latest matching published version and conform to the schema's
`required`/`properties`/`enum`.

### Repo layout (as of the audit)
- `fabric/item/<type>/definition/**/<version>/schema.json` — per-item, versioned. Item types WITH a published definition schema: CosmosDB, azureDatabricksStorage, dataAgent, eventSchemaSet, graphIndex, graphQuerySet, graphqlApi, map, metricSet, mirroredAzureDatabricksCatalog, mirroredCatalog, mlExperiment, mlModel, ontology, operationsAgents, orgapp, orgappaudience, plan, report, semanticModel, userDataFunction, variableLibrary, version.
- `fabric/gitIntegration/platformProperties/{2.0.0,2.1.0}/schema.json` — the `.platform` file. `2.1.0` adds an optional `metadata.sensitivityLabelId` (the ONLY delta from 2.0.0).
- `fabric/gitIntegration/schedules/1.0.0`, `fabric/common/*`, `fabric/pbip/*`.
- Item types WITHOUT a published schema here have NO conformance obligation: Notebook, DataPipeline, Eventstream, Reflex/Activator, KQL Queryset/Dashboard, GraphModel, SparkJobDefinition, Dataflow, MirroredDatabase, MountedDataFactory, CopyJob, etc.

### Audit findings + fixes (fabio ↔ MS schema)
- **`report/definitionProperties` — `$schema` is REQUIRED** (both 1.0.0 and 2.0.0; top-level `additionalProperties:false`; `required:[$schema,version,datasetReference]`). The `byConnection` shape differs by version: **1.x** = 6 fields (`connectionString`,`pbiServiceModelId`,`pbiModelVirtualServerName`,`pbiModelDatabaseName`,`name`,`connectionType`); **2.x** = ONLY `connectionString` (`additionalProperties:false`). fabio's `report create --dataset` binds by ID via `pbiModelDatabaseName`, which is the 1.x shape → it now emits the **1.0.0** `$schema` URL (`build_dataset_pbir`). **FIXED**: previously omitted `$schema` entirely. Live: create succeeds and **Fabric normalizes the stored pbir to 2.0.0** (rewrites `byConnection` to just `connectionString`).
- **`semanticModel/definitionProperties/1.0.0` — `$schema` is REQUIRED** (`required:[$schema,version]`, `additionalProperties:false`). fabio's `semantic-model create` now emits `$schema` (1.0.0) + `version` ("4.0" TMDL / "3.0" model.bim) in `definition.pbism` (`build_pbism`). **FIXED**: previously `{"version":...}` only. Live: create succeeds; Fabric normalizes the stored `version` (e.g. to "4.2").
- **`.platform` (platformProperties) — bumped 2.0.0 → 2.1.0** and now round-trips `metadata.sensitivityLabelId`. `parse_platform_file` reads it (previously silently dropped when importing Fabric Git Integration / fabric-cicd repos), `build_platform_json` emits it (and the 2.1.0 `$schema`) when present, and `deploy apply` applies it on create as a **fallback** when no `governance.metadata.json` sidecar label is present. fabio's own `deploy export` still writes labels to the governance sidecar (unchanged); the 2.1.0 field is the interop path for external repos. Live: `deploy export` emits 2.1.0 `.platform`; `deploy plan` re-parses cleanly (content-hash excludes `.platform`, so no spurious diffs).
- **CONFORMING already (no change needed)**: ontology `entityType`/`relationshipType`/`dataBinding`/`contextualization` (correct `$schema` 1.0.0 + consts/enums), operations-agent `Configurations.json` (1.0.0, read-modify-write only), report deploy transform (`transform_report_pbir_bypath` preserves the source `$schema`). Pass-through user files (variableLibrary parts, map.json, graphql schema, mirrored catalogs, eventSchemaSet) carry conformance responsibility on the user, not fabio.
- **Not applicable**: MLModel/MLExperiment are SHELL_ONLY (no getDefinition/updateDefinition on the REST API); the MS `mlModel/mlExperiment` schemas describe a Git-export `dependencies` shape, not a REST payload.

### Rule for new code
When adding any command that SYNTHESIZES a Fabric definition part (not a pass-through of a user file), check `microsoft/json-schemas/fabric/item/<type>/...` for a published schema. If it exists and marks `$schema` required, emit the latest matching `$schema` URL and conform field-for-field. Add a pure builder + a unit test asserting the `$schema` and required fields (see `build_dataset_pbir`, `build_pbism`, `build_platform_json`).

## Power BI Project (PBIP) / PBIR Report Support

### PBIR report authoring — page/visual read-modify-write + scaffold (live-confirmed)

Reports have no XMLA/TOM surface; fabio authors them the same way it authors semantic models — a definition read-modify-write over the item API (`getDefinition` → edit the PBIR parts → `updateDefinition`), plus a from-scratch scaffold. Ground-truthed against a real 2-page portal-authored PBIR report. Module: `src/commands/report_def.rs` (wired into `report.rs` via `#[path]`, alias `authoring`); the definition body shape is identical to semantic models (`{definition:{parts:[{path,payload,payloadType:"InlineBase64"}]}}`).

- **Exact PBIR shapes (from a live export)**: `definition/version.json` = `{$schema versionMetadata/1.0.0, version:"2.0.0"}` (the version field is dotted-numeric, NOT the `4.0` from definition.pbir). `definition/pages/pages.json` = `{$schema pagesMetadata/1.1.0, pageOrder:[...], activePageName}`. `page.json` = `{$schema page/2.1.0, name (== folder), displayName, displayOption:"FitToPage", height:720, width:1280, objects?}` — small and scaffoldable. `visual.json` = `{$schema visualContainer/2.11.0, name (== folder), position:{x,y,z,height,width}, visual:{visualType, query?, objects?, visualContainerObjects?, drillFilterOtherVisuals}}`. A textbox's content is `visual.objects.general[0].properties.paragraphs[].textRuns[].value`; a data-bound visual's binding is `visual.query.queryState.<role>.projections[].{field, queryRef}`, where `field` is a `Column` (`{Column:{Expression:{SourceRef:{Entity}},Property}}`, queryRef `Table.Column`), an `Aggregation` (`{Aggregation:{Expression:{Column:…},Function:N}}`, queryRef `Sum(Table.Column)`; Function 0=Sum,1=Avg,2=Min,3=Max,4=Count,5=CountNonNull), or a `Measure` (`{Measure:{Expression:{SourceRef:{Entity}},Property}}`, queryRef `Table.Name`). Roles by visual type: card→`Values`; bar/column/line/pie→`Category`+`Y`; table/slicer→a single `Values` well; textbox→no query. A visual title is `visual.visualContainerObjects.title[0].properties.text.expr.Literal.Value` = `'<title>'`.
- **`list-pages` / `list-visuals`** — read-only introspection over `getDefinition` (`{name,displayName,visualCount,active}` / `{page,name,visualType,title,x/y/w/h}`); the agent-native way to understand a report before editing.
- **`add-page` / `delete-page` / `rename-page` / `set-active-page`** — RMW page authoring. `add-page` creates `definition/pages/<name>/page.json` (name defaults to a generated 20-hex, like Fabric) and registers it in `pages.json` (pageOrder + optional activePageName); `delete-page` drops the folder + deregisters it, repointing the active page, and refuses to delete the LAST page (`INVALID_INPUT`). A PBIR-Legacy report (single `report.json`, detected by the absence of `definition/pages/`) is rejected with a convert-first hint.
- **`add-visual` / `delete-visual`** — build a schema-conformant `visual.json` from a compact CLI spec: `--type <visualType> [--title] [--text] [--category Table.Column] [--measure <field>…]`. Field parsing (`parse_field_spec`) accepts `Table.Column`, `Sum/Avg/Min/Max/Count/CountNonNull(Table.Column)`, or `Measure(Table.Name)`; a bare `Table.Column` in a measure role auto-Sums. z-order = existing visuals + 1. **LIVE-PROVEN to render**: a report built with a textbox + a Sum card + a category/measure bar chart EXPORTED to a valid PDF (the export flow renders every visual — a malformed query/structure fails it).
- **`report scaffold --name --spec <json> --dataset <id> [--out <folder>] [--description]`** — generate a COMPLETE PBIR report (`definition.pbir` byConnection binding + `version.json` + `report.json` + a bundled base theme resource + one folder per page + one `visual.json` per visual + `pages.json`) from a compact spec `{"pages":[{"displayName","name"?,"active"?,"visuals":[{"type",...}]}]}`. `--out` writes the folder (validated cleanly by `report validate`); without it, creates the report via `POST /reports`. **The from-scratch `report.json` MUST carry `layoutOptimization:"None"` AND a resolvable `themeCollection`** — the API rejects a report.json missing either (`Required properties are missing … layoutOptimization, themeCollection`), and a `themeCollection.baseTheme` needs `name`+`reportVersionAtImport`+`type:"SharedResources"` PLUS a matching `resourcePackages` entry AND the actual theme JSON file — so scaffold bundles a minimal `StaticResources/SharedResources/BaseThemes/fabioTheme.json`. Live-verified: a 2-page/4-visual scaffold validates offline and, created, exports to PDF. **Creating a report with a placeholder/nonexistent `semanticmodelid` fails** (`PowerBIEntityNotFound`) — the byConnection must reference a real model.
- All mutations overwrite the definition → `mutates:true`/`destructive:true`, `--dry-run` guarded; unknown page/visual → `NOT_FOUND`, duplicate → `CONFLICT`. Pure helpers (`build_page_json`, `update_pages_json`, `parse_field_spec`, `build_visual_json`, `scaffold_parts`, plus the plumbing) are unit-tested (18 tests); the page/visual/scaffold lifecycles are live-validated (`report_page_authoring_lifecycle`, `report_visual_authoring_lifecycle`, `report_scaffold_lifecycle`) including PDF-export render proofs. Verified every edit round-trips and re-validates cleanly (pages.json integrity preserved).

### Deepened offline `report validate` (cross-reference / naming / size)

`report validate` was extended beyond structural + `$schema`-presence checks to catch broken/silently-ignored reports (all offline, no runtime deps): cross-reference integrity (`ACTIVE_PAGE_NOT_FOUND`, `DANGLING_PAGE_ORDER`, `PAGE_NOT_IN_ORDER`, `DEFAULT_PAGE_NOT_FOUND`, `DANGLING_BOOKMARK`), naming convention (`INVALID_OBJECT_NAME` — a page/visual/bookmark folder name must be word chars or hyphens else Desktop ignores it; `PAGE_NAME_MISMATCH`/`VISUAL_NAME_MISMATCH`; `DUPLICATE_PAGE_NAME`/`DUPLICATE_VISUAL_NAME` errors), service size limits (`TOO_MANY_PAGES`/`TOO_MANY_VISUALS` — 1000 each), version-format (`VERSION_FORMAT`), and byConnection deploy-readiness (`BYCONNECTION_MISSING_MODEL_ID` — the connectionString should carry `semanticmodelid=`). Validated against the real 2-page portal report (57 checks, zero findings — a well-formed report stays clean).

Microsoft documents the plain-text Power BI Project format at
<https://learn.microsoft.com/power-bi/developer/projects/projects-overview>
(+ `projects-report`, `projects-dataset`). It is the format coding agents should
generate/edit. fabio adds first-class support for validating and creating these.

### Format recap (what agents produce)
- **PBIP root**: `<name>.Report/`, `<name>.SemanticModel/`, `<name>.pbip` (pointer), `.gitignore`.
- **Report** (`.Report/`): required `definition.pbir` (`$schema` + `version` + `datasetReference` with `byPath` XOR `byConnection`), plus EITHER `report.json` (PBIR-Legacy, version 1.0) OR a `definition/` folder (PBIR enhanced, version 4.0+): `definition/report.json`, `definition/version.json`, `definition/pages/pages.json` (optional), `definition/pages/<page>/page.json` (required per page), `definition/pages/<page>/visuals/<visual>/visual.json` (required per visual), optional `bookmarks/`, `reportExtensions.json` (report-level measures). Every PBIR JSON carries its own `$schema`.
- **byPath vs byConnection**: Git Integration exports `byPath` (relative path to the `.SemanticModel`). Deploying via the REST API REQUIRES `byConnection` (a `connectionString` with `semanticmodelid=<id>`, or the 6-field v1 form). fabio deploy already rewrites `definition.pbir` byPath→byConnection.
- **`.pbi/`** (localSettings.json, cache.abf) is git-ignored user state — never a definition part.
- PBIR is preview; at GA it becomes the ONLY report format (PBIR-Legacy retired).

### fabio commands
- **`fabio report validate --source <path>`** — OFFLINE structural + `$schema` validation. Accepts a `.Report` folder, a `definition.pbir` file, or a PBIP root (validates each `*.Report`). Checks: definition.pbir present + valid JSON; `$schema` (warn if missing — Fabric is lenient but MS marks it required); `version`; `datasetReference` has exactly one of byPath/byConnection (byPath → warning that create needs byConnection, and the target path is resolved); format detection (PBIR vs PBIR-Legacy); required PBIR files (`definition/report.json`, `version.json`, `pages/` with ≥1 `page.json`, each `visual.json`); version/format compatibility (version 1.0 with a `definition/` folder → error). Emits `{status, report|reports, summary}` with machine-readable `code`s (`MISSING_PBIR`, `MISSING_REQUIRED`, `INVALID_JSON`, `VERSION_FORMAT_MISMATCH`, `BYPATH_NEEDS_BYCONNECTION`, …); exits non-zero when invalid. Live-validated on a real 54-check exported PBIR report.
- **`fabio report create --definition <folder>`** — creates a FULL PBIR report (all pages/visuals) from a folder, not just a single `definition.pbir`. Gathers every file recursively (excluding `.platform`, `.pbi/`, `.children/`, and deploy sidecars), validates first (clear error instead of an opaque API rejection), and posts the parts. With `--dataset`, rebinds the folder's `definition.pbir` to that model by connection (so a byPath-referenced generated report can bind to a concrete deployed model at create time). Previously only `deploy` could push a full PBIR tree (and it required `.platform` scaffolding). Live-validated: export → validate → create-from-folder → byte-identical PDF render.
- Pure helpers `validate_report_folder`, `validate`, `gather_report_parts`, `rebind_pbir_part` in `src/commands/report_pbir.rs` are unit-tested; e2e in `tests/e2e_report.rs` (`report_validate_pbir_folder_offline`, `report_validate_and_create_from_folder_lifecycle`).

### Deploy synthesis of a raw Desktop PBIP (no `.platform`)
Power BI Desktop saves a PBIP as plain `<name>.Report` / `<name>.SemanticModel`
folders WITHOUT the Git-integration `.platform` sidecar (that file is only added
by Fabric Git Integration or fabric-cicd). `fabio deploy plan/apply/validate`
now discover such folders directly:
- `synthesize_platform_metadata(path, dir_name)` (in `deploy/platform.rs`) infers
  the item from the folder-name suffix: `<name>.Report` → (Report, entry file
  `definition.pbir`), `<name>.SemanticModel` → (SemanticModel, entry file
  `definition.pbism`). It returns `Some(..)` ONLY when the suffix maps to one of
  these two PBIP types AND the required entry-point definition file exists on
  disk (and the base name is non-empty). Any other folder returns `None` and is
  recursed into as a plain workspace folder — an arbitrary directory is never
  misclassified as an item.
- The synthesized `PlatformMetadata` has `logical_id: None` (no authored
  logicalId exists), so rename tracking is unavailable — `deploy plan` emits a
  `"… has no logicalId in .platform — rename tracking won't work"` warning, and
  items match deployed items by `(type, name)`.
- Report→model binding still works WITHOUT modifying the resolver: the model
  deploys first (SemanticModel precedes Report in `DEPLOY_ORDER`) and is
  registered in the name→id map; the report's `definition.pbir` byConnection
  carries `initial catalog=<model_name>` (v2 PBIR), which
  `resolve_report_byconnection_model_id` rewrites to the newly-created model's
  `semanticmodelid`. (v1 PBIR-Legacy, which sets only `pbiModelDatabaseName`, is
  not name-rebound — but Desktop PBIP emits v2.)
- `.pbi/` Desktop user state is excluded from definition parts via the existing
  `read_parts_recursive` skip; the root `<name>.pbip` pointer and `.gitignore`
  are files (not item dirs) and are ignored by discovery.
- Live-validated: export `SalesReport` + `sales_semantic_model` → delete every
  `.platform` → `deploy plan` discovers/types both (with the no-logicalId
  warning) → `deploy apply` to a fresh workspace creates both AND the deployed
  report's `semanticmodelid` matches the newly-created model's id.
- Pure `synthesize_platform_metadata` + a `parse_source_directory` discovery test
  are unit-tested in `platform.rs`; e2e `deploy_plan_raw_pbip_without_platform_is_discovered`
  in `tests/e2e_deploy.rs`.

### PBIR body-schema conformance is INFEASIBLE offline (Fabric emits unpublished `$schema` versions)

`report validate` performs **structural + `$schema`-presence** checks, NOT
per-property JSON-Schema conformance. A spike to add full offline JSON-Schema
conformance (validating every PBIR file against Microsoft's published schemas at
`github.com/microsoft/json-schemas`) established that **body-file conformance is
impossible offline**, and only the stable `definitionProperties` schemas could be
validated:

- **Real Fabric reports declare body-schema versions that do NOT exist upstream.**
  A live export (workspace `fabio-e2e-dest`, report `SalesReport`) declares, in
  its definition files:
  - `definition/report.json` → `report/definition/report/**3.3.0**` (upstream max: 3.3.0 — OK)
  - `definition/pages/<p>/page.json` → `page/**2.1.0**` (upstream max: 2.1.0 — OK)
  - `definition/pages/<p>/visuals/<v>/visual.json` → `visualContainer/**2.11.0**`
    — **upstream max is 2.9.0**; `2.11.0` is a **404** in the published repo AND
    at `developer.microsoft.com`.
  - `definition/pages/pages.json` → `pagesMetadata/1.1.0`;
    `definition/version.json` → `versionMetadata/1.0.0`.
  So Fabric's runtime emits `$schema` URLs **ahead of** (or disconnected from) the
  published `microsoft/json-schemas` repo. Any vendored body schema will therefore
  never match a real file's declared version → the file is skipped, so real
  reports get **zero** body conformance. Falling back to the latest *published*
  version (e.g. validate a `2.11.0` visual against vendored `2.9.0`) is WORSE:
  every body schema is `additionalProperties: false`, and 2.9→2.11 adds
  properties, so a valid real report would emit **false** `SCHEMA_VIOLATION`
  errors on the newer properties.
- **Only `definitionProperties` is stable + published + declared by real files.**
  `definition.pbir` declares `report/definitionProperties/2.0.0` (upstream has
  exactly `1.0.0`, `2.0.0`) and a real `definition.pbir` **conforms cleanly**
  (0 errors) against the vendored 2.0.0 schema. `definition.pbism` declares
  `semanticModel/definitionProperties/1.0.0` (the only published version).
  These are the files fabio itself emits and agents hand-author — but full
  conformance on them adds only strictness (unknown-property / type checks) over
  the existing structural checks (`MISSING_VERSION`, `MISSING/AMBIGUOUS_DATASET_REFERENCE`,
  `BYPATH_NEEDS_BYCONNECTION`), which was judged not worth promoting the
  `jsonschema` crate from a dev-dependency to a **runtime** dependency (it pulls
  `fraction`, `num-bigint`, `fancy-regex`, `ahash`, `referencing`, …).
- **Implementation notes (for any future retry):** the vendored-schema retriever
  approach works — `jsonschema` (already a dev-dep) validates offline via a custom
  `Retrieve` impl over an in-memory `HashMap<url, Value>`, keying each doc by both
  its `SCHEMA_BASE+rel` URL and its `$id` (embedded schemas are fetched at
  `schema-embedded.json` but self-identify as `schema.embedded.json`). One upstream
  wart: some schemas (e.g. `bookmark/1.0.0`) use generic-style `definitions` keys
  containing `<`/`>` (`DecomposedTree<QueryExpressionContainer>`) which are invalid
  URI-fragment characters — a strict `$ref` URI parser rejects them; percent-encode
  `<`→`%3C`/`>`→`%3E` in `$ref` values (JSON-Pointer semantics are preserved). The
  full transitive `$ref` closure of the report/semantic-model definition schemas is
  only ~385 KB raw / ~41 KB gzip (largest single file `semanticQuery` ~72 KB), so
  size was never the blocker — the version-drift mismatch is.

**Conclusion:** closed as "won't implement". Structural + `$schema`-presence
validation stays; per-property conformance is not viable until Fabric's emitted
body-schema versions are published in `microsoft/json-schemas` in lockstep.

### Known gaps / roadmap (not yet implemented)
- Report scaffolding from a compact spec (pages/visuals) — emit schema-conformant PBIR from a high-level agent description.

## Analysis Services specs → fabio surface (semantic-model introspection)

Fabric/Power BI Premium tabular semantic models ARE Analysis Services tabular
models (compat level 1200+), so they inherit the AS reference specs
(https://learn.microsoft.com/analysis-services/analysis-services-references).
Mapping to what fabio (a REST CLI) can reach:

| AS spec | Fabric relation | fabio surface |
|---|---|---|
| **TMSL** (`model.bim`, JSON) | semantic model definition (TMSL format, version 1.0) | `semantic-model create/update-definition --file model.bim` |
| **TMDL** (per-object folder) | semantic model definition (version 4.0+) | `--file *.tmdl`; deploy handles `definition/` folder |
| **DAX** | query language | `semantic-model query --dax` (Power BI `executeQueries` REST) |
| **Schema Rowsets** (`TMSCHEMA_*`/`DISCOVER_*` DMVs) | model metadata | `semantic-model list-tables/list-columns/list-measures/list-relationships` via DAX `INFO.VIEW.*` |
| **Power Query M** | mashup/queries | `dataflow execute-query --mashup` |
| **XMLA / TOM / AMO / ADOMD.NET** | SOAP protocol + .NET client libs | NOT reachable from a Rust REST CLI (need an AS client); fabio uses the Power BI REST API instead |
| **MDX** | multidimensional query | N/A — Fabric semantic models are tabular, not multidimensional |

### Schema introspection via DAX `INFO.VIEW.*` (live-verified)
- **`INFO.VIEW.TABLES()` / `COLUMNS()` / `MEASURES()` / `RELATIONSHIPS()` WORK** through the Power BI `executeQueries` endpoint (the standard `semantic-model query` path). They return readable model metadata WITHOUT fetching/parsing the TMDL/TMSL definition. Backs `semantic-model list-tables/list-columns/list-measures/list-relationships`.
- **The raw `INFO.TABLES()` / `INFO.COLUMNS()` / etc. FAIL** over `executeQueries` (HTTP 400 `DatasetExecuteQueriesError`) — they return columns/types that the REST query serializer rejects. Always use the `INFO.VIEW.*` variants (added 2024, designed for readability).
- Result columns come back DAX-bracketed (`[Name]`, `[StorageMode]`, …); fabio strips the brackets (`strip_bracket_keys`) so output keys are agent-friendly (`Name`, `StorageMode`). Empty results (e.g. a model with no measures/relationships) render as a clean `{"data":[],"count":0}`.
- Rich metadata surfaced: tables (StorageMode incl. `Direct Lake`, DataCategory, IsHidden, Expression, LineageTag), columns (DataType, SummarizeBy, FormatString, SourceColumn, IsKey/IsUnique/IsNullable), measures (Expression, FormatString, DisplayFolder, State), relationships (From/To table+column, Cardinality, CrossFilteringBehavior, IsActive).
- Pure helper `strip_bracket_keys` in `src/commands/semantic_model/operations.rs` is unit-tested; the full create→introspect(tables/columns/measures/relationships)→delete loop is live-validated in `tests/e2e_semantic_model.rs` (`semantic_model_schema_introspection_lifecycle`).

### Enhanced/granular refresh + lifecycle (TMSL refresh over REST — implemented)
- `semantic-model refresh` maps the TMSL `refresh` command's granular options onto the Power BI enhanced-refresh API (`POST /datasets/{id}/refreshes`). Basic refresh sends `{type}`; adding `--objects` (JSON array of `{table, partition?}`), `--commit-mode` (transactional|partialBatch), `--max-parallelism`, or `--retry-count` produces an ENHANCED-API refresh (`refresh-status` reports `refreshType: ViaEnhancedApi` vs `DirectLakeFraming`/`ViaApi`). `--objects` refreshes specific tables/partitions (e.g. reframe one Direct Lake table, or refresh one incremental partition). Live-verified: a granular `--objects '[{"table":"Sales"}]'` on the Direct Lake model registered as `ViaEnhancedApi`.
- **Lifecycle**: `refresh-status` returns each refresh's `requestId` (+ `extendedStatus`, `refreshAttempts`). **`semantic-model refresh-details --refresh-id <requestId>`** (`GET /datasets/{id}/refreshes/{requestId}`) returns per-request enhanced detail — `type`, `commitMode`, `status`, `currentRefreshType`, `numberOfAttempts`, and OBJECT-LEVEL status (`objects: [{table, partition, status}]`). **`semantic-model cancel-refresh --refresh-id <requestId>`** (`DELETE /datasets/{id}/refreshes/{requestId}`) cancels an in-progress enhanced refresh (`--dry-run`-guarded, `destructive: true` — it kills a running job); cancelling a completed job returns a clean 409 `CONFLICT` ("has status 'Completed' and cannot be cancelled"). Live-verified: trigger → refresh-details (object-level status) → cancel (`cancellation_requested` while running).
- The pure body builder `build_refresh_body` + validators `parse_refresh_objects`/`normalize_commit_mode` are unit-tested; the enhanced body + validation errors are asserted via `--dry-run`, and the trigger→details→cancel loop is live-validated (`semantic_model_enhanced_refresh_lifecycle`).

### Scheduled (automatic) refresh — Power BI `refreshSchedule`
- **`semantic-model get-refresh-schedule`** (`GET .../refreshSchedule`) and **`update-refresh-schedule`** (`PATCH .../refreshSchedule`) configure automatic refresh for import/Direct Lake models. Body shape: `{"value":{"days":[weekday names],"times":["HH:00"/"HH:30"],"enabled":bool,"localTimeZoneId":str,"notifyOption":NoNotification|MailOnFailure|MailOnCompletion}}`. fabio exposes typed flags (`--enabled/--days/--times/--local-time-zone-id/--notify-option`); only provided fields are PATCHed (partial update).
- **Two live-learned API constraints, enforced client-side with clear hints**: (1) times MUST be on the full or half hour (`HH:00`/`HH:30`) — a `07:15` PATCH returns "Refresh schedule time must be full or half hour"; (2) **disabling must be sent ALONE** — `{"value":{"enabled":false,"times":[]}}` returns "Refresh schedule disable should not modify other settings", so fabio sends ONLY `{"value":{"enabled":false}}` when `--enabled false` and refuses `--enabled false` combined with other flags.
- `directQueryRefreshSchedule` is a SEPARATE endpoint (different body: `frequency`/`days`/`times`, no `enabled`/`notifyOption`) that only works on DirectQuery/Live-Connection models (returns "This API can only be called on a DirectQuery or Live Connection dataset" on import/Direct Lake). Reach it via `fabio rest call --api powerbi` when needed.
- Pure `build_schedule_body` + validators `validate_schedule_time`/`normalize_days`/`normalize_notify_option` are unit-tested; the get→enable→verify→disable loop is live-validated (`semantic_model_refresh_schedule_lifecycle`).

### Folder-based model create (full multi-file TMDL — implemented)
- A real TMDL semantic model is a FOLDER (`definition.pbism` + `definition/{model,database,expressions}.tmdl` + `definition/tables/*.tmdl` + optional relationships/cultures/roles), but `semantic-model create --file` only sends ONE file. **`semantic-model create --definition <folder>`** gathers the whole folder recursively (excluding `.platform`, `.pbi/`, and deploy sidecars) and creates the model — the way a multi-file TMDL model ships (previously only `deploy` could push it, and only with `.platform` scaffolding). Validated first (`validate_model_folder`: needs `definition.pbism` + a model body — `model.bim` or `definition/model.tmdl`). Pure `gather_model_parts`/`validate_model_folder`/`build_single_file_parts` are unit-tested; the export→create-from-folder→introspect→delete loop is live-validated (`semantic_model_create_from_tmdl_folder_lifecycle`). This is the semantic-model analog of `report create --definition <folder>` (PBIR).

### Dataset gateway binding (Power BI) + non-reachable dataset ops
- **`semantic-model get-bound-gateway-datasources`** (`GET .../Default.GetBoundGatewayDatasources`) lists the gateway data sources bound to a model — read-only, live-verified (returns `{value:[]}` for a cloud/Direct Lake model with no gateway sources). **`semantic-model bind-to-gateway --gateway-id <id> [--datasource-ids a,b]`** (`POST .../Default.BindToGateway`, body `{gatewayObjectId, datasourceObjectIds?}`) binds an import model's sources to an on-premises/VNet gateway; `--dry-run`-guarded; pure `build_bind_body` unit-tested. The bind HAPPY-PATH needs an actual gateway + gateway-eligible data sources — on a cloud/Direct Lake model it is a harmless no-op (returns `null`; the model's binding is unchanged and it stays queryable). Mirrors the existing `bind-connection`/`unbind-connection` pair.
- **NOT added (probed, not cleanly reachable/valuable on this tenant)**: `Default.DiscoverGateways` consistently returns 401 (needs gateway-admin permission and a gateway-eligible model); `executeQueries` with `impersonatedUserName` (RLS-as-user testing) returns 404 `PowerBIEntityNotFound` even for the caller's own UPN unless the model has RLS roles defined — shipping an unvalidatable RLS flag was declined; `queryScaleOut/syncStatus` returns `StorageModeNotSupported` (Premium scale-out read replicas are not applicable to Direct Lake/import here). `directQueryRefreshSchedule` is DirectQuery/Live-only (import/Direct Lake use `refreshSchedule`). All remain reachable via `fabio rest call --api powerbi` for users whose models/permissions support them.

### Deferred (REST-reachable but not yet implemented)
- **TMSL command execution** (createOrReplace/alter/backup/restore/synchronize) and **TOM editing** require an XMLA/AS client — out of scope for a REST CLI (fabio edits definitions via the Fabric items `updateDefinition` API instead).

## Item Definition Part Requirements & Offline Validation (live-verified)

Ground-truthed live against the tenant by creating items, capturing `getDefinition`, and
round-tripping `updateDefinition`. Source of truth: `src/commands/context/data/agent/definition_requirements.json`
(loaded by `src/definition_spec.rs`), which powers `fabio item validate-definition`,
definition-authoring error hints, and the `definition_requirements` block merged into
`fabio context schema <Type>`.

### Canonical part paths differ from some fabio emitters — Fabric is LENIENT
- The Fabric `updateDefinition` API tolerates alias part filenames: sending `CopyJobV1.json`
  (instead of the canonical `copyjob-content.json`) or `dataflow.json` (instead of the canonical
  `queryMetadata.json`) is accepted and its content is parsed/validated — but `getDefinition`
  (and Git-integration export / `deploy`) always return the CANONICAL paths. Proven by sending
  deliberately invalid content under each alias: Fabric returned the SAME JSON-parse error under
  both the alias and the canonical path, so both are read.
- **CopyJob**: canonical part is `copyjob-content.json` = `{"properties":{"jobMode":"Batch"},"activities":[]}`.
- **Dataflow**: canonical parts are `queryMetadata.json` (settings: `{"formatVersion":"202502","computeEngineSettings":{"allowFastCopy":false},"name":null,"allowNativeQueries":false}`) **+** `mashup.pq` (the Power Query M script, starts `section Section1;`). `queryMetadata.json` is REQUIRED — sending only `mashup.pq` fails (`Unexpected character encountered while parsing value: s`, i.e. Fabric tried to JSON-parse the M script). A full 2-part envelope round-trips cleanly.
- **SparkJobDefinition**: the part FILENAME is `SparkJobDefinitionV1.json` but the `definitionFormat` is `SparkJobDefinitionV2` — do not confuse them. Content = `{"executableFile","defaultLakehouseArtifactId","mainClass","additionalLakehouseIds":[],"retryPolicy","commandLineArguments","additionalLibraryUris","language","environmentArtifactId"}`.
- **DataPipeline**: `pipeline-content.json` = `{"properties":{"activities":[...]}}` (empty: `{"properties":{"activities":[]}}`).

### fabio alignment fixes (align emitters with Fabric)
- `copy-job update-definition` now emits `copyjob-content.json` (was `CopyJobV1.json`).
- `dataflow update-definition` was effectively a NO-OP for real content: it wrapped the input as a
  single `dataflow.json` part, which Fabric parsed but IGNORED (the canonical `queryMetadata.json` +
  `mashup.pq` were left unchanged). It now uses the shared `definition_spec::build_update_definition_body`,
  which PASSES THROUGH a full envelope (`{"definition":{"parts":[...]}}` / `{"parts":[...]}`) verbatim —
  so the reliable pattern is `get-definition` → edit parts → `update-definition --file <envelope.json>`.
  A single raw file still wraps under the type's canonical part path. Applied to `copy-job`,
  `dataflow`, and `spark-job-definition`; the other type-specific `update-definition` commands already
  emit their canonical single part.

### Offline validator (`fabio item validate-definition`)
- Read-only, no API call. Inputs: `--file` (JSON envelope), `--definition` (inline JSON), or `--dir`
  (a folder of parts assembled into an envelope). `--type <T>` enables per-type canonical-part checks.
- Universal envelope rules are ERRORS (deterministic, zero false positives on real definitions):
  `MISSING_PARTS`, `EMPTY_PARTS`, `MISSING_PART_PATH`, `MISSING_PAYLOAD_TYPE`/`INVALID_PAYLOAD_TYPE`
  (only `InlineBase64` is valid), `MISSING_PAYLOAD`, `INVALID_BASE64`, `INVALID_JSON_PART`,
  `DUPLICATE_PART`. Per-type canonical-part gaps are WARNINGS (`MISSING_CANONICAL_PART`,
  `MISSING_ONE_OF`, `UNKNOWN_ITEM_TYPE`, `PLATFORM_MISSING_METADATA`) — because Fabric tolerates
  aliases — promoted to failures with `--strict`. Verified `--strict` clean (0 warnings) against real
  exported CopyJob/Dataflow/DataPipeline/SparkJobDefinition/Notebook folders.

## SQL Audit predicate filtering (warehouse) + CMK capacity governance — live-verified

Two small consistency additions aligned with GA blog features (Aug 2026):

- **`warehouse update-audit-settings --predicate-expression`** — the SQL Audit
  Predicate Filtering GA applies to Warehouse too, but the flag existed only on
  `sql-endpoint` / `sql-database`. Added to warehouse for parity: it sets a
  top-level `predicateExpression` (camelCase) in the
  `PATCH /workspaces/{ws}/warehouses/{id}/settings/sqlAudit` body — same field
  name and placement as the other two surfaces. Live note: a correctly-formed
  request may return `403 FORBIDDEN InsufficientScopes` — writing SQL audit
  settings needs Contributor+ AND an elevated audit scope beyond the default
  `az login` token (the `GET` read works; the `PATCH` is scope-gated). A 403
  (authorization) vs 400 (bad request) confirms the body shape is accepted.
- **Audit predicate contract applies to Warehouse, SQL endpoint, and SQL Database**:
  `predicateExpression` is returned by get-audit-settings and accepted by
  update-audit-settings. Send only the predicate expression, without the `WHERE`
  keyword; maximum length is 3,000 characters. On first enable, omission means no
  predicate; on later updates, omission preserves the current predicate; an empty
  string removes it. `action_id` and `class_type` compare only to numeric values,
  and string comparisons do not perform implicit conversion.
- **SQL endpoint refresh timeout is bounded at 24 hours**: `refresh-metadata
  --timeout` defaults server-side to 15 minutes and accepts at most 24 hours.
  fabio rejects larger equivalent durations across Seconds/Minutes/Hours/Days
  before sending the request.
- **Semantic model definition purge is explicit**: Semantic model create with a
  definition and `updateDefinition` accept `options.allowPurgeData` (default
  false). Use `semantic-model create/update-definition --allow-purge-data` only
  when applying the definition may require incompatible model data to be
  cleared; refresh the model afterward to reload data.
- **`admin list-workspaces --capacity-id`** — the CMK tenant-governance API
  documents `GET /admin/workspaces?include=encryption&capacityId={id}` to scope
  the encryption audit to one capacity. Added as `--capacity-id` alongside the
  existing `--include` / `--encryption-status`. Live-verified: `--capacity-id`
  narrowed the listing to 46 workspaces (all matching the capacity) vs 61
  unfiltered — the filter is applied server-side.

## `query --via-mcp` execution backend + `execute_query` result shape — live-verified

`warehouse query --via-mcp` and `sql-endpoint query --via-mcp` route the T-SQL
through the remote Fabric DW MCP server's `execute_query` tool (via the generic
`McpClient`) instead of a direct native-TDS connection. Shared impl:
`src/commands/sql_mcp.rs`.

- **Auth win**: `--via-mcp` uses `client.require_auth()` — the **Fabric** token
  (`api.fabric.microsoft.com`), the same token every other fabio command uses — so
  it needs NO separate `database.windows.net`-audience token
  (`FABIO_SQL_ACCESS_TOKEN`) and no outbound TCP 1433. Live-verified: a `SELECT`
  succeeded with only the Fabric token present.
- **`execute_query` result shape** (live `tools/call`): `content` is an array of
  MCP blocks —
  1. a `resource` block: `{"type":"resource","resource":{"uri":"fabric://…/query-results/<guid>.csv","mimeType":"text/csv","text":"<CSV>"}}` — the result set as CSV (CRLF line endings, header row + data rows);
  2. a `text` block: `{"type":"text","text":"Query returned N rows."}` — a summary.
  fabio parses the CSV into the SAME list-of-objects envelope the TDS path produces
  (`{"data":[{col:val,…}],"count":N}`), so `--via-mcp` is a drop-in for `query`.
- **Values are strings (untyped)**: because results come back as CSV, every value is
  a string — e.g. `Amount` is `"100"` via `--via-mcp` vs the integer `100` over
  native TDS. The list shape is identical; only value types differ. This is the one
  documented behavioral difference (native TDS is richer: typed values, plus
  `plan`/`queries-*`/`statistics-*`, which the single-tool MCP path has no equivalent
  for).
- **Empty result set** → CSV with only a header row → `{"data":[],"count":0}` (matches
  TDS). **DDL/DML** (no result set) → rendered as `{"status":"executed","message":…}`
  from the server's text summary.
- **SQL errors come back as a tool RESULT with `isError:true`** (NOT a JSON-RPC
  error): the `text` block carries e.g. `Error -32002: Invalid object name
  'dbo.NoSuchTable'.`. fabio surfaces it as an `API_ERROR` with a hint to review the
  T-SQL or drop `--via-mcp`.
- **Tool name resolution**: prefers `execute_query` (live) / `executeSQL` (docs);
  falls back to the sole tool if a single-tool server renamed it.

## Warehouse COPY INTO bulk ingestion (`warehouse copy-into`) — live-verified

`fabio warehouse copy-into` generates and runs a Fabric `COPY INTO` statement over
the same native-TDS path as `warehouse query`. It completes the authoring loop with
`list-tables`/`describe-table` (create table → COPY INTO → validate).

- **Append-only mutation, NOT destructive**: COPY INTO inserts rows; it never
  truncates/overwrites. Annotated `mutates: true`, `destructive: false`. It is
  `--dry-run` guarded and `--readonly` blocks execution (the TDS path bypasses the
  HTTP client's readonly guard, so `copy-into` enforces `cli.readonly` itself, AFTER
  the dry-run guard so a read-only preview is still allowed).
- **Source must be HTTPS Azure storage / OneLake**: `validate_copy_into_source`
  requires `https://` and a host ending in `.dfs.core.windows.net`,
  `.blob.core.windows.net`, or `.fabric.microsoft.com` (OneLake). Plaintext `http://`,
  embedded userinfo (`user:pass@host`), and non-storage hosts are rejected before any
  network call.
- **OneLake as a COPY INTO source works with Entra passthrough** — live-verified:
  loaded `https://onelake.dfs.fabric.microsoft.com/{workspaceId}/{lakehouseId}/Files/
  <path>/file.csv` into a warehouse table with NO `--sas-token` (the warehouse engine
  used the executing user's Entra identity, which had lakehouse access). `--first-row 2`
  correctly skipped the CSV header (West=100+75=175 over 2 rows, East=250 over 1 row).
- **File types**: `CSV` and `PARQUET` (case-insensitive → normalized). CSV-only
  options (`FIELDTERMINATOR`, `ROWTERMINATOR`, `FIRSTROW`, `ENCODING`) are rejected
  when `--file-type PARQUET`.
- **Injection-safe + secret-safe**: the FROM location and all option values are
  injected as escaped `'…'` literals, identifiers are bracket-quoted (`[schema].[table]`,
  `]` doubled), and `FILE_TYPE` is a normalized enum. The SAS token is redacted
  (`SECRET = '***REDACTED***'`) in the `--dry-run` preview so it never lands in
  stdout/logs; it is only present in the actually-executed statement.
- **Result shape**: on success fabio renders `{status:"loaded", table, source,
  fileType, hint}` (plus a `result` array if COPY INTO returns a summary result set).
  The target table must already exist — `copy-into` does NOT create it.

## Warehouse / SQL-endpoint schema discovery (INFORMATION_SCHEMA) — live-verified

`fabio warehouse list-tables` / `describe-table` and the identical `sql-endpoint`
subcommands run over the same native-TDS path as `warehouse query` (they reuse
`execute_insights_query` / `execute_endpoint_query`), backed by `INFORMATION_SCHEMA`.
Added because the remote Fabric DW MCP server exposes no schema tools (only
`execute_query`), so agents otherwise hand-write these queries.

- **`list-tables`** = `SELECT TABLE_SCHEMA, TABLE_NAME, TABLE_TYPE FROM
  INFORMATION_SCHEMA.TABLES [WHERE TABLE_SCHEMA = N'…'] ORDER BY …`. Live-verified a
  Fabric warehouse returns the user schema (`dbo`) plus the built-in system schemas
  as VIEWs: `queryinsights.*` (exec_requests_history, exec_sessions_history,
  frequently_run_queries, long_running_queries, sql_pool_insights), `sys.*`
  (external_delta_tables, managed_delta_table_checkpoints, dm_db_external_tables_log_status,
  …), and `INFORMATION_SCHEMA.*`. `TABLE_TYPE` is `BASE TABLE` or `VIEW`. Use
  `--schema dbo` to filter to user tables.
- **`describe-table`** = `SELECT ORDINAL_POSITION, TABLE_SCHEMA, TABLE_NAME,
  COLUMN_NAME, DATA_TYPE, CHARACTER_MAXIMUM_LENGTH, NUMERIC_PRECISION, NUMERIC_SCALE,
  IS_NULLABLE, COLUMN_DEFAULT FROM INFORMATION_SCHEMA.COLUMNS WHERE TABLE_NAME = N'…'
  [AND TABLE_SCHEMA = N'…'] ORDER BY ORDINAL_POSITION`. Returns the LIST envelope (one
  row per column); a `count` of 0 means the table/schema does not exist (NOT an error —
  a 0-row SELECT is still a result set). `--table` accepts `schema.table`,
  `[schema].[table]`, or a bare `table` (unqualified matches the name across schemas).
- **Injection-safe**: all user-supplied schema/table identifiers are injected as
  escaped `N'…'` literals (single quotes doubled) — never as raw SQL. Unit-tested.
- **Works on any TDS surface**: both accept a Warehouse OR a Lakehouse/SQL-analytics-
  endpoint id (schema discovery is resolved through the same connection-string path),
  so they double as lakehouse SQL-endpoint schema discovery.

## Fabric Data Warehouse MCP Server (Preview) — live-verified

The remote **Fabric Data Warehouse MCP server** (preview) is a Microsoft-hosted MCP
endpoint that lets agents run T-SQL against a Warehouse or SQL analytics endpoint.
`fabio warehouse mcp-url` and `fabio sql-endpoint mcp-url` construct the endpoint URLs
(agents cannot guess the `/mcp/dataPlane/.../sqlEndpoint` shape). Docs:
<https://learn.microsoft.com/fabric/data-warehouse/data-warehouse-mcp-server>.

- **Two endpoint shapes:**
  - Item-scoped: `{fabricBase}/mcp/dataPlane/workspaces/{ws}/items/{id}/sqlEndpoint`
    = `https://api.fabric.microsoft.com/v1/mcp/dataPlane/workspaces/{ws}/items/{id}/sqlEndpoint`
    (binds the connection to one Warehouse / SQL analytics endpoint item). The
    `/items/{id}/` path is generic over item type, so the SAME shape serves a
    Warehouse item and a SQL analytics endpoint item — `fabio sql-endpoint mcp-url`
    and `fabio warehouse mcp-url` emit the identical suffix, differing only in the
    id passed.
  - Global: `{fabricBase}/mcp/dataPlane/sqlEndpoint` (the agent supplies workspace +
    item context per-prompt / via tool arguments).
- **The endpoint is a real MCP server (streamable HTTP transport)**. Live-verified: a
  JSON-RPC `initialize` handshake (protocolVersion `2025-06-18`) returns
  `serverInfo: {"name":"microsoft.fabric.sqlEndpoint","version":"0.1.0",`
  `"description":"Fabric SQL Endpoint – executes T-SQL queries"}` with a `tools`
  capability (`listChanged: true`).
- **Tool name is `execute_query`, NOT `executeSQL`.** The Microsoft docs "Available
  tools" table names the single tool `executeSQL`, but the live server's `tools/list`
  returns exactly ONE tool named **`execute_query`** (title "Execute T-SQL Query").
  Its `inputSchema` requires `workspaceId` (string), `itemId` (string), and `query`
  (string, the T-SQL text); results come back as an embedded CSV resource. Annotations:
  `readOnlyHint:false`, `destructiveHint:true`, `idempotentHint:true`,
  `openWorldHint:false`. There are NO separate schema/metadata/history tools — agents
  discover schema by running `INFORMATION_SCHEMA.*` / `sys.*` queries through
  `execute_query`.
- **Auth**: Microsoft Entra ID OAuth 2.0; the signed-in user's existing Fabric +
  SQL permissions apply (no separate security model). This is a governed data-plane
  path — unlike fabio's native TDS execution it does NOT need a separate
  `database.windows.net`-audience token.
- **fabio's role**: `warehouse mcp-url` / `sql-endpoint mcp-url` are URL *emitters*
  (fabio does not proxy the server) — a best-effort existence GET annotates
  `exists`; when false, fabio still emits the deterministic URLs plus a hint. Division
  of labor: the remote MCP server is for interactive Copilot-in-VS-Code SQL authoring;
  fabio's native `warehouse`/`sql-endpoint` `query`/`plan`/`queries-*`/`statistics-*`
  are for scripted/composable execution, execution plans, monitoring, and statistics
  (which the single-tool MCP server does not expose).

## Ontology MCP Server (Preview) — live-verified

A Fabric ontology (preview) item can be consumed as a Model Context Protocol (MCP)
server by external AI systems. `fabio ontology mcp-url --workspace <ws> --id <id>`
constructs the endpoint (agents cannot guess it).

- **URL format** (per Microsoft docs, verified live):
  `{fabricBase}/mcp/dataPlane/workspaces/{ws}/items/{id}/ontologyEndpoint`
  = `https://api.fabric.microsoft.com/v1/mcp/dataPlane/workspaces/{ws}/items/{id}/ontologyEndpoint`.
  This DIFFERS from the data-agent MCP URL (`/mcp/workspaces/{ws}/dataagents/{id}/agent`):
  ontology uses the generic `dataPlane/.../items/...` path with an `ontologyEndpoint` suffix.
- **The endpoint is a real MCP server (HTTP transport)**. A JSON-RPC `initialize` handshake
  (`POST` the endpoint with `{"jsonrpc":"2.0","method":"initialize",...}`) returns
  `serverInfo: {"name":"Microsoft Fabric Ontology","version":"1.0.0"}`, `protocolVersion
  2025-06-18`, and `capabilities.tools` (with instructions describing ontology schema
  exploration + natural-language querying of the ontology data estate). Verified via
  `fabio rest call --api fabric --method post --path /mcp/dataPlane/workspaces/{ws}/items/{id}/ontologyEndpoint --body <initialize>`.
- **Prerequisites**: an F2+/P1 capacity and the "Ontology item (preview)" tenant setting.
  There is NO "publish" step (unlike data agents) — the endpoint is live as soon as the
  ontology item exists. fabio therefore does a light existence check (GET
  `/workspaces/{ws}/ontologies/{id}`) and surfaces an `exists` flag + prerequisite `note`,
  rather than a published/draft gate.
- **Distinct from grounding**: `data-agent add-datasource --artifact-type Ontology` grounds a
  fabio DATA AGENT on an ontology; `ontology mcp-url` exposes the ontology ITSELF as an MCP
  server. Both are valid, different integration paths.

## Ontology MCP tools vs. pure fabio (live comparison)

Enumerated both Fabric MCP servers' tools live (`tools/list`) and mapped them to fabio commands.

### Ontology MCP server (`Microsoft Fabric Ontology` v1.0.0) — 2 tools
- `list_ontology_entity_types(entityName?, includeProperties=false)` → `{"values":[<entityType>...]}`. Each entity type carries `id`, `namespace`, `name`, `namespaceType`, `baseEntityTypeId` (only when it inherits), `entityIdParts`, `displayNamePropertyId`, `visibility`, `properties`/`timeseriesProperties`/`untypedProperties` (each `{id,name,valueType}`), `documents`/`mappings`/`resourceLinks`, and a server-assigned `etag`. `includeProperties=false` empties the three property arrays; `entityName` filters by exact name; ordered by `id` ascending.
- `search_ontology(naturalLanguageQuery, naturalLanguageResponse)` → NL query over the ontology data estate (server-side Fabric IQ reasoning).

**`fabio ontology list-entity-types` reproduces `list_ontology_entity_types` byte-for-byte** (verified live for includeProperties true/false and the entityName filter). It derives the answer offline from `getDefinition`'s `EntityTypes/*/definition.json` parts: reorders fields to the tool's order (preserve_order), strips `$schema` and null property fields (`redefines`, `baseTypeNamespaceType`), and defaults `documents`/`mappings`/`resourceLinks` to `[]`. The ONLY field it cannot reproduce is the server-assigned `etag` (a per-entity concurrency token with no offline source) — it is omitted, and every other field matches value-for-value and in the same key order. `search_ontology` has NO pure-fabio equivalent (LLM reasoning over the semantic layer); the workarounds are grounding a data agent on the ontology or consuming the ontology MCP server directly.

### Data-agent MCP server (`DataAgent MCP Server` v1.0.0) — 1 tool
- `DataAgent_<name>(userQuestion)` → NL answer over the agent's configured sources. Advertises a `resources` capability but `resources/list` returns "Feature is not enabled".

**Already fully covered by `fabio data-agent query --prompt "…"`** (verified live: same published agent, same NL answer; fabio uses the OpenAI-Assistants endpoint, the tool uses MCP — same outcome). fabio also adds `data-agent evaluate` (batch). No reason for fabio to consume the data-agent MCP server.

**Net:** of the three tools across both servers, two are already achievable in pure fabio (`list_ontology_entity_types` → `ontology list-entity-types`; `DataAgent_<name>` → `data-agent query`); only `search_ontology` (ontology NL query) is a genuine gap requiring an LLM/MCP-client path.

## MCP client (fabio consuming external MCP servers) — `ontology search`

fabio gained its first MCP-CLIENT capability: `src/mcp_client.rs` is a generic
Model Context Protocol client over the streamable-HTTP transport (`McpClient::connect`
→ `initialize` handshake + `notifications/initialized`, then `list_tools`/`call_tool`).
It is the counterpart of `fabio mcp serve` (fabio as an MCP *server*). Nothing in the
module is ontology-specific — it takes an endpoint URL + an optional `Authorization`
header and returns tool results.

- **Transport behavior (Fabric ontology MCP server, verified live)**: the server is
  STATELESS — it does NOT return an `Mcp-Session-Id` header on `initialize`, and each
  JSON-RPC request is an independent POST. It responds with `application/json` (not SSE)
  for the ontology endpoint, but the client handles both `application/json` and
  `text/event-stream` (SSE `data:` events). The client advertises protocol version
  `2025-06-18`, which the server accepts.
- **Auth**: the client attaches the Fabric bearer token (`FabricClient::require_auth()`);
  the endpoint is HTTPS + trusted-host validated (`validate_trusted_url`) before the
  token is sent.
- **`fabio ontology search --workspace <ws> --id <id> --prompt "<q>" [--raw]`**: builds
  the ontology MCP URL (same as `mcp-url`), connects, confirms the server exposes
  `search_ontology` (via `list_tools`), then calls it with
  `{naturalLanguageQuery, naturalLanguageResponse=!--raw}`. Output:
  `{"query","answer","isError"}` (the tool's text content is JSON-parsed when possible).
  `--dry-run` prints the plan (endpoint + query + tool) without any network call.
- **Live validation**: fabio's `ontology search` produces BYTE-IDENTICAL behavior to a
  raw MCP `tools/call` (verified by side-by-side curl). On a tenant/ontology WITHOUT
  Fabric IQ natural-language reasoning fully provisioned, `search_ontology` returns
  `{"isError":true,"...":"The natural language query could not be processed..."}` — the
  same response fabio surfaces (it correctly transmits the query and reports the
  server's result, exiting non-zero on `isError`). A successful NL answer therefore
  needs the ontology bound to data AND the capacity's Fabric IQ/Copilot reasoning
  enabled — a server-side prerequisite, not a fabio limitation.
- **`search_ontology` argument shape**: `{"naturalLanguageQuery": "<text>",
  "naturalLanguageResponse": <bool>}`. The tool always returns raw JSON results;
  `naturalLanguageResponse=true` additionally derives an NL answer.

## Ontology generation from a semantic model (`ontology generate`) — portal-parity, client-side

The Fabric portal's "Generate Ontology" has NO public REST API (the Fabric ontology REST
surface is CRUD-only: create/get/list/update/delete). fabio reproduces it CLIENT-SIDE with
`fabio ontology generate --workspace <ws> (--semantic-model <id> | --lakehouse <id>) --name
<name> [--lakehouse <id>] [--output-owl <file>]`, from EITHER of two schema sources (exactly
one required — `resolve_schema` in `ontology/generate.rs` dispatches; omitting both errors
with a hint):

### Source A — semantic model (`--semantic-model`)

- **Reads the model schema** via the DAX `INFO.VIEW.*` functions (the same metadata the portal
  uses), reusing the existing `semantic-model list-tables/list-columns/list-relationships`
  plumbing (`fetch_info_view` in `semantic_model/operations.rs`, `pub`).
- **Keys** come from relationships: the "one"-side `ToColumn` of each relationship is marked
  `isIdentifier`. Relationships become `owl:ObjectProperty` many-side→one-side.
- **INFO.VIEW DataType mapping (live-verified)**: `Text`→string, `Integer`→long, `Number`→
  double (Power BI's floating-point "Decimal Number" surfaces as `Number`, NOT `Double`),
  Currency/Decimal→decimal, DateTime→dateTime, Boolean→boolean. A synthetic hidden
  `RowNumber-*` column (`Type`/`DataCategory` = `RowNumber`) is excluded.

### Source B — lakehouse (`--lakehouse` WITHOUT `--semantic-model`)

- **Reads the lakehouse SQL analytics endpoint's** `INFORMATION_SCHEMA.COLUMNS` (base tables
  only — joined to `INFORMATION_SCHEMA.TABLES WHERE TABLE_TYPE='BASE TABLE'`, ordered by
  `ORDINAL_POSITION`) via the new `tds_utils::execute_sql_rows` (row-returning counterpart of
  `execute_and_render_sql`) and `tds_utils::resolve_lakehouse_sql` (moved from
  `lakehouse/insights.rs` so both callers share ONE resolver — a lakehouse's SQL catalog is
  named after its `displayName`, not the connection-string DB).
- **No relationships or PK exist in a lakehouse**, so there are NO `owl:ObjectProperty` edges,
  and the FIRST column of each table (lowest `ORDINAL_POSITION`) is the identifier heuristic
  (`lakehouse_schema_from_rows`), reviewable via `ontology update-definition`.
- **The `--lakehouse` is ALSO the bind target**: each entity auto-binds to its same-named
  lakehouse table (`DataBindings/*` parts with `sourceType: LakehouseTable`, `workspaceId`,
  `itemId`, `sourceTableName`, `sourceSchema: dbo`). Verified live on a throwaway lakehouse
  (dimstore/dimproducts/factsales) → 3-entity ontology, 17 typed properties, first-column keys,
  and one `DataBindings` part per entity referencing the correct table.
- **T-SQL `INFORMATION_SCHEMA.DATA_TYPE` mapping (`map_sql_type`, live-verified)**: bit→boolean;
  tinyint/smallint/int/bigint→long; real/float→double; decimal/numeric/money/smallmoney→decimal;
  date/time/datetime/datetime2/smalldatetime/datetimeoffset→dateTime; everything else
  (varchar/nvarchar/char/nchar/text/uniqueidentifier/binary/…)→string. A `float` Latitude and a
  `decimal` RevenueUSD both surfaced as `xsd:double`/`xsd:decimal`; SaleId/Units (`bigint`)→long;
  a `datetime2` SaleDate→dateTime.
- **SQL endpoint lag**: newly `load-table`'d Delta tables surface in `INFORMATION_SCHEMA` with a
  delay (seconds to ~1 min). The e2e test polls `generate --output-owl` until the tables appear.

### Shared

- **Synthesizes an OWL model** (pure `build_owl` in `ontology/generate.rs`): each table →
  `owl:Class` (entity type); each column → typed `owl:DatatypeProperty`; keys → `isIdentifier`;
  relationships → `owl:ObjectProperty`. Columns carry a pre-resolved `Xsd` field (lakehouse path)
  or a DAX `DataType` mapped on the fly (semantic-model path).
- **Runs it through the existing `ontology import` path** (create ontology → `import_owl`).
- **`--output-owl <file>`** writes the synthesized OWL and stops (inspect/compose); `--dry-run`
  prints the plan + OWL without creating.
- **Single clean output**: `import_owl` has a `suppress_output` flag so `generate` emits one
  JSON object (`{status, id, name, source, summary, note}`) instead of the import result + its own.
- **Follow-ups (matching the portal flow, left manual)**: time-series bindings
  (`ontology bind --eventhouse ...`), entity-key review, and relationship data bindings.

Pure `build_owl`/`map_datatype`/`map_sql_type`/`lakehouse_schema_from_rows`/`relationship_keys`/
`is_synthetic_column`/`summarize` are unit-tested; live e2e `ontology_generate_from_semantic_model`
and `ontology_generate_from_lakehouse` validate both create+import paths.

### Full ontology tutorial — live end-to-end validation (all parts)

The complete Fabric ontology tutorial was reproduced live with fabio (semantic-model pivot):
- **Part 0** — `lakehouse create` + `upload` + `load-table` (DimProducts/DimStore/FactSales/Freezer); `semantic-model create` (import-mode model.bim with inline data); `eventhouse create`; `kql-database query --kql ".create table FreezerTelemetry (...)"` + `kql-database ingest --data <csv rows>` (verified `FreezerTelemetry | count` = ingested rows). ✓
- **Part 1** — `ontology generate --semantic-model <SM> --lakehouse <LH>` → entity types + typed properties + relationships + queryable lakehouse `DataBindings`. ✓
- **Part 2** — enrich with time-series: `ontology import --eventhouse <EH> --cluster-uri <URI> --database <KQLDB> --timestamp-column timestamp --bindings <map>` produced a Freezer entity `DataBinding` with `dataBindingType: TimeSeries`, `sourceType: KustoTable`, and the eventhouse cluster URI. ✓ (An entity can carry a static lakehouse binding AND an eventhouse time-series binding.)
- **Part 3** — `ontology list-entity-types` (schema/instance inspection) ✓. The relationship-graph + query-builder are portal-only VISUALIZATIONS; their data queries map to `ontology search` (NL) — whose mechanism is validated but returns `isError:true` "could not be processed" on a capacity WITHOUT Fabric IQ NL reasoning provisioned.
- **Part 4** — `data-agent create` → `add-datasource --artifact-type Ontology --artifact <ONT>` (grounds the agent on the ontology; stored as `fabricItemType: "Ontology"`) → `update-config --instructions "Support group by in GQL"` → `publish` → `query --prompt "..."`. ✓ **The data agent returns REAL grounded NL answers** — it reasons over the ontology's entities (e.g. correctly reports which data the ontology contains and which entities are absent).

**Key distinction (live-verified)**: the Fabric **data agent** NL path (Copilot/Azure OpenAI) works for ontology grounding on this capacity, whereas the ontology's **native** `search_ontology` MCP tool (Fabric IQ reasoning) returns "could not be processed" — they are backed by different server-side AI features with different tenant/capacity prerequisites. fabio faithfully drives both and surfaces each one's real result.

### CORRECTION — why `ontology search` returns "could not be processed" (root cause: portal-only graph init, NOT capacity)

An earlier note attributed the `ontology search` / `search_ontology` failure to "Fabric IQ not
provisioned". That was IMPRECISE. Root cause, established empirically:

- An ontology (preview) item spawns a hidden **`GraphModel` child item** (`<name>_graph_<id>`) plus
  an internal lakehouse (`<name>_lh_<id>`). Both `ontology search` (NL) and direct GQL queries run
  against this backing graph.
- The backing graph is **not queryable until it is INITIALIZED, which is a PORTAL-ONLY operation**
  (no public REST API). Direct proof: `graph-model execute-query` on a freshly fabio-created
  ontology's graph returns `GraphNotQueryable: GraphIsNotLoaded`, and `graph-model initialize`
  reports *"Graph model initialization is a portal-only operation. The REST API refresh fails with
  'VersionConfig does not exist' until the portal provisions the internal loading infrastructure."*
  fabio can trigger `graph-model refresh-graph`, but refresh only works AFTER the portal has
  provisioned the graph's loading infrastructure the first time.
- Therefore `search_ontology` returns `isError:true` "could not be processed" for a fabio-created
  ontology whose graph was never opened in the portal. DIRECTLY VERIFIED (not inferred): on the
  SAME ontology, `fabio ontology search` returns "could not be processed" AND `graph-model
  execute-query` returns `GraphIsNotLoaded`; running `graph-model refresh-graph` and re-testing
  leaves BOTH failing identically — refresh alone does not load the graph without the prior
  portal initialization. A **portal-created** ontology (like the
  tutorial's) is initialized automatically, so its search works.
- **It is NOT a capacity issue.** The capacity was F8 (>> the F2 minimum); there is no separate
  "Fabric IQ" tenant/capacity setting; and the Fabric **data agent** grounded on the SAME ontology
  returned real answers on the SAME F8 capacity (it reasons over the ontology schema + bound data
  via a different path that does not require the loaded graph). A bigger capacity does NOT fix this.
- **Fix / workaround**: open the ontology (or its `GraphModel` child) once in the Fabric portal to
  initialize it, then `fabio graph-model refresh-graph` loads it and `ontology search` /
  `graph-model execute-query` work. There is currently no public REST API to initialize the graph,
  so fabio cannot fully bootstrap it headlessly.

### Bug fix — `ontology import`/`generate` empty `displayNamePropertyId` for numeric-only entity types

`ontology import` (and `ontology generate`, which reuses the import path) rejected with
`ALMOperationImportFailed: DisplayNamePropertyId cannot be empty or whitespace. (Parameter
'entityType')` whenever an entity type had **no String property** — e.g. a fact table bound
to `SaleId:long` + `RevenueUSD:double`. Cause: `generate_fabric_parts` assigned
`displayNamePropertyId` ONLY from the first `String` property; if an entity had none,
`display_name_id` stayed `None` and was serialized as **`""`** (empty string), which Fabric
rejects. **The rejection was specifically of the empty STRING — JSON `null` is accepted** (see
the portal-comparison note below, which supersedes the original fabricate-a-fallback fix).

### `ontology generate` — portal-parity comparison (fabio vs. Fabric server-side "Generate ontology")

We generated an ontology from the SAME Direct Lake semantic model two ways — fabio
`ontology generate --semantic-model <SM> --lakehouse <LH>` and the portal's **Generate
ontology** — and diffed the decoded definitions part-by-part. Result: **structurally
identical** (same part layout, same relationship types `{From}_has_{To}` with the same
source/target, same property `valueType`s String/Double/BigInt/DateTime, same `DataBindings`
column→property maps and `sourceTableProperties`). The portal's generate has NO public REST
API — it is a browser-UI-only action (probed exhaustively: `POST .../ontologies/generate`,
`.../generateFromSemanticModel`, `.../semanticModels/{id}/generateOntology`, and
`creationPayload`/`generationSource` bodies all 404 or are silently ignored), and it appears
to run the SAME kind of client-side schema→definition transformation fabio does.

The diff surfaced three fabio bugs (now FIXED in `generate_fabric_parts`) and two deliberate,
schema-justified deviations:

**Fixed to match the portal:**
1. **Fabricated keys.** fabio set `entityIdParts` to the first property when no key was marked
   — so a fact table with no relationship "one"-side got a bogus key (`FactSales.entityIdParts
   = [SaleId]`). The portal leaves such tables **keyless** (`entityIdParts: []`). Fix: keys now
   come ONLY from explicit identifiers (relationship "one"-side / `ont:isIdentifier`); no
   first-property fallback. Dimensions still get their natural key (both tools agree
   `DimStore=[StoreId]`, `DimProducts=[ProductId]`).
2. **Inconsistent / forced display name.** fabio always set `displayNamePropertyId`, and via a
   SEPARATE fallback path it could disagree with the key (`FactSales`: `entityIdParts=[SaleId]`
   but `displayNamePropertyId=StoreId`). The portal leaves `displayNamePropertyId: null` on
   EVERY generated entity. Fix: fabio now emits **`null`** (JSON null, not `""`) — the official
   `entityType/1.0.0` schema types the field `["string","null"]`, and `updateDefinition`
   accepts null at runtime (live-confirmed; the earlier "cannot be empty" error was only for the
   empty STRING). This also removes the need for the fabricate-a-fallback logic.
3. (These two together mean fabio's generated `entityIdParts` + `displayNamePropertyId` now
   match the portal byte-for-byte on the retail model: dims keyed, fact keyless, display names
   null.)

**Deliberate deviations where fabio is MORE correct than the portal:**
4. **`namespaceType`.** The portal emits `"Imported"` for generated entity/relationship types.
   The **official Microsoft schema** (`.../ontology/entityType/1.0.0/schema.json`) declares
   `namespaceType` as **`const: "Custom"`** ("should always be Custom"). So the portal
   **violates its own published schema**; fabio keeps `"Custom"` and stays schema-conformant
   (fabio's `assert_schema_valid` conformance test would reject `"Imported"`). NOT changed.
5. **`DataBinding.sourceSchema`.** The portal leaves it `null`; fabio emits `"dbo"` (the actual
   lakehouse schema — explicit and correct). Kept as-is.

Comparison harness (decode + per-entity diff of two ontology definitions) lives at
`/tmp/opencode/compare_onto.py`; the fix is unit-tested (`keyed_entity_uses_identifier_and_null_display_name`,
`keyless_entity_left_keyless_like_portal`) and live-validated (regenerated ontology diffs clean
against the portal except the two intentional deviations above).

## Deploy — same-run cross-item connection resolution (tutorial-scenario validation)

Deploying a multi-item scenario end-to-end (Lakehouse + Direct Lake SemanticModel +
Eventhouse + KQLDatabase + Ontology) via `deploy export` → `deploy apply` to a fresh
workspace surfaced (and we fixed) five gaps in cross-item wiring. Live-validated: all four
connection types now resolve to the DEPLOYED items on the target, and both post-hooks
(`sql_endpoint_poll: ready`, `refresh: triggered`) are green.

- **Export dropped source GUIDs (`logicalId: 0000…`)** — the root cause. `deploy export` now
  writes each item's `.platform` `logicalId` = its SOURCE item GUID (when there is no real Git
  logicalId). Deploy's existing `build_resolution_map` + `resolve_logical_ids_in_payload` then
  rewrite ANY reference holding another item's source GUID to the deployed GUID. This fixes,
  generically: Ontology `DataBinding.itemId` → deployed Lakehouse (previously only `workspaceId`
  was rewritten by the regex, leaving `itemId` pointing at the SOURCE lakehouse); and
  KQLDatabase `parentEventhouseItemId` → deployed Eventhouse. (`stable_logical_id` in `export.rs`.)

- **Direct Lake SemanticModel connection was NOT rewired** — a Direct Lake model's
  `Sql.Database("<server>","<sqlEndpointId>")` references the lakehouse's SQL *analytics
  endpoint* (a separate auto-provisioned item) + server FQDN, neither of which is a logicalId.
  Fix: `deploy export` writes a `sqlendpoint.metadata.json` sidecar per Lakehouse
  (`{id, server}` = source endpoint id + connectionString). On apply, an inter-tier hook
  (`populate_sql_endpoint_resolutions`) — after the Lakehouse tier, only for lakehouses whose
  source endpoint id/server is actually referenced by another item's parts — polls the DEPLOYED
  lakehouse's SQL endpoint and registers `source_endpoint_id → target_endpoint_id` and
  `source_server → target_server` in an `extra_resolutions` map merged into the resolver. The
  deployed model's connection is then rewired to the target endpoint (live-verified: both server
  FQDN and endpoint GUID replaced). `$items.*.sqlendpointid` params remain broken/unused; this
  zero-config path supersedes them for the Direct Lake case.

- **SemanticModel refresh post-hook 404'd (`EntityNotFound`)** — a deploy-created Direct Lake
  model is **definition-managed** and rejects a refresh until it is **taken over**. Fix:
  `refresh_semantic_model` now does a best-effort `POST /groups/{ws}/datasets/{id}/Default.TakeOver`
  (Power BI API) THEN refreshes via `POST /groups/{ws}/datasets/{id}/refreshes` (the Power BI
  datasets endpoint — the Fabric `/semanticModels/{id}/refreshes` path 404s for definition-managed
  models). Post-hook now reports `triggered` instead of `failed`. NOTE: framing still needs DATA
  in the target lakehouse (deploy moves item DEFINITIONS, not Delta tables), so the async refresh
  may still fail to frame over an empty lakehouse — that is expected, not a deploy bug.

- **Ontology auto-created children were exported as top-level items** — an Ontology spawns an
  internal Lakehouse `<name>_lh_<id>` and a backing GraphModel `<name>_graph_<id>` (auto-created
  when the Ontology is (re)created — confirmed on the target). `deploy export` now excludes them
  (`ontology_child_names`, derived exactly from each Ontology's id so a user's own `*_lh_*`/
  `*_graph_*` item is never falsely dropped).

- **Deploy poll URLs 404'd (malformed)** — `poll_lakehouse_sql_endpoint`, `poll_environment_publish`,
  and the `folders.rs` helpers built paths as `format!("workspaces/…")` with NO leading slash;
  `client::fabric_url` prepends the base (`https://api.fabric.microsoft.com/v1`, no trailing slash)
  verbatim, so the URL became `…/v1workspaces/…` → an IIS `HTTP 404` (not a Fabric JSON 404). Fixed
  to `/workspaces/…`. This is why the lakehouse SQL-endpoint poll always timed out with a 404.

Reproduction/validation harness: source workspace built with the tutorial items, exported, and
applied to throwaway target workspaces (`/tmp/opencode/deploy.env`, `/tmp/opencode/deploy_src4`).
New helpers unit-tested (`stable_logical_id`, `ontology_child_names`, `read_source_sql_endpoint`,
`source_references_any`).

## Fabric features WITHOUT a public REST API (verified live, not implementable in the CLI)

A live-probe pass confirmed the following
features have NO public REST surface, so they cannot be added to fabio (documented here
to prevent re-investigation):

- **Fabric Maps Tilesets (PMTiles)** — Generated by a portal wizard (Tileset Builder) from
  GeoJSON in a lakehouse; the output PMTiles are stored as ordinary lakehouse files and the
  refresh schedule is defined in the wizard. There is no `/maps/{id}/tilesets` (or equivalent)
  REST endpoint — `map` items remain generic CRUD + definition only. Tileset generation is a
  Spark/portal job, not an API operation.
- **Azure Monitor Logs mirroring ("Mirrored Azure Monitor" item, Preview)** — The new item type
  is NOT REST-creatable: `item create --type MirroredAzureMonitor|MountedAzureMonitor|AzureMonitorLogs`
  all return `InvalidItemType`, and the type is absent from the valid item-types list. Portal-only
  for now (unlike `MirroredDatabase`/`MirroredWarehouse`, which ARE valid item types).
- **"Allow Contributors/Members to change Git branch" (Preview)** — A per-workspace Git toggle with
  no REST endpoint: `GET /workspaces/{ws}/git/settings` and `/git/configuration` both return
  `EntityNotFound`; the `git/connection` response carries only `gitProviderDetails`/`gitSyncDetails`/
  `gitConnectionState`/`gitConnectionType` (no branch-switch-permission field). The setting is
  configured only in the portal's Git integration settings.
- **Runtime Release Channels (Preview)** — No `releaseChannel` (or similar) field on
  `GET /workspaces/{ws}/spark/settings` (which exposes only `environment.runtimeVersion`). Opting
  into an early-access channel is a portal-only workspace setting.

Other items that are automatic/UI-only (no CLI action needed or possible): AI Functions
(notebook/Spark runtime), usage-based resource estimations (automatic query optimizer), Real-Time
Dashboard tile-error UX, MLV Analytics & Insights (portal reporting), Operations Agent Investigator
Insights (Teams/portal), the Anomaly Detector configurations pane, and the OneLake catalog Govern
recommended-actions view. The Spark native-execution-engine/remote-shuffle/diagnostic-emitter and
"Enable Runtime 2.0" features ARE addressable — via `environment update-staging-spark-compute
--runtime-version/--spark-property` and `spark update-settings --runtime-version` (shipped). Custom
CA/mTLS and Event Hubs Workspace Identity auth are connection-layer concerns (Event Hubs unblocked by
`connection create --creation-method EventHub.Contents`). The Lakehouse table health check is shipped
as `lakehouse table-health`.

## Fabric REST API spec sync — 4a7d6e4 (Aug 2026): Plan item type, admin network policy filter, eventstream source/destination types

Sync against `microsoft/fabric-rest-api-specs` commit `4a7d6e4` (`admin/`, `common/`, `eventstream/`,
`plan/` (new), `platform/`). Full inventory below; every diff hunk was mapped to fabio and either
implemented or confirmed to require no code change.

- **New `Plan` item type (Connected Planning / "infobridge")**: A brand-new top-level command group
  `fabio plan {list,show,create,update,delete,get-definition,update-definition}` was added
  (`src/commands/plan.rs`), covering the full CRUD + definition surface at
  `/workspaces/{workspaceId}/plans[/{planId}][/getDefinition|/updateDefinition]`. Like most Fabric
  item types, create/update-definition are LRO-polled. `list` supports the standard
  `recursive`/`rootFolderId`/`continuationToken` query params. The canonical (and currently only)
  definition part is `connectedPlanning/infobridge.json` with `definitionFormat: "PlanV1"`.
  `get-definition` accepts an optional `--format` query parameter (mirrors the `ontology`/
  `sql-database`/`kql-database`/`lakehouse` convention: `?format=<value>` appended only when
  supplied — defaults to the server's canonical `PlanV1` format when omitted). `Plan` was added to
  `KNOWN_ITEM_TYPES`, `DEPLOY_ORDER` (deploy is generic content-hash based; Plan needs no special
  casing), and given its own skill family (`data/skills/planning.json`) plus
  `definition_requirements.json` entry. Plan has no `hardDelete` semantics and is not in
  `PROTECTED_DELETE_TYPES` (it holds planning metadata, not bulk data) or `SHELL_ONLY_TYPES` (it DOES
  support `getDefinition`/`updateDefinition`, unlike the remaining shell-only fallback types).
- **Admin network communication policy `filter` query parameter + response enrichment**:
  `GET /admin/workspaces/networking/communicationpolicies` gained an OData-style `filter` query
  parameter (e.g. `inbound/publicAccessRules/defaultAction eq 'deny'`) and three new response
  fields: `workspaceName`, `workspaceType` (sibling to the existing `workspaceId`), and per-workspace
  `inbound.firewall.rules[]` (`{displayName, value}` IP-range allow rules) and
  `outbound.managedPrivateEndpoints[]` (`{id, name, targetPrivateLinkResourceId,
  targetSubresourceType, provisioningState, connectionState}`). `fabio admin list-network-policies`
  already exposed `--filter` and rendered these fields (implemented in a prior sync session) — no
  further code change needed this round; re-verified against the updated example JSON
  (`ListNetworkingCommunicationPolicies.json`, and the new
  `ListNetworkingCommunicationPoliciesFilteredByInbound.json` example) which also shows a legacy
  `"Maria DB"` outbound connection-type rule being removed from the sample data (cosmetic example
  cleanup, not a schema change) and the pagination token values switching to URL-encoded form
  (`%3D` instead of raw `=` — an encoding-hygiene fix in the example only, `get_list`'s
   `continuationToken` handling already treats the token as an opaque string so this needed no code
   change).
   **Update (Sep 2026 — GA):** `List Networking Communication Policies` reached GA (blog: "Get
   tenant-wide visibility into workspace networking policies with the Admin API"). Confirmed the GA
   schema matches what fabio already returns (per-workspace `inbound.{publicAccessRules.defaultAction,
   firewall.rules[]}` + `outbound.{publicAccessRules.defaultAction, connections, gateways, git,
   managedPrivateEndpoints[]}`; `defaultAction` ∈ `{Allow, Deny}`; `filter` supports only the
   inbound/outbound `publicAccessRules/defaultAction eq 'deny'` expressions, optionally combined with
   `or`; unsupported property → `InvalidFilterExpression`). Two docs-only enhancements this round: (1)
   the `list-network-policies` table now surfaces `INBOUND PUBLIC` / `OUTBOUND PUBLIC` default actions
   (dotted `inbound.publicAccessRules.defaultAction` / `outbound.publicAccessRules.defaultAction`
   columns) for a governance-at-a-glance view — a `Deny` on outbound public access means OAP is
   enabled for that workspace; (2) added the `admin/list-network-policies` output example and the
   `workspace-oap` best-practice (OAP for Operations Agent + Fabric Maps, cross-linking the
   per-workspace `workspace set-outbound-*` rule commands and the geospatial connection allow-list).
   No code/behavior change was required — the command was already GA-compatible.
- **Eventstream new source/destination types (generic passthrough, already covered)**:
  `eventstream/definitions/source.json` added `AzureIoTHubExtended`, `OracleDBCDC`, and
  `MirroredDatabaseChangeFeed` source types; `eventstream/definitions/destination.json` added a
  `Notebook` destination type; and the existing custom-endpoint HTTP source gained
  `responseDataJsonPointer` + a `pagination` object (`{type, initialPage, pageIncrement}`) for
  paginated REST polling. All of these were confirmed (in a prior sync session) to already round-trip
  correctly through `fabio eventstream add-source`/`add-destination`'s generic
  `--properties <json>` passthrough — the source/destination `type` enum values and their
  `properties` bag are not individually modeled in fabio (by design, to avoid churn on every new
  connector), so no code change was needed. The updated `GetEventstreamTopology.json` example
  (showing all four new node types plus the new HTTP pagination fields in a live topology response)
  was cross-checked and confirms `eventstream get-topology`'s raw-passthrough rendering already
  displays these fields correctly.
- **Eventstream Reference Lakehouse, capacity-operation events, and endpoint connection unions
  (spec commit `4dc2abd`, Sep 2026)**: `SourceType` gained `Cribl`,
  `FabricCapacityOperationEvents`, `ReferenceLakehouse`, and `SAPDatasphere`. A Reference Lakehouse
  source is a point-in-time Delta-table snapshot: its `properties` carry `workspaceId`, `itemId`,
  `absoluteOneLakePath`, optional `referencedColumns`, and optional `.NET TimeSpan` `refreshRate`
  (`hh:mm:ss`, `00:00:00`/omitted means static, non-zero refresh incurs separate OneLake cost). The
  IDs must match the first two OneLake URL path segments. It may feed only a Join (or SQL when
  reference input is enabled); the other input is streaming, `joinOn` needs at least one key with
  streaming on the left/reference on the right, `duration` is unused, and `LeftOuter` preserves the
  streaming side. `FabricCapacityOperationEvents.properties` requires `eventScope`
  (`Tenant|Capacity|Workspace|Item|SubItem`) and optionally accepts `capacityId`,
  `includedEventTypes` (currently operation started/completed), and Azure Event Grid advanced
  `filters`. The source/destination connection response is now discriminated by required `type`:
  `CustomEndpoint` carries Event Hub namespace/name, optional consumer group, and access keys;
  `KafkaEndpoint` (Cribl/SAP Datasphere) carries bootstrap server, topic, security protocol
  (`SASL_PLAINTEXT|PLAINTEXT|SASL_SSL|SSL`), and `authentications[]` discriminated by
  `saslMechanism` (`OAuthBearer` with required scope; `Plain` with required primary and optional
  secondary connection string/JAAS config). The connection API contains credentials and its output
  must not be persisted or logged. `add-source` remains the generic `--properties` authoring path
  but now validates these non-obvious shapes offline; `add-operator --input-node` is repeatable so
  reference joins can be authored; `list-components` now mirrors all 37 current source enum values.
- **Core Platform/LRO throttling quotas (updated by spec commit `a070c71`, Sep 2026)**: the unified
  Platform API quota is now **500 calls/min**. Workspace/item list and get endpoints shown in the
  spec also have a 500 calls/min endpoint limit, while mutation-specific endpoints such as create,
  update, and delete retain their documented 200 calls/min endpoint limit. Get Operation State and
  Get Operation Result now document both unified Long-Running Operations and endpoint limits of
  **500 calls/min**. This changes no HTTP contract: fabio's existing `Retry-After` handling, bounded
  concurrency, list/bulk preference, and 2-second LRO polling already respect the operational model.
- **Item API throttling coverage expanded (spec commit `19f88ba`, Dec 2026)**: 379 operations across
  59 item swagger files now explicitly carry the same Platform quotas: list/show reads use the
  500 calls/min endpoint limit, while creates, updates, deletes, and definition operations use
  200 calls/min. This is documentation-only and requires no new request fields or endpoints; fabio's
  bounded retry/concurrency behavior and throttling best-practice already implement the client-side
  response.
- **`GitConnectionType` (`Full`/`Selective`) read-only field on `GitSyncDetails`**: New enum field
  `gitConnectionType` was added to the Git connection status shape returned by
  `GET /workspaces/{workspaceId}/git/connection`. `fabio git connect show` (`connection_show()` in
  `src/commands/git/connect.rs`) is a raw JSON passthrough (`client.get()` → `render_object()`), so
  the new field surfaces automatically with zero code change — it distinguishes a full-workspace Git
  connection from a selective (folder-scoped) one.
- **`platform/swagger.json` — Git workspace-relations endpoints relocated, not new**: A large
  (~390-line, roughly balanced +/-) diff hunk moves the
  `/workspaces/{workspaceId}/git/workspaceRelations[/{workspaceRelationId}]` endpoint definitions to
  an earlier position in the file (swagger tag changed from `WorkspaceRelations` to `Git`, and
  `operationId` prefixes changed from `WorkspaceRelations_*` to `Git_*`). The actual HTTP
  method/path/request/response schemas are byte-for-byte unchanged — confirmed by finding the same
  unique error codes (`WorkspaceRelationAlreadyExists`, `WorkspaceRelationRootDirectoryMismatch`)
  appear as both a `+` line at the new position and a `-` line at the old position. This is a spec
  file reorganization only; fabio's `git relation {list,create,delete}`
  (`src/commands/git/relation.rs`) already implements these endpoints from a prior sync and needed
  no changes. Swagger `tags`/`operationId` are not consumed by fabio (only path/method/schema
  matter).
- **OneLake shortcuts/data-access-roles: preview-banner removal (GA promotion) for bulk operations**:
  `platform/swagger.json` removed the `> [!NOTE] This API is part of a Preview release...` banner
  from the descriptions of `POST /workspaces/{workspaceId}/items/{itemId}/shortcuts/bulkCreate`
  (bulk shortcut creation), and `GET`/`PUT /workspaces/{workspaceId}/items/{itemId}/dataAccessRoles`
  (list all roles / bulk upsert all roles). This signals these bulk operations have graduated from
  Preview to GA — a documentation-only change with no schema/behavior impact, so no fabio code
  change is required (`fabio lakehouse create-shortcut --bulk`-style bulk creation and
  `fabio onelake-security list`/`upsert` already call these endpoints unconditionally). By contrast,
  the single-role endpoints (`POST .../dataAccessRoles` upsert-one, `GET`/`DELETE
  .../dataAccessRoles/{roleName}`) keep their unchanged "callers must specify `true` for the
  `preview` query parameter" requirement text (that sentence was not touched by this diff — it
  predates this sync and is out of scope here since no diff hunk modified it), so it was not
  altered by this sync.

## Upgrade / Self-Update (GitHub Release API) Behaviors Discovered

- **GitHub release-API rate limit is the usual cause of a "broken" `fabio upgrade`/`upgrade --check`**:
  `fetch_latest_version` calls `GET https://api.github.com/repos/iemejia/fabio/releases/latest`,
  which GitHub throttles to **60 requests/hour per IP for unauthenticated calls** (5000/hour with a
  token). Shared-egress environments (CI, NAT, corporate proxy) exhaust the anonymous budget and
  GitHub replies `403` with `x-ratelimit-remaining: 0` (primary limit; newer responses use `429`,
  secondary limits use `403` + `retry-after`). fabio now (a) sends `Authorization: Bearer <token>`
  when `FABIO_GITHUB_TOKEN`/`GH_TOKEN`/`GITHUB_TOKEN` is set, and (b) classifies the failure into a
  *retriable* `RATE_LIMITED` error (the limit is transient/per-IP and resets automatically — retry
  after a few minutes; set a token only for CI/automation that hits it repeatedly) instead of the
  previous opaque `UNKNOWN` "Failed to fetch latest release from GitHub". Network
  send failures map to `NETWORK_ERROR`, other non-2xx to `API_ERROR`. A fine-grained token needs
  **no scopes** for a public repo. `releases/latest` returns the newest non-draft, non-prerelease
  release (drafts/prereleases are skipped by GitHub), so it correctly ignores in-progress release
  builds. Detection is header-based (`classify_release_api_error` in `src/commands/upgrade.rs`), not
  body-string-based, so it is robust to GitHub error-message wording changes.
- **Version-check runaway was the ROOT cause of exhausting the rate limit (fixed)**: the passive
  update notice (`src/version_check.rs`) spawns a detached `fabio upgrade --check` to refresh
  `~/.fabio/version-check.json`. The original `prime()` only throttled via the 24h staleness of an
  *existing* cache, and `upgrade --check` only wrote the cache **on success**. So whenever the cache
  file was absent (first use) or every refresh kept failing (offline / already rate-limited), EVERY
  agent-detected invocation spawned another `upgrade --check` → one GitHub API request per fabio
  command. A parallel `cargo test` run (hundreds of binary invocations before any cache write lands)
  or an agent firing many commands in a burst therefore blew through the 60/hour anonymous budget
  almost instantly, and once limited it self-perpetuated (checks fail → cache never written → spawn
  again). Fix: `prime()` now writes the attempt timestamp **synchronously before spawning** in BOTH
  the missing-cache branch (empty placeholder version) and the stale-cache branch (preserving the
  known version). This is negative caching / backoff — a failed or in-flight refresh still advances
  the 24h throttle, so fabio makes at most ~1 release-API request per day regardless of success, and
  the synchronous write shrinks the parallel-burst race window from a full network round-trip to a
  local file write. `FABIO_NO_BACKGROUND_REFRESH` skips the spawn entirely while keeping the cache
  bookkeeping (air-gapped envs / hermetic tests). `write_cache` returns a bool and `prime` only
  spawns the refresh when the attempt timestamp was actually persisted — if the cache cannot be
  written (no home dir, read-only home, sandbox), the check is skipped rather than re-spawned on
  every command (an un-throttleable check is the runaway itself). Net: the rate-limit handling above
  is the safety net; this throttle fix is why the limit should no longer be hit in normal use.

### Deploy definition normalization (content-hash convergence)
- **The Fabric definition APIs NORMALIZE hand-authored content on first ingest, so `source_hash != deployed_hash` after the first deploy** (discovered building `deploy apply --verify`). A hand-written `notebook-content.py` deployed via `updateDefinition`/create is re-serialized by Fabric (metadata reordering, canonical formatting, notebook-settings auto-binding), so an immediate `deploy plan` (or `apply --verify`) re-fetches a definition whose hash differs from the local source — the item shows `update`/`converged:false` even though the deploy "succeeded". This is NOT a fabio bug: `deploy plan`'s Skip decision compares `source_item.content_hash` to `fetch_definition_hash(deployed)` (`hash_api_parts`), and `--verify` uses the SAME comparison — verified live that both agree (notebook flagged by `--verify` also showed `update` on a fresh `plan`). **Convergence workflow:** deploy once, then `deploy export` the workspace (canonical form the API returns) and deploy THAT — it converges to all-Skip / `no_changes` (verified live). `.platform` is excluded from the hash (the API rewrites `logicalId`), so metadata-only diffs never surface. Platform-only types (Lakehouse/Warehouse) carry a trivial/empty definition whose hash can also differ post-apply; `--verify` reports these as discrepancies too (consistent with `plan`), which is why data stores are best treated as existence-verified. Warehouse `updateDefinition` is `OperationNotSupportedForItem` (warehouses are not definition-updatable), so a plan that marks a Warehouse `update` will fail on apply — expected.

### Data Agent runtime consumption: MCP endpoint (Assistants API retired)
- **The OpenAI Assistants API that backed `data-agent query`/`evaluate` was retired by OpenAI on 2026-08-26**; runtime consumption of a published data agent now goes through its **Model Context Protocol (MCP) Streamable-HTTP endpoint**: `{fabricBase}/mcp/workspaces/{ws}/dataagents/{id}/agent` (the URL `data-agent mcp-url` already printed). Authoritative source: the Fabric "Fabric data agent Python SDK" doc + "Data agent as a Model Context Protocol server". Key protocol facts (verified against the official SDK sample): (1) auth is the SAME Fabric bearer token (`https://api.fabric.microsoft.com/.default`); (2) the agent exposes **exactly ONE tool**; (3) the client flow is `initialize` → `notifications/initialized` → `tools/list` (take `tools[0]`) → `tools/call` with the question bound to the tool's **first `inputSchema` property** (`next(iter(properties))`); (4) the answer is the concatenation of the result's `content[]` **text** blocks. fabio's client (`src/commands/dataagent/mcp.rs`) implements this over Streamable HTTP: it POSTs JSON-RPC with `Accept: application/json, text/event-stream`, parses BOTH a plain-JSON body and an SSE (`text/event-stream`) body (matching the response by JSON-RPC `id`), captures/echoes the `Mcp-Session-Id` header, and advertises `MCP-Protocol-Version: 2025-06-18`. Tool discovery is dynamic (no hardcoded tool name); `first_input_property` prefers a conventionally-named arg (question/query/prompt/input/text), then the first `required`, then the first declared property (robust with `preserve_order`).
- **Capabilities that were Assistants-API artifacts are GONE (not portable to MCP):** per-step SQL/DAX/KQL run-step introspection (`--show-steps`), multi-turn threads (`--thread-id`/`--keep-thread`/`threadId`), answer-attached file download (`--download-files`/`/files` API), and `VisualizeDataset` chart-spec extraction (`--visuals`). The MCP consumption surface returns the answer text only. `data-agent query` now exposes just `--prompt`/`--published-url`/`--raw`/`--stage`/`--timeout` (`--raw` surfaces the full MCP tool result); `evaluate` dropped `--show-steps`. Query output is `{question, answer, tool, raw?}` (no `threadId`/`steps`/`visuals`/`files`).

### Data Agent MCP consumption — live validation findings (Aug 2026)
- **The `require_auth()` return value is a FULL `Authorization` header (`"Bearer <jwt>"`), not a raw token.** Wrapping it again (`format!("Bearer {token}")`) produces `"Bearer Bearer <jwt>"`, which the data-agent MCP endpoint rejects with **HTTP 500** (and HTTP 401 for a non-JWT value). This was a regression introduced by the Assistants→MCP migration and fixed (data-agent query/evaluate now pass the header through unchanged, matching `ontology/search`). Root-caused live: raw curl AND a raw reqwest POST with the identical token returned 200; only fabio's double-`Bearer ` request 500'd. Lesson: `McpClient::connect*(endpoint, auth_header, …)` wants the FULL header value; pass `require_auth()` straight through.
- **The Fabric data-agent MCP endpoint is a Streamable-HTTP MCP server** named `"DataAgent MCP Server"`; it is **stateless** (no `Mcp-Session-Id` header on initialize), advertises `tools`/`resources`/`tasks` capabilities, and exposes **one tool** named `DataAgent_<agentDisplayName>` whose input schema is `{ "userQuestion": string }` (required). fabio's `primary_tool_argument` correctly selects `userQuestion` via its first-`required` fallback (none of the conventional names question/query/prompt/input/text match exactly). A `tools/call` returns `{content:[{type:text,text:…}], isError:bool}`.
- **A published data agent whose orchestrator backend can't run returns a tool result `{isError:true, text:"The Data Agent run failed before producing a result."}`** — this is a SERVICE/CAPACITY-side failure (reproduced identically via raw curl), NOT a fabio issue; fabio surfaces it as an `ApiError` with a get-config hint. Observed on a freshly created+published Lakehouse-backed agent whose SQL analytics endpoint DID have the data (verified `SELECT COUNT(*)`), so it is independent of the data source.
## October 2026 REST spec sync: deployment plans, admin connections, and surge actors

- **DeploymentPlan is a new preview item type:** CRUD uses
  `/workspaces/{workspaceId}/deploymentPlans`; definitions use `plan.yml`,
  `format: DeploymentPlanFormat`, and the usual `InlineBase64` parts envelope.
  List supports `recursive` and `rootFolderId`; updateDefinition supports
  `updateMetadata`; delete supports `hardDelete`.
- **The old REST deployment-plan content example is stale (live, Oct 29):**
  `executableFormat: DeploymentPlanV1` plus `id` is rejected with
  `InvalidContent: Item content cannot be used`. The current `plan.yml` uses
  `$schema: https://developer.microsoft.com/json-schemas/fabric/item/deploymentPlan/definition/plan/1.0.0/schema.json`,
  `version: 1.0.0`, and optional `groups` (an empty array is valid). Creating
  without a definition also succeeds and generates a minimal plan. CRUD and
  canonical getDefinition/updateDefinition round trips work with the current
  schema. See the [definition reference](https://learn.microsoft.com/en-us/rest/api/fabric/articles/item-management/definitions/deployment-plan-definition).
- **Assigned logical identity is independent of getDefinition placeholders (live):**
  a newly API-created item's definition can contain a zero `.platform.config.logicalId`.
  That placeholder can remain zero even after `item update-logical-id` successfully
  assigns a non-zero identity visible in first-class item metadata. Export and
  rename detection must prefer metadata `logicalId`, falling back to definition/Git
  identity only when metadata is absent. Merely sending a `.platform` part on generic
  item creation did not reliably assign the identity; plan-bearing per-item deploys
  now restore it on fresh creations. Existing target identities are checked, never
  silently migrated. The generic create/update/rename round trip was validated live
  without any plan jobs running.
- **Non-empty native orchestration is live-validated separately from artifact storage:**
  a two-group plan with the file order deliberately reversed executed its Wait
  pipeline actions in dependency order (second job start not before first job end).
  An intentional Fail activity in the first action stopped deployment before the
  dependent item was imported; completed/failed work is not rolled back. All items,
  stages, and workspaces were isolated test resources. Job-history `*TimeUtc` values
  can omit a timezone suffix; they still represent UTC, not the caller's local zone.
- **Deployment-plan orchestration references are Beta:** Git
  `updateFromGit` and bulk item-definition import accept only
  `{referenceType:"ByLogicalId",logicalId}`; deployment-pipeline deploy accepts
  only `{referenceType:"ByItemId",itemId}`. Each request must include
  `?beta=true` when the reference is present.
- **An incoming source-stage plan must also be selected:** when calling
  deployment-pipeline deploy with an explicit `items` array, include the
  source plan itself (`itemType: DeploymentPlan`) alongside the selected
  workload items. Merely referencing its ID does not select/import it. This
  differs from using a plan already present in the target stage. Live-verified
  by deploying a notebook and its plan into an isolated empty target workspace.
- **Tenant-admin connection ownership is a two-step transfer:** the admin API
  can assign only the `Owner` role, does not support Group principals, and the
  assignee initially receives `PendingOwner`. The assignee must update the
  connection credentials before ownership becomes effective. Connection
  responses now expose the caller's effective `myRole`, including
  `PendingOwner`.
- **Capacity blocked-actor upsert is specified but not reliable live (Oct 29):**
  the spec describes 200/upsert for an already blocked workspace and 201 for a
  new one. The tested service instead returned HTTP 400 `BadRequest` for a
  duplicate POST, both with identical and changed expiration policies. Initial
  creation, GET, PATCH of the expiration policy, and DELETE work. Use
  `update-blocked-actor` for an existing actor; do not assume create is a safe
  idempotent retry. Mocked tests retain the documented 200/201 transport contract;
  a separate live negative test covers the observed rejection. A capacity has a combined limit of 1,000
  blocked actors, mission-critical actors, and detection rules. Expired blocked
  actors stop enforcement immediately but may remain visible until background
  garbage collection.
- **Wait for workspace capacity assignment before actor tests:**
  `workspace assign-capacity` acknowledges the request before the assignment
  necessarily becomes usable. Poll workspace `capacityId` and
  `capacityAssignmentProgress: Completed` before dependent requests instead of
  retrying arbitrary actor API errors.
- **Workspace/capacity diagnostic observations are live-validated (Nov 2):**
  an isolated assigned workspace was diagnosed with GET-only probes before and
  after a test-owned block, block cleanup, and mission-critical classification.
  The report observed the block without removing it, strict mode rejected the
  blocked report, and capacity-wide surge settings remained unchanged. Inventory
  audits matched the starting workspace/actor sets after cleanup. This validates
  configuration observation, not a capacity stress test or policy precedence
  when contradictory classifications coexist; those remain explicitly unknown.
- **Environment pool activations are job-history resources:** list filtering
  supports only `state eq '<JobHistoryStatus>'`; details add Spark driver,
  executor, dynamic-allocation, and resource-state counts. `runtimeVersion`
  belongs to the top-level activation payload, not `sparkConfiguration`
  (confirmed against the upstream `PoolActivation` schema and
  `environment/examples/GetPoolActivation.json`).
- **Report and semantic-model creation gained API-native modes:** a report can
  use `creationPayload.semanticModelReference` instead of a definition.
  Semantic models can use `creationPayload.oneLakeTables` (maximum 100,
  cross-workspace URLs allowed) or omit both definition and creationPayload to
  create an empty model. Table URLs must use the canonical HTTPS OneLake DFS
  host and either
  `/{workspaceId}/{itemId}/Tables/{tableName}` or
  `/{workspaceId}/{itemId}/Tables/{schemaName}/{tableName}`. Definition and
  creationPayload are mutually exclusive.
- **Native BI creation is live-validated with real Delta data:** empty model
  creation, API-native report creation/binding, and `oneLakeTables` creation
  over a disposable schema-enabled lakehouse all succeed. The latter fixture
  loads two CSV rows and uses a schema-qualified OneLake URL. SQL views are
  not Delta-table fixtures. A schema-less source also returned
  `DirectLakeSchemaError` because the native API looked for a `dbo`-qualified
  table absent from that source schema; do not assume URL validation proves
  source compatibility. For schema-less sources, see the earlier "Direct Lake
  on OneLake vs on SQL" behavior note and the definition-backed generator.
- **Published native BI recipe is verified beyond artifact creation (live, Oct 30):**
  an isolated schema-enabled Delta fixture was used to execute the runtime-served
  `direct-lake-report` commands: native model creation, framing submission,
  observation of a new completed refresh, model introspection, a DAX row-count
  query matching the two loaded rows, native report creation, and persisted model
  binding verification. `refresh_triggered` is submission, not completion; the
  test captures prior refresh IDs so an older completion cannot satisfy the wait.
  No takeover, purge, new credentials, or binding-mode fallback was needed.
- **Gen1 dataflow upgrade request bodies are capped at 13,312 bytes.**

## November 2026 recovery-hint observations

- **Guarded recovery hints are live-validated (Nov 3):** a test-owned block's
  diagnostic nextSteps and strict error hint produced the same concrete deletion
  preview and read-only verification command. Executing the emitted preview kept
  the block intact and carried the existing destructive confirmation notice.
  A bare workspace produced an assignment template with an explicitly missing
  target; filling that input from the approved test fixture and previewing it
  left the workspace unassigned. Workspace/actor inventories matched their
  starting sets after cleanup; no ARM resume or capacity-wide policy change ran.
- **Block metadata is not a causal proof for every workload:** a lightweight,
  isolated Wait pipeline completed soon after manual block creation in a separate
  probe. That single probe did not establish immediate rejection behavior for
  Data Factory jobs (timing/coverage can differ). Recovery hints therefore describe
  observed policy records, not a guaranteed workload failure cause or guaranteed
  repair. Both the record and probe workspace were cleaned up.

## Custom Stream Connector, Share, and Share Subscription item APIs (November 2026 spec)

- **Custom Stream Connector**: workspace item CRUD uses
  `/workspaces/{workspaceId}/customStreamConnectors`; list supports `recursive`,
  `rootFolderId`, and continuation pagination. Create can include `folderId`,
  sensitivity-label settings, and an optional public definition. Definitions use
  `CustomStreamConnectorDefinitionV1`, with `connector.json`, optional
  `resources/*`, `CustomConnectorPackages/*`, and `.platform` parts.
  `getDefinition` accepts `format`; `updateDefinition` accepts `updateMetadata`.
- **Share**: producer-side CRUD uses `/workspaces/{workspaceId}/shares` with the same
  folder-scoped pagination. Its optional definition (`share.json` plus optional
  `.platform`) contains assets, recipients, and policies. Fabric generates
  `properties.invitationUrl`, `shareStatus`, and monotonically increasing
  `shareVersion`; runtime properties are not exported by `getDefinition`.
  Replacing the definition replaces the configured assets, recipients, and policies;
  `updateMetadata` applies `.platform` metadata.
- **Share Subscription**: consumer-side CRUD uses
  `/workspaces/{workspaceId}/shareSubscriptions`; create requires
  `creationPayload.invitationUrl` and supports optional folder/sensitivity-label
  settings. It has no definition endpoints. Status values are `Pending`, `Active`,
  `Revoked`, and `Expired`; `producerTenantDetails` is returned by get but omitted
  from list. The APIs require the Share Subscription, external-share acceptance, and
  Share Item tenant switches.

## November 2026 Fabric REST parity behaviors

- **Copy Job execute schedules** use
  `/copyJobs/{id}/jobs/execute/schedules`; configuration is a complete `Cron`,
  `Daily`, `Weekly`, or `Monthly` object. Execute instances can now be fetched
  individually.
- **Data Agent datasource topics** are `.md` files. Published topics are
  read-only; staging supports list/download/upload/delete/format. Upload sends
  raw `text/markdown` and an optional quoted `If-Match`. Format can be an LRO,
  returns formatted Markdown, and does not modify the original.
- **Data Agent feedback** requires exactly one `beta=true`, user delegated auth,
  and write permission. Results may contain PII. Continuation tokens are opaque,
  user/title-bound, valid for 24 hours, and must be sent without a body or page
  size. Attachment downloads return ZIP bytes, strip sensitivity labels, and
  require `allowDownloadWithoutSensitivityLabel=true`.
- **Environment publish logs** return UTF-8 driver stdout for the latest
  completed Spark-backed publish, successful or failed. Logs over exactly
  50,000,000 bytes are truncated and end with the service marker.
- **Eventstream source responses** add `BusinessEvents` and
  `CustomStreamConnector`. Business Events advanced-filter operators are 19
  PascalCase discriminator values; preserve their casing.
- **Actor auto-detection rules** live under capacity surge protection and
  currently target `AllWorkspaces` only. Threshold is 1-100 percent over a
  rolling 24-hour window; blocks are `Hours` (at least 1) or `Indefinite`.
  Deleting a rule does not clear actors already blocked by it.
- **OneLake file soft-delete** enablement requires 1-365 retention days.
  Disabling drops the configured retention for future use and makes subsequent
  deletes permanent, while already soft-deleted files keep their expiry.
  Mirrored-item retention is unaffected. `fileSoftDelete` can be omitted from a
  successful settings response when the feature/backend lookup is unavailable.
- **Warehouse definitions** now support `dacpac` and `sqlproj` (`sqlproj`
  default) for create/get/update. Create cannot combine `definition` with
  `creationPayload`. Every definition part requires `path`, `payload`, and
  `payloadType`. Microsoft Learn specifies canonical root parts `sqldw.dacpac`
  and `sqldw.sqlproj`; local single-file names must not become arbitrary API part
  names. These contracts are specification/documentation-backed, not all live-verified.
- **Mirrored Catalog discovery/status APIs are GA** and no longer take
  `beta=true`.
- **Domains are GA-only**: the old preview domain definitions/endpoints were
  removed. Domain limits are documented per minute per principal.
- **Platform principal references no longer expose `objectType`**; Fabio did not
  model that removed response-only field.
- New and updated APIs consistently document `429` with `Retry-After`; Fabio's
  shared HTTP client retains bounded known-rejection retries and submission
  uncertainty; the new raw Markdown transport must preserve that policy.

### November consolidation live acceptance follow-up

- **Fixture access was stale, not a reason to grant roles.** The original private
  bindings were absent from the active identity's visible inventory. Fresh fixtures
  in an isolated workspace on an accessible paid capacity removed those blockers.
  No existing workspace, directory role, application consent, or tenant setting
  was changed.
- **Verified live:** Custom Stream Connector creation, metadata updates, definition
  round-trip and deletion; Copy Job disabled-schedule CRUD and exact execute-instance
  lookup; Warehouse SQL project and DACPAC export/update preserving synthetic rows,
  plus definition-on-create reproducing schema without copying rows; Data Agent
  create/update dry-run isolation and actual metadata updates; datasource topic
  upload/read/update/format/publish/delete; and OneLake retention enable/change/disable
  with persisted settings checks. Published topics remained readable after deleting
  the staging copy.
- **Warehouse exported part names differ from the documented upload examples.**
  The service returned a root project filename derived from the warehouse name,
  rather than always `sqldw.sqlproj`. Preserve returned paths when round-tripping
  an envelope. Root `*.sqlproj`/`*.dacpac` requirements now accept these exports
  without false strict-validation warnings; nested project files alone do not
  satisfy the root-part requirement.
- **The live topic service accepted a stale `If-Match` header.** The supplied ETag
  was quoted and changed after each successful upload, yet another write using the
  old value succeeded. This contradicts the documented conditional-write promise.
  Fabio now rejects an already-stale/unverifiable client snapshot before mutation,
  still sends the header, and returns a snapshot/race warning. This is deliberately
  NOT advertised as atomic compare-and-swap. Mock tests separately verify the
  actual outgoing header and absence of mutation when the snapshot mismatches.
- **Publish acknowledgement is not log readiness.** `environment publish` returned
  `publish_started`; immediate log retrieval returned `PublishInProgress`. Observing
  that same publish later produced a nonempty UTF-8 driver log and truncation metadata.
  No second publish was submitted to obtain the log.
- **Capacity-wide actor rules were isolated.** A new empty F2 capacity supported the
  full rule create/list/show/update/delete lifecycle. The capacity was deleted and
  ARM absence verified; one inventory read briefly lagged the successful delete,
  so cleanup used another read rather than replaying deletion. Shared-capacity
  rules were never modified.
- **ARM name availability uses POST without allocating a resource.** The existing
  generic write guard incorrectly blocked this action under `--readonly`. Its
  dedicated readonly transport and validated path now pass both a mock contract
  and a live name-availability request; ordinary ARM writes remain guarded.
- **Cleanup verified:** every session-owned artifact and workspace was removed,
  the dedicated capacity was absent, and the original paid capacity retained its
  SKU/state. Raw evidence and all resource bindings remain private outside Git.
- **Still blocked/not exercised:** Share creation returned a disabled-tenant-setting
  error, while tenant-setting inspection was unavailable to the current identity.
  Its token lacked tenant-admin scopes; a non-interactive Azure CLI request for
  `Tenant.Read.All` was rejected with `AADSTS65002` (first-party preauthorization).
  No new consent, role grant, unverified setting mapping, or enablement was attempted. Share
  Subscription creation consequently lacked a session-owned invitation. Feedback
  search returned `EntityNotFound` even though the newly published agent and its
  published topics were readable. A feedback-backend/published-title prerequisite
  remains unresolved; no synthetic feedback-with-attachment fixture was available
  for show/download tests. These are not counted as passed lifecycles.

## November 2026 Microsoft IQ, Playbook, PostgreSQL, and Sharing API Behaviors

- **IQ pointer and empty-result contract:** The pointer discriminator is `data.uri.$type`, not the result's content media `type`. `MicrosoftIQSkillReference` is one known URL pointer, and the union is open; preserve unknown fields/types and nullable `score`/`lexicalMatch` without following URLs. `inScope:false` is a valid no-entitled-context observation and is not an OAuth error; `true` does not guarantee query relevance. Readonly envelope guards reject malformed/error-bearing scope/retrieval replies rather than reporting false/empty success. `tokenBudget` is positive signed int32, default 2048. Synthetic tests exercise nonempty pointer/projection cases; no nonempty tenant fixture or cross-principal filtering is claimed by this guidance.
- **IQ guidance acceptance (November 2026):** Exact scope, retrieval and bounded projection live tests passed using readonly POSTs. A separate minimal scope/count probe confirmed `inScope:false` and zero results for the synthetic query. This validates the empty/readonly/projection boundary, not nonempty context grounding, content access or cross-principal filtering. No pointer was fetched and no context/permission/tenant setting was changed.

- Microsoft IQ `retrieve` and `amIInScope` are synchronous, semantically read-only POSTs. Retrieval is tenant-wide, permission-filtered, unpaged, capped at 50 results, and an empty permitted result is a successful `200`; `inScope` refers to visible context, not OAuth scope.
- Playbook logical paths are ASCII percent-encoded per segment while literal `/` separators remain in the route. Rename mode omits the body and sends the current encoded path in `x-ms-rename-source`; renames may change only the leaf within its current parent.
- Playbook public definitions use `PlaybookV1`, with exactly one `PlaybookV1.json` part and an optional `.platform` part. Context payloads are discriminated between embedded content and typed references.
- PostgreSQL Database public definitions use format `pgschema` and part `definition.pgschema`. Create accepts a definition or `creationPayload`; an explicit null payload is valid. Delete is always immediate and permanent. `allowTableRebuild` can rebuild objects and lose affected data.
- Lakehouse semantic-view list/publish, ontology version operations, Share management, and Share Subscription provisioning operations require `beta=true`.
- SQL endpoint metadata-sync upgrade has separate status, preflight, and upgrade endpoints. Upgrade is irreversible and table-level failures are returned in the upgrade result.
- **November 18 live acceptance:** Disabled custom live-pool schedules completed create/show/update/delete without submitting hydration. Ontology versions completed create/show/update/list/restore/delete on an owned empty ontology; restore succeeded with an empty/null response. IQ scope/retrieve reads succeeded, with no permitted retrieval results; this does not verify nonempty grounding. See `.agents/PR-206-VALIDATION-AND-QOL.md` for the acceptance boundary and exact regression tests.
- **November 18 rollout limits (observed, not inferred gates):** Playbook creation returned `MiqArtifactLifecycleForwardingFailed` (HTTP 500), retaining unknown submission evidence and `retriable:false`; read-only reconciliation found no Playbook, and no create retry was attempted. PostgreSQL and Share creation returned feature-disabled forbidden responses; no exact setting name was verified or registered. SQL metadata migration status/preflight returned `EntityNotFound` even though the fixture's SQL endpoint itself was readable. These are blocked lifecycles, not successful feature validation or proof of a specific rollout/configuration cause. Tenant settings, external recipients, and existing endpoints were left unchanged.
