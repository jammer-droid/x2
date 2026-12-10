using System;
using System.Collections.Generic;
using Google.Protobuf;
using X2.Visualizer;

/// 맵 보기. 받은 맵으로 칸마다 무엇이 어떤 바닥 위에 있는지, 길과 물의 가장자리가 바닥 시트의 배치에서 어느 그림인지,
/// 여러 그림 가운데 어느 것을 고를지, 서버의 걸음으로 어디에 닿는지 답한다. Unity를 모르게 두어 서버와 화면 없이 테스트한다. 그림을 만들어 놓는 것은 답을 받는 쪽이 한다.
public class MapView
{
    // 한 번에 채우는 타일 조각의 한 변(타일). 맵의 한 변을 나눈다.
    public const int Chunk = 25;
    // 길과 물 시트에 그림이 놓인 배치. 그림마다 같은 바닥으로 이어지는 이웃의 비트(Neighbors)이고 -1은 빈 칸이다.
    // Ninja Adventure의 바닥 시트들이 이 배치를 함께 쓴다.
    static readonly int[,] edges =
    {
        { 28, 124, 112, 16, 20, 116, 92, 80, 84, 221, -1 },
        { 31, 255, 241, 17, 23, 247, 223, 209, 215, 119, -1 },
        { 7, 199, 193, 1, 29, 253, 127, 113, 125, 93, 117 },
        { 4, 68, 64, 0, 5, 197, 71, 65, 69, 87, 213 },
        { -1, -1, -1, -1, 21, 245, 95, 81, 85, -1, -1 },
    };
    // 이웃의 비트마다 edges에서 그 그림의 (열, 행). 배치에 없는 비트는 null이다.
    static readonly (int col, int row)?[] cells = new (int, int)?[256];
    // 이웃 여덟 칸. 위부터 시계 방향이고 Neighbors의 비트 순서다.
    static readonly (int x, int y)[] around = { (0, 1), (1, 1), (1, 0), (1, -1), (0, -1), (-1, -1), (-1, 0), (-1, 1) };

    readonly ByteString tiles; // (x, y) 칸의 타일 종류가 y × Width + x번째 바이트다.
    readonly TileSpec[] specs; // 타일 종류마다 그림이 덮는 칸 수와 그 밑에 깔린 바닥, 걸음을 막는지. TileKind 순서다.
    readonly bool[] blocked; // 막힌 칸. (x, y) 칸이 y × Width + x번째다.
    readonly int reach; // 그림이 가장 큰 타일 종류의 한 변(타일)
    readonly float speed, npcSpeed, monsterSpeed;
    public IReadOnlyList<HuntingGround> Grounds { get; }
    readonly float[] fightingUntil;
    readonly float playerSize, npcSize;
    readonly Dictionary<uint, (EntityView entity, float separation, float margin)> bodies = new();
    public uint? Mine { get; private set; }
    bool[] reachable; // 시작 지점에서 걸어 닿는 칸. 처음 흩을 때 채운다.

    static MapView()
    {
        for (int r = 0; r < edges.GetLength(0); r++)
            for (int c = 0; c < edges.GetLength(1); c++)
                if (edges[r, c] >= 0)
                    cells[edges[r, c]] = (c, r);
    }

    public MapView(MapContent content)
    {
        specs = new TileSpec[Enum.GetValues(typeof(TileKind)).Length];
        foreach (var spec in content.Kinds)
        {
            specs[(int)spec.Kind] = spec;
            reach = Math.Max(reach, (int)Math.Max(spec.Width, spec.Height));
        }
        Grounds = content.Grounds;
        fightingUntil = new float[Grounds.Count];
        tiles = content.Tiles;
        Width = (int)content.Width;
        Height = (int)content.Height;
        Start = ((int)content.StartX, (int)content.StartY);
        playerSize = content.PlayerBodySize;
        npcSize = content.NpcBodySize;
        speed = content.Speed;
        npcSpeed = content.NpcSpeed;
        monsterSpeed = content.MonsterSpeed;
        SimTick = content.SimTick;
        AttackTicks = content.AttackTicks;
        Monsters = content.Monsters;
        MaxHp = content.MaxHp;
        ExpSegment = content.ExpSegment;
        blocked = new bool[Width * Height];
        for (int i = 0; i < tiles.Length; i++)
        {
            var spec = specs[tiles[i]];
            uint cells = spec.BlockedCells;
            int width = (int)spec.Width;
            for (int cell = 0; cells != 0; cell++, cells >>= 1)
                if ((cells & 1) != 0)
                    blocked[i + cell / width * Width + cell % width] = true;
        }
    }

    /// 맵에 적힌 가로세로 칸 수. 월드 끝이기도 하다.
    public int Width { get; }
    public int Height { get; }
    /// 맵에 적힌 시작 지점
    public (int x, int y) Start { get; }
    /// 맵에 실려 온 서버의 sim tick 길이(초)
    public float SimTick { get; }
    /// 공격이 닿은 뒤 이어지는 tick 수.
    public uint AttackTicks { get; }
    public IReadOnlyList<MonsterSpec> Monsters { get; }
    /// 맵에 실려 온 서버의 가득 찬 HP. HP 막대가 이것에 대한 비율이다.
    public uint MaxHp { get; }
    public uint ExpSegment { get; }

    /// direction 쪽으로 한 칸 가는 (x, y)의 변화. 서버의 toward(game/src/visualizer.rs)를 옮긴 것이고, None이면 가지 않는다.
    public static (float dx, float dy) Toward(Direction direction) => direction switch
    {
        Direction.Up => (0f, 1f),
        Direction.Down => (0f, -1f),
        Direction.Left => (-1f, 0f),
        Direction.Right => (1f, 0f),
        _ => (0f, 0f),
    };

    public void SetMine(uint id)
    {
        Mine = id;
        Forget(id); // 첫 상태가 Spawned보다 먼저 왔을 수 있다.
    }

    internal void Track(uint id, EntityView entity, Player player)
    {
        if (id == Mine) return;
        (float size, float pace) = player.KindCase switch
        {
            Player.KindOneofCase.None => (playerSize, speed),
            Player.KindOneofCase.Npc => (npcSize, npcSpeed),
            Player.KindOneofCase.Monster => (Monsters[(int)player.Monster.Species].BodySize, monsterSpeed),
            _ => default,
        };
        if (size > 0)
            bodies[id] = (entity, (playerSize + size) * 0.5f, pace * SimTick);
    }

    public void Forget(uint id) => bodies.Remove(id);

    /// game/src/movement.rs의 try_step처럼 다른 캐릭터의 최신 위치에서 몸과 한 걸음 여유를 검사한다.
    public (float x, float y) Step(float x, float y, Direction direction)
    {
        var (dx, dy) = Toward(direction);
        float nx = Math.Clamp(x + dx * speed * SimTick, 0, Width), ny = Math.Clamp(y + dy * speed * SimTick, 0, Height);
        if ((nx == x && ny == y) || blocked[Cell(nx, ny)])
            return (x, y);
        foreach (var (id, body) in bodies)
        {
            var (ox, oy) = body.entity.LatestPosition;
            float approach = dx * (ox - x) + dy * (oy - y);
            bool overlapped = Math.Max(Math.Abs(x - ox), Math.Abs(y - oy)) < body.separation;
            if (overlapped ? approach > 0 || (approach == 0 && Mine > id)
                : approach > 0 && Math.Max(Math.Abs(nx - ox), Math.Abs(ny - oy)) < body.separation + body.margin)
                return (x, y);
        }
        return (nx, ny);
    }

    public bool Fighting(int ground, float now) => now < fightingUntil[ground];

    internal void MarkCombat(float x, float y, float at)
    {
        for (int i = 0; i < Grounds.Count; i++)
        {
            var g = Grounds[i];
            if (g.X0 <= x && x <= g.X1 && g.Y0 <= y && y <= g.Y1)
                fightingUntil[i] = Math.Max(fightingUntil[i], at + 2);
        }
    }

    public float SinceAttack(ulong tick, ulong? hitAt, float since) =>
        hitAt is ulong hit ? (long)tick - (long)hit + since : AttackTicks;

    /// tick from에 (x, y)에 있던 것이 from 다음 tick부터 until까지 tick마다 direction으로 한 걸음씩 간 자리.
    /// 걸음 수를 tick을 빼서 구하지 않고 한 tick씩 세어, from이 until 이상이면 0걸음이고 부호 없는 tick이 넘치지 않는다.
    public (float x, float y) Walk(float x, float y, Direction direction, ulong from, ulong until)
    {
        for (var t = from; t < until; t++)
            (x, y) = Step(x, y, direction);
        return (x, y);
    }

    // R2 수열을 이어서 뽑아 한 번에 하나씩 늘려도 월드 전체에 퍼지게 한다.
    long spreadIndex;
    public (float x, float y)[] Spread(int count)
    {
        const double dx = 1 / 1.32471795724474602596, dy = dx * dx;
        reachable ??= Reachable();
        var at = new (float, float)[count];
        for (int n = 0; n < count; spreadIndex++)
        {
            float x = (float)(((0.5 + spreadIndex * dx) % 1) * Width);
            float y = (float)(((0.5 + spreadIndex * dy) % 1) * Height);
            if (reachable[Cell(x, y)]) at[n++] = (x, y);
        }
        return at;
    }

    /// (x, y)에서 radius 안에 고르게 흩은 count개의 서로 다른 자리. 해바라기 씨처럼 안에서부터 황금각만큼 돌며 놓는다.
    /// 월드 밖으로 나간 자리는 월드 끝에 비춰 안으로 들인다. 비춘 자리는 (x, y)에 더 가까워 radius 안에 남는다.
    public (float x, float y)[] Scatter(float x, float y, int count, float radius)
    {
        reachable ??= Reachable();
        var at = new List<(float, float)>(count);
        for (long seeds = count; ; seeds = at.Count == 0 ? seeds * 2 : seeds * count / at.Count + 1)
        {
            at.Clear();
            for (long i = 0; i < seeds && at.Count < count; i++)
            {
                double r = radius * Math.Sqrt((i + 0.5) / seeds), angle = i * Math.PI * (3 - Math.Sqrt(5));
                float px = Fold(x + (float)(r * Math.Cos(angle)), Width), py = Fold(y + (float)(r * Math.Sin(angle)), Height);
                if (reachable[Cell(px, py)])
                    at.Add((px, py));
            }
            if (at.Count == count || seeds >= count * 64L)
                return at.ToArray();
        }
    }

    /// 시작 지점에서 막힌 칸을 지나지 않고 상하좌우로 걸어 닿는 칸들. (x, y) 칸이 y × Width + x번째다.
    bool[] Reachable()
    {
        var reached = new bool[blocked.Length];
        var open = new Stack<int>();
        void Reach(int i)
        {
            if (blocked[i] || reached[i])
                return;
            reached[i] = true;
            open.Push(i);
        }
        Reach(Start.y * Width + Start.x);
        while (open.Count > 0)
        {
            int i = open.Pop(), x = i % Width;
            if (x > 0)
                Reach(i - 1);
            if (x < Width - 1)
                Reach(i + 1);
            if (i >= Width)
                Reach(i - Width);
            if (i + Width < reached.Length)
                Reach(i + Width);
        }
        return reached;
    }

    /// (x, y)가 든 칸의 번호. 월드 끝은 마지막 칸으로 본다.
    int Cell(float x, float y) => Math.Min((int)y, Height - 1) * Width + Math.Min((int)x, Width - 1);

    static float Fold(float v, float max) => v < 0 ? -v : v > max ? 2 * max - v : v;

    public TileSpec Spec(TileKind kind) => specs[(int)kind];

    /// (x, y) 칸에 적힌 타일 종류. 바닥인 종류면 그 위에 얹힌 것이 없다.
    public TileKind Kind(int x, int y) => (TileKind)tiles[y * Width + x];

    /// (x, y) 칸에 깔린 바닥
    public TileKind Ground(int x, int y) => specs[(int)Kind(x, y)].Ground;

    /// (x, y)의 이웃 여덟 칸 가운데 바닥이 (x, y)의 바닥과 같은 칸의 비트. around 순서다.
    /// 대각선 칸은 그 양옆의 두 칸도 같은 바닥일 때만 센다. 맵 밖은 같은 바닥으로 본다.
    public int Neighbors(int x, int y)
    {
        var kind = Ground(x, y);
        int bits = 0;
        for (int i = 0; i < 8; i++)
        {
            int nx = x + around[i].x, ny = y + around[i].y;
            if (nx < 0 || ny < 0 || nx >= Width || ny >= Height || Ground(nx, ny) == kind)
                bits |= 1 << i;
        }
        for (int i = 1; i < 8; i += 2)
            if ((bits & (1 << (i - 1))) == 0 || (bits & (1 << ((i + 1) % 8))) == 0)
                bits &= ~(1 << i);
        return bits;
    }

    /// 이웃의 비트 neighbors에 맞는 그림이 바닥 시트의 배치에서 놓인 (열, 행). Neighbors가 내지 않는 비트는 null이다.
    public static (int col, int row)? Edge(int neighbors) => cells[neighbors];

    /// 범위 (left, bottom)–(right, top)에 그림이 걸치는 조각들. 조각 번호로 양 끝을 넣은 범위이고, 없으면 x0 > x1이거나 y0 > y1이다.
    /// 큰 것은 놓인 칸에서 오른쪽과 위로 뻗으므로, 범위의 왼쪽과 아래로 가장 큰 것의 한 변만큼 밖에 놓인 것까지 걸친다.
    public (int x0, int y0, int x1, int y1) Chunks(float left, float bottom, float right, float top) => (
        Math.Max((int)Math.Floor((left - reach) / Chunk), 0),
        Math.Max((int)Math.Floor((bottom - reach) / Chunk), 0),
        Math.Min((int)Math.Floor(right / Chunk), Width / Chunk - 1),
        Math.Min((int)Math.Floor(top / Chunk), Height / Chunk - 1));

    /// 맵 전체에서 칸마다 보이는 타일 종류. (x, y) 칸이 y × Width + x번째다. 한 칸보다 큰 것은 덮는 칸을 모두 차지한다.
    public TileKind[] Visible()
    {
        var kinds = new TileKind[Width * Height];
        // 뒤에서부터 적어, 덮인 칸의 바닥을 큰 것이 덮게 한다.
        for (int i = kinds.Length - 1; i >= 0; i--)
        {
            var spec = specs[tiles[i]];
            for (int dy = 0; dy < spec.Height; dy++)
                for (int dx = 0; dx < spec.Width; dx++)
                    kinds[i + dy * Width + dx] = spec.Kind;
        }
        return kinds;
    }

    /// 칸마다 정해진 난수. 같은 종류의 그림 가운데 하나를 고를 때 쓰고, 같은 칸은 늘 같은 그림이다.
    public static uint Hash(int x, int y)
    {
        uint h = (uint)x * 374761393u + (uint)y * 668265263u;
        h = (h ^ (h >> 13)) * 1274126177u;
        return h ^ (h >> 16);
    }
}
