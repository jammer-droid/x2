---
name: analyze-game-reference
description: 게임 개발 원문을 관측·해석·재사용 원리로 분석하고 로컬 출처와 연결한다.
---

# analyze-game-reference

명령은 저장소 루트에서 실행한다. 자료 탐색의 시작점은 [라이브러리 안내](../../README.md)다.

## 입력

자료 URL 또는 로컬 자료 ID와 분석할 질문을 받는다.

## 절차

카탈로그에서 자료 ID와 권리를 확인하고 실제 본문의 절·페이지를 읽는다. 코드의 주석과 실제 분기가 다르면 실행 분기를 근거로 설명한다. 관측, 적용 가설, 미검증 항목을 나누고 source_id가 같은 Reference로 연결한다.

## 도구

```sh
uv run --project game-knowledge python game-knowledge/tools/search.py find_references hitstop
```

## 출력

Reference 메타데이터와 한국어 분석 본문을 작성한다. 원문 저장 권한이 불명확하면 원문 전체를 복제하지 않는다.

## 검증

원문의 조건·수치 단위·예외를 대조하고 source.url 및 rights를 카탈로그와 일치시킨다.

## 종료 조건

독립 검토가 끝나면 해당 ID만 review.py record로 기록한다. 검증되지 않은 사실은 한계로 남긴다.
