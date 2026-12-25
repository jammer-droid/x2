---
{
  "id": "gaffer-lockstep-review",
  "type": "Reference",
  "source": {
    "kind": "article",
    "title": "Deterministic Lockstep",
    "author": "Glenn Fiedler",
    "url": "https://gafferongames.com/post/deterministic_lockstep/",
    "locator": "Determinism; Networking Inputs; Playout Delay Buffer"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://gafferongames.com/post/deterministic_lockstep/",
    "checked_at": "2026-12-24",
    "permitted_uses": {
      "analysis": "allowed",
      "local_storage": "unknown",
      "generation_input": "unknown",
      "commercial_use": "unknown",
      "modification": "unknown",
      "redistribution": "unknown"
    },
    "attribution": "Glenn Fiedler"
  },
  "observations": [
    "같은 초기 상태와 입력 순서가 같은 결과를 내야 하며 입력이 없으면 해당 프레임 진행을 기다린다."
  ],
  "hypotheses": [
    "프레임별 상태 해시를 대조하면 결정성 불일치의 첫 위치를 찾을 수 있다."
  ],
  "transferable_principles": [
    "프레임 번호로 입력 상태의 순서와 중복을 관리한다.",
    "지터 완화에 필요한 버퍼 지연과 진행 대기를 별도로 측정한다."
  ],
  "source_id": "gaffer-lockstep"
}
---

# Deterministic Lockstep

같은 초기 상태와 입력 순서가 같은 결과를 내야 하며 입력이 없으면 해당 프레임 진행을 기다린다.

## 원문 위치

[Determinism, Networking Inputs, Playout Delay Buffer](https://gafferongames.com/post/deterministic_lockstep/)에서 해당 내용을 확인한다.

## 적용 한계

입력 지연 버퍼는 네트워크 지터를 흡수하면서 지연을 늘린다. 행동 예약용 입력 버퍼와 목적이 다르다.

## 결정성과 전송의 연결

Lockstep은 동일 초기 상태와 동일 프레임 입력이 비트 수준으로 같은 결과를 만든다는 전제에 의존한다. 상태 전체 대신 프레임 입력을 보내므로 입력 크기가 작을 때 대역폭을 줄일 수 있다. 원문의 6비트 입력 사례는 해당 입력 표현의 조건이며 모든 게임의 패킷 크기가 아니다.

원문은 ODE의 제약 처리 순서를 프레임 번호로 고정한 사례를 다룬다. 같은 기기·운영체제·바이너리 범위의 결과를 다른 컴파일러와 아키텍처까지 일반화할 수 없다. 고정 dt 외에도 연산 순서와 구현 환경이 영향을 준다.

## 지터와 진행 조건

해당 프레임의 입력이 없으면 시뮬레이션은 진행하지 못한다. Playout delay buffer는 입력을 조금 모아 두고 일정한 간격으로 소비해 도착 간격의 변화를 흡수한다. 이 안정성은 추가 지연과 맞바꾼다. 플레이어가 착지 전에 누른 점프를 예약하는 입력 버퍼와 기능이 다르다.

작은 미확인 입력을 UDP 패킷에 중복해서 넣는 방식은 재전송 대기를 줄일 수 있다. 수신 측은 이미 받은 프레임을 중복 실행하지 않아야 한다. 입력이 작다는 전제 없이 같은 전략을 적용하면 전송량 비용이 커진다.

## 입력 표본화와 확인 응답

입력은 키가 눌린 순간의 이벤트만이 아니라 각 프레임 시작에 표본화한 입력 상태다. 송신자는 프레임 번호를 붙이고 확인 응답을 받지 못한 작은 입력을 이후 패킷에 다시 포함한다. 수신자는 프레임 번호로 중복을 제거하며, 확인된 입력부터 재전송 대상에서 제외한다. 이 종료 조건이 없으면 중복 전송이 계속 늘어난다.

## 적용 검증

검증자는 동일 바이너리에서 같은 입력 기록을 두 번 실행해 프레임별 상태 해시를 비교하고 최초 불일치 위치를 찾는다. 지터·손실 조건에서는 진행 대기와 입력 지연을 각각 기록한다. 다른 플랫폼 지원 여부는 별도 재현 실험으로 결정한다.
