//! Unity 플러그인용 C 인터페이스. dylib는 `cargo rustc --lib --release --crate-type cdylib`로 따로 빌드한다.
//! 플러그인 스레드(tokio 런타임)가 `udp::connect`를 돌려 events에 쌓고, Unity 메인 스레드가 `x2_poll`로 꺼낸다.

use std::ffi::{CStr, c_char};
use std::net::SocketAddr;
use std::time::Duration;

use bytes::Bytes;
use tokio::net::UdpSocket;
use tokio::runtime::Runtime;
use tokio::sync::mpsc::error::TryRecvError;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

use crate::error::{Error, Result};
use crate::net::{Channel, Event, PeerSender, udp};

const GW_TIMEOUT: Duration = Duration::from_secs(10);
const GW_NET_TICK: Duration = Duration::from_millis(50);

pub struct Client {
    runtime: Runtime,
    events: mpsc::UnboundedReceiver<Event>,
    tx: Option<PeerSender>, // x2_poll이 Connected를 꺼내면 생긴다.
    stop: oneshot::Sender<()>,
    conn: JoinHandle<Result<()>>,
}

/// gw에 연결을 시작하고 바로 돌아온다. 핸드셰이크는 플러그인 스레드에서 이어진다.
/// 주소를 읽지 못하거나 소켓을 열지 못하면 null을 돌려준다.
///
/// # Safety
/// `addr`는 NUL로 끝나는 문자열이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn x2_connect(addr: *const c_char) -> *mut Client {
    // extern "C"에서 panic하면 프로세스(Unity 에디터)가 abort되므로 실패는 null로 알린다.
    let Some(gw) = unsafe { CStr::from_ptr(addr) }.to_str().ok().and_then(|s| s.parse::<SocketAddr>().ok()) else {
        return std::ptr::null_mut();
    };
    let Ok(runtime) = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build() else {
        return std::ptr::null_mut();
    };
    let Ok(socket) = runtime.block_on(UdpSocket::bind("0.0.0.0:0")) else {
        return std::ptr::null_mut();
    };
    let (events_tx, events) = mpsc::unbounded_channel();
    let (stop, stop_rx) = oneshot::channel::<()>();
    let conn = runtime.spawn(udp::connect(
        socket,
        gw,
        events_tx,
        async {
            let _ = stop_rx.await;
        },
        GW_TIMEOUT,
        GW_NET_TICK,
    ));
    Box::into_raw(Box::new(Client { runtime, events, tx: None, stop, conn }))
}

/// 받은 메시지 하나를 buf에 복사하고 길이를 돌려준다. 기다리지 않는다.
/// 0: 받은 것 없음, -1: 끊김(이후 계속 -1), -2: cap이 메시지보다 작음(그 메시지는 버린다).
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
                    return -2;
                }
                unsafe { std::ptr::copy_nonoverlapping(payload.as_ptr(), buf, payload.len()) };
                return payload.len() as i32;
            }
            Ok(Event::Connected { tx, .. }) => c.tx = Some(tx),
            Ok(Event::Disconnected { .. }) | Err(TryRecvError::Disconnected) => return -1,
            Err(TryRecvError::Empty) => return 0,
        }
    }
}

/// buf의 len 바이트를 메시지 하나로 보낸다. channel은 `Channel` 선언 순서(0 Ordered, 1 Unordered, 2 Unreliable, 3 Large, 4 Fragment)다.
/// 0: 보냄, -1: 끊김, -2: 없는 channel, -3: 아직 연결 안 됨(`x2_poll`이 Connected를 꺼내기 전), -4: 채널의 크기 상한 초과.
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
        _ => return -2,
    };
    let Some(tx) = &c.tx else {
        return -3;
    };
    let payload = Bytes::copy_from_slice(unsafe { std::slice::from_raw_parts(buf, len) });
    match tx.send_now(channel, payload) {
        Ok(()) => 0,
        Err(Error::TooLarge) => -4,
        Err(_) => -1,
    }
}

/// disconnect를 보내고 connect가 끝나기를 기다린 뒤 런타임을 정리한다.
///
/// # Safety
/// `c`는 `x2_connect`가 돌려준 값이고, 한 번만 닫는다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn x2_close(c: *mut Client) {
    let Client { runtime, stop, conn, .. } = *unsafe { Box::from_raw(c) };
    let _ = stop.send(());
    let _ = runtime.block_on(conn);
}
