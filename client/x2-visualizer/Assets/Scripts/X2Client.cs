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
/// WASD로 누르고 있는 방향을 입력으로 보내고, 받은 EntityState로 entity를 그린다.
/// 서버 좌표 (x, y)를 Unity (x, y)에 그대로 놓는다. 서버 좌표 1이 타일 한 칸이다.
/// M을 누르면 월드 전체를 줄여 그린 전체 맵을 화면 위에 켜고 끈다.
public class X2Client : MonoBehaviour
{
    [SerializeField] string gwAddress = "127.0.0.1:9003";
    // 그림은 모두 Ninja Adventure pack(CC0)의 것이다. 칸은 16px이고 칸 사이에 틈이 없다.
    [SerializeField] Texture2D floor, water, nature, house; // 타일 시트: 풀과 길, 물, 나무와 풀꽃, 건물
    [SerializeField] Texture2D plant, ripples, flag; // 움직이는 그림: 꽃, 물결, 깃발. 프레임 4장이 옆으로 놓여 있다.
    // 캐릭터들의 걷는 그림. 칸이 4×4이고, 열은 아래·위·왼쪽·오른쪽을 보는 그림, 행은 걷는 프레임이다.
    [SerializeField] Texture2D[] characters;

    [DllImport("x2")] static extern IntPtr x2_connect(string addr);
    [DllImport("x2")] static extern int x2_poll(IntPtr c, byte[] buf, UIntPtr cap);
    [DllImport("x2")] static extern int x2_send(IntPtr c, uint channel, byte[] buf, UIntPtr len);
    [DllImport("x2")] static extern void x2_close(IntPtr c);

    // src/ffi.rs의 반환 상태. 이름과 값을 그대로 옮긴다.
    const int X2_OK = 0;
    const int X2_EMPTY = 0;
    const int X2_DISCONNECTED = -1;
    const int X2_BUF_TOO_SMALL = -2;
    const int X2_NOT_CONNECTED = -3;
    const int X2_TOO_LARGE = -4;
    const int X2_BAD_CHANNEL = -5;

    // net의 Channel 선언 순서
    const uint Ordered = 0;
    const uint Unreliable = 2;
    // 서버의 SIM_TICK(초)
    const float SimTick = 0.05f;
    // 걷는 프레임이 1초에 넘어가는 장 수
    const float WalkRate = 8;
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
        public bool walking;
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
    uint seq; // 마지막으로 보낸 입력의 번호
    float nextInput; // 다음 입력을 보낼 시각
    Camera cam;
    Image loading; // 로딩 화면. 맵을 받으면 끈다.
    Image mapScreen; // 전체 맵 화면. 화면을 어둡게 덮는 바탕이고 M으로 켜고 끈다.
    RawImage fullMap; // 전체 맵 화면 안의 맵 그림. 처음 켤 때 그린다.
    Sprite[][] walks; // 캐릭터마다 걷는 그림 16장. 열 × 4 + 프레임 순서다.
    Tilemap ground, decor;
    TileBase[] grass; // 풀 바닥의 그림들. 칸마다 하나를 고른다.
    TileBase[] road, lake; // 길과 물의 그림. 이웃의 비트(Neighbors)마다 하나다.
    TileBase ripple; // 물결
    TileBase[][] props; // pictures대로 만든 얹는 그림. 맵을 받으면 만든다.

    void Start()
    {
        cam = Camera.main;
        walks = new Sprite[characters.Length][];
        for (int i = 0; i < walks.Length; i++)
        {
            walks[i] = new Sprite[16];
            for (int k = 0; k < 16; k++)
                walks[i][k] = Cell(characters[i], k / 4, k % 4);
        }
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

    static Tilemap Layer(Grid grid, string name, int order)
    {
        var layer = new GameObject(name, typeof(Tilemap), typeof(TilemapRenderer));
        layer.transform.SetParent(grid.transform);
        layer.GetComponent<TilemapRenderer>().sortingOrder = order;
        return layer.GetComponent<Tilemap>();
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
        SendInput();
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
        if (!entities.TryGetValue(u.Id, out var e))
        {
            var renderer = new GameObject($"entity {u.Id}").AddComponent<SpriteRenderer>();
            renderer.sortingOrder = 2;
            renderer.transform.position = to;
            var marker = new GameObject($"marker {u.Id}").AddComponent<Image>();
            marker.transform.SetParent(fullMap.transform, false);
            marker.rectTransform.sizeDelta = new Vector2(8, 8);
            // entity마다 id로 캐릭터 하나를 고른다.
            e = new Entity { renderer = renderer, marker = marker, walk = walks[u.Id % walks.Length] };
            entities.Add(u.Id, e);
        }
        e.from = e.renderer.transform.position;
        e.to = to;
        e.at = Time.time;
        e.zone = state.Zone;
        // 게임 상태의 방향으로 걷는지와 보는 쪽을 정한다. 서 있으면 보던 쪽을 그대로 본다.
        var direction = Player.Parser.ParseFrom(u.State).Direction;
        e.walking = direction != Direction.None;
        if (e.walking)
            e.facing = columns[(int)direction];
    }

    /// 누르고 있는 방향을 sim tick 간격으로 보낸다. 서 있어도 보내고, Spawned로 id를 받은 뒤부터 보낸다(docs/adr/0014).
    void SendInput()
    {
        // 방향 키를 둘 이상 누르고 있으면 마지막에 누른 키를 따른다. 그 키를 떼면 아직 눌린 키로 돌아간다.
        var keyboard = Keyboard.current;
        foreach (var (key, direction) in keys)
        {
            if (!keyboard[key].isPressed)
                held.Remove(direction);
            else if (!held.Contains(direction))
                held.Add(direction);
        }
        if (mine is not uint id || Time.time < nextInput)
            return;
        nextInput = Mathf.Max(nextInput + SimTick, Time.time);
        var content = new PlayerInput { Direction = held.Count > 0 ? held[^1] : Direction.None };
        var input = new Packet { Input = new X2.Input { Id = id, Seq = ++seq, Content = content.ToByteString() } }.ToByteArray();
        x2_send(client, Unreliable, input, (UIntPtr)input.Length);
    }

    /// entity마다 from에서 to로 이어 그리고, 카메라를 내 플레이어에 맞춘다. 다음 위치가 늦게 오면 to에 멈춰 있다.
    /// 걷는 동안 보는 쪽의 걷는 프레임을 돌리고, 서 있으면 첫 프레임이다.
    /// 전체 맵이 켜져 있으면 그 위의 점도 옮긴다. 내 플레이어의 점은 빨갛다.
    void Draw()
    {
        foreach (var (id, e) in entities)
        {
            Vector2 p = Vector2.Lerp(e.from, e.to, (Time.time - e.at) / SimTick);
            e.renderer.transform.position = p;
            e.renderer.sprite = e.walk[e.facing * 4 + (e.walking ? (int)(Time.time * WalkRate) % 4 : 0)];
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
            GUI.Label(new Rect(10, 10, 200, 30), $"구역 {e.zone}");
    }

    void OnDestroy()
    {
        if (client != IntPtr.Zero)
            x2_close(client);
    }
}
