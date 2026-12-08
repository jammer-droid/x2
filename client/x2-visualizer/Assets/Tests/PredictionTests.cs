using System.Collections.Generic;
using System.Linq;
using NUnit.Framework;
using X2.Visualizer;

public class PredictionTests
{
    const uint Me = 7;

    static Prediction Start() => new(TestMap.Create(), Me, _ => { });

    /// 조정이 날 때마다 그 서버 tick을 ticks에 적는 Prediction
    static Prediction Start(List<string> ticks) =>
        new(TestMap.Create(), Me, line =>
        {
            if (line.StartsWith("reconciled "))
                ticks.Add(line.Split(' ')[1]);
        });

    /// tick에 (x, y)에 있다는 Update
    static X2.Update At(ulong tick, float x, float y) => new() { Tick = tick, X = x, Y = y };

    static Player Alive(Direction direction) => new() { Direction = direction, Hp = 100 };

    [Test]
    public void StopsAtTheLatestNpcPositionAndCanWalkOutOfOverlap()
    {
        var map = TestMap.Create();
        var npc = new EntityView(map);
        map.Npcs.Add(npc);
        var deadNpc = new Player { Npc = new Npc() };
        npc.Receive(new X2.EntityState { Update = At(10, 8.25f, 5) }, deadNpc, 0);
        npc.Receive(new X2.EntityState { Update = At(9, 20, 5) }, deadNpc, 0);
        var prediction = new Prediction(map, Me, _ => { });
        prediction.Receive(At(10, 5, 5), Alive(Direction.Right));
        prediction.Run(14, 1, 0, Direction.Right);
        Assert.AreEqual((6f, 5f), prediction.At);

        npc.Receive(new X2.EntityState { Update = At(15, 6.25f, 5) }, deadNpc, 1);
        prediction.Run(15, 1, 0, Direction.Left);
        Assert.AreEqual((5f, 5f), prediction.At);
    }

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

    [Test]
    public void AServerStateAheadOfTheLogicTickReconcilesOnceTheLogicTickReachesIt()
    {
        var reconciled = new List<string>();
        var prediction = Start(reconciled);
        prediction.Receive(At(10, 5, 5), Alive(Direction.None));
        // 로직 tick 11에 오른쪽으로 걸어 (6, 5)를 예측한다.
        prediction.Run(10, 1, 0, Direction.Right);

        // 서버는 tick 12에 (5, 5)다. 로직 tick이 아직 11이라 비교할 예측이 없다.
        prediction.Receive(At(12, 5, 5), Alive(Direction.Right));
        Assert.IsEmpty(reconciled);
        Assert.AreEqual((6f, 5f), prediction.At);

        // 로직 tick 12–13을 돌면 tick 12의 예측 (7, 5)를 (5, 5)로 고치고 tick 13을 다시 걷는다.
        prediction.Run(12, 1, 0, Direction.Right);

        Assert.AreEqual(new[] { "tick=12" }, reconciled);
        Assert.AreEqual((6f, 5f), prediction.At);
    }

    [Test]
    public void ServerStatesAheadOnConsecutiveTicksEachReconcileAsTheLogicTickReachesThem()
    {
        var reconciled = new List<string>();
        var prediction = Start(reconciled);
        prediction.Receive(At(10, 5, 5), Alive(Direction.None));
        prediction.Run(10, 1, 0, Direction.Right);
        prediction.Receive(At(12, 5, 5), Alive(Direction.Right));
        prediction.Receive(At(13, 3, 5), Alive(Direction.Right));

        // 로직 tick 12: 예측 (7, 5)를 (5, 5)로 고친다.
        prediction.Run(11, 1, 0, Direction.Right);
        Assert.AreEqual(new[] { "tick=12" }, reconciled);
        Assert.AreEqual((5f, 5f), prediction.At);

        // 로직 tick 13: 고친 자리에서 걸은 예측 (6, 5)를 (3, 5)로 고친다.
        prediction.Run(12, 1, 0, Direction.Right);
        Assert.AreEqual(new[] { "tick=12", "tick=13" }, reconciled);
        Assert.AreEqual((3f, 5f), prediction.At);
    }

    [Test]
    public void WhenTheLogicTickPassesSeveralServerStatesAtOnceOnlyTheLatestReconciles()
    {
        var reconciled = new List<string>();
        var prediction = Start(reconciled);
        prediction.Receive(At(10, 5, 5), Alive(Direction.None));
        prediction.Run(10, 1, 0, Direction.Right);
        prediction.Receive(At(12, 20, 5), Alive(Direction.Right));
        prediction.Receive(At(13, 30, 5), Alive(Direction.Right));
        prediction.Receive(At(14, 5, 5), Alive(Direction.Right));

        // 로직 tick 12–14를 한 번에 돈다.
        prediction.Run(13, 1, 0, Direction.Right);

        Assert.AreEqual(new[] { "tick=14" }, reconciled);
        Assert.AreEqual((5f, 5f), prediction.At);
    }

    [Test]
    public void AServerStateAheadThatMatchesThePredictionDoesNotReconcile()
    {
        var reconciled = new List<string>();
        var prediction = Start(reconciled);
        prediction.Receive(At(10, 5, 5), Alive(Direction.None));
        prediction.Run(10, 1, 0, Direction.Right);
        prediction.Receive(At(12, 7, 5), Alive(Direction.Right));

        prediction.Run(11, 1, 0, Direction.Right);

        Assert.IsEmpty(reconciled);
        Assert.AreEqual((7f, 5f), prediction.At);
    }

    [Test]
    public void AServerStateHeldBeforeARestartDoesNotReconcileAfterIt()
    {
        var reconciled = new List<string>();
        var prediction = Start(reconciled);
        prediction.Receive(At(10, 5, 5), Alive(Direction.None));
        prediction.Run(10, 1, 0, Direction.Right);
        // tick 20의 서버 상태를 둔 뒤 tick 21에 죽고 tick 22에 (40, 40)에서 되살아난다.
        prediction.Receive(At(20, 5, 5), Alive(Direction.Right));
        prediction.Receive(At(21, 5, 5), new Player { Direction = Direction.None, Hp = 0 });
        prediction.Receive(At(22, 40, 40), Alive(Direction.None));

        // 되살아난 자리에서 다시 시작해 서 있는 채로 로직 tick 18–20을 돈다.
        for (ulong now = 17; now <= 19; now++)
            prediction.Run(now, 1, 0, Direction.None);

        Assert.IsEmpty(reconciled);
        Assert.AreEqual((40f, 40f), prediction.At);
    }

    [Test]
    public void AServerStateFurtherAheadThanTheHistoryDoesNotReplaceANearerOne()
    {
        var reconciled = new List<string>();
        var prediction = Start(reconciled);
        prediction.Receive(At(10, 5, 5), Alive(Direction.None));
        prediction.Run(10, 1, 0, Direction.Right);
        prediction.Receive(At(12, 5, 5), Alive(Direction.Right));
        // tick 76은 tick 12와 같은 칸(76 % 64)이다.
        prediction.Receive(At(76, 0, 0), Alive(Direction.Right));

        prediction.Run(11, 1, 0, Direction.Right);

        Assert.AreEqual(new[] { "tick=12" }, reconciled);
    }

    [Test]
    public void TheSameServerStateAheadArrivingTwiceReconcilesOnce()
    {
        var reconciled = new List<string>();
        var prediction = Start(reconciled);
        prediction.Receive(At(10, 5, 5), Alive(Direction.None));
        prediction.Run(10, 1, 0, Direction.Right);
        prediction.Receive(At(12, 5, 5), Alive(Direction.Right));
        prediction.Receive(At(12, 5, 5), Alive(Direction.Right));

        prediction.Run(11, 1, 0, Direction.Right);
        // 조정에 쓴 뒤에 한 번 더 온다.
        prediction.Receive(At(12, 5, 5), Alive(Direction.Right));
        prediction.Run(12, 1, 0, Direction.Right);

        Assert.AreEqual(new[] { "tick=12" }, reconciled);
        Assert.AreEqual((6f, 5f), prediction.At);
    }
}
