//! 대기 node가 모자라면 같은 호스트의 process-compose에 node 프로세스를 더 띄우게 한다(docs/adr/0025).

use std::{io, mem};

use serde::Deserialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::watch;
use tracing::{info, warn};
use x2::error::Result;

/// hub 설정의 `[launcher]`. 없으면 hub는 node를 띄우지 않는다.
#[derive(Deserialize)]
pub struct Config {
    addr: String,   // process-compose REST 주소
    standby: u32,   // 늘 띄워 둘 대기 node 수
    max_nodes: u32, // node 프로세스 수 상한. node의 sim tick은 스레드 하나에서 돌아 호스트의 코어 수로 정한다.
}

// process-compose.yaml의 node 프로세스 이름. replica는 `node-0`, `node-1`, ...이다.
const NODE: &str = "node";

pub struct Launcher {
    want: watch::Sender<u32>,
    standby: u32,
    max_nodes: u32,
}

impl Launcher {
    pub fn spawn(config: Config) -> Self {
        let (want, rx) = watch::channel(0);
        tokio::spawn(run(config.addr, rx));
        Self {
            want,
            standby: config.standby,
            max_nodes: config.max_nodes,
        }
    }

    /// 구역을 맡은 node(busy)와 대기 node를 기다리는 자리(vacant)에 대기 node 목표를 더한 만큼 node 프로세스를 바란다.
    pub fn want(&self, busy: u32, vacant: u32) {
        let n = (busy + vacant + self.standby).min(self.max_nodes);
        self.want.send_if_modified(|v| mem::replace(v, n) != n);
    }
}

/// 바라는 수가 바뀔 때마다 node replica를 맞춘다. 한 번에 하나씩 맞춰, 앞서 띄운 node를 다음 목록에서 도는 것으로 센다.
async fn run(addr: String, mut want: watch::Receiver<u32>) {
    // process-compose가 읽는 토큰 파일. hub는 process-compose의 자식이라 같은 환경 변수를 받는다.
    let token = match std::env::var("PC_API_TOKEN_PATH") {
        Ok(path) => match std::fs::read_to_string(&path) {
            Ok(token) => Some(token.trim().to_owned()),
            Err(e) => {
                warn!(path, error = %e, "read process-compose token failed, not launching nodes");
                return;
            }
        },
        Err(_) => None,
    };
    while want.changed().await.is_ok() {
        let n = *want.borrow_and_update();
        if let Err(e) = reconcile(&addr, token.as_deref(), n).await {
            warn!(want = n, error = %e, "launch nodes failed");
        }
    }
}

#[derive(Deserialize)]
struct Processes {
    data: Vec<Process>,
}

#[derive(Deserialize)]
struct Process {
    name: String,
    status: String,
}

async fn reconcile(addr: &str, token: Option<&str>, want: u32) -> Result<()> {
    let list: Processes = serde_json::from_slice(&request(addr, token, "GET", "/processes").await?)
        .map_err(io::Error::other)?;
    let replicas: Vec<Process> = list
        .data
        .into_iter()
        .filter(|p| {
            p.name == NODE
                || p.name
                    .strip_prefix("node-")
                    .is_some_and(|n| n.parse::<u32>().is_ok())
        })
        .collect();
    // 구역을 넘기고 0으로 끝난 node는 Completed로 남고 replica 수에 든다.
    // 같은 이름으로 다시 띄워 replica 목록이 상한을 넘지 않게 하고, 모자랄 때만 replica 수를 늘린다.
    let (done, alive): (Vec<&Process>, Vec<&Process>) =
        replicas.iter().partition(|p| p.status == "Completed");
    let missing = (want as usize).saturating_sub(alive.len());
    if missing == 0 {
        return Ok(());
    }
    let restart = missing.min(done.len());
    for p in &done[..restart] {
        request(addr, token, "POST", &format!("/process/restart/{}", p.name)).await?;
    }
    let add = missing - restart;
    if add > 0 {
        // scale은 그룹 이름이 아니라 replica 이름을 받는다.
        let Some(first) = replicas.first() else {
            return Err(io::Error::other("no node process in process-compose").into());
        };
        let path = format!("/process/scale/{}/{}", first.name, replicas.len() + add);
        request(addr, token, "PATCH", &path).await?;
    }
    info!(want, alive = alive.len(), restart, add, "launched nodes");
    Ok(())
}

/// HTTP/1.0 요청 하나를 보내고 2xx면 본문을 돌려준다. 1.0이라 서버는 본문을 나누지 않고 보낸 뒤 연결을 닫는다.
async fn request(addr: &str, token: Option<&str>, method: &str, path: &str) -> Result<Vec<u8>> {
    let mut stream = TcpStream::connect(addr).await?;
    let token = token
        .map(|t| format!("X-PC-Token-Key: {t}\r\n"))
        .unwrap_or_default();
    stream
        .write_all(format!("{method} {path} HTTP/1.0\r\n{token}\r\n").as_bytes())
        .await?;
    let mut response = Vec::new();
    stream.read_to_end(&mut response).await?;
    let head = response
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| io::Error::other("no http header end"))?;
    // 상태 줄은 "HTTP/1.x 200 OK"다.
    if response.get(9) != Some(&b'2') {
        let status = String::from_utf8_lossy(&response[..head])
            .lines()
            .next()
            .unwrap_or_default()
            .to_owned();
        return Err(io::Error::other(format!("{method} {path}: {status}")).into());
    }
    Ok(response.split_off(head + 4))
}
