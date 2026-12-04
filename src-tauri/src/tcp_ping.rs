use crate::{model::Server, probe_network::ProbeNetwork};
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
            Some(p) if p <= 80 => "good",
            Some(p) if self.failures >= 2 || p >= 250 => "bad",
            Some(_) => "medium",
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
async fn handshake(addresses: &[SocketAddr], network: &ProbeNetwork) -> Option<u64> {
    // Race IPv4/IPv6; an unreachable family must not hide a reachable server.
    tokio::time::timeout(Duration::from_millis(1800), async {
        let mut attempts = stream::iter(
            addresses
                .iter()
                .copied()
                .filter(|address| network.supports(address.ip()))
                .take(8),
        )
        .map(|address| async move {
            let (socket, address) = network.tcp_socket(address).ok()?;
            let start = Instant::now();
            socket.connect(address).await.ok().map(|stream| {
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
#[cfg(test)]
pub async fn measure(server: &Server) -> Measurement {
    measure_on(server, &ProbeNetwork::discover()).await
}

#[cfg(test)]
async fn measure_on(server: &Server, network: &ProbeNetwork) -> Measurement {
    let Some((host, port)) = endpoint(server) else {
        return summarize(vec![], 3, "tcp");
    };
    measure_peer(&host, port, server.provider_json, network).await
}

pub async fn measure_peer(
    host: &str,
    port: u16,
    public_only: bool,
    network: &ProbeNetwork,
) -> Measurement {
    let addresses = tokio::time::timeout(
        Duration::from_secs(3),
        tokio::net::lookup_host((host, port)),
    )
    .await;
    let Ok(Ok(addresses)) = addresses else {
        return summarize(vec![], 3, "tcp");
    };
    let addresses: Vec<_> = addresses.take(65).collect();
    if public_only && !crate::subscription::public_endpoints(&addresses) {
        return summarize(vec![], 3, "tcp");
    }
    let mut values = vec![];
    for i in 0..3 {
        if let Some(value) = handshake(&addresses, network).await {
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
    fn green_latency_ends_at_80_ms_inclusive() {
        let boundary = summarize(vec![80], 3, "tcp");
        assert_eq!(boundary.ping, Some(80));
        assert_eq!(boundary.failures, 2);
        assert_eq!(boundary.quality(), "good");

        assert_eq!(summarize(vec![81, 81, 81], 3, "tcp").quality(), "medium");
        assert_eq!(summarize(vec![81], 3, "tcp").quality(), "bad");
        assert_eq!(summarize(vec![20, 80, 175], 3, "tcp").quality(), "good");
    }

    #[test]
    fn colors_include_loss_and_jitter_without_fudging_latency() {
        let m = summarize(vec![60, 40, 50], 3, "tcp");
        assert_eq!(m.ping, Some(50));
        assert_eq!(m.quality(), "good");
        assert_eq!(summarize(vec![110, 90], 3, "tcp").quality(), "medium");
        assert_eq!(summarize(vec![110], 3, "tcp").quality(), "bad");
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

    #[cfg(windows)]
    #[tokio::test]
    async fn actual_tcp_probe_bypasses_active_ci_tun() {
        if std::env::var("AQQUMA_CI_DIRECT_PING").as_deref() != Ok("1") {
            return;
        }
        assert_eq!(std::env::var("GITHUB_ACTIONS").as_deref(), Ok("true"));
        assert_eq!(std::env::var("AQQUMA_ALLOW_CI_TUN").as_deref(), Ok("1"));
        let server =
            crate::subscription::parse_link("trojan://synthetic-fixture@1.1.1.1:443#CI").unwrap();
        let measurement = measure(&server).await;
        assert!(
            measurement.ping.is_some(),
            "The bound physical interface did not reach the CI control endpoint"
        );
        assert_eq!(measurement.kind, "tcp");
    }
}
