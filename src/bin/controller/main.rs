mod metrics;
mod policy;

use policy::{Policy, Request};
use prost::Message;
use reqwest::{Client, Url};
use serde::Deserialize;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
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
    let range = Duration::from_millis(config.hold_ms) + policy::FRESH;
    query
        .query_pairs_mut()
        .append_pair("query", &format!("entities_held[{}ms]", range.as_millis()));
    let mut policy = Policy::new(
        config.split_threshold,
        config.merge_threshold,
        Duration::from_millis(config.hold_ms),
    );
    let mut timer = tokio::time::interval(period);
    timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
    'connection: loop {
        let (read, write) = TcpStream::connect(&config.operator_addr)
            .await?
            .into_split();
        let mut reader = FrameReader::new(read);
        let mut writer = FrameWriter::new(write);
        let mut layout = ZoneLayout::default();
        policy.request_finished();
        'poll: loop {
            let sample = async {
                timer.tick().await;
                metrics::loads(&client, &query).await
            };
            tokio::pin!(sample);
            let (now, loads) = loop {
                tokio::select! {
                    biased;
                    frame = reader.read_frame() => match Packet::decode(frame?.ok_or(x2::error::Error::Closed)?)?.body {
                        Some(Body::ZoneLayout(update)) => {
                            if policy.layout_changed(&update) {
                                // 수동 요청이 배치를 먼저 바꿨을 수도 있다. 늦은 거절은 이 연결에만 남긴다.
                                continue 'connection;
                            }
                            layout = update;
                        }
                        Some(Body::RequestRejected(reply)) => {
                            warn!(reason = %reply.reason, "zone change rejected");
                            policy.request_rejected(SystemTime::now().duration_since(UNIX_EPOCH)?);
                        }
                        _ => {}
                    },
                    result = &mut sample => break match result {
                        Ok(loads) => loads,
                        Err(error) => {
                            warn!(%error, "load query failed");
                            continue 'poll;
                        }
                    }
                }
            };
            if let Some(request) = policy.decide(now, &layout, &loads) {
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

    fn series(start: u64, values: &[u32]) -> Vec<(Duration, u32)> {
        values
            .iter()
            .enumerate()
            .map(|(i, &n)| (Duration::from_secs(start + i as u64), n))
            .collect()
    }

    fn rejected_request_waits_for_hold(counts: &[u32], expected: Request) {
        let layout = ZoneLayout {
            zones: counts
                .iter()
                .enumerate()
                .map(|(i, _)| zone(i as u32, [i as f32, (i + 1) as f32], [0., 1.]))
                .collect(),
            standby_nodes: 2,
            ..Default::default()
        };
        let decide = |policy: &mut Policy, t| {
            let loads = counts
                .iter()
                .enumerate()
                .map(|(i, &n)| (i as u32, series(t - 5, &[n; 6])))
                .collect();
            policy.decide(Duration::from_secs(t), &layout, &loads)
        };
        let mut policy = Policy::new(100, 40, Duration::from_secs(5));
        assert_eq!(decide(&mut policy, 5), Some(expected));
        policy.request_rejected(Duration::from_secs(8));
        assert_eq!(decide(&mut policy, 12), None);
        assert_eq!(decide(&mut policy, 13), Some(expected));
    }

    #[test]
    fn rejected_split_waits_for_another_hold() {
        rejected_request_waits_for_hold(&[101], Request::Split(0));
    }

    #[test]
    fn rejected_merge_waits_for_another_hold() {
        rejected_request_waits_for_hold(&[19, 20], Request::Merge(0, 1));
    }

    #[test]
    fn a_rejected_split_does_not_delay_another_zone() {
        let layout = ZoneLayout {
            zones: vec![
                zone(1, [0., 50.], [0., 100.]),
                zone(2, [50., 100.], [0., 100.]),
            ],
            standby_nodes: 2,
            ..Default::default()
        };
        let mut policy = Policy::new(100, 40, Duration::from_secs(5));
        let loads = History::from([(1, series(0, &[101; 6])), (2, series(0, &[101; 6]))]);
        assert_eq!(
            policy.decide(Duration::from_secs(5), &layout, &loads),
            Some(Request::Split(1))
        );
        policy.request_rejected(Duration::from_secs(5));
        assert_eq!(
            policy.decide(Duration::from_secs(6), &layout, &loads),
            Some(Request::Split(2))
        );
    }

    #[test]
    fn layout_is_not_a_reply_on_the_request_connection() {
        let mut policy = Policy::new(256, 115, Duration::ZERO);
        let mut layout = ZoneLayout {
            zones: vec![
                zone(1, [0., 50.], [0., 100.]),
                zone(2, [50., 100.], [0., 100.]),
            ],
            standby_nodes: 2,
            ..Default::default()
        };
        let loads = HashMap::from([(1, series(0, &[270])), (2, series(0, &[270]))]);
        assert_eq!(
            policy.decide(Duration::ZERO, &layout, &loads),
            Some(Request::Split(1))
        );
        // 수동 분할이 먼저 이겼다. 같은 연결에는 아직 Split(1)의 거절이 올 수 있다.
        layout.pending.push(zone(3, [0., 25.], [0., 100.]));
        assert!(policy.layout_changed(&layout));
        assert_eq!(policy.decide(Duration::ZERO, &layout, &loads), None);
        policy.request_finished(); // 새 운영자 연결
        assert_eq!(
            policy.decide(Duration::ZERO, &layout, &loads),
            Some(Request::Split(2))
        );
        assert_eq!(policy.decide(Duration::ZERO, &layout, &loads), None);
    }

    #[test]
    fn a_new_owner_waits_until_the_predecessor_leaves_the_layout() {
        let mut old = zone(1, [0., 100.], [0., 100.]);
        old.until_tick = Some(80);
        let mut new = zone(2, [0., 50.], [0., 100.]);
        new.from_tick = 80;
        let mut layout = ZoneLayout {
            zones: vec![old, new],
            standby_nodes: 2,
            ..Default::default()
        };
        let loads = HashMap::from([(2, series(0, &[270]))]);
        let mut policy = Policy::new(256, 115, Duration::ZERO);
        assert_eq!(policy.decide(Duration::ZERO, &layout, &loads), None);
        layout.zones.remove(0);
        assert_eq!(
            policy.decide(Duration::ZERO, &layout, &loads),
            Some(Request::Split(2))
        );
    }

    #[test]
    fn a_dip_between_decisions_restarts_the_hold() {
        let layout = ZoneLayout {
            zones: vec![zone(7, [0., 100.], [0., 100.])],
            standby_nodes: 2,
            ..Default::default()
        };
        let mut policy = Policy::new(256, 115, Duration::from_secs(5));
        let first = HashMap::from([(7, series(0, &[270]))]);
        assert_eq!(policy.decide(Duration::ZERO, &layout, &first), None);
        let mixed = HashMap::from([(7, series(0, &[270, 270, 240, 270, 270, 270]))]);
        assert_eq!(policy.decide(Duration::from_secs(5), &layout, &mixed), None);
        let high = HashMap::from([(7, series(4, &[270; 7]))]);
        assert_eq!(
            policy.decide(Duration::from_secs(10), &layout, &high),
            Some(Request::Split(7))
        );
    }

    #[test]
    fn split_requires_continuous_overload_and_two_standbys() {
        let mut policy = Policy::new(100, 40, Duration::from_secs(5));
        let mut layout = ZoneLayout {
            zones: vec![zone(7, [0., 100.], [0., 100.])],
            standby_nodes: 2,
            ..Default::default()
        };
        let loads = HashMap::from([(7, series(7, &[101; 7]))]);
        layout.standby_nodes = 1;
        assert_eq!(
            policy.decide(Duration::from_secs(13), &layout, &loads),
            None
        );
        layout.standby_nodes = 2;
        assert_eq!(
            policy.decide(Duration::from_secs(13), &layout, &loads),
            Some(Request::Split(7))
        );
        assert_eq!(
            policy.decide(Duration::from_secs(13), &layout, &loads),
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
        let now = Duration::from_secs(12);
        let mut loads = HashMap::from([
            (9, series(7, &[20; 6])),
            (4, series(7, &[19; 6])),
            (2, series(7, &[0; 6])),
        ]);
        assert_eq!(policy.decide(now, &layout, &loads), None);
        layout.standby_nodes = 1;
        loads.remove(&4);
        assert_eq!(policy.decide(now, &layout, &loads), None);
        loads.insert(4, series(9, &[19; 4]));
        assert_eq!(policy.decide(now, &layout, &loads), None);
        loads.insert(4, series(7, &[19, 19, 20, 19, 19, 19]));
        assert_eq!(policy.decide(now, &layout, &loads), None);
        loads.insert(4, series(7, &[19; 6]));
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
        let loads = HashMap::from([(1, series(0, &[101])), (2, series(0, &[101]))]);
        assert_eq!(
            policy.decide(Duration::ZERO, &layout, &loads),
            Some(Request::Split(1))
        );
        policy.request_rejected(Duration::ZERO);
        assert_eq!(
            policy.decide(Duration::from_secs(1), &layout, &loads),
            Some(Request::Split(2))
        );
        policy.request_finished();
        layout.pending.push(zone(3, [0., 20.], [0., 100.]));
        policy.layout_changed(&layout);
        assert_eq!(
            policy.decide(Duration::from_secs(2), &layout, &loads),
            Some(Request::Split(2))
        );
        policy.request_finished();
        assert_eq!(
            policy.decide(Duration::from_secs(2), &layout, &loads),
            Some(Request::Split(2))
        );
    }
}
