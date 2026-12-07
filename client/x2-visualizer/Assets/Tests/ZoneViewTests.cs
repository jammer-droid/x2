using System.Collections.Generic;
using NUnit.Framework;
using X2;

public class ZoneViewTests
{
    /// x 0..500, y 0..500의 구역 zone. node가 null이면 소유 node가 없다.
    static ZoneInfo Zone(uint zone, uint? node, ulong from, ulong? until = null)
    {
        var info = new ZoneInfo { Zone = zone, XMax = 500, YMax = 500, FromTick = from };
        if (node is uint n)
            info.Node = n;
        if (until is ulong u)
            info.UntilTick = u;
        return info;
    }

    static List<(ZoneInfo info, bool pending)> At(ZoneView view, ulong tick)
    {
        var shown = new List<(ZoneInfo, bool)>();
        view.At(tick, shown);
        return shown;
    }

    [Test]
    public void AZoneShowsTheEarlierInfoBeforeTheFromTickOfTheNewerOne()
    {
        var view = new ZoneView();
        var first = Zone(0, null, 0);
        var owned = Zone(0, 1, 100);
        view.Receive(new ZoneLayout { Zones = { first } });
        view.Receive(new ZoneLayout { Zones = { owned } });

        CollectionAssert.AreEqual(new[] { (first, false) }, At(view, 99));
        CollectionAssert.AreEqual(new[] { (owned, false) }, At(view, 100));
    }

    /// 분할: 구역 3이 생길 구역 5와 4로 나뉘고, 소유 변경이 tick 100으로 정해진다.
    [Test]
    public void ASplitZoneShowsUntilItsUntilTickAndItsPiecesArePendingUntilThen()
    {
        var view = new ZoneView();
        var split = Zone(3, 1, 10);
        var (pending5, pending4) = (Zone(5, null, 0), Zone(4, null, 0));
        view.Receive(new ZoneLayout { Zones = { split }, Pending = { pending5, pending4 } });
        var ending = Zone(3, 1, 10, 100);
        var (born5, born4) = (Zone(5, 7, 100), Zone(4, 6, 100));
        view.Receive(new ZoneLayout { Zones = { ending, born5, born4 } });

        CollectionAssert.AreEqual(new[] { (ending, false), (pending4, true), (pending5, true) }, At(view, 99));
        CollectionAssert.AreEqual(new[] { (born4, false), (born5, false) }, At(view, 100));
    }

    [Test]
    public void MapLabelsAndPanelRowsNameTheZoneItsNodeAndItsEntities()
    {
        Assert.AreEqual("구역 2 · node 7", ZoneView.Label(Zone(2, 7, 0), false));
        Assert.AreEqual("구역 2 · node 없음", ZoneView.Label(Zone(2, null, 0), false));
        Assert.AreEqual("생길 구역 5", ZoneView.Label(Zone(5, null, 0), true));
        Assert.AreEqual("구역 2 · node 7 · entity 50", ZoneView.Row(Zone(2, 7, 0), false, 50));
        Assert.AreEqual("생길 구역 5", ZoneView.Row(Zone(5, null, 0), true, 0));
    }
}
