#![cfg(all(feature = "engine", have_tommath))]
#[path = "/tmp/claude-0/s/237223846765/scratchpad/2443/replay_cases.rs"]
mod replay_cases;

#[test]
fn replay_2443_2444() {
    replay_cases::replay("runtime", tcl_runtime::engine::RuntimeEngine::new);
}
