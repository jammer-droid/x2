using System.Linq;
using NUnit.Framework;
using UnityEditor;
using UnityEngine;
using UnityEngine.UI;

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

            void Expect(uint hp, uint exp, string label, float hpFraction, float expFraction)
            {
                hud.Show(hp, 30, exp, 80);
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
