using UnityEngine;
using UnityEngine.UI;

/// 전체 맵과 죽은 플레이어 그림의 표시 여부에 관계없이 마지막으로 받은 내 HP를 보여 준다.
public class PlayerHpHud
{
    readonly Image back, fill;
    readonly Text label;
    uint? shown;

    public float Height => back.rectTransform.rect.height;

    public PlayerHpHud(Transform canvas, Theme theme, Sprite bar, float margin)
    {
        back = new GameObject("Player HP").AddComponent<Image>();
        var rect = back.rectTransform;
        rect.SetParent(canvas, false);
        rect.anchorMin = rect.anchorMax = rect.pivot = Vector2.right;
        rect.anchoredPosition = new Vector2(-margin, margin);
        rect.sizeDelta = new Vector2(96, theme.fontSize + 2 * theme.spacing) * theme.scale;
        back.color = theme.shadow;
        back.raycastTarget = false;

        fill = new GameObject("Remaining HP").AddComponent<Image>();
        fill.rectTransform.SetParent(rect, false);
        fill.sprite = bar;
        fill.type = Image.Type.Filled;
        fill.fillMethod = Image.FillMethod.Horizontal;
        fill.color = Color.red;
        fill.raycastTarget = false;
        Stretch(fill.rectTransform);
        label = theme.Label(rect, "");
        label.alignment = TextAnchor.MiddleCenter;
        Stretch(label.rectTransform);
        back.gameObject.SetActive(false);
    }

    static void Stretch(RectTransform rect)
    {
        rect.anchorMin = Vector2.zero;
        rect.anchorMax = Vector2.one;
        rect.sizeDelta = Vector2.zero;
    }

    public void Show(uint hp, uint maxHp)
    {
        if (hp == shown)
            return;
        if (shown == null)
            back.gameObject.SetActive(true);
        shown = hp;
        fill.fillAmount = (float)hp / maxHp;
        label.text = $"HP {hp}/{maxHp}";
    }
}
