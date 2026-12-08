use super::policy::History;
use reqwest::{Client, Url};
use serde::Deserialize;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Deserialize)]
struct Response {
    data: Vector,
}
#[derive(Deserialize)]
struct Vector {
    result: Vec<Sample>,
}
#[derive(Deserialize)]
struct Sample {
    metric: Labels,
    values: Vec<(f64, String)>,
}
#[derive(Deserialize)]
struct Labels {
    zone: String,
}

pub(super) async fn loads(
    client: &Client,
    url: &Url,
) -> Result<(Duration, History), Box<dyn std::error::Error>> {
    let ms = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as u64;
    let now = Duration::from_millis(ms);
    let mut url = url.clone();
    url.query_pairs_mut()
        .append_pair("time", &format!("{}.{:03}", ms / 1000, ms % 1000));
    let response: Response = client
        .get(url)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let mut loads = History::with_capacity(response.data.result.len());
    for sample in response.data.result {
        // 같은 구역 번호의 소유 node가 교체 중이면 두 시계열을 이어 붙이지 않는다.
        let slot = loads.entry(sample.metric.zone.parse()?);
        match slot {
            std::collections::hash_map::Entry::Vacant(slot) => {
                let mut values = Vec::with_capacity(sample.values.len());
                for (t, n) in sample.values {
                    values.push((
                        Duration::from_millis((t * 1000.).round() as u64),
                        n.parse()?,
                    ));
                }
                slot.insert(values);
            }
            std::collections::hash_map::Entry::Occupied(mut slot) => slot.get_mut().clear(),
        }
    }
    Ok((now, loads))
}
