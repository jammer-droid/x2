---
{
  "id": "particle-burst",
  "type": "Concept",
  "title": "한 번에 터지는 2D 파티클",
  "aliases": [
    "파티클 버스트",
    "particle burst",
    "GPUParticles2D",
    "폭발 이펙트"
  ],
  "dimensions": [
    "2d"
  ],
  "genres": [
    "action"
  ],
  "goals": [
    "타격 순간의 입자 발생과 소멸을 조절한다."
  ],
  "applicable_when": [
    "타격·착지 순간에 입자가 동시에 퍼지는 효과가 필요한 경우",
    "지속 방출과 단발 방출을 구분해야 하는 경우"
  ],
  "avoid_when": [
    "파티클의 위치를 게임 피해 판정의 원본으로 사용하려는 경우",
    "입자 수와 밝기 증가가 접촉 지점을 가리는 경우"
  ],
  "related": [
    {
      "type": "validated_by",
      "target": "accessibility"
    },
    {
      "type": "enhances",
      "target": "impact-layers"
    }
  ],
  "parameters": [
    {
      "id": "lifetime",
      "unit": "s",
      "description": "개별 입자가 살아 있는 시간."
    },
    {
      "id": "explosiveness",
      "unit": "ratio 0..1",
      "description": "0은 균등 간격 발생, 1은 동시 발생."
    },
    {
      "id": "speed-scale",
      "unit": "multiplier",
      "description": "시스템 진행 속도를 조절한다."
    },
    {
      "id": "fixed-fps",
      "unit": "Hz",
      "description": "고정 갱신 빈도. 0은 렌더 프레임마다 시뮬레이션한다."
    }
  ],
  "validation": [
    "한 번 발동한 뒤 마지막 입자가 사라지고 자동 재방출되지 않는지 확인한다.",
    "동일한 Lifetime과 입자 수에서 Explosiveness 0과 1의 발생 시점을 비교한다."
  ],
  "evidence": [
    "godot-2d-particle-systems"
  ]
}
---

# 한 번에 터지는 2D 파티클

입자 발생 시점, 입자 수명, 시스템 진행 속도를 각각 조절해 단발 타격 효과를 만든다.

## 원문에서 확인한 동작

「Time parameters」에서 Lifetime은 입자가 살아 있는 초 단위 시간이다. One Shot은 시스템의 입자들을 한 차례 방출한 뒤 다시 반복하지 않게 한다. One Shot과 동시 발생은 별개다. Explosiveness가 0이면 입자들이 규칙적인 간격으로 발생하며 1이면 함께 발생한다. 원문은 수명 1초와 입자 10개에서 균등 방출 간격이 0.1초인 사례로 차이를 설명한다.

Preprocess는 처음 화면에 그리기 전에 지정한 시간만큼 시스템을 진행시킨다. 안개나 횃불처럼 장면 시작부터 이미 존재한 느낌이 필요한 경우에 쓰는 기능이다. Speed Scale은 파티클 시스템의 진행 속도를 바꾼다.

「Fixed FPS」는 낮은 갱신 빈도를 선택한다고 시스템 시간이 느려지는 것은 아니라고 설명한다. 0이면 렌더 프레임마다 시뮬레이션해 부드러움을 높일 수 있지만 복잡한 효과의 GPU 요구량도 늘 수 있다. 「Interpolate」는 고정 갱신 사이 입자의 위치만 보간한다. 크기·색 곡선은 보간 대상이 아니며 Fixed FPS가 0이면 이 설정의 효과가 없다. 이 보간은 노드의 physics interpolation과 구별해야 한다. 해당 원문은 GPUParticles2D가 physics interpolation을 지원하지 않는다고 명시한다. 노드의 Physics Interpolation Mode를 끄거나 이를 지원하는 CPUParticles2D로 바꾸는 우회 방법을 제시한다. 엔진 버전이 바뀌면 이 제한을 다시 확인한다.

## 타격 효과에 적용하는 가설

한 타격에서 One Shot과 Explosiveness 1을 조합하면 반복 없는 동시 발생을 만들 수 있다. 타격 지점에 이미 입자가 퍼져 있는 상태로 시작할 의도가 없다면 Preprocess를 0으로 두는 실험부터 시작한다. 이는 원문의 속성 의미를 조합한 제작 제안이다.

검증자는 입자 수와 수명을 고정한 채 발생 분포만 바꾼다. 동시 발생은 접촉 순간을 강조하고 분산 발생은 뒤따르는 잔상을 만들 수 있다는 가설을 같은 타격 녹화로 비교한다. 개별 입자가 살아 있는 시간과 전체 효과가 마지막 입자까지 끝나는 시간을 따로 기록한다.

## 예상 검증 결과와 한계

One Shot만 켰을 때 입자가 시간에 걸쳐 발생할 수 있다. Explosiveness까지 1로 설정한 경우에는 첫 발생 시점이 모여야 한다. 낮은 Fixed FPS에서 위치 보간을 켜도 색 변화가 계단처럼 보인다면 원문의 보간 범위와 일치한다. 시각 파티클의 GPU 갱신을 결정적 게임 판정으로 간주하지 않는다. 화면 밝기와 점멸, 화면을 가리는 면적은 별도 접근성 검증이 필요하다.

## 근거

- [2D particle systems — Time parameters의 Lifetime, One Shot, Preprocess, Speed Scale, Explosiveness, Fixed FPS, Interpolate](../../originals/godot-2d-particle-systems/godot-2d-particle-systems.html)
