---
name: define-art-direction
description: 게임 규칙과 구분되는 2D·3D·픽셀 스타일·카메라·동작 표현을 정하고 사용 가능한 자료를 고른다.
---

# define-art-direction

명령은 저장소 루트에서 실행한다. 자료 탐색의 시작점은 [라이브러리 안내](../../README.md)다.

## 입력

메커닉 명세와 화면의 목적, 정해진 표현 제약을 받는다.

## 절차

표현 차원·아트 스타일·카메라·동작 표현을 독립적으로 정한다. 미정 차원은 undecided로 보존하고 후보를 제시한다. 카탈로그 에셋은 실제 다운로드 여부와 라이선스 범위를 확인한다.

## 도구

```sh
uv run --project game-knowledge python game-knowledge/tools/search.py search "상업 사용 가능 에셋" --commercial
```

## 출력

visual과 generation_inputs를 작성하고 분석만 가능한 이미지·글은 교육 근거에만 연결한다.

## 검증

상업 프로젝트는 generation_input과 commercial_use가 모두 allowed인지 검사한다. 실제 화면 크기·실루엣·접지·위험 표시의 읽힘을 검증할 기준을 만든다.

## 종료 조건

사용 권한과 관측 기준이 명시되면 종료한다. 파일이 없는 에셋은 확보됐다고 보고하지 않는다.
