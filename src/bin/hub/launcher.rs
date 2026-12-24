//! 대기 node가 모자라면 설정한 방식으로 더 띄운다(docs/specs/world/node-lifecycle.md).

use std::{io, mem, time::Duration};

use serde::Deserialize;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpStream, UnixStream};
use tokio::sync::watch;
use tracing::{info, warn};
use x2::error::Result;

/// hub 설정의 `[launcher]`. 없으면 hub는 node를 띄우지 않는다.
#[derive(Deserialize)]
pub struct Config {
    #[serde(flatten)]
    mode: Mode,
    standby: u32,   // 늘 띄워 둘 대기 node 수
    max_nodes: u32, // node 프로세스 수 상한. node의 sim tick은 스레드 하나에서 돌아 호스트의 코어 수로 정한다.
}

#[derive(Deserialize)]
#[serde(tag = "mode", rename_all = "kebab-case")]
enum Mode {
    ProcessCompose { addr: String },
    Docker { socket: String },
    Nomad { addr: String, job: String },
}

// process-compose.yaml의 node 프로세스 이름. replica는 `node-0`, `node-1`, ...이다.
const NODE: &str = "node";

pub struct Launcher {
    want: watch::Sender<(u32, u32)>,
    standby: u32,
    max_nodes: u32,
}

impl Launcher {
    pub fn spawn(config: Config) -> Self {
        let (want, rx) = watch::channel((0, 0));
        tokio::spawn(run(config.mode, rx));
        Self {
            want,
            standby: config.standby,
            max_nodes: config.max_nodes,
        }
    }

    /// 구역을 맡은 node(busy)와 대기 node를 기다리는 자리(vacant)에 대기 node 목표를 더한 만큼 node 프로세스를 바란다.
    pub fn want(&self, busy: u32, vacant: u32, connected: u32) {
        let target = (busy + vacant + self.standby).min(self.max_nodes);
        let counts = (target, connected);
        self.want
            .send_if_modified(|v| mem::replace(v, counts) != counts);
    }
}

async fn run(mode: Mode, want: watch::Receiver<(u32, u32)>) {
    match mode {
        Mode::ProcessCompose { addr } => {
            let token = match std::env::var_os("PC_API_TOKEN_PATH")
                .map(std::fs::read_to_string)
                .transpose()
            {
                Ok(token) => token,
                Err(e) => {
                    warn!(error = %e, "read process-compose token failed, not launching nodes");
                    return;
                }
            };
            let socket = Socket::Tcp(&addr, token.as_deref().map(str::trim));
            watch_nodes(want, |n| reconcile_processes(socket, n)).await;
        }
        Mode::Docker { socket } => {
            watch_nodes(want, |n| reconcile_containers(Socket::Unix(&socket), n)).await;
        }
        Mode::Nomad { addr, job } => {
            let Ok(mut list) = reqwest::Url::parse(&addr) else {
                warn!(addr, "invalid Nomad address");
                return;
            };
            let mut dispatch = list.clone();
            let Ok(mut path) = dispatch.path_segments_mut() else {
                warn!("Nomad address must have a host");
                return;
            };
            path.clear().extend(["v1", "job", &job, "dispatch"]);
            drop(path);
            list.set_path("/v1/jobs");
            list.query_pairs_mut()
                .append_pair("prefix", &format!("{job}/dispatch-"));
            let client = reqwest::Client::new();
            watch_nodes(want, |n| reconcile_nomad(&client, &list, &dispatch, n)).await;
        }
    }
}

async fn watch_nodes<E: std::fmt::Display, F: Future<Output = Result<(), E>>>(
    mut want: watch::Receiver<(u32, u32)>,
    reconcile: impl Fn(u32) -> F,
) {
    let mut short = false;
    loop {
        // hub 연결이 먼저 끊기면 종료 중인 node도 아직 도는 것으로 보인다. 연결이 모자란 동안만 다시 본다.
        tokio::select! {
            changed = want.changed() => if changed.is_err() { return; },
            _ = tokio::time::sleep(Duration::from_secs(1)), if short => {}
        }
        let (n, connected) = *want.borrow_and_update();
        short = connected < n;
        if let Err(e) = reconcile(n).await {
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

async fn reconcile_processes(socket: Socket<'_>, want: u32) -> Result<()> {
    let list: Processes = serde_json::from_slice(&request(socket, "GET", "/processes").await?)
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
        request(socket, "POST", &format!("/process/restart/{}", p.name)).await?;
    }
    let add = missing - restart;
    if add > 0 {
        // scale은 그룹 이름이 아니라 replica 이름을 받는다.
        let Some(first) = replicas.first() else {
            return Err(io::Error::other("no node process in process-compose").into());
        };
        let path = format!("/process/scale/{}/{}", first.name, replicas.len() + add);
        request(socket, "PATCH", &path).await?;
    }
    info!(want, alive = alive.len(), restart, add, "launched nodes");
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Container {
    id: String,
    state: String,
}

async fn reconcile_containers(socket: Socket<'_>, want: u32) -> Result<()> {
    // filters={"label":["x2.loadtest.node"]}: compose 프로젝트 이름과 관계없이 node만 고른다.
    let path = "/containers/json?all=1&filters=%7B%22label%22%3A%5B%22x2.loadtest.node%22%5D%7D";
    let list: Vec<Container> =
        serde_json::from_slice(&request(socket, "GET", path).await?).map_err(io::Error::other)?;
    let alive = list
        .iter()
        .filter(|c| matches!(c.state.as_str(), "running" | "restarting"))
        .count();
    let mut missing = (want as usize).saturating_sub(alive);
    for c in list
        .iter()
        .filter(|c| matches!(c.state.as_str(), "created" | "exited"))
        .take(missing)
    {
        request(socket, "POST", &format!("/containers/{}/start", c.id)).await?;
        missing -= 1;
    }
    if missing > 0 {
        warn!(want, missing, "not enough node containers");
    }
    Ok(())
}

#[derive(Deserialize)]
struct Child {
    #[serde(rename = "Status")]
    status: String,
}

async fn reconcile_nomad(
    client: &reqwest::Client,
    list: &reqwest::Url,
    dispatch: &reqwest::Url,
    want: u32,
) -> Result<(), reqwest::Error> {
    let children: Vec<Child> = client
        .get(list.clone())
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let alive = children.iter().filter(|c| c.status != "dead").count();
    for _ in alive..want as usize {
        client
            .put(dispatch.clone())
            .header("Content-Type", "application/json")
            .body("{}")
            .send()
            .await?
            .error_for_status()?;
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum Socket<'a> {
    Tcp(&'a str, Option<&'a str>),
    Unix(&'a str),
}

async fn request(socket: Socket<'_>, method: &str, path: &str) -> Result<Vec<u8>> {
    match socket {
        Socket::Tcp(addr, token) => {
            exchange(TcpStream::connect(addr).await?, token, method, path).await
        }
        Socket::Unix(pathname) => {
            exchange(UnixStream::connect(pathname).await?, None, method, path).await
        }
    }
}

/// HTTP/1.0 요청 하나를 보내고 2xx면 본문을 돌려준다. 1.0이라 서버는 본문을 나누지 않고 보낸 뒤 연결을 닫는다.
async fn exchange(
    mut stream: impl AsyncRead + AsyncWrite + Unpin,
    token: Option<&str>,
    method: &str,
    path: &str,
) -> Result<Vec<u8>> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncBufReadExt, BufReader};
    use tokio::net::UnixListener;

    fn engine(dir: &tempfile::TempDir, max_nodes: u32) -> (UnixListener, Launcher) {
        let socket = dir.path().join("docker.sock");
        let engine = UnixListener::bind(&socket).unwrap();
        let config = toml::from_str(&format!(
            "mode = 'docker'\nsocket = '{}'\nstandby = 2\nmax_nodes = {max_nodes}",
            socket.display()
        ))
        .unwrap();
        (engine, Launcher::spawn(config))
    }

    async fn accept(engine: &UnixListener) -> (UnixStream, String) {
        let (mut stream, _) = engine.accept().await.unwrap();
        let line = request_line(&mut BufReader::new(&mut stream)).await;
        (stream, line)
    }

    async fn request_line(reader: &mut BufReader<impl AsyncRead + Unpin>) -> String {
        let mut line = String::new();
        reader.read_line(&mut line).await.unwrap();
        let mut header = String::new();
        while reader.read_line(&mut header).await.unwrap() > 0 && header != "\r\n" {
            header.clear();
        }
        line
    }

    async fn respond(mut stream: impl AsyncWrite + Unpin, body: &str) {
        stream
            .write_all(format!("HTTP/1.0 200 OK\r\n\r\n{body}").as_bytes())
            .await
            .unwrap();
    }

    async fn starts(busy: u32, vacant: u32) -> Vec<String> {
        let dir = tempfile::tempdir_in("/tmp").unwrap();
        let (engine, launcher) = engine(&dir, 8);
        launcher.want(busy, vacant, busy);
        let mut started = Vec::new();
        let mut listed = false;
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                let (stream, line) = accept(&engine).await;
                let mut fields = line.split_whitespace();
                let method = fields.next().unwrap();
                let path = fields.next().unwrap();
                let body = match method {
                    "GET" if listed => break,
                    "GET" => {
                        listed = true;
                        // 다음 목록 요청까지가 첫 목표를 맞추며 보낸 시작 요청이다.
                        launcher.want(0, 7, 0);
                        r#"[{"Id":"a","State":"running"},{"Id":"b","State":"restarting"},
                            {"Id":"c","State":"created"},{"Id":"d","State":"exited"},
                            {"Id":"e","State":"paused"},{"Id":"f","State":"created"}]"#
                    }
                    "POST" => {
                        started.push(
                            path.strip_prefix("/containers/")
                                .unwrap()
                                .strip_suffix("/start")
                                .unwrap()
                                .to_owned(),
                        );
                        ""
                    }
                    _ => panic!("unexpected {method}"),
                };
                respond(stream, body).await;
            }
        })
        .await
        .unwrap();
        started
    }

    #[tokio::test]
    async fn starts_only_the_missing_stopped_containers() {
        let started = starts(1, 1).await;
        assert_eq!(started.len(), 2);
        assert_ne!(started[0], started[1]);
        assert!(
            started
                .iter()
                .all(|id| matches!(id.as_str(), "c" | "d" | "f"))
        );
    }

    #[tokio::test]
    async fn starts_all_available_containers_when_the_pool_is_too_small() {
        let mut started = starts(4, 1).await;
        started.sort();
        assert_eq!(started, ["c", "d", "f"]);
    }

    #[tokio::test]
    async fn dispatches_only_missing_children_after_hub_restart() {
        let api = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let config = toml::from_str(&format!(
            "mode='nomad'\naddr='http://{}'\njob='pool'\nstandby=2\nmax_nodes=8",
            api.local_addr().unwrap()
        ))
        .unwrap();
        let launcher = Launcher::spawn(config);
        launcher.want(0, 1, 0);
        let list = "GET /v1/jobs?prefix=pool%2Fdispatch- HTTP/1.1\r\n";
        let dispatch = "PUT /v1/job/pool/dispatch HTTP/1.1\r\n";
        tokio::time::timeout(Duration::from_secs(3), async {
            for (expected, body) in [
                (
                    list,
                    r#"[{"Status":"running"},{"Status":"pending"},{"Status":"dead"}]"#,
                ),
                (dispatch, "{}"),
                (list, "[]"),
            ] {
                let (mut stream, _) = api.accept().await.unwrap();
                let mut reader = BufReader::new(&mut stream);
                assert_eq!(request_line(&mut reader).await, expected);
                if expected == dispatch {
                    let mut payload = [0; 2];
                    reader.read_exact(&mut payload).await.unwrap();
                    assert_eq!(&payload, b"{}");
                }
                respond(stream, body).await;
            }
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn starts_nothing_when_running_and_restarting_nodes_suffice() {
        assert!(starts(0, 0).await.is_empty());
    }

    #[tokio::test]
    async fn refills_at_cap_after_docker_observes_the_departed_owner_exit() {
        let dir = tempfile::tempdir_in("/tmp").unwrap();
        let (engine, launcher) = engine(&dir, 2);
        let running = r#"[{"Id":"owner","State":"running"},{"Id":"old","State":"running"}]"#;
        tokio::time::timeout(Duration::from_secs(3), async {
            launcher.want(2, 0, 2);
            let (stream, line) = accept(&engine).await;
            assert!(line.starts_with("GET "));
            respond(stream, running).await;

            launcher.want(1, 0, 1);
            let (stream, line) = accept(&engine).await;
            assert!(line.starts_with("GET "));
            respond(stream, running).await;
            let (stream, line) = accept(&engine).await;
            assert!(line.starts_with("GET "));
            respond(
                stream,
                r#"[{"Id":"owner","State":"running"},{"Id":"old","State":"exited"}]"#,
            )
            .await;
            let (stream, line) = accept(&engine).await;
            assert_eq!(line, "POST /containers/old/start HTTP/1.0\r\n");
            respond(stream, "").await;
        })
        .await
        .expect("departed owner was not restarted");
    }
}
