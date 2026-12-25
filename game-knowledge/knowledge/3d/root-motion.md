---
{
  "id": "root-motion",
  "type": "Concept",
  "title": "루트 모션과 이동 소유권",
  "aliases": [
    "루트 모션",
    "root motion",
    "AnimationTree",
    "발 미끄러짐"
  ],
  "dimensions": [
    "3d"
  ],
  "genres": [
    "action"
  ],
  "goals": [
    "애니메이션 이동을 충돌 이동과 연결하고 이중 이동을 피한다."
  ],
  "applicable_when": [
    "발 구르기와 실제 이동 거리를 맞춰야 하는 애니메이션 기반 이동을 사용할 때",
    "연출에서 캐릭터가 물체와 정확한 상대 위치로 상호작용해야 할 때"
  ],
  "avoid_when": [
    "게임 이동과 애니메이션 이동이 같은 변위를 중복 적용하는 경우",
    "리타게팅의 자세 오류를 루트 이동량 조절만으로 해결하려는 경우"
  ],
  "related": [
    {
      "type": "uses",
      "target": "retargeting"
    },
    {
      "type": "enhances",
      "target": "representation"
    }
  ],
  "parameters": [
    {
      "id": "motion-delta",
      "unit": "transform delta",
      "description": "선택한 루트 트랙에서 추출한 위치·회전·크기 변화."
    },
    {
      "id": "update-dt",
      "unit": "s",
      "description": "변위를 속도로 변환하는 적용 설계에서 사용하는 시간 간격."
    }
  ],
  "validation": [
    "한 애니메이션 구간의 루트 변위를 기록하고 정지 화면에서 추출 전후의 시각적 이동을 비교한다.",
    "벽 앞에서 충돌 이동이 막혀도 애니메이션이 몸체를 벽 너머로 밀어내지 않는지 검사한다."
  ],
  "evidence": [
    "godot-animation-tree",
    "game-ai-pro-133",
    "unity-root-motion",
    "unreal-root-motion",
    "unreal-pose-warping-stride",
    "unity-root-motion-review",
    "unreal-root-motion-review",
    "unreal-pose-warping-stride-review"
  ]
}
---

# 루트 모션과 이동 소유권

루트 트랙의 이동을 추출해 게임 이동 경로에 적용하고, 화면의 뼈대 이동과 몸체 이동이 중복되지 않게 한다.

## 원문에서 확인한 동작

「AnimationTree and AnimationPlayer」에서 AnimationTree는 자체 애니메이션을 저장하지 않고 AnimationPlayer가 가진 애니메이션의 재생을 제어한다. 「Root motion」은 루트 뼈대에 이동을 담으면 발걸음을 바닥과 맞추고 연출의 물체 상호작용을 정밀하게 만들 수 있다고 설명한다.

Godot에서 해당 뼈대를 루트 모션 트랙으로 선택하면 뼈대의 변환이 시각적으로 상쇄되어 애니메이션이 제자리에서 재생된다. AnimationTree API의 `get_root_motion_position`, `get_root_motion_rotation`, `get_root_motion_scale`은 변화량을 얻는 API다. 이름 끝에 `_accumulator`가 붙은 API는 실제로 블렌딩된 값을 얻는 항목으로 원문이 구별한다. 이 둘을 같은 프레임 변위라고 취급하지 않는다.

원문은 추출한 이동을 CharacterBody3D의 move_and_slide 같은 이동 경로에 연결할 수 있다고 설명한다. RootMotionView는 편집 중 바닥처럼 확인할 수 있는 도구이며 게임 중에는 기본적으로 비활성화된다.

## 적용 설계와 이동의 책임

프로젝트는 애니메이션이 요청한 이동량을 게임의 충돌 이동에 한 번 전달하는 계약을 둘 수 있다. API가 준 변위를 속도로 바꾸는 경우에는 적용 시간 간격과 좌표계를 확인해야 한다. 원문은 모든 노드 구성에 통용되는 변위·속도 변환식을 제공하지 않는다.

AnimationTree가 시각적 루트 변환을 상쇄했는지, 별도의 입력 이동 코드가 같은 거리를 더하지 않는지 먼저 확인한다. 충돌 때문에 실제 이동이 줄었을 때 애니메이션 속도·자세를 어떻게 조절할지는 별도 정책이다. 단순히 원래 루트 변위를 강제하면 충돌 계약과 부딪힌다.

Game AI Pro 25장의 애니메이션 기반 이동 사례는 계획기가 속도를 조절하는 설계를 제공한다. 이 사례를 특정 루트 궤적 형태가 언제나 필수라는 규칙으로 일반화하지 않는다.

## 예상 검증 결과와 한계

검증자는 장애물이 없는 한 주기에서 요청 변위와 실제 이동을 비교한다. 두 값을 모두 더한 것처럼 거리가 두 배가 되면 이동 소유권을 다시 확인한다. 벽 앞에서는 실제 위치가 멈춰야 한다. 그때 발이 미끄러지는 현상은 충돌 제한과 애니메이션의 이동 기대가 어긋난 결과일 수 있다. 팔·발의 자세 자체가 뒤틀리는 리타게팅 문제와 구분한다. 루트 모션을 사용한다고 충돌 상황의 발 접촉이 자동으로 해결되지는 않는다.

## 근거

- [Using AnimationTree — AnimationTree and AnimationPlayer / Root motion](../../originals/godot-animation-tree/godot-animation-tree.html)
- [Game AI Pro 25장 원문 — 애니메이션 기반 이동](../../originals/game-ai-pro-133/GameAIPro_Chapter25_Animation-Driven_Locomotion_with_Locomotion_Planning.pdf)

## 속도·보폭·높이의 문제를 분리하기

Unity의 Feet 기준은 블렌딩 높이의 기준이며 발을 고정하는 IK가 아니다. Unreal의 Stride Warping은 이동 속도에 보폭을 맞춘다. 루트 변위를 올바르게 적용했어도 보폭과 실제 속도가 다르면 발 미끄러짐이 남을 수 있다. 적용 가설은 먼저 몸체 이동 소유권을 확인한 뒤 보폭을 조절하고 마지막에 접지 보정을 비교하는 것이다.

- [How Root Motion works (Unity Manual)](../references/unity-root-motion.md)
- [Root Motion in Unreal Engine](../references/unreal-root-motion.md)
- [Pose Warping in Unreal Engine (Stride Warping)](../references/unreal-pose-warping-stride.md)
