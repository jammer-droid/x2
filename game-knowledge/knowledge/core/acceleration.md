---
{
  "id": "acceleration",
  "type": "Concept",
  "title": "가속과 감속",
  "aliases": [
    "가속과 감속",
    "acceleration",
    "이동 조작감",
    "deceleration"
  ],
  "dimensions": [
    "any"
  ],
  "genres": [
    "action"
  ],
  "goals": [
    "입력 방향과 속도 변화율을 분리해 출발과 정지의 감각을 조절한다."
  ],
  "applicable_when": [
    "출발·정지·방향 전환이 즉각적이어서 캐릭터의 질량이나 정밀 제어가 표현되지 않을 때",
    "반대 입력 제동과 무입력 감속의 체감 차이를 조절할 때"
  ],
  "avoid_when": [
    "고정 칸 이동처럼 즉시 도착·정지가 핵심 계약인 경우",
    "가속 때문에 회피 반응이 늦어지지만 관성 표현이 필요하지 않은 경우"
  ],
  "related": [],
  "parameters": [
    {
      "id": "max-speed",
      "unit": "px/s",
      "description": "최대 이동 속도"
    },
    {
      "id": "acceleration",
      "unit": "px/s²",
      "description": "입력 방향으로 속도가 바뀌는 비율"
    },
    {
      "id": "stop-time",
      "unit": "s",
      "description": "입력 해제 뒤 정지까지 시간"
    }
  ],
  "validation": [
    "같은 위치에서 출발해 입력 해제 후 이동 거리와 반대 입력 후 방향 전환 시간을 기록한다."
  ],
  "evidence": [
    "ex-walking-01",
    "ex-walking-02",
    "ex-walking-03"
  ]
}
---

# 가속과 감속

입력 방향과 속도 변화율을 분리해 출발과 정지의 감각을 조절한다.

## 원문에서 확인한 내용

Watson의 예제 01은 즉시 속도를 지정한다. 02는 가속을 쓰지만 입력을 놓으면 즉시 정지한다. 03은 입력이 없을 때도 감속하며 속도를 줄인다.

## 적용과 해석

가속을 넣었다는 사실만으로 부드러운 정지가 생기지 않는다. 출발, 무입력 정지, 반대 입력 제동을 별도로 비교해야 한다.

## 검증

같은 위치에서 출발해 입력 해제 후 이동 거리와 반대 입력 후 방향 전환 시간을 기록한다.

## 적용 한계

예제 02는 좌우 동시 입력에서 왼쪽 분기가 우선이다. 이 우선순위를 의도 없이 옮기면 입력 장치마다 기대가 달라질 수 있다.

## 적용 사례와 예상 결과

최고 속도가 500 px/s이고 일정 감속을 600 px/s²로 가정하면 정지까지 약 0.83초가 걸린다. 이 계산은 등감속 모델의 근사이며 Phaser DRAG 내부 구현을 그대로 증명하지 않는다. 원본 주석은 DRAG 단위를 px/s로 적는다. 같은 입력을 해제하는 대신 반대 방향을 누르면 1500 가속이 적용되어 정지 시간이 달라질 수 있다.

## 근거

- [Basic walking](../../originals/ex-walking-01/ex-walking-01.js) · [원문](https://gamemechanicexplorer.com/source/ex-walking-01.js)
- [With acceleration](../../originals/ex-walking-02/ex-walking-02.js) · [원문](https://gamemechanicexplorer.com/source/ex-walking-02.js)
- [With drag](../../originals/ex-walking-03/ex-walking-03.js) · [원문](https://gamemechanicexplorer.com/source/ex-walking-03.js)
