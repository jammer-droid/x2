---
{
  "id": "unity-timeline-foot-ik-review",
  "type": "Reference",
  "source_id": "unity-timeline-foot-ik",
  "source": {
    "kind": "documentation",
    "title": "Animation clip properties: Foot IK (Unity Timeline)",
    "author": "Unity Technologies",
    "url": "https://docs.unity3d.com/Packages/com.unity.timeline@6.6/manual/insp-clip-anim.html",
    "locator": "§Animation Playable Asset properties > Foot IK"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://docs.unity3d.com/Packages/com.unity.timeline@6.6/manual/insp-clip-anim.html",
    "checked_at": "2026-12-24",
    "attribution": "Unity Technologies",
    "permitted_uses": {
      "analysis": "allowed",
      "local_storage": "unknown",
      "generation_input": "unknown",
      "commercial_use": "unknown",
      "modification": "unknown",
      "redistribution": "unknown"
    }
  },
  "observations": [
    "Timeline의 Foot IK는 Humanoid 클립에서 발부터 힙까지의 배치를 풀어 미끄러짐 완화를 시도한다."
  ],
  "hypotheses": [
    "동일 클립의 IK 전후 발 궤적을 비교하면 개선과 관절 부작용을 함께 확인할 수 있다."
  ],
  "transferable_principles": [
    "IK 활성화 전후의 접지와 관절 부작용을 함께 검증한다."
  ]
}
---

# Animation clip properties: Foot IK (Unity Timeline)

URL의 패키지 경로는 com.unity.timeline@6.6이다. 본문에서 별도 버전 번호 표시는 확인되지 않았다. Unity Manual 6.7과 같은 버전으로 단정하지 않는다.

## 원문 관측 — Animation Playable Asset properties / Foot IK

Foot IK는 Humanoid를 애니메이션하는 클립에서 역운동학 풋 솔빙을 사용할 때 켠다. 원문은 발에서 힙까지의 배치를 풀고 영향을 주어 발 미끄러짐을 완화하려는 기능으로 설명한다. 완전히 제거한다는 보장은 아니다.

움직이는 발판이나 비인간 골격의 네 발 캐릭터에는 끄라고 안내한다. 이 설정은 Timeline의 Animation clip 속성이므로 게임의 모든 애니메이션 재생 경로에 자동으로 적용되는 전역 옵션으로 취급하지 않는다.

## 적용 가설과 예상 검증

같은 Humanoid 클립에서 Foot IK만 켜고 끈 결과를 비교한다. 접지 구간의 발 이동량, 무릎의 과신전, 원래 의도한 발 들기 동작을 함께 검사한다. 근본 원인이 루트 이동의 이중 적용이라면 먼저 이동 소유권을 바로잡는다.

이 페이지는 지면 탐지 방식·레이캐스트 거리·솔버 비용을 정하지 않는다. 그 세부를 원문의 보장으로 추가하지 않는다. 비인간 모델에 같은 설정을 켜서 얻은 결과를 Humanoid 기능의 근거로 삼지 않는다.

## 연결 개념과 원문 위치

- [관련 개념](../3d/retargeting.md)
- [§Animation Playable Asset properties > Foot IK](https://docs.unity3d.com/Packages/com.unity.timeline@6.6/manual/insp-clip-anim.html)

원문 전체의 로컬 저장 권한이 확인되지 않아 이 분석만 보존한다.
