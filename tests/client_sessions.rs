use std::{collections::HashSet, net::SocketAddr, time::Duration};

use prost::Message;
use tempfile::{TempDir, tempdir};
use tokio::{
    net::{TcpStream, UdpSocket},
    process::{Child, Command},
    sync::mpsc,
    time::{Instant, timeout},
};
use x2::{
    client::Session,
    net::{Event, tcp::FrameReader, udp},
    proto::{Packet, packet::Body},
};

/// hub와 gw 프로세스, 월드 전체인 구역 하나를 맡은 node. drop하면 프로세스를 죽인다.
struct World {
    gw: SocketAddr,
    operator: SocketAddr, // hub의 운영자 입구
    _processes: (TempDir, Child, Child),
}

async fn start() -> World {
    let dir = tempdir().unwrap();
    let port = || std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let (nodes, hubs, clients) = (port(), port(), port());
    let operators = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let node = nodes.local_addr().unwrap();
    let hub = hubs.local_addr().unwrap();
    let gw = clients.local_addr().unwrap();
    let operator = operators.local_addr().unwrap();
    let launch = |bin: &str, name: &str, config: String| {
        let path = dir.path().join(name);
        std::fs::write(&path, config).unwrap();
        Command::new(bin)
            .arg("--config")
            .arg(path)
            .kill_on_drop(true)
            .spawn()
            .unwrap()
    };
    drop((nodes, hubs, operators));
    let hub_process = launch(
        env!("CARGO_BIN_EXE_hub"),
        "hub.toml",
        format!("node_addr='{node}'\ngw_addr='{hub}'\noperator_addr='{operator}'"),
    );
    drop(clients);
    let gw_process = launch(
        env!("CARGO_BIN_EXE_gw"),
        "gw.toml",
        format!("client_addr='{gw}'\nhubs=['{hub}']"),
    );

    let (tx, mut events) = mpsc::unbounded_channel();
    tokio::spawn(udp::connect(
        UdpSocket::bind("127.0.0.1:0").await.unwrap(),
        "hub",
        node,
        tx,
        std::future::pending::<()>(),
        Duration::from_secs(5),
        x2::SIM_TICK,
    ));
    tokio::spawn(async move {
        let Some(Event::Connected { tx, .. }) = events.recv().await else {
            panic!("node failed to connect")
        };
        x2::world::run(
            tx,
            &mut events,
            Instant::now(),
            x2_game::visualizer::Visualizer,
        )
        .await;
    });
    World {
        gw,
        operator,
        _processes: (dir, hub_process, gw_process),
    }
}

/// (x, y)에 플레이어를 spawn하고 그 id를 받는다.
async fn login(gw: SocketAddr, name: &str, (x, y): (f32, f32)) -> (Session, u32) {
    let mut s = Session::connect(gw).await.unwrap();
    // A clock sample proves the entire gw -> hub path is ready for Spawn.
    while s.clock().is_none() {
        tokio::time::sleep(x2::SIM_TICK).await;
    }
    s.spawn(name.into(), x, y, Default::default()).unwrap();
    while s.player_id().is_none() {
        s.recv().await.unwrap();
    }
    let id = s.player_id().unwrap();
    (s, id)
}

#[tokio::test]
async fn closing_one_session_leaves_the_other_player_in_the_world() {
    let world = start().await;
    let gw = world.gw;
    timeout(Duration::from_secs(8), async {
        let ((a, left), (mut b, survivor)) = tokio::join!(login(gw, "first", (500., 500.)), login(gw, "second", (500., 500.)));
        assert_ne!(left, survivor);
        a.close().await.unwrap();
        loop {
            if matches!(Packet::decode(b.recv().await.unwrap()).unwrap().body, Some(Body::Despawn(d)) if d.id == left) { break; }
        }
        // Require a new tick generated after the departure, not a buffered update.
        let after = b.clock().unwrap().tick + 1;
        loop {
            if matches!(Packet::decode(b.recv().await.unwrap()).unwrap().body, Some(Body::EntityState(s)) if s.update.as_ref().is_some_and(|u| u.id == survivor && u.tick > after)) { break; }
        }
        b.close().await.unwrap();
    }).await.expect("sessions did not observe the surviving player");
}

/// 클라이언트는 관심 범위(hub 기본값, 절반 폭 20) 안에 있는 플레이어의 EntityState만 받고, 밖에 있는 플레이어의 것은 받지 않는다.
#[tokio::test]
async fn a_client_gets_the_states_of_players_in_its_interest_range_only() {
    let world = start().await;
    let gw = world.gw;
    timeout(Duration::from_secs(8), async {
        let ((mut a, mine), (_b, near), (_c, far)) = tokio::join!(
            login(gw, "a", (500., 500.)),
            login(gw, "b", (510., 500.)),
            login(gw, "c", (540., 500.)),
        );
        // 셋이 모두 spawn된 뒤 sim tick 20개 동안 받은 EntityState의 id
        let until = a.clock().unwrap().tick + 20;
        let mut seen = HashSet::new();
        loop {
            if let Some(Body::EntityState(s)) =
                Packet::decode(a.recv().await.unwrap()).unwrap().body
            {
                let u = s.update.unwrap();
                seen.insert(u.id);
                if u.id == mine && u.tick > until {
                    break;
                }
            }
        }
        assert!(seen.contains(&near), "the near player is missing: {seen:?}");
        assert!(
            !seen.contains(&far),
            "the far player was received: {seen:?}"
        );
    })
    .await
    .expect("the client did not keep receiving its own player");
}

/// 운영자 입구에 붙은 연결은 관심 범위와 상관없이 모든 플레이어의 EntityState와 Despawn을 받는다.
#[tokio::test]
async fn an_operator_gets_the_states_of_every_player() {
    let world = start().await;
    let gw = world.gw;
    timeout(Duration::from_secs(8), async {
        let ((_a, near), (c, far)) =
            tokio::join!(login(gw, "a", (500., 500.)), login(gw, "c", (540., 500.)));
        let mut operator = FrameReader::new(TcpStream::connect(world.operator).await.unwrap());
        let mut body = async || {
            Packet::decode(operator.read_frame().await.unwrap().unwrap())
                .unwrap()
                .body
        };
        let mut seen = HashSet::new();
        while seen.len() < 2 {
            if let Some(Body::EntityState(s)) = body().await {
                seen.insert(s.update.unwrap().id);
            }
        }
        assert_eq!(seen, HashSet::from([near, far]));
        c.close().await.unwrap();
        while !matches!(body().await, Some(Body::Despawn(d)) if d.id == far) {}
    })
    .await
    .expect("the operator did not get every player's states and the despawn");
}
