using UnityEngine;
using UnityEngine.UI;

/// 전체 맵과 죽은 플레이어 그림의 표시 여부에 관계없이 마지막으로 받은 내 HP와 경험치를 보여 준다.
public class PlayerHpHud
{
    readonly RectTransform root;
    readonly Image hpFill, expFill;
    readonly Text label;
    uint? shown;

    public float Height => root.rect.height;

    public PlayerHpHud(Transform canvas, Theme theme, Sprite bar, float margin)
    {
        root = new GameObject("Player HUD", typeof(RectTransform)).GetComponent<RectTransform>();
        root.SetParent(canvas, false);
        root.anchorMin = root.anchorMax = root.pivot = new Vector2(0.5f, 0);
        root.anchoredPosition = new Vector2(0, margin);
        float hpHeight = (theme.fontSize + 2 * theme.spacing) * theme.scale;
        float expHeight = theme.spacing * theme.scale;
        root.sizeDelta = new Vector2(96 * theme.scale, hpHeight + expHeight);
        expFill = Bar("Experience", Color.yellow, 0, expHeight);
        hpFill = Bar("HP", Color.red, expHeight, hpHeight);
        label = theme.Label(hpFill.transform.parent, "");
        label.alignment = TextAnchor.MiddleCenter;
        Stretch(label.rectTransform);
        root.gameObject.SetActive(false);

        Image Bar(string name, Color color, float bottom, float height)
        {
            var back = new GameObject(name).AddComponent<Image>();
            var rect = back.rectTransform;
            rect.SetParent(root, false);
            rect.anchorMin = Vector2.zero;
            rect.anchorMax = Vector2.right;
            rect.offsetMin = new Vector2(0, bottom);
            rect.offsetMax = new Vector2(0, bottom + height);
            back.color = theme.shadow;
            back.raycastTarget = false;

            var fill = new GameObject("Fill").AddComponent<Image>();
            fill.rectTransform.SetParent(rect, false);
            Stretch(fill.rectTransform);
            fill.sprite = bar;
            fill.type = Image.Type.Filled;
            fill.fillMethod = Image.FillMethod.Horizontal;
            fill.color = color;
            fill.raycastTarget = false;
            return fill;
        }
    }

    static void Stretch(RectTransform rect)
    {
        rect.anchorMin = Vector2.zero;
        rect.anchorMax = Vector2.one;
        rect.sizeDelta = Vector2.zero;
    }

    public void Show(EntityView state, MapView view)
    {
        var hp = state.Hp;
        expFill.fillAmount = (float)(state.Exp % view.ExpSegment) / view.ExpSegment;
        if (hp == shown)
            return;
        if (shown == null)
            root.gameObject.SetActive(true);
        shown = hp;
        hpFill.fillAmount = (float)hp / view.MaxHp;
        label.text = $"HP {hp}/{view.MaxHp}";
    }
}
