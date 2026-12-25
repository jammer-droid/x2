---
{
  "id": "sprite-pivot",
  "type": "Concept",
  "title": "스프라이트 기준점과 프레임 정렬",
  "aliases": [
    "스프라이트 피벗",
    "sprite pivot",
    "Sprite2D offset",
    "프레임 정렬"
  ],
  "dimensions": [
    "2d"
  ],
  "genres": [
    "action"
  ],
  "goals": [
    "프레임 전환 중 캐릭터와 판정의 기준점을 유지한다."
  ],
  "applicable_when": [
    "애니메이션 프레임이 바뀔 때 캐릭터 발이나 손이 의도 없이 튀는 경우",
    "스프라이트 시트의 셀과 표시 위치를 맞춰야 하는 경우"
  ],
  "avoid_when": [
    "이미지의 시각적 기준점 보정으로 실제 충돌 위치 오류를 덮으려는 경우",
    "프레임마다 의도적으로 이동하는 동작을 모두 같은 위치로 강제하려는 경우"
  ],
  "related": [
    {
      "type": "enhances",
      "target": "representation"
    }
  ],
  "parameters": [
    {
      "id": "offset",
      "unit": "px",
      "description": "텍스처를 그리는 상대 위치. Godot 2D에서 +Y는 아래쪽이다."
    },
    {
      "id": "frame",
      "unit": "index",
      "description": "표시할 셀의 번호. hframes·vframes와 함께 결정한다."
    },
    {
      "id": "hframes-vframes",
      "unit": "count",
      "description": "스프라이트 시트의 열·행 개수."
    }
  ],
  "validation": [
    "월드 위치와 충돌 도형을 고정하고 전체 프레임을 전환한다. 의도한 접지 프레임에서 발 기준점이 유지되는지 확인한다.",
    "홀수·짝수 크기 텍스처와 좌우 반전에서 픽셀 경계·판정 상대 위치를 비교한다."
  ],
  "evidence": [
    "godot-sprite2d",
    "godot-2d-sprite-animation",
    "unity-sprite-editor-reference",
    "unity-use-sprite-editor",
    "aseprite-slices",
    "unity-sprite-editor-reference-review",
    "unity-use-sprite-editor-review",
    "aseprite-slices-review"
  ]
}
---

# 스프라이트 기준점과 프레임 정렬

스프라이트의 그리기 기준과 프레임 선택을 확인한 뒤, 그림과 게임 판정의 상대 위치를 맞춘다.

## 원문에서 확인한 동작

`Sprite2D`의 `centered`는 텍스처를 가운데에 배치하고 `offset`은 그리기 위치를 옮긴다. `offset.y`를 늘리면 화면 아래로 이동한다. 픽셀 아트는 가운데 배치 결과가 픽셀 사이에 놓여 변형되어 보일 수 있다. 문서는 가운데 배치를 끄거나 프로젝트의 픽셀 스냅 설정을 검토하도록 안내한다. 이 속성은 텍스처 표시를 설명하며 충돌 도형을 자동으로 옮긴다는 계약은 아니다.

`hframes`와 `vframes`는 시트의 열·행 수다. `frame`은 현재 셀을 선택하고 `frame_coords`는 같은 선택을 좌표로 표현한다. 열·행 수가 바뀌면 같은 시각적 셀을 유지하도록 frame이 조정되며 유지할 수 없으면 0으로 돌아간다.

「Sprite sheet with AnimatedSprite2D」는 시트에서 선택한 셀들을 SpriteFrames에 넣는 절차를 설명한다. 「Sprite sheet with AnimationPlayer」는 Sprite2D의 frame 값을 시간축에서 바꾸는 절차를 설명한다. 두 절차 자체가 셀 속 그림의 발 위치를 자동으로 정렬한다는 뜻은 아니다.

## 적용 설계와 비교 사례

각 셀의 바닥 행을 공통 기준으로 삼는 방식은 이 프로젝트에 적용할 정렬 규칙이다. 시트의 셀 크기가 같아도 그림 주위 투명 여백이 다르면 발이 셀 안에서 다른 위치에 놓일 수 있다. 검증자는 월드 위치를 고정하고 프레임을 겹쳐 보며 셀 원점, 발 위치, 공격 판정의 기준점을 각각 표시한다.

걷기의 접지 구간에서 발이 튄다면 원본 그림의 여백과 표시 offset을 먼저 구분한다. 공격 중 손이 앞으로 나가는 의도된 변위는 그대로 보존한다. 시트 수정을 통해 맞출지 별도 표시 보정을 둘지는 제작 결정이며 Godot의 자동 기능으로 기록하지 않는다.

## 예상 검증 결과와 한계

검증자는 프레임 전환만으로 월드 위치와 충돌 도형이 바뀌지 않는지 확인한다. 좌우 반전에서도 발 기준점은 유지되어야 하며 무기 판정은 의도한 쪽에 있어야 한다. 픽셀 스냅을 켰을 때 시각적 떨림이 줄더라도 서브픽셀 움직임의 표현이 달라질 수 있으므로 실제 카메라 줌에서 비교한다. 원문은 특정 셀 크기나 발 피벗을 보편적 정답으로 정하지 않는다.

## 근거

- [Sprite2D — Property Descriptions의 centered, offset, frame, hframes, vframes](../../originals/godot-sprite2d/godot-sprite2d.html)
- [2D sprite animation — Sprite sheet with AnimatedSprite2D / Sprite sheet with AnimationPlayer](../../originals/godot-2d-sprite-animation/godot-2d-sprite-animation.html)

## 다른 도구에서 같은 기준을 옮길 때

Unity의 Custom Pivot은 왼쪽 아래 원점과 Normalized/Pixels 단위를 구분한다. Aseprite는 Slice의 bounds와 pivot을 구분하지만 문서의 JSON 예시에는 pivot 필드가 없다. 도구 이름만 바꿔 같은 좌표를 복사하지 말고 실제 내보내기와 임포트 결과를 비교한다.

- [Sprite Editor tab reference for the Sprite Editor window](../references/unity-sprite-editor-reference.md)
- [Cut out sprites from a texture (Sprite Editor)](../references/unity-use-sprite-editor.md)
- [Aseprite Docs: Slices](../references/aseprite-slices.md)
