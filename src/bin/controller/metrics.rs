use reqwest::{Client, Url};
use serde::Deserialize;
use std::collections::HashMap;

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
    value: (f64, String),
}
#[derive(Deserialize)]
struct Labels {
    zone: String,
}

pub(super) async fn loads(
    client: &Client,
    url: &Url,
) -> Result<HashMap<u32, u32>, Box<dyn std::error::Error>> {
    let response: Response = client
        .get(url.clone())
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let mut loads = HashMap::with_capacity(response.data.result.len());
    for sample in response.data.result {
        loads.insert(sample.metric.zone.parse()?, sample.value.1.parse()?);
    }
    Ok(loads)
}
