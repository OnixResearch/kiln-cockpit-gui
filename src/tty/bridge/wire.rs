//! Coordinator SSE stream transport worker and bounded handle reaper.

const MAX_REAPED_STREAM_HANDLES: usize = 16;
const SSE_CONNECT_TIMEOUT_SECS: u64 = 4;
const SSE_READ_TIMEOUT_SECS: u64 = 60;
const SSE_DATA_INITIAL_CAPACITY: usize = 1_024;

pub(super) struct NativeSessionState {
    pub(super) socket_path: Option<String>,
    pub(super) stream_url: Option<String>,
    pub(super) auth_header: Option<String>,
    pub(super) has_tried_coordinator_stream: bool,
    pub(super) pty_master: Option<Box<dyn portable_pty::MasterPty + Send>>,
    pub(super) pty_writer: Option<Box<dyn std::io::Write + Send>>,
    pub(super) pty_child: Option<Box<dyn portable_pty::Child + Send + Sync>>,
    pub(super) rx: Option<std::sync::mpsc::Receiver<crate::tty::model::PtyEvent>>,
    pub(super) stop_flag: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub(super) reader_thread: Option<std::thread::JoinHandle<()>>,
}

impl NativeSessionState {
    pub(super) fn new(
        socket_path: Option<String>,
        stream_url: Option<String>,
        auth_header: Option<String>,
        is_stopped: bool,
    ) -> Self {
        Self {
            socket_path,
            stream_url,
            auth_header,
            has_tried_coordinator_stream: is_stopped,
            pty_master: None,
            pty_writer: None,
            pty_child: None,
            rx: None,
            stop_flag: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(is_stopped)),
            reader_thread: None,
        }
    }
}

static REAPED_STREAM_HANDLES: std::sync::OnceLock<
    std::sync::Mutex<Vec<std::thread::JoinHandle<()>>>,
> = std::sync::OnceLock::new();

pub(super) struct StreamSpawn {
    pub(super) rx: std::sync::mpsc::Receiver<crate::tty::model::PtyEvent>,
    pub(super) stop_flag: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub(super) reader_thread: std::thread::JoinHandle<()>,
}

pub(super) fn reap_or_park_handle(handle: std::thread::JoinHandle<()>) {
    if handle.is_finished() {
        let _joined = handle.join().is_ok();
        return;
    }
    let registry = REAPED_STREAM_HANDLES
        .get_or_init(|| std::sync::Mutex::new(Vec::with_capacity(MAX_REAPED_STREAM_HANDLES)));
    let Ok(mut handles) = registry.lock() else {
        return;
    };
    let count = handles.len().min(MAX_REAPED_STREAM_HANDLES);
    let mut active = Vec::with_capacity(count);
    for existing in handles.drain(..) {
        if existing.is_finished() {
            if existing.join().is_err() {}
        } else if active.len() < MAX_REAPED_STREAM_HANDLES {
            active.push(existing);
        }
    }
    *handles = active;
    if handles.len() < MAX_REAPED_STREAM_HANDLES {
        handles.push(handle);
    } else if handle.join().is_err() {
    }
}

pub(super) fn spawn_coordinator_stream(url: String, auth: Option<String>) -> StreamSpawn {
    let (tx, rx) = std::sync::mpsc::sync_channel::<crate::tty::model::PtyEvent>(
        crate::tty::model::PTY_EVENT_CHANNEL_CAPACITY,
    );
    let stop_flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let thread_stop = std::sync::Arc::clone(&stop_flag);
    let reader_thread = std::thread::spawn(move || {
        run_sse_stream(url, auth, tx, thread_stop);
    });
    StreamSpawn {
        rx,
        stop_flag,
        reader_thread,
    }
}

fn run_sse_stream(
    url: String,
    auth: Option<String>,
    tx: std::sync::mpsc::SyncSender<crate::tty::model::PtyEvent>,
    thread_stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
) {
    let sse_agent = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(SSE_CONNECT_TIMEOUT_SECS))
        .timeout_read(std::time::Duration::from_secs(SSE_READ_TIMEOUT_SECS))
        .build();
    let mut req = sse_agent.get(&url).set("Accept", "text/event-stream");
    if let Some(auth_val) = &auth {
        req = req.set("Authorization", auth_val);
    }
    let resp = match req.call() {
        Ok(r) => r,
        Err(err) => {
            send_closed(&tx, Some(format!("coordinator stream {url}: {err}")));
            return;
        }
    };
    let reader = std::io::BufReader::new(resp.into_reader());
    pump_sse_lines(reader, &tx, &thread_stop);
}

fn pump_sse_lines<R: std::io::BufRead>(
    mut reader: R,
    tx: &std::sync::mpsc::SyncSender<crate::tty::model::PtyEvent>,
    thread_stop: &std::sync::Arc<std::sync::atomic::AtomicBool>,
) {
    let mut line = String::new();
    let mut frame = SseFrameBuffer::new();

    loop {
        if thread_stop.load(std::sync::atomic::Ordering::Relaxed) {
            send_closed(tx, None);
            break;
        }
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => {
                if !frame.data_buf.is_empty() {
                    let _keep = flush_sse_event(&frame.event_name, &frame.data_buf, tx);
                }
                send_closed(tx, None);
                break;
            }
            Ok(_) => {
                let should_continue = frame.process_line(&line, tx);
                if !should_continue {
                    break;
                }
            }
            Err(err) => {
                send_closed(tx, Some(format!("coordinator stream read: {err}")));
                break;
            }
        }
    }
}

struct SseFrameBuffer {
    event_name: String,
    data_buf: String,
}

impl SseFrameBuffer {
    fn new() -> Self {
        Self {
            event_name: String::from("chunk"),
            data_buf: String::with_capacity(SSE_DATA_INITIAL_CAPACITY),
        }
    }

    fn push_data(&mut self, payload: &str) {
        let next_len = self
            .data_buf
            .len()
            .saturating_add(payload.len())
            .saturating_add(usize::from(!self.data_buf.is_empty()));
        if next_len > crate::tty::model::MAX_SSE_DATA_BUF_BYTES {
            return;
        }
        if !self.data_buf.is_empty() {
            self.data_buf.push('\n');
        }
        self.data_buf.push_str(payload);
    }

    fn process_line(
        &mut self,
        line: &str,
        tx: &std::sync::mpsc::SyncSender<crate::tty::model::PtyEvent>,
    ) -> bool {
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            let mut should_continue = true;
            if !self.data_buf.is_empty() {
                should_continue = flush_sse_event(&self.event_name, &self.data_buf, tx);
                self.data_buf.clear();
            }
            self.event_name.clear();
            self.event_name.push_str("chunk");
            return should_continue;
        }
        if trimmed.starts_with(':') {
            return true;
        }
        if let Some(ev) = trimmed.strip_prefix("event:") {
            self.event_name.clear();
            self.event_name.push_str(ev.trim());
            return true;
        }
        if let Some(data) = trimmed.strip_prefix("data:") {
            self.push_data(data.trim_start());
        }
        true
    }
}

fn flush_sse_event(
    event_name: &str,
    data_buf: &str,
    tx: &std::sync::mpsc::SyncSender<crate::tty::model::PtyEvent>,
) -> bool {
    match crate::core::parse_coordinator_stream_event(event_name, data_buf) {
        Ok(crate::core::CoordinatorStreamEvent::Chunk { bytes, .. }) => {
            if !bytes.is_empty() && tx.send(crate::tty::model::PtyEvent::Data(bytes)).is_err() {
                return false;
            }
            true
        }
        Ok(crate::core::CoordinatorStreamEvent::Fallback { reason }) => {
            send_closed(tx, Some(reason));
            false
        }
        Ok(crate::core::CoordinatorStreamEvent::Keepalive) | Err(_) => true,
    }
}

fn send_closed(tx: &std::sync::mpsc::SyncSender<crate::tty::model::PtyEvent>, msg: Option<String>) {
    if tx
        .try_send(crate::tty::model::PtyEvent::Closed(msg))
        .is_err()
    {}
}
