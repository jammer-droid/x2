use super::*;
use tokio::net::{TcpListener, TcpStream};
use x2::net::tcp::{self, FrameReader, FrameWriter};
use x2::proto::Spawn;

async fn entrance(idle: Duration) -> (SocketAddr, mpsc::UnboundedReceiver<Event>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (events, rx) = mpsc::unbounded_channel();
    tokio::spawn(tcp::serve(
        listener,
        events,
        std::future::pending::<()>(),
        idle,
        mpsc::channel(1).0,
    ));
    (address, rx)
}

fn world() -> (Zones, Entities) {
    let zones = Zones::new(
        [[0., 500.], [500., 750.], [750., 1000.]]
            .map(|x| Zone { x, y: [0., 1000.] })
            .into(),
        16.,
    )
    .unwrap();
    let mut entities = Entities::new(vec![], 20.0);
    let peer = PeerId::Udp("127.0.0.1:1".parse().unwrap());
    for x in [10., 30.] {
        drop(entities.spawn(
            (peer, 0),
            Spawn {
                x,
                nickname: format!("n{x}"),
                ..Default::default()
            },
            0,
            Some((peer, 0)),
            Bytes::new,
        ));
    }
    (zones, entities)
}

fn packet(body: Body) -> Bytes {
    Packet { body: Some(body) }.encode_to_vec().into()
}

async fn receive<R: tokio::io::AsyncRead + Unpin>(reader: &mut FrameReader<R>) -> Body {
    let bytes = tokio::time::timeout(Duration::from_secs(2), reader.read_frame())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    Packet::decode(bytes).unwrap().body.unwrap()
}

#[tokio::test]
async fn operator_receives_a_layout_larger_than_an_ordered_message() {
    let (addr, mut events) = entrance(OPERATOR_IDLE).await;
    let mut reader = FrameReader::new(TcpStream::connect(addr).await.unwrap());
    let Event::Connected { peer, tx } = events.recv().await.unwrap() else {
        panic!("expected operator connection")
    };
    let zones = Zones::new(
        (0..100)
            .map(|i| Zone {
                x: [i as f32 * 10., (i + 1) as f32 * 10.],
                y: [0., WORLD_MAX],
            })
            .collect(),
        16.,
    )
    .unwrap();
    send_layout(
        &zones,
        0,
        &HashMap::new(),
        &HashMap::new(),
        &HashMap::from([(peer, tx)]),
    );
    let Body::ZoneLayout(layout) = receive(&mut reader).await else {
        panic!("expected layout")
    };
    assert_eq!(layout.zones.len(), 100);
    assert_eq!(layout.zones[99].x_max, WORLD_MAX);
}

async fn assert_client_requests_leave_layout_unchanged(gw: SocketAddr, before: &ZoneLayout) {
    let (read, write) = TcpStream::connect(gw).await.unwrap().into_split();
    let mut writer = FrameWriter::new(write);
    for body in [
        Body::Split(Split { zone: 0 }),
        Body::Merge(Merge { a: 1, b: 2 }),
        Body::Replace(Replace { zone: 0 }),
        Body::Spawn(Spawn {
            nickname: "observer".into(),
            ..Default::default()
        }),
    ] {
        writer
            .write_frame(&packet(Body::FromClient(FromClient {
                client: 1,
                payload: packet(body),
            })))
            .await
            .unwrap();
    }
    let Body::ToClient(reply) = receive(&mut FrameReader::new(read)).await else {
        panic!("client request changed layout")
    };
    let Some(Body::ZoneLayout(layout)) = Packet::decode(reply.payload).unwrap().body else {
        panic!("expected layout")
    };
    assert_eq!(&layout, before);
}

#[tokio::test]
async fn only_operator_requests_change_layout_and_notify_observers() {
    let (addr, events) = entrance(OPERATOR_IDLE).await;
    let (gw, gw_events) = entrance(GW_TIMEOUT).await;
    let (zones, entities) = world();
    let (node_events, nodes) = mpsc::unbounded_channel();
    tokio::spawn(run(zones, nodes, gw_events, events, entities, None));
    let mut observer = FrameReader::new(TcpStream::connect(addr).await.unwrap());
    assert!(
        matches!(receive(&mut observer).await, Body::ZoneLayout(layout) if layout.zones.len() == 3 && layout.standby_nodes == 0)
    );
    let (read, write) = TcpStream::connect(addr).await.unwrap().into_split();
    let mut reader = FrameReader::new(read);
    assert!(matches!(receive(&mut reader).await, Body::ZoneLayout(_)));
    let mut writer = FrameWriter::new(write);
    writer
        .write_frame(&packet(Body::Split(Split { zone: 99 })))
        .await
        .unwrap();
    assert!(
        matches!(receive(&mut reader).await, Body::RequestRejected(reply) if reply.reason == "NoSuchZone")
    );
    // node 입구의 연결과 메시지를 보내고, 처음 세 구역은 Welcome과 Probe에 답한다.
    let (node_addr, mut connections) = entrance(GW_TIMEOUT).await;
    let mut sockets = Vec::new();
    for i in 0..6 {
        let socket = TcpStream::connect(node_addr).await.unwrap();
        let event = connections.recv().await.unwrap();
        let Event::Connected { peer, .. } = event else {
            panic!("expected node connection")
        };
        node_events.send(event).unwrap();
        let message = |body| Event::Message {
            peer,
            channel: Channel::Ordered,
            payload: packet(body),
        };
        node_events
            .send(message(Body::Join(x2::proto::Join {})))
            .unwrap();
        if i < 3 {
            node_events.send(Event::LargeAcked { peer }).unwrap();
            node_events
                .send(message(Body::Probe(Probe { hub_time: 0 })))
                .unwrap();
        }
        let layout = receive(&mut reader).await;
        let Body::ZoneLayout(l) = &layout else {
            panic!("expected layout")
        };
        assert_eq!(l.standby_nodes, (i + 1_u32).saturating_sub(3));
        assert_eq!(receive(&mut observer).await, layout);
        sockets.push(socket);
        if i == 5 {
            let last_tick = l.zones.iter().map(|z| z.from_tick).max().unwrap();
            tokio::time::sleep(SIM_TICK * (last_tick as u32 + 1)).await;
            assert_client_requests_leave_layout_unchanged(gw, l).await;
            // 끊긴 gw의 클라이언트가 spawn한 entity의 Despawn은 운영자에게도 간다.
            assert!(matches!(receive(&mut reader).await, Body::Despawn(_)));
            assert!(matches!(receive(&mut observer).await, Body::Despawn(_)));
        }
    }
    writer
        .write_frame(&packet(Body::Merge(Merge { a: 1, b: 2 })))
        .await
        .unwrap();
    let merged = receive(&mut reader).await;
    assert!(
        matches!(&merged, Body::ZoneLayout(layout) if layout.standby_nodes == 2 && layout.pending.iter().any(|z| z.zone == 3))
    );
    assert_eq!(receive(&mut observer).await, merged);
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(24 * 3600)).await;
    tokio::time::resume();
    writer
        .write_frame(&packet(Body::Split(Split { zone: 0 })))
        .await
        .unwrap();
    let split = receive(&mut reader).await;
    assert!(
        matches!(&split, Body::ZoneLayout(layout) if layout.standby_nodes == 0 && layout.pending.iter().any(|z| z.zone == 4 && z.x_max == 20.) && layout.pending.iter().any(|z| z.zone == 5 && z.x_min == 20.))
    );
    assert_eq!(receive(&mut observer).await, split);
}

#[tokio::test]
async fn requests_without_standby_nodes_return_the_reason() {
    let (addr, events) = entrance(OPERATOR_IDLE).await;
    let (zones, entities) = world();
    tokio::spawn(run(
        zones,
        mpsc::unbounded_channel().1,
        mpsc::unbounded_channel().1,
        events,
        entities,
        None,
    ));
    let (read, write) = TcpStream::connect(addr).await.unwrap().into_split();
    let mut reader = FrameReader::new(read);
    assert!(matches!(receive(&mut reader).await, Body::ZoneLayout(_)));
    let mut writer = FrameWriter::new(write);
    for body in [
        Body::Split(Split { zone: 0 }),
        Body::Merge(Merge { a: 1, b: 2 }),
        Body::Replace(Replace { zone: 0 }),
    ] {
        writer.write_frame(&packet(body)).await.unwrap();
        assert!(
            matches!(receive(&mut reader).await, Body::RequestRejected(reply) if reply.reason == "NotEnoughStandby")
        );
    }
}
