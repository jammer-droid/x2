---
{
  "id": "effekseer-hit-review",
  "type": "Reference",
  "source": {
    "kind": "article",
    "title": "05. Let’s create a hit mark (Slashing)!",
    "author": "Effekseer contributors",
    "url": "https://effekseer.github.io/Help_Tool/en/ToolTutorial/05.html",
    "locator": "Slashing effect tutorial; Sword line; Impact; Flash1; Flash2"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://effekseer.github.io/Help_Tool/en/ToolTutorial/05.html",
    "checked_at": "2026-12-24",
    "permitted_uses": {
      "analysis": "allowed",
      "local_storage": "unknown",
      "generation_input": "unknown",
      "commercial_use": "unknown",
      "modification": "unknown",
      "redistribution": "unknown"
    },
    "attribution": "Effekseer contributors"
  },
  "observations": [
    "튜토리얼은 여러 노드와 시간 변화를 조합해 30프레임 정도의 타격 효과를 구성한다."
  ],
  "hypotheses": [
    "판정 이벤트와 첫 가시 프레임을 대조하면 접촉 피드백 지연을 찾을 수 있다.",
    "레이어를 하나씩 숨기면 접촉 지점과 진행 방향을 읽히게 하는 요소를 구별할 수 있다."
  ],
  "transferable_principles": [
    "노드별 형태·수명·크기·색 변화를 분리해서 조절한다.",
    "뷰어 재생 범위와 입자 수명을 별도 값으로 관리한다."
  ],
  "source_id": "effekseer-hit"
}
---

# 05. Let’s create a hit mark (Slashing)!

튜토리얼은 여러 노드와 시간 변화를 조합해 30프레임 정도의 타격 효과를 구성한다.

## 원문 위치

[Slash hit effect tutorial](https://effekseer.github.io/Help_Tool/en/ToolTutorial/05.html)에서 해당 내용을 확인한다.

## 적용 한계

30프레임을 0.5초로 해석하는 것은 60fps 전제다. 프로젝트 시뮬레이션 tick과 효과 프레임을 혼동하지 않는다.

## 구성 원리

튜토리얼의 slash hit 예시는 여러 노드로 타격 순간의 형태와 확산을 나누어 구성한다. 약 30프레임의 효과를 기준으로 노드별 시작과 소멸, 크기와 움직임을 조절한다. 각 노드를 따로 확인하면 어떤 레이어가 충돌 지점과 진행 방향을 읽게 하는지 파악할 수 있다.

Easing은 시간에 따른 시작값과 끝값의 변화를 지정하는 방식이다. 속도·가속도 방식은 움직임의 변화율을 지정한다. 두 방식을 같은 이름의 ‘속도 조절’로 묶으면 원하는 곡선을 재현하기 어렵다. 원문의 수치가 사용하는 효과 프레임과 게임 시뮬레이션 tick을 구별한다.

## 노드 구성과 수명 설정

회전 빌보드와 additive 표현은 선과 빛의 보임을 만들고, 크기 easing과 색 easing은 서로 다른 속성을 바꾼다. 뷰어의 끝 프레임 30과 입자 수명 20은 다른 값이다. 뷰어 재생 범위를 바꿨다고 모든 입자의 생존 시간이 바뀌지는 않는다. 원문을 따라 만들 때 노드별 텍스처·표시 방식·수명·크기·색을 각각 대조해야 한다.

| 노드 | 원문에서 확인할 구성 | 검증할 차이 |
| --- | --- | --- |
| Sword line | 베기 선, 회전 빌보드 | 선의 방향과 접촉 지점 |
| Impact | 입자 10개 발생 | 발생 개수와 퍼지는 방향 |
| Flash1 | Particle01, additive | 첫 섬광의 크기·색 변화 |
| Flash2 | Flash1 복제 후 Particle03 | 두 섬광의 형태와 겹침 |

튜토리얼의 뷰어·입자 설정과 각 노드 편집 단계를 순서대로 대조한다. 크기 easing과 색 easing의 대상을 구별한다.

## 적용 가설과 검증

게임에서는 실제 hit 이벤트 시각을 기준으로 효과를 시작하는 설계를 택할 수 있다. 판정이 먼저 나고 시각 효과가 늦게 시작하면 공격의 접촉 위치가 불분명해질 수 있다. 녹화에서 판정 이벤트와 첫 가시 프레임을 대조하고, 레이어를 하나씩 숨겨 중심 형태·잔광·확산의 기여를 확인한다.

3D 이펙트를 2D 카메라에서 사용할 때도 화면에 투영된 크기와 가독성을 검증해야 한다. 노드 수가 많다는 이유만으로 효과가 더 잘 읽히지는 않는다. 이 튜토리얼은 제작 원리를 설명하며 자료 자체의 재배포나 생성 입력 권한을 부여하는 근거는 아니다.
