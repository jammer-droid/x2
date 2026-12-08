using System;
using System.Buffers.Binary;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Net.Sockets;
using System.Runtime.InteropServices;
using System.Threading;
using System.Threading.Tasks;
using Google.Protobuf;
using UnityEngine;
using UnityEngine.EventSystems;
using UnityEngine.InputSystem;
using UnityEngine.InputSystem.UI;
using UnityEngine.Tilemaps;
using UnityEngine.UI;
using X2;
using X2.Visualizer;
using Debug = UnityEngine.Debug; // System.Diagnostics.Debug와 이름이 겹친다.
using PlayerInput = X2.Visualizer.PlayerInput; // UnityEngine.InputSystem.PlayerInput과 이름이 겹친다.

/// gw에 붙어 맵을 받고, 맵을 그린 뒤에 내 플레이어를 spawn한다. 맵이 올 때까지는 로딩 화면이다.
/// hub 시계에 맞춘 로직 tick마다 WASD로 누르고 있는 방향을 입력으로 보내고, 내 플레이어는 서버 답을 기다리지 않고 예측해 그린다.
/// Space를 누르면 내 플레이어에게 공격 메시지를 보내고 서버 답을 기다리지 않고 공격하는 그림을 그린다.
/// 다른 entity는 받은 EntityState로 그린다. 플레이어는 닌자 캐릭터로 그린다.
/// 다친 entity 위에는 HP 막대를 그리고, 죽은 entity는 되살아날 때까지 숨긴다. 내 플레이어가 되살아나면 그 자리에서 예측을 다시 시작한다.
/// 서버 좌표 (x, y)를 Unity (x, y)에 그대로 놓는다. 서버 좌표 1이 타일 한 칸이다.
/// M을 누르면 월드 전체를 줄여 그린 전체 맵을 화면 위에 켜고 끈다. 전체 맵 옆에는 컨트롤 패널이 함께 켜진다.
/// 전체 맵을 누르면 그 자리를 찍고, 패널의 [spawn]으로 찍은 지점 둘레에 정한 수만큼 NPC를 spawn한다.
/// 전체 맵 위에는 받은 구역 배치의 구역마다 범위의 테두리와 소유 node를, 패널에는 구역마다 소유 node와 entity 수를 적는다. 평소 화면에는 구역을 그리지 않는다.
public class X2Client : MonoBehaviour
{
    [SerializeField] string gwAddress = "127.0.0.1:9003";
    [SerializeField] string operatorHost = "127.0.0.1";
    [SerializeField] int operatorPort = 9004;
    TcpClient operatorClient;
    readonly SemaphoreSlim operatorWrite = new(1);
    // [증설]이 실행하는 docker. Unity 에디터는 셸의 PATH를 받지 않아 경로로 적는다.
    [SerializeField] string docker = "/opt/homebrew/bin/docker";
    [SerializeField] Theme theme; // UI의 그림, 글꼴, 색, 여백
    // 그림은 Ninja Adventure pack(CC0)의 것이다. 칸은 16px이고 칸 사이에 틈이 없다.
    [SerializeField] Texture2D floor, water, nature, house; // 타일 시트: 풀과 길, 물, 나무와 풀꽃, 건물
    [SerializeField] Texture2D plant, ripples, flag; // 움직이는 그림: 꽃, 물결, 깃발. 프레임 4장이 옆으로 놓여 있다.
    // 캐릭터들의 걷는 그림. 칸이 4×4이고, 열은 아래·위·왼쪽·오른쪽을 보는 그림, 행은 걷는 프레임이다.
    // 플레이어는 닌자들 가운데, NPC는 캐릭터들 가운데 id로 하나를 고른다.
    [SerializeField] Texture2D[] characters, ninjas;
    [SerializeField] Texture2D monsterPicture; // 몬스터도 캐릭터와 같은 4×4 걷는 시트를 쓴다.
    // 공격하는 그림. 32×32 프레임 4장이 옆으로 놓여 있고 오른쪽을 친다.
    [SerializeField] Texture2D slash;
    [SerializeField] AudioClip slashSound, hitSound; // 내 공격이 시작될 때와 내 HP가 줄었을 때 내는 소리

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
    // HP 막대의 높이(칸). 너비는 entity 그림과 같은 한 칸이다.
    const float BarHeight = 0.15f;
    // 움직이는 타일의 프레임이 1초에 넘어가는 장 수
    const float TileRate = 4;
    // 컨트롤 패널이 NPC를 흩는 반경(칸). 전체 맵에서 NPC 50의 표시가 덩어리로 뭉치지 않고 찍은 지점 둘레로 보이는 넓이다.
    const float SpawnRadius = 40;
    // 화면 가장자리와 컨트롤 패널, 전체 맵 사이의 여백(화면 픽셀)
    const float Margin = 16;
    // 컨트롤 패널의 구역 줄 너비(테마 픽셀). "[분할] [병합] 구역 10 · node 10 · entity 1000"이 들어가, entity 수가 바뀌어도 패널과 맵 그림이 움직이지 않는다.
    const int ZoneRowWidth = 270;
    // 전체 맵의 구역 테두리 색. 구역은 그림의 외곽선 색이고, 생길 구역은 맵에 없는 자주색이다.
    static readonly Color32 zoneColor = new(19, 27, 27, 255), pendingColor = new(224, 64, 224, 255);
    // 얹는 그림이 놓인 시트. Plant와 Flag는 프레임 4장이 옆으로 놓인 움직이는 그림이다.
    public enum Sheet { Nature, House, Plant, Flag }
    static readonly (Key key, Direction direction)[] keys =
    {
        (Key.W, Direction.Up), (Key.S, Direction.Down), (Key.A, Direction.Left), (Key.D, Direction.Right),
    };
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

    /// 화면의 entity 하나. 받은 EntityState에서 그릴 값은 received가 낸다.
    class Entity
    {
        public SpriteRenderer renderer;
        public Image marker; // 전체 맵 위의 점
        public EntityView received;
        public Sprite[] walk; // 캐릭터의 걷는 그림. 열 × 4 + 프레임 순서다.
        public SpriteRenderer slash; // 공격하는 그림. 공격하는 동안만 켠다.
        public SpriteRenderer hpBack, hpFill; // HP 막대의 바탕과 남은 HP. 다쳤을 때만 켠다.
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
    uint? mine; // 첫 Spawned로 받은 내 entity id
    Prediction prediction; // 내 플레이어의 예측. 첫 Spawned를 받으면 만든다.
    AudioSource combatAudio;
    Facing myFacing = Facing.Down; // 내 플레이어를 그린 보는 쪽. 예측하는 동안 로컬 입력의 방향으로 바꾼다.
    Camera cam;
    Image loading; // 로딩 화면. 맵을 받으면 끈다.
    Image mapScreen; // 전체 맵 화면. 화면을 어둡게 덮는 바탕이고 M으로 켜고 끈다.
    RawImage fullMap; // 전체 맵 화면 안의 맵 그림. 처음 켤 때 그린다.
    Text status; // 내 플레이어의 구역과 경험치
    PlayerHpHud hpHud;
    Image picked; // 전체 맵 위의 찍은 지점. 찍기 전에는 끈다.
    Vector2 pickedAt; // 찍은 지점의 서버 좌표
    Text pickedLabel; // 패널에 적는 찍은 지점
    InputField count; // spawn할 NPC 수
    Button spawnButton; // 찍은 지점이 있고 내 플레이어의 Spawned를 받았으면 누를 수 있다.
    readonly ZoneView zones = new(); // 받은 구역 배치
    // 그리고 있는 구역과 이번 frame에 그릴 구역. 구역 번호 순이다.
    List<(ZoneInfo info, bool pending)> drawnZones = new(), shownZones = new();
    readonly List<GameObject> zoneDrawings = new(); // 그리고 있는 구역의 테두리와 패널의 줄
    readonly List<Text> zoneRows = new(); // 패널의 구역 줄. drawnZones 순서다.
    readonly Dictionary<uint, int> zoneEntities = new(); // 구역 번호 → 받은 EntityState의 구역 번호가 그것인 entity 수
    Button scaleOutButton;
    Text standbyLabel;
    // [병합]을 먼저 누른 구역의 버튼 글과 번호. 다른 구역의 [병합]을 누르면 둘을 합친다. 구역 줄을 다시 만들면 버튼이 없어져 고른 것도 풀린다.
    Text mergeFirst;
    uint mergeZone;
    RectTransform zoneList; // 패널에서 구역 줄을 늘어놓는 곳
    Sprite frame; // 구역 테두리. 한 픽셀 테두리를 9-slice로 늘린다.
    RectTransform zoneLayer; // 맵 그림을 덮고 구역 테두리를 담는다. entity의 점과 찍은 지점은 그 위에 그린다.
    Sprite[][] walks, ninjaWalks; // 캐릭터마다 걷는 그림 16장. 열 × 4 + 프레임 순서다.
    Sprite[] monsterWalk; // 모든 몬스터가 공유하는 걷는 그림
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
        combatAudio = gameObject.AddComponent<AudioSource>();
        walks = Array.ConvertAll(characters, Walk);
        ninjaWalks = Array.ConvertAll(ninjas, Walk);
        monsterWalk = Walk(monsterPicture);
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
        // UI 레이어. 카메라 앞에 그려 월드를 덮는다. 픽셀 그림이 뭉개지지 않게 화면 픽셀에 맞춰 그린다.
        var canvas = new GameObject("UI").AddComponent<Canvas>();
        canvas.renderMode = RenderMode.ScreenSpaceCamera;
        canvas.worldCamera = cam;
        canvas.sortingOrder = 3;
        canvas.pixelPerfect = true;
        canvas.gameObject.AddComponent<GraphicRaycaster>();
        new GameObject("EventSystem", typeof(EventSystem), typeof(InputSystemUIInputModule));
        // 왼쪽 위에 내 플레이어의 구역과 경험치를 적는다.
        status = theme.Label(canvas.transform, "");
        status.rectTransform.anchorMin = status.rectTransform.anchorMax = status.rectTransform.pivot = Vector2.up;
        status.rectTransform.anchoredPosition = new Vector2(Margin, -Margin);
        // 구역 테두리는 한 픽셀 테두리를 둔 흰 3×3 그림을 늘려 그린다.
        var outline = new Texture2D(3, 3, TextureFormat.RGBA32, false) { filterMode = FilterMode.Point };
        outline.SetPixels32(new Color32[] { Color.white, Color.white, Color.white, Color.white, Color.clear, Color.white, Color.white, Color.white, Color.white });
        outline.Apply();
        frame = Sprite.Create(outline, new Rect(0, 0, 3, 3), new Vector2(0.5f, 0.5f), 100, 0, SpriteMeshType.FullRect, Vector4.one);
        // 전체 맵 화면은 화면을 덮는 어두운 바탕과, 왼쪽 위의 컨트롤 패널과, 그 오른쪽에 맞춘 맵 그림이고, 꺼 둔다. 그림의 가로세로 비는 맵을 받으면 맞춘다.
        mapScreen = Cover<Image>("Full Map", canvas.transform);
        mapScreen.color = new Color(0, 0, 0, 0.6f);
        var panel = ControlPanel(mapScreen.transform);
        var area = (RectTransform)new GameObject("Area", typeof(RectTransform)).transform;
        area.SetParent(mapScreen.transform, false);
        area.anchorMin = Vector2.zero;
        area.anchorMax = Vector2.one;
        area.offsetMax = new Vector2(-Margin, -Margin);
        fullMap = new GameObject("Picture").AddComponent<RawImage>();
        fullMap.transform.SetParent(area, false);
        fullMap.gameObject.AddComponent<AspectRatioFitter>().aspectMode = AspectRatioFitter.AspectMode.FitInParent;
        var press = fullMap.gameObject.AddComponent<Button>();
        press.transition = Selectable.Transition.None;
        press.onClick.AddListener(Pick);
        zoneLayer = (RectTransform)new GameObject("Zones", typeof(RectTransform)).transform;
        zoneLayer.SetParent(fullMap.transform, false);
        zoneLayer.anchorMin = Vector2.zero;
        zoneLayer.anchorMax = Vector2.one;
        zoneLayer.sizeDelta = Vector2.zero;
        picked = new GameObject("Picked").AddComponent<Image>();
        picked.transform.SetParent(fullMap.transform, false);
        picked.rectTransform.sizeDelta = new Vector2(12, 12);
        picked.color = Color.yellow;
        picked.raycastTarget = false;
        picked.enabled = false;
        mapScreen.gameObject.SetActive(false);
        hpHud = new PlayerHpHud(canvas.transform, theme, bar, Margin);
        // HP 막대가 맵을 가리지 않게 그 높이만큼 아래를 비운다.
        area.offsetMin = new Vector2(panel.rect.width + 2 * Margin, hpHud.Height + 2 * Margin);
        // 로딩 화면은 화면을 덮는 검은 바탕과 글자다. 전체 맵 화면보다 뒤에 만들어 그 위에 그린다.
        loading = Cover<Image>("Loading", canvas.transform);
        loading.color = Color.black;
        theme.Label(loading.transform, "맵을 받는 중").alignment = TextAnchor.MiddleCenter;

        client = x2_connect(gwAddress);
        if (client == IntPtr.Zero)
            Debug.LogError($"x2_connect failed: {gwAddress}");
    }

    /// parent의 왼쪽 위에 놓는 컨트롤 패널. spawn 줄은 개수 입력칸(숫자만 받는다), 찍은 지점, [spawn] 버튼이다. 그 아래에 구역 줄을 늘어놓는다.
    /// 옆에 맵 그림을 놓도록 크기를 바로 정해 돌려준다. 구역 줄은 너비가 정해져 있어 늘어도 너비가 그대로다.
    RectTransform ControlPanel(Transform parent)
    {
        var panel = theme.Panel(parent);
        panel.anchorMin = panel.anchorMax = panel.pivot = Vector2.up;
        panel.anchoredPosition = new Vector2(Margin, -Margin);
        var spawn = theme.Row(panel);
        theme.Label(spawn, "NPC");
        count = theme.Field(spawn, 36);
        count.characterLimit = 4;
        count.onValidateInput = (_, _, c) => c is >= '0' and <= '9' ? c : '\0';
        count.text = "10";
        pickedLabel = theme.Label(spawn, "(-, -)", 80);
        spawnButton = theme.Button(spawn, "spawn", SpawnNpcs);
        spawnButton.interactable = false;
        var capacity = theme.Row(panel);
        scaleOutButton = theme.Button(capacity, "증설", ScaleOut);
        standbyLabel = theme.Label(capacity, "대기 node: -");
        zoneList = theme.Column(panel);
        zoneList.gameObject.AddComponent<LayoutElement>().minWidth = ZoneRowWidth * theme.scale;
        LayoutRebuilder.ForceRebuildLayoutImmediate(panel);
        return panel;
    }

    /// 전체 맵에서 누른 자리의 서버 좌표를 찍은 지점으로 삼아 전체 맵과 패널에 표시하고, 내 플레이어의 Spawned를 받았으면 [spawn]을 누를 수 있게 한다.
    void Pick()
    {
        var rect = fullMap.rectTransform;
        RectTransformUtility.ScreenPointToLocalPointInRectangle(rect, Mouse.current.position.ReadValue(), cam, out var local);
        var at = Rect.PointToNormalized(rect.rect, local);
        pickedAt = new Vector2(at.x * view.Width, at.y * view.Height);
        picked.rectTransform.anchorMin = picked.rectTransform.anchorMax = at;
        picked.enabled = true;
        pickedLabel.text = $"({pickedAt.x:0}, {pickedAt.y:0})";
        spawnButton.interactable = mine != null;
    }

    /// 입력한 수만큼 NPC를 찍은 지점 둘레에 흩어 spawn 요청한다. 내용에는 종류만 적고 게임 상태는 게임이 만든다(docs/adr/0021).
    void SpawnNpcs()
    {
        if (!int.TryParse(count.text, out var n))
            return;
        var npc = new Player { Npc = new Npc() }.ToByteString();
        foreach (var (x, y) in view.Scatter(pickedAt.x, pickedAt.y, n, SpawnRadius))
        {
            var packet = new Packet { Spawn = new Spawn { X = x, Y = y, Content = npc } }.ToByteArray();
            x2_send(client, Ordered, packet, (UIntPtr)packet.Length);
        }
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
                    // 맵을 받기 전에는 게임 화면이 없다(docs/adr/0017). node가 tick마다 모든 entity의 상태를 보내니 버려도 다음 것이 채운다.
                    if (view != null)
                        Receive(packet.EntityState);
                    break;
                case Packet.BodyOneofCase.Spawned:
                    // hub는 소유 node가 없는 구역의 spawn을 쥐었다가 소유 node가 생기면 Spawned를 보내므로(docs/adr/0012) Spawned는 요청 순서로 오지 않는다.
                    // 그래서 내 플레이어의 Spawned를 받기 전에는 [spawn]을 누르지 못하게 해 NPC의 Spawn을 보내지 않는다. 첫 Spawned가 내 플레이어다.
                    if (mine == null)
                    {
                        mine = packet.Spawned.Id;
                        prediction = new Prediction(view, packet.Spawned.Id, Debug.Log);
                        // Unreliable인 첫 상태가 Spawned보다 먼저 왔어도 곧바로 내 HP를 보인다.
                        if (entities.TryGetValue(packet.Spawned.Id, out var existing))
                            hpHud.Show(existing.received.Hp, view.MaxHp);
                        spawnButton.interactable = picked.enabled;
                    }
                    break;
                case Packet.BodyOneofCase.Despawn:
                    if (entities.Remove(packet.Despawn.Id, out var gone))
                    {
                        Destroy(gone.renderer.gameObject);
                        Destroy(gone.marker.gameObject);
                    }
                    break;
                case Packet.BodyOneofCase.ZoneLayout:
                    standbyLabel.text = $"대기 node: {packet.ZoneLayout.StandbyNodes}";
                    zones.Receive(packet.ZoneLayout);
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
        if (mapScreen.gameObject.activeSelf)
            DrawZones();
        Draw();
    }

    /// hub 시계의 지금 tick에 그릴 구역이 바뀌었으면 전체 맵의 테두리와 패널의 구역 줄을 다시 만들고, 구역 줄의 entity 수를 센다.
    /// 시계를 맞추기 전에는 tick을 몰라 그리던 대로 둔다.
    void DrawZones()
    {
        if (x2_clock(client, out var now, out _, out _) != X2_OK)
            return;
        zones.At(now, shownZones);
        if (!shownZones.SequenceEqual(drawnZones))
        {
            (drawnZones, shownZones) = (shownZones, drawnZones);
            foreach (var drawing in zoneDrawings)
                Destroy(drawing);
            zoneDrawings.Clear();
            zoneRows.Clear();
            foreach (var (info, pending) in drawnZones)
                DrawZone(info, pending);
        }
        zoneEntities.Clear();
        foreach (var e in entities.Values)
            zoneEntities[e.received.Zone] = zoneEntities.GetValueOrDefault(e.received.Zone) + 1;
        for (int k = 0; k < drawnZones.Count; k++)
        {
            var (info, pending) = drawnZones[k];
            zoneRows[k].text = ZoneView.Row(info, pending, zoneEntities.GetValueOrDefault(info.Zone));
        }
    }

    /// 구역 하나를 전체 맵에는 범위의 테두리와 그 안 왼쪽 위의 글로, 패널에는 구역 줄로 그린다. 테두리 선의 가운데가 구역의 경계에 온다.
    /// 생길 구역은 번호가 모든 구역보다 커서 나중에 그려 겹친 테두리 위에 온다. 나뉘거나 합쳐질 구역과 왼쪽 위 모서리를 함께 쓸 수 있어 글은 한 줄 아래에 적는다.
    void DrawZone(ZoneInfo info, bool pending)
    {
        var border = new GameObject($"zone {info.Zone}").AddComponent<Image>();
        border.transform.SetParent(zoneLayer, false);
        border.sprite = frame;
        border.type = Image.Type.Sliced;
        border.pixelsPerUnitMultiplier = 1f / theme.scale;
        border.color = pending ? pendingColor : zoneColor;
        border.raycastTarget = false;
        var range = border.rectTransform;
        range.anchorMin = new Vector2(info.XMin / view.Width, info.YMin / view.Height);
        range.anchorMax = new Vector2(info.XMax / view.Width, info.YMax / view.Height);
        range.offsetMin = -Vector2.one * theme.scale / 2f;
        range.offsetMax = Vector2.one * theme.scale / 2f;
        var label = theme.Label(range, ZoneView.Label(info, pending));
        label.rectTransform.anchorMin = label.rectTransform.anchorMax = label.rectTransform.pivot = Vector2.up;
        var line = pending ? theme.fontSize + theme.spacing : 0;
        label.rectTransform.anchoredPosition = new Vector2(theme.padding, -theme.padding - line) * theme.scale;
        // 버튼을 줄의 앞에 두어 entity 수가 바뀌어도 제자리다.
        var row = theme.Row(zoneList);
        var zone = info.Zone;
        if (!pending)
        {
            theme.Button(row, "분할", () => Request(new Packet { Split = new Split { Zone = zone } }));
            Button merge = null;
            merge = theme.Button(row, "병합", () => PickMerge(zone, merge.GetComponentInChildren<Text>()));
        }
        zoneRows.Add(theme.Label(row, ""));
        zoneDrawings.Add(border.gameObject);
        zoneDrawings.Add(row.gameObject);
    }

    void PickMerge(uint zone, Text label)
    {
        if (mergeFirst == null)
        {
            (mergeFirst, mergeZone) = (label, zone);
            label.text = "취소";
            return;
        }
        mergeFirst.text = "병합";
        mergeFirst = null;
        if (zone != mergeZone)
            Request(new Packet { Merge = new Merge { A = mergeZone, B = zone } });
    }

    /// 첫 요청 때 운영자 입구에 붙는다. 동시에 누른 요청의 frame이 섞이지 않게 쓴다.
    async void Request(Packet packet)
    {
        await operatorWrite.WaitAsync();
        try
        {
            if (!this) return;
            NetworkStream stream;
            if (operatorClient == null)
            {
                operatorClient = new TcpClient();
                await operatorClient.ConnectAsync(operatorHost, operatorPort);
                stream = operatorClient.GetStream();
                _ = ReadOperator(operatorClient, stream);
            }
            else stream = operatorClient.GetStream();
            var size = packet.CalculateSize();
            var frame = new byte[4 + size];
            BinaryPrimitives.WriteInt32BigEndian(frame, size);
            using (var body = new MemoryStream(frame, 4, size)) packet.WriteTo(body);
            await stream.WriteAsync(frame, 0, frame.Length);
        }
        catch (Exception e) when (e is SocketException || e is IOException || e is ObjectDisposedException)
        {
            if (this) Debug.LogWarning($"운영자 요청 실패: {e.Message}");
            operatorClient?.Dispose();
            operatorClient = null;
        }
        finally { operatorWrite.Release(); }
    }

    // 구역 그림은 gw에서 받은 배치를 쓴다. 운영자 연결에서는 거절 이유만 표시한다.
    async Task ReadOperator(TcpClient connection, NetworkStream stream)
    {
        try
        {
            var header = new byte[4];
            while (true)
            {
                await ReadFully(stream, header);
                int size = BinaryPrimitives.ReadInt32BigEndian(header);
                if (size < 0 || size > 1024 * 1024) throw new IOException("운영자 frame 길이 오류");
                var body = new byte[size];
                await ReadFully(stream, body);
                var reply = Packet.Parser.ParseFrom(body).RequestRejected;
                if (reply != null) Debug.LogWarning($"요청 거절: {reply.Reason}");
            }
        }
        catch (Exception e) when (e is IOException || e is SocketException || e is ObjectDisposedException)
        {
            if (this) Debug.LogWarning($"운영자 연결 종료: {e.Message}");
        }
        finally
        {
            connection.Dispose();
            if (operatorClient == connection) operatorClient = null;
        }
    }

    static async Task ReadFully(NetworkStream stream, byte[] bytes)
    {
        for (int offset = 0; offset < bytes.Length;)
        {
            int n = await stream.ReadAsync(bytes, offset, bytes.Length - offset);
            if (n == 0) throw new EndOfStreamException();
            offset += n;
        }
    }

    /// 부하 시험 환경에서 아직 뜨지 않았거나 끝난 node 서비스를 하나만 시작한다.
    async void ScaleOut()
    {
        scaleOutButton.interactable = false;
        var compose = Path.GetFullPath(Path.Combine(Application.dataPath, "../../../loadtest/compose.yaml"));
        try
        {
            await Task.Run(() =>
            {
                string[] Services(string command) => Compose(compose, command).Split(new[] { '\r', '\n' }, StringSplitOptions.RemoveEmptyEntries);
                var available = Services("config --services").Where(name => name.StartsWith("node-"));
                var next = available.Except(Services("ps --status running --services")).FirstOrDefault();
                if (next == null) Debug.Log("증설할 node 서비스가 없습니다.");
                else Compose(compose, $"up -d --no-deps {next}");
            });
        }
        catch (Exception e) { Debug.LogError($"증설 실패: {e.Message}"); }
        finally { if (scaleOutButton) scaleOutButton.interactable = true; }
    }

    string Compose(string file, string command)
    {
        var run = new ProcessStartInfo(docker, $"compose -f \"{file}\" --profile scale {command}")
        {
            UseShellExecute = false,
            RedirectStandardOutput = true,
            RedirectStandardError = true,
        };
        using var process = Process.Start(run);
        var output = process.StandardOutput.ReadToEndAsync();
        var error = process.StandardError.ReadToEnd();
        process.WaitForExit();
        if (process.ExitCode != 0) throw new IOException(error);
        return output.Result;
    }

    /// 그리는 값은 entity마다 EntityView가 tick이 가장 큰 EntityState에서 낸다. 내 플레이어의 예측과 조정은 Prediction이 한다.
    void Receive(EntityState state)
    {
        var u = state.Update;
        var player = Player.Parser.ParseFrom(u.State);
        if (!entities.TryGetValue(u.Id, out var e))
        {
            var renderer = new GameObject($"entity {u.Id}").AddComponent<SpriteRenderer>();
            renderer.sortingOrder = 2;
            // 공격하는 그림은 entity를 따라다니고, 같은 순서에서 카메라 쪽으로 조금 앞에 놓아 entity들 위에 그린다.
            var slash = new GameObject("slash").AddComponent<SpriteRenderer>();
            slash.transform.SetParent(renderer.transform, false);
            slash.sortingOrder = 2;
            slash.enabled = false;
            var marker = new GameObject($"marker {u.Id}").AddComponent<Image>();
            marker.transform.SetParent(fullMap.transform, false);
            marker.rectTransform.sizeDelta = new Vector2(8, 8);
            marker.raycastTarget = false; // 점을 눌러도 맵 그림을 누른 것이다.
            picked.transform.SetAsLastSibling(); // 찍은 지점은 점들 위에 그린다.
            // 몬스터는 몬스터 그림이고, 플레이어는 닌자 가운데, NPC는 캐릭터 가운데 id로 하나를 고른다.
            var sheets = player.Npc == null ? ninjaWalks : walks;
            e = new Entity { renderer = renderer, slash = slash, marker = marker, received = new EntityView(view),
                walk = player.Monster != null ? monsterWalk : sheets[u.Id % sheets.Length] };
            e.hpBack = Bar(renderer.transform, -0.1f, new Color(0, 0, 0, 0.6f));
            e.hpFill = Bar(renderer.transform, -0.2f, Color.red);
            entities.Add(u.Id, e);
        }
        bool damaged = e.received.Receive(state, player, Time.time);
        if (u.Id == mine)
        {
            if (damaged)
                combatAudio.PlayOneShot(hitSound);
            hpHud.Show(e.received.Hp, view.MaxHp);
            prediction.Receive(u, player);
        }
    }

    /// Space를 누르면 내 플레이어에게 공격 메시지를 Unordered로 보내고, 그 로직 tick부터 공격하는 그림을 그린다(docs/adr/0023).
    /// 공격이 끝나기 전이나 죽어 있을 때 누른 것은 서버도 무시하므로 보내지 않는다(Prediction.Attack). 피해는 예측하지 않는다.
    void AttackKey()
    {
        if (!Keyboard.current.spaceKey.wasPressedThisFrame || mine is not uint id || !prediction.Attack())
            return;
        combatAudio.PlayOneShot(slashSound);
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

    /// 시계를 맞춘 뒤 frame마다 지금 누른 방향으로 내 플레이어의 로직 tick을 돌리고(Prediction.Run), 낸 입력을 Unreliable로 보낸다.
    void RunLogicTicks()
    {
        if (prediction == null || x2_clock(client, out var now, out var progress, out var rtt) != X2_OK)
            return;
        foreach (var input in prediction.Run(now, progress, rtt, held.Count > 0 ? held[^1] : Direction.None))
        {
            var packet = new Packet { Input = input }.ToByteArray();
            x2_send(client, Unreliable, packet, (UIntPtr)packet.Length);
        }
    }

    /// entity마다 받은 위치로 이어 그리고(EntityView.At), 카메라를 내 플레이어에 맞춘다.
    /// 로직 tick을 시작한 뒤의 내 플레이어는 예측이 낸 위치에 그리고, 보는 쪽과 걷는 그림을 로컬 입력의 방향으로 정한다.
    /// 걷는 동안 보는 쪽의 걷는 프레임을 돌리고, 서 있으면 첫 프레임이다.
    /// 공격하는 동안 보는 쪽 앞에 공격하는 그림을 그린다. 내 플레이어는 로직 tick으로, 다른 entity는 받은 tick에서 지난 시간으로 센다.
    /// 다쳤으면 위에 남은 HP의 비율만큼 HP 막대를 그리고, 죽었으면 그림과 전체 맵의 점을 모두 숨긴다.
    /// 전체 맵이 켜져 있으면 그 위의 점도 옮긴다. 내 플레이어의 점은 빨갛다.
    void Draw()
    {
        foreach (var (id, e) in entities)
        {
            var r = e.received;
            Vector2 p;
            Facing facing;
            float attacked; // 공격이 시작된 뒤 지난 tick 수
            if (id == mine && prediction.Running)
            {
                var (x, y) = prediction.At;
                p = new Vector2(x, y);
                facing = myFacing.Face(prediction.Direction);
                attacked = prediction.Attacked;
            }
            else
            {
                var (x, y) = r.At(Time.time);
                p = new Vector2(x, y);
                facing = r.Facing;
                attacked = r.Attacked(Time.time);
            }
            e.renderer.transform.position = p;
            e.renderer.sprite = e.walk[facing.WalkFrame(Time.time)];
            DrawSlash(e, facing.Look, attacked);
            var alive = r.Hp > 0;
            e.renderer.enabled = r.BodyVisible(Time.time);
            e.marker.enabled = alive;
            e.slash.enabled &= alive;
            e.hpBack.enabled = e.hpFill.enabled = alive && r.Hp < view.MaxHp;
            e.hpFill.transform.localScale = new Vector3((float)r.Hp / view.MaxHp, BarHeight, 1);
            if (mapScreen.gameObject.activeSelf)
            {
                // 점의 anchor를 맵 그림 안의 비율로 둔다. 화면 크기가 바뀌어도 제자리다.
                e.marker.rectTransform.anchorMin = e.marker.rectTransform.anchorMax = new Vector2(p.x / view.Width, p.y / view.Height);
                e.marker.color = id == mine ? Color.red : Color.white;
            }
            if (id == mine)
            {
                myFacing = facing;
                cam.transform.position = new Vector3(p.x, p.y, -10);
                FillAround(p);
                status.text = $"구역 {r.Zone}  경험치 {r.Exp}";
            }
        }
    }

    /// 공격이 시작된 뒤 attacked tick이 지났으면 공격하는 그림의 프레임들을 공격하는 동안 차례로 보는 쪽 한 칸 앞에 그리고, 공격하지 않으면 끈다.
    /// 그림은 오른쪽을 쳐서, 보는 쪽으로 돌려 놓는다.
    void DrawSlash(Entity e, Direction look, float attacked)
    {
        var frame = (int)(attacked / view.AttackTicks * slashes.Length);
        e.slash.enabled = attacked >= 0 && frame < slashes.Length;
        if (!e.slash.enabled)
            return;
        e.slash.sprite = slashes[frame];
        var (dx, dy) = MapView.Toward(look);
        e.slash.transform.localPosition = new Vector3(dx, dy, -0.1f);
        e.slash.transform.localRotation = Quaternion.Euler(0, 0, Mathf.Atan2(dy, dx) * Mathf.Rad2Deg);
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

    void OnDestroy()
    {
        operatorClient?.Dispose();
        if (client != IntPtr.Zero)
            x2_close(client);
    }
}
