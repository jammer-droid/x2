use std::{net::SocketAddr, time::Duration};

use prost::Message;
use tempfile::tempdir;
use tokio::{
    net::UdpSocket,
    process::Command,
    sync::mpsc,
    time::{Instant, timeout},
};
use x2::{
    client::Session,
    net::{Event, udp},
    proto::{Packet, packet::Body},
};

#[tokio::test]
async fn closing_one_session_leaves_the_other_player_in_the_world() {
    let dir = tempdir().unwrap();
    let port = || std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let (nodes, hubs, clients) = (port(), port(), port());
    let node = nodes.local_addr().unwrap();
    let hub = hubs.local_addr().unwrap();
    let gw = clients.local_addr().unwrap();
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
    drop((nodes, hubs));
    let mut hub_process = launch(
        env!("CARGO_BIN_EXE_hub"),
        "hub.toml",
        format!("node_addr='{node}'\ngw_addr='{hub}'\noperator_addr='127.0.0.1:0'"),
    );
    drop(clients);
    let mut gw_process = launch(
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

    async fn login(gw: SocketAddr, name: &str) -> (Session, u32) {
        let mut s = Session::connect(gw).await.unwrap();
        // A clock sample proves the entire gw -> hub path is ready for Spawn.
        while s.clock().is_none() {
            tokio::time::sleep(x2::SIM_TICK).await;
        }
        s.spawn(name.into(), 500., 500., Default::default())
            .unwrap();
        while s.player_id().is_none() {
            s.recv().await.unwrap();
        }
        let id = s.player_id().unwrap();
        (s, id)
    }
    timeout(Duration::from_secs(8), async {
        let ((a, left), (mut b, survivor)) = tokio::join!(login(gw, "first"), login(gw, "second"));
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
    gw_process.kill().await.unwrap();
    hub_process.kill().await.unwrap();
}
