# Self-contained typed Lattice workflow: audit-machines-editor-deep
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
  file_operation = "read", file_path = "machines-editor-deep/PASS.ok",
  file_content = [], overwrite = false, allowed_roots = ["audit"],
  image_path = "", image_allowed_roots = [], image_max_bytes = 0,
  agent_target = "", agent_prompt = "", agent_prompt_file = [], agent_output_mode = "",
  agent_model_hint = [], agent_tool_policy = "", agent_context_refs = [], agent_cwd = [], agent_session = [],
  condition_branches = [], merge_policy = "", merge_required_inputs = [],
  subworkflow_name = "", subworkflow_input_mappings = [], subworkflow_output_mappings = [], approval = [],
  timeout_secs = 30, pipe_stdin = false,
} in
let domain_dir = "%{full_audit_root}/machines-editor-deep" in
(
  {
    meta = {
      name = "audit-machines-editor-deep",
      description = "Headless iced_tiny_skia audit + live contracts for Machines Finalizers/Policy/Slurm Submit, Visual Editor T->B layout/Diagnostics/Cairn JSON/Undo-Redo, Merge Queue Overlap Inspector, and live remote Egglog proof at https://kiln.blr.dev/api/verify/egglog.",
      created = "2026-12-04T15:18:00+00:00",
      modified = "2026-12-04T15:18:00+00:00",
    },
    nodes = [
      { id = 0, label = "Build Cockpit headless audit binary", x = 0, y = 0, input_ports = [{ id = 0, label = "stdin", type_tag = "string" }], output_ports = [{ id = 1, label = "stdout", type_tag = "string" }, { id = 2, label = "stderr", type_tag = "string" }, { id = 3, label = "exit", type_tag = "exitcode" }] },
      { id = 1, label = "Capture machines-editor-deep Dark screenshots & contracts", x = 280, y = -110, input_ports = [{ id = 4, label = "stdin", type_tag = "string" }], output_ports = [{ id = 5, label = "stdout", type_tag = "string" }, { id = 6, label = "stderr", type_tag = "string" }, { id = 7, label = "exit", type_tag = "exitcode" }] },
      { id = 2, label = "Capture machines-editor-deep Paper screenshots & contracts", x = 280, y = 110, input_ports = [{ id = 8, label = "stdin", type_tag = "string" }], output_ports = [{ id = 9, label = "stdout", type_tag = "string" }, { id = 10, label = "stderr", type_tag = "string" }, { id = 11, label = "exit", type_tag = "exitcode" }] },
      { id = 3, label = "Collect Dark + Paper evidence", x = 580, y = 0, input_ports = [{ id = 12, label = "dark", type_tag = "any" }, { id = 13, label = "paper", type_tag = "any" }], output_ports = [{ id = 14, label = "merged", type_tag = "any" }] },
      { id = 4, label = "Compare machines-editor-deep screenshots & build contact sheets", x = 860, y = 0, input_ports = [{ id = 15, label = "stdin", type_tag = "string" }], output_ports = [{ id = 16, label = "stdout", type_tag = "string" }, { id = 17, label = "stderr", type_tag = "string" }, { id = 18, label = "exit", type_tag = "exitcode" }] },
      { id = 5, label = "Gate machines-editor-deep UI & live Egglog verdict", x = 1140, y = 0, input_ports = [{ id = 19, label = "value", type_tag = "any" }], output_ports = [{ id = 20, label = "pass", type_tag = "any" }, { id = 21, label = "fail", type_tag = "any" }] },
      { id = 6, label = "Require machines-editor-deep PASS.ok sentinel", x = 1400, y = 0, input_ports = [{ id = 22, label = "trigger", type_tag = "any" }], output_ports = [{ id = 23, label = "content", type_tag = "string" }, { id = 24, label = "metadata", type_tag = "json" }, { id = 25, label = "bytes_written", type_tag = "string" }] },
    ],
    edges = [
      { source = 1, target = 4 },
      { source = 1, target = 8 },
      { source = 5, target = 12 },
      { source = 9, target = 13 },
      { source = 14, target = 15 },
      { source = 16, target = 19 },
      { source = 20, target = 22 },
    ],
    configs = [
      make_shell 0 "cargo test --lib --ignore-rust-version --locked --no-run" [{ key = "CARGO_TARGET_DIR", value = "%{repo_dir}/target" }, { key = "CARGO_INCREMENTAL", value = "0" }] 600,
      make_shell 1 "cargo test --lib --ignore-rust-version --locked probe::raster::audit::machines_editor_deep::audit_machines_editor_deep_capture -- --ignored --nocapture" [{ key = "CARGO_TARGET_DIR", value = "%{repo_dir}/target" }, { key = "CARGO_INCREMENTAL", value = "0" }, { key = "KILN_UI_AUDIT_URL", value = audit_url }, { key = "KILN_UI_REMOTE_URL", value = remote_url }, { key = "KILN_UI_AUDIT_DIR", value = domain_dir }, { key = "KILN_UI_AUDIT_THEME", value = "dark" }] 300,
      make_shell 2 "cargo test --lib --ignore-rust-version --locked probe::raster::audit::machines_editor_deep::audit_machines_editor_deep_capture -- --ignored --nocapture" [{ key = "CARGO_TARGET_DIR", value = "%{repo_dir}/target" }, { key = "CARGO_INCREMENTAL", value = "0" }, { key = "KILN_UI_AUDIT_URL", value = audit_url }, { key = "KILN_UI_REMOTE_URL", value = remote_url }, { key = "KILN_UI_AUDIT_DIR", value = domain_dir }, { key = "KILN_UI_AUDIT_THEME", value = "paper" }] 300,
      make_merge 3 ["dark", "paper"],
      make_shell 4 "cargo test --lib --ignore-rust-version --locked probe::raster::audit::machines_editor_deep::audit_machines_editor_deep_compare -- --ignored --nocapture" [{ key = "CARGO_TARGET_DIR", value = "%{repo_dir}/target" }, { key = "CARGO_INCREMENTAL", value = "0" }, { key = "KILN_UI_AUDIT_DIR", value = domain_dir }] 300,
      make_verdict_condition 5,
      make_pass_gate 6,
    ],
    triggers = [],
  }
) | Workflow
