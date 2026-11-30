use futures_util::StreamExt;
use std::{
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};
#[derive(Default)]
pub struct Counters {
    pub down: AtomicU64,
    pub up: AtomicU64,
    pub down_speed: AtomicU64,
    pub up_speed: AtomicU64,
}
pub fn apply(counters: &Counters, line: &[u8]) -> bool {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(line) else {
        return false;
    };
    let (Some(up), Some(down)) = (value["up"].as_u64(), value["down"].as_u64()) else {
        return false;
    };
    counters.up_speed.store(up, Ordering::Relaxed);
    counters.down_speed.store(down, Ordering::Relaxed);
    counters.up.fetch_add(up, Ordering::Relaxed);
    counters.down.fetch_add(down, Ordering::Relaxed);
    true
}
pub fn spawn(port: u16, secret: String, counters: Arc<Counters>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            let Ok(client) = crate::core::api_client() else {
                return;
            };
            if let Ok(response) = client
                .get(format!("http://127.0.0.1:{port}/traffic"))
                .bearer_auth(&secret)
                .timeout(Duration::from_secs(86400))
                .send()
                .await
            {
                if response.status().is_success() {
                    let mut stream = response.bytes_stream();
                    let mut buffer = Vec::with_capacity(512);
                    while let Some(Ok(chunk)) = stream.next().await {
                        if buffer.len() + chunk.len() > 8192 {
                            break;
                        }
                        buffer.extend_from_slice(&chunk);
                        while let Some(index) = buffer.iter().position(|b| *b == b'\n') {
                            apply(&counters, &buffer[..index]);
                            buffer.drain(..=index);
                        }
                    }
                }
            }
            counters.down_speed.store(0, Ordering::Relaxed);
            counters.up_speed.store(0, Ordering::Relaxed);
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    })
}
