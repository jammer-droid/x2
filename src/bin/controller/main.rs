mod metrics;
mod policy;

use policy::{Policy, Request};
use prost::Message;
use reqwest::{Client, Url};
use serde::Deserialize;
use std::time::{Duration, Instant};
use tokio::{net::TcpStream, time::MissedTickBehavior};
use tracing::{info, warn};
use x2::net::tcp::{FrameReader, FrameWriter};
use x2::proto::{Merge, Packet, Split, ZoneLayout, packet::Body};

#[derive(Deserialize)]
#[serde(default)]
struct Config {
    operator_addr: String,
    prometheus_addr: String,
    interval_ms: u64,
    split_threshold: u32,
    merge_threshold: u32,
    hold_ms: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            operator_addr: "127.0.0.1:9004".into(),
            prometheus_addr: "http://127.0.0.1:9090".into(),
            interval_ms: 1000,
            split_threshold: 256,
            merge_threshold: 115,
            hold_ms: 5000,
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    x2::log::init();
    let (config, _): (Config, _) = x2::config::load()?;
    if config.interval_ms == 0
        || u64::from(config.merge_threshold) * 2 >= u64::from(config.split_threshold)
    {
        return Err(
            "interval_ms must be positive and merge_threshold less than half of split_threshold"
                .into(),
        );
    }
    let period = Duration::from_millis(config.interval_ms);
    let client = Client::builder().timeout(period).build()?;
    let mut query = Url::parse(&config.prometheus_addr)?.join("/api/v1/query")?;
    query
        .query_pairs_mut()
        .append_pair("query", "max by (zone) (entities_held)")
        // 1초 scrape가 끊겼을 때 이전 실행의 값을 유지 시간으로 세지 않는다.
        .append_pair("lookback_delta", "2s");
    let (read, write) = TcpStream::connect(&config.operator_addr)
        .await?
        .into_split();
    let mut reader = FrameReader::new(read);
    let mut writer = FrameWriter::new(write);
    let mut layout = ZoneLayout::default();
    let mut policy = Policy::new(
        config.split_threshold,
        config.merge_threshold,
        Duration::from_millis(config.hold_ms),
    );
    let start = Instant::now();
    let mut timer = tokio::time::interval(period);
    timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        let sample = async {
            timer.tick().await;
            metrics::loads(&client, &query).await
        };
        tokio::pin!(sample);
        let loads = loop {
            tokio::select! {
                biased;
                frame = reader.read_frame() => match Packet::decode(frame?.ok_or(x2::error::Error::Closed)?)?.body {
                    Some(Body::ZoneLayout(update)) => {
                        policy.layout_changed(&update);
                        layout = update;
                    }
                    Some(Body::RequestRejected(reply)) => {
                        warn!(reason = %reply.reason, "zone change rejected");
                        policy.rejected();
                    }
                    _ => {}
                },
                result = &mut sample => break match result {
                    Ok(loads) => loads,
                    Err(error) => {
                        warn!(%error, "load query failed");
                        Default::default() // 관측이 끊기면 유지 시간을 새로 센다.
                    }
                }
            }
        };
        if let Some(request) = policy.decide(start.elapsed(), &layout, &loads) {
            let body = match request {
                Request::Split(zone) => Body::Split(Split { zone }),
                Request::Merge(a, b) => Body::Merge(Merge { a, b }),
            };
            writer
                .write_frame(&Packet { body: Some(body) }.encode_to_vec())
                .await?;
            info!(
                ?request,
                standby = layout.standby_nodes,
                "requested zone change"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::policy::*;
    use std::{collections::HashMap, time::Duration};
    use x2::proto::{ZoneInfo, ZoneLayout};

    fn zone(id: u32, x: [f32; 2], y: [f32; 2]) -> ZoneInfo {
        ZoneInfo {
            zone: id,
            node: Some(id),
            x_min: x[0],
            x_max: x[1],
            y_min: y[0],
            y_max: y[1],
            ..Default::default()
        }
    }

    #[test]
    fn split_requires_continuous_overload_and_two_standbys() {
        let mut policy = Policy::new(100, 40, Duration::from_secs(5));
        let mut layout = ZoneLayout {
            zones: vec![zone(7, [0., 100.], [0., 100.])],
            standby_nodes: 2,
            ..Default::default()
        };
        for (time, load, standby) in [
            (0, 101, 2),
            (4, 100, 2),
            (6, 101, 2),
            (10, 101, 2),
            (11, 101, 1),
        ] {
            layout.standby_nodes = standby;
            assert_eq!(
                policy.decide(
                    Duration::from_secs(time),
                    &layout,
                    &HashMap::from([(7, load)])
                ),
                None
            );
        }
        layout.standby_nodes = 2;
        assert_eq!(
            policy.decide(Duration::from_secs(12), &layout, &HashMap::from([(7, 101)])),
            Some(Request::Split(7))
        );
        assert_eq!(
            policy.decide(Duration::from_secs(13), &layout, &HashMap::from([(7, 101)])),
            None
        );
    }

    #[test]
    fn merge_needs_a_complete_shared_edge_and_both_samples_for_the_whole_window() {
        let mut policy = Policy::new(100, 40, Duration::from_secs(5));
        let mut layout = ZoneLayout {
            standby_nodes: 0,
            zones: vec![
                zone(9, [0., 50.], [0., 100.]),
                zone(4, [50., 100.], [0., 100.]),
                zone(2, [100., 110.], [0., 30.]),
            ],
            ..Default::default()
        };
        let mut loads = HashMap::from([(9, 20), (4, 19), (2, 0)]);
        for time in [0, 5] {
            assert_eq!(
                policy.decide(Duration::from_secs(time), &layout, &loads),
                None
            );
        }
        layout.standby_nodes = 1;
        loads.remove(&4);
        assert_eq!(policy.decide(Duration::from_secs(6), &layout, &loads), None);
        loads.insert(4, 19);
        assert_eq!(policy.decide(Duration::from_secs(7), &layout, &loads), None);
        assert_eq!(
            policy.decide(Duration::from_secs(12), &layout, &loads),
            Some(Request::Merge(4, 9))
        );
    }

    #[test]
    fn only_the_affected_zones_wait_for_a_procedure() {
        let mut policy = Policy::new(100, 40, Duration::ZERO);
        let mut layout = ZoneLayout {
            standby_nodes: 2,
            zones: vec![
                zone(1, [0., 50.], [0., 100.]),
                zone(2, [50., 100.], [0., 100.]),
            ],
            ..Default::default()
        };
        let loads = HashMap::from([(1, 101), (2, 101)]);
        assert_eq!(
            policy.decide(Duration::ZERO, &layout, &loads),
            Some(Request::Split(1))
        );
        policy.rejected(); // NoLine인 구역 때문에 다른 구역까지 막히지 않는다.
        assert_eq!(
            policy.decide(Duration::from_secs(1), &layout, &loads),
            Some(Request::Split(2))
        );
        policy.rejected();
        layout.pending.push(zone(3, [0., 20.], [0., 100.]));
        policy.layout_changed(&layout);
        assert_eq!(
            policy.decide(Duration::from_secs(2), &layout, &loads),
            Some(Request::Split(2))
        );
        policy.rejected();
        assert_eq!(
            policy.decide(Duration::from_secs(3), &layout, &loads),
            Some(Request::Split(2))
        );
    }
}
