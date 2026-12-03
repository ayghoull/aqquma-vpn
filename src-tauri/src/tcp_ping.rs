use crate::model::Server;
use futures_util::{stream, StreamExt};
use std::{
    net::SocketAddr,
    time::{Duration, Instant},
};

#[derive(Clone, Debug)]
pub struct Measurement {
    pub ping: Option<u64>,
    pub jitter: Option<u64>,
    pub failures: u8,
    pub kind: &'static str,
}
impl Measurement {
    pub fn quality(&self) -> &'static str {
        match self.ping {
            None => "bad",
            Some(p) if self.failures >= 2 || p >= 250 => "bad",
            Some(p) if self.failures > 0 || p >= 120 || self.jitter.unwrap_or(0) >= 60 => "medium",
            _ => "good",
        }
    }
    pub fn apply(&self, server: &mut Server) {
        server.ping = self.ping;
        server.ping_jitter = self.jitter;
        server.ping_failures = self.failures;
        server.ping_quality = self.quality().into();
        server.latency_kind = self.kind.into();
        server.ping_updated_at = Some(crate::model::now());
    }
}
pub fn endpoint(server: &Server) -> Option<(String, u16)> {
    let (host, port) = if server.xray.is_object() {
        let s = &server.xray["settings"];
        let o = s["vnext"].get(0).or_else(|| s["servers"].get(0))?;
        (o["address"].as_str()?, o["port"].as_u64()?)
    } else {
        (
            server.outbound["server"].as_str()?,
            server.outbound["server_port"].as_u64()?,
        )
    };
    Some((
        host.trim_matches(['[', ']']).into(),
        u16::try_from(port).ok().filter(|p| *p > 0)?,
    ))
}
pub fn summarize(mut values: Vec<u64>, attempts: u8, kind: &'static str) -> Measurement {
    values.sort_unstable();
    Measurement {
        ping: values.get(values.len() / 2).copied(),
        jitter: values
            .last()
            .zip(values.first())
            .map(|(last, first)| last - first),
        failures: attempts.saturating_sub(values.len() as u8),
        kind,
    }
}
async fn handshake(addresses: &[SocketAddr]) -> Option<u64> {
    // Race IPv4/IPv6; an unreachable family must not hide a reachable server.
    tokio::time::timeout(Duration::from_millis(1800), async {
        let mut attempts = stream::iter(addresses.iter().copied().take(8))
            .map(|address| async move {
                let start = Instant::now();
                tokio::net::TcpStream::connect(address)
                    .await
                    .ok()
                    .map(|stream| {
                        drop(stream);
                        (start.elapsed().as_millis() as u64).max(1)
                    })
            })
            .buffer_unordered(8);
        while let Some(value) = attempts.next().await {
            if value.is_some() {
                return value;
            }
        }
        None
    })
    .await
    .ok()
    .flatten()
}
pub async fn measure(server: &Server) -> Measurement {
    let Some((host, port)) = endpoint(server) else {
        return summarize(vec![], 3, "tcp");
    };
    let addresses = tokio::time::timeout(
        Duration::from_secs(3),
        tokio::net::lookup_host((host.as_str(), port)),
    )
    .await;
    let Ok(Ok(addresses)) = addresses else {
        return summarize(vec![], 3, "tcp");
    };
    let addresses: Vec<_> = addresses.collect();
    if server.provider_json && !crate::subscription::public_endpoints(&addresses) {
        return summarize(vec![], 3, "tcp");
    }
    let mut values = vec![];
    for i in 0..3 {
        if let Some(value) = handshake(&addresses).await {
            values.push(value);
        }
        if i < 2 {
            tokio::time::sleep(Duration::from_millis(60)).await;
        }
    }
    summarize(values, 3, "tcp")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn colors_include_loss_and_jitter_without_fudging_latency() {
        let m = summarize(vec![60, 40, 50], 3, "tcp");
        assert_eq!(m.ping, Some(50));
        assert_eq!(m.quality(), "good");
        assert_eq!(summarize(vec![60, 40], 3, "tcp").quality(), "medium");
        assert_eq!(summarize(vec![40], 3, "tcp").quality(), "bad");
        assert_eq!(summarize(vec![120, 130, 140], 3, "tcp").quality(), "medium");
        assert_eq!(summarize(vec![250, 260, 270], 3, "tcp").quality(), "bad");
        assert_eq!(summarize(vec![], 3, "tcp").quality(), "bad");
    }
    #[tokio::test]
    async fn actual_tcp_handshakes_and_closed_port_are_distinct() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let task = tokio::spawn(async move {
            for _ in 0..3 {
                listener.accept().await.unwrap();
            }
        });
        let mut server =
            crate::subscription::parse_link("trojan://test@example.com:443#Test").unwrap();
        server.outbound["server"] = serde_json::json!("127.0.0.1");
        server.outbound["server_port"] = serde_json::json!(address.port());
        let result = measure(&server).await;
        task.await.unwrap();
        assert_eq!(result.failures, 0);
        assert_eq!(result.kind, "tcp");
        result.apply(&mut server);
        assert_eq!(server.ping_quality, "good");
        let result = measure(&server).await;
        assert_eq!(result.ping, None);
        assert_eq!(result.failures, 3);
    }
}
