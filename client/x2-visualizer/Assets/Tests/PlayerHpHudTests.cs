using System.Linq;
using NUnit.Framework;
using UnityEditor;
using UnityEngine;
using UnityEngine.UI;

public class PlayerHpHudTests
{
    [Test]
    public void FirstSnapshotShowsHpAndTheBarStaysVisibleThroughDeathAndRevival()
    {
        var canvas = new GameObject("UI", typeof(Canvas));
        try
        {
            var theme = AssetDatabase.LoadAssetAtPath<Theme>("Assets/UI/Theme.asset");
            var hud = new PlayerHpHud(canvas.transform, theme, theme.field, 16);
            Assert.IsEmpty(canvas.GetComponentsInChildren<Graphic>());

            void Expect(uint hp, string label, float fraction)
            {
                hud.Show(hp, 30);
                Assert.AreEqual(label, canvas.GetComponentInChildren<Text>().text);
                var fill = canvas.GetComponentsInChildren<Image>().Single(i => i.type == Image.Type.Filled);
                Assert.That(fill.fillAmount, Is.EqualTo(fraction).Within(0.0001f));
            }

            Expect(30, "HP 30/30", 1);
            Expect(20, "HP 20/30", 0.6667f);
            Expect(0, "HP 0/30", 0);
            Expect(30, "HP 30/30", 1);
        }
        finally
        {
            Object.DestroyImmediate(canvas);
        }
    }
}
