use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

#[derive(Default)]
struct SinkRecord {
    messages: Mutex<Vec<String>>,
    open_sessions: AtomicUsize,
    most_open_sessions: AtomicUsize,
}

pub struct SmtpSink {
    pub port: u16,
    record: Arc<SinkRecord>,
}

impl SmtpSink {
    pub async fn start() -> Self {
        Self::start_answering_data_after(Duration::ZERO).await
    }

    pub async fn start_answering_data_after(delay: Duration) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind smtp sink");
        let port = listener.local_addr().expect("sink address").port();
        let record = Arc::new(SinkRecord::default());
        let shared = record.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let session = shared.clone();
                tokio::spawn(async move {
                    let open = session.open_sessions.fetch_add(1, Ordering::SeqCst) + 1;
                    session.most_open_sessions.fetch_max(open, Ordering::SeqCst);
                    serve_session(stream, &session.messages, delay).await;
                    session.open_sessions.fetch_sub(1, Ordering::SeqCst);
                });
            }
        });
        Self { port, record }
    }

    pub fn messages(&self) -> Vec<String> {
        self.record.messages.lock().expect("sink lock").clone()
    }

    pub async fn wait_for_messages(&self, count: usize) -> Vec<String> {
        for _ in 0..60 {
            if self.messages().len() >= count {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        self.messages()
    }

    pub fn most_open_sessions(&self) -> usize {
        self.record.most_open_sessions.load(Ordering::SeqCst)
    }
}

async fn serve_session(stream: TcpStream, messages: &Mutex<Vec<String>>, delay: Duration) {
    let (reader, mut writer) = stream.into_split();
    let mut lines = BufReader::new(reader).lines();
    if writer.write_all(b"220 sink ESMTP\r\n").await.is_err() {
        return;
    }
    while let Ok(Some(line)) = lines.next_line().await {
        let verb = line
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .to_ascii_uppercase();
        let reply: &[u8] = match verb.as_str() {
            "EHLO" | "HELO" => b"250-sink\r\n250 AUTH PLAIN LOGIN\r\n",
            "AUTH" => b"235 accepted\r\n",
            "DATA" => {
                tokio::time::sleep(delay).await;
                if writer.write_all(b"354 send it\r\n").await.is_err() {
                    return;
                }
                let mut data = String::new();
                loop {
                    match lines.next_line().await {
                        Ok(Some(data_line)) if data_line == "." => break,
                        Ok(Some(data_line)) => {
                            data.push_str(&data_line);
                            data.push('\n');
                        }
                        _ => return,
                    }
                }
                messages.lock().expect("sink lock").push(data);
                b"250 queued\r\n"
            }
            "QUIT" => {
                let _ = writer.write_all(b"221 bye\r\n").await;
                return;
            }
            _ => b"250 ok\r\n",
        };
        if writer.write_all(reply).await.is_err() {
            return;
        }
    }
}
