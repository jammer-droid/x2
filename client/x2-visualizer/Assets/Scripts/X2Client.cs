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
    [SerializeField] Texture2D sheet; // Kenney Roguelike/RPG pack의 타일 시트
    // Ninja Adventure pack(CC0) 캐릭터들의 걷는 그림. 16px 칸이 4×4이고, 열은 아래·위·왼쪽·오른쪽을 보는 그림, 행은 걷는 프레임이다.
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
    // 서버의 WORLD_MAX. 월드 한 변의 타일 수다.
    const int World = 1000;
    // 걷는 프레임이 1초에 넘어가는 장 수
    const float WalkRate = 8;
    // 한 번에 채우는 바닥 조각의 한 변(타일). World를 나눈다.
    const int Chunk = 25;
    // 시작 지점. 맵(game/src/bin/map.rs)의 광장 한가운데다.
    static readonly Vector2Int start = new(495, 495);
    static readonly (Key key, Direction direction)[] keys =
    {
        (Key.W, Direction.Up), (Key.S, Direction.Down), (Key.A, Direction.Left), (Key.D, Direction.Right),
    };
    // 방향마다 캐릭터 그림에서 그쪽을 보는 열. Direction 순서다.
    static readonly int[] columns = { 0, 1, 0, 2, 3 };
    // 전체 맵에서 타일 종류마다 칠하는 색. TileKind 순서다.
    static readonly Color32[] colors =
    {
        new(139, 181, 50, 255), new(171, 124, 82, 255), new(163, 172, 178, 255),
        new(196, 142, 170, 255), new(139, 181, 50, 255), new(139, 181, 50, 255),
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

    // net의 MAX_LARGE_LEN. 어느 채널로 온 메시지든 담긴다.
    readonly byte[] buf = new byte[1024 * 1024];
    readonly Dictionary<uint, Entity> entities = new();
    readonly List<Direction> held = new(); // 눌려 있는 방향 키. 누른 순서대로다.
    readonly HashSet<Vector2Int> filled = new(); // 바닥을 채운 조각
    IntPtr client;
    ByteString map; // 서버가 준 맵. (x, y) 칸의 타일 종류가 y × World + x번째 바이트다. 받기 전에는 null이다.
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
    // 타일 종류마다 바닥 그림들과 그 위에 얹는 그림들. TileKind 순서다. 그림이 여럿이면 칸마다 하나를 고르고, 없으면 얹지 않는다.
    Tile[][] grounds, props;

    void Start()
    {
        cam = Camera.main;
        walks = new Sprite[characters.Length][];
        for (int i = 0; i < walks.Length; i++)
        {
            walks[i] = new Sprite[16];
            for (int k = 0; k < 16; k++)
                walks[i][k] = Cell(characters[i], k / 4, k % 4, 16);
        }
        var grid = new GameObject("Map").AddComponent<Grid>();
        ground = Layer(grid, "Ground", 0);
        decor = Layer(grid, "Decor", 1);
        var plain = Floor(5, 0);
        var grass = new[] { plain, plain, plain, Floor(5, 1) };
        var none = new Tile[0];
        grounds = new[] { grass, new[] { Floor(6, 0), Floor(6, 1) }, new[] { Floor(7, 0), Floor(7, 1) }, grass, grass, grass };
        props = new[]
        {
            none, none, none,
            new[] { Floor(28, 9), Floor(29, 9), Floor(30, 9), Floor(31, 9) }, new[] { Floor(22, 10) }, new[] { Floor(48, 2), Floor(48, 4) },
        };
        // UI 레이어. 카메라 앞에 그려 월드를 덮는다.
        var canvas = new GameObject("UI").AddComponent<Canvas>();
        canvas.renderMode = RenderMode.ScreenSpaceCamera;
        canvas.worldCamera = cam;
        canvas.sortingOrder = 3;
        // 전체 맵 화면은 화면을 덮는 어두운 바탕과 그 안에 화면 높이에 맞춘 정사각형 맵 그림이고, 꺼 둔다.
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

    /// 그림 from의 (col, row) 칸. 칸은 16px이고 pitch마다 하나씩 있다. row는 위에서부터 센다.
    static Sprite Cell(Texture2D from, int col, int row, int pitch) =>
        Sprite.Create(from, new Rect(col * pitch, from.height - row * pitch - 16, 16, 16), new Vector2(0.5f, 0.5f), 16, 0, SpriteMeshType.FullRect);

    /// 타일 시트의 (col, row) 칸으로 만든 타일. 타일 시트는 칸 사이에 1px이 있다.
    Tile Floor(int col, int row)
    {
        var tile = ScriptableObject.CreateInstance<Tile>();
        tile.sprite = Cell(sheet, col, row, 17);
        return tile;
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
                    // 시작 지점 둘레의 바닥을 먼저 채우고 로딩 화면을 걷는다.
                    map = packet.Map.Content;
                    cam.transform.position = new Vector3(start.x, start.y, -10);
                    FillAround(start);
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
        if (map == null)
            return;
        if (!spawnSent)
        {
            var spawn = new Packet { Spawn = new Spawn { X = start.x, Y = start.y } }.ToByteArray();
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
                e.marker.rectTransform.anchorMin = e.marker.rectTransform.anchorMax = p / World;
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
        var min = Vector2Int.FloorToInt((center - half) / Chunk);
        var max = Vector2Int.FloorToInt((center + half) / Chunk);
        for (int cx = Math.Max(min.x, 0); cx <= Math.Min(max.x, World / Chunk - 1); cx++)
            for (int cy = Math.Max(min.y, 0); cy <= Math.Min(max.y, World / Chunk - 1); cy++)
                if (filled.Add(new Vector2Int(cx, cy)))
                    Fill(cx * Chunk, cy * Chunk);
    }

    /// (x0, y0)에서 시작하는 조각을 맵의 타일 종류대로 채운다.
    /// 바닥 그림은 칸마다, 얹는 그림은 16칸 구획마다 하나를 골라 꽃밭 하나에 한 가지 꽃이 핀다.
    void Fill(int x0, int y0)
    {
        var bounds = new BoundsInt(x0, y0, 0, Chunk, Chunk, 1);
        var below = new TileBase[Chunk * Chunk];
        var above = new TileBase[Chunk * Chunk];
        for (int i = 0; i < below.Length; i++)
        {
            int x = x0 + i % Chunk, y = y0 + i / Chunk;
            int kind = map[y * World + x];
            below[i] = Pick(grounds[kind], Hash(x, y));
            above[i] = Pick(props[kind], Hash(x >> 4, y >> 4));
        }
        ground.SetTilesBlock(bounds, below);
        decor.SetTilesBlock(bounds, above);
    }

    static Tile Pick(Tile[] from, uint h) => from.Length == 0 ? null : from[h % from.Length];

    /// 전체 맵 그림. 타일 한 칸이 1px이고 타일 종류마다 한 색이다.
    Texture2D DrawMap()
    {
        var pixels = new Color32[World * World];
        var kinds = map.Span;
        for (int i = 0; i < pixels.Length; i++)
            pixels[i] = colors[kinds[i]];
        var texture = new Texture2D(World, World);
        texture.SetPixels32(pixels);
        texture.Apply();
        return texture;
    }

    /// 칸마다 정해진 난수. 같은 칸은 늘 같은 그림이다.
    static uint Hash(int x, int y)
    {
        uint h = (uint)x * 374761393u + (uint)y * 668265263u;
        h = (h ^ (h >> 13)) * 1274126177u;
        return h ^ (h >> 16);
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
