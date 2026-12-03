# Master self-contained typed Lattice 14-node parallel fan-out DAG auditing
# EVERY SINGLE UI component across all 9 domains (all 10 Cockpit views, all
# sub-views/drawers/forms/modals/banners/log-viewer/diff-viewer/800x600 compact
# breakpoints, and live https://kiln.blr.dev web/SSR/Egglog surface).
let Port = { id | Number, label | String, type_tag | String } in
let Node = { id | Number, label | String, x | Number, y | Number, input_ports | Array Port, output_ports | Array Port } in
let Edge = { source | Number, target | Number } in
let EnvVar = { key | String, value | String } in
let SecretEnvVar = { name | String, provider | String, key | String, field | Array String, value | optional | Dyn } in
let ConditionBranch = { label | String, predicate | String } in
let SubworkflowInputMapping = { parent_input | String, child_input | String } in
let SubworkflowOutputMapping = { child_output | String, parent_output | String } in
let ApprovalAuthority = { profile | String, local_actors | Array String, accepted_abilities | Array String, prohibit_self_approval | Bool, delegated_policy_reference | Dyn } in
let ApprovalExpiry = { decision_ttl_millis | Number, resume_ttl_millis | Number, approval_must_be_fresh_at_resume | Bool, clock_source | String } in
let ApprovalReason = { required | Bool, identity_bound | Bool, max_bytes | Number } in
let ApprovalResumeValue = { name | String, type_tag | String } in
let ApprovalResume = { values | Array ApprovalResumeValue, credential_bindings | Array String } in
let ApprovalTerminal = { on_rejection | String, on_expiry | String } in
let ApprovalNodeConfig = { gate_id | String, safe_summary | String, selected_input_ports | Array String, required_artifacts | Array String, authority | ApprovalAuthority, expiry | ApprovalExpiry, reason | ApprovalReason, resume | ApprovalResume, terminal | ApprovalTerminal, required_non_claims | Array String } in
let NodeConfig = { node_id | Number, kind | String, runtime_kind | String, runtime_key | String, effect_policy | String, cache_policy | String, retry_policy | String, artifact_policy | String, command | String, cwd | Array String, env | Array EnvVar, secret_env | Array SecretEnvVar, http_method | String, url | String, headers | Array EnvVar, body | Array String, file_operation | String, file_path | String, file_content | Array String, overwrite | Bool, allowed_roots | Array String, image_path | String, image_allowed_roots | Array String, image_max_bytes | Number, agent_target | String, agent_prompt | String, agent_prompt_file | Array String, agent_output_mode | String, agent_model_hint | Array String, agent_tool_policy | String, agent_context_refs | Array String, agent_cwd | Array String, agent_session | Array String, condition_branches | Array ConditionBranch | default = [], merge_policy | String | default = "", merge_required_inputs | Array String | default = [], subworkflow_name | String | default = "", subworkflow_input_mappings | Array SubworkflowInputMapping | default = [], subworkflow_output_mappings | Array SubworkflowOutputMapping | default = [], approval | Array ApprovalNodeConfig | default = [], timeout_secs | Number, pipe_stdin | Bool } in
let TriggerInputBinding = { input_label | String, source_kind | String, source_name | String, type_tag | String, required | Bool } in
let Trigger = { id | String, workflow_name | String, enabled | Bool, kind | String, webhook_method | String, webhook_path | String, webhook_content_types | Array String, auth_kind | String, auth_provider | String, auth_key | String, auth_field | Array String, auth_header | String, schedule_interval_secs | Number, schedule_next_run_epoch_ms | Number, schedule_missed_run_policy | String, input_bindings | Array TriggerInputBinding, overlap_policy | String, idempotency_policy | String, idempotency_json_pointer | String } in
let Meta = { name | String, description | String, created | String, modified | String } in
let Workflow = { meta | Meta, nodes | Array Node, edges | Array Edge, configs | Array NodeConfig, triggers | Array Trigger } in
let repo_dir = "/home/brittonr/git/OnixResearch/kiln-cockpit-gui" in
let audit_url = "http://127.0.0.1:8095" in
let remote_url = "https://kiln.blr.dev" in
let full_audit_root = "/tmp/kiln-ui-full-audit" in
let cairn_dir = "/tmp/kiln-cairn-ui-audit" in
let make_shell = fun id cmd extra_env timeout => {
  node_id = id, kind = "shell", runtime_kind = "shell", runtime_key = "default",
  effect_policy = "", cache_policy = "", retry_policy = "", artifact_policy = "",
  command = cmd, cwd = [repo_dir], env = extra_env, secret_env = [],
  http_method = "", url = "", headers = [], body = [],
  file_operation = "", file_path = "", file_content = [], overwrite = false, allowed_roots = [],
  image_path = "", image_allowed_roots = [], image_max_bytes = 0,
  agent_target = "", agent_prompt = "", agent_prompt_file = [], agent_output_mode = "",
  agent_model_hint = [], agent_tool_policy = "", agent_context_refs = [], agent_cwd = [], agent_session = [],
  condition_branches = [], merge_policy = "", merge_required_inputs = [],
  subworkflow_name = "", subworkflow_input_mappings = [], subworkflow_output_mappings = [], approval = [],
  timeout_secs = timeout, pipe_stdin = false,
} in
let make_merge = fun id req_inputs => {
  node_id = id, kind = "merge", runtime_kind = "merge", runtime_key = "default",
  effect_policy = "", cache_policy = "", retry_policy = "", artifact_policy = "",
  command = "", cwd = [], env = [], secret_env = [],
  http_method = "", url = "", headers = [], body = [],
  file_operation = "", file_path = "", file_content = [], overwrite = false, allowed_roots = [],
  image_path = "", image_allowed_roots = [], image_max_bytes = 0,
  agent_target = "", agent_prompt = "", agent_prompt_file = [], agent_output_mode = "",
  agent_model_hint = [], agent_tool_policy = "", agent_context_refs = [], agent_cwd = [], agent_session = [],
  condition_branches = [], merge_policy = "collect", merge_required_inputs = req_inputs,
  subworkflow_name = "", subworkflow_input_mappings = [], subworkflow_output_mappings = [], approval = [],
  timeout_secs = 0, pipe_stdin = false,
} in
let make_verdict_condition = fun id => {
  node_id = id, kind = "condition", runtime_kind = "condition", runtime_key = "default",
  effect_policy = "", cache_policy = "", retry_policy = "", artifact_policy = "",
  command = "", cwd = [], env = [], secret_env = [],
  http_method = "", url = "", headers = [], body = [],
  file_operation = "", file_path = "", file_content = [], overwrite = false, allowed_roots = [],
  image_path = "", image_allowed_roots = [], image_max_bytes = 0,
  agent_target = "", agent_prompt = "", agent_prompt_file = [], agent_output_mode = "",
  agent_model_hint = [], agent_tool_policy = "", agent_context_refs = [], agent_cwd = [], agent_session = [],
  condition_branches = [
    { label = "pass", predicate = "contains:AUDIT_VERDICT=PASS" },
    { label = "fail", predicate = "contains:AUDIT_VERDICT=FAIL" },
  ],
  merge_policy = "", merge_required_inputs = [],
  subworkflow_name = "", subworkflow_input_mappings = [], subworkflow_output_mappings = [], approval = [],
  timeout_secs = 0, pipe_stdin = false,
} in
let make_pass_gate = fun id => {
  node_id = id, kind = "file", runtime_kind = "", runtime_key = "",
  effect_policy = "", cache_policy = "", retry_policy = "", artifact_policy = "",
  command = "", cwd = [], env = [], secret_env = [],
  http_method = "", url = "", headers = [], body = [],
  file_operation = "read", file_path = "PASS.ok",
  file_content = [], overwrite = false, allowed_roots = ["audit"],
  image_path = "", image_allowed_roots = [], image_max_bytes = 0,
  agent_target = "", agent_prompt = "", agent_prompt_file = [], agent_output_mode = "",
  agent_model_hint = [], agent_tool_policy = "", agent_context_refs = [], agent_cwd = [], agent_session = [],
  condition_branches = [], merge_policy = "", merge_required_inputs = [],
  subworkflow_name = "", subworkflow_input_mappings = [], subworkflow_output_mappings = [], approval = [],
  timeout_secs = 30, pipe_stdin = false,
} in
let domain_cmd = fun domain cap cmp =>
  "KILN_UI_AUDIT_URL=\"%{audit_url}\" KILN_UI_REMOTE_URL=\"%{remote_url}\" KILN_UI_AUDIT_DIR=\"%{full_audit_root}/%{domain}\" KILN_UI_AUDIT_THEME=dark cargo test --lib --ignore-rust-version --locked %{cap} -- --ignored --nocapture && KILN_UI_AUDIT_URL=\"%{audit_url}\" KILN_UI_REMOTE_URL=\"%{remote_url}\" KILN_UI_AUDIT_DIR=\"%{full_audit_root}/%{domain}\" KILN_UI_AUDIT_THEME=paper cargo test --lib --ignore-rust-version --locked %{cap} -- --ignored --nocapture && KILN_UI_AUDIT_DIR=\"%{full_audit_root}/%{domain}\" cargo test --lib --ignore-rust-version --locked %{cmp} -- --ignored --nocapture"
in
let cairn_cmd =
  "KILN_CAIRN_AUDIT_URL=\"%{audit_url}\" KILN_CAIRN_AUDIT_REPO=onixresearch/kiln KILN_CAIRN_AUDIT_DIR=\"%{cairn_dir}\" KILN_CAIRN_AUDIT_THEME=dark cargo test --lib --ignore-rust-version --locked probe::raster::cairn_audit::audit_cairn_journey_headless -- --ignored --nocapture && KILN_CAIRN_AUDIT_URL=\"%{audit_url}\" KILN_CAIRN_AUDIT_REPO=onixresearch/kiln KILN_CAIRN_AUDIT_DIR=\"%{cairn_dir}\" KILN_CAIRN_AUDIT_THEME=paper cargo test --lib --ignore-rust-version --locked probe::raster::cairn_audit::audit_cairn_journey_headless -- --ignored --nocapture && KILN_CAIRN_AUDIT_DIR=\"%{cairn_dir}\" cargo test --lib --ignore-rust-version --locked probe::raster::cairn_diff::audit_cairn_compare_screenshots -- --ignored --nocapture"
in
let web_cmd =
  "KILN_UI_REMOTE_URL=\"%{remote_url}\" KILN_UI_AUDIT_DIR=\"%{full_audit_root}/kiln-web-surface\" cargo test --lib --ignore-rust-version --locked probe::raster::audit::kiln_web_surface::audit_kiln_web_surface_probe -- --ignored --nocapture"
in
let cargo_env = [
  { key = "CARGO_TARGET_DIR", value = "%{repo_dir}/target" },
  { key = "CARGO_INCREMENTAL", value = "0" },
] in
(
  {
    meta = {
      name = "audit-all-cockpit-ui",
      description = "Master 14-node parallel Lattice fan-out DAG auditing EVERY UI component across all 9 domains (48 Dark+Paper UI states = 96 PNGs, all sub-views/drawers/forms/modals/banners/log-viewer/diff-viewer/800x600 compact breakpoints, and live https://kiln.blr.dev web/SSR/Egglog surface).",
      created = "2026-12-03T17:38:00+00:00",
      modified = "2026-12-04T15:18:00+00:00",
    },
    nodes = [
      { id = 0, label = "Build Cockpit headless audit binary", x = 0, y = 0, input_ports = [{ id = 0, label = "stdin", type_tag = "string" }], output_ports = [{ id = 1, label = "stdout", type_tag = "string" }, { id = 2, label = "stderr", type_tag = "string" }, { id = 3, label = "exit", type_tag = "exitcode" }] },
      { id = 1, label = "Domain 1: Command Deck + Machines + Overlays", x = 320, y = -480, input_ports = [{ id = 4, label = "stdin", type_tag = "string" }], output_ports = [{ id = 5, label = "stdout", type_tag = "string" }, { id = 6, label = "stderr", type_tag = "string" }, { id = 7, label = "exit", type_tag = "exitcode" }] },
      { id = 2, label = "Domain 2: Inbox + Claims + Merge Queue", x = 320, y = -360, input_ports = [{ id = 8, label = "stdin", type_tag = "string" }], output_ports = [{ id = 9, label = "stdout", type_tag = "string" }, { id = 10, label = "stderr", type_tag = "string" }, { id = 11, label = "exit", type_tag = "exitcode" }] },
      { id = 3, label = "Domain 3: Work Queue + Live Slurm + Live Panes", x = 320, y = -240, input_ports = [{ id = 12, label = "stdin", type_tag = "string" }], output_ports = [{ id = 13, label = "stdout", type_tag = "string" }, { id = 14, label = "stderr", type_tag = "string" }, { id = 15, label = "exit", type_tag = "exitcode" }] },
      { id = 4, label = "Domain 4: Cairn Lifecycle + AGY-SWARM + Projects", x = 320, y = -120, input_ports = [{ id = 16, label = "stdin", type_tag = "string" }], output_ports = [{ id = 17, label = "stdout", type_tag = "string" }, { id = 18, label = "stderr", type_tag = "string" }, { id = 19, label = "exit", type_tag = "exitcode" }] },
      { id = 5, label = "Domain 5: Visual Editor + Egglog Verifier", x = 320, y = 0, input_ports = [{ id = 20, label = "stdin", type_tag = "string" }], output_ports = [{ id = 21, label = "stdout", type_tag = "string" }, { id = 22, label = "stderr", type_tag = "string" }, { id = 23, label = "exit", type_tag = "exitcode" }] },
      { id = 6, label = "Domain 6: Action Deck + Logs + Banner Tray + 800x600", x = 320, y = 120, input_ports = [{ id = 24, label = "stdin", type_tag = "string" }], output_ports = [{ id = 25, label = "stdout", type_tag = "string" }, { id = 26, label = "stderr", type_tag = "string" }, { id = 27, label = "exit", type_tag = "exitcode" }] },
      { id = 7, label = "Domain 7: Cairn Forms + Projects Enroll + Approvals + Diff", x = 320, y = 240, input_ports = [{ id = 28, label = "stdin", type_tag = "string" }], output_ports = [{ id = 29, label = "stdout", type_tag = "string" }, { id = 30, label = "stderr", type_tag = "string" }, { id = 31, label = "exit", type_tag = "exitcode" }] },
      { id = 8, label = "Domain 8: Finalizers + Editor T->B + MQ Probe + Remote Egglog", x = 320, y = 360, input_ports = [{ id = 32, label = "stdin", type_tag = "string" }], output_ports = [{ id = 33, label = "stdout", type_tag = "string" }, { id = 34, label = "stderr", type_tag = "string" }, { id = 35, label = "exit", type_tag = "exitcode" }] },
      { id = 9, label = "Domain 9: Live kiln.blr.dev Web/SSR/API/CSRF Surface", x = 320, y = 480, input_ports = [{ id = 36, label = "stdin", type_tag = "string" }], output_ports = [{ id = 37, label = "stdout", type_tag = "string" }, { id = 38, label = "stderr", type_tag = "string" }, { id = 39, label = "exit", type_tag = "exitcode" }] },
      { id = 10, label = "Collect all 9 UI domain verdicts", x = 680, y = 0, input_ports = [{ id = 40, label = "cmd_machines", type_tag = "any" }, { id = 41, label = "inbox_claims_mq", type_tag = "any" }, { id = 42, label = "work_slurm_panes", type_tag = "any" }, { id = 43, label = "cairn", type_tag = "any" }, { id = 44, label = "editor_egglog", type_tag = "any" }, { id = 45, label = "chrome_logs_responsive", type_tag = "any" }, { id = 46, label = "forms_diffs_projects", type_tag = "any" }, { id = 47, label = "machines_editor_deep", type_tag = "any" }, { id = 48, label = "kiln_web_surface", type_tag = "any" }], output_ports = [{ id = 49, label = "merged", type_tag = "any" }] },
      { id = 11, label = "Aggregate master UI report (9/9 domains)", x = 960, y = 0, input_ports = [{ id = 50, label = "stdin", type_tag = "string" }], output_ports = [{ id = 51, label = "stdout", type_tag = "string" }, { id = 52, label = "stderr", type_tag = "string" }, { id = 53, label = "exit", type_tag = "exitcode" }] },
      { id = 12, label = "Gate master UI verdict (all 9 domains)", x = 1240, y = 0, input_ports = [{ id = 54, label = "value", type_tag = "any" }], output_ports = [{ id = 55, label = "pass", type_tag = "any" }, { id = 56, label = "fail", type_tag = "any" }] },
      { id = 13, label = "Require master PASS.ok sentinel (fails run on any UI/contract error)", x = 1520, y = 0, input_ports = [{ id = 57, label = "trigger", type_tag = "any" }], output_ports = [{ id = 58, label = "content", type_tag = "string" }, { id = 59, label = "metadata", type_tag = "json" }, { id = 60, label = "bytes_written", type_tag = "string" }] },
    ],
    edges = [
      { source = 1, target = 4 },
      { source = 1, target = 8 },
      { source = 1, target = 12 },
      { source = 1, target = 16 },
      { source = 1, target = 20 },
      { source = 1, target = 24 },
      { source = 1, target = 28 },
      { source = 1, target = 32 },
      { source = 1, target = 36 },
      { source = 5, target = 40 },
      { source = 9, target = 41 },
      { source = 13, target = 42 },
      { source = 17, target = 43 },
      { source = 21, target = 44 },
      { source = 25, target = 45 },
      { source = 29, target = 46 },
      { source = 33, target = 47 },
      { source = 37, target = 48 },
      { source = 49, target = 50 },
      { source = 51, target = 54 },
      { source = 55, target = 57 },
    ],
    configs = [
      make_shell 0 "cargo test --lib --ignore-rust-version --locked --no-run" cargo_env 600,
      make_shell 1 (domain_cmd "cmd-machines" "probe::raster::audit::cmd_machines::audit_cmd_machines_capture" "probe::raster::audit::cmd_machines::audit_cmd_machines_compare") cargo_env 300,
      make_shell 2 (domain_cmd "inbox-claims-mq" "probe::raster::audit::inbox_claims_mq::audit_inbox_claims_mq_capture" "probe::raster::audit::inbox_claims_mq::audit_inbox_claims_mq_compare") cargo_env 300,
      make_shell 3 (domain_cmd "work-slurm-panes" "probe::raster::audit::work_slurm_panes::audit_work_slurm_panes_capture" "probe::raster::audit::work_slurm_panes::audit_work_slurm_panes_compare") cargo_env 300,
      make_shell 4 cairn_cmd cargo_env 300,
      make_shell 5 (domain_cmd "editor-egglog" "probe::raster::audit::editor_egglog::audit_editor_egglog_capture" "probe::raster::audit::editor_egglog::audit_editor_egglog_compare") cargo_env 300,
      make_shell 6 (domain_cmd "chrome-logs-responsive" "probe::raster::audit::chrome_logs_responsive::audit_chrome_logs_responsive_capture" "probe::raster::audit::chrome_logs_responsive::audit_chrome_logs_responsive_compare") cargo_env 300,
      make_shell 7 (domain_cmd "forms-diffs-projects" "probe::raster::audit::forms_diffs_projects::audit_forms_diffs_projects_capture" "probe::raster::audit::forms_diffs_projects::audit_forms_diffs_projects_compare") cargo_env 300,
      make_shell 8 (domain_cmd "machines-editor-deep" "probe::raster::audit::machines_editor_deep::audit_machines_editor_deep_capture" "probe::raster::audit::machines_editor_deep::audit_machines_editor_deep_compare") cargo_env 300,
      make_shell 9 web_cmd cargo_env 120,
      make_merge 10 ["cmd_machines", "inbox_claims_mq", "work_slurm_panes", "cairn", "editor_egglog", "chrome_logs_responsive", "forms_diffs_projects", "machines_editor_deep", "kiln_web_surface"],
      make_shell 11 "cargo test --lib --ignore-rust-version --locked probe::raster::audit::audit_master_summary -- --ignored --nocapture" [{ key = "CARGO_TARGET_DIR", value = "%{repo_dir}/target" }, { key = "CARGO_INCREMENTAL", value = "0" }, { key = "KILN_UI_MASTER_AUDIT_DIR", value = full_audit_root }, { key = "KILN_CAIRN_AUDIT_DIR", value = cairn_dir }] 120,
      make_verdict_condition 12,
      make_pass_gate 13,
    ],
    triggers = [],
  }
) | Workflow
