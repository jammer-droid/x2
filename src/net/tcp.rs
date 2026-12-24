use std::net::SocketAddr;
use std::time::Duration;

mod frame;

use crate::error::{Error, Result};
use crate::net::{Channel, DisconnectReason, Event, PeerId, PeerSender};
use bytes::{Bytes, BytesMut};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, watch};
use tracing::{Instrument, info, info_span, warn};

const INITIAL_BUFFER_CAPACITY: usize = 4096;

pub struct FrameReader<R> {
    inner: R,
    buf: BytesMut,
}

impl<R: AsyncRead + Unpin> FrameReader<R> {
    pub fn new(inner: R) -> Self {
        Self {
            inner,
            buf: BytesMut::with_capacity(INITIAL_BUFFER_CAPACITY),
        }
    }

    pub async fn read_frame(&mut self) -> Result<Option<BytesMut>> {
        loop {
            if let Some(data) = frame::decode(&mut self.buf)? {
                return Ok(Some(data));
            }

            let n = self.inner.read_buf(&mut self.buf).await?;
            if n == 0 {
                // 끝나지 않은 frame은 형식 오류로 본다.
                return if self.buf.is_empty() {
                    Ok(None)
                } else {
                    Err(Error::Malformed("eof mid-frame"))
                };
            }
        }
    }
}

pub struct FrameWriter<W> {
    inner: W,
    buf: BytesMut,
}

impl<W: AsyncWrite + Unpin> FrameWriter<W> {
    pub fn new(inner: W) -> Self {
        Self {
            inner,
            buf: BytesMut::with_capacity(INITIAL_BUFFER_CAPACITY),
        }
    }
    pub async fn write_frame(&mut self, payload: &[u8]) -> Result<()> {
        self.write_frames([payload]).await
    }

    /// frame 여러 개를 버퍼에 이어 쓰고 한 번에 보낸다.
    pub async fn write_frames<P: AsRef<[u8]>>(
        &mut self,
        payloads: impl IntoIterator<Item = P>,
    ) -> Result<()> {
        self.buf.clear();
        for payload in payloads {
            frame::encode(payload.as_ref(), &mut self.buf)?;
        }
        self.inner.write_all(&self.buf).await?;
        Ok(())
    }
}

/// shutdown이 끝날 때까지 접속을 받는다.
/// 끝나면 접속 task에 종료를 알리고 바로 반환한다. 접속 task가 끝나기를 기다리지는 않는다.
/// events와 done을 값으로 받으므로, 반환할 때 serve가 쥔 sender는 저절로 drop된다.
/// - 모든 접속 task가 끝나면 events의 마지막 sender가 사라져 앱의 recv()가 None을 받는다.
/// - done은 접속 task와 쓰기 task마다 clone해 들려 보낸다. 호출한 쪽은 done의 receiver가
///   None을 받는 것으로 전부 끝났음을 안다.
pub async fn serve<F: Future>(
    listener: TcpListener,
    events: mpsc::UnboundedSender<Event>,
    shutdown: F,
    idle: Duration,
    done: mpsc::Sender<()>,
) -> Result<()> {
    // async fn이 만든 future는 자기 안을 가리키는 참조를 품을 수 있어, Pin으로 만듬
    tokio::pin!(shutdown);

    let (shutdown_tx, shutdown_rx) = watch::channel(false);

    loop {
        tokio::select! {
            res = listener.accept() => {
                let (stream, addr) = res?;
                tokio::spawn(
                    connection(stream, addr, events.clone(), idle, shutdown_rx.clone(), done.clone())
                        .instrument(info_span!("tcp", peer = %addr)),
                );
            }
            _ = &mut shutdown => {
                let _ = shutdown_tx.send(true);
                info!("shutdown");
                return Ok(());
            }
        }
    }
}

async fn connection(
    stream: TcpStream,
    addr: SocketAddr,
    events: mpsc::UnboundedSender<Event>,
    idle: Duration,
    mut shutdown: watch::Receiver<bool>,
    done: mpsc::Sender<()>,
) {
    let (read_half, write_half) = stream.into_split(); // 둘 다 drop 되면 FIN 전송
    let (tx, mut rx) = mpsc::unbounded_channel::<Bytes>();

    if events
        .send(Event::Connected {
            peer: PeerId::Tcp(addr),
            tx: PeerSender::tcp(tx),
        })
        .is_err()
    {
        warn!("events closed");
    }

    let writer_done = done.clone();
    tokio::spawn(async move {
        let mut writer = FrameWriter::new(write_half);
        let _done = writer_done;
        // sender가 하나도 남지 않으면 채널이 닫힌 상태가 된다.
        // recv()는 그 결과를 None으로 알려준다.(큐에 메시지가 있다면, 그것을 먼저 다 꺼내고 나서)
        // 그동안 쌓인 메시지를 한 번에 쓴다. 운영자는 모든 EntityState를 받아, frame마다 쓰면 write가 sim tick마다 entity 수만큼 든다.
        while let Some(first) = rx.recv().await {
            let queued = std::iter::once(first).chain(std::iter::from_fn(|| rx.try_recv().ok()));
            if writer.write_frames(queued).await.is_err() {
                break;
            }
        }
    });

    let mut reader = FrameReader::new(read_half);
    let reason = loop {
        tokio::select! {
            // select!에서 지면 read_frame이 만든 future를 drop한다.
            // read_frame은 버퍼를 FrameReader 필드에 두므로 cancel-safe하다.
            res = reader.read_frame() => {
                match res {
                    Ok(Some(frame)) => {
                        // frame에는 채널이 없다. TCP가 주는 보장대로 Ordered로 올린다 (docs/specs/networking/transport.md).
                        let msg = Event::Message { peer: PeerId::Tcp(addr), channel: Channel::Ordered, payload: frame.freeze() };
                        // 앱이 events를 닫았다. Disconnected도 받을 곳이 없다.
                        if events.send(msg).is_err() {
                            warn!("events closed");
                            return;
                        }
                    }
                    Ok(None) => break DisconnectReason::Remote,
                    Err(e) => {
                        warn!(error = %e, "read failed");
                        break DisconnectReason::Error;
                    }
                }
            }
            // 반복마다 새로 만들어야 "마지막 입력 이후" 유휴 타이머가 된다.
            _ = tokio::time::sleep(idle) => break DisconnectReason::Timeout,
            // watch::Receiver는 자기가 마지막으로 본 버전을 receiver 안에 기억한다.
            // future를 drop해서 버리더라도 아직 못 본 변경은 receiver 내부에 있기 때문에 cancel-safe 하다.
            _ = shutdown.changed() => break DisconnectReason::Shutdown,
        }
    };

    // 루프가 어떻게 끝났든 여기서 한 번만 보낸다. 끊김 로그는 reason을 받은 앱이 남긴다.
    // events는 여기에서 drop -> 마지막 events가 drop 되면 앱의 recv()가 None을 받아 종료
    if events
        .send(Event::Disconnected {
            peer: PeerId::Tcp(addr),
            reason,
        })
        .is_err()
    {
        warn!("events closed");
    }
}

#[cfg(test)]
mod tests {

    use super::*;
    use tokio::io::duplex;

    #[tokio::test]
    async fn reads_frames_then_clean_eof() {
        let (client, server) = duplex(1024);

        let mut writer = FrameWriter::new(client);
        let mut reader = FrameReader::new(server);

        writer.write_frame(b"Hello").await.unwrap();
        writer.write_frame(b"").await.unwrap();
        writer.write_frame(b"World").await.unwrap();

        drop(writer);

        assert_eq!(&reader.read_frame().await.unwrap().unwrap()[..], b"Hello");
        assert_eq!(&reader.read_frame().await.unwrap().unwrap()[..], b"");
        assert_eq!(&reader.read_frame().await.unwrap().unwrap()[..], b"World");
        assert_eq!(reader.read_frame().await.unwrap(), None);
    }

    #[tokio::test]
    async fn read_empty_stream() {
        let (client, server) = duplex(1024);

        let writer = FrameWriter::new(client);
        let mut reader = FrameReader::new(server);

        drop(writer); // EOF

        assert_eq!(reader.read_frame().await.unwrap(), None);
    }

    #[tokio::test]
    async fn read_partial_frame() {
        let (mut client, server) = duplex(1024);

        client.write_u32(5).await.unwrap();
        client.write_all(b"Hel").await.unwrap();
        drop(client);

        let mut reader = FrameReader::new(server);
        assert!(matches!(
            reader.read_frame().await.unwrap_err(),
            Error::Malformed(_)
        ));
    }

    #[tokio::test]
    async fn read_frame_split_across_reads() {
        let (client, server) = duplex(4);

        let mut writer = FrameWriter::new(client);

        // tokio::spawn은 부르는 순간 task가 런타임에 등록되고, 스케줄링됨
        // task가 writer의 주인이 된다.
        // task 블록 끝에 도달하면 소유한 값을 drop 한다.
        // duplex는 drop될 때 연결을 닫고 EOF를 보낸다.
        let write_task = tokio::spawn(async move {
            writer.write_frame(b"Hello").await.unwrap();
            writer.write_frame(b"World").await.unwrap();
            // task가 끝나면서 drop(writer)
        });

        let mut reader = FrameReader::new(server);
        assert_eq!(&reader.read_frame().await.unwrap().unwrap()[..], b"Hello");
        assert_eq!(&reader.read_frame().await.unwrap().unwrap()[..], b"World");
        assert_eq!(reader.read_frame().await.unwrap(), None);

        write_task.await.unwrap();
        // writer task 완료 대기
    }

    #[tokio::test]
    async fn validate_writer_buf_after_write_too_big_payload() {
        let (client, server) = duplex(1024);
        let mut writer = FrameWriter::new(client);
        let mut reader = FrameReader::new(server);

        assert!(matches!(
            writer
                .write_frame(vec![0u8; frame::MAX_FRAME_LEN + 1].as_slice())
                .await
                .unwrap_err(),
            Error::TooLarge
        ));

        writer.write_frame(b"Ok").await.unwrap();
        drop(writer); // EOF

        assert_eq!(&reader.read_frame().await.unwrap().unwrap()[..], b"Ok");
        assert_eq!(reader.read_frame().await.unwrap(), None);
    }

    #[tokio::test]
    async fn serve_disconnects_peer_on_malformed_frame() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let server_addr = listener.local_addr().unwrap();
        let (events_tx, mut events_rx) = mpsc::unbounded_channel();
        let (done_tx, _done_rx) = mpsc::channel(1);
        tokio::spawn(serve(
            listener,
            events_tx,
            std::future::pending::<()>(),
            Duration::from_secs(5),
            done_tx,
        ));

        let mut client = TcpStream::connect(server_addr).await.unwrap();
        let client_addr = client.local_addr().unwrap();
        let wait = Duration::from_secs(1);
        assert!(matches!(
            tokio::time::timeout(wait, events_rx.recv()).await.unwrap(),
            Some(Event::Connected { .. })
        ));

        // MAX_FRAME_LEN을 넘는 길이 접두
        client.write_u32(u32::MAX).await.unwrap();
        assert!(matches!(
            tokio::time::timeout(wait, events_rx.recv()).await.unwrap(),
            Some(Event::Disconnected { peer, reason: DisconnectReason::Error }) if peer == PeerId::Tcp(client_addr)
        ));
    }
}
