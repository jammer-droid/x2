using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using Google.Protobuf;
using UnityEngine;
using UnityEngine.InputSystem;
using UnityEngine.Tilemaps;
using UnityEngine.UI;
using X2;
using X2.Visualizer;
using PlayerInput = X2.Visualizer.PlayerInput; // UnityEngine.InputSystem.PlayerInput과 이름이 겹친다.

/// gw에 붙어 맵을 받고, 맵을 그린 뒤에 내 플레이어를 spawn한다. 맵이 올 때까지는 로딩 화면이다.
/// hub 시계에 맞춘 로직 tick마다 WASD로 누르고 있는 방향을 입력으로 보내고, 내 플레이어는 서버 답을 기다리지 않고 예측해 그린다.
/// Space를 누르면 내 플레이어에게 공격 메시지를 보내고 서버 답을 기다리지 않고 공격하는 그림을 그린다.
/// 다른 entity는 받은 EntityState로 그린다. 플레이어는 닌자 캐릭터로 그린다.
/// 다친 entity 위에는 HP 막대를 그리고, 죽은 entity는 되살아날 때까지 숨긴다. 내 플레이어가 되살아나면 그 자리에서 예측을 다시 시작한다.
/// 서버 좌표 (x, y)를 Unity (x, y)에 그대로 놓는다. 서버 좌표 1이 타일 한 칸이다.
/// M을 누르면 월드 전체를 줄여 그린 전체 맵을 화면 위에 켜고 끈다.
public class X2Client : MonoBehaviour
{
    [SerializeField] string gwAddress = "127.0.0.1:9003";
    // 몬스터 말고는 그림이 모두 Ninja Adventure pack(CC0)의 것이다. 칸은 16px이고 칸 사이에 틈이 없다.
    [SerializeField] Texture2D floor, water, nature, house; // 타일 시트: 풀과 길, 물, 나무와 풀꽃, 건물
    [SerializeField] Texture2D plant, ripples, flag; // 움직이는 그림: 꽃, 물결, 깃발. 프레임 4장이 옆으로 놓여 있다.
    // 캐릭터들의 걷는 그림. 칸이 4×4이고, 열은 아래·위·왼쪽·오른쪽을 보는 그림, 행은 걷는 프레임이다.
    // 플레이어는 닌자들 가운데, NPC는 캐릭터들 가운데 id로 하나를 고른다.
    [SerializeField] Texture2D[] characters, ninjas;
    // 몬스터 그림. Tiny Creatures(CC0)의 16×16 한 장이고 오른쪽을 본다. 걷는 프레임과 방향별 그림이 없다.
    [SerializeField] Texture2D monsterPicture;
    // 공격하는 그림. 32×32 프레임 4장이 옆으로 놓여 있고 오른쪽을 친다.
    [SerializeField] Texture2D slash;

    [DllImport("x2")] static extern IntPtr x2_connect(string addr);
    [DllImport("x2")] static extern int x2_poll(IntPtr c, byte[] buf, UIntPtr cap);
    [DllImport("x2")] static extern int x2_send(IntPtr c, uint channel, byte[] buf, UIntPtr len);
    [DllImport("x2")] static extern void x2_close(IntPtr c);
    [DllImport("x2")] static extern int x2_clock(IntPtr c, out ulong tick, out float progress, out float rtt);

    // src/ffi.rs의 반환 상태. 이름과 값을 그대로 옮긴다.
    const int X2_OK = 0;
    const int X2_EMPTY = 0;
    const int X2_DISCONNECTED = -1;
    const int X2_BUF_TOO_SMALL = -2;
    const int X2_NOT_CONNECTED = -3;
    const int X2_TOO_LARGE = -4;
    const int X2_BAD_CHANNEL = -5;
    const int X2_NOT_SYNCED = -6;

    // net의 Channel 선언 순서
    const uint Ordered = 0;
    const uint Unordered = 1;
    const uint Unreliable = 2;
    // 입력에 겹쳐 싣는 최근 tick 수. 사라진 입력의 내용을 다음 입력이 메운다(docs/adr/0018).
    const int Overlap = 3;
    // 걷는 중에는 예측이 서버 위치와 이만큼(칸) 이상 어긋날 때만 고친다.
    const float Tolerance = 0.5f;
    // 예측 기록의 칸 수. 서버 답이 돌아오는 동안 도는 로직 tick 수보다 넉넉하다.
    const int History = 64;
    // 걷는 프레임이 1초에 넘어가는 장 수
    const float WalkRate = 8;
    // HP 막대의 높이(칸). 너비는 entity 그림과 같은 한 칸이다.
    const float BarHeight = 0.15f;
    // 움직이는 타일의 프레임이 1초에 넘어가는 장 수
    const float TileRate = 4;
    // 얹는 그림이 놓인 시트. Plant와 Flag는 프레임 4장이 옆으로 놓인 움직이는 그림이다.
    public enum Sheet { Nature, House, Plant, Flag }
    static readonly (Key key, Direction direction)[] keys =
    {
        (Key.W, Direction.Up), (Key.S, Direction.Down), (Key.A, Direction.Left), (Key.D, Direction.Right),
    };
    // 방향마다 캐릭터 그림에서 그쪽을 보는 열. Direction 순서다.
    static readonly int[] columns = { 0, 1, 0, 2, 3 };
    // 타일 종류마다 전체 맵에 칠하는 색. TileKind 순서다.
    public static readonly Color32[] colors =
    {
        new(173, 188, 58, 255), // 풀
        new(211, 134, 95, 255), // 길
        new(113, 221, 238, 255), // 물
        new(255, 255, 255, 255), // 꽃
        new(173, 188, 58, 255), // 풀포기
        new(140, 165, 50, 255), // 덤불
        new(150, 150, 150, 255), // 바위
        new(70, 125, 60, 255), // 나무
        new(70, 125, 60, 255), // 큰 나무
        new(200, 80, 50, 255), // 집
        new(240, 160, 60, 255), // 가게
        new(245, 215, 150, 255), // 좌판
        new(150, 100, 60, 255), // 통
        new(230, 50, 50, 255), // 깃발
        new(240, 220, 170, 255), // 조각상
        new(200, 50, 60, 255), // 문
    };
    // 타일 종류마다 바닥 위에 얹는 그림들. 시트와 그 안의 (열, 행)이고 TileKind 순서다. 여럿이면 칸마다 하나를 고른다.
    // 그림의 크기는 맵에 실려 온 칸 수다. 바닥인 종류에는 얹는 것이 없다.
    public static readonly (Sheet sheet, int col, int row)[][] pictures =
    {
        Array.Empty<(Sheet, int, int)>(), // 풀
        Array.Empty<(Sheet, int, int)>(), // 길
        Array.Empty<(Sheet, int, int)>(), // 물
        // 꽃은 움직이는 흰 꽃이 절반이고 나머지는 해바라기와 붉은 꽃이다.
        new[] { (Sheet.Plant, 0, 0), (Sheet.Plant, 0, 0), (Sheet.Plant, 0, 0), (Sheet.Nature, 0, 11), (Sheet.Nature, 1, 11), (Sheet.Nature, 3, 11) },
        new[] { (Sheet.Nature, 3, 10), (Sheet.Nature, 4, 10), (Sheet.Nature, 5, 10), (Sheet.Nature, 7, 10), (Sheet.Nature, 9, 10) }, // 풀포기
        new[] { (Sheet.Nature, 1, 10), (Sheet.Nature, 2, 10), (Sheet.Nature, 6, 10) }, // 덤불
        new[] { (Sheet.Nature, 15, 9), (Sheet.Nature, 18, 9) }, // 바위
        new[] { (Sheet.Nature, 0, 0), (Sheet.Nature, 2, 0), (Sheet.Nature, 6, 0), (Sheet.Nature, 16, 0) }, // 나무
        new[] { (Sheet.Nature, 3, 18), (Sheet.Nature, 0, 18), (Sheet.Nature, 9, 18) }, // 큰 나무
        new[] { (Sheet.House, 0, 0), (Sheet.House, 4, 0), (Sheet.House, 8, 0), (Sheet.House, 12, 0) }, // 집
        new[] { (Sheet.House, 16, 0) }, // 가게
        new[] { (Sheet.House, 16, 16), (Sheet.House, 19, 16) }, // 좌판
        new[] { (Sheet.House, 16, 15), (Sheet.House, 17, 15), (Sheet.House, 18, 15) }, // 통
        new[] { (Sheet.Flag, 0, 0) }, // 깃발
        new[] { (Sheet.House, 1, 15) }, // 조각상
        new[] { (Sheet.House, 0, 5) }, // 문
    };

    /// 화면의 entity 하나. 받은 위치로 바로 옮기지 않고, 그리던 자리 from에서 받은 위치 to까지 sim tick 하나 동안 이어 그린다.
    class Entity
    {
        public SpriteRenderer renderer;
        public Image marker; // 전체 맵 위의 점
        public Vector2 from, to;
        public float at; // to를 받은 시각
        public uint zone; // to를 담은 구역 번호
        public Sprite[] walk; // 캐릭터의 걷는 그림. 열 × 4 + 프레임 순서다.
        public int facing; // 보는 쪽의 열
        public Direction look = Direction.Down; // 보는 쪽. 공격하는 그림을 이쪽 앞에 그린다.
        public bool walking;
        public bool monster; // 게임 상태에 몬스터가 있다. 몬스터 그림 한 장을 left대로 좌우로 뒤집어 그린다.
        public bool left; // 마지막으로 왼쪽이나 오른쪽으로 걸은 쪽이 왼쪽이다.
        public SpriteRenderer slash; // 공격하는 그림. 공격하는 동안만 켠다.
        public SpriteRenderer hpBack, hpFill; // HP 막대의 바탕과 남은 HP. 다쳤을 때만 켠다.
        public ulong tick; // 받은 EntityState 가운데 가장 큰 tick
        public ulong attackUntil; // 그 EntityState의 게임 상태에서 공격이 끝나는 tick
        public uint hp; // 그 EntityState의 게임 상태의 HP. 0이면 죽어 있어 숨긴다.
        public uint exp; // 그 EntityState의 게임 상태의 경험치. 내 플레이어의 것을 화면에 적는다.

        /// 걷는지와 보는 쪽을 direction으로 정한다. 서 있으면 보던 쪽을 그대로 본다.
        public void Face(Direction direction)
        {
            walking = direction != Direction.None;
            if (walking)
                Look(direction);
        }

        /// direction 쪽을 본다. 좌우를 보는 쪽은 왼쪽이나 오른쪽을 볼 때만 바뀌어, 위아래를 봐도 그대로다.
        public void Look(Direction direction)
        {
            look = direction;
            facing = columns[(int)direction];
            if (direction is Direction.Left or Direction.Right)
                left = direction == Direction.Left;
        }
    }

    /// 프레임이 도는 타일. 칸마다 다른 때에 시작해 함께 움직이지 않는다.
    class Moving : TileBase
    {
        public Sprite[] frames;

        public override void GetTileData(Vector3Int at, ITilemap tilemap, ref TileData data)
        {
            data.sprite = frames[0];
            data.color = Color.white;
            data.transform = Matrix4x4.identity;
        }

        public override bool GetTileAnimationData(Vector3Int at, ITilemap tilemap, ref TileAnimationData data)
        {
            data.animatedSprites = frames;
            data.animationSpeed = TileRate;
            data.animationStartTime = MapView.Hash(at.x, at.y) % 100 / 100f;
            return true;
        }
    }

    // net의 MAX_LARGE_LEN. 어느 채널로 온 메시지든 담긴다.
    readonly byte[] buf = new byte[1024 * 1024];
    readonly Dictionary<uint, Entity> entities = new();
    readonly List<Direction> held = new(); // 눌려 있는 방향 키. 누른 순서대로다.
    readonly HashSet<Vector2Int> filled = new(); // 타일을 채운 조각의 번호
    IntPtr client;
    MapView view; // 서버가 준 맵. 받기 전에는 null이다.
    bool spawnSent;
    uint? mine; // Spawned로 받은 내 entity id
    ulong attackUntil; // 내 플레이어의 공격이 끝나는 로직 tick. 그 전에 누른 Space는 무시한다.
    // 내 플레이어의 EntityState 가운데 tick이 가장 큰 것의 tick, 게임 상태의 방향, 위치. Unreliable이라 순서가 바뀌어 온다.
    (ulong tick, Direction direction, Vector2 at)? received;
    ulong? logicTick; // 마지막으로 돈 로직 tick의 번호(T). 로직 tick을 시작하기 전에는 null이다.
    ulong ranAt; // T를 돈 hub tick
    ulong confirmed; // 조정에 쓴 가장 늦은 서버 tick. 그 이하의 EntityState는 쓰지 않는다.
    float progress; // 지금 hub tick 안에서 지난 비율
    // 로직 tick마다 그 tick의 방향과 예측 위치. tick % History번째 칸에 둔다.
    readonly (ulong tick, Direction direction, Vector2 at)[] history = new (ulong, Direction, Vector2)[History];
    Camera cam;
    Image loading; // 로딩 화면. 맵을 받으면 끈다.
    Image mapScreen; // 전체 맵 화면. 화면을 어둡게 덮는 바탕이고 M으로 켜고 끈다.
    RawImage fullMap; // 전체 맵 화면 안의 맵 그림. 처음 켤 때 그린다.
    Sprite[][] walks, ninjaWalks; // 캐릭터마다 걷는 그림 16장. 열 × 4 + 프레임 순서다.
    Sprite monsterSprite; // 몬스터 그림 한 장을 다 덮는 그림
    Sprite[] slashes; // 공격하는 그림의 프레임들. 가운데에 놓는다.
    Sprite bar; // HP 막대를 그리는 흰 한 칸. 왼쪽 가운데에 놓아, 가로로 줄이면 오른쪽 끝이 줄어든다.
    Tilemap ground, decor;
    TileBase[] grass; // 풀 바닥의 그림들. 칸마다 하나를 고른다.
    TileBase[] road, lake; // 길과 물의 그림. 이웃의 비트(Neighbors)마다 하나다.
    TileBase ripple; // 물결
    TileBase[][] props; // pictures대로 만든 얹는 그림. 맵을 받으면 만든다.

    void Start()
    {
        cam = Camera.main;
        walks = Array.ConvertAll(characters, Walk);
        ninjaWalks = Array.ConvertAll(ninjas, Walk);
        monsterSprite = Cell(monsterPicture, 0, 0);
        slashes = new Sprite[slash.width / slash.height];
        for (int k = 0; k < slashes.Length; k++)
            slashes[k] = Sprite.Create(slash, new Rect(k * slash.height, 0, slash.height, slash.height), new Vector2(0.5f, 0.5f), 16, 0, SpriteMeshType.FullRect);
        bar = Sprite.Create(Texture2D.whiteTexture, new Rect(0, 0, 4, 4), new Vector2(0, 0.5f), 4);
        var grid = new GameObject("Map").AddComponent<Grid>();
        ground = Layer(grid, "Ground", 0);
        decor = Layer(grid, "Decor", 1);
        // 풀은 절반이 민무늬다.
        var plain = Still(Cell(floor, 0, 12));
        grass = new TileBase[] { plain, plain, plain, plain, Still(Cell(floor, 1, 12)), Still(Cell(floor, 2, 12)), Still(Cell(floor, 3, 12)), Still(Cell(floor, 4, 12)) };
        road = Edged(floor, 0, 7);
        lake = Edged(water, 0, 6);
        ripple = Moves(ripples);
        // UI 레이어. 카메라 앞에 그려 월드를 덮는다.
        var canvas = new GameObject("UI").AddComponent<Canvas>();
        canvas.renderMode = RenderMode.ScreenSpaceCamera;
        canvas.worldCamera = cam;
        canvas.sortingOrder = 3;
        // 전체 맵 화면은 화면을 덮는 어두운 바탕과 그 안에 화면에 맞춘 맵 그림이고, 꺼 둔다. 그림의 가로세로 비는 맵을 받으면 맞춘다.
        mapScreen = Cover<Image>("Full Map", canvas.transform);
        mapScreen.color = new Color(0, 0, 0, 0.6f);
        fullMap = new GameObject("Picture").AddComponent<RawImage>();
        fullMap.transform.SetParent(mapScreen.transform, false);
        fullMap.gameObject.AddComponent<AspectRatioFitter>().aspectMode = AspectRatioFitter.AspectMode.FitInParent;
        mapScreen.gameObject.SetActive(false);
        // 로딩 화면은 화면을 덮는 검은 바탕과 글자다. 전체 맵 화면보다 뒤에 만들어 그 위에 그린다.
        loading = Cover<Image>("Loading", canvas.transform);
        loading.color = Color.black;
        var label = Cover<Text>("Label", loading.transform);
        label.font = Resources.GetBuiltinResource<Font>("LegacyRuntime.ttf");
        label.fontSize = 24;
        label.alignment = TextAnchor.MiddleCenter;
        label.text = "맵을 받는 중";

        client = x2_connect(gwAddress);
        if (client == IntPtr.Zero)
            Debug.LogError($"x2_connect failed: {gwAddress}");
    }

    /// 캐릭터 시트의 걷는 그림 16장. 열 × 4 + 프레임 순서다.
    static Sprite[] Walk(Texture2D sheet)
    {
        var walk = new Sprite[16];
        for (int k = 0; k < 16; k++)
            walk[k] = Cell(sheet, k / 4, k % 4);
        return walk;
    }

    static Tilemap Layer(Grid grid, string name, int order)
    {
        var layer = new GameObject(name, typeof(Tilemap), typeof(TilemapRenderer));
        layer.transform.SetParent(grid.transform);
        layer.GetComponent<TilemapRenderer>().sortingOrder = order;
        return layer.GetComponent<Tilemap>();
    }

    /// parent 위에 놓는 HP 막대 한 겹. 왼쪽 끝이 entity 그림의 왼쪽 끝이고, 가로 크기가 길이다. z가 작을수록 앞에 그린다.
    SpriteRenderer Bar(Transform parent, float z, Color color)
    {
        var layer = new GameObject("hp").AddComponent<SpriteRenderer>();
        layer.transform.SetParent(parent, false);
        layer.transform.localPosition = new Vector3(-0.5f, 0.65f, z);
        layer.transform.localScale = new Vector3(1, BarHeight, 1);
        layer.sprite = bar;
        layer.color = color;
        layer.sortingOrder = 2;
        layer.enabled = false;
        return layer;
    }

    /// parent를 다 덮는 UI 요소
    static T Cover<T>(string name, Transform parent) where T : Graphic
    {
        var graphic = new GameObject(name).AddComponent<T>();
        graphic.transform.SetParent(parent, false);
        graphic.rectTransform.anchorMin = Vector2.zero;
        graphic.rectTransform.anchorMax = Vector2.one;
        graphic.rectTransform.sizeDelta = Vector2.zero;
        return graphic;
    }

    /// 그림 from의 (col, row) 칸에서 오른쪽과 아래로 w×h칸인 그림. row는 위에서부터 센다.
    /// 놓는 자리는 그림의 왼쪽 아래 칸 한가운데여서, 한 칸보다 큰 그림은 놓인 칸에서 오른쪽과 위로 뻗는다.
    static Sprite Cell(Texture2D from, int col, int row, int w = 1, int h = 1) =>
        Sprite.Create(from, new Rect(col * 16, from.height - (row + h) * 16, w * 16, h * 16), new Vector2(0.5f / w, 0.5f / h), 16, 0, SpriteMeshType.FullRect);

    static Tile Still(Sprite sprite)
    {
        var tile = ScriptableObject.CreateInstance<Tile>();
        tile.sprite = sprite;
        return tile;
    }

    /// from에 옆으로 놓인 프레임 4장이 도는 타일
    static Moving Moves(Texture2D from)
    {
        var tile = ScriptableObject.CreateInstance<Moving>();
        tile.frames = new[] { Cell(from, 0, 0), Cell(from, 1, 0), Cell(from, 2, 0), Cell(from, 3, 0) };
        return tile;
    }

    /// 시트 from의 (col, row) 칸부터 바닥 시트의 배치로 놓인 그림들. 이웃의 비트로 찾는다.
    static TileBase[] Edged(Texture2D from, int col, int row)
    {
        var tiles = new TileBase[256];
        for (int near = 0; near < tiles.Length; near++)
            if (MapView.Edge(near) is { } cell)
                tiles[near] = Still(Cell(from, col + cell.col, row + cell.row));
        return tiles;
    }

    /// 타일 종류마다 얹는 그림을 pictures대로 만든다. 그림의 크기가 맵에 실려 오므로 맵을 받은 뒤에 부른다.
    void Props()
    {
        TileBase bloom = Moves(plant), waving = Moves(flag);
        props = new TileBase[pictures.Length][];
        for (int k = 0; k < pictures.Length; k++)
        {
            var spec = view.Spec((TileKind)k);
            props[k] = Array.ConvertAll(pictures[k], p => p.sheet switch
            {
                Sheet.Plant => bloom,
                Sheet.Flag => waving,
                Sheet.Nature => Still(Cell(nature, p.col, p.row, (int)spec.Width, (int)spec.Height)),
                _ => Still(Cell(house, p.col, p.row, (int)spec.Width, (int)spec.Height)),
            });
        }
    }

    void Update()
    {
        if (client == IntPtr.Zero)
            return;
        int n;
        while ((n = x2_poll(client, buf, (UIntPtr)buf.Length)) > X2_EMPTY)
        {
            var packet = Packet.Parser.ParseFrom(buf, 0, n);
            switch (packet.BodyCase)
            {
                case Packet.BodyOneofCase.Map:
                    // 받은 맵으로 얹는 그림과 전체 맵 그림의 가로세로 비를 정하고, 시작 지점 둘레의 타일을 먼저 채우고 로딩 화면을 걷는다.
                    view = new MapView(MapContent.Parser.ParseFrom(packet.Map.Content));
                    Props();
                    fullMap.GetComponent<AspectRatioFitter>().aspectRatio = (float)view.Width / view.Height;
                    cam.transform.position = new Vector3(view.Start.x, view.Start.y, -10);
                    FillAround(new Vector2(view.Start.x, view.Start.y));
                    loading.gameObject.SetActive(false);
                    break;
                case Packet.BodyOneofCase.EntityState:
                    Receive(packet.EntityState);
                    break;
                case Packet.BodyOneofCase.Spawned:
                    mine = packet.Spawned.Id;
                    break;
                case Packet.BodyOneofCase.Despawn:
                    if (entities.Remove(packet.Despawn.Id, out var gone))
                    {
                        Destroy(gone.renderer.gameObject);
                        Destroy(gone.marker.gameObject);
                    }
                    break;
            }
        }
        if (n == X2_DISCONNECTED)
        {
            Debug.LogWarning($"x2_poll: {n}, disconnected from {gwAddress}");
            x2_close(client);
            client = IntPtr.Zero;
            return;
        }
        // 맵을 받기 전에는 게임 화면에 들어가지 않는다(docs/adr/0017).
        if (view == null)
            return;
        if (!spawnSent)
        {
            var spawn = new Packet { Spawn = new Spawn { X = view.Start.x, Y = view.Start.y } }.ToByteArray();
            spawnSent = x2_send(client, Ordered, spawn, (UIntPtr)spawn.Length) == X2_OK;
        }
        ReadKeys();
        RunLogicTicks();
        AttackKey();
        if (Keyboard.current.mKey.wasPressedThisFrame)
        {
            if (fullMap.texture == null)
                fullMap.texture = DrawMap();
            mapScreen.gameObject.SetActive(!mapScreen.gameObject.activeSelf);
        }
        Draw();
    }

    void Receive(EntityState state)
    {
        var u = state.Update;
        var to = new Vector2(u.X, u.Y);
        var player = Player.Parser.ParseFrom(u.State);
        if (!entities.TryGetValue(u.Id, out var e))
        {
            var renderer = new GameObject($"entity {u.Id}").AddComponent<SpriteRenderer>();
            renderer.sortingOrder = 2;
            renderer.transform.position = to;
            // 공격하는 그림은 entity를 따라다니고, 같은 순서에서 카메라 쪽으로 조금 앞에 놓아 entity들 위에 그린다.
            var slash = new GameObject("slash").AddComponent<SpriteRenderer>();
            slash.transform.SetParent(renderer.transform, false);
            slash.sortingOrder = 2;
            slash.enabled = false;
            var marker = new GameObject($"marker {u.Id}").AddComponent<Image>();
            marker.transform.SetParent(fullMap.transform, false);
            marker.rectTransform.sizeDelta = new Vector2(8, 8);
            // 몬스터는 몬스터 그림이고, 플레이어는 닌자 가운데, NPC는 캐릭터 가운데 id로 하나를 고른다.
            var sheets = player.Npc == null && player.Monster == null ? ninjaWalks : walks;
            e = new Entity { renderer = renderer, slash = slash, marker = marker, walk = sheets[u.Id % sheets.Length], monster = player.Monster != null };
            e.hpBack = Bar(renderer.transform, -0.1f, new Color(0, 0, 0, 0.6f));
            e.hpFill = Bar(renderer.transform, -0.2f, Color.red);
            if (e.monster)
                renderer.sprite = monsterSprite;
            entities.Add(u.Id, e);
        }
        e.from = e.renderer.transform.position;
        e.to = to;
        e.at = Time.time;
        e.zone = state.Zone;
        // 게임 상태의 방향으로 걷는지와 보는 쪽을 정한다. 서 있으면 게임 상태의 보는 쪽을 본다. 예측하는 내 플레이어는 로컬 입력의 방향을 따른다(Draw).
        var direction = player.Direction;
        if (u.Id != mine || logicTick == null)
        {
            e.Face(direction);
            if (player.Facing != Direction.None)
                e.Look(player.Facing);
        }
        // 공격과 HP와 경험치는 tick이 가장 큰 EntityState의 것을 그린다. 내 플레이어의 공격은 누른 즉시 따로 그린다(Draw).
        // 되살아나면 죽은 자리에서 이어 그리지 않고 되살아난 자리에 바로 놓는다. 내 플레이어는 예측을 되살아난 자리에서 다시 시작한다(RunLogicTicks).
        if (u.Tick >= e.tick)
        {
            if (e.hp == 0 && player.Hp > 0)
            {
                e.from = to;
                if (u.Id == mine)
                    logicTick = null;
            }
            e.tick = u.Tick;
            e.attackUntil = player.AttackUntil;
            e.hp = player.Hp;
            e.exp = player.Exp;
        }
        if (u.Id == mine)
        {
            if (received is not { } r || u.Tick > r.tick)
                received = (u.Tick, direction, to);
            Reconcile(u.Tick, to, direction);
        }
    }

    /// Space를 누르면 내 플레이어에게 공격 메시지를 Unordered로 보내고, 그 로직 tick부터 공격하는 그림을 그린다(docs/adr/0023).
    /// 공격이 끝나기 전이나 죽어 있을 때 누른 것은 서버도 무시하므로 보내지 않는다. 피해는 예측하지 않는다.
    void AttackKey()
    {
        if (!Keyboard.current.spaceKey.wasPressedThisFrame || mine is not uint id || logicTick is not ulong t || t < attackUntil
            || !entities.TryGetValue(id, out var me) || me.hp == 0)
            return;
        attackUntil = t + view.AttackTicks;
        var content = new MessageContent { Attack = new Attack() }.ToByteString();
        var packet = new Packet { EntityMessage = new EntityMessage { Id = id, Content = content } }.ToByteArray();
        x2_send(client, Unordered, packet, (UIntPtr)packet.Length);
    }

    /// 눌린 방향 키를 누른 순서대로 적는다. 둘 이상 누르고 있으면 마지막에 누른 키를 따르고, 그 키를 떼면 아직 눌린 키로 돌아간다.
    void ReadKeys()
    {
        var keyboard = Keyboard.current;
        foreach (var (key, direction) in keys)
        {
            if (!keyboard[key].isPressed)
                held.Remove(direction);
            else if (!held.Contains(direction))
                held.Add(direction);
        }
    }

    /// hub tick 경계에 맞춰 로직 tick을 돈다. 로직 tick의 번호는 hub tick보다 앞서고 되돌아가지 않는다.
    /// 밀렸으면 연달아 돌고, 뒤로 가야 하면 hub tick이 따라올 때까지 쉰다.
    /// 내 플레이어의 Spawned와 첫 EntityState를 받고 시계를 맞춘 뒤에 시작한다. 예측은 받은 tick부터 T까지 받은 방향으로 걸은 자리에서 시작한다.
    /// 서버는 새 입력이 없는 tick에도 직전 방향으로 걷기 때문이다(docs/adr/0018).
    /// 기록 칸 수보다 많이 밀렸으면(frame이 오래 멈췄다 돌아오면) 밀린 tick을 돌지 않고 같은 방법으로 다시 시작한다.
    /// 따라잡아도 조정에 쓸 기록이 남지 않는다. 건너뛴 tick의 입력은 node가 버릴 것이라 보내지 않는다.
    void RunLogicTicks()
    {
        if (mine is not uint id || x2_clock(client, out var now, out progress, out var rtt) != X2_OK)
            return;
        // 입력이 그 tick 전에 권한 node에 닿도록 편도(RTT/2)에 sim tick 하나를 여유로 더한 만큼 앞선다.
        var target = now + (ulong)Mathf.CeilToInt((rtt / 2 + view.SimTick) / view.SimTick);
        // 앞서는 tick 수가 줄면 target이 T보다 작을 수 있어 뺄셈 대신 덧셈으로 비교한다.
        if (logicTick == null || target > logicTick + History)
        {
            if (received is not { } r)
                return;
            if (logicTick is ulong last)
                Debug.Log($"restarted prediction tick={target} skipped={target - 1 - last}");
            // 다시 시작하기 전의 기록은 조정에 쓰지 않는다. 남겨 두면 늦게 온 EntityState의 tick이 옛 칸과 맞아 조정에 쓰인다.
            Array.Clear(history, 0, History);
            logicTick = target - 1;
            var (x, y) = view.Walk(r.at.x, r.at.y, r.direction, r.tick, target - 1);
            history[(target - 1) % History] = (target - 1, r.direction, new Vector2(x, y));
        }
        while (logicTick < target)
        {
            logicTick++;
            LogicTick(id, logicTick.Value);
            ranAt = now;
        }
        // 이 hub tick에 돈 로직 tick이 없으면(앞서는 tick 수가 줄어 쉬는 동안) 기록[T]에 서 있는다.
        // 지난 비율로 이어 그리면 기록[T−1]로 되돌아간다.
        if (ranAt != now)
            progress = 1;
    }

    /// 로직 tick t: 눌린 키로 방향을 정해 입력을 보내고, 한 걸음 예측해 기록에 남긴다.
    /// 입력에는 최근 Overlap tick의 방향을 오래된 것부터 싣는다. 시작 전 tick은 기록에 없어 싣지 않는다.
    void LogicTick(uint id, ulong t)
    {
        var direction = held.Count > 0 ? held[^1] : Direction.None;
        history[t % History] = (t, direction, Step(history[(t - 1) % History].at, direction));
        var input = new X2.Input { Id = id, Tick = t };
        for (var k = t >= Overlap ? t - Overlap + 1 : 0; k <= t; k++)
            if (history[k % History].tick == k)
                input.Contents.Add(new PlayerInput { Direction = history[k % History].direction }.ToByteString());
        var packet = new Packet { Input = input }.ToByteArray();
        x2_send(client, Unreliable, packet, (UIntPtr)packet.Length);
    }

    Vector2 Step(Vector2 p, Direction direction)
    {
        var (x, y) = view.Step(p.x, p.y, direction);
        return new Vector2(x, y);
    }

    /// 내 플레이어의 서버 위치를 같은 tick n의 예측과 비교한다(조정). 걷는 중에는 Tolerance 이상 어긋날 때만,
    /// 지금 내 입력과 서버 게임 상태의 방향이 모두 멈춤이면 조금이라도 어긋나면 고친다.
    /// 고칠 때는 n의 위치를 서버 값으로 바꾸고 기록된 n 뒤의 방향으로 다시 걷는다. 화면은 그 frame부터 새 위치로 그린다.
    /// 기록에 없는 tick(시작 전, 이미 조정에 쓴 tick 이하)은 쓰지 않는다.
    void Reconcile(ulong n, Vector2 server, Direction serverDirection)
    {
        if (logicTick is not ulong t || n <= confirmed || n > t || history[n % History].tick != n)
            return;
        confirmed = n;
        var error = Vector2.Distance(server, history[n % History].at);
        var walking = serverDirection != Direction.None || history[t % History].direction != Direction.None;
        if (walking ? error < Tolerance : error == 0)
            return;
        history[n % History].at = server;
        for (var k = n + 1; k <= t; k++)
            history[k % History].at = Step(history[(k - 1) % History].at, history[k % History].direction);
        Debug.Log($"reconciled tick={n} error={error:F2}");
    }

    /// entity마다 from에서 to로 이어 그리고, 카메라를 내 플레이어에 맞춘다. 다음 위치가 늦게 오면 to에 멈춰 있다.
    /// 로직 tick을 시작한 뒤의 내 플레이어는 기록[T−1]과 기록[T]의 예측 위치 사이를 지금 hub tick 안에서 지난 비율만큼 이어 그리고,
    /// 보는 쪽과 걷는 그림을 로컬 입력의 방향으로 정한다.
    /// 걷는 동안 보는 쪽의 걷는 프레임을 돌리고, 서 있으면 첫 프레임이다. 몬스터는 한 장을 보는 쪽으로 뒤집기만 한다.
    /// 공격하는 동안 보는 쪽 앞에 공격하는 그림을 그린다. 내 플레이어는 로직 tick으로, 다른 entity는 받은 tick에서 지난 시간으로 센다.
    /// 다쳤으면 위에 남은 HP의 비율만큼 HP 막대를 그리고, 죽었으면 그림과 전체 맵의 점을 모두 숨긴다.
    /// 전체 맵이 켜져 있으면 그 위의 점도 옮긴다. 내 플레이어의 점은 빨갛다.
    void Draw()
    {
        foreach (var (id, e) in entities)
        {
            Vector2 p;
            float attacked; // 공격이 시작된 뒤 지난 tick 수
            if (id == mine && logicTick is ulong t)
            {
                var (_, direction, at) = history[t % History];
                p = Vector2.Lerp(history[(t - 1) % History].at, at, progress);
                e.Face(direction);
                attacked = (long)t - ((long)attackUntil - view.AttackTicks) + progress;
            }
            else
            {
                var since = (Time.time - e.at) / view.SimTick;
                p = Vector2.Lerp(e.from, e.to, since);
                attacked = (long)e.tick - ((long)e.attackUntil - view.AttackTicks) + since;
            }
            e.renderer.transform.position = p;
            if (e.monster)
                e.renderer.flipX = e.left;
            else
                e.renderer.sprite = e.walk[e.facing * 4 + (e.walking ? (int)(Time.time * WalkRate) % 4 : 0)];
            DrawSlash(e, attacked);
            var alive = e.hp > 0;
            e.renderer.enabled = e.marker.enabled = alive;
            e.slash.enabled &= alive;
            e.hpBack.enabled = e.hpFill.enabled = alive && e.hp < view.MaxHp;
            e.hpFill.transform.localScale = new Vector3((float)e.hp / view.MaxHp, BarHeight, 1);
            if (mapScreen.gameObject.activeSelf)
            {
                // 점의 anchor를 맵 그림 안의 비율로 둔다. 화면 크기가 바뀌어도 제자리다.
                e.marker.rectTransform.anchorMin = e.marker.rectTransform.anchorMax = new Vector2(p.x / view.Width, p.y / view.Height);
                e.marker.color = id == mine ? Color.red : Color.white;
            }
            if (id == mine)
            {
                cam.transform.position = new Vector3(p.x, p.y, -10);
                FillAround(p);
            }
        }
    }

    /// 공격이 시작된 뒤 attacked tick이 지났으면 공격하는 그림의 프레임들을 공격하는 동안 차례로 보는 쪽 한 칸 앞에 그리고, 공격하지 않으면 끈다.
    /// 그림은 오른쪽을 쳐서, 보는 쪽으로 돌려 놓는다.
    void DrawSlash(Entity e, float attacked)
    {
        var frame = (int)(attacked / view.AttackTicks * slashes.Length);
        e.slash.enabled = attacked >= 0 && frame < slashes.Length;
        if (!e.slash.enabled)
            return;
        e.slash.sprite = slashes[frame];
        var (dx, dy, angle) = e.look switch
        {
            Direction.Up => (0, 1, 90),
            Direction.Down => (0, -1, -90),
            Direction.Left => (-1, 0, 180),
            _ => (1, 0, 0),
        };
        e.slash.transform.localPosition = new Vector3(dx, dy, -0.1f);
        e.slash.transform.localRotation = Quaternion.Euler(0, 0, angle);
    }

    /// 화면에 걸친 조각 가운데 아직 채우지 않은 것을 채운다. 월드 전체는 타일 백만 칸이라 한 번에 채우지 않는다.
    void FillAround(Vector2 center)
    {
        var half = new Vector2(cam.orthographicSize * cam.aspect, cam.orthographicSize);
        var (x0, y0, x1, y1) = view.Chunks(center.x - half.x, center.y - half.y, center.x + half.x, center.y + half.y);
        for (int cx = x0; cx <= x1; cx++)
            for (int cy = y0; cy <= y1; cy++)
                if (filled.Add(new Vector2Int(cx, cy)))
                    Fill(cx * MapView.Chunk, cy * MapView.Chunk);
    }

    /// (x0, y0)에서 시작하는 조각을 맵의 타일 종류대로 채운다. 칸마다 그 종류의 바닥을 깔고 얹는 그림 가운데 하나를 얹는다.
    void Fill(int x0, int y0)
    {
        var bounds = new BoundsInt(x0, y0, 0, MapView.Chunk, MapView.Chunk, 1);
        var below = new TileBase[MapView.Chunk * MapView.Chunk];
        var above = new TileBase[MapView.Chunk * MapView.Chunk];
        for (int i = 0; i < below.Length; i++)
        {
            int x = x0 + i % MapView.Chunk, y = y0 + i / MapView.Chunk;
            var kind = (int)view.Kind(x, y);
            uint h = MapView.Hash(x, y);
            below[i] = Ground(x, y, h);
            above[i] = props[kind].Length == 0 ? null : props[kind][h % props[kind].Length];
        }
        ground.SetTilesBlock(bounds, below);
        decor.SetTilesBlock(bounds, above);
    }

    /// (x, y) 칸에 깔린 바닥의 그림. 길과 물은 같은 바닥인 이웃 쪽으로 가장자리 없이 이어지는 그림을 고른다.
    /// 사방이 물인 칸에는 드문드문 물결이 인다.
    TileBase Ground(int x, int y, uint h)
    {
        var kind = view.Ground(x, y);
        if (kind == TileKind.Grass)
            return grass[h % grass.Length];
        int near = view.Neighbors(x, y);
        if (kind == TileKind.Road)
            return road[near];
        return near == 255 && h % 6 == 0 ? ripple : lake[near];
    }

    /// 전체 맵 그림. 타일 한 칸이 1px이고 칸마다 보이는 타일 종류의 색이다.
    Texture2D DrawMap()
    {
        var pixels = Array.ConvertAll(view.Visible(), kind => colors[(int)kind]);
        var texture = new Texture2D(view.Width, view.Height);
        texture.SetPixels32(pixels);
        texture.Apply();
        return texture;
    }

    void OnGUI()
    {
        if (mine is uint id && entities.TryGetValue(id, out var e))
            GUI.Label(new Rect(10, 10, 200, 30), $"구역 {e.zone}  경험치 {e.exp}");
    }

    void OnDestroy()
    {
        if (client != IntPtr.Zero)
            x2_close(client);
    }
}
