using System.Collections.Generic;
using UnityEngine;

/// 바닥 타일의 그림을 모은 한 장. 칸마다 둘레를 가장자리 픽셀로 1px씩 늘려 둔다.
/// 칸이 붙은 시트에서 바로 자르면, 텍셀이 화면 픽셀의 정수배가 아니어서 타일 경계에 걸린 픽셀이 이웃 칸을 읽어 줄이 생긴다(X2-172).
public sealed class ExtrudedAtlas
{
    const int Size = 16, Slot = Size + 2;
    const int Slots = 12; // 한 변의 칸 수. 바닥 그림은 풀 5, 길과 물 47씩, 물결 4로 103칸이다.
    const int Side = Slot * Slots;
    readonly Texture2D texture = new(Side, Side, TextureFormat.RGBA32, false) { filterMode = FilterMode.Point, wrapMode = TextureWrapMode.Clamp };
    readonly Color32[] pixels = new Color32[Side * Side];
    readonly Dictionary<Texture2D, Color32[]> sheets = new();
    readonly Dictionary<(Texture2D, int, int), Sprite> made = new();

    /// 시트 sheet의 (col, row) 칸. row는 위에서부터 센다. 그림은 Apply를 부른 뒤에 보인다.
    public Sprite Cell(Texture2D sheet, int col, int row)
    {
        if (made.TryGetValue((sheet, col, row), out var sprite))
            return sprite;
        if (!sheets.TryGetValue(sheet, out var source))
            sheets.Add(sheet, source = sheet.GetPixels32());
        int x0 = col * Size, y0 = sheet.height - (row + 1) * Size;
        int sx = made.Count % Slots * Slot, sy = made.Count / Slots * Slot;
        for (int dy = -1; dy <= Size; dy++)
            for (int dx = -1; dx <= Size; dx++)
                pixels[(sy + 1 + dy) * Side + sx + 1 + dx] =
                    source[(y0 + Mathf.Clamp(dy, 0, Size - 1)) * sheet.width + x0 + Mathf.Clamp(dx, 0, Size - 1)];
        sprite = Sprite.Create(texture, new Rect(sx + 1, sy + 1, Size, Size), new Vector2(0.5f, 0.5f), Size, 0, SpriteMeshType.FullRect);
        made.Add((sheet, col, row), sprite);
        return sprite;
    }

    public void Apply()
    {
        texture.SetPixels32(pixels);
        texture.Apply(false, true);
    }
}
