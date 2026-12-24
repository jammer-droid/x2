//! node 바이너리. 게임을 x2의 node 프로세스에 넘긴다(docs/specs/architecture.md).

fn main() -> x2::error::Result<()> {
    // 맵을 만드는 시간이 첫 sim tick에 들지 않게 한다.
    std::sync::LazyLock::force(&x2_game::map::BLOCKED);
    x2::node::run(x2_game::visualizer::Visualizer)
}
