//! node 바이너리. 게임을 x2의 node 프로세스에 넘긴다(docs/adr/0015).

fn main() -> x2::error::Result<()> {
    x2::node::run(x2_game::visualizer::Visualizer)
}
