use std::time::Duration;

pub mod config;
pub mod error;
pub mod ffi;
pub mod log;
pub mod net;
pub mod util;
pub mod visualizer;
pub mod world;

/// sim tick의 길이. hub와 node가 같은 값을 써야 tick 번호가 hub 시각 ÷ `SIM_TICK`으로 맞는다.
pub const SIM_TICK: Duration = Duration::from_millis(50);

/// tools/protogen이 생성한다. 손으로 고치지 않는다.
pub mod proto {
    include!("proto/x2.rs");

    pub mod visualizer {
        include!("proto/x2.visualizer.rs");
    }
}
