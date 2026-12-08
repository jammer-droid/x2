using System;
using System.Collections.Generic;
using Google.Protobuf;
using X2.Visualizer;

/// 내 플레이어의 클라이언트 예측. 시계 표본과 누른 방향으로 로직 tick을 돌아 보낼 입력을 내고, 서버의 게임 상태로 조정해 그릴 위치를 낸다.
/// Unity를 모르게 두어 서버와 화면 없이 테스트한다. 키를 읽고 입력을 보내고 그리는 것은 X2Client가 한다.
public class Prediction
{
    // 입력에 겹쳐 싣는 최근 tick 수. 사라진 입력의 내용을 다음 입력이 메운다(docs/adr/0018).
    const int Overlap = 3;
    // 걷는 중에는 예측이 서버 위치와 이만큼(칸) 이상 어긋날 때만 고친다.
    const float Tolerance = 0.5f;
    // 예측 기록의 칸 수. 서버 답이 돌아오는 동안 도는 로직 tick 수보다 넉넉하다.
    const int History = 64;
    // [DEBUG-clk] 입력이 앞서는 tick 수에 더하는 여유. 두 번째 실험에서 3으로 바꾼다.
    public const ulong DebugExtraLead = 0;

    readonly MapView view;
    readonly uint id; // 내 entity id
    readonly Action<string> log;
    readonly List<X2.Input> inputs = new(); // Run이 이번에 낸 입력. 다음 Run에 비운다.
    // 받은 게임 상태 가운데 tick이 가장 큰 것의 tick, 방향, 위치, HP. Unreliable이라 순서가 바뀌어 온다.
    (ulong tick, Direction direction, (float x, float y) at, uint hp)? received;
    ulong? logicTick; // 마지막으로 돈 로직 tick의 번호(T). 로직 tick을 시작하기 전에는 null이다.
    ulong ranAt; // T를 돈 hub tick
    ulong confirmed; // 조정에 쓴 가장 늦은 서버 tick. 그 이하의 게임 상태는 쓰지 않는다.
    float progress; // 지금 hub tick 안에서 지난 비율
    ulong attackUntil; // 공격이 끝나는 로직 tick. 그 전에 누른 공격은 무시한다.
    // 로직 tick마다 그 tick의 방향과 예측 위치. tick % History번째 칸에 둔다.
    readonly (ulong tick, Direction direction, (float x, float y) at)[] history = new (ulong, Direction, (float, float))[History];
    // T보다 앞선 tick으로 온 내 서버 상태. tick % History번째 칸에 두었다가 T가 그 tick에 닿으면 조정에 쓴다.
    // History보다 멀리 앞선 것은 두지 않는다. 두면 먼저 닿을 tick의 칸을 덮는다.
    readonly (ulong tick, Direction direction, (float x, float y) at)[] ahead = new (ulong, Direction, (float, float))[History];

    public Prediction(MapView view, uint id, Action<string> log)
    {
        this.view = view;
        this.id = id;
        this.log = log;
    }

    /// 로직 tick을 시작했다. 그 전에는 내 플레이어도 받은 게임 상태로 그린다.
    public bool Running => logicTick != null;

    /// 그릴 위치. 기록[T−1]과 기록[T]의 예측 위치 사이를 지금 hub tick 안에서 지난 비율만큼 이은 자리다.
    /// 죽은 동안은 서버처럼 걷지 않아(game/src/visualizer.rs의 step), 키를 누르고 있어도 받은 위치에 서 있다.
    public (float x, float y) At
    {
        get
        {
            if (received is { hp: 0 } r)
                return r.at;
            var t = logicTick.Value;
            var (x0, y0) = history[(t - 1) % History].at;
            var (x1, y1) = history[t % History].at;
            return (x0 + (x1 - x0) * progress, y0 + (y1 - y0) * progress);
        }
    }

    /// T의 로컬 입력 방향. 보는 쪽과 걷는 그림을 이것으로 정한다.
    public Direction Direction => history[logicTick.Value % History].direction;

    /// 공격이 시작된 뒤 지난 tick 수. 로직 tick으로 센다.
    public float Attacked => view.SinceAttack(logicTick.Value, attackUntil, progress);

    /// 내 플레이어의 Update 하나. player는 그 게임 상태를 푼 것이다. 순서가 바뀌어 와도 tick이 가장 큰 것을 남긴다.
    /// T 이하의 tick이면 같은 tick의 예측과 비교하고(Reconcile), T보다 앞선 tick이면 T가 닿을 때까지 둔다(Run).
    /// 되살아나면 예측을 되살아난 자리에서 다시 시작한다(Run).
    public void Receive(X2.Update update, Player player)
    {
        var at = (update.X, update.Y);
        if (received is not { } r || update.Tick >= r.tick)
        {
            if (received is { hp: 0 } && player.Hp > 0)
                logicTick = null;
            received = (update.Tick, player.Direction, at, player.Hp);
        }
        if (logicTick is ulong t && update.Tick > t)
        {
            // [DEBUG-clk] 서버 상태가 내 로직 tick보다 앞서 왔다.
            log($"[DEBUG-clk] future state n={update.Tick} t={t} ahead={update.Tick - t} server_dir={player.Direction}");
            if (update.Tick - t <= History)
                ahead[update.Tick % History] = (update.Tick, player.Direction, at);
        }
        else
            Reconcile(update.Tick, at, player.Direction);
    }

    /// 공격을 누르면 그 로직 tick부터 공격한다. 공격이 끝나기 전이나 죽어 있을 때 누른 것은 서버도 무시하므로 false다(docs/adr/0023).
    public bool Attack()
    {
        if (logicTick is not ulong t || t < attackUntil || received is { hp: 0 })
            return false;
        attackUntil = t + view.AttackTicks;
        return true;
    }

    /// hub tick now에서 progress만큼 지난 때에 hub tick 경계에 맞춰 로직 tick을 돌고, 그동안 보낼 입력을 낸다.
    /// 로직 tick의 번호는 hub tick보다 앞서고 되돌아가지 않는다. 밀렸으면 연달아 돌고, 뒤로 가야 하면 hub tick이 따라올 때까지 쉰다.
    /// 첫 게임 상태를 받은 뒤에 시작한다. 예측은 받은 tick부터 T까지 받은 방향으로 걸은 자리에서 시작한다.
    /// 서버는 새 입력이 없는 tick에도 직전 방향으로 걷기 때문이다(docs/adr/0018).
    /// 기록 칸 수보다 많이 밀렸으면(frame이 오래 멈췄다 돌아오면) 밀린 tick을 돌지 않고 같은 방법으로 다시 시작한다.
    /// 따라잡아도 조정에 쓸 기록이 남지 않는다. 건너뛴 tick의 입력은 node가 버릴 것이라 내지 않는다.
    public List<X2.Input> Run(ulong now, float progress, float rtt, Direction pressed)
    {
        inputs.Clear();
        this.progress = progress;
        // 입력이 그 tick 전에 권한 node에 닿도록 편도(RTT/2)에 sim tick 하나를 여유로 더한 만큼 앞선다.
        var target = now + (ulong)Math.Ceiling((rtt / 2 + view.SimTick) / view.SimTick) + DebugExtraLead;
        // 앞서는 tick 수가 줄면 target이 T보다 작을 수 있어 뺄셈 대신 덧셈으로 비교한다.
        if (logicTick == null || target > logicTick + History)
        {
            if (received is not { } r)
                return inputs;
            if (logicTick is ulong last)
                log($"restarted prediction tick={target} skipped={target - 1 - last}");
            // 다시 시작하기 전의 기록과 둔 서버 상태는 조정에 쓰지 않는다. 남겨 두면 늦게 온 게임 상태의 tick이 옛 칸과 맞아 조정에 쓰인다.
            Array.Clear(history, 0, History);
            Array.Clear(ahead, 0, History);
            logicTick = target - 1;
            history[(target - 1) % History] = (target - 1, r.direction, view.Walk(r.at.x, r.at.y, r.direction, r.tick, target - 1));
        }
        var from = logicTick.Value;
        while (logicTick < target)
        {
            logicTick++;
            LogicTick(logicTick.Value, pressed);
            ranAt = now;
        }
        // 이번에 돈 tick으로 온 서버 상태 가운데 tick이 가장 큰 하나를 조정에 쓴다. 그 상태가 앞 tick들의 결과를 담고 있다.
        for (var n = logicTick.Value; n > from; n--)
            if (ahead[n % History] is var s && s.tick == n)
            {
                Reconcile(n, s.at, s.direction);
                break;
            }
        // 이 hub tick에 돈 로직 tick이 없으면(앞서는 tick 수가 줄어 쉬는 동안) 기록[T]에 서 있는다.
        // 지난 비율로 이어 그리면 기록[T−1]로 되돌아간다.
        if (ranAt != now)
            this.progress = 1;
        return inputs;
    }

    /// 로직 tick t: 누른 방향으로 입력을 내고, 한 걸음 예측해 기록에 남긴다.
    /// 입력에는 최근 Overlap tick의 방향을 오래된 것부터 싣는다. 시작 전 tick은 기록에 없어 싣지 않는다.
    void LogicTick(ulong t, Direction direction)
    {
        history[t % History] = (t, direction, Step(history[(t - 1) % History].at, direction));
        var input = new X2.Input { Id = id, Tick = t };
        for (var k = t >= Overlap ? t - Overlap + 1 : 0; k <= t; k++)
            if (history[k % History].tick == k)
                input.Contents.Add(new PlayerInput { Direction = history[k % History].direction }.ToByteString());
        inputs.Add(input);
    }

    (float x, float y) Step((float x, float y) p, Direction direction) => view.Step(p.x, p.y, direction);

    /// 서버 위치를 같은 tick n의 예측과 비교한다(조정). 걷는 중에는 Tolerance 이상 어긋날 때만,
    /// 지금 내 입력과 서버 게임 상태의 방향이 모두 멈춤이면 조금이라도 어긋나면 고친다.
    /// 고칠 때는 n의 위치를 서버 값으로 바꾸고 기록된 n 뒤의 방향으로 다시 걷는다. 그리는 위치는 바로 새 위치다.
    /// 기록에 없는 tick(시작 전, 이미 조정에 쓴 tick 이하)은 쓰지 않는다. 죽은 동안은 예측을 그리지 않아(At) 고치지 않는다.
    void Reconcile(ulong n, (float x, float y) server, Direction serverDirection)
    {
        if (logicTick is not ulong t || n <= confirmed || history[n % History].tick != n || received is { hp: 0 })
            return;
        confirmed = n;
        var (px, py) = history[n % History].at;
        var error = MathF.Sqrt((server.x - px) * (server.x - px) + (server.y - py) * (server.y - py));
        var walking = serverDirection != Direction.None || history[t % History].direction != Direction.None;
        if (walking ? error < Tolerance : error == 0)
            return;
        // [DEBUG-clk] 고칠 때 그 tick의 내 방향과 서버 방향, 서버 상태가 온 뒤처짐(t−n)
        log($"[DEBUG-clk] correcting n={n} t={t} lag={t - n} my_dir={history[n % History].direction} server_dir={serverDirection} server=({server.x:F2},{server.y:F2}) predicted=({px:F2},{py:F2})");
        history[n % History].at = server;
        for (var k = n + 1; k <= t; k++)
            history[k % History].at = Step(history[(k - 1) % History].at, history[k % History].direction);
        log($"reconciled tick={n} error={error:F2}");
    }
}
