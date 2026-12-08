//! Unity 플러그인용 C 인터페이스. dylib는 `cargo rustc --lib --release --crate-type cdylib`로 따로 빌드한다.
//! 플러그인 스레드(tokio 런타임)가 `udp::connect`를 돌리고, relay가 그 events를 넘겨 쌓으면 Unity 메인 스레드가 `x2_poll`로 꺼낸다.
//! relay는 연결되면 hub 시계 맞추기를 돌린다. 답을 받는 즉시 시각을 찍어 추정이 frame 간격에 묶이지 않는다(docs/adr/0019).

use std::ffi::{CStr, c_char};
use std::net::SocketAddr;
use std::time::Duration;

use bytes::Bytes;
use prost::Message;
use tokio::net::UdpSocket;
use tokio::runtime::Runtime;
use tokio::sync::mpsc::error::TryRecvError;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep_until};

use crate::SIM_TICK;
use crate::clock::{Clock, Sample, micros};
use crate::error::{Error, Result};
use crate::net::{Channel, Event, PeerSender, udp};
use crate::proto::Packet;
use crate::proto::packet::Body;

const GW_TIMEOUT: Duration = Duration::from_secs(10);
const GW_NET_TICK: Duration = Duration::from_millis(50);

// FFI 함수가 돌려주는 상태. 음수는 어느 함수에서나 같은 뜻이다. Unity의 X2Client.cs가 같은 이름과 값으로 옮겨 쓴다.
/// x2_send: 보냄
pub const X2_OK: i32 = 0;
/// x2_poll: 받은 것 없음. 양수는 받은 메시지의 길이다.
pub const X2_EMPTY: i32 = 0;
/// 연결이 끊겼다. x2_poll은 이후 계속 이 값을 돌려준다.
pub const X2_DISCONNECTED: i32 = -1;
/// x2_poll: cap이 메시지보다 작다. 그 메시지는 버린다.
pub const X2_BUF_TOO_SMALL: i32 = -2;
/// x2_send: 아직 연결 안 됨. x2_poll이 Connected를 꺼내기 전이다.
pub const X2_NOT_CONNECTED: i32 = -3;
/// x2_send: 메시지가 채널의 크기 상한을 넘는다.
pub const X2_TOO_LARGE: i32 = -4;
/// x2_send: 없는 channel 번호
pub const X2_BAD_CHANNEL: i32 = -5;
/// x2_clock: 첫 시계 동기화를 아직 마치지 않았다.
pub const X2_NOT_SYNCED: i32 = -6;

pub struct Client {
    runtime: Runtime,
    events: mpsc::UnboundedReceiver<Event>,
    tx: Option<PeerSender>, // x2_poll이 Connected를 꺼내면 생긴다.
    start: Instant,         // 플러그인 시계의 0
    clock: watch::Receiver<Option<Sample>>, // relay가 쓰는 offset과 RTT. 첫 동기화 전에는 None
    stop: oneshot::Sender<()>,
    conn: JoinHandle<Result<()>>,
}

/// net의 events를 Unity로 넘긴다. 연결되면 hub 시계 맞추기를 시작하고, TimeSyncReply는 넘기지 않고 받는 즉시 clock에 적는다.
/// connect가 끝나 net이 닫히면 돌아오고, unity가 닫혀 x2_poll이 끊김을 안다.
async fn relay(
    mut net: mpsc::UnboundedReceiver<Event>,
    unity: mpsc::UnboundedSender<Event>,
    start: Instant,
    synced: watch::Sender<Option<Sample>>,
) {
    // connect가 Connected 없이 끝나면(Timeout) None이 온다.
    let Some(Event::Connected { peer, tx: gw }) = net.recv().await else {
        return;
    };
    let mut clock = Clock::new(&gw, start);
    let _ = unity.send(Event::Connected {
        peer,
        tx: gw.clone(),
    });
    loop {
        tokio::select! {
            event = net.recv() => {
                let Some(event) = event else {
                    return;
                };
                if let Event::Message { payload, .. } = &event
                    && let Ok(Packet { body: Some(Body::TimeSyncReply(reply)) }) = Packet::decode(payload.clone())
                {
                    clock.reply(reply);
                    continue;
                }
                let _ = unity.send(event);
            }
            _ = sleep_until(clock.due()) => {
                synced.send_replace(clock.close(&gw));
            }
        }
    }
}

/// gw에 연결을 시작하고 바로 돌아온다. 핸드셰이크는 플러그인 스레드에서 이어진다.
/// 주소를 읽지 못하거나 소켓을 열지 못하면 null을 돌려준다.
///
/// # Safety
/// `addr`는 NUL로 끝나는 문자열이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn x2_connect(addr: *const c_char) -> *mut Client {
    // extern "C"에서 panic하면 프로세스(Unity 에디터)가 abort되므로 실패는 null로 알린다.
    let Some(gw) = unsafe { CStr::from_ptr(addr) }
        .to_str()
        .ok()
        .and_then(|s| s.parse::<SocketAddr>().ok())
    else {
        return std::ptr::null_mut();
    };
    let Ok(runtime) = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
    else {
        return std::ptr::null_mut();
    };
    let Ok(socket) = runtime.block_on(UdpSocket::bind("0.0.0.0:0")) else {
        return std::ptr::null_mut();
    };
    let (net_tx, net) = mpsc::unbounded_channel();
    let (events_tx, events) = mpsc::unbounded_channel();
    let (synced, clock) = watch::channel(None);
    crate::clock::SLOW_CLIENT.store(true, std::sync::atomic::Ordering::Relaxed); // [DEBUG-clk]
    let start = Instant::now();
    let (stop, stop_rx) = oneshot::channel::<()>();
    let conn = runtime.spawn(udp::connect(
        socket,
        "gw",
        gw,
        net_tx,
        async {
            let _ = stop_rx.await;
        },
        GW_TIMEOUT,
        GW_NET_TICK,
    ));
    runtime.spawn(relay(net, events_tx, start, synced));
    Box::into_raw(Box::new(Client {
        runtime,
        events,
        tx: None,
        start,
        clock,
        stop,
        conn,
    }))
}

/// 지금 hub tick 번호, 그 tick 안에서 지난 비율(0 이상 1 미만), RTT(초)를 적고 `X2_OK`를 돌려준다.
/// 첫 시계 동기화를 마치기 전에는 아무것도 적지 않고 `X2_NOT_SYNCED`를 돌려준다.
///
/// # Safety
/// `c`는 `x2_connect`가 돌려준 값이고 아직 닫지 않았어야 한다. 나머지는 쓸 수 있는 포인터여야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn x2_clock(
    c: *mut Client,
    tick: *mut u64,
    progress: *mut f32,
    rtt: *mut f32,
) -> i32 {
    let c = unsafe { &*c };
    let Some(sample) = *c.clock.borrow() else {
        return X2_NOT_SYNCED;
    };
    let now = (micros(c.start) as i64 + sample.offset) as u64; // hub 시각(µs)
    let tick_us = SIM_TICK.as_micros() as u64;
    unsafe {
        *tick = now / tick_us;
        *progress = (now % tick_us) as f32 / tick_us as f32;
        *rtt = sample.rtt as f32 / 1e6;
    }
    X2_OK
}

/// 받은 메시지 하나를 buf에 복사하고 길이를 돌려준다. 기다리지 않는다.
/// 받은 것이 없으면 `X2_EMPTY`, 끊겼으면 `X2_DISCONNECTED`, cap이 모자라면 `X2_BUF_TOO_SMALL`.
///
/// # Safety
/// `c`는 `x2_connect`가 돌려준 값이고 아직 닫지 않았어야 한다. `buf`는 `cap` 바이트를 쓸 수 있어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn x2_poll(c: *mut Client, buf: *mut u8, cap: usize) -> i32 {
    let c = unsafe { &mut *c };
    loop {
        match c.events.try_recv() {
            Ok(Event::Message { payload, .. }) => {
                if payload.len() > cap {
                    return X2_BUF_TOO_SMALL;
                }
                unsafe { std::ptr::copy_nonoverlapping(payload.as_ptr(), buf, payload.len()) };
                return payload.len() as i32;
            }
            Ok(Event::Connected { tx, .. }) => c.tx = Some(tx),
            Ok(Event::LargeAcked { .. }) => {}
            Ok(Event::Disconnected { .. }) | Err(TryRecvError::Disconnected) => {
                return X2_DISCONNECTED;
            }
            Err(TryRecvError::Empty) => return X2_EMPTY,
        }
    }
}

/// buf의 len 바이트를 메시지 하나로 보낸다. channel은 `Channel` 선언 순서(0 Ordered, 1 Unordered, 2 Unreliable, 3 Large, 4 Fragment)다.
/// `X2_OK`, `X2_DISCONNECTED`, `X2_BAD_CHANNEL`, `X2_NOT_CONNECTED`, `X2_TOO_LARGE` 가운데 하나를 돌려준다.
///
/// # Safety
/// `c`는 `x2_connect`가 돌려준 값이고 아직 닫지 않았어야 한다. `buf`는 `len` 바이트를 읽을 수 있어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn x2_send(c: *mut Client, channel: u32, buf: *const u8, len: usize) -> i32 {
    let c = unsafe { &*c };
    let channel = match channel {
        0 => Channel::Ordered,
        1 => Channel::Unordered,
        2 => Channel::Unreliable,
        3 => Channel::Large,
        4 => Channel::Fragment,
        _ => return X2_BAD_CHANNEL,
    };
    let Some(tx) = &c.tx else {
        return X2_NOT_CONNECTED;
    };
    let payload = Bytes::copy_from_slice(unsafe { std::slice::from_raw_parts(buf, len) });
    match tx.send_now(channel, payload) {
        Ok(()) => X2_OK,
        Err(Error::TooLarge) => X2_TOO_LARGE,
        Err(_) => X2_DISCONNECTED,
    }
}

/// disconnect를 보내고 connect가 끝나기를 기다린 뒤 런타임을 정리한다.
///
/// # Safety
/// `c`는 `x2_connect`가 돌려준 값이고, 한 번만 닫는다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn x2_close(c: *mut Client) {
    let Client {
        runtime,
        stop,
        conn,
        ..
    } = *unsafe { Box::from_raw(c) };
    let _ = stop.send(());
    let _ = runtime.block_on(conn);
}
