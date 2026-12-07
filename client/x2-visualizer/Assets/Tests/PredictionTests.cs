using System.Linq;
using NUnit.Framework;
using X2.Visualizer;

public class PredictionTests
{
    const uint Me = 7;

    static Prediction Start() => new(TestMap.Create(), Me, _ => { });

    /// tick에 (x, y)에 있다는 Update
    static X2.Update At(ulong tick, float x, float y) => new() { Tick = tick, X = x, Y = y };

    static Player Alive(Direction direction) => new() { Direction = direction, Hp = 100 };

    [Test]
    public void AfterALongPauseRestartsFromTheServerPositionWithoutSendingTheSkippedTicks()
    {
        var prediction = Start();
        prediction.Receive(At(10, 5, 5), Alive(Direction.Right));
        prediction.Run(10, 0, 0, Direction.Right);

        // 기록 칸 수보다 오래 멈췄다 돌아오면, 서버가 tick 10부터 오른쪽으로 걸어 tick 110에 닿을 자리에서 다시 시작한다.
        var inputs = prediction.Run(110, 0, 0, Direction.Right);

        Assert.AreEqual(new[] { 111ul }, inputs.Select(i => i.Tick).ToArray());
        Assert.AreEqual(Me, inputs[0].Id);
        Assert.AreEqual((105f, 5f), prediction.At);
    }

    [Test]
    public void ReconcilesWithTheLatestServerTickAndIgnoresAnOlderOneArrivingLate()
    {
        var prediction = Start();
        prediction.Receive(At(10, 5, 5), Alive(Direction.None));
        // 로직 tick 11–14에 오른쪽으로 걸어 (9, 5)를 예측한다.
        for (ulong now = 10; now <= 13; now++)
            prediction.Run(now, 1, 0, Direction.Right);

        // 서버는 tick 12에 한 칸 덜 갔다. 예측 (7, 5)를 (6, 5)로 고치고 tick 14까지 다시 걷는다.
        prediction.Receive(At(12, 6, 5), Alive(Direction.Right));
        // 늦게 온 tick 11은 이미 조정에 쓴 tick 12보다 이르다.
        prediction.Receive(At(11, 2, 5), Alive(Direction.Right));

        Assert.AreEqual((8f, 5f), prediction.At);
    }

    [Test]
    public void DeadPlayerStandsWhereItDiedWhileTheKeyIsHeld()
    {
        var prediction = Start();
        prediction.Receive(At(10, 5, 5), Alive(Direction.None));
        // 로직 tick 11–13에 오른쪽으로 걸어 (8, 5)를 예측한 뒤에야 tick 11에 (6, 5)에서 죽었다는 것을 받는다.
        for (ulong now = 10; now <= 12; now++)
            prediction.Run(now, 1, 0, Direction.Right);
        prediction.Receive(At(11, 6, 5), new Player { Direction = Direction.Right, Hp = 0 });

        prediction.Run(13, 1, 0, Direction.Right);
        Assert.AreEqual((6f, 5f), prediction.At);
        // 죽은 동안 오래 멈췄다 돌아와도 걷지 않는다.
        prediction.Run(200, 1, 0, Direction.Right);
        Assert.AreEqual((6f, 5f), prediction.At);
    }

    [Test]
    public void AfterRespawnRestartsAtTheRespawnPosition()
    {
        var prediction = Start();
        prediction.Receive(At(10, 5, 5), Alive(Direction.None));
        prediction.Run(10, 0, 0, Direction.Right);
        prediction.Receive(At(11, 6, 5), new Player { Direction = Direction.Right, Hp = 0 });

        prediction.Receive(At(20, 50, 50), Alive(Direction.None));
        Assert.IsFalse(prediction.Running);
        prediction.Run(20, 0, 0, Direction.Right);

        Assert.AreEqual((50f, 50f), prediction.At);
    }
}
