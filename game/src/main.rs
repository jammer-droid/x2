//! node 바이너리. 게임을 x2의 node 프로세스에 넘긴다(docs/adr/0015).

mod visualizer;

/// tools/protogen이 생성한다. 손으로 고치지 않는다.
mod proto {
    include!("proto/x2.visualizer.rs");
}

fn main() -> x2::error::Result<()> {
    x2::node::run(visualizer::Visualizer)
}
