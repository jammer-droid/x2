# 게임 계층은 entity 종류가 아니라 능력별 모듈로 나눈다

Status: active

게임 계층은 플레이어·NPC·몬스터별 모듈 대신 능력별 모듈(`movement` 한 걸음 판정, `combat` 공격~되살아나기, `behavior` 행동 선택)로 나누고, `Visualizer::step`은 실행 순서만 조율한다. entity 종류별로 나누면 이동 판정과 피해 처리가 세 곳에 중복되기 때문이다. 새 entity 종류나 몬스터 규칙은 기존 능력을 조합해 추가한다.
