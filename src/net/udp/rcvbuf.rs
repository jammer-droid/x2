//! 소켓의 수신 버퍼. UDP 소켓을 여는 프로세스는 버퍼를 키우고(`enlarge`), 서버 프로세스는 Linux에서 그 상태를 `SO_MEMINFO`로 읽어 지표로 낸다(`Rcvbuf`).
//! net tick마다 버퍼 크기와 커널이 버퍼가 차서 버린 datagram의 누계를 낸다. 누계라 tick 사이에 버린 것도 빠지지 않는다.
//! 버퍼가 얼마나 찼는지는 sim tick의 묶음이 닿는 몇 ms 동안만 보여, datagram을 받을 때마다 읽어야 한다.
//! 그 읽기는 datagram마다 시스템 호출을 하나 더해 받는 속도를 늦추므로 feature `rcvbuf-peak`를 켠 진단 빌드에서만 한다(X2-198).
//! Linux 밖에서는 지표를 내지 않아, 값이 없는 것과 0이 갈린다.

#[cfg(unix)]
pub(super) use unix::enlarge;

#[cfg(target_os = "linux")]
pub(super) use linux::Rcvbuf;

#[cfg(unix)]
mod unix {
    use std::io;
    use std::os::fd::AsRawFd;

    use tokio::net::UdpSocket;
    use tracing::warn;

    /// 커널이 잡을 수신 버퍼(바이트). 기본값 212,992에서는 hub의 버퍼가 entity 약 1,900부터 넘쳤고,
    /// 4 MiB에서는 6,378까지 사용률이 20% 아래였다(X2-198). 맥북의 봇 발생기와 Unity도 상태를 entity 수 × 20만큼 받아 같은 크기로 잡는다.
    const RCVBUF: libc::c_int = 4 * 1024 * 1024;

    /// 수신 버퍼를 RCVBUF로 키운다. Linux는 요청을 net.core.rmem_max로 깎은 뒤 두 배로 잡으므로 절반을 요청한다.
    /// macOS는 요청대로 잡고, kern.ipc.maxsockbuf(기본 8 MiB)로 정해지는 한도를 넘는 요청은 거절한다.
    /// 잡힌 크기를 다시 읽어 RCVBUF보다 작으면 알린다. rmem_max가 RCVBUF/2보다 작은 Linux 호스트다.
    pub fn enlarge(socket: &UdpSocket) -> io::Result<()> {
        let fd = socket.as_raw_fd();
        let len = size_of::<libc::c_int>() as libc::socklen_t;
        let requested = if cfg!(target_os = "linux") {
            RCVBUF / 2
        } else {
            RCVBUF
        };
        // SAFETY: fd는 socket이 쥐고 있고, requested는 이 호출 동안 살아 있다.
        if unsafe {
            libc::setsockopt(
                fd,
                libc::SOL_SOCKET,
                libc::SO_RCVBUF,
                (&raw const requested).cast(),
                len,
            )
        } != 0
        {
            return Err(io::Error::last_os_error());
        }
        let (mut got, mut got_len) = (0 as libc::c_int, len);
        // SAFETY: 위와 같고, got과 got_len도 이 호출 동안 살아 있다.
        if unsafe {
            libc::getsockopt(
                fd,
                libc::SOL_SOCKET,
                libc::SO_RCVBUF,
                (&raw mut got).cast(),
                &mut got_len,
            )
        } != 0
        {
            return Err(io::Error::last_os_error());
        }
        if got < RCVBUF {
            warn!(
                got,
                want = RCVBUF,
                "UDP receive buffer capped by net.core.rmem_max"
            );
        }
        Ok(())
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::os::fd::AsRawFd;

    use metrics::{Counter, Gauge, counter, gauge};
    use tokio::net::UdpSocket;

    /// `SO_MEMINFO`가 채우는 칸 수(`SK_MEMINFO_VARS`).
    const VARS: usize = libc::SK_MEMINFO_DROPS as usize + 1;

    /// 소켓의 `SO_MEMINFO`. 읽지 못하면 None이다.
    fn meminfo(socket: &UdpSocket) -> Option<[u32; VARS]> {
        let mut info = [0u32; VARS];
        let mut len = size_of_val(&info) as libc::socklen_t;
        // SAFETY: fd는 socket이 쥐고 있고, info와 len은 이 호출 동안 살아 있다.
        let ok = unsafe {
            libc::getsockopt(
                socket.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_MEMINFO,
                info.as_mut_ptr().cast(),
                &mut len,
            )
        } == 0;
        ok.then_some(info)
    }

    pub struct Rcvbuf {
        size: Gauge,
        drops: Counter,
        #[cfg(feature = "rcvbuf-peak")]
        peak: peak::Peak,
    }

    impl Rcvbuf {
        pub fn new(peer_kind: &'static str) -> Self {
            Self {
                size: gauge!("rcvbuf_bytes", "link" => peer_kind),
                drops: counter!("rcvbuf_drops_total", "link" => peer_kind),
                #[cfg(feature = "rcvbuf-peak")]
                peak: peak::Peak::new(peer_kind),
            }
        }

        /// net tick마다 버퍼 크기와 버린 datagram의 누계를 낸다.
        pub fn tick(&self, socket: &UdpSocket) {
            let Some(info) = meminfo(socket) else { return };
            self.size.set(info[libc::SK_MEMINFO_RCVBUF as usize]);
            self.drops
                .absolute(info[libc::SK_MEMINFO_DROPS as usize].into());
            #[cfg(feature = "rcvbuf-peak")]
            self.peak.sample(info[libc::SK_MEMINFO_RMEM_ALLOC as usize]);
        }

        /// datagram을 받을 때마다 쌓인 바이트를 표본으로 더한다.
        #[cfg(feature = "rcvbuf-peak")]
        pub fn received(&self, socket: &UdpSocket) {
            if let Some(info) = meminfo(socket) {
                self.peak.sample(info[libc::SK_MEMINFO_RMEM_ALLOC as usize]);
            }
        }

        #[cfg(not(feature = "rcvbuf-peak"))]
        pub fn received(&self, _socket: &UdpSocket) {}
    }

    #[cfg(feature = "rcvbuf-peak")]
    mod peak {
        use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
        use std::time::Instant;

        use metrics::{Gauge, gauge};

        /// 한 초 동안 수신 큐에 가장 많이 쌓였던 바이트(커널이 세는 skb 크기).
        pub struct Peak {
            started: Instant,
            second: AtomicU64, // peak가 모으는 초. started 기준이다.
            peak: AtomicU32,
            gauge: Gauge,
        }

        impl Peak {
            pub fn new(peer_kind: &'static str) -> Self {
                Self {
                    started: Instant::now(),
                    second: AtomicU64::new(0),
                    peak: AtomicU32::new(0),
                    gauge: gauge!("rcvbuf_peak_bytes", "link" => peer_kind),
                }
            }

            /// 표본을 더한다. 초가 바뀌었으면 지난 초의 최댓값을 낸다.
            pub fn sample(&self, queued: u32) {
                let second = self.started.elapsed().as_secs();
                if self.second.swap(second, Relaxed) == second {
                    self.peak.fetch_max(queued, Relaxed);
                } else {
                    self.gauge.set(self.peak.swap(queued, Relaxed));
                }
            }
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

    pub fn tick(&self, _socket: &tokio::net::UdpSocket) {}

    pub fn received(&self, _socket: &tokio::net::UdpSocket) {}
}

#[cfg(not(unix))]
pub(super) fn enlarge(_socket: &tokio::net::UdpSocket) -> std::io::Result<()> {
    Ok(())
}
