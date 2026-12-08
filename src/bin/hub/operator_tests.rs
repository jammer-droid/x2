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
    let mut entities = Entities::new(vec![]);
    let peer = PeerId::Udp("127.0.0.1:1".parse().unwrap());
    for x in [10., 30.] {
        drop(entities.spawn(
            (peer, 0),
            Spawn {
                x,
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
async fn client_split_and_merge_leave_layout_unchanged() {
    let (gw, gw_events) = entrance(GW_TIMEOUT).await;
    let (zones, entities) = world();
    tokio::spawn(run(
        zones,
        mpsc::unbounded_channel().1,
        gw_events,
        mpsc::unbounded_channel().1,
        entities,
    ));
    let (read, write) = TcpStream::connect(gw).await.unwrap().into_split();
    let mut writer = FrameWriter::new(write);
    for body in [
        Body::Split(Split { zone: 0 }),
        Body::Merge(Merge { a: 0, b: 1 }),
        Body::Spawn(Spawn::default()),
    ] {
        writer
            .write_frame(&packet(Body::FromClient(FromClient {
                client: 1,
                payload: packet(body),
            })))
            .await
            .unwrap();
    }
    // 같은 Ordered 연결의 첫 spawn 답이 앞선 두 요청을 처리한 뒤의 배치다.
    let Body::ToClient(reply) = receive(&mut FrameReader::new(read)).await else {
        panic!("client request changed layout")
    };
    let Some(Body::ZoneLayout(layout)) = Packet::decode(reply.payload).unwrap().body else {
        panic!("expected layout")
    };
    assert!(layout.pending.is_empty());
}

#[tokio::test]
async fn operator_split_reaches_requester_and_silent_observer() {
    let (addr, events) = entrance(OPERATOR_IDLE).await;
    let (zones, entities) = world();
    tokio::spawn(run(
        zones,
        mpsc::unbounded_channel().1,
        mpsc::unbounded_channel().1,
        events,
        entities,
    ));
    let mut observer = FrameReader::new(TcpStream::connect(addr).await.unwrap());
    let (read, write) = TcpStream::connect(addr).await.unwrap().into_split();
    let mut reader = FrameReader::new(read);
    let mut writer = FrameWriter::new(write);
    writer
        .write_frame(&packet(Body::Split(Split { zone: 99 })))
        .await
        .unwrap();
    assert!(
        matches!(receive(&mut reader).await, Body::RequestRejected(reply) if reply.reason == "NoSuchZone")
    );
    writer
        .write_frame(&packet(Body::Merge(Merge { a: 1, b: 2 })))
        .await
        .unwrap();
    let merged = receive(&mut reader).await;
    assert!(
        matches!(&merged, Body::ZoneLayout(layout) if layout.pending.iter().any(|z| z.zone == 3))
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
        matches!(&split, Body::ZoneLayout(layout) if layout.pending.iter().any(|z| z.zone == 4 && z.x_max == 20.) && layout.pending.iter().any(|z| z.zone == 5 && z.x_min == 20.))
    );
    assert_eq!(receive(&mut observer).await, split);
}
