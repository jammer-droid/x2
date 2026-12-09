//! 사용: cargo run --bin bots -- <gw IP:포트> <봇 수>
use std::{env, error::Error, net::SocketAddr, process};

use prost::Message;
use tokio::{sync::watch, task::JoinSet};
use x2::{
    client::{Session, is_entity_state},
    proto::{Packet, packet::Body},
};
use x2_game::proto::MapContent;

type Result<T, E = Box<dyn Error + Send + Sync>> = std::result::Result<T, E>;

async fn bot(gw: SocketAddr, index: u16, mut stop: watch::Receiver<()>) -> Result<u64> {
    let mut session = Session::connect(gw).await?;
    let nickname = format!("b{:x}{index:02x}", process::id());
    let mut states = 0;
    loop {
        let packet = tokio::select! {
            packet = session.recv() => packet?,
            _ = stop.changed() => break,
        };
        if is_entity_state(&packet) {
            states += 1;
            continue;
        }
        match Packet::decode(packet)?.body {
            Some(Body::Map(map)) => {
                let map = MapContent::decode(map.content)?;
                // 시작 지점의 광장에서 관찰자가 여러 플레이어를 구별할 수 있게 한다.
                let x = map.start_x as f32 + f32::from(index % 5) - 2.;
                let y = map.start_y as f32 + f32::from(index / 5 % 5) - 2.;
                session.spawn(nickname.clone(), x, y, Default::default())?;
            }
            Some(Body::SpawnRejected(reason)) => {
                return Err(format!("{nickname}: {:?}", reason.reason()).into());
            }
            _ => (),
        }
    }
    session.close().await?;
    Ok(states)
}

#[tokio::main]
async fn main() -> Result<()> {
    let usage = "usage: bots <gw IP:port> <count: 1..256>";
    let mut args = env::args().skip(1);
    let gw = args.next().ok_or(usage)?.parse()?;
    let count: u16 = args.next().ok_or(usage)?.parse()?;
    if !(1..=256).contains(&count) || args.next().is_some() {
        return Err(usage.into());
    }
    let (stop, stopping) = watch::channel(());
    let mut bots = JoinSet::new();
    for index in 0..count {
        bots.spawn(bot(gw, index, stopping.clone()));
    }
    tokio::select! {
        result = bots.join_next() => { result.unwrap()??; }
        signal = tokio::signal::ctrl_c() => signal?,
    }
    drop(stop);
    let mut states = 0;
    while let Some(result) = bots.join_next().await {
        states += result??;
    }
    println!("received EntityState: {states}");
    Ok(())
}
