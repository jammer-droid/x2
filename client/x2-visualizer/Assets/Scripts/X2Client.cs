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

/// gw에 붙어 내 플레이어를 spawn하고, WASD로 누르고 있는 방향을 입력으로 보내고, 받은 EntityState로 entity를 그린다.
/// 서버 좌표 (x, y)를 Unity (x, y)에 그대로 놓는다. 서버 좌표 1이 타일 한 칸이다.
/// M을 누르면 월드 전체를 줄여 그린 전체 맵을 화면 위에 켜고 끈다.
public class X2Client : MonoBehaviour
{
    [SerializeField] string gwAddress = "127.0.0.1:9003";
    [SerializeField] Texture2D sheet; // Kenney Roguelike/RPG pack의 타일 시트
    [SerializeField] Texture2D characterSheet; // Kenney Roguelike Characters pack의 시트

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
    // 한 번에 채우는 바닥 조각의 한 변(타일). World를 나눈다.
    const int Chunk = 25;
    // 시작 지점. 로컬 구역 배치(config/hub.toml)의 네 구역이 만나는 (500, 500)에서 왼쪽 아래로 5칸이다.
    static readonly Vector2Int start = new(495, 495);
    static readonly (Key key, Direction direction)[] keys =
    {
        (Key.W, Direction.Up), (Key.S, Direction.Down), (Key.A, Direction.Left), (Key.D, Direction.Right),
    };

    /// 바닥의 종류
    enum Ground { Grass, Road, Plaza }
    // 전체 맵에서 바닥 종류마다 칠하는 색. Ground 순서다.
    static readonly Color32[] groundColors = { new(139, 181, 50, 255), new(171, 124, 82, 255), new(163, 172, 178, 255) };

    /// 화면의 entity 하나. 받은 위치로 바로 옮기지 않고, 그리던 자리 from에서 받은 위치 to까지 sim tick 하나 동안 이어 그린다.
    class Entity
    {
        public SpriteRenderer renderer;
        public Image marker; // 전체 맵 위의 점
        public Vector2 from, to;
        public float at; // to를 받은 시각
        public uint zone; // to를 담은 구역 번호
    }

    // net의 MAX_LARGE_LEN. 어느 채널로 온 메시지든 담긴다.
    readonly byte[] buf = new byte[1024 * 1024];
    readonly Dictionary<uint, Entity> entities = new();
    readonly List<Direction> held = new(); // 눌려 있는 방향 키. 누른 순서대로다.
    readonly HashSet<Vector2Int> filled = new(); // 바닥을 채운 조각
    IntPtr client;
    bool spawnSent;
    uint? mine; // Spawned로 받은 내 entity id
    uint seq; // 마지막으로 보낸 입력의 번호
    float nextInput; // 다음 입력을 보낼 시각
    Camera cam;
    Image mapScreen; // 전체 맵 화면. 화면을 어둡게 덮는 바탕이고 M으로 켜고 끈다.
    RawImage fullMap; // 전체 맵 화면 안의 맵 그림. 처음 켤 때 그린다.
    readonly Sprite[] characters = new Sprite[14];
    Tilemap ground, decor;
    Tile[] grass, road, plaza, flowers, weeds;

    void Start()
    {
        cam = Camera.main;
        // 캐릭터 시트 왼쪽 두 열의 5~11행이 미리 조합된 캐릭터다.
        for (int i = 0; i < characters.Length; i++)
            characters[i] = Cell(characterSheet, i % 2, 5 + i / 2);
        var grid = new GameObject("Map").AddComponent<Grid>();
        ground = Layer(grid, "Ground", 0);
        decor = Layer(grid, "Decor", 1);
        grass = new[] { Floor(5, 0), Floor(5, 1) };
        road = new[] { Floor(6, 0), Floor(6, 1) };
        plaza = new[] { Floor(7, 0), Floor(7, 1) };
        flowers = new[] { Floor(28, 9), Floor(29, 9), Floor(30, 9), Floor(31, 9) };
        weeds = new[] { Floor(22, 10), Floor(48, 2), Floor(48, 4) };
        // UI 레이어. 카메라 앞에 그려 월드를 덮는다. 전체 맵 화면은 화면을 덮는 어두운 바탕과 그 안에 화면 높이에 맞춘 정사각형 맵 그림이고, 꺼 둔다.
        var canvas = new GameObject("UI").AddComponent<Canvas>();
        canvas.renderMode = RenderMode.ScreenSpaceCamera;
        canvas.worldCamera = cam;
        canvas.sortingOrder = 3;
        mapScreen = new GameObject("Full Map").AddComponent<Image>();
        mapScreen.transform.SetParent(canvas.transform, false);
        mapScreen.rectTransform.anchorMin = Vector2.zero;
        mapScreen.rectTransform.anchorMax = Vector2.one;
        mapScreen.rectTransform.sizeDelta = Vector2.zero;
        mapScreen.color = new Color(0, 0, 0, 0.6f);
        fullMap = new GameObject("Picture").AddComponent<RawImage>();
        fullMap.transform.SetParent(mapScreen.transform, false);
        fullMap.gameObject.AddComponent<AspectRatioFitter>().aspectMode = AspectRatioFitter.AspectMode.FitInParent;
        mapScreen.gameObject.SetActive(false);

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

    /// 시트 from의 (col, row) 칸. 두 시트 모두 칸은 16px이고 칸 사이에 1px이 있다. row는 위에서부터 센다.
    static Sprite Cell(Texture2D from, int col, int row) =>
        Sprite.Create(from, new Rect(col * 17, from.height - row * 17 - 16, 16, 16), new Vector2(0.5f, 0.5f), 16, 0, SpriteMeshType.FullRect);

    /// 타일 시트의 (col, row) 칸으로 만든 타일
    Tile Floor(int col, int row)
    {
        var tile = ScriptableObject.CreateInstance<Tile>();
        tile.sprite = Cell(sheet, col, row);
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
        // 연결되기 전(x2_poll이 Connected를 꺼내기 전)에는 X2_NOT_CONNECTED가 오므로 보낼 때까지 frame마다 다시 시도한다.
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
            // entity마다 id로 캐릭터 하나를 고른다.
            renderer.sprite = characters[u.Id % characters.Length];
            renderer.sortingOrder = 2;
            renderer.transform.position = to;
            var marker = new GameObject($"marker {u.Id}").AddComponent<Image>();
            marker.transform.SetParent(fullMap.transform, false);
            marker.rectTransform.sizeDelta = new Vector2(8, 8);
            e = new Entity { renderer = renderer, marker = marker };
            entities.Add(u.Id, e);
        }
        e.from = e.renderer.transform.position;
        e.to = to;
        e.at = Time.time;
        e.zone = state.Zone;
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
    /// 전체 맵이 켜져 있으면 그 위의 점도 옮긴다. 내 플레이어의 점은 빨갛다.
    void Draw()
    {
        foreach (var (id, e) in entities)
        {
            Vector2 p = Vector2.Lerp(e.from, e.to, (Time.time - e.at) / SimTick);
            e.renderer.transform.position = p;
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

    /// (x0, y0)에서 시작하는 조각을 채운다.
    void Fill(int x0, int y0)
    {
        var bounds = new BoundsInt(x0, y0, 0, Chunk, Chunk, 1);
        var below = new TileBase[Chunk * Chunk];
        var above = new TileBase[Chunk * Chunk];
        for (int i = 0; i < below.Length; i++)
            (below[i], above[i]) = Tiles(x0 + i % Chunk, y0 + i / Chunk);
        ground.SetTilesBlock(bounds, below);
        decor.SetTilesBlock(bounds, above);
    }

    /// (x, y) 칸의 바닥과 그 위에 얹을 것(없으면 null).
    /// 풀 위에는 드문드문 풀포기와 버섯이 나고, 16칸 구획 넷 가운데 하나는 한 가지 꽃이 피는 꽃밭이다. 장애물은 없다.
    (Tile, Tile) Tiles(int x, int y)
    {
        uint h = Hash(x, y);
        switch (GroundAt(x, y))
        {
            case Ground.Plaza: return (plaza[h % 2], null);
            case Ground.Road: return (road[h % 2], null);
        }
        uint area = Hash(x >> 4, y >> 4);
        var on = area % 4 == 0 && h % 5 == 1 ? flowers[area / 4 % flowers.Length]
            : h % 61 == 2 ? weeds[h / 61 % weeds.Length]
            : null;
        return (grass[h % 4 == 0 ? 1 : 0], on);
    }

    /// (x, y) 칸의 바닥 종류. 시작 지점 둘레는 돌 광장이고, 시작 지점을 지나는 가로세로 길은 흙이고, 나머지는 풀이다.
    static Ground GroundAt(int x, int y)
    {
        int dx = Math.Abs(x - start.x), dy = Math.Abs(y - start.y);
        return dx <= 4 && dy <= 4 ? Ground.Plaza : dx <= 1 || dy <= 1 ? Ground.Road : Ground.Grass;
    }

    /// 전체 맵 그림. 타일 한 칸이 1px이고 바닥 종류마다 한 색이다. 바닥은 화면 둘레만 채우므로 타일맵을 찍지 않고 같은 규칙으로 그린다.
    static Texture2D DrawMap()
    {
        var pixels = new Color32[World * World];
        for (int i = 0; i < pixels.Length; i++)
            pixels[i] = groundColors[(int)GroundAt(i % World, i / World)];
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
