using System;
using System.Buffers.Binary;
using System.Collections.Concurrent;
using System.Collections.Generic;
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
using Process = System.Diagnostics.Process;
using PlayerInput = X2.Visualizer.PlayerInput; // UnityEngine.InputSystem.PlayerInput과 이름이 겹친다.

/// hub가 세션 안에서 재사용하지 않는 id를 서로 떨어진 닫힌 구간으로 기억한다.
public sealed class Despawned
{
    readonly List<(uint first, uint last)> ranges = new();

    // 끝이 id 이상인 첫 구간. 없으면 ranges.Count.
    int Find(uint id)
    {
        int lo = 0, hi = ranges.Count;
        while (lo < hi)
        {
            int mid = lo + (hi - lo) / 2;
            if (ranges[mid].last < id) lo = mid + 1;
            else hi = mid;
        }
        return lo;
    }

    public bool Contains(uint id)
    {
        int i = Find(id);
        return i < ranges.Count && ranges[i].first <= id;
    }

    public void Add(uint id)
    {
        int i = Find(id);
        if (i < ranges.Count && ranges[i].first <= id) return;
        bool left = i > 0 && ranges[i - 1].last == id - 1;
        bool right = i < ranges.Count && ranges[i].first - 1 == id;
        if (left)
        {
            ranges[i - 1] = (ranges[i - 1].first, right ? ranges[i].last : id);
            if (right) ranges.RemoveAt(i);
        }
        else if (right) ranges[i] = (id, ranges[i].last);
        else ranges.Insert(i, (id, id));
    }
}

/// 로그인 화면에서 gw에 붙어 맵을 받고, 내 플레이어의 spawn이 받아들여지면 게임 화면을 연다.
/// hub 시계에 맞춘 로직 tick마다 WASD로 누르고 있는 방향을 입력으로 보내고, 내 플레이어는 서버 답을 기다리지 않고 예측해 그린다.
/// Space를 누르면 내 플레이어에게 공격 메시지를 보내고 서버 답을 기다리지 않고 공격하는 그림을 그린다.
/// 다른 entity는 받은 EntityState로 그린다. 플레이어는 닌자 캐릭터로 그린다.
/// 다친 entity 위에는 HP 막대를 그리고, 죽은 entity는 되살아날 때까지 숨긴다. 내 플레이어가 되살아나면 그 자리에서 예측을 다시 시작한다.
/// 서버 좌표 (x, y)를 Unity (x, y)에 그대로 놓는다. 서버 좌표 1이 타일 한 칸이다.
/// 전체 맵 위에는 받은 구역 배치의 구역마다 범위의 테두리와 소유 node를, 패널에는 구역마다 소유 node와 entity 수를 적는다. 평소 화면에는 구역을 그리지 않는다.
public partial class X2Client : MonoBehaviour
{
    [SerializeField] string gwAddress = "127.0.0.1:9003";
    [SerializeField] string operatorHost = "127.0.0.1";
    [SerializeField] int operatorPort = 9004;
    TcpClient operatorClient;
    readonly SemaphoreSlim operatorWrite = new(1);
    [SerializeField] Theme theme; // UI의 그림, 글꼴, 색, 여백
    // 그림은 Ninja Adventure pack(CC0)의 것이다. 칸은 16px이고 칸 사이에 틈이 없다.
    [SerializeField] Texture2D floor, water, nature, house; // 타일 시트: 풀과 길, 물, 나무와 풀꽃, 건물
    [SerializeField] Texture2D plant, ripples, flag; // 움직이는 그림: 꽃, 물결, 깃발. 프레임 4장이 옆으로 놓여 있다.
    // 캐릭터들의 걷는 그림. 칸이 4×4이고, 열은 아래·위·왼쪽·오른쪽을 보는 그림, 행은 걷는 프레임이다.
    // 플레이어는 고른 캐릭터 스프라이트로, NPC는 id에 해당하는 그림으로 그린다.
    [SerializeField] Texture2D[] characters, ninjas;
    [SerializeField] Texture2D[] monsterPictures; // 몬스터도 캐릭터와 같은 4×4 걷는 시트를 쓴다.
    [SerializeField] Sprite itemPicture;
    [SerializeField] Sprite projectilePicture;
    // 공격하는 그림. 32×32 프레임 4장이 옆으로 놓여 있고 오른쪽을 친다.
    [SerializeField] Texture2D slash;
    [SerializeField] AudioClip slashSound, hitSound; // 내 공격이 시작될 때와 내 HP가 줄었을 때 내는 소리

    [DllImport("x2")] static extern IntPtr x2_connect(string addr);
    [DllImport("x2")] static extern int x2_poll(IntPtr c, byte[] buf, UIntPtr cap);
    [DllImport("x2")] static extern int x2_spawn(IntPtr c, [MarshalAs(UnmanagedType.LPUTF8Str)] string name, float x, float y, byte[] buf, UIntPtr len);
    [DllImport("x2")] static extern int x2_message(IntPtr c, uint id, byte[] buf, UIntPtr len);
    [DllImport("x2")] static extern int x2_input(IntPtr c, byte[] buf, UIntPtr len, int restart, out ulong first, out ulong last, out float progress);
    [DllImport("x2")] static extern void x2_close(IntPtr c);
    [DllImport("x2")] static extern int x2_clock(IntPtr c, out ulong tick);

    // src/ffi.rs의 반환 상태. 이름과 값을 그대로 옮긴다.
    const int X2_OK = 0;
    const int X2_EMPTY = 0;
    const int X2_DISCONNECTED = -1;
    static readonly byte[][] InputContents = ((Direction[])Enum.GetValues(typeof(Direction)))
        .Select(d => new PlayerInput { Direction = d }.ToByteArray()).ToArray();
    // 움직이는 타일의 프레임이 1초에 넘어가는 장 수
    const float TileRate = 4;
    const int ZoomMin = 280, ZoomMax = 710;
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
        new[] { (Sheet.Plant, 0, 0) }, // 꽃
        new[] { (Sheet.Nature, 3, 10), (Sheet.Nature, 4, 10), (Sheet.Nature, 5, 10), (Sheet.Nature, 7, 10), (Sheet.Nature, 9, 10) }, // 풀포기
        new[] { (Sheet.Nature, 1, 10), (Sheet.Nature, 2, 10), (Sheet.Nature, 6, 10) }, // 덤불
        new[] { (Sheet.Nature, 15, 9), (Sheet.Nature, 18, 9) }, // 바위
        new[] { (Sheet.Nature, 0, 0), (Sheet.Nature, 2, 0), (Sheet.Nature, 6, 0), (Sheet.Nature, 16, 0) }, // 나무
        new[] { (Sheet.Nature, 3, 18), (Sheet.Nature, 0, 18), (Sheet.Nature, 9, 18) }, // 큰 나무
        new[] { (Sheet.House, 0, 0), (Sheet.House, 4, 0), (Sheet.House, 8, 0), (Sheet.House, 12, 0) }, // 집
        new[] { (Sheet.House, 16, 0) }, // 가게
        new[] { (Sheet.House, 16, 16), (Sheet.House, 19, 16) }, // 좌판
        new[] { (Sheet.House, 16, 14), (Sheet.House, 17, 14), (Sheet.House, 18, 14) }, // 통
        new[] { (Sheet.Flag, 0, 0) }, // 깃발
        new[] { (Sheet.House, 1, 15) }, // 조각상
        new[] { (Sheet.House, 0, 5) }, // 문
    };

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
    readonly Dictionary<uint, EntityPictures.Picture> entities = new();
    readonly Despawned despawned = new();
    // 운영자 연결의 받기 thread가 읽은 것. packet이 null이면 그 연결이 끊긴 것이다.
    readonly ConcurrentQueue<(TcpClient from, Packet packet)> operatorPackets = new();
    readonly List<uint> stale = new(); // 이번 frame에 지울, 관심 범위를 벗어난 entity의 id
    readonly List<Direction> held = new(); // 눌려 있는 방향 키. 누른 순서대로다.
    readonly HashSet<Vector2Int> filled = new(); // 타일을 채운 조각의 번호
    IntPtr client;
    MapView view; // 서버가 준 맵. 받기 전에는 null이다.
    bool sendLogin, awaitingSpawn;
    string requestedNickname, rejected;
    uint selectedSprite, requestedSprite;
    InputField address, nickname;
    Button connect;
    Image preview;
    Text loginStatus;
    uint? mine => view?.Mine; // 첫 Spawned로 받은 내 entity id
    uint npcSerial;
    Prediction prediction; // 내 플레이어의 예측. 첫 Spawned를 받으면 만든다.
    AudioSource combatAudio;
    Facing myFacing = Facing.Down; // 내 플레이어를 그린 보는 쪽. 예측하는 동안 로컬 입력의 방향으로 바꾼다.
    Camera cam;
    Image login; // 내 플레이어의 Spawned를 받을 때까지 켜 둔다.
    Image mapScreen; // 전체 맵 화면. 화면을 어둡게 덮는 바탕이고 M으로 켜고 끈다.
    RawImage fullMap; // 전체 맵 화면 안의 맵 그림. 처음 켤 때 그린다.
    PlayerHpHud hpHud;
    Image picked; // 전체 맵 위의 찍은 지점. 찍기 전에는 끈다.
    Vector2 pickedAt; // 찍은 지점의 서버 좌표
    bool zoomGrounds;
    Text zoomLabel;
    Image[] fighting;
    RectTransform measurementPanel, zonePanel;
    Button npcPoint, botPoint, npcSpread, botSpread;
    Process bots;
    TextWriter botsLog;
    int botTotal;
    const int MaxBots = 1023;
    readonly ZoneView zones = new(); // 받은 구역 배치
    // 그리고 있는 구역과 이번 frame에 그릴 구역. 구역 번호 순이다.
    List<(ZoneInfo info, bool pending)> drawnZones = new(), shownZones = new();
    readonly List<RectTransform> zoneLabels = new();
    readonly List<Text> zoneRows = new(); // 패널의 구역 줄. drawnZones 순서다.
    readonly Dictionary<uint, int> zoneEntities = new(); // 구역 번호 → 받은 EntityState의 구역 번호가 그것인 entity 수
    Text standbyLabel;
    // [병합]을 먼저 누른 구역의 버튼 글과 번호. 다른 구역의 [병합]을 누르면 둘을 합친다. 구역 줄을 다시 만들면 버튼이 없어져 고른 것도 풀린다.
    Text mergeFirst;
    uint mergeZone;
    RectTransform zoneList; // 패널에서 구역 줄을 늘어놓는 곳
    Sprite frame; // 구역 테두리. 한 픽셀 테두리를 9-slice로 늘린다.
    RectTransform zoneLayer; // 맵 그림을 덮고 구역 테두리를 담는다. entity의 점과 찍은 지점은 그 위에 그린다.
    EntityPictures entityPictures;
    Tilemap ground, decor, roofs;
    TileBase gateRoof;
    TileBase[] grass; // 풀 바닥의 그림들. 칸마다 하나를 고른다.
    TileBase[] road, lake; // 길과 물의 그림. 이웃의 비트(Neighbors)마다 하나다.
    TileBase ripple; // 물결
    TileBase[][] props; // pictures대로 만든 얹는 그림. 맵을 받으면 만든다.

    void Start()
    {
        cam = Camera.main;
        combatAudio = gameObject.AddComponent<AudioSource>();
        var slashes = new Sprite[slash.width / slash.height];
        for (int k = 0; k < slashes.Length; k++)
            slashes[k] = Sprite.Create(slash, new Rect(k * slash.height, 0, slash.height, slash.height), new Vector2(0.5f, 0.5f), 16, 0, SpriteMeshType.FullRect);
        var bar = Sprite.Create(Texture2D.whiteTexture, new Rect(0, 0, 4, 4), new Vector2(0, 0.5f), 4);
        entityPictures = new EntityPictures(Array.ConvertAll(ninjas, Walk), Array.ConvertAll(characters, Walk), Array.ConvertAll(monsterPictures, Walk), itemPicture, projectilePicture, slashes, bar, theme.font);
        var grid = new GameObject("Map").AddComponent<Grid>();
        ground = Layer(grid, "Ground", 0);
        decor = Layer(grid, "Decor", 1);
        roofs = Layer(grid, "Roofs", 3);
        // 바닥은 둘레를 늘린 한 장에서 자른다. 풀은 절반이 민무늬다.
        var atlas = new ExtrudedAtlas();
        var plain = Still(atlas.Cell(floor, 0, 12));
        grass = new TileBase[] { plain, plain, plain, plain, Still(atlas.Cell(floor, 1, 12)), Still(atlas.Cell(floor, 2, 12)), Still(atlas.Cell(floor, 3, 12)), Still(atlas.Cell(floor, 4, 12)) };
        road = Edged(atlas, floor, 0, 7);
        lake = Edged(atlas, water, 0, 6);
        ripple = Moves(k => atlas.Cell(ripples, k, 0));
        atlas.Apply();
        // UI 레이어. 카메라 앞에 그려 월드를 덮는다. 픽셀 그림이 뭉개지지 않게 화면 픽셀에 맞춰 그린다.
        var canvas = new GameObject("UI").AddComponent<Canvas>();
        canvas.renderMode = RenderMode.ScreenSpaceCamera;
        canvas.worldCamera = cam;
        canvas.sortingOrder = 5;
        canvas.pixelPerfect = true;
        canvas.gameObject.AddComponent<GraphicRaycaster>();
        new GameObject("EventSystem", typeof(EventSystem), typeof(InputSystemUIInputModule));
        // 구역 테두리는 한 픽셀 테두리를 둔 흰 3×3 그림을 늘려 그린다.
        var outline = new Texture2D(3, 3, TextureFormat.RGBA32, false) { filterMode = FilterMode.Point };
        outline.SetPixels32(new Color32[] { Color.white, Color.white, Color.white, Color.white, Color.clear, Color.white, Color.white, Color.white, Color.white });
        outline.Apply();
        frame = Sprite.Create(outline, new Rect(0, 0, 3, 3), new Vector2(0.5f, 0.5f), 100, 0, SpriteMeshType.FullRect, Vector4.one);
        // 맵 그림은 창의 가로세로 비와 상관없이 가운데에서 가장 크게 그린다. 세로로 긴 창에서 패널 옆에 두면 그림이 패널 너비만큼 작아진다.
        mapScreen = Cover<Image>("Full Map", canvas.transform);
        mapScreen.color = new Color(0, 0, 0, 0.6f);
        var area = (RectTransform)new GameObject("Area", typeof(RectTransform)).transform;
        area.SetParent(mapScreen.transform, false);
        area.anchorMin = Vector2.zero;
        area.anchorMax = Vector2.one;
        ControlPanel(mapScreen.transform);
        var viewport = new GameObject("Viewport", typeof(RectTransform), typeof(RectMask2D)).GetComponent<RectTransform>();
        viewport.SetParent(area, false);
        var fit = viewport.gameObject.AddComponent<AspectRatioFitter>();
        fit.aspectMode = AspectRatioFitter.AspectMode.FitInParent;
        fit.aspectRatio = 1;
        fullMap = Cover<RawImage>("Picture", viewport);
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
        var toggle = theme.Button(viewport, "전체 보기", ToggleZoom);
        var toggleRect = (RectTransform)toggle.transform;
        toggleRect.anchorMin = toggleRect.anchorMax = toggleRect.pivot = Vector2.zero;
        toggleRect.anchoredPosition = Vector2.one * theme.padding;
        var buttonSize = toggle.gameObject.AddComponent<ContentSizeFitter>();
        buttonSize.horizontalFit = buttonSize.verticalFit = ContentSizeFitter.FitMode.PreferredSize;
        zoomLabel = toggle.GetComponentInChildren<Text>();
        mapScreen.gameObject.SetActive(false);
        hpHud = new PlayerHpHud(canvas.transform, theme, bar, Margin);
        // 두 막대가 맵을 가리지 않게 그 높이만큼 아래를 비우고, 그림이 가운데에 오게 위도 같이 비운다.
        var gap = hpHud.Height + 2 * Margin;
        area.offsetMin = new Vector2(Margin, gap);
        area.offsetMax = new Vector2(-Margin, -gap);
        login = Cover<Image>("Login", canvas.transform);
        login.color = Color.black;
        var form = theme.Panel(login.transform);
        var server = theme.Row(form);
        theme.Label(server, "서버");
        address = theme.Field(server, 200);
        address.text = gwAddress;
        var identity = theme.Row(form);
        theme.Label(identity, "닉네임");
        nickname = theme.Field(identity, 120);
        var sprites = theme.Row(form);
        theme.Label(sprites, "캐릭터 스프라이트");
        preview = new GameObject("Preview").AddComponent<Image>();
        preview.transform.SetParent(sprites, false);
        preview.sprite = entityPictures.Preview(0);
        theme.Button(sprites, "다음", () => SelectSprite((selectedSprite % (uint)ninjas.Length + 1) % (uint)ninjas.Length));
        connect = theme.Button(form, "접속", () => Login(address.text, nickname.text, selectedSprite));
        connect.interactable = false;
        nickname.onValueChanged.AddListener(value => {
            int end = 0;
            for (int n = 0; end < value.Length && n < 12; n++)
                end += char.IsSurrogatePair(value, end) ? 2 : 1;
            if (end < value.Length) nickname.SetTextWithoutNotify(value.Substring(0, end));
            connect.interactable = !sendLogin && !awaitingSpawn && !string.IsNullOrWhiteSpace(nickname.text);
        });
        loginStatus = theme.Label(form, "");
        OpenControl();
    }

    void SelectSprite(uint sprite)
    {
        selectedSprite = sprite;
        preview.sprite = entityPictures.Preview(sprite);
    }

    bool Login(string gw, string name, uint sprite)
    {
        if (client == IntPtr.Zero)
        {
            client = x2_connect(gw);
            if (client == IntPtr.Zero) return false;
            gwAddress = address.text = gw;
            address.interactable = false;
            Request();
        }
        nickname.SetTextWithoutNotify(name);
        requestedNickname = name;
        requestedSprite = sprite;
        SelectSprite(sprite);
        sendLogin = true;
        connect.interactable = false;
        loginStatus.text = "접속 중";
        return true;
    }

    void ControlPanel(Transform parent)
    {
        measurementPanel = theme.Panel(parent);
        measurementPanel.anchorMin = measurementPanel.anchorMax = measurementPanel.pivot = Vector2.up;
        measurementPanel.anchoredPosition = new Vector2(Margin, -Margin);
        (npcPoint, npcSpread) = SpawnRow("NPC", "선택한 위치에 spawn", "균등", SpawnNpcs);
        (botPoint, botSpread) = SpawnRow("봇", "선택한 위치에 봇", "균등 봇", (n, point) => {
            string error = SetBots(botTotal + n, point);
            if (error != null) Debug.LogWarning(error);
        });
        zonePanel = theme.Panel(parent);
        zonePanel.anchorMin = zonePanel.anchorMax = zonePanel.pivot = Vector2.one;
        zonePanel.anchoredPosition = new Vector2(-Margin, -Margin);
        var header = theme.Row(zonePanel);
        theme.Label(header, "구역", 60);
        standbyLabel = theme.Label(header, "대기 node: -");
        zoneList = theme.Column(zonePanel);
        zoneList.gameObject.AddComponent<LayoutElement>().minWidth = ZoneRowWidth * theme.scale;
    }

    (Button point, Button spread) SpawnRow(string label, string pointLabel, string spreadLabel, Action<int, bool> spawn)
    {
        var row = theme.Row(measurementPanel);
        theme.Label(row, label);
        var count = theme.Field(row, 44);
        count.characterLimit = 4;
        count.contentType = InputField.ContentType.IntegerNumber;
        count.text = "10";
        void Submit(bool point)
        {
            if (int.TryParse(count.text, out var n) && n > 0) spawn(n, point);
        }
        var point = theme.Button(row, pointLabel, () => Submit(true));
        var spread = theme.Button(row, spreadLabel, () => Submit(false));
        point.interactable = spread.interactable = false;
        return (point, spread);
    }

    /// 전체 맵에서 누른 자리를 찍는다.
    void Pick()
    {
        var rect = fullMap.rectTransform;
        RectTransformUtility.ScreenPointToLocalPointInRectangle(rect, Mouse.current.position.ReadValue(), cam, out var local);
        var at = Rect.PointToNormalized(rect.rect, local);
        Pick(new Vector2(at.x * view.Width, at.y * view.Height));
    }

    void Pick(Vector2 at)
    {
        pickedAt = at;
        picked.rectTransform.anchorMin = picked.rectTransform.anchorMax = new Vector2(at.x / view.Width, at.y / view.Height);
        picked.enabled = true;
        npcPoint.interactable = botPoint.interactable = mine != null;
    }

    (float x, float y)[] Positions(int count, bool point) =>
        point ? view.Scatter(pickedAt.x, pickedAt.y, count, 40) : view.Spread(count);

    public static string NpcNickname(uint owner, uint serial)
    {
        ulong id = ((ulong)owner << 32) | serial;
        return "주" + Convert.ToBase64String(BitConverter.GetBytes(id)).TrimEnd('=');
    }

    /// 자리마다 NPC 하나를 spawn 요청한다. 내용에는 종류만 적고 게임 상태는 게임이 만든다(docs/specs/world/entity-lifecycle.md).
    void SpawnNpcs(int count, bool point)
    {
        var npc = new Player { Npc = new Npc() }.ToByteArray();
        foreach (var (x, y) in Positions(count, point))
            x2_spawn(client, NpcNickname(mine.Value, npcSerial++), x, y, npc, (UIntPtr)npc.Length);
    }

    string SetBots(int total, bool point)
    {
        if (total < 0 || total > MaxBots) return $"관측 클라이언트를 제외한 봇 목표 수는 0~{MaxBots}다";
        try
        {
            if (bots != null && bots.HasExited) CloseBots();
            var line = new System.Text.StringBuilder().Append(total);
            if (total > botTotal)
            {
                var at = Positions(total - botTotal, point);
                if (at.Length != total - botTotal) return "걸을 수 있는 spawn 자리가 부족함";
                foreach (var (x, y) in at) line.Append(Invariant($" {x:R} {y:R}"));
            }
            if (bots == null)
            {
                string path = Argument("-bots");
                if (path == null && Application.isEditor)
                    path = Path.GetFullPath(Path.Combine(Application.dataPath, "../../../target/release/bots"));
                if (path == null) return "-bots 실행 파일 경로가 필요함";
                string log = Argument("-bots-log");
                // -bots-ground가 있으면 모든 봇이 그 사냥터로 간다. 없으면 봇마다 가장 가까운 사냥터로 간다.
                var info = new System.Diagnostics.ProcessStartInfo(path, $"{gwAddress} --stdin {Argument("-bots-ground")}".TrimEnd()) {
                    UseShellExecute = false, RedirectStandardInput = true,
                    RedirectStandardOutput = log != null, RedirectStandardError = log != null
                };
                if (log != null) botsLog = TextWriter.Synchronized(new StreamWriter(log, append: true) { AutoFlush = true });
                bots = Process.Start(info);
                if (botsLog != null)
                {
                    void Log(object _, System.Diagnostics.DataReceivedEventArgs e)
                    {
                        if (e.Data != null) botsLog.WriteLine(e.Data);
                    }
                    bots.OutputDataReceived += Log;
                    bots.ErrorDataReceived += Log;
                    bots.BeginOutputReadLine();
                    bots.BeginErrorReadLine();
                }
            }
            bots.StandardInput.WriteLine(line.ToString());
            botTotal = total;
            return null;
        }
        catch (Exception e) when (e is IOException || e is System.ComponentModel.Win32Exception || e is UnauthorizedAccessException)
        {
            CloseBots();
            return e.Message;
        }
    }

    void CloseBots()
    {
        if (bots != null)
        {
            bots.StandardInput.Close();
            bots.WaitForExit();
            bots.Dispose();
            bots = null;
        }
        botsLog?.Dispose();
        botsLog = null;
        botTotal = 0;
    }

    /// 캐릭터 시트의 걷는 그림 16장. 열 × 4 + 프레임 순서다.
    static Sprite[] Walk(Texture2D sheet)
    {
        var walk = new Sprite[16];
        int size = sheet.width / 4;
        for (int k = 0; k < 16; k++)
            walk[k] = Sprite.Create(sheet, new Rect(k / 4 * size, (3 - k % 4) * size, size, size), new Vector2(0.5f, 0.5f), 16, 0, SpriteMeshType.FullRect);
        return walk;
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

    /// frame(0)부터 frame(3)까지 4장이 도는 타일
    static Moving Moves(Func<int, Sprite> frame)
    {
        var tile = ScriptableObject.CreateInstance<Moving>();
        tile.frames = new[] { frame(0), frame(1), frame(2), frame(3) };
        return tile;
    }

    /// 시트 from의 (col, row) 칸부터 바닥 시트의 배치로 놓인 그림들. 이웃의 비트로 찾는다.
    static TileBase[] Edged(ExtrudedAtlas atlas, Texture2D from, int col, int row)
    {
        var tiles = new TileBase[256];
        for (int near = 0; near < tiles.Length; near++)
            if (MapView.Edge(near) is { } cell)
                tiles[near] = Still(atlas.Cell(from, col + cell.col, row + cell.row));
        return tiles;
    }

    /// 타일 종류마다 얹는 그림을 pictures대로 만든다. 그림의 크기가 맵에 실려 오므로 맵을 받은 뒤에 부른다.
    void Props()
    {
        TileBase bloom = Moves(k => Cell(plant, k, 0)), waving = Moves(k => Cell(flag, k, 0));
        props = new TileBase[pictures.Length][];
        for (int k = 0; k < pictures.Length; k++)
        {
            var spec = view.Spec((TileKind)k);
            if ((TileKind)k == TileKind.Gate)
            {
                var (_, col, row) = pictures[k][0];
                gateRoof = Still(Cell(house, col, row, (int)spec.Width));
                props[k] = new TileBase[] { Still(Cell(house, col, row + 1, (int)spec.Width)) };
                continue;
            }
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
        if (control?.IsListening == true) RecordFrame();
        while (operatorPackets.TryDequeue(out var received))
            FromOperator(received.from, received.packet);
        if (client == IntPtr.Zero)
            return;
        int n;
        while ((n = x2_poll(client, buf, (UIntPtr)buf.Length)) > X2_EMPTY)
        {
            var packet = Packet.Parser.ParseFrom(buf, 0, n);
            switch (packet.BodyCase)
            {
                case Packet.BodyOneofCase.Map:
                    view = new MapView(MapContent.Parser.ParseFrom(packet.Map.Content));
                    Props();
                    cam.transform.position = new Vector3(view.Start.x, view.Start.y, -10);
                    FillAround(new Vector2(view.Start.x, view.Start.y));
                    break;
                case Packet.BodyOneofCase.EntityState:
                    // 맵을 받기 전에는 게임 화면이 없다(docs/specs/game/map.md). node가 tick마다 모든 entity의 상태를 보내니 버려도 다음 것이 채운다.
                    if (view != null)
                        Receive(packet.EntityState);
                    break;
                case Packet.BodyOneofCase.Spawned:
                    // hub는 소유 node가 없는 구역의 spawn을 쥐었다가 소유 node가 생기면 Spawned를 보내므로(docs/specs/world/entity-lifecycle.md) Spawned는 요청 순서로 오지 않는다.
                    // 그래서 내 플레이어의 Spawned를 받기 전에는 NPC를 spawn하지 않는다.
                    if (mine == null)
                    {
                        view.SetMine(packet.Spawned.Id);
                        awaitingSpawn = false;
                        login.gameObject.SetActive(false);
                        prediction = new Prediction(view, Debug.Log);
                        // Unreliable인 첫 상태가 Spawned보다 먼저 왔어도 곧바로 내 HUD를 보인다.
                        if (entities.TryGetValue(packet.Spawned.Id, out var existing))
                            hpHud.Show(existing.Received, view);
                        npcPoint.interactable = botPoint.interactable = picked.enabled;
                        npcSpread.interactable = botSpread.interactable = true;
                    }
                    break;
                case Packet.BodyOneofCase.SpawnRejected:
                    rejected = packet.SpawnRejected.Reason.ToString();
                    if (mine != null) Debug.LogWarning($"NPC spawn: {rejected}");
                    else
                    {
                        awaitingSpawn = false;
                        loginStatus.text = rejected;
                        connect.interactable = !string.IsNullOrWhiteSpace(nickname.text);
                    }
                    break;
                case Packet.BodyOneofCase.Despawn:
                    Despawn(packet.Despawn.Id);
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
            if (mine == null)
            {
                sendLogin = awaitingSpawn = false;
                view = null;
                loginStatus.text = "연결 끊김";
                address.interactable = true;
                connect.interactable = !string.IsNullOrWhiteSpace(nickname.text);
            }
            return;
        }
        // 맵을 받기 전에는 게임 화면에 들어가지 않는다(docs/specs/game/map.md).
        if (view == null)
            return;
        ForgetStale();
        if (mine == null)
        {
            if (sendLogin)
            {
                var content = new Player { Sprite = requestedSprite }.ToByteArray();
                sendLogin = false;
                int result = x2_spawn(client, requestedNickname, view.Start.x, view.Start.y, content, (UIntPtr)content.Length);
                awaitingSpawn = result == X2_OK;
                if (!awaitingSpawn)
                {
                    loginStatus.text = $"접속 요청 전송 실패 ({result})";
                    connect.interactable = !string.IsNullOrWhiteSpace(nickname.text);
                }
            }
            return;
        }
        ReadKeys();
        RunLogicTicks();
        if (Keyboard.current.spaceKey.wasPressedThisFrame)
            Attack();
        if (Keyboard.current.mKey.wasPressedThisFrame)
            ShowMap(!mapScreen.gameObject.activeSelf);
        if (mapScreen.gameObject.activeSelf && Keyboard.current.zKey.wasPressedThisFrame)
            ToggleZoom();
        if (mapScreen.gameObject.activeSelf)
            DrawZones();
        Draw();
    }

    /// 전체 맵 화면을 켜고 끈다. 맵 그림은 처음 켤 때 그린다.
    void ShowMap(bool on, bool grounds = true)
    {
        if (on && fullMap.texture == null)
        {
            fullMap.texture = DrawMap();
            fighting = new Image[view.Grounds.Count];
            for (int i = 0; i < fighting.Length; i++)
            {
                var g = view.Grounds[i];
                var tint = Cover<Image>("전투", fullMap.transform);
                tint.transform.SetAsFirstSibling();
                tint.rectTransform.anchorMin = new Vector2(g.X0 / view.Width, g.Y0 / view.Height);
                tint.rectTransform.anchorMax = new Vector2(g.X1 / view.Width, g.Y1 / view.Height);
                tint.color = new Color32(212, 12, 28, 240);
                tint.raycastTarget = false;
                fighting[i] = tint;
            }
        }
        if (on)
        {
            if (zoomGrounds != grounds)
            {
                zoomGrounds = grounds;
                for (int i = 0; i < zoneLabels.Count; i++)
                    PlaceZoneLabel(zoneLabels[i], drawnZones[i].info);
            }
            zoomLabel.text = grounds ? "전체 보기" : "사냥터 확대";
            float span = ZoomMax - ZoomMin;
            fullMap.rectTransform.anchorMin = grounds ? Vector2.one * (-ZoomMin / span) : Vector2.zero;
            fullMap.rectTransform.anchorMax = grounds ? new Vector2(view.Width - ZoomMin, view.Height - ZoomMin) / span : Vector2.one;
        }
        mapScreen.gameObject.SetActive(on);
    }

    void ToggleZoom() => ShowMap(true, !zoomGrounds);

    /// hub 시계의 지금 tick에 그릴 구역이 바뀌었으면 전체 맵의 테두리와 패널의 구역 줄을 다시 만들고, 구역 줄의 entity 수를 센다.
    /// 시계를 맞추기 전에는 tick을 몰라 그리던 대로 둔다.
    void DrawZones()
    {
        var width = measurementPanel.rect.width + zonePanel.rect.width;
        var scale = Mathf.Min(1, (Screen.width - 3 * Margin) / width);
        measurementPanel.localScale = zonePanel.localScale = Vector3.one * scale;
        for (int i = 0; i < fighting.Length; i++)
            fighting[i].enabled = view.Fighting(i, Time.time);
        if (x2_clock(client, out var now) != X2_OK)
            return;
        zones.At(now, shownZones);
        if (!shownZones.SequenceEqual(drawnZones))
        {
            (drawnZones, shownZones) = (shownZones, drawnZones);
            foreach (var label in zoneLabels) Destroy(label.parent.gameObject);
            foreach (var row in zoneRows) Destroy(row.transform.parent.gameObject);
            zoneLabels.Clear();
            zoneRows.Clear();
            foreach (var (info, pending) in drawnZones)
                DrawZone(info, pending);
        }
        zoneEntities.Clear();
        foreach (var e in entities.Values)
            zoneEntities[e.Received.Zone] = zoneEntities.GetValueOrDefault(e.Received.Zone) + 1;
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
        label.rectTransform.pivot = Vector2.up;
        PlaceZoneLabel(label.rectTransform, info);
        zoneLabels.Add(label.rectTransform);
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
    }

    void PlaceZoneLabel(RectTransform label, ZoneInfo info) =>
        label.anchorMin = label.anchorMax = zoomGrounds
            ? new Vector2(Mathf.InverseLerp(info.XMin, info.XMax, ZoomMin), Mathf.InverseLerp(info.YMin, info.YMax, ZoomMax))
            : Vector2.up;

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

    /// 운영자 입구에 붙어 있지 않으면 붙고, packet이 있으면 보낸다. 동시에 누른 요청의 frame이 섞이지 않게 쓴다.
    /// 로그인할 때 붙어 월드 전체의 EntityState를 받는다(docs/specs/world/interest.md). 입구에 닿지 않는 클라이언트는 gw로 관심 범위의 것만 받는다.
    async void Request(Packet packet = null)
    {
        await operatorWrite.WaitAsync();
        try
        {
            if (!this) return;
            if (operatorClient == null)
            {
                operatorClient = new TcpClient();
                await operatorClient.ConnectAsync(operatorHost, operatorPort);
                var connection = operatorClient;
                new Thread(() => ReadOperator(connection)) { IsBackground = true, Name = "operator" }.Start();
            }
            if (packet == null) return;
            var stream = operatorClient.GetStream();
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

    /// 운영자 연결의 frame을 읽어 Update에 넘기고, 끝나면 끊김을 넘긴다.
    /// 월드 전체의 EntityState가 오므로 thread에서 묶어 읽는다. await로 읽으면 frame 하나마다 Unity의 다음 frame을 기다린다.
    void ReadOperator(TcpClient connection)
    {
        try
        {
            var stream = new BufferedStream(connection.GetStream(), 64 * 1024);
            var header = new byte[4];
            var body = new byte[1024 * 1024];
            while (true)
            {
                ReadFully(stream, header, header.Length);
                int size = BinaryPrimitives.ReadInt32BigEndian(header);
                if (size < 0 || size > body.Length) throw new IOException("운영자 frame 길이 오류");
                ReadFully(stream, body, size);
                operatorPackets.Enqueue((connection, Packet.Parser.ParseFrom(body, 0, size)));
            }
        }
        catch (Exception e) when (e is IOException || e is SocketException || e is ObjectDisposedException)
        {
            Debug.LogWarning($"운영자 연결 종료: {e.Message}");
        }
        finally
        {
            connection.Dispose();
            operatorPackets.Enqueue((connection, null));
        }
    }

    static void ReadFully(Stream stream, byte[] bytes, int count)
    {
        for (int offset = 0; offset < count;)
        {
            int n = stream.Read(bytes, offset, count - offset);
            if (n == 0) throw new EndOfStreamException();
            offset += n;
        }
    }

    /// 운영자 연결로 받은 EntityState와 Despawn을 gw로 온 것과 같이 받는다. 두 길로 겹쳐 온 상태는 EntityView가 걸러 낸다.
    /// 구역 배치는 gw로 온 것만 쓴다. 두 길의 배치가 엇갈려 와 옛 배치로 돌아가지 않게 한다.
    void FromOperator(TcpClient from, Packet packet)
    {
        switch (packet?.BodyCase)
        {
            case null:
                if (operatorClient == from) operatorClient = null;
                break;
            case Packet.BodyOneofCase.EntityState when view != null:
                Receive(packet.EntityState);
                break;
            case Packet.BodyOneofCase.Despawn:
                Despawn(packet.Despawn.Id);
                break;
            case Packet.BodyOneofCase.RequestRejected:
                Debug.LogWarning($"요청 거절: {packet.RequestRejected.Reason}");
                break;
        }
    }

    /// 그리는 값은 entity마다 EntityView가 tick이 가장 큰 EntityState에서 낸다. 내 플레이어의 예측과 조정은 Prediction이 한다.
    void Receive(EntityState state)
    {
        var u = state.Update;
        if (despawned.Contains(u.Id)) return;
        var player = Player.Parser.ParseFrom(u.State);
        if (!entities.TryGetValue(u.Id, out var e))
        {
            e = entityPictures.Create(u.Id, player, view, fullMap.transform);
            picked.transform.SetAsLastSibling(); // 찍은 지점은 점들 위에 그린다.
            entities.Add(u.Id, e);
        }
        bool damaged = e.Received.Receive(state, player, Time.time);
        if (u.Id == mine)
        {
            if (damaged)
                combatAudio.PlayOneShot(hitSound);
            hpHud.Show(e.Received, view);
            prediction.Receive(u, player);
        }
    }

    void Despawn(uint id)
    {
        despawned.Add(id);
        Forget(id);
    }

    void Forget(uint id)
    {
        if (entities.Remove(id, out var gone))
        {
            view.Forget(id);
            gone.Despawn();
        }
    }

    /// EntityState가 끊긴 entity를 지운다(EntityView.Stale). despawned에는 넣지 않아, 관심 범위에 다시 들어와 받은 EntityState가 다시 만든다(docs/specs/world/interest.md).
    void ForgetStale()
    {
        foreach (var (id, e) in entities)
            if (e.Received.Stale(Time.time))
                stale.Add(id);
        foreach (var id in stale)
            Forget(id);
        stale.Clear();
    }

    /// 내 플레이어에게 공격 메시지를 Unordered로 보내고, 그 로직 tick부터 공격하는 그림을 그린다(docs/specs/world/simulation.md).
    /// 공격이 끝나기 전이나 죽어 있을 때는 서버도 무시하므로 보내지 않고 false다(Prediction.Attack). 피해는 예측하지 않는다.
    bool Attack()
    {
        if (mine is not uint id || !prediction.Attack())
            return false;
        combatAudio.PlayOneShot(slashSound);
        var content = new MessageContent { Attack = new Attack() }.ToByteArray();
        x2_message(client, id, content, (UIntPtr)content.Length);
        return true;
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

    /// 세션이 보낸 입력의 tick만 같은 방향으로 예측한다.
    void RunLogicTicks()
    {
        if (prediction == null || !prediction.Ready)
            return;
        var direction = Pressed();
        var content = InputContents[(int)direction];
        if (x2_input(client, content, (UIntPtr)content.Length, prediction.Running ? 0 : 1, out var first, out var last, out var progress) == X2_OK)
            prediction.Run(first, last, progress, direction);
    }

    (float x, float y) DrawnPosition(uint id, EntityView received) =>
        id == mine && prediction.Running ? prediction.At : received.At(Time.time);

    /// entity마다 받은 위치로 이어 그리고(EntityView.At), 카메라를 내 플레이어에 맞춘다.
    /// 로직 tick을 시작한 뒤의 내 플레이어는 예측이 낸 위치에 그리고, 보는 쪽과 걷는 그림을 로컬 입력의 방향으로 정한다.
    void Draw()
    {
        foreach (var (id, e) in entities)
        {
            var r = e.Received;
            var (x, y) = DrawnPosition(id, r);
            var p = new Vector2(x, y);
            Facing facing;
            float attacked; // 공격이 시작된 뒤 지난 tick 수
            if (id == mine && prediction.Running)
            {
                facing = myFacing.Face(prediction.Direction);
                attacked = prediction.Attacked;
            }
            else
            {
                facing = r.Facing;
                attacked = r.Attacked(Time.time);
            }
            e.Draw(p, facing, attacked, Time.time, mapScreen.gameObject.activeSelf, id == mine);
            if (id == mine)
            {
                myFacing = facing;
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
            if (kind == (int)TileKind.Gate)
                roofs.SetTile(new Vector3Int(x, y + 1, 0), gateRoof);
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
        // 점선을 확대 범위 바로 밖에 칠해 확대하면 보이지 않게 한다.
        Color32 dash = new(255, 226, 100, 255);
        for (int i = ZoomMin; i < ZoomMax; i++)
            if ((i - ZoomMin) % 26 < 16)
                for (int w = 0; w < 6; w++)
                {
                    var color = w is 0 or 5 ? zoneColor : dash;
                    pixels[(ZoomMin - 1 - w) * view.Width + i] = pixels[(ZoomMax + w) * view.Width + i] = color;
                    pixels[i * view.Width + ZoomMin - 1 - w] = pixels[i * view.Width + ZoomMax + w] = color;
                }
        var texture = new Texture2D(view.Width, view.Height);
        texture.SetPixels32(pixels);
        texture.Apply();
        return texture;
    }

    void OnDestroy()
    {
        CloseBots();
        operatorClient?.Dispose();
        control?.Close();
        if (client != IntPtr.Zero)
            x2_close(client);
    }
}
