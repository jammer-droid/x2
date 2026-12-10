using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using Google.Protobuf;
using NUnit.Framework;
using UnityEngine;
using UnityEngine.Tilemaps;
using X2.Visualizer;

public class MapViewTests
{
    // 이웃의 비트. 위부터 시계 방향이다.
    const int N = 1, NE = 2, E = 4, SE = 8, S = 16, SW = 32, W = 64, NW = 128;

    // 글자로 그린 맵의 글자마다 타일 종류. 조각상은 길 위에 서고, 큰 나무는 2×2, 집은 3×2다. 물과 큰 나무와 집이 걸음을 막는다. 한 tick에 0.25칸 간다.
    static readonly (char letter, TileKind kind)[] letters =
    {
        ('.', TileKind.Grass), ('#', TileKind.Road), ('~', TileKind.Water), ('s', TileKind.Statue), ('*', TileKind.Flower),
        ('T', TileKind.BigTree), ('H', TileKind.House),
    };

    /// letters의 글자로 그린 맵. 첫 줄이 맨 위(가장 큰 y)다.
    static MapView Map(params string[] rows)
    {
        int width = rows[0].Length, height = rows.Length;
        var tiles = new byte[width * height];
        for (int y = 0; y < height; y++)
            for (int x = 0; x < width; x++)
                tiles[y * width + x] = (byte)letters.First(l => l.letter == rows[height - 1 - y][x]).kind;
        var content = new MapContent
        {
            Tiles = ByteString.CopyFrom(tiles), Width = (uint)width, Height = (uint)height, Speed = 4, SimTick = 0.0625f,
        };
        foreach (TileKind kind in Enum.GetValues(typeof(TileKind)))
            content.Kinds.Add(new TileSpec { Kind = kind, Width = 1, Height = 1, Ground = TileKind.Grass });
        Spec(content, TileKind.Road, 1, 1, TileKind.Road);
        Spec(content, TileKind.Water, 1, 1, TileKind.Water, 1);
        Spec(content, TileKind.Statue, 1, 1, TileKind.Road);
        Spec(content, TileKind.BigTree, 2, 2, TileKind.Grass, 0b1111);
        Spec(content, TileKind.House, 3, 2, TileKind.Grass, 0b111_111);
        return new MapView(content);
    }

    static void Spec(MapContent content, TileKind kind, uint width, uint height, TileKind ground, uint blockedCells = 0)
    {
        var spec = content.Kinds[(int)kind];
        spec.Width = width;
        spec.Height = height;
        spec.Ground = ground;
        spec.BlockedCells = blockedCells;
    }

    /// 맵 전체에서 보이는 타일 종류를 Map의 글자로 되그린 것. 첫 줄이 맨 위다.
    static string[] Draw(MapView map, int width, int height)
    {
        var kinds = map.Visible();
        return Enumerable.Range(0, height).Select(row => new string(Enumerable.Range(0, width)
            .Select(x => letters.First(l => l.kind == kinds[(height - 1 - row) * width + x]).letter).ToArray())).ToArray();
    }

    [Test]
    public void OneRoadTileJoinsNothing()
    {
        var map = Map(
            "...",
            ".#.",
            "...");
        Assert.AreEqual(0, map.Neighbors(1, 1));
    }

    [Test]
    public void RoadInALineJoinsBothEnds()
    {
        var map = Map(
            ".....",
            ".###.",
            ".....");
        Assert.AreEqual(E, map.Neighbors(1, 1));
        Assert.AreEqual(E | W, map.Neighbors(2, 1));
        Assert.AreEqual(W, map.Neighbors(3, 1));
    }

    [Test]
    public void CornerOfARoadBlockJoinsTwoSidesAndTheDiagonalBetween()
    {
        var map = Map(
            "....",
            ".##.",
            ".##.",
            "....");
        Assert.AreEqual(N | NE | E, map.Neighbors(1, 1));
        Assert.AreEqual(E | SE | S, map.Neighbors(1, 2));
        Assert.AreEqual(S | SW | W, map.Neighbors(2, 2));
        Assert.AreEqual(W | NW | N, map.Neighbors(2, 1));
    }

    [Test]
    public void InnerCornerMissesOnlyTheDiagonal()
    {
        var map = Map(
            "~~.",
            "~~~",
            "~~~");
        Assert.AreEqual(255 & ~NE, map.Neighbors(1, 1));
    }

    [Test]
    public void DiagonalCountsOnlyWhenBothSidesAreTheSameGround()
    {
        var map = Map(
            "....",
            "..#.",
            ".##.",
            "....");
        Assert.AreEqual(E, map.Neighbors(1, 1));
    }

    [Test]
    public void OutsideTheMapIsTheSameGround()
    {
        Assert.AreEqual(255, Map("#").Neighbors(0, 0));
        var map = Map(
            "...",
            "#..",
            "...");
        Assert.AreEqual(W, map.Neighbors(0, 1));
    }

    [Test]
    public void EveryNeighborCombinationHasOneEdgePicture()
    {
        var pictures = new Dictionary<int, (int, int)>();
        for (int combination = 0; combination < 256; combination++)
        {
            // 가운데 칸 둘레를 위부터 시계 방향으로 비트대로 길로 둔다.
            var rows = new[] { "...".ToCharArray(), ".#.".ToCharArray(), "...".ToCharArray() };
            var at = new[] { (1, 0), (2, 0), (2, 1), (2, 2), (1, 2), (0, 2), (0, 1), (0, 0) }; // (열, 위부터 줄)
            for (int i = 0; i < 8; i++)
                if ((combination & (1 << i)) != 0)
                    rows[at[i].Item2][at[i].Item1] = '#';
            int near = Map(rows.Select(r => new string(r)).ToArray()).Neighbors(1, 1);
            var picture = MapView.Edge(near);
            Assert.IsTrue(picture.HasValue, $"combination {combination} -> {near}");
            pictures[near] = picture.Value;
        }
        // 대각선 규칙을 거친 이웃은 47가지이고, 서로 다른 그림으로 간다.
        Assert.AreEqual(47, pictures.Count);
        Assert.AreEqual(47, pictures.Values.Distinct().Count());
    }

    [Test]
    public void RoadRunsUnderWhatStandsOnIt()
    {
        var map = Map(
            ".....",
            ".###.",
            ".#s#.",
            ".###.",
            ".....");
        Assert.AreEqual(TileKind.Statue, map.Kind(2, 2));
        Assert.AreEqual(TileKind.Road, map.Ground(2, 2));
        Assert.AreEqual(255, map.Neighbors(2, 2));
        Assert.AreEqual(N | NE | E, map.Neighbors(1, 1));
    }

    [Test]
    public void WholeMapShowsBigThingsOverEveryTileTheyCover()
    {
        var map = Map(
            "......",
            "H.....",
            "...T..",
            "#.....");
        CollectionAssert.AreEqual(new[]
        {
            "HHH...",
            "HHHTT.",
            "...TT.",
            "#.....",
        }, Draw(map, 6, 4));
    }

    [Test]
    public void StepStandsBeforeEveryTileABlockingThingCoversAndWalksOverTheRest()
    {
        var map = Map(
            "......",
            "H.....",
            "...T..",
            "#*~...");
        // 길에서 꽃을 지나 물 앞에 선다.
        Assert.AreEqual((1.75f, 0.5f), map.Walk(0.5f, 0.5f, Direction.Right, 0, 10));
        // 큰 나무와 집은 적힌 칸이 아닌 덮인 칸에서도 막는다.
        Assert.AreEqual((4.5f, 3f), map.Walk(4.5f, 3.5f, Direction.Down, 0, 10));
        Assert.AreEqual((3f, 3.5f), map.Walk(3.5f, 3.5f, Direction.Left, 0, 10));
    }

    [Test]
    public void ChunksReachLeftAndDownByTheBiggestThing()
    {
        // 75×75칸은 조각 3×3이다. 가장 큰 것은 집이고 한 변이 3칸이다.
        var map = Map(Enumerable.Repeat(new string('.', 75), 75).ToArray());
        // 조각 (1, 1)의 끝 (49, 49)에 놓인 집은 (51, 50) 칸까지 덮어 (50, 50)부터인 범위에 걸친다.
        Assert.AreEqual((1, 1, 2, 2), map.Chunks(50, 50, 60, 60));
        Assert.AreEqual((2, 2, 2, 2), map.Chunks(53, 53, 60, 60));
        // 맵 밖의 조각은 없다.
        Assert.AreEqual((0, 0, 2, 2), map.Chunks(-20, -20, 100, 100));
    }

    [Test]
    public void EveryTileKindHasAColorAndAPicture()
    {
        var kinds = (TileKind[])Enum.GetValues(typeof(TileKind));
        Assert.AreEqual(kinds.Length, X2Client.colors.Length);
        Assert.AreEqual(kinds.Length, X2Client.pictures.Length);
        // 풀, 길, 물은 바닥 그림으로 그리고, 나머지는 얹는 그림이 있어야 한다.
        foreach (var kind in kinds.Except(new[] { TileKind.Grass, TileKind.Road, TileKind.Water }))
            Assert.IsNotEmpty(X2Client.pictures[(int)kind], $"{kind}");
    }

    [Test]
    public void EveryFlowerUsesAnAnimatedPlant()
    {
        // Use the scene's sheets without starting the client's network connection.
        var scene = UnityEditor.SceneManagement.EditorSceneManager.OpenPreviewScene("Assets/Scenes/SampleScene.unity");
        var client = scene.GetRootGameObjects().Select(o => o.GetComponent<X2Client>()).Single(c => c != null);
        var grid = new GameObject("Flower tiles", typeof(Grid));
        var layer = new GameObject("Flowers", typeof(Tilemap), typeof(TilemapRenderer));
        layer.transform.SetParent(grid.transform);
        var map = layer.GetComponent<Tilemap>();
        const BindingFlags fields = BindingFlags.Instance | BindingFlags.NonPublic;
        var type = typeof(X2Client);
        UnityEngine.Object[] generated = Array.Empty<UnityEngine.Object>();
        try
        {
            type.GetField("view", fields).SetValue(client, Map("*"));
            type.GetMethod("Props", fields).Invoke(client, null);
            var tiles = (TileBase[][])type.GetField("props", fields).GetValue(client);
            var roof = (TileBase)type.GetField("gateRoof", fields).GetValue(client);
            generated = UnityEditor.EditorUtility.CollectDependencies(tiles.SelectMany(row => row).Append(roof).ToArray())
                .Where(o => (o is TileBase || o is Sprite) && !UnityEditor.EditorUtility.IsPersistent(o)).ToArray();
            var plant = (Texture2D)type.GetField("plant", fields).GetValue(client);
            foreach (var flower in tiles[(int)TileKind.Flower])
            {
                var cell = Vector3Int.zero;
                map.SetTile(cell, flower);
                var data = new TileAnimationData();
                Assert.IsTrue(flower.GetTileAnimationData(cell, null, ref data));
                foreach (var sprite in data.animatedSprites)
                    Assert.AreSame(plant, sprite.texture);
                Assert.Greater(data.animationSpeed, 0f);
                Assert.IsFalse(data.flags.HasFlag(TileAnimationFlags.PauseAnimation));
                map.SetAnimationTime(cell, 0f);
                var first = data.animatedSprites[map.GetAnimationFrame(cell)].rect;
                for (int frame = 1; frame < map.GetAnimationFrameCount(cell); frame++)
                {
                    map.SetAnimationTime(cell, frame / map.animationFrameRate);
                    if (first != data.animatedSprites[map.GetAnimationFrame(cell)].rect) break;
                }
                Assert.AreNotEqual(first, data.animatedSprites[map.GetAnimationFrame(cell)].rect);
            }
        }
        finally
        {
            UnityEngine.Object.DestroyImmediate(grid);
            foreach (var o in generated) UnityEngine.Object.DestroyImmediate(o);
            UnityEditor.SceneManagement.EditorSceneManager.ClosePreviewScene(scene);
        }
    }

    /// width×height 풀밭. 한 tick에 0.25칸 간다.
    static MapView Field(int width, int height) => new(new MapContent
    {
        Kinds = { new TileSpec { Kind = TileKind.Grass, Width = 1, Height = 1 } },
        Tiles = ByteString.CopyFrom(new byte[width * height]), Width = (uint)width, Height = (uint)height, Speed = 4, SimTick = 0.0625f,
        NpcSpeed = 3, MonsterSpeed = 4,
        PlayerBodySize = 1, NpcBodySize = 1,
        Monsters = { new MonsterSpec { BodySize = 1 }, new MonsterSpec { BodySize = 1 },
            new MonsterSpec { BodySize = 1 }, new MonsterSpec { BodySize = 2 } },
    });

    static X2.EntityState State(uint id, float x, float y, ulong tick = 1) =>
        new() { Update = new X2.Update { Id = id, X = x, Y = y, Tick = tick } };

    [TestCase(MonsterSpecies.WorldBoss, 5f)]
    [TestCase(MonsterSpecies.Melee, 5.25f)]
    public void MonsterBlocksWithItsSquareBodyAndOneMonsterStep(MonsterSpecies species, float expected)
    {
        var map = Field(10, 10);
        new EntityView(map).Receive(State(8, 6.9f, 6.55f), new Player { Hp = 1, Monster = new Monster { Species = species } }, 0);
        Assert.AreEqual((expected, 5f), map.Step(5, 5, Direction.Right));
    }

    [TestCase(6.437f, 5f)]
    [TestCase(6.4375f, 5.25f)]
    public void NpcMarginEndsExactlyOneNpcStepBeyondTouching(float x, float expected)
    {
        var map = Field(10, 10);
        new EntityView(map).Receive(State(2, x, 5), new Player { Npc = new Npc(), Hp = 1 }, 0);
        Assert.AreEqual((expected, 5f), map.Step(5, 5, Direction.Right));
    }

    [TestCase(true)]
    [TestCase(false)]
    public void OwnPlayerNeverBlocksEvenIfItsStateArrivedBeforeSpawned(bool stateFirst)
    {
        var map = Field(10, 10);
        if (!stateFirst) map.SetMine(9);
        new EntityView(map).Receive(State(9, 5.5f, 5), new Player { Hp = 1 }, 0);
        if (stateFirst) map.SetMine(9);
        Assert.AreEqual((5.25f, 5f), map.Step(5, 5, Direction.Right));
    }

    [Test]
    public void ADeadOrForgottenCharacterDoesNotBlockButARevivedOneDoes()
    {
        var map = Field(10, 10);
        var other = new EntityView(map);
        var alive = new Player { Hp = 1 };
        other.Receive(State(3, 6.25f, 5), alive, 0);
        other.Receive(State(3, 6.25f, 5, 3), new Player(), 1);
        other.Receive(State(3, 6.25f, 5, 2), alive, 2);
        Assert.AreEqual((5.25f, 5f), map.Step(5, 5, Direction.Right));
        other.Receive(State(3, 6.25f, 5, 4), alive, 3);
        Assert.AreEqual((5f, 5f), map.Step(5, 5, Direction.Right));
        map.Forget(3);
        Assert.AreEqual((5.25f, 5f), map.Step(5, 5, Direction.Right));
    }

    [TestCase(3u, 5.25f)]
    [TestCase(5u, 5f)]
    public void OnlySmallerIdSeparatesWhenTheStepAxisCoincides(uint mine, float expected)
    {
        var map = Field(10, 10);
        map.SetMine(mine);
        new EntityView(map).Receive(State(4, 5, 5.5f), new Player { Hp = 1 }, 0);
        Assert.AreEqual((expected, 5f), map.Step(5, 5, Direction.Right));
        Assert.AreEqual((5f, 5f), map.Step(5, 5, Direction.Up));
    }

    [Test]
    public void ReadsHuntingGroundsFromTheReceivedMap()
    {
        var extra = new HuntingGround { Id = 72, X0 = 140, Y0 = 170, X1 = 180, Y1 = 190, Sprite = 3, Count = 2 };
        var content = new MapContent { Grounds = { new HuntingGround { Id = 8 }, extra } };
        var view = new MapView(MapContent.Parser.ParseFrom(content.ToByteArray()));
        Assert.AreEqual(extra, view.Grounds.Single(g => g.Id == 72));
    }

    [Test]
    public void WalkThroughTheShippedGateStopsOnlyAtTheTwoBottomPillars()
    {
        var path = System.IO.Path.Combine(UnityEngine.Application.dataPath, "../../../config/map.bin");
        using var file = System.IO.File.OpenRead(path);
        var content = MapContent.Parser.ParseFrom(file);
        int origin = Enumerable.Range(0, content.Tiles.Length).First(i => content.Tiles[i] == (byte)TileKind.Gate);
        var map = new MapView(content);
        int x = origin % map.Width, y = origin / map.Width;
        float step = content.Speed * content.SimTick;
        for (int col = 0; col < 3; col++)
        {
            float px = x + col + 0.5f, below = y - step / 2, above = y + 2 + step / 2;
            Assert.AreEqual((px, col == 1 ? below + step : below), map.Step(px, below, Direction.Up));
            Assert.AreEqual((px, above - step), map.Step(px, above, Direction.Down));
        }
    }

    [Test]
    public void WalkTakesOneStepForEachTickAfterTheReceivedTick()
    {
        Assert.AreEqual((5f, 6f), Field(10, 10).Walk(5, 5, Direction.Up, 10, 14));
    }

    [Test]
    public void WalkStandsWhenTheReceivedTickIsNotBeforeTheEnd()
    {
        var map = Field(10, 10);
        Assert.AreEqual((5f, 5f), map.Walk(5, 5, Direction.Up, 14, 14));
        // 시계 오차로 받은 tick이 더 늦다. tick을 빼면 넘친다.
        Assert.AreEqual((5f, 5f), map.Walk(5, 5, Direction.Up, 20, 14));
    }

    [Test]
    public void WalkStopsAtTheWorldEdge()
    {
        var map = Field(10, 10);
        Assert.AreEqual((10f, 5f), map.Walk(9.5f, 5, Direction.Right, 0, 10));
        Assert.AreEqual((5f, 0f), map.Walk(5, 0.25f, Direction.Down, 0, 10));
    }

    [Test]
    public void ScatterPutsDistinctPositionsAroundThePointInsideTheWorld()
    {
        var map = Field(100, 100);
        // 월드 한가운데와 구석에서 흩는다. 구석에서는 둘레의 4분의 3이 월드 밖이다.
        foreach (var (x, y) in new[] { (50f, 50f), (0f, 0f), (100f, 3f) })
        {
            var at = map.Scatter(x, y, 50, 20);
            Assert.AreEqual(50, at.Length);
            Assert.AreEqual(50, at.Distinct().Count(), $"({x}, {y})");
            foreach (var (px, py) in at)
            {
                Assert.That(px, Is.InRange(0f, 100f));
                Assert.That(py, Is.InRange(0f, 100f));
                Assert.That(Math.Sqrt((px - x) * (px - x) + (py - y) * (py - y)), Is.LessThanOrEqualTo(20), $"({px}, {py}) from ({x}, {y})");
            }
        }
    }

    [Test]
    public void ScatterFillsTheCountFromTilesReachableFromTheStart()
    {
        // 물이 둘러싼 빈틈은 막히지 않았지만 시작 지점 (0, 0)에서 걸어 닿지 못한다.
        var map = Map(
            "............",
            "....~~~~~...",
            "....~...~...",
            "....~...~...",
            "....~~~~~...",
            "............");
        var at = map.Scatter(6.5f, 3, 30, 5);
        Assert.AreEqual(30, at.Length);
        Assert.AreEqual(30, at.Distinct().Count());
        foreach (var (px, py) in at)
        {
            Assert.IsFalse(px >= 4 && px < 9 && py >= 1 && py < 5, $"({px}, {py})");
            Assert.That(Math.Sqrt((px - 6.5f) * (px - 6.5f) + (py - 3) * (py - 3)), Is.LessThanOrEqualTo(5), $"({px}, {py})");
        }
        // 반경 안이 모두 빈틈이면 놓을 자리가 없다.
        Assert.IsEmpty(map.Scatter(6.5f, 3, 10, 1));
    }

    [Test]
    public void SpreadCoversEveryQuarterOfEachAxis()
    {
        var cells = Field(100, 100).Spread(400).GroupBy(p => ((int)(p.x / 25), (int)(p.y / 25))).ToArray();
        Assert.AreEqual(16, cells.Length);
        foreach (var cell in cells)
            Assert.That(cell.Count(), Is.InRange(20, 30), $"{cell.Key}");
    }

    [Test]
    public void SmallSpreadRequestsKeepDistributingAcrossReachableTiles()
    {
        var map = Map("............", "....~~~~~...", "....~...~...", "....~~~~~...", "............");
        var at = Enumerable.Range(0, 60).SelectMany(_ => map.Spread(1)).ToArray();
        Assert.AreEqual(60, at.Distinct().Count());
        foreach (var (x, y) in at)
            Assert.IsFalse(x >= 4 && x < 9 && y >= 1 && y < 4);
    }
}
