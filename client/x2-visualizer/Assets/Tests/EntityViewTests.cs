using NUnit.Framework;
using X2.Visualizer;

public class EntityViewTests
{
    /// tick에 (x, y)에 있다는 구역 0의 EntityState
    static X2.EntityState State(ulong tick, float x, float y) => new() { Update = new X2.Update { Tick = tick, X = x, Y = y } };

    [Test]
    public void OutOfOrderAndDuplicateDespawnsKeepLiveIdsInTheGaps()
    {
        var gone = new Despawned();
        foreach (uint id in new[] { 0u, 4u, 2u, 3u, 3u, uint.MaxValue, uint.MaxValue - 1 })
            gone.Add(id);
        Assert.IsTrue(gone.Contains(0));
        Assert.IsFalse(gone.Contains(1));
        Assert.IsTrue(gone.Contains(2));
        Assert.IsTrue(gone.Contains(3));
        Assert.IsTrue(gone.Contains(4));
        Assert.IsFalse(gone.Contains(5));
        Assert.IsFalse(gone.Contains(uint.MaxValue - 2));
        Assert.IsTrue(gone.Contains(uint.MaxValue - 1));
        Assert.IsTrue(gone.Contains(uint.MaxValue));
    }

    [Test]
    public void OnlyTheGroundWhereAnAttackHitsOrHpDropsLightsForTwoSeconds()
    {
        var map = new MapView(new MapContent { SimTick = 0.1f, AttackTicks = 3, Grounds = {
            new HuntingGround { X0 = 2, Y0 = 2, X1 = 6, Y1 = 6 },
            new HuntingGround { X0 = 10, Y0 = 2, X1 = 14, Y1 = 6 } } });
        var entity = new EntityView(map);
        var player = new Player { Hp = 30, AttackHitAt = 11 };
        entity.Receive(State(10, 5, 5), player, 1);
        Assert.IsFalse(map.Fighting(0, 1));
        entity.Receive(State(11, 5, 5), player, 1.1f);
        Assert.IsTrue(map.Fighting(0, 3));
        Assert.IsFalse(map.Fighting(1, 3));
        entity.Receive(State(12, 11, 5), player, 1.2f);
        Assert.IsFalse(map.Fighting(1, 1.2f));
        player.Hp--;
        entity.Receive(State(13, 14, 6), player, 1.3f);
        Assert.IsFalse(map.Fighting(0, 3.1f));
        Assert.IsTrue(map.Fighting(1, 3.1f));
        Assert.IsFalse(map.Fighting(1, 3.3f));
    }

    [Test]
    public void CancelledPreparationEndsImmediatelyWhileKnockbackInterpolates()
    {
        var entity = new EntityView(TestMap.Create());
        var monster = new Player { Monster = new Monster(), Hp = 30, AttackHitAt = 13 };
        entity.Receive(State(10, 5, 5), monster, 0);
        Assert.Less(entity.LungeDistance(entity.Attacked(0)), 0);

        monster.ClearAttackHitAt();
        monster.Hp = 20;
        entity.Receive(State(11, 5, 6), monster, 0.1f);
        Assert.AreEqual(0f, entity.LungeDistance(entity.Attacked(0.1f)));
        Assert.AreEqual(5f, entity.At(0.1f).y);
        Assert.AreEqual(5.5f, entity.At(0.15f).y, 0.0001f);
        Assert.AreEqual(6f, entity.At(0.2f).y);
    }

    [TestCase(Direction.Down, 0, 1, 2, 3)]
    [TestCase(Direction.Up, 4, 5, 6, 7)]
    [TestCase(Direction.Left, 8, 9, 10, 11)]
    [TestCase(Direction.Right, 12, 13, 14, 15)]
    public void MonsterWalkCyclesInItsFacingColumnAndStopsOnItsFirstFrame(Direction direction, int first, int second, int third, int fourth)
    {
        var entity = new EntityView(TestMap.Create());
        var monster = new Player { Monster = new Monster(), Direction = direction, Facing = direction, Hp = 30 };
        entity.Receive(State(11, 5, 5), monster, 0);
        var walk = entity.Facing;
        CollectionAssert.AreEqual(new[] { first, second, third, fourth, first },
            new[] { walk.WalkFrame(0), walk.WalkFrame(0.125f), walk.WalkFrame(0.25f), walk.WalkFrame(0.375f), walk.WalkFrame(0.5f) });

        monster.Direction = Direction.None;
        entity.Receive(State(12, 5, 5), monster, 0.625f);
        Assert.AreEqual(first, entity.Facing.WalkFrame(0.625f));
    }

    [Test]
    public void OnlyANewerSnapshotWithLowerHpReportsDamage()
    {
        var entity = new EntityView(TestMap.Create());
        bool Receive(ulong tick, uint hp) => entity.Receive(State(tick, 5, 5), new Player { Hp = hp }, 0);

        Assert.IsFalse(Receive(10, 30));
        Assert.IsTrue(Receive(12, 20));
        Assert.IsFalse(Receive(12, 20)); // 같은 상태가 다시 왔다.
        Assert.IsFalse(Receive(11, 10)); // 늦게 온 상태는 HP가 더 낮아도 피해가 아니다.
        Assert.IsFalse(Receive(13, 20));
        Assert.IsTrue(Receive(14, 0));
        Assert.IsFalse(Receive(74, 30)); // 되살아났다.
    }

    [Test]
    public void AHitPlayerBlinksUntilTheServerEndTickEvenWithoutMoreSnapshots()
    {
        var entity = new EntityView(TestMap.Create());
        const ulong hit = 40_000_000_000;
        var hurt = new Player { Hp = 20, InvulnerableUntil = hit + 20 };
        entity.Receive(State(hit, 5, 5), hurt, 0);
        Assert.IsFalse(entity.BodyVisible(0));
        Assert.IsTrue(entity.BodyVisible(0.4f));

        entity.Receive(State(hit + 6, 5, 5), hurt, 0.6f);
        Assert.IsTrue(entity.BodyVisible(0.6f));
        Assert.IsFalse(entity.BodyVisible(0.85f));
        Assert.IsFalse(entity.BodyVisible(1.95f));
        Assert.IsTrue(entity.BodyVisible(2f));
    }

    [Test]
    public void AnOlderWalkArrivingAfterAnAttackKeepsThePositionAndFacing()
    {
        var entity = new EntityView(TestMap.Create());
        // tick 11에 (5, 5)에 서서 오른쪽을 친다.
        entity.Receive(State(11, 5, 5), new Player { Facing = Direction.Right, AttackHitAt = 10, Hp = 100 }, 0);

        // 한 tick 앞선 왼쪽 걸음이 늦게 온다.
        entity.Receive(State(10, 4, 5), new Player { Direction = Direction.Left, Facing = Direction.Left, Hp = 100 }, 0.05f);

        Assert.AreEqual((5f, 5f), entity.At(0.2f));
        Assert.AreEqual(Direction.Right, entity.Facing.Look);
        Assert.IsFalse(entity.Facing.Walking);
        // tick 11에서 반 tick 지나, 공격이 시작된 tick 10에서 1.5 tick 지났다.
        Assert.AreEqual(1.5f, entity.Attacked(0.05f));
    }

    /// sim tick 10개 동안 EntityState를 받지 못한 entity는 관심 범위를 벗어난 것으로 본다. 다시 받으면 아니다.
    [Test]
    public void AnEntityWithoutAStateForTenSimTicksIsStale()
    {
        var entity = new EntityView(TestMap.Create()); // sim tick 0.1초
        entity.Receive(State(10, 5, 5), new Player(), 1);
        Assert.IsFalse(entity.Stale(1.95f));
        Assert.IsTrue(entity.Stale(2.05f));

        entity.Receive(State(21, 5, 5), new Player(), 2.1f);
        Assert.IsFalse(entity.Stale(2.15f));
    }

    /// 같은 EntityState가 gw와 운영자 입구 두 길로 늦게 다시 와도, 그리던 자리에서 받은 위치로 가는 길을 처음부터 다시 그리지 않는다.
    [Test]
    public void AStateOfTheSameTickArrivingTwiceKeepsTheDrawnPath()
    {
        var entity = new EntityView(TestMap.Create()); // sim tick 0.1초
        entity.Receive(State(10, 5, 5), new Player(), 1);
        entity.Receive(State(11, 6, 5), new Player(), 1.1f);
        entity.Receive(State(11, 6, 5), new Player(), 1.15f);
        Assert.AreEqual(6f, entity.At(1.2f).x, 1e-4f);
    }
}
