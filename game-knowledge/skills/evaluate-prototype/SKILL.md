---
name: evaluate-prototype
description: 게임 프로토타입의 동일 입력 실행 증거를 기준 버전과 비교하고 실험 결정을 기록한다.
---

# evaluate-prototype

명령은 저장소 루트에서 실행한다. 자료 탐색의 시작점은 [라이브러리 안내](../../README.md)다.

## 입력

기준·후보 명세, 입력 기록, 로그·캡처와 사람이 평가할 질문을 받는다.

## 절차

고정한 조건과 실제 변경을 확인하고 동일 시나리오의 사건 순서·수치 결과를 비교한다. 플레이 감각의 판단과 결정적 자동 검증을 분리한다. 누락된 실행 증거는 관측으로 채우지 않는다.

## 도구

```sh
uv run --project game-knowledge python game-knowledge/tools/library.py validate
```

## 출력

Experiment에 fixed_conditions, candidate, baseline, result의 관측·파일 경로, decision과 남은 질문을 기록한다.

## 검증

이미 실행한 로그의 범위와 재현되지 않은 조건을 구분한다. 자동 기준을 낮춰 후보를 통과시키지 않는다.

## 종료 조건

기준 충족과 사람의 채택 판단이 확보되면 accepted/rejected를 기록한다. 증거가 부족하면 deferred와 구체적인 추가 검증을 남긴다.
