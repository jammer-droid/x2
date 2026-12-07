using NUnit.Framework;
using X2.Visualizer;

public class EntityViewTests
{
    /// tick에 (x, y)에 있다는 구역 0의 EntityState
    static X2.EntityState State(ulong tick, float x, float y) => new() { Update = new X2.Update { Tick = tick, X = x, Y = y } };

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
        entity.Receive(State(11, 5, 5), new Player { Facing = Direction.Right, AttackUntil = 13, Hp = 100 }, 0);

        // 한 tick 앞선 왼쪽 걸음이 늦게 온다.
        entity.Receive(State(10, 4, 5), new Player { Direction = Direction.Left, Facing = Direction.Left, Hp = 100 }, 0.05f);

        Assert.AreEqual((5f, 5f), entity.At(0.2f));
        Assert.AreEqual(Direction.Right, entity.Facing.Look);
        Assert.IsFalse(entity.Facing.Walking);
        Assert.IsFalse(entity.Facing.Left);
        // tick 11에서 반 tick 지나, 공격이 시작된 tick 10에서 1.5 tick 지났다.
        Assert.AreEqual(1.5f, entity.Attacked(0.05f));
    }
}
