//! Verifies Rust SDK wrappers for `on_exec_start` and file/exec PID accessors.

use std::sync::Mutex;

use qcontrol::ffi;
use qcontrol::prelude::*;

static RECORDED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Per-exec session state passed from `on_exec` through `on_exec_start` and `on_exec_exit`.
struct TrackedExec {
    exec_id: u64,
    parent_pid: i32,
}

fn on_exec(ev: &ExecEvent) -> ExecResult {
    RECORDED.lock().unwrap().push(format!("exec:{}", ev.pid()));
    ExecResult::Session(
        ExecSession::builder()
            .state(TrackedExec {
                exec_id: 42,
                parent_pid: ev.pid(),
            })
            .build(),
    )
}

fn on_exec_start(state: PluginState, ev: &ExecStartEvent) {
    let (exec_id, parent_pid) = state
        .downcast_ref::<TrackedExec>()
        .map_or((0, 0), |tracked| (tracked.exec_id, tracked.parent_pid));
    RECORDED
        .lock()
        .unwrap()
        .push(format!("start:{exec_id}:{}:{}", ev.pid(), parent_pid));
}

fn on_exec_exit(state: PluginState, ev: &ExitEvent) {
    let exec_id = state
        .downcast_ref::<TrackedExec>()
        .map_or(0, |tracked| tracked.exec_id);
    RECORDED
        .lock()
        .unwrap()
        .push(format!("exit:{exec_id}:{}", ev.pid()));
}

export_plugin!(PluginBuilder::new("pid-test-plugin")
    .on_exec(on_exec)
    .on_exec_start(on_exec_start)
    .on_exec_exit(on_exec_exit));

/// Session state created in `on_exec` is delivered to `on_exec_start` and freed on `on_exec_exit`.
#[test]
fn exec_state_flows_from_on_exec_to_on_exec_start_and_exit() {
    RECORDED.lock().unwrap().clear();

    let path = std::ffi::CString::new("/bin/echo").unwrap();
    let mut exec_raw: ffi::qcontrol_exec_event_t = unsafe { std::mem::zeroed() };
    exec_raw.path = path.as_ptr();
    exec_raw.path_len = path.as_bytes().len();
    exec_raw.pid = 200;

    let action = unsafe { qcontrol_plugin.0.on_exec.unwrap()(&mut exec_raw) };
    assert_eq!(
        action.type_,
        ffi::qcontrol_exec_action_type_t_QCONTROL_EXEC_ACTION_SESSION
    );
    let state = unsafe { action.__bindgen_anon_1.session.state };
    assert!(!state.is_null());

    let mut start_raw: ffi::qcontrol_exec_start_event_t = unsafe { std::mem::zeroed() };
    start_raw.pid = 300;
    unsafe { qcontrol_plugin.0.on_exec_start.unwrap()(state, &mut start_raw) };

    let mut exit_raw: ffi::qcontrol_exec_exit_event_t = unsafe { std::mem::zeroed() };
    exit_raw.pid = 300;
    unsafe { qcontrol_plugin.0.on_exec_exit.unwrap()(state, &mut exit_raw) };

    assert_eq!(
        *RECORDED.lock().unwrap(),
        vec!["exec:200", "start:42:300:200", "exit:42:300"]
    );
}

/// Entry/stateless file events expose originating `pid`.
#[test]
fn file_entry_events_expose_pid() {
    let mut open_raw: ffi::qcontrol_file_open_event_t = unsafe { std::mem::zeroed() };
    open_raw.pid = 301;
    let open = unsafe { FileOpenEvent::from_raw(&mut open_raw) };
    assert_eq!(open.pid(), 301);

    let mut op_raw: ffi::qcontrol_file_op_event_t = unsafe { std::mem::zeroed() };
    op_raw.pid = 305;
    let op = unsafe { FileOpEvent::from_raw(&mut op_raw) };
    assert_eq!(op.pid(), 305);
}
