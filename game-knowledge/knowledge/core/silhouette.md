---
{
  "id": "silhouette",
  "type": "Concept",
  "title": "전투 실루엣 가독성",
  "aliases": [
    "전투 실루엣 가독성",
    "silhouette",
    "적 공격 가독성",
    "공격 자세 구별",
    "실루엣"
  ],
  "dimensions": [
    "any"
  ],
  "genres": [
    "action"
  ],
  "goals": [
    "캐릭터의 외곽 형태와 핵심 자세로 공격·방어·피격을 빠르게 구분한다."
  ],
  "applicable_when": [
    "적의 공격 종류나 대응 시점을 알아보기 어려운 경우"
  ],
  "avoid_when": [
    "단색 정지 화면만 통과하고 실제 카메라·배경·속도에서 읽힘을 확인하지 않은 경우"
  ],
  "related": [
    {
      "type": "enhances",
      "target": "melee-attack"
    },
    {
      "type": "uses",
      "target": "accessibility"
    }
  ],
  "parameters": [
    {
      "id": "display_size",
      "unit": "px",
      "description": "실제 화면에 표시되는 크기"
    }
  ],
  "validation": [
    "단독·다중 적 조건에서 실제 속도의 동작 구분과 대응 결과를 비교한다."
  ],
  "evidence": [
    "gd-silhouettes",
    "gd-silhouettes-review",
    "80lv-animation-tips",
    "80lv-animation-tips-review",
    "cobo-pixel-character-size",
    "cobo-pixel-character-size-review"
  ]
}
---

# 전투 실루엣 가독성

캐릭터의 외곽 형태와 핵심 자세로 공격·방어·피격을 빠르게 구분한다.

실루엣은 캐릭터 식별과 동작 구분에 사용할 수 있다. 설계자는 공격의 준비 자세와 접촉 자세를 단색으로 비교하되 실제 화면 크기와 가려짐을 유지한다. 작은 팔다리를 줄이는 선택은 특정 픽셀 스타일의 사례이고 모든 캐릭터를 같은 비율로 만드는 규칙은 아니다.

검증자는 같은 적의 두 공격을 무작위로 보여주고 공격 종류를 구분하는지 기록한다. 색·장식만 제거했을 때 구분이 사라진다면 자세 차이와 다른 단서를 함께 검토한다. 타격 정지 중의 포즈도 결과를 읽게 해야 한다. 한 프레임 준비 자세의 표현 효과와 플레이어에게 반응 시간을 주는 적 예고는 서로 다른 검증 대상이다.

## 근거

- [Why one developer says fighting game devs need to think about silhouettes](../references/gd-silhouettes.md)
- [Tips on Making Fluid and Powerful Animations](../references/80lv-animation-tips.md)
- [Pixel art character size: why we made our characters smaller](../references/cobo-pixel-character-size.md)
