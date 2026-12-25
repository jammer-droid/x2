---
{
  "id": "celeste-forgiveness-review",
  "type": "Reference",
  "source": {
    "kind": "article",
    "title": "Celeste & Forgiveness",
    "author": "Maddy Thorson",
    "url": "https://maddymakesgames.com/articles/celeste_and_forgiveness/index.html",
    "locator": "Sections 1–10"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://maddymakesgames.com/articles/celeste_and_forgiveness/index.html",
    "checked_at": "2026-12-24",
    "permitted_uses": {
      "analysis": "allowed",
      "local_storage": "unknown",
      "generation_input": "unknown",
      "commercial_use": "unknown",
      "modification": "unknown",
      "redistribution": "unknown"
    },
    "attribution": "Maddy Thorson"
  },
  "observations": [
    "지면 이탈 직후 점프, 착지 직전 눌러 유지한 점프, 정점 부근 중력 변화가 각각 허용 범위를 넓힌다."
  ],
  "hypotheses": [
    "접지 유예와 입력 예약의 실행 지점을 하나로 모으면 중복 점프 소비를 검증하기 쉽다."
  ],
  "transferable_principles": [
    "플레이어 의도와 시간·공간 경계가 조금 어긋날 때 허용 범위를 넓힌다.",
    "시간 보정·공간 보정·운동량·자원 복원은 서로 다른 상태 변경으로 검증한다."
  ],
  "source_id": "celeste-forgiveness"
}
---

# Celeste & Forgiveness

지면 이탈 직후 점프, 착지 직전 눌러 유지한 점프, 정점 부근 중력 변화가 각각 허용 범위를 넓힌다.

## 원문 위치

[§§1–3](https://maddymakesgames.com/articles/celeste_and_forgiveness/index.html)에서 해당 내용을 확인한다.

## 적용 한계

허용 시간의 숫자는 글에 없다. 글의 입력 유지 조건을 누르기 이벤트만으로 바꾸는 것은 설계 변경이다.

## 입력과 공간의 관용

§1의 코요테 타임은 지면을 떠난 직후에도 점프를 인정한다. §2의 점프 버퍼는 착지 직전 점프 버튼을 누르고 유지하면 착지 프레임에 점프를 시작한다. 두 규칙은 입력 시점을 허용하는 방향이 반대다. §3은 버튼을 누른 채 점프 정점 부근에 도달했을 때 중력을 절반으로 줄여 정점 근처 제어를 돕는다.

원문은 이 사례를 플레이어가 의도한 동작을 조금 더 자주 성공하게 하는 방법으로 설명한다. 글 자체는 코요테 타임이나 입력 버퍼의 밀리초 기본값을 주지 않는다. 공개 Player.cs의 JumpGraceTime 0.1초는 특정 코드의 접지 유예 예시이며 입력 버퍼 길이로 인용해서는 안 된다.

## 적용 설계와 상태 전이

코요테 타임 구현은 마지막 접지 뒤 유예 상태를 두고 점프 성공 또는 시간 만료 때 종료할 수 있다. 입력 버퍼 구현은 입력을 예약한 뒤 실행 가능 상태가 되면 한 번 소비하고 만료하면 버릴 수 있다. 두 상태를 결합할 때 하나의 입력이 예약 소비와 유예 점프를 중복 실행하지 않도록 점프 실행 지점을 하나로 모으는 편이 검증하기 쉽다.

검증자는 발판 이탈 뒤 시간 간격과 착지 전 입력 간격을 각각 바꿔 경계 양쪽을 시험한다. 허용 창 안에서는 점프가 한 번 발생하고 바깥에서는 발생하지 않아야 한다. 입력을 눌렀다 뗀 경우까지 예약할지는 원문의 유지 조건을 확장하는 프로젝트 결정이다.

## 공간 보정과 자원 복원

원문의 §§4–10은 시간뿐 아니라 공간과 이전 행동의 해석도 넓힌다. 모서리 보정과 반고체 발판에서의 대시 보정은 조금 어긋난 위치에서도 의도한 움직임을 이어 주는 사례다. 움직이는 물체의 운동량 전달과 벽 점프 허용 범위는 이동의 경계를 완화한다. 벽 동작 뒤 입력을 해석해 행동을 바꾸고 스태미나를 돌려주는 사례는 과거 동작의 결과를 소급 조정한다. 따라서 모든 관용을 하나의 입력 타이머로 구현할 수는 없다. 각 보정이 충돌·운동량·자원에 미치는 효과를 별도로 기록하고 실제 시연의 경계 상황을 재현해야 한다.
