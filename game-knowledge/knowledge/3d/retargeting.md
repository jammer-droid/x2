---
{
  "id": "retargeting",
  "type": "Concept",
  "title": "뼈대 리타게팅과 기준 자세",
  "aliases": [
    "리타게팅",
    "retargeting",
    "Bone Rest",
    "SkeletonProfileHumanoid"
  ],
  "dimensions": [
    "3d"
  ],
  "genres": [
    "action"
  ],
  "goals": [
    "뼈대 이름·기준 자세·비율을 맞춰 애니메이션을 공유한다."
  ],
  "applicable_when": [
    "서로 다른 모델이 같은 인간형 애니메이션을 공유해야 하는 경우",
    "이름이 같은 뼈대인데 재생 자세나 보폭이 달라지는 경우"
  ],
  "avoid_when": [
    "원래 Bone Rest가 외부 작업의 핵심인데 이를 덮어쓰는 비용을 확인하지 않은 경우",
    "비인간형 모델을 인간형 프로필에 억지로 맞추려는 경우"
  ],
  "related": [
    {
      "type": "enhances",
      "target": "root-motion"
    },
    {
      "type": "enhances",
      "target": "representation"
    }
  ],
  "parameters": [
    {
      "id": "motion-scale",
      "unit": "scale factor",
      "description": "정규화한 위치 트랙에 재생 시 적용하는 Skeleton 크기 값. 인간형은 Hips 높이를 기준으로 한다."
    },
    {
      "id": "base-height-adjustment",
      "unit": "model length",
      "description": "굽은 무릎·발 등의 기준 높이 보정."
    },
    {
      "id": "bone-map",
      "unit": "mapping",
      "description": "원본 뼈대와 프로필 뼈대의 대응."
    }
  ],
  "validation": [
    "매핑의 누락·중복·부모 자식 경고가 없는지 확인한 뒤 T-pose와 걷기를 재생한다.",
    "키가 다른 두 모델에서 위치 트랙 정규화 전후의 보폭과 지면 접촉을 비교한다."
  ],
  "evidence": [
    "godot-retargeting-3d-skeletons",
    "unreal-retarget-bipeds",
    "unreal-fix-foot-sliding",
    "unity-timeline-foot-ik",
    "unreal-retarget-bipeds-review",
    "unreal-fix-foot-sliding-review",
    "unity-timeline-foot-ik-review"
  ]
}
---

# 뼈대 리타게팅과 기준 자세

뼈대 이름만 맞추지 않고 기준 자세와 트랙 범위를 함께 맞춰 공유 가능한 애니메이션을 만든다.

## 원문에서 확인한 전제

「To share animations among multiple Skeletons」는 이름이 같은 뼈대도 부모 관계와 위치·회전·크기가 다를 수 있다고 설명한다. Skeleton은 기본 자세의 변환을 Bone Rest로 저장한다. Godot 4의 Bone Pose는 Bone Rest를 포함하며, Godot 3의 상대적 Pose 동작과 다르다.

「Bone Map」은 BoneMap과 SkeletonProfile을 설정한다. 문서의 절차는 SkeletonProfileHumanoid를 전제로 한다. 자동 매핑은 뼈대 이름 패턴을 사용하므로 실패하면 수동으로 고쳐야 한다. 누락·중복·잘못된 부모 자식 관계 경고가 있어도 가져오기는 진행될 수 있다. 가져오기 성공만으로 공유가 올바르다고 판정하지 않는다.

## 트랙 제거와 기준 자세 수정

「Remove Tracks」는 공유 AnimationLibrary에 불필요한 트랙을 제거하는 옵션을 설명한다. Except Bone Transform은 뼈대 Transform 이외를, Unmapped Bones는 매핑되지 않은 뼈대 트랙을 제거한다. Unimportant Positions는 프로필의 root_bone과 scale_base_bone 이외 위치 트랙을 제거한다. 인간형에서는 Root와 Hips가 해당 기준이다. 장식물이 애니메이션되는 장면에 제거 옵션을 적용하면 그 장식물의 움직임이 사라질 수 있다.

「Rest Fixer」의 인간형 기준은 T-pose, 오른손 Y-up 좌표계에서 +Z를 보는 자세, 노드 자체 변환이 없는 상태 등을 포함한다. Apply Node Transforms는 내보내기 때 남은 노드 변환을 적용하지만 뼈대 이외 객체가 포함된 장면에는 부작용이 있을 수 있다. Overwrite Axis는 프로필의 기준 자세에 맞춰 Bone Rest를 바꾼다. 원래 기준 자세가 중요한 모델에는 나쁜 결과를 만들 수 있다.

「Normalize Position Tracks」는 키가 다른 모델 사이에서 보폭 차이로 미끄러져 보이는 문제를 다룬다. 위치 트랙은 scale_base_bone 높이로 정규화하고 재생 때 저장된 motion_scale을 곱한다. 인간형의 기준 뼈대는 Hips다. 옵션을 끄면 정규화하지 않고 motion_scale을 1로 가져온다.

「Fix Silhouette」는 기준 자세의 실루엣에 맞추려 시도한다. T-pose 모델에는 보통 필요하지 않으며 A-pose에서 사용할 수 있다. 큰 실루엣 차이나 bone roll을 모두 고치지는 못한다. 굽 높이 때문에 발 결과가 나빠지면 제외 필터를 검토하고 굽은 무릎·발에는 기준 높이 조절을 검토한다.

## 적용 가설과 예상 검증 결과

검증자는 원본 기준 자세, 매핑 뒤 자세, 보행 재생을 순서대로 비교한다. 팔이 뒤틀리는 문제는 축과 Bone Rest를, 보폭 비율 문제는 위치 정규화와 motion_scale을 먼저 살피는 진단 가설을 둘 수 있다. 몸체 이동이 이중 적용되는 문제는 루트 모션 소유권에서 따로 검사한다.

애니메이션을 공유할 수 있게 되었다고 발이 모든 지형에서 붙어 있다는 보장은 없다. 충돌·속도 변화·지형 높이는 별도 원인이다. 원래 모델에 있던 장식물 동작과 손·무기 위치가 트랙 제거 뒤 보존되는지도 확인한다.

## 근거

- [Retargeting 3D Skeletons — To share animations among multiple Skeletons / Bone Map / Remove Tracks / Rest Fixer](../../originals/godot-retargeting-3d-skeletons/godot-retargeting-3d-skeletons.html)

## 리타게팅 뒤 발을 검증하는 단계

Unreal의 Retarget Root는 비례 이동 전달의 기준이다. Speed Planting은 발 속도 곡선의 정지 구간에서 IK Goal을 붙잡는다. Unity Timeline의 Foot IK는 Humanoid 클립의 발부터 힙까지 배치를 풀며 비인간 리그에 적용할 기능이 아니다. 각 엔진 기능을 같은 이름의 만능 접지 보정으로 취급하지 않는다.

- [Retargeting Bipeds with IK Rig in Unreal Engine](../references/unreal-retarget-bipeds.md)
- [Fix Foot Sliding with IK Retargeter in Unreal Engine](../references/unreal-fix-foot-sliding.md)
- [Animation clip properties: Foot IK (Unity Timeline)](../references/unity-timeline-foot-ik.md)
