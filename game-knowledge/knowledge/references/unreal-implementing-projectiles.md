---
{
  "id": "unreal-implementing-projectiles-review",
  "type": "Reference",
  "source_id": "unreal-implementing-projectiles",
  "source": {
    "kind": "documentation",
    "title": "Implementing Projectiles in Unreal Engine",
    "author": "Epic Games",
    "url": "https://dev.epicgames.com/documentation/en-us/unreal-engine/implementing-projectiles-in-unreal-engine",
    "locator": "§Adding a Projectile Movement Component (InitialSpeed, MaxSpeed, Bounciness), §Setting the Projectile's Initial Velocity (FireInDirection), §Limiting the Projectile's Life Span (InitialLifeSpan), §Editing the Projectile's Collision Settings, §Using the New Collision Channel's Settings (SetCollisionProfileName), §Getting Projectiles to React to Collisions (OnComponentHit, OnHit, conditional AddImpulseAtLocation, unconditional Destroy)"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://dev.epicgames.com/documentation/en-us/unreal-engine/implementing-projectiles-in-unreal-engine",
    "checked_at": "2026-12-25",
    "attribution": "Epic Games",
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
    "Epic Games의 FPS 예제는 투사체 이동 컴포넌트에 구형 충돌 컴포넌트를 연결하고 발사 방향과 초기 속력으로 속도를 정한다.",
    "예제는 충돌 채널과 프리셋을 설정하며 수명을 3초로 제한한다. OnHit는 조건이 맞을 때만 충격량을 가하고 조건문 밖에서 Destroy를 호출한다."
  ],
  "hypotheses": [
    "검증자가 같은 투사체로 물리 시뮬레이션 여부만 다른 대상을 쏘면 충격량 적용과 투사체 제거의 조건을 구분할 수 있다."
  ],
  "transferable_principles": [
    "설계자는 발사 허용, 충돌 응답, 대상에 미칠 효과, 투사체가 사라지는 조건을 따로 명시한다."
  ]
}
---

# 투사체가 충돌하거나 수명을 다하면 생기는 일

Epic Games의 [Implementing Projectiles in Unreal Engine](https://dev.epicgames.com/documentation/en-us/unreal-engine/implementing-projectiles-in-unreal-engine)은 1인칭 슈팅 예제를 단계별로 확장한다. 확인한 페이지의 제목은 Unreal Engine 5.9를 표시한다. 아래 수치는 문서의 예제 설정이다. 이 분석은 엔진 실행이나 버전별 기본값 확인을 포함하지 않는다.

## 원문 관측 — 3.1~3.2절의 발사 조건과 속도

- 캐릭터는 발사 버튼을 누른 순간(`IE_Pressed`)에 `Fire`를 호출한다. 예제는 투사체 클래스 지정 여부를 검사하고 카메라 기준 오프셋으로 발사 위치를 정한다. 이 입력 연결은 버튼을 유지하는 동안의 연사 간격을 정의하지 않는다.
- `AFPSProjectile` 생성자는 구형 충돌 컴포넌트를 루트로 삼고 `UProjectileMovementComponent`의 이동 대상으로 지정한다. 예제는 초기 속력과 최대 속력에 모두 3,000을 지정한다. `FireInDirection`은 전달받은 방향 벡터에 초기 속력을 곱해 속도를 정한다. 이 식에서 속도의 크기가 초기 속력과 같으려면 방향 벡터의 길이가 1이어야 한다.
- 이동 컴포넌트는 속도 방향에 맞춰 회전하고 반발을 허용한다. 반발 계수는 0.3이다. 이어지는 3.4절은 충돌 시 투사체를 제거하는 동작도 추가한다. 반발 설정만으로 최종 예제에서 여러 번 튀는 동작을 보장할 수 없다.

## 원문 관측 — 3.3절의 수명과 충돌 응답

초기 예제에서는 발사한 투사체가 장면에 누적된다. *Limiting the Projectile’s Life Span*에서 생성자는 `InitialLifeSpan`을 3초로 지정한다. 이 수명은 충돌하지 않는 투사체도 제거한다.

*Editing the Projectile’s Collision Settings*에서 개발자는 `Projectile` 오브젝트 채널을 만들고 기본 응답을 Block으로 설정한다. 같은 이름의 프리셋은 정적·동적 액터, 물리 시뮬레이션을 하는 액터, 차량과 파괴 가능한 액터에 대해 Block을, Pawn에 대해 Overlap을 지정한다. *Using the New Collision Channel’s Settings*에서 코드는 구형 충돌 컴포넌트에 이 프로필을 적용한다.

문서가 설명한 Pawn과의 겹침만으로 아래 충돌 함수가 호출되거나 체력이 줄어든다고 판단할 수 없다. 원문 본문은 투사체가 자기 자신과 접촉할 때의 채널 응답도 명시하지 않는다.

## 원문 관측 — 3.4절의 충격량과 소멸

생성자는 충돌 컴포넌트의 `OnComponentHit`에 `OnHit`를 연결한다. 함수가 호출되었을 때 두 효과의 조건은 다르다.

| 함수 안의 처리 | 호출 조건 |
| --- | --- |
| `AddImpulseAtLocation` | 상대 액터가 투사체 자신과 다르고 상대 컴포넌트가 물리 시뮬레이션 중이면, 함수는 투사체의 현재 속도에 100을 곱한 충격량을 충돌점에 가한다. |
| `Destroy()` | 함수는 위 조건문을 빠져나온 뒤 투사체 제거를 요청한다. 조건이 거짓이어도 호출한다. |

비교 대상인 `this`는 투사체다. 이 조건이 사수와의 충돌을 차단한다고 해석할 근거는 없다. 충격량의 배수 100도 체력 피해량을 나타내지 않는다.

## 적용 가설과 검증

검증자는 [투사체](../core/projectile.md)의 발사 방향·초기 속력·충돌 프로필을 고정하고 다음 경우를 분리한다.

| 조건 | 코드에서 도출한 예상 결과 |
| --- | --- |
| 충돌 없이 비행 | 수명 3초가 지난 뒤 투사체가 장면에 계속 누적되지 않는다. |
| 물리 시뮬레이션을 켠 다른 물체와 충돌해 `OnHit` 호출 | 함수는 상대에게 충격량을 적용한 뒤 투사체 제거를 요청한다. |
| 같은 물체의 물리 시뮬레이션을 끈 채 `OnHit` 호출 | 함수는 충격량 적용을 건너뛰고 투사체 제거를 요청한다. |
| Pawn과 겹침 | 검증자는 겹침 통지와 `OnHit` 호출 여부를 각각 기록하고 피해 처리의 연결을 따로 확인한다. |

검증자는 수명 만료와 충돌이 겹칠 때의 처리 순서, [빠른 탄환의 충돌 누락](../core/continuous-collision.md), [풀 재사용](../core/object-pool.md)을 별도 실험으로 다뤄야 한다. 이 튜토리얼의 예제만으로는 그 결과를 확정할 수 없다.
