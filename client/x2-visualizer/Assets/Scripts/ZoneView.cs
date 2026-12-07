using System.Collections.Generic;
using X2;

/// 받은 구역 배치(ZoneLayout)에서 hub 시계의 tick마다 그릴 구역. 구역 번호마다 앞서 받은 정보와 새 정보를 쥐고,
/// 새 정보의 from_tick 전에는 앞서 받은 정보를 그리고 until_tick부터는 그 구역을 그리지 않는다. 생길 구역은 앞서 받은 정보가 된다.
/// Unity를 모르게 두어 서버와 화면 없이 테스트한다. 그림을 놓는 것은 X2Client가 한다.
public class ZoneView
{
    // 구역 번호 → (앞서 받은 정보, 새 정보). pending이면 생길 구역이다. 구역 번호 순이다.
    SortedDictionary<uint, ((ZoneInfo info, bool pending) before, (ZoneInfo info, bool pending) latest)> known = new();

    /// 새 구역 배치. 여기에 없는 구역은 끝났다.
    public void Receive(ZoneLayout layout)
    {
        var next = new SortedDictionary<uint, ((ZoneInfo, bool), (ZoneInfo, bool))>();
        foreach (var info in layout.Zones)
            Add(next, info, false);
        foreach (var info in layout.Pending)
            Add(next, info, true);
        known = next;
    }

    /// 앞서 받은 정보는 새 정보보다 from_tick이 앞선 것이다. 같으면 같은 변경을 다시 받은 것이라 그 앞의 정보를 둔다.
    void Add(SortedDictionary<uint, ((ZoneInfo, bool), (ZoneInfo, bool))> next, ZoneInfo info, bool pending)
    {
        known.TryGetValue(info.Zone, out var old);
        var before = old.latest.info != null && old.latest.info.FromTick < info.FromTick ? old.latest : old.before;
        next[info.Zone] = (before, (info, pending));
    }

    /// tick에 그릴 구역을 구역 번호 순으로 shown에 채운다.
    public void At(ulong tick, List<(ZoneInfo info, bool pending)> shown)
    {
        shown.Clear();
        foreach (var (before, latest) in known.Values)
        {
            var zone = latest.info.FromTick <= tick ? latest : before;
            if (zone.info != null && !(zone.info.HasUntilTick && tick >= zone.info.UntilTick))
                shown.Add(zone);
        }
    }

    /// 전체 맵의 구역 테두리 안에 적는 글
    public static string Label(ZoneInfo info, bool pending) =>
        pending ? $"생길 구역 {info.Zone}" : $"구역 {info.Zone} · node {(info.HasNode ? info.Node.ToString() : "없음")}";

    /// 컨트롤 패널의 구역 줄. entities는 받은 EntityState의 구역 번호가 이 구역인 entity 수다.
    public static string Row(ZoneInfo info, bool pending, int entities) =>
        pending ? Label(info, true) : $"{Label(info, false)} · entity {entities}";
}
