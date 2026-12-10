using System.Linq;
using NUnit.Framework;
using UnityEngine;
using UnityEngine.SceneManagement;
using UnityEngine.UI;
using X2.Visualizer;

public class EntityPictureTests
{
    [TestCase(Direction.Right, 0.5f, 0f)]
    [TestCase(Direction.Down, 0f, -0.5f)]
    public void MonsterLungesAndReturnsWithoutASlash(Direction look, float dx, float dy)
    {
        var map = new GameObject("Map", typeof(RectTransform));
        var before = map.scene.GetRootGameObjects();
        var slash = Sprite.Create(Texture2D.whiteTexture, new Rect(0, 0, 1, 1), Vector2.zero);
        var frame = Sprite.Create(Texture2D.whiteTexture, new Rect(0, 0, 1, 1), Vector2.one * 0.5f);
        var view = TestMap.Create();
        var monster = new Player { Monster = new Monster(), Hp = 100, Facing = look, AttackHitAt = 10 };
        var sheets = new EntityPictures(null, null, new[] { Enumerable.Repeat(frame, 16).ToArray() }, null, null, new[] { slash }, null, null);
        var picture = sheets.Create(42, monster, view, map.transform);
        try
        {
            picture.Received.Receive(new X2.EntityState { Update = new X2.Update { Tick = 5 } }, monster, 0);
            var body = map.scene.GetRootGameObjects().Except(before).Single();
            var origin = new Vector2(10, 20);
            void Draw(float now) => picture.Draw(origin, picture.Received.Facing, picture.Received.Attacked(now), now, true, false);
            Draw(0);
            Assert.AreEqual((Vector3)origin, body.transform.position);
            Draw(view.SimTick);
            var early = Vector2.Dot((Vector2)body.transform.position - origin, new Vector2(dx, dy));
            Assert.Less(early, 0f);
            Draw(4 * view.SimTick);
            Assert.Less(Vector2.Dot((Vector2)body.transform.position - origin, new Vector2(dx, dy)), early);
            Assert.AreNotEqual(Color.white, body.GetComponent<SpriteRenderer>().color);
            Draw(5 * view.SimTick);
            Assert.AreEqual((Vector3)origin, body.transform.position);
            Assert.AreEqual(Color.white, body.GetComponent<SpriteRenderer>().color);
            Draw(6.5f * view.SimTick);
            Assert.AreEqual(new Vector3(10 + dx, 20 + dy), body.transform.position);
            Assert.IsFalse(body.GetComponentsInChildren<SpriteRenderer>().Any(r => r.enabled && r.sprite == slash));
            Draw(8 * view.SimTick);
            Assert.AreEqual((Vector3)origin, body.transform.position);
            Draw(9 * view.SimTick);
            Assert.AreEqual((Vector3)origin, body.transform.position);
        }
        finally
        {
            picture.Despawn();
            Object.DestroyImmediate(map);
            Object.DestroyImmediate(slash);
            Object.DestroyImmediate(frame);
        }
    }

    [TestCase("player", 0)]
    [TestCase("npc", 1)]
    [TestCase("monster", 2)]
    public void DrawsItsOwnBodyAndMapPositionThenRemovesBoth(string kind, int expected)
    {
        var map = new GameObject("Map", typeof(RectTransform));
        var scene = map.scene;
        var before = scene.GetRootGameObjects();
        var sprites = Enumerable.Range(0, 3).Select(_ => Sprite.Create(Texture2D.whiteTexture,
            new Rect(0, 0, 1, 1), Vector2.zero)).ToArray();
        try
        {
            var sheets = new EntityPictures(new[] { new[] { sprites[0] }, new[] { sprites[2] } }, new[] { new[] { sprites[1] } },
                new[] { new[] { sprites[0] }, new[] { sprites[2] } }, null, null, sprites, sprites[0], Resources.GetBuiltinResource<Font>("LegacyRuntime.ttf"));
            var player = new Player { Hp = 100, Sprite = 2, Nickname = "새봄" };
            if (kind == "npc") player.Npc = new Npc();
            if (kind == "monster") { player.Monster = new Monster(); player.Sprite = 1; }
            var view = TestMap.Create(1000);
            var picture = sheets.Create(17, player, view, map.transform);
            picture.Received.Receive(new X2.EntityState { Update = new X2.Update { Tick = 1 } }, player, 0);
            picture.Draw(new Vector2(250, 500), Facing.Down, picture.Received.Attacked(0), 0, true, false);

            var body = scene.GetRootGameObjects().Except(before).Single().GetComponent<SpriteRenderer>();
            Assert.AreSame(sprites[expected], body.sprite);
            Assert.AreEqual(new Vector3(250, 500, 0), body.transform.position);
            Assert.AreEqual(new Vector2(0.25f, 0.5f), map.GetComponentInChildren<Image>().rectTransform.anchorMin);
            var label = body.GetComponentInChildren<TextMesh>();
            if (kind != "monster")
            {
                Assert.AreEqual("새봄", label?.text);
                Assert.Greater(label.transform.position.y, body.transform.position.y);
                Assert.IsTrue(label.GetComponent<MeshRenderer>().enabled);
            }
            else Assert.IsNull(label);

            var fill = body.GetComponentsInChildren<SpriteRenderer>().SingleOrDefault(r => r.color == Color.red);
            Assert.IsNotNull(fill, "Every living entity has an HP bar, even before taking damage.");
            Assert.IsTrue(fill.enabled);
            Assert.AreEqual(1f, fill.transform.localScale.x);
            if (kind != "monster")
            {
                picture.Draw(new Vector2(250, 500), Facing.Down, 1, 0, true, false);
                var slash = body.GetComponentsInChildren<SpriteRenderer>().Single(r => r.enabled && r.sprite == sprites[1] && r != body);
                Assert.AreEqual(new Vector3(250, 499, -0.1f), slash.transform.position);
            }
            player.Hp = 25;
            picture.Received.Receive(new X2.EntityState { Update = new X2.Update { Tick = 2 } }, player, 0);
            picture.Draw(Vector2.zero, Facing.Down, -1, 0, false, false);
            Assert.IsTrue(fill.enabled);
            Assert.AreEqual(0.25f, fill.transform.localScale.x);
            player.Hp = 0;
            picture.Received.Receive(new X2.EntityState { Update = new X2.Update { Tick = 3 } }, player, 0);
            picture.Draw(Vector2.zero, Facing.Down, -1, 0, false, false);
            Assert.IsFalse(fill.enabled);
            if (kind != "monster")
                Assert.IsFalse(label.GetComponent<MeshRenderer>().enabled);

            picture.Despawn();
            CollectionAssert.AreEquivalent(before, scene.GetRootGameObjects());
            Assert.AreEqual(0, map.transform.childCount);
        }
        finally
        {
            foreach (var root in scene.GetRootGameObjects().Except(before)) Object.DestroyImmediate(root);
            Object.DestroyImmediate(map);
            foreach (var sprite in sprites) Object.DestroyImmediate(sprite);
        }
    }
}
