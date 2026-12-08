using System.Linq;
using NUnit.Framework;
using UnityEditor;
using UnityEngine;
using UnityEngine.UI;
using X2.Visualizer;

public class PlayerHpHudTests
{
    [Test]
    public void SnapshotsUpdateHpThroughRevivalAndExpWithinItsCurrentSegment()
    {
        var canvas = new GameObject("UI", typeof(Canvas));
        try
        {
            var theme = AssetDatabase.LoadAssetAtPath<Theme>("Assets/UI/Theme.asset");
            var hud = new PlayerHpHud(canvas.transform, theme, theme.field, 16);
            Assert.IsEmpty(canvas.GetComponentsInChildren<Graphic>());
            var view = new MapView(new MapContent { MaxHp = 30, ExpSegment = 80, SimTick = 0.1f });
            var state = new EntityView(view);

            void Expect(uint hp, uint exp, string label, float hpFraction, float expFraction)
            {
                state.Receive(new X2.EntityState { Update = new X2.Update() }, new Player { Hp = hp, Exp = exp }, 0);
                hud.Show(state, view);
                Assert.AreEqual(label, canvas.GetComponentInChildren<Text>().text);
                var fills = canvas.GetComponentsInChildren<Image>().Where(i => i.type == Image.Type.Filled);
                var hpBar = fills.Single(i => i.transform.parent.GetComponentInChildren<Text>() != null);
                var expBar = fills.Single(i => i != hpBar);
                Assert.That(hpBar.fillAmount, Is.EqualTo(hpFraction).Within(0.0001f));
                Assert.AreEqual(expFraction, expBar.fillAmount);
            }

            Expect(30, 0, "HP 30/30", 1, 0);
            Expect(30, 40, "HP 30/30", 1, 0.5f);
            Expect(20, 80, "HP 20/30", 0.6667f, 0);
            Expect(0, 100, "HP 0/30", 0, 0.25f);
            Expect(30, 100, "HP 30/30", 1, 0.25f);
        }
        finally
        {
            Object.DestroyImmediate(canvas);
        }
    }
}
