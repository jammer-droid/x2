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
        .append_pair("query", &format!("zone_entities[{}ms]", range.as_millis()));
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
