# Typed Lattice workflow: Headless Kiln Cockpit Cairn + AGY + Live Slurm UI audit
# and pixel-level screenshot comparison pipeline.
#
# Run:
#   lattice import workflows/cairn-ui-headless-audit.ncl
#   lattice run cairn-ui-headless-audit --output json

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
let audit_dir = "/tmp/kiln-cairn-ui-audit" in
let baseline_dir = "/tmp/kiln-cairn-ui-audit-before" in
let audit_url = "http://127.0.0.1:8095" in
let audit_repo = "onixresearch/kiln" in
let base_shell = fun id cmd extra_env timeout => {
  node_id = id,
  kind = "shell",
  runtime_kind = "shell",
  runtime_key = "default",
  effect_policy = "",
  cache_policy = "",
  retry_policy = "",
  artifact_policy = "",
  command = cmd,
  cwd = [repo_dir],
  env = extra_env,
  secret_env = [],
  http_method = "",
  url = "",
  headers = [],
  body = [],
  file_operation = "",
  file_path = "",
  file_content = [],
  overwrite = false,
  allowed_roots = [],
  image_path = "",
  image_allowed_roots = [],
  image_max_bytes = 0,
  agent_target = "",
  agent_prompt = "",
  agent_prompt_file = [],
  agent_output_mode = "",
  agent_model_hint = [],
  agent_tool_policy = "",
  agent_context_refs = [],
  agent_cwd = [],
  agent_session = [],
  condition_branches = [],
  merge_policy = "",
  merge_required_inputs = [],
  subworkflow_name = "",
  subworkflow_input_mappings = [],
  subworkflow_output_mappings = [],
  approval = [],
  timeout_secs = timeout,
  pipe_stdin = false,
} in
(
{
  meta = {
    name = "cairn-ui-headless-audit",
    description = "Headless iced_tiny_skia audit of Kiln Cockpit Cairn + AGY + Live Slurm UI flows with live contract probes, parallel dark/paper capture, pixel diff contact sheets, and verdict gate.",
    created = "2026-12-03T16:35:00+00:00",
    modified = "2026-12-03T16:35:00+00:00",
  },
  nodes = [
    {
      id = 0,
      label = "Probe live Kiln Cairn & Slurm API",
      x = 0,
      y = 0,
      input_ports = [
        { id = 0, label = "stdin", type_tag = "string" },
      ],
      output_ports = [
        { id = 1, label = "stdout", type_tag = "string" },
        { id = 2, label = "stderr", type_tag = "string" },
        { id = 3, label = "exit", type_tag = "exitcode" },
      ],
    },
    {
      id = 1,
      label = "Build Cockpit headless audit binary",
      x = 260,
      y = 0,
      input_ports = [
        { id = 4, label = "stdin", type_tag = "string" },
      ],
      output_ports = [
        { id = 5, label = "stdout", type_tag = "string" },
        { id = 6, label = "stderr", type_tag = "string" },
        { id = 7, label = "exit", type_tag = "exitcode" },
      ],
    },
    {
      id = 2,
      label = "Capture headless Dark screenshots & contracts",
      x = 540,
      y = -110,
      input_ports = [
        { id = 8, label = "stdin", type_tag = "string" },
      ],
      output_ports = [
        { id = 9, label = "stdout", type_tag = "string" },
        { id = 10, label = "stderr", type_tag = "string" },
        { id = 11, label = "exit", type_tag = "exitcode" },
      ],
    },
    {
      id = 3,
      label = "Capture headless Paper screenshots & contracts",
      x = 540,
      y = 110,
      input_ports = [
        { id = 12, label = "stdin", type_tag = "string" },
      ],
      output_ports = [
        { id = 13, label = "stdout", type_tag = "string" },
        { id = 14, label = "stderr", type_tag = "string" },
        { id = 15, label = "exit", type_tag = "exitcode" },
      ],
    },
    {
      id = 4,
      label = "Collect API + Dark + Paper evidence",
      x = 840,
      y = 0,
      input_ports = [
        { id = 16, label = "api", type_tag = "any" },
        { id = 17, label = "dark", type_tag = "any" },
        { id = 18, label = "paper", type_tag = "any" },
      ],
      output_ports = [
        { id = 19, label = "merged", type_tag = "any" },
      ],
    },
    {
      id = 5,
      label = "Compare screenshots & build diff sheets",
      x = 1120,
      y = 0,
      input_ports = [
        { id = 20, label = "stdin", type_tag = "string" },
      ],
      output_ports = [
        { id = 21, label = "stdout", type_tag = "string" },
        { id = 22, label = "stderr", type_tag = "string" },
        { id = 23, label = "exit", type_tag = "exitcode" },
      ],
    },
    {
      id = 6,
      label = "Gate UI & contract verdict",
      x = 1400,
      y = 0,
      input_ports = [
        { id = 24, label = "value", type_tag = "any" },
      ],
      output_ports = [
        { id = 25, label = "pass", type_tag = "any" },
        { id = 26, label = "fail", type_tag = "any" },
      ],
    },
    {
      id = 7,
      label = "Require Cairn PASS.ok sentinel (fails run on any UI/contract error)",
      x = 1660,
      y = 0,
      input_ports = [
        { id = 27, label = "trigger", type_tag = "any" },
      ],
      output_ports = [
        { id = 28, label = "content", type_tag = "string" },
        { id = 29, label = "metadata", type_tag = "json" },
        { id = 30, label = "bytes_written", type_tag = "string" },
      ],
    },
  ],
  edges = [
    { source = 1, target = 4 },
    { source = 1, target = 16 },
    { source = 5, target = 8 },
    { source = 5, target = 12 },
    { source = 9, target = 17 },
    { source = 13, target = 18 },
    { source = 19, target = 20 },
    { source = 21, target = 24 },
    { source = 25, target = 27 },
  ],
  configs = [
    base_shell 0
      "curl -sf \"${KILN_CAIRN_AUDIT_URL}/v1/cairn/changes\" >/dev/null && curl -sf \"${KILN_CAIRN_AUDIT_URL}/v1/slurm/status\" | jq -c '{enabled, cluster, jobs: (.jobs | map({external_ref, name, state, phase}))}'"
      [
        { key = "KILN_CAIRN_AUDIT_URL", value = audit_url },
      ]
      60,
    base_shell 1
      "cargo test --lib --ignore-rust-version --locked --no-run"
      [
        { key = "CARGO_TARGET_DIR", value = "%{repo_dir}/target" },
        { key = "CARGO_INCREMENTAL", value = "0" },
      ]
      600,
    base_shell 2
      "cargo test --lib --ignore-rust-version --locked probe::raster::cairn_audit::audit_cairn_journey_headless -- --ignored --nocapture"
      [
        { key = "CARGO_TARGET_DIR", value = "%{repo_dir}/target" },
        { key = "CARGO_INCREMENTAL", value = "0" },
        { key = "KILN_CAIRN_AUDIT_URL", value = audit_url },
        { key = "KILN_CAIRN_AUDIT_REPO", value = audit_repo },
        { key = "KILN_CAIRN_AUDIT_DIR", value = audit_dir },
        { key = "KILN_CAIRN_AUDIT_THEME", value = "dark" },
      ]
      300,
    base_shell 3
      "cargo test --lib --ignore-rust-version --locked probe::raster::cairn_audit::audit_cairn_journey_headless -- --ignored --nocapture"
      [
        { key = "CARGO_TARGET_DIR", value = "%{repo_dir}/target" },
        { key = "CARGO_INCREMENTAL", value = "0" },
        { key = "KILN_CAIRN_AUDIT_URL", value = audit_url },
        { key = "KILN_CAIRN_AUDIT_REPO", value = audit_repo },
        { key = "KILN_CAIRN_AUDIT_DIR", value = audit_dir },
        { key = "KILN_CAIRN_AUDIT_THEME", value = "paper" },
      ]
      300,
    {
      node_id = 4,
      kind = "merge",
      runtime_kind = "merge",
      runtime_key = "default",
      effect_policy = "",
      cache_policy = "",
      retry_policy = "",
      artifact_policy = "",
      command = "",
      cwd = [],
      env = [],
      secret_env = [],
      http_method = "",
      url = "",
      headers = [],
      body = [],
      file_operation = "",
      file_path = "",
      file_content = [],
      overwrite = false,
      allowed_roots = [],
      image_path = "",
      image_allowed_roots = [],
      image_max_bytes = 0,
      agent_target = "",
      agent_prompt = "",
      agent_prompt_file = [],
      agent_output_mode = "",
      agent_model_hint = [],
      agent_tool_policy = "",
      agent_context_refs = [],
      agent_cwd = [],
      agent_session = [],
      condition_branches = [],
      merge_policy = "collect",
      merge_required_inputs = ["api", "dark", "paper"],
      subworkflow_name = "",
      subworkflow_input_mappings = [],
      subworkflow_output_mappings = [],
      approval = [],
      timeout_secs = 0,
      pipe_stdin = false,
    },
    base_shell 5
      "cargo test --lib --ignore-rust-version --locked probe::raster::cairn_diff::audit_cairn_compare_screenshots -- --ignored --nocapture"
      [
        { key = "CARGO_TARGET_DIR", value = "%{repo_dir}/target" },
        { key = "CARGO_INCREMENTAL", value = "0" },
        { key = "KILN_CAIRN_AUDIT_DIR", value = audit_dir },
        { key = "KILN_CAIRN_AUDIT_BASELINE_DIR", value = baseline_dir },
      ]
      300,
    {
      node_id = 6,
      kind = "condition",
      runtime_kind = "condition",
      runtime_key = "default",
      effect_policy = "",
      cache_policy = "",
      retry_policy = "",
      artifact_policy = "",
      command = "",
      cwd = [],
      env = [],
      secret_env = [],
      http_method = "",
      url = "",
      headers = [],
      body = [],
      file_operation = "",
      file_path = "",
      file_content = [],
      overwrite = false,
      allowed_roots = [],
      image_path = "",
      image_allowed_roots = [],
      image_max_bytes = 0,
      agent_target = "",
      agent_prompt = "",
      agent_prompt_file = [],
      agent_output_mode = "",
      agent_model_hint = [],
      agent_tool_policy = "",
      agent_context_refs = [],
      agent_cwd = [],
      agent_session = [],
      condition_branches = [
        { label = "pass", predicate = "contains:AUDIT_VERDICT=PASS" },
        { label = "fail", predicate = "contains:AUDIT_VERDICT=FAIL" },
      ],
      merge_policy = "",
      merge_required_inputs = [],
      subworkflow_name = "",
      subworkflow_input_mappings = [],
      subworkflow_output_mappings = [],
      approval = [],
      timeout_secs = 0,
      pipe_stdin = false,
    },
    {
      node_id = 7,
      kind = "file",
      runtime_kind = "",
      runtime_key = "",
      effect_policy = "",
      cache_policy = "",
      retry_policy = "",
      artifact_policy = "",
      command = "",
      cwd = [],
      env = [],
      secret_env = [],
      http_method = "",
      url = "",
      headers = [],
      body = [],
      file_operation = "read",
      file_path = "PASS.ok",
      file_content = [],
      overwrite = false,
      allowed_roots = ["audit"],
      image_path = "",
      image_allowed_roots = [],
      image_max_bytes = 0,
      agent_target = "",
      agent_prompt = "",
      agent_prompt_file = [],
      agent_output_mode = "",
      agent_model_hint = [],
      agent_tool_policy = "",
      agent_context_refs = [],
      agent_cwd = [],
      agent_session = [],
      condition_branches = [],
      merge_policy = "",
      merge_required_inputs = [],
      subworkflow_name = "",
      subworkflow_input_mappings = [],
      subworkflow_output_mappings = [],
      approval = [],
      timeout_secs = 30,
      pipe_stdin = false,
    },
  ],
  triggers = [],
}
) | Workflow
