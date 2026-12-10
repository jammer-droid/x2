using X2.Visualizer;

static class TestMap
{
    /// 한 sim tick이 0.1초이고 그동안 한 칸을 가며, 공격이 3 tick 이어진다.
    public static MapView Create(uint size = 64) =>
        new(new MapContent { Width = size, Height = size, Speed = 10, SimTick = 0.1f, AttackTicks = 3,
            NpcSpeed = 2, MonsterSpeed = 1.5f,
            Monsters = { new MonsterSpec { PrepareTicks = 4, MaxHp = 100 } }, MaxHp = 100, PlayerBodySize = 1, NpcBodySize = 2 });
}
