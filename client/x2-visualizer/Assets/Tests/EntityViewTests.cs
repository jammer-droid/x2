using NUnit.Framework;
using X2.Visualizer;

public class EntityViewTests
{
    /// 한 sim tick이 0.1초이고 공격이 3 tick 이어지는 맵
    static EntityView Start() =>
        new(new MapView(new MapContent { Width = 1000, Height = 1000, Speed = 10, SimTick = 0.1f, AttackTicks = 3, MaxHp = 100 }));

    [Test]
    public void AnOlderWalkArrivingAfterAnAttackKeepsThePositionAndFacing()
    {
        var entity = Start();
        // tick 11에 (5, 5)에 서서 오른쪽을 친다.
        entity.Receive(11, 5, 5, 0, new Player { Facing = Direction.Right, AttackUntil = 13, Hp = 100 }, 0);

        // 한 tick 앞선 왼쪽 걸음이 늦게 온다.
        entity.Receive(10, 4, 5, 0, new Player { Direction = Direction.Left, Facing = Direction.Left, Hp = 100 }, 0.05f);

        Assert.AreEqual((5f, 5f), entity.At(0.2f));
        Assert.AreEqual(Direction.Right, entity.Facing.Look);
        Assert.IsFalse(entity.Facing.Walking);
        Assert.IsFalse(entity.Facing.Left);
        // tick 11에서 반 tick 지나, 공격이 시작된 tick 10에서 1.5 tick 지났다.
        Assert.AreEqual(1.5f, entity.Attacked(0.05f));
    }
}
