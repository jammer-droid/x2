using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Net;
using System.Text;
using UnityEngine;
using X2;
using X2.Visualizer;

/// 에이전트가 HTTP로 로그인 화면과 컨트롤 패널, 키를 대신 누르고, 화면과 상태를 읽는 입구.
/// Editor의 Play 모드에서는 controlPort에, 빌드에서는 실행 인자 `-control <포트>`를 받았을 때만 그 포트에 연다.
/// await 뒤는 Unity의 SynchronizationContext로 메인 스레드에서 돌아, 요청은 Unity 객체를 그대로 만진다.
public partial class X2Client
{
    [SerializeField] int controlPort = 9010;
    HttpListener control;
    readonly LinkedList<Direction> movePresses = new();
    readonly float[] frameTimes = new float[120]; // 최근 frame 시간(초). frameCount로 돌려 쓴다.
    int frameCount;

    static string Argument(string name)
    {
        var args = Environment.GetCommandLineArgs();
        int at = Array.IndexOf(args, name);
        return at >= 0 && at + 1 < args.Length ? args[at + 1] : null;
    }

    async void OpenControl()
    {
        string port = Argument("-control");
        if (port != null)
            controlPort = int.Parse(port);
        else if (!Application.isEditor)
            return;
        control = new HttpListener();
        control.Prefixes.Add($"http://127.0.0.1:{controlPort}/");
        control.Start();
        try
        {
            while (true)
                Handle(await control.GetContextAsync());
        }
        catch (Exception e) when (e is HttpListenerException || e is ObjectDisposedException) { }
    }

    static string LoginNickname(string value)
    {
        string name = value.Trim();
        if (name.Length <= 13) return name;
        var elements = StringInfo.GetTextElementEnumerator(name);
        int end = name.Length;
        for (int i = 0; elements.MoveNext(); i++)
            if (i == 13) { end = elements.ElementIndex; break; }
        // 결합 문자가 몰린 한 글자도 패킷을 넘지 않게 한다.
        if (end > 26) end = char.IsHighSurrogate(name[25]) ? 25 : 26;
        if (end == name.Length) return name;
        // 잘린 자리의 공백을 hub가 지워 12자 이하가 되지 않게 한다.
        return char.IsWhiteSpace(name[end - 1]) ? name.Substring(0, end - 1) + "…" : name.Substring(0, end);
    }

    async void Handle(HttpListenerContext c)
    {
        var q = c.Request.QueryString;
        switch (c.Request.HttpMethod, c.Request.Url.AbsolutePath)
        {
            case ("POST", "/login") when mine != null:
                Reply(c, 409, "이미 접속함");
                break;
            case ("POST", "/login") when awaitingSpawn:
                Reply(c, 409, "접속 중");
                break;
            case ("POST", "/login"):
                if (!uint.TryParse(q["sprite"] ?? "0", out var sprite)) Reply(c, 400, "캐릭터 스프라이트 번호를 읽지 못함");
                else if (Login(q["gw"] ?? "", LoginNickname(q["nickname"] ?? ""), sprite)) Reply(c, 200, "ok");
                else Reply(c, 400, "주소를 읽지 못함");
                break;
            case ("POST", "/spawn" or "/attack") when mine != null && client == IntPtr.Zero:
                Reply(c, 409, "gw 연결 끊김");
                break;
            case ("POST", "/map" or "/spawn" or "/bots") when view == null:
                Reply(c, 503, "맵을 받는 중");
                break;
            case ("POST", "/map"):
                ShowMap(q["on"] == "1", q["zoom"] == "grounds");
                Reply(c, 200, "ok");
                break;
            case ("POST", "/spawn" or "/bots") when mine == null:
                Reply(c, 409, "내 플레이어의 Spawned를 받기 전");
                break;
            case ("POST", "/spawn" or "/bots"):
                bool bot = c.Request.Url.AbsolutePath == "/bots", point = q["x"] != null;
                if (!int.TryParse(q[bot ? "total" : "n"], out int count)
                    || (bot ? count < 0 || count > MaxBots : count < 1 || count > 9999)
                    || point != (q["y"] != null) || q["kind"] != null || q["r"] != null)
                {
                    Reply(c, 400, "개수와 좌표를 확인하세요");
                    break;
                }
                if (point)
                {
                    bool Coordinate(string value, int max, out float v) =>
                        float.TryParse(value, NumberStyles.Float, CultureInfo.InvariantCulture, out v) && v >= 0 && v <= max;
                    if (!Coordinate(q["x"], view.Width, out var x) || !Coordinate(q["y"], view.Height, out var y))
                    {
                        Reply(c, 400, "좌표는 월드 안이어야 함");
                        break;
                    }
                    Pick(new Vector2(x, y));
                }
                string error = null;
                if (bot) error = SetBots(count, point);
                else SpawnNpcs(count, point);
                Reply(c, error == null ? 200 : 500, error ?? "ok");
                break;
            case ("POST", "/split"):
                Request(new Packet { Split = new Split { Zone = uint.Parse(q["zone"]) } });
                Reply(c, 200, "ok");
                break;
            case ("POST", "/merge"):
                Request(new Packet { Merge = new Merge { A = uint.Parse(q["a"]), B = uint.Parse(q["b"]) } });
                Reply(c, 200, "ok");
                break;
            case ("GET", "/zones"):
                Reply(c, 200, ZonesJson(), "application/json");
                break;
            case ("POST", "/move"):
                var press = movePresses.AddLast(Enum.Parse<Direction>(q["dir"], true));
                await System.Threading.Tasks.Task.Delay(TimeSpan.FromMilliseconds(Number(q["ms"])));
                movePresses.Remove(press);
                if (this) Reply(c, 200, State(), "application/json");
                break;
            case ("POST", "/attack"):
                Reply(c, 200, Attack() ? "attacked" : "ignored");
                break;
            case ("GET", "/state"):
                Reply(c, 200, State(), "application/json");
                break;
            case ("GET", "/screenshot"):
                await Awaitable.EndOfFrameAsync();
                if (!this) return;
                var shot = ScreenCapture.CaptureScreenshotAsTexture();
                Reply(c, 200, shot.EncodeToPNG(), "image/png");
                Destroy(shot);
                break;
            case ("GET", "/frame"):
                int n = Math.Min(frameCount, frameTimes.Length);
                var times = frameTimes.Take(n).DefaultIfEmpty();
                Reply(c, 200, Invariant($"{{\"frames\":{n},\"avg_ms\":{times.Average() * 1000:0.##},\"max_ms\":{times.Max() * 1000:0.##}}}"), "application/json");
                break;
            default:
                Reply(c, 404, "없는 요청");
                break;
        }
    }

    /// /move로 누른 방향. 누른 키가 있으면 키를 따른다.
    Direction Pressed() =>
        held.Count > 0 ? held[^1] : movePresses.Last?.Value ?? Direction.None;

    void RecordFrame() => frameTimes[frameCount++ % frameTimes.Length] = Time.unscaledDeltaTime;

    /// 받은 entity마다 그리는 위치와 종류, HP를 담고 내 플레이어만 경험치를 싣는다.
    string State()
    {
        var s = new StringBuilder(Invariant($"{{\"mine\":{(mine is uint m ? m.ToString() : "null")},\"rejected\":{(rejected == null ? "null" : $"\"{rejected}\"")},\"entities\":["));
        foreach (var (id, e) in entities)
        {
            var r = e.Received;
            var (x, y) = DrawnPosition(id, r);
            s.Append(Invariant($"{{\"id\":{id},\"kind\":\"{e.Kind}\",\"nickname\":{Google.Protobuf.WellKnownTypes.Value.ForString(e.Nickname)},\"sprite\":{e.SpriteNumber},\"x\":{x:0.##},\"y\":{y:0.##},\"hp\":{r.Hp}"));
            if (id == mine) s.Append(Invariant($",\"exp\":{r.Exp}"));
            s.Append("},");
        }
        if (entities.Count > 0) s.Length--;
        return s.Append("]}").ToString();
    }

    string ZonesJson() =>
        $"{{\"standby\":\"{standbyLabel.text}\",\"zones\":[{string.Join(",", zoneRows.Select(r => $"\"{r.text}\""))}]}}";

    static float Number(string s) => float.Parse(s, CultureInfo.InvariantCulture);
    static string Invariant(FormattableString s) => s.ToString(CultureInfo.InvariantCulture);

    static void Reply(HttpListenerContext c, int status, string body, string type = "text/plain; charset=utf-8") =>
        Reply(c, status, Encoding.UTF8.GetBytes(body), type);

    static void Reply(HttpListenerContext c, int status, byte[] body, string type)
    {
        c.Response.StatusCode = status;
        c.Response.ContentType = type;
        c.Response.ContentLength64 = body.Length;
        c.Response.OutputStream.Write(body, 0, body.Length);
        c.Response.Close();
    }
}
