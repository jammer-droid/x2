using System.Linq;
using NUnit.Framework;
using UnityEngine;
using UnityEngine.SceneManagement;
using UnityEngine.UI;
using X2.Visualizer;

public class EntityPictureTests
{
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
            var sheets = new EntityPictures(new[] { new[] { sprites[0] } }, new[] { new[] { sprites[1] } },
                new[] { sprites[2] }, sprites, sprites[0]);
            var player = new Player { Hp = 100 };
            if (kind == "npc") player.Npc = new Npc();
            if (kind == "monster") player.Monster = new Monster();
            var view = TestMap.Create();
            var picture = sheets.Create(17, player, view, map.transform);
            picture.Received.Receive(new X2.EntityState { Update = new X2.Update { Tick = 1 } }, player, 0);
            picture.Draw(new Vector2(250, 500), Facing.Down, -1, 0, true, false);

            var body = scene.GetRootGameObjects().Except(before).Single().GetComponent<SpriteRenderer>();
            Assert.AreSame(sprites[expected], body.sprite);
            Assert.AreEqual(new Vector3(250, 500, 0), body.transform.position);
            Assert.AreEqual(new Vector2(0.25f, 0.5f), map.GetComponentInChildren<Image>().rectTransform.anchorMin);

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
