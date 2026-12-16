---
name: fabio-data-engineering
description: >-
  Intent-scoped fabio skill for Fabric data engineering with code and orchestration: notebooks, Spark (Livy sessions, job definitions), Spark environments/libraries, data pipelines, copy jobs, and job scheduling. Use to author and run transformation code and orchestrate it. Triggers: "notebook", "run notebook", "pyspark", "spark job", "livy", "spark environment", "data pipeline", "copy job", "schedule job", "orchestrate", "etl code".
license: MIT
---

# fabio-data-engineering — Data Engineering — notebooks, Spark, pipelines, scheduling

> **Generated file — do not edit by hand.** This intent-scoped sub-skill of the `fabio` skill is generated from fabio's command schema plus authored judgment. Regenerate with `cargo test generate_subskills -- --ignored`. For install, auth, output envelope, global flags, and agent-safety rules, see the root `fabio` skill.

> **Prefer runtime introspection.** This index is a snapshot; the installed binary is always authoritative. Use `fabio context agent --group <group>` and `fabio context describe <group> <command>` for exact flags and output shapes.

## When to use
- GET-only environment/Spark triage: environment diagnostics combines explicit configuration/history and selected monitoring session observations, without launching or publishing anything.
- Creating/updating notebooks and running them (with parameters, --wait).
- Running Spark job definitions or interactive Livy sessions.
- Managing Spark environments (libraries, compute settings) and publishing them.
- Building and running data pipelines; copy jobs for data movement.
- Scheduling recurring runs of notebooks/pipelines/SJDs via the job scheduler.
- Orchestrating with Apache Airflow jobs, running dbt (data-build-tool) jobs, or mounting an Azure Data Factory.

## When NOT to use (route elsewhere)
- Loading files/tables into a lakehouse -> use fabio-lakehouse.
- Low-code Power Query ETL -> use fabio-dataflows.
- T-SQL transformation in a warehouse -> use fabio-warehouse-sql.
- CI/CD promotion of these items across environments -> use fabio-deploy-cicd.

## Command index

Generated from fabio's command schema. For full flag details use `fabio context agent --group <group>` or `fabio context describe <group> <command>`.

### fabio notebook
Manage notebooks

| Command | Mutates | Description |
|---|---|---|
| `fabio notebook create` | yes | Create a new notebook |
| `fabio notebook delete` | yes | Delete a notebook |
| `fabio notebook get-definition` | no | Get the definition (source code) of a notebook |
| `fabio notebook get-job-instance` | no | Get details of a specific job instance |
| `fabio notebook get-livy-session` | no | Get details of a Livy session |
| `fabio notebook list` | no | List notebooks in a workspace |
| `fabio notebook list-livy-sessions` | no | List Livy sessions for a notebook |
| `fabio notebook run` | yes | Run a notebook |
| `fabio notebook show` | no | Show details of a notebook |
| `fabio notebook status` | no | Check the status of a notebook run |
| `fabio notebook stop` | yes | Stop a running notebook |
| `fabio notebook update` | yes | Update notebook properties (name and/or description) |
| `fabio notebook update-definition` | yes | Update the definition (source code) of a notebook |

### fabio spark
Manage Spark compute (settings, custom pools)

| Command | Mutates | Description |
|---|---|---|
| `fabio spark cancel-statement` | yes | Cancel a running statement (stops the Spark compute it is consuming) |
| `fabio spark create-capacity-pool` | yes | Create a custom Spark pool in a capacity |
| `fabio spark create-livy-session` | yes | Create an interactive Livy session on a lakehouse to run Spark code |
| `fabio spark create-pool` | yes | Create a custom Spark pool |
| `fabio spark delete-capacity-pool` | yes | Delete a capacity Spark pool |
| `fabio spark delete-livy-session` | yes | Delete (stop) an interactive Livy session |
| `fabio spark delete-pool` | yes | Delete a custom Spark pool |
| `fabio spark get-advice` | no | Get Spark advisor real-time advice for a Spark application (monitoring API) |
| `fabio spark get-capacity-pool` | no | Get details of a capacity Spark pool |
| `fabio spark get-capacity-settings` | no | Get capacity-level Spark settings |
| `fabio spark get-livy-session` | no | Get details of a Livy session |
| `fabio spark get-logs` | no | Get Spark driver / executor / livy logs for a Spark application (monitoring API) |
| `fabio spark get-pool` | no | Show details of a custom Spark pool |
| `fabio spark get-resource-usage` | no | Get the resource usage timeline for a Spark application (monitoring API) |
| `fabio spark get-settings` | no | Get workspace-level Spark settings (custom pools, starter pools, etc.) |
| `fabio spark get-statement` | no | Get the current state and output of a statement (read-only; poll until `available`) |
| `fabio spark list-capacity-pools` | no | List custom Spark pools in a capacity |
| `fabio spark list-livy-sessions` | no | List Livy sessions in a workspace |
| `fabio spark list-pools` | no | List custom Spark pools in a workspace |
| `fabio spark run` | yes | One-shot: create a session, run code, return output, then delete the session |
| `fabio spark run-statement` | yes | Run a statement (Spark/PySpark/Spark-SQL/R) on an existing Livy session |
| `fabio spark submit-statement` | yes | Submit a statement WITHOUT waiting (async) — returns the statement id to poll/cancel |
| `fabio spark update-capacity-pool` | yes | Update a capacity Spark pool |
| `fabio spark update-capacity-settings` | yes | Update capacity-level Spark settings |
| `fabio spark update-pool` | yes | Update a custom Spark pool |
| `fabio spark update-settings` | yes | Update workspace-level Spark settings |

### fabio spark-job-definition
Manage Spark job definitions (batch Spark jobs)

| Command | Mutates | Description |
|---|---|---|
| `fabio spark-job-definition create` | yes | Create a new Spark job definition |
| `fabio spark-job-definition delete` | yes | Delete a Spark job definition |
| `fabio spark-job-definition get-definition` | no | Get the definition of a Spark job definition |
| `fabio spark-job-definition get-livy-session` | no | Get details of a Livy (Spark) session for a Spark job definition |
| `fabio spark-job-definition list` | no | List Spark job definitions in a workspace |
| `fabio spark-job-definition list-livy-sessions` | no | List Livy (Spark) sessions for a Spark job definition |
| `fabio spark-job-definition run` | yes | Run a Spark job definition (requires execute permission on the item) |
| `fabio spark-job-definition show` | no | Show details of a Spark job definition |
| `fabio spark-job-definition update` | yes | Update Spark job definition properties (name and/or description) |
| `fabio spark-job-definition update-definition` | yes | Update the definition of a Spark job definition |

### fabio environment
Manage environments (Spark compute, libraries, publish)

| Command | Mutates | Description |
|---|---|---|
| `fabio environment cancel-publish` | yes | Cancel a pending publish operation |
| `fabio environment create` | yes | Create a new environment |
| `fabio environment create-custom-live-pool-schedule` | yes | Create a recurring custom live-pool schedule |
| `fabio environment delete` | yes | Delete an environment |
| `fabio environment delete-custom-live-pool-schedule` | yes | Delete a custom live-pool schedule |
| `fabio environment delete-staging-library` | yes | Delete a staging library by name |
| `fabio environment diagnostics` | no | Diagnose environment publishing, pool activation history, and an explicitly selected monitoring session |
| `fabio environment export-libraries` | no | Export external libraries configuration (published) |
| `fabio environment export-staging-libraries` | no | Export external libraries configuration (staging) |
| `fabio environment get-definition` | no | Get the definition of an environment |
| `fabio environment get-publish-log` | no | Get the latest completed environment publish driver log |
| `fabio environment get-spark-settings` | no | Get the published Spark settings (compute/pool/driver/executor) |
| `fabio environment get-staging-spark-settings` | no | Get the staging (draft) Spark settings |
| `fabio environment import-staging-libraries` | yes | Import external libraries configuration into staging |
| `fabio environment list` | no | List environments in a workspace |
| `fabio environment list-custom-live-pool-schedules` | no | List custom live-pool schedules |
| `fabio environment list-libraries` | no | List published libraries of an environment |
| `fabio environment list-pool-activations` | no | List custom live-pool activations and job history |
| `fabio environment list-staging-libraries` | no | List staging libraries of an environment |
| `fabio environment publish` | yes | Publish staged changes to an environment |
| `fabio environment remove-staging-library` | yes | Remove an external library from staging |
| `fabio environment run-custom-live-pool` | yes | Run the environment's custom live pool on demand |
| `fabio environment show` | no | Show details of an environment |
| `fabio environment show-custom-live-pool-schedule` | no | Show a custom live-pool schedule |
| `fabio environment show-pool-activation` | no | Show detailed diagnostics for a pool activation |
| `fabio environment update` | yes | Update environment properties (name and/or description) |
| `fabio environment update-custom-live-pool-schedule` | yes | Update a custom live-pool schedule |
| `fabio environment update-definition` | yes | Update the definition of an environment |
| `fabio environment update-staging-spark-compute` | yes | Update staging Spark compute configuration |
| `fabio environment upload-staging-library` | yes | Upload a custom library file into staging |

### fabio data-pipeline
Manage data pipelines (orchestration, scheduling)

| Command | Mutates | Description |
|---|---|---|
| `fabio data-pipeline create` | yes | Create a new data pipeline |
| `fabio data-pipeline create-schedule` | yes | Create a schedule for a data pipeline |
| `fabio data-pipeline delete` | yes | Delete a data pipeline |
| `fabio data-pipeline delete-schedule` | yes | Delete an execute schedule for a data pipeline |
| `fabio data-pipeline get-definition` | no | Get the definition of a data pipeline |
| `fabio data-pipeline get-instance` | no | Get a specific execute job instance for a data pipeline |
| `fabio data-pipeline get-schedule` | no | Get a specific execute schedule for a data pipeline |
| `fabio data-pipeline list` | no | List data pipelines in a workspace |
| `fabio data-pipeline list-instances` | no | List execute job instances for a data pipeline |
| `fabio data-pipeline list-schedules` | no | List execute schedules for a data pipeline |
| `fabio data-pipeline run` | yes | Run a data pipeline |
| `fabio data-pipeline show` | no | Show details of a data pipeline |
| `fabio data-pipeline update` | yes | Update data pipeline properties (name and/or description) |
| `fabio data-pipeline update-definition` | yes | Update the definition of a data pipeline |
| `fabio data-pipeline update-schedule` | yes | Update an execute schedule for a data pipeline |

### fabio copy-job
Manage copy jobs (data movement)

| Command | Mutates | Description |
|---|---|---|
| `fabio copy-job create` | yes | Create a new copy job |
| `fabio copy-job create-schedule` | yes | Create an execute schedule |
| `fabio copy-job delete` | yes | Delete a copy job |
| `fabio copy-job delete-schedule` | yes | Delete an execute schedule |
| `fabio copy-job get-definition` | no | Get the definition of a copy job |
| `fabio copy-job list` | no | List copy jobs in a workspace |
| `fabio copy-job list-runs` | no | List execute job instances for a copy job |
| `fabio copy-job list-schedules` | no | List execute schedules for a copy job |
| `fabio copy-job reset` | yes | Reset a copy job (all entities or selected entities) |
| `fabio copy-job run` | yes | Run a copy job on demand |
| `fabio copy-job show` | no | Show details of a copy job |
| `fabio copy-job show-run` | no | Show an execute job instance |
| `fabio copy-job show-schedule` | no | Show an execute schedule |
| `fabio copy-job update` | yes | Update copy job properties (name and/or description) |
| `fabio copy-job update-definition` | yes | Update the definition of a copy job |
| `fabio copy-job update-schedule` | yes | Update an execute schedule |

### fabio job-scheduler
Manage item job scheduling (run, cancel, schedules)

| Command | Mutates | Description |
|---|---|---|
| `fabio job-scheduler cancel-instance` | yes | Cancel a running job instance |
| `fabio job-scheduler create-schedule` | yes | Create a schedule for an item job type |
| `fabio job-scheduler delete-schedule` | yes | Delete a schedule |
| `fabio job-scheduler get-instance` | no | Show details of a job instance |
| `fabio job-scheduler get-schedule` | no | Show details of a specific schedule |
| `fabio job-scheduler list-instances` | no | List job instances for an item |
| `fabio job-scheduler list-schedules` | no | List schedules for an item job type |
| `fabio job-scheduler run-on-demand` | yes | Run an on-demand job (requires execute permission on the item) |
| `fabio job-scheduler update-schedule` | yes | Update an existing schedule |

### fabio apache-airflow-job
Manage Apache Airflow jobs (DAGs, environments, pools)

| Command | Mutates | Description |
|---|---|---|
| `fabio apache-airflow-job create` | yes | Create a new Apache Airflow job |
| `fabio apache-airflow-job create-pool-template` | yes | Create a pool template |
| `fabio apache-airflow-job delete` | yes | Delete an Apache Airflow job |
| `fabio apache-airflow-job delete-file` | yes | Delete a file from the Airflow job |
| `fabio apache-airflow-job delete-pool-template` | yes | Delete a pool template |
| `fabio apache-airflow-job deploy-requirements` | yes | Deploy requirements.txt to the environment |
| `fabio apache-airflow-job get-compute` | no | Get environment compute information |
| `fabio apache-airflow-job get-definition` | no | Get the definition of an Apache Airflow job |
| `fabio apache-airflow-job get-environment` | no | Get environment status |
| `fabio apache-airflow-job get-file` | no | Get (download) a file from the Airflow job |
| `fabio apache-airflow-job get-pool-template` | no | Get a pool template |
| `fabio apache-airflow-job get-settings` | no | Get environment settings |
| `fabio apache-airflow-job get-workspace-settings` | no | Get workspace-level Airflow settings |
| `fabio apache-airflow-job list` | no | List Apache Airflow jobs in a workspace |
| `fabio apache-airflow-job list-files` | no | List files (DAGs) in the Airflow job |
| `fabio apache-airflow-job list-libraries` | no | List installed libraries in the environment |
| `fabio apache-airflow-job list-pool-templates` | no | List pool templates |
| `fabio apache-airflow-job show` | no | Show details of an Apache Airflow job |
| `fabio apache-airflow-job start-environment` | yes | Start the Airflow environment |
| `fabio apache-airflow-job stop-environment` | yes | Stop the Airflow environment |
| `fabio apache-airflow-job update` | yes | Update Apache Airflow job properties (name and/or description) |
| `fabio apache-airflow-job update-compute` | yes | Update the compute configuration for the Airflow job environment (pool template) |
| `fabio apache-airflow-job update-definition` | yes | Update the definition of an Apache Airflow job |
| `fabio apache-airflow-job update-settings` | yes | Update environment settings |
| `fabio apache-airflow-job update-workspace-settings` | yes | Update workspace-level Airflow settings |
| `fabio apache-airflow-job upload-file` | yes | Upload a file to the Airflow job |

### fabio data-build-tool-job
Manage data build tool jobs (dbt-style transformations) [preview]

| Command | Mutates | Description |
|---|---|---|
| `fabio data-build-tool-job create` | yes | Create a new data build tool job [preview] |
| `fabio data-build-tool-job delete` | yes | Delete a data build tool job [preview] |
| `fabio data-build-tool-job get-definition` | no | Get the definition of a data build tool job [preview] |
| `fabio data-build-tool-job list` | no | List data build tool jobs in a workspace [preview] |
| `fabio data-build-tool-job run` | yes | Run a data build tool job on-demand [preview] |
| `fabio data-build-tool-job show` | no | Show details of a data build tool job [preview] |
| `fabio data-build-tool-job update` | yes | Update data build tool job properties (name and/or description) [preview] |
| `fabio data-build-tool-job update-definition` | yes | Update the definition of a data build tool job [preview] |

### fabio mounted-data-factory
Manage Mounted Data Factories (ADF integration)

| Command | Mutates | Description |
|---|---|---|
| `fabio mounted-data-factory create` | yes | Create a new Mounted Data Factory |
| `fabio mounted-data-factory delete` | yes | Delete a Mounted Data Factory |
| `fabio mounted-data-factory get-definition` | no | Get the definition of a Mounted Data Factory |
| `fabio mounted-data-factory list` | no | List Mounted Data Factorys in a workspace |
| `fabio mounted-data-factory show` | no | Show details of a Mounted Data Factory |
| `fabio mounted-data-factory update` | yes | Update Mounted Data Factory properties |
| `fabio mounted-data-factory update-definition` | yes | Update the definition of a Mounted Data Factory |

## Must / Prefer / Avoid
### MUST
- For a requested live-pool preview, include --dry-run in the command itself; labelling an unguarded submission 'do not execute' is not a dry-run preview. Inspect an already accepted job with --readonly and its exact receipt scope, never by submitting it again.
- For explicit Project Osmos requests, explain that the upstream task interface and MWC authentication exist but Fabio has no osmos create/run lifecycle. Direct the user to the reviewed upstream project-osmos skill only with permission to install/execute it; never substitute Fabric data-agent Q&A or Cosmos DB. Read-only listing is not execution approval: separately review the full outcome, resource scope, capacity/cost and write/schema policies. After a task submission timeout preserve task/message IDs, routing and recovery state; inspect the same task read-only, never recreate or replay automatically.
- Use --file for notebook source (.py and .ipynb are auto-detected); fabio wraps the format — do NOT hand-build ipynb JSON.
- Use --wait/--timeout on notebook/pipeline/SJD runs to observe completion.
- Bind a notebook to its default lakehouse with --lakehouse at create time when it reads/writes lakehouse tables.

### PREFER
- Preview release-contract hydration configuration without enabling compute: fabio environment update-staging-spark-compute --workspace <WS> --id <ENV> --compute-api release --custom-live-pool-support Disabled --max-clusters-to-hydrate 1 --cluster-idle-timeout PT20M --custom-live-pool-lifespan PT30M --dry-run. Use --spark-property KEY=VALUE for shape-aware typed merging; raw --file/--content must already match the selected API. Publishing and hydration remain separate approved operations.
- Existing live-pool job inspection: fabio job-scheduler get-instance --workspace <WS> --id <ENV> --job-instance-id <JOB> --readonly. New hydration preview with explicitly requested timeout cancellation: fabio environment run-custom-live-pool --workspace <WS> --id <ENV> --wait --timeout <SECONDS> --cancel-on-timeout --dry-run. Omit cancellation unless the user requested it; do not strip dry-run without execution approval.
- --file (a written code file) over --content, which is only for small inline snippets.
- job-scheduler create-schedule for recurring runs over external cron.
- Spark environments to manage libraries once instead of per-notebook installs.
- Runtime introspection (context agent --group notebook|spark|data-pipeline) over guessing flags.

### AVOID
- Constructing ipynb JSON manually — pass the file and let fabio handle wrapping.
- Assuming a run is done without --wait (async jobs return before completion).
- Ignoring cold-start latency on small capacity (first Spark run takes minutes).

## Key gotchas
- environment run-custom-live-pool now shares receipt-aware job execution: --wait observes only the accepted job, --timeout 1-3600 bounds observation (default 300), and --cancel-on-timeout requires --wait plus explicit approval. Retain jobInstanceId/jobReceipt; receiptPersisted:false, timeout and cancel_requested never authorize replay or prove released capacity. A pool job can run for its configured lifespan, so Completed is not a warm-readiness check. See custom-live-pool-job.
- Custom live pools need a custom Spark pool and a published enabled Environment. Explicit --compute-api release selects beta=false and array sparkProperties on get-spark-settings/get-staging-spark-settings/update-staging-spark-compute. Default beta keeps the legacy dictionary contract. Hydration flags require explicit release selection; mismatched raw shapes, duplicate or malformed release properties fail before a PATCH. Typed merging retains unrelated entries/order/unknown fields but is not atomic; coordinate writers. Never silently switch contracts or fall back to starter pools.
- Custom live-pool schedule CRUD uses environment jobs/runCustomLivePool/schedules. Keep test schedules disabled; schedule creation does not prove a pool was hydrated. run-custom-live-pool submits compute work and returns its job identity; do not replay an accepted or uncertain submission to obtain status.
- Project Osmos is a remote autonomous data-engineering service, not Fabric data-agent Q&A or a Fabio command group. Upstream task/MWC interfaces exist and read-only discovery was verified, but built-in lifecycle mutations are deferred. Route explicit Osmos requests to the reviewed upstream skill only with installation/execution approval; never invent fabio osmos commands, assume the default lakehouse limits scope or recreate a task after uncertainty. See project-osmos.
- A cloud connection blocked by DMTS_BlockedByAuthenticationKindPolicies or inter-tenant data-loss-prevention needs tenant-admin allowlist review, not a password reset, workspace grant or identity/credential-mode switch. Do not retry or weaken enforcement automatically. See connection-policies.
- environment diagnostics --workspace <WS> --id <ENV> inspects publishing/compute and bounded activation history. Select --activation-id for one resource breakdown; do not assume history is newest-first or Succeeded means clusters are currently warm. Staging differences require review, not automatic publishing.
- For session-only triage, environment diagnostics accepts --workspace, --item-type, --item-id and --livy-id without --id; this is the supported session-only invocation, not a missing environment ID. CLI item-type values are lower-case notebook|spark-job-definition|lakehouse, not response enum labels such as Notebook. It reads workspace defaults rather than inventing an environment. Supplying both selections proves no attachment or causality. --include-logs returns metadata only, internally selecting driver stderr and Livy metadata. See spark-diagnostics.
- Typed --state on environment list-pool-activations is server-side and conflicts with raw --filter. spark list-livy-sessions --state filters the returned page or --all result, so preserve continuationToken. Monitoring uses NotStarted/InProgress/Succeeded/Failed/Cancelled/Unknown, not interactive Livy idle/busy/dead.
- environment show-pool-activation --follow is bounded by --max-duration including in-flight reads. It stops on Succeeded, Failed OR Cancelled; follow_complete reason complete is terminal, not success. Unknown states are not terminal. Follow requires JSON output without --query and never changes activation policy.
- Use connection diagnostics --workspace <WS> --item <ITEM> for scoped connection-reference triage. Automatic/SSO references may have no connection ID; PendingOwner is not effective ownership. Caller role/identity metadata is not proof of working source credentials. Do not automatically test credentials, grant roles, or transfer ownership.
- Capacity-specific run failures may suggest scoped read-only workspace diagnostics without hidden probes. Those errors do not identify a removable block: diagnose first. Confirmed policy records can yield guarded remediation previews requiring approval, never an automatic run retry or policy change; see remediation-hints.
- Watch a running job to completion with 'job-scheduler get-instance --follow': fabio polls the instance on --interval (default 5s), streams NDJSON per cycle, and STOPS EARLY when the status is terminal (Completed/Failed/Cancelled/Deduped) — or when --max-duration / Ctrl-C bounds it (reason 'complete' vs 'max_duration'). Use it to watch an already-running instance (from list-instances or a run-on-demand without --wait); run-on-demand --wait already blocks for jobs you start. Same terminal-aware bounded-follow works on 'operation get-state --follow' (LRO watching: Succeeded/Failed/Canceled/Undefined).
- Notebook source cells must be a list of strings in ipynb; fabio builds this for you from --file/--content.
- First Spark run on a small capacity is a 2-5 min cold start; LRO may report 430 TooManyRequestsForCapacity when the capacity is saturated.
- Environment library changes require a publish (staging/publish) before they take effect.
- Fabric Runtime 2.0 (Spark 4.1 / Delta 4.2, Python 3.13) is GA and bare environments in November 2026 validation defaulted to 2.0. Read the selected environment's actual runtime instead of assuming 1.3 or changing it while selecting an API contract. An explicitly approved runtime upgrade can break Python/wheel libraries; review library compatibility and any required republish/removal sequence separately. Delta 4.2 experimental features remain Spark-experience-specific; do not enable them on tables shared across other Fabric workloads automatically.
- Environment custom live pools pre-hydrate clusters to reduce cold starts. Explicitly select --compute-api release with --custom-live-pool-support Enabled and hydration flags; the capacity-dependent ceiling is returned as instancePool.maxClustersToHydrateLimit. Disabled retains settings, while --clear-custom-live-pool-settings removes them. Configuring/publishing is not authorization to run hydration.
- Environment Spark compute, libraries, and publish have parallel beta/stable API shapes. Compute defaults explicitly to beta=true for compatibility and supports opt-in --compute-api release (beta=false). Other preview-shaped handlers still pin beta=true. The service default switch was postponed to March 31, 2027; never rely on an omitted beta parameter or silently translate payloads.
- Spark monitoring uses the validated sparkApplicationId from a selected session. attemptNumber is an observed counter, not a verified URL attempt ID; do not manufacture --attempt-id from it. Without a verified attempt ID the application APIs resolve the service default; diagnostics explicitly marks attemptPinned:false and does not retry guessed attempts. Driver/executor metadata needs --file-name even with --meta (for example stderr); Livy metadata needs neither --app-id nor a file name. Session and environment observations do not prove source authorization or application health.
- On-demand job triggers return 202 with the instance id in the Location header (fabio reads it); --wait polls to completion. Copy jobs use their dedicated /copyJobs/{id}/jobs/execute/instances endpoint, honor Retry-After before the first poll, expose copy-job list-runs/show-run, and manage execute schedules with list/create/show/update/delete-schedule. A timeout shorter than Retry-After expires without polling early. Schedule configuration is a complete JSON object with Cron|Daily|Weekly|Monthly type.
- environment get-publish-log returns UTF-8 driver stdout for the latest completed publish that ran Spark, whether it succeeded or failed. Inspect contentDisposition/contentType and truncated; the service caps logs at exactly 50,000,000 bytes and appends its truncation marker. No log exists until the Spark-backed publish job completes.
- A newly created Copy Job is an empty shell, not a reliable runnable fixture. Lakehouse-to-lakehouse jobs CAN be authored over REST: update copyjob-content.json with properties.source/destination type LakehouseTable, connectionSettings type Lakehouse and typeProperties {workspaceId,artifactId,rootFolder:'Tables'}, plus activities[].properties with source/destination datasetSettings.table, destination writeBehavior:'Append', translator type TabularTranslator, and typeConversionSettings.typeConversion. This shape was live-validated copying real rows; no portal or external connection is required. Verify the persisted activities before running.
- Interactive Spark from the CLI uses the INTERACTIVE Livy API (per-lakehouse), which is DISTINCT from the read-only monitoring commands 'spark list-livy-sessions'/'get-livy-session' (workspace-wide, list only). To run code: 'spark run --workspace <WS> --lakehouse <LH> --code "..." --language pyspark|scala|sql|r' is the one-shot primitive (create session -> wait idle -> run -> return output -> ALWAYS delete). Add --high-concurrency (optionally --session-tag <tag>) for a High-Concurrency session: concurrent runs sharing a tag pack onto ONE Spark session (isolated REPLs) — this uses a SEPARATE /highConcurrencySessions endpoint, NOT a Spark --conf. For multiple statements on one warm session use 'spark create-livy-session --wait' + 'spark run-statement --session-id' + 'spark delete-livy-session'. Async statement control: 'spark submit-statement' returns immediately with a statementId, 'spark get-statement' polls it, and 'spark cancel-statement' STOPS it — important because 'run-statement --timeout' only bounds the WAIT; the statement keeps RUNNING and consuming Spark capacity after a timeout until you cancel it. Gotchas: a cold session takes ~100s to reach 'idle' (--timeout defaults to 300s); Spark SQL results are NOT text/plain — they come back under data['application/json'] as {schema, data:[[...]]}, while pyspark/scala print output is in 'text'; a session created with create-livy-session keeps consuming capacity until delete-livy-session (the one-shot 'run' self-cleans).

## Troubleshooting
| Symptom | Fix |
|---|---|
| Notebook run returns before the work is done | Add --wait --timeout <secs>; the run is async (202 + polling). |
| Spark job fails with 430 TooManyRequestsForCapacity | Capacity is saturated; retry later, reduce concurrency, or use a larger capacity. |
| Notebook can't find its lakehouse tables | Create it with --lakehouse $LH so the default lakehouse (trident) metadata is injected. |
| Installed library not available at runtime | Publish the Spark environment (environment staging/publish) and attach it to the notebook. |

## Safety
- Diagnostics/follow do not start work, publish/cancel, or change pools. Historical failure, partial evidence, staging differences and empty advice never authorize a restart, publish, pool change or source probe.
- Deleting a notebook/pipeline/SJD removes its definition — confirm with the user.
- Scheduling a recurring job commits ongoing capacity consumption — confirm cadence and timezone.

## Shared references
Cross-cutting operational guidance (the "common" layer) — consult the relevant topic before non-trivial work:

| Reference | Covers |
|---|---|
| `fabio context best-practices project-osmos` | Project Osmos is a Fabric-hosted autonomous data-engineering agent with a documented upstream task interface and specialized MWC authentication. Read-only discovery was verified live; built-in Fabio task mutations remain deferred pending a dedicated supported transport, state/recovery and safety contract. Do not invent fabio osmos commands or install/run upstream tools automatically. |
| `fabio context best-practices connection-policies` | Recognize DMTS_BlockedByAuthenticationKindPolicies and inter-tenant data-loss-prevention blocks as tenant-admin cloud connection allowlist issues, not bad passwords, missing workspace roles or workspace outbound rules. Never weaken policy or change authentication automatically. |
| `fabio context best-practices throttling` | Fabio bounds known rejection retries and retries safe GET/explicit read-only POST gateway failures. Mutating Fabric POSTs never replay ambiguous 5xx/network failures; accepted/unknown submission evidence and retriable:false forbid automatic resubmission. |
| `fabio context best-practices pagination` | fabio handles pagination via --all (auto-fetch all pages), --continuation-token (resume), and --limit (truncate). Agents rarely need to paginate manually. |
| `fabio context best-practices lro` | Many Fabric operations are async (return 202). fabio polls them automatically. Use --wait for job operations. |
| `fabio context best-practices remediation-hints` | Use existing error hint/hintType/verifyAfter and diagnostic nextSteps to distinguish inspection, review, and approved remediation. Concrete commands are guarded previews, missing inputs stay explicit, metadata is preserved, and hints never execute actions or trigger hidden probes. |
| `fabio context best-practices connection-diagnostics` | GET-only connection diagnostics separates visible metadata, caller effective role, credential configuration, and workspace identity identifiers from untested credential health/source authorization. Inspect one explicit connection or only the references of one selected item; respect bounded scans, Automatic/SSO bindings, PendingOwner, unknown evidence, and strict configuration-only status. |
| `fabio context best-practices spark-diagnostics` | GET-only environment diagnostics connects publishing, published/staging compute, bounded pool activation history, resource breakdown, and an explicitly selected monitoring session/application. Telemetry is application-scoped and not attempt-pinned; raw logs, causal claims, automatic restarts/publishing, and invented IDs are excluded. Typed state filters and bounded activation follow distinguish lifecycle completion from success. |

## See also
- fabio context workflow custom-live-pool-job
- fabio context persona data-engineer
- fabio context workflow lakehouse-etl
- fabio context workflow rti-pipeline
- fabio context blueprint medallion
- fabio context blueprint lambda
- fabio context persona data-solution-architect
