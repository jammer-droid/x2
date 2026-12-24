using System;
using X2.Visualizer;

/// entity 하나를 받은 EntityState로 그리는 값. 그리던 자리에서 받은 위치까지 sim tick 하나 동안 이어 그린다.
/// EntityState는 Unreliable이라 순서가 바뀌어 온다. tick이 가장 큰 것만 받아들여, 그리는 값을 모두 같은 tick에서 낸다.
/// Unity를 모르게 두어 서버와 화면 없이 테스트한다. 그림을 놓는 것은 X2Client가 한다.
public class EntityView
{
    const int BlinkTicks = 4; // 무적인 동안 본체를 숨기거나 보이는 한 구간
    const int StaleTicks = 10; // 이만큼의 sim tick 동안 EntityState가 오지 않으면 관심 범위를 벗어난 것으로 본다(docs/specs/world/interest.md).
    readonly MapView view;
    (float x, float y) from, to;
    float at; // to를 받은 시각(초)
    ulong tick; // 받아들인 EntityState의 tick
    ulong? attackHitAt;
    ulong invulnerableUntil; // 그 게임 상태에서 무적이 끝나는 tick
    MonsterSpecies species;

    public EntityView(MapView view) => this.view = view;

    /// to를 담은 구역 번호
    public uint Zone { get; private set; }
    public Facing Facing { get; private set; } = Facing.Down;
    /// HP. 0이면 죽어 있다.
    public uint Hp { get; private set; }
    public uint Exp { get; private set; }
    public (float x, float y) LatestPosition => to;

    /// now(초)에 받은 EntityState. player는 그 게임 상태를 푼 것이다. 받아들인 것보다 tick이 크지 않으면 버린다.
    /// gw와 운영자 입구 두 길로 같은 상태가 겹쳐 와도 하나만 받는다(docs/specs/world/interest.md).
    /// 더 최신인 상태에서 HP가 줄었으면 true다. 되살아나면 되살아난 자리에 바로 놓는다.
    public bool Receive(X2.EntityState state, Player player, float now)
    {
        var u = state.Update;
        if (tick != 0 && u.Tick <= tick)
            return false;
        if (Hp == 0 && player.Hp > 0)
            view.Track(u.Id, this, player);
        else if (Hp > 0 && player.Hp == 0)
            view.Forget(u.Id);
        bool damaged = player.Hp < Hp && u.Tick > tick;
        if (damaged)
            view.MarkCombat(u.X, u.Y, now);
        else if (player.HasAttackHitAt && player.AttackHitAt <= u.Tick && player.AttackHitAt > tick)
            view.MarkCombat(u.X, u.Y, now - (u.Tick - player.AttackHitAt) * view.SimTick);
        from = tick == 0 || (Hp == 0 && player.Hp > 0) ? (u.X, u.Y) : At(now);
        to = (u.X, u.Y);
        at = now;
        tick = u.Tick;
        Zone = state.Zone;
        // 게임 상태의 방향으로 걷는지와 보는 쪽을 정한다. 서 있으면 게임 상태의 보는 쪽을 본다.
        Facing = Facing.Face(player.Direction);
        if (player.Facing != Direction.None)
            Facing = Facing.Toward(player.Facing);
        attackHitAt = player.HasAttackHitAt ? player.AttackHitAt : null;
        if (player.Monster is Monster monster)
            species = monster.Species;
        invulnerableUntil = player.InvulnerableUntil;
        Hp = player.Hp;
        Exp = player.Exp;
        return damaged;
    }

    /// now에 그릴 자리. 다음 위치가 늦게 오면 to에 멈춰 있다.
    public (float x, float y) At(float now)
    {
        var t = Math.Clamp(Since(now), 0, 1);
        return (from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
    }

    /// 닿는 tick에서 지난 시간. 음수면 몬스터가 공격을 준비하고 있다.
    public float Attacked(float now) => view.SinceAttack(tick, attackHitAt, Since(now));

    public float LungeDistance(float attacked)
    {
        var prepare = view.Monsters[(int)species].PrepareTicks;
        if (attacked < 0 && attacked >= -(float)prepare)
            return -0.125f - 0.25f * (1 + attacked / prepare);
        if (attacked <= 0 || attacked >= view.AttackTicks)
            return 0;
        var phase = attacked / view.AttackTicks;
        return Math.Min(phase, 1f - phase);
    }

    /// 무적 끝까지 남은 tick으로 깜박임을 맞춰, 새 상태를 받을 때마다 깜박임이 다시 시작하지 않는다.
    public bool BodyVisible(float now)
    {
        if (Hp == 0 || tick >= invulnerableUntil)
            return Hp > 0;
        var remaining = (invulnerableUntil - tick) - Since(now);
        return remaining <= 0 || (int)Math.Ceiling(remaining / BlinkTicks) % 2 == 0;
    }

    /// now까지 sim tick StaleTicks개 동안 EntityState를 받지 못했다. hub는 관심 범위를 벗어난 entity를 따로 알리지 않는다.
    public bool Stale(float now) => Since(now) >= StaleTicks;

    float Since(float now) => (now - at) / view.SimTick;
}

/// 걷는지와 보는 쪽. 걷는 그림은 보는 쪽 열이고, 공격하는 그림을 보는 쪽 앞에 그린다.
public readonly struct Facing
{
    public static readonly Facing Down = new(Direction.Down, false);
    // 방향마다 걷는 그림에서 그쪽을 보는 열. Direction 순서다.
    static readonly int[] columns = { 0, 1, 0, 2, 3 };
    const float WalkRate = 8; // 초당 걸음 프레임 수

    public readonly Direction Look;
    public readonly bool Walking;

    Facing(Direction look, bool walking)
    {
        Look = look;
        Walking = walking;
    }

    /// direction으로 걷는지와 보는 쪽을 정한다. 서 있으면 보던 쪽을 그대로 본다.
    public Facing Face(Direction direction) =>
        new(direction == Direction.None ? Look : direction, direction != Direction.None);

    /// 걸음과 상관없이 direction 쪽을 본다.
    public Facing Toward(Direction direction) => new(direction, Walking);

    /// now(초)에 그릴 걷는 그림. 보는 쪽의 네 프레임을 돌고, 서면 그 열의 첫 그림을 그린다.
    public int WalkFrame(float now) => columns[(int)Look] * 4 + (Walking ? (int)(now * WalkRate) % 4 : 0);
}
