using UnityEngine;
using UnityEngine.Events;
using UnityEngine.UI;

/// UI의 테마. 그림, 글꼴, 색, 여백을 쥐고, 위젯 다섯(패널, 라벨, 버튼, 입력칸, 가로·세로 줄 묶음)을 이 값으로 코드에서 조립한다.
/// 그림은 Ninja Adventure pack(CC0)의 UI 테마 theme_1이고 9-slice로 늘린다. 9-slice의 경계는 그림의 import 설정에 있다.
/// 글꼴은 Galmuri11(SIL OFL 1.1)이고 라이선스는 글꼴 옆의 LICENSE.txt다.
/// 그림과 글꼴의 한 픽셀을 화면의 scale 픽셀로 그려 픽셀이 뭉개지지 않는다. 그림은 Canvas의 기본 referencePixelsPerUnit(100)으로 import해
/// 그림의 한 픽셀이 UI 단위 하나다. 크기와 여백은 그림의 픽셀로 적는다.
[CreateAssetMenu]
public class Theme : ScriptableObject
{
    public Sprite panel;
    public Sprite button, buttonHover, buttonPressed, buttonDisabled;
    public Sprite field, fieldFocus; // 입력칸의 바탕과, 입력하는 동안 그 위에 얹는 테두리
    public Font font;
    public int fontSize = 12; // Galmuri11이 그려진 픽셀 크기
    public int scale = 2;
    public Color text = Color.white;
    public Color shadow = new Color32(19, 27, 27, 255); // 글자 그림자. 그림의 외곽선 색이다.
    public int padding = 8; // 패널 안쪽 여백. 그림의 테두리(6)보다 넓다.
    public int spacing = 4; // 줄 묶음 안의 위젯 사이
    public Vector2Int buttonPadding = new(6, 3);
    public Vector2Int fieldPadding = new(6, 4);

    /// 패널. 안의 위젯을 세로로 늘어놓고 그만큼 커진다.
    public RectTransform Panel(Transform parent)
    {
        var image = Sliced("Panel", parent, panel);
        Group<VerticalLayoutGroup>(image.gameObject, new RectOffset(padding, padding, padding, padding));
        var fitter = image.gameObject.AddComponent<ContentSizeFitter>();
        fitter.horizontalFit = fitter.verticalFit = ContentSizeFitter.FitMode.PreferredSize;
        return image.rectTransform;
    }

    /// 라벨. width를 주면 글자와 상관없이 그 너비다.
    public Text Label(Transform parent, string content, int width = 0)
    {
        var label = Make<Text>("Label", parent);
        label.font = font;
        label.fontSize = fontSize * scale;
        label.color = text;
        label.text = content;
        label.horizontalOverflow = HorizontalWrapMode.Overflow;
        label.verticalOverflow = VerticalWrapMode.Overflow;
        label.raycastTarget = false;
        var drop = label.gameObject.AddComponent<Shadow>();
        drop.effectColor = shadow;
        drop.effectDistance = new Vector2(scale, -scale);
        if (width > 0)
            label.gameObject.AddComponent<LayoutElement>().preferredWidth = width * scale;
        return label;
    }

    /// 글자가 적힌 버튼. 올리면, 누르면, 누를 수 없으면 그림이 바뀐다.
    public Button Button(Transform parent, string content, UnityAction onClick)
    {
        var image = Sliced("Button", parent, button);
        Group<HorizontalLayoutGroup>(image.gameObject, new RectOffset(buttonPadding.x, buttonPadding.x, buttonPadding.y, buttonPadding.y));
        Label(image.transform, content);
        var b = image.gameObject.AddComponent<Button>();
        b.targetGraphic = image;
        b.transition = Selectable.Transition.SpriteSwap;
        b.spriteState = new SpriteState { highlightedSprite = buttonHover, pressedSprite = buttonPressed, selectedSprite = button, disabledSprite = buttonDisabled };
        b.onClick.AddListener(onClick);
        return b;
    }

    /// 너비가 width인 한 줄 입력칸. 누르면 입력하고, 입력하는 동안 테두리를 얹는다.
    public InputField Field(Transform parent, int width)
    {
        var image = Sliced("Field", parent, field);
        Group<HorizontalLayoutGroup>(image.gameObject, new RectOffset(fieldPadding.x, fieldPadding.x, fieldPadding.y, fieldPadding.y));
        var size = image.gameObject.AddComponent<LayoutElement>();
        size.preferredWidth = width * scale;
        size.minHeight = (fontSize + 2 * fieldPadding.y) * scale;
        var label = Label(image.transform, "");
        label.horizontalOverflow = HorizontalWrapMode.Wrap; // InputField는 넘치는 글자를 그리지 않는다.
        label.gameObject.AddComponent<LayoutElement>().flexibleWidth = 1;
        // 테두리는 Selectable의 색 바꾸기로 켠다. 입력하는 동안(Selected)과 누르는 동안만 보인다.
        var focus = Sliced("Focus", image.transform, fieldFocus);
        focus.raycastTarget = false;
        focus.gameObject.AddComponent<LayoutElement>().ignoreLayout = true;
        focus.rectTransform.anchorMin = Vector2.zero;
        focus.rectTransform.anchorMax = Vector2.one;
        focus.rectTransform.sizeDelta = Vector2.zero;
        var input = image.gameObject.AddComponent<InputField>();
        input.textComponent = label;
        input.targetGraphic = focus;
        input.colors = new ColorBlock
        {
            normalColor = Color.clear, highlightedColor = Color.clear, disabledColor = Color.clear,
            pressedColor = Color.white, selectedColor = Color.white, colorMultiplier = 1,
        };
        return input;
    }

    /// 안의 위젯을 가로로 늘어놓는 줄 묶음
    public RectTransform Row(Transform parent) => Group<HorizontalLayoutGroup>(Node("Row", parent).gameObject, new RectOffset());

    /// 안의 위젯을 세로로 늘어놓는 줄 묶음
    public RectTransform Column(Transform parent) => Group<VerticalLayoutGroup>(Node("Column", parent).gameObject, new RectOffset());

    /// 위젯들을 padding 안에 spacing을 두고 늘어놓는다. 위젯마다 자기가 바라는 크기이고 가운데 높이에 맞춘다.
    RectTransform Group<T>(GameObject on, RectOffset inside) where T : HorizontalOrVerticalLayoutGroup
    {
        var group = on.AddComponent<T>();
        group.padding = new RectOffset(inside.left * scale, inside.right * scale, inside.top * scale, inside.bottom * scale);
        group.spacing = spacing * scale;
        group.childAlignment = TextAnchor.MiddleLeft;
        group.childControlWidth = group.childControlHeight = true;
        group.childForceExpandWidth = group.childForceExpandHeight = false;
        return (RectTransform)on.transform;
    }

    /// sprite를 9-slice로 늘려 그리는 그림
    Image Sliced(string name, Transform parent, Sprite sprite)
    {
        var image = Make<Image>(name, parent);
        image.sprite = sprite;
        image.type = Image.Type.Sliced;
        image.pixelsPerUnitMultiplier = 1f / scale;
        return image;
    }

    static T Make<T>(string name, Transform parent) where T : Component => Node(name, parent).gameObject.AddComponent<T>();

    static RectTransform Node(string name, Transform parent)
    {
        var node = (RectTransform)new GameObject(name, typeof(RectTransform)).transform;
        node.SetParent(parent, false);
        return node;
    }
}
