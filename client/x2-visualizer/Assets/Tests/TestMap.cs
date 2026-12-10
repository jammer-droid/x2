using X2.Visualizer;

static class TestMap
{
    /// 1000×1000칸 맵. 한 sim tick이 0.1초이고 그동안 한 칸을 가며, 공격이 3 tick 이어진다.
    public static MapView Create() =>
        new(new MapContent { Width = 1000, Height = 1000, Speed = 10, SimTick = 0.1f, AttackTicks = 3,
            NpcSpeed = 2, MonsterSpeed = 1.5f,
            Monsters = { new MonsterSpec { PrepareTicks = 4, MaxHp = 100 } }, MaxHp = 100, PlayerBodySize = 1, NpcBodySize = 2 });
}
