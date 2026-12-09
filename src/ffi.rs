//! Unity 플러그인용 C 인터페이스. 네트워크 처리는 `client::Session`이 맡는다.
use std::{
    ffi::{CStr, c_char},
    sync::{Arc, Mutex, Weak},
};

use bytes::Bytes;
use tokio::runtime::{Builder, Runtime};

use crate::{
    client::Session,
    error::{Error, Result},
};

// 마지막 Unity 핸들이 닫히면 플러그인 스레드도 끝나야 dylib를 내릴 수 있다.
static RUNTIME: Mutex<Weak<Runtime>> = Mutex::new(Weak::new());

pub struct Client {
    session: Session,
    runtime: Arc<Runtime>,
}

fn runtime() -> Option<Arc<Runtime>> {
    let mut shared = RUNTIME.lock().ok()?;
    if let Some(runtime) = shared.upgrade() {
        return Some(runtime);
    }
    let runtime = Arc::new(
        Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .ok()?,
    );
    *shared = Arc::downgrade(&runtime);
    Some(runtime)
}

const X2_OK: i32 = 0;
const X2_EMPTY: i32 = 0;
const X2_DISCONNECTED: i32 = -1;
const X2_BUF_TOO_SMALL: i32 = -2;
const X2_TOO_LARGE: i32 = -4;
const X2_NOT_SYNCED: i32 = -6;

fn status(result: Result<()>) -> i32 {
    match result {
        Ok(()) => X2_OK,
        Err(Error::TooLarge) => X2_TOO_LARGE,
        Err(_) => X2_DISCONNECTED,
    }
}

// 빈 protobuf(멈춤 입력 등)는 Unity가 null 포인터를 넘길 수도 있다.
unsafe fn content<'a>(buf: *const u8, len: usize) -> &'a [u8] {
    if len == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(buf, len) }
    }
}

/// # Safety
/// `addr`는 NUL로 끝나는 IP:포트 문자열이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn x2_connect(addr: *const c_char) -> *mut Client {
    let open = || {
        let gw = unsafe { CStr::from_ptr(addr) }
            .to_str()
            .ok()?
            .parse()
            .ok()?;
        let runtime = runtime()?;
        let session = runtime.block_on(Session::connect(gw)).ok()?;
        Some(Client { session, runtime })
    };
    open().map_or(std::ptr::null_mut(), |s| Box::into_raw(Box::new(s)))
}

/// # Safety
/// `c`는 열린 세션, `tick`은 쓸 수 있는 포인터여야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn x2_clock(c: *mut Client, tick: *mut u64) -> i32 {
    let Some(clock) = unsafe { &*c }.session.clock() else {
        return X2_NOT_SYNCED;
    };
    unsafe { *tick = clock.tick };
    X2_OK
}

/// # Safety
/// `c`는 열린 세션이고 `buf`에 `cap` 바이트를 쓸 수 있어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn x2_poll(c: *mut Client, buf: *mut u8, cap: usize) -> i32 {
    match unsafe { &mut *c }.session.poll() {
        Ok(Some(msg)) if msg.len() > cap => X2_BUF_TOO_SMALL,
        Ok(Some(msg)) => {
            unsafe { std::ptr::copy_nonoverlapping(msg.as_ptr(), buf, msg.len()) };
            msg.len() as i32
        }
        Ok(None) => X2_EMPTY,
        Err(_) => X2_DISCONNECTED,
    }
}

/// # Safety
/// `c`는 열린 세션, `name`은 NUL로 끝나는 UTF-8, `buf`는 `len` 바이트의 게임 내용이다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn x2_spawn(
    c: *mut Client,
    name: *const c_char,
    x: f32,
    y: f32,
    buf: *const u8,
    len: usize,
) -> i32 {
    let name = unsafe { CStr::from_ptr(name) }
        .to_string_lossy()
        .into_owned();
    status(unsafe { &*c }.session.spawn(
        name,
        x,
        y,
        Bytes::copy_from_slice(unsafe { content(buf, len) }),
    ))
}

/// # Safety
/// `c`는 열린 세션이고 `buf`의 `len` 바이트를 읽을 수 있어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn x2_message(c: *mut Client, id: u32, buf: *const u8, len: usize) -> i32 {
    status(
        unsafe { &*c }
            .session
            .message(id, Bytes::copy_from_slice(unsafe { content(buf, len) })),
    )
}

/// # Safety
/// `c`는 열린 세션, `buf`는 `len` 바이트의 입력 내용이다. 나머지 포인터에는 결과를 쓸 수 있어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn x2_input(
    c: *mut Client,
    buf: *const u8,
    len: usize,
    restart: i32,
    first: *mut u64,
    last: *mut u64,
    progress: *mut f32,
) -> i32 {
    match unsafe { &mut *c }
        .session
        .input(unsafe { content(buf, len) }, restart != 0)
    {
        Ok(Some(frame)) => {
            unsafe {
                *first = frame.first;
                *last = frame.last;
                *progress = frame.progress;
            };
            X2_OK
        }
        Ok(None) => X2_NOT_SYNCED,
        Err(e) => status(Err(e)),
    }
}

/// # Safety
/// `c`는 `x2_connect`가 돌려준 값이고, 한 번만 닫는다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn x2_close(c: *mut Client) {
    let Client { session, runtime } = *unsafe { Box::from_raw(c) };
    let _ = runtime.block_on(session.close());
}
