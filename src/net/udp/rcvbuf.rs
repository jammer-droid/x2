//! 소켓의 수신 버퍼가 얼마나 찼는지. Linux의 `SO_MEMINFO`로 읽는다.
//! 버퍼는 sim tick의 묶음이 닿는 몇 ms 동안만 차서 1초 scrape의 순간값으로는 보이지 않는다.
//! 그래서 받을 때마다 쌓인 바이트를 표본으로 모으고, 초마다 그 초의 최댓값을 낸다.
//! 다른 OS에서는 지표를 내지 않아, 값이 없는 것과 0이 갈린다.

#[cfg(target_os = "linux")]
pub(super) use linux::Rcvbuf;

#[cfg(target_os = "linux")]
mod linux {
    use std::os::fd::AsRawFd;
    use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
    use std::time::Instant;

    use metrics::{Counter, Gauge, counter, gauge};
    use tokio::net::UdpSocket;

    /// `SO_MEMINFO`가 채우는 칸 수(`SK_MEMINFO_VARS`).
    const VARS: usize = libc::SK_MEMINFO_DROPS as usize + 1;

    pub struct Rcvbuf {
        started: Instant,
        second: AtomicU64, // peak가 모으는 초. started 기준이다.
        peak: AtomicU32,
        peak_bytes: Gauge,
        size: Gauge,
        drops: Counter,
    }

    impl Rcvbuf {
        pub fn new(peer_kind: &'static str) -> Self {
            Self {
                started: Instant::now(),
                second: AtomicU64::new(0),
                peak: AtomicU32::new(0),
                peak_bytes: gauge!("rcvbuf_peak_bytes", "link" => peer_kind),
                size: gauge!("rcvbuf_bytes", "link" => peer_kind),
                drops: counter!("rcvbuf_drops_total", "link" => peer_kind),
            }
        }

        /// 지금 수신 큐에 쌓인 바이트(커널이 세는 skb 크기)를 표본으로 더한다. 초가 바뀌었으면 지난 초의 최댓값,
        /// 버퍼 크기, 커널이 버퍼가 차서 버린 datagram의 누계를 낸다.
        pub fn observe(&self, socket: &UdpSocket) {
            let mut info = [0u32; VARS];
            let mut len = size_of_val(&info) as libc::socklen_t;
            // SAFETY: fd는 socket이 쥐고 있고, info와 len은 이 호출 동안 살아 있다.
            if unsafe {
                libc::getsockopt(
                    socket.as_raw_fd(),
                    libc::SOL_SOCKET,
                    libc::SO_MEMINFO,
                    info.as_mut_ptr().cast(),
                    &mut len,
                )
            } != 0
            {
                return;
            }
            let queued = info[libc::SK_MEMINFO_RMEM_ALLOC as usize];
            let second = self.started.elapsed().as_secs();
            if self.second.swap(second, Relaxed) == second {
                self.peak.fetch_max(queued, Relaxed);
                return;
            }
            self.peak_bytes.set(self.peak.swap(queued, Relaxed));
            self.size.set(info[libc::SK_MEMINFO_RCVBUF as usize]);
            self.drops
                .absolute(info[libc::SK_MEMINFO_DROPS as usize].into());
        }
    }
}

#[cfg(not(target_os = "linux"))]
pub(super) struct Rcvbuf;

#[cfg(not(target_os = "linux"))]
impl Rcvbuf {
    pub fn new(_peer_kind: &'static str) -> Self {
        Self
    }

    pub fn observe(&self, _socket: &tokio::net::UdpSocket) {}
}
