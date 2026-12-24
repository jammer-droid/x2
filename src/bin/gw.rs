use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::Duration;

use bytes::{Bytes, BytesMut};
use metrics::gauge;
use prost::Message;
use serde::Deserialize;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;
use tracing::{info, warn};
use x2::error::{Error, Result};
use x2::net::{Channel, DisconnectReason, Event, PeerId, PeerSender, batch, udp};
use x2::proto::packet::Body;
use x2::proto::{ClientLeft, FromClient, Map, Packet, ToClient, ToClients};

const HUB_TIMEOUT: Duration = Duration::from_secs(10);
const HUB_NET_TICK: Duration = Duration::from_millis(50);
const CLIENT_TIMEOUT: Duration = Duration::from_secs(10);
const CLIENT_NET_TICK: Duration = Duration::from_millis(50);
/// 동시에 붙는 클라이언트 수 상한 (docs/specs/networking/connection.md).
const MAX_CLIENTS: usize = 1024;

/// `--config`로 읽는 gw 설정. 빠진 값은 기본값이다.
#[derive(Deserialize)]
#[serde(default)]
struct Config {
    hubs: Vec<String>, // 붙을 hub 주소들. hub 샤딩의 이음매로, 지금은 1개다(docs/specs/deployment.md).
    client_addr: String, // 클라이언트가 붙는 bind 주소
    metrics_addr: Option<SocketAddr>, // `/metrics`를 여는 주소. 없으면 열지 않는다.
    map: Option<String>, // 클라이언트가 붙으면 보낼 맵 파일. 없으면 보내지 않는다(0017).
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hubs: vec!["127.0.0.1:9002".into()],
            client_addr: "127.0.0.1:9003".into(),
            metrics_addr: None,
            map: None,
        }
    }
}

/// 머리와 payload를 모든 hub에 보낸다. hub가 하나인 지금은 고를 hub가 없다. 샤딩할 때 고른다(0008).
fn to_hubs(hubs: &HashMap<PeerId, PeerSender>, channel: Channel, head: Bytes, payload: Bytes) {
    for (peer, tx) in hubs {
        if let Err(e) = tx.send_with_head(channel, head.clone(), payload.clone()) {
            warn!(?peer, error = %e, "send to hub failed");
        }
    }
}

/// 붙은 클라이언트 하나: 보내는 쪽과, 이 묶음에서 그 클라이언트에 보낼 메시지.
struct Client {
    tx: PeerSender,
    queued: Vec<(Channel, Bytes)>,
}

/// 클라이언트마다 모은 메시지를 묶음 하나로 넘기고 비운 뒤 flush한다. 클라이언트마다 net 채널을 메시지 수가 아니라 한 번만 거친다(X2-237).
/// 모은 메시지가 없는 클라이언트는 flush도 건너뛴다. 보낼 것 없는 flush가 클라이언트 수만큼 serve를 깨우지 않게 한다(X2-270).
fn to_clients(clients: &mut HashMap<u32, Client>) {
    for (client, c) in clients {
        if c.queued.is_empty() {
            continue;
        }
        if let Err(e) =
            c.tx.send_many(c.queued.drain(..).collect())
                .and_then(|()| c.tx.flush())
        {
            warn!(client, error = %e, "send to client failed");
        }
    }
}

/// hub에서 온 Packet은 엔벨로프를 보려고 풀되 다시 인코딩하지 않는다. `ToClient`면 payload를 그 클라이언트에, `ToClients`면 그 클라이언트들에,
/// 나머지는 받은 bytes 그대로 붙어 있는 모든 클라이언트에 받은 채널로 넘긴다. 클라이언트마다 hub가 보낸 순서대로 모았다가 넘긴다.
/// 클라이언트가 붙으면 map을 Large로 보낸다. 클라이언트 메시지는 `FromClient`로 감싸 hub에 넘기고, 끊기면 `ClientLeft`를 보낸다.
/// 깨운 쪽에 쌓인 이벤트를 `MAX_EVENT_BATCH`까지 처리한 뒤 flush해, 묶여 온 메시지를 묶어 넘긴다. 클라이언트는 `to_clients`가 메시지를 넣은 곳에만 flush한다.
/// hub 연결 하나가 shutdown 신호 없이 끝나거나 connect 하나가 `Disconnected` 없이 `Err`로 끝나면(hub가 처음부터 없어 Timeout) `Err`로,
/// connect가 모두 끝나면(Ctrl-C) `Ok`로 돌아온다.
async fn run(
    mut hub_events: mpsc::UnboundedReceiver<Event>,
    hub_conns: &mut JoinSet<Result<()>>,
    mut client_events: mpsc::UnboundedReceiver<Event>,
    map: Option<Bytes>,
) -> Result<()> {
    let mut hubs: HashMap<PeerId, PeerSender> = HashMap::new();
    let mut clients: HashMap<u32, Client> = HashMap::new(); // 클라이언트 번호 → 클라이언트
    let mut client_of: HashMap<PeerId, u32> = HashMap::new(); // peer → 클라이언트 번호
    let mut next_client = 0;
    let client_count = gauge!("clients");
    // hub 링크가 올렸지만 run이 아직 꺼내지 못한 이벤트 수.
    let hub_queue = gauge!("event_queue_len", "link" => "hub");
    loop {
        tokio::select! {
            Some(ended) = hub_conns.join_next() => ended.expect("hub udp::connect panicked")?,
            first = hub_events.recv() => {
                let Some(first) = first else {
                    return Ok(());
                };
                for event in batch(first, &mut hub_events) {
                    match event {
                        Event::Connected { peer, tx } => {
                            hubs.insert(peer, tx);
                            info!(?peer, "connected to hub");
                        }
                        Event::Message { channel, payload, .. } => match Packet::decode(payload.clone()) {
                            Ok(Packet {
                                body: Some(Body::ToClient(ToClient { client, payload })),
                            }) => {
                                if let Some(c) = clients.get_mut(&client) {
                                    c.queued.push((channel, payload));
                                }
                            }
                            Ok(Packet {
                                body: Some(Body::ToClients(ToClients { clients: to, payload })),
                            }) => {
                                for client in to {
                                    if let Some(c) = clients.get_mut(&client) {
                                        c.queued.push((channel, payload.clone()));
                                    }
                                }
                            }
                            _ => {
                                for c in clients.values_mut() {
                                    c.queued.push((channel, payload.clone()));
                                }
                            }
                        },
                        Event::LargeAcked { .. } => {}
                        Event::Disconnected { peer, reason } => {
                            hubs.remove(&peer);
                            info!(?peer, ?reason, "hub disconnected");
                            // gw 안에서 다시 붙지 않는다. 끝나서 supervisor가 다시 띄우게 한다(hub는 끊긴 gw의 entity를 모두 despawn한다).
                            if reason != DisconnectReason::Shutdown {
                                return Err(Error::Closed);
                            }
                        }
                    }
                }
                to_clients(&mut clients);
            }
            Some(first) = client_events.recv() => for event in batch(first, &mut client_events) {
                match event {
                    Event::Connected { peer, tx } => {
                        let client = next_client;
                        next_client += 1;
                        // Bytes clone은 참조 카운트만 늘린다.
                        if let Some(map) = &map
                            && let Err(e) = tx.send(Channel::Large, map.clone())
                        {
                            warn!(client, error = %e, "send map failed");
                        }
                        clients.insert(client, Client { tx, queued: Vec::new() });
                        client_of.insert(peer, client);
                        info!(?peer, client, total = clients.len(), "client connected");
                    }
                    // 클라이언트가 보낸 payload는 FromClient에 다시 쓰지 않고, 머리만 새로 써서 net에 함께 넘긴다.
                    Event::Message { peer, channel, payload } => {
                        let mut head = BytesMut::new();
                        FromClient { client: client_of[&peer], payload: Bytes::new() }.encode_head(payload.len(), &mut head);
                        to_hubs(&hubs, channel, head.freeze(), payload);
                    }
                    Event::LargeAcked { .. } => {}
                    Event::Disconnected { peer, reason } => {
                        let client = client_of.remove(&peer).expect("connected peer");
                        clients.remove(&client);
                        info!(?peer, client, ?reason, total = clients.len(), "client disconnected");
                        let left = Packet { body: Some(Body::ClientLeft(ClientLeft { client })) };
                        to_hubs(&hubs, Channel::Ordered, Bytes::new(), Bytes::from(left.encode_to_vec()));
                    }
                }
            },
        }
        // 클라이언트 이벤트가 hub에 보낼 메시지를 만든다. hub는 하나라 묶음마다 flush해도 채널 항목 하나다.
        // 실패는 connect가 끝난 것이고, 그 끝은 hub_conns로 온다.
        for tx in hubs.values() {
            let _ = tx.flush();
        }
        client_count.set(clients.len() as f64);
        hub_queue.set(hub_events.len() as f64);
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    x2::log::init();
    let (config, _): (Config, _) = x2::config::load()?;
    if let Some(addr) = config.metrics_addr {
        x2::metrics::init(addr)?;
    }
    // 맵 파일은 Packet 하나로 한 번 인코딩해 두고 클라이언트마다 같은 bytes를 보낸다.
    let map = match &config.map {
        Some(path) => {
            let content = Bytes::from(std::fs::read(path)?);
            info!(path, len = content.len(), "map loaded");
            let packet = Packet {
                body: Some(Body::Map(Map { content })),
            };
            Some(Bytes::from(packet.encode_to_vec()))
        }
        None => None,
    };
    let client_socket = udp::bind(&config.client_addr).await?;
    let (hub_tx, hub_rx) = mpsc::unbounded_channel();
    // run이 돌아오면 done을 drop해 남은 connect와 serve를 닫는다. serve는 붙은 클라이언트에 disconnect를 보낸다.
    let (done, done_rx) = watch::channel(());
    let shutdown = || {
        let mut done_rx = done_rx.clone();
        async move {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = done_rx.changed() => {}
            }
        }
    };
    let (client_tx, client_rx) = mpsc::unbounded_channel();
    info!(hubs = ?config.hubs, clients = config.client_addr, "gw listening");
    // hub마다 connect 하나. events는 한 채널로 모은다.
    let mut hub_conns = JoinSet::new();
    for hub in &config.hubs {
        hub_conns.spawn(udp::connect(
            udp::bind("0.0.0.0:0").await?,
            "hub",
            x2::config::resolve(hub).await?,
            hub_tx.clone(),
            shutdown(),
            HUB_TIMEOUT,
            HUB_NET_TICK,
        ));
    }
    drop(hub_tx); // connect가 모두 끝나면 hub_rx가 닫히게 한다.
    let client_serve = tokio::spawn(udp::serve(
        client_socket,
        "client",
        client_tx,
        shutdown(),
        CLIENT_TIMEOUT,
        CLIENT_NET_TICK,
        Some(MAX_CLIENTS),
    ));
    let relayed = run(hub_rx, &mut hub_conns, client_rx, map).await;
    drop(done);
    client_serve.await.expect("client udp::serve panicked")?;
    while let Some(ended) = hub_conns.join_next().await {
        ended.expect("hub udp::connect panicked")?;
    }
    relayed
}
