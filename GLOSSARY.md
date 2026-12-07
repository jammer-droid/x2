# x2

## Language

**월드 계층**:
구역, 권한, tick 번호, 전달을 맡는 계층. entity에 대해 id, tick 번호, 위치만 알고 나머지 상태는 풀지 않는다.
_Avoid_: 인프라, 엔진, 프레임워크

**게임 계층**:
월드 계층 위에서 entity가 무엇이고 한 sim tick에 무엇을 하는지 정하는 계층.
_Avoid_: 게임 로직(계층을 가리킬 때), 콘텐츠

**게임 상태**:
entity 상태 가운데 월드 계층이 풀지 않고 나르는 부분. 무엇이 들어가는지는 게임 계층이 정한다.
_Avoid_: 게임 메시지, payload, state

**플레이어**:
클라이언트 하나가 조작하는 entity.
_Avoid_: 캐릭터, 유저

**NPC**:
게임이 움직이고 사냥할 수 없는 entity.
_Avoid_: 봇

**몬스터**:
게임이 움직이고 사냥할 수 있는 entity. 사냥터에서 생긴다.
_Avoid_: 몹, 적

**사냥터**:
몬스터가 생기는 맵의 범위. 구역과 상관없이 게임이 정한다.
_Avoid_: 스폰 지역, 구역, 필드

**공격**:
플레이어나 몬스터가 보는 쪽 앞의 닿는 범위를 한 번 치는 일.
_Avoid_: 스킬, 타격

**되살아나기**:
죽은 entity가 despawn 없이 HP를 채워 다시 움직이는 일.
_Avoid_: 리스폰, 부활

**맵**:
월드의 타일마다 무엇이 있는지 적은 것. 게임이 정하고, 타일 한 칸은 서버 좌표 1이다. 맵의 가로세로 칸 수가 월드 끝이다. 접속할 때 받는 맵에는 서버의 걸음 속도와 sim tick도 실려 온다.
_Avoid_: 구역 배치, 지형, 레벨

**타일 종류**:
맵의 타일 한 칸에 있는 것을 가리키는 번호. 풀, 길처럼 무엇인지만 가리키고, 어떤 그림으로 그릴지는 클라이언트가 정한다.
_Avoid_: 타일 id, 스프라이트 번호

**입력**:
클라이언트가 자기 플레이어에 대해 tick 번호를 붙여 보내는 방향 상태. 권한 node가 그 tick 번호의 sim tick에 적용한다.
_Avoid_: 명령, 커맨드, 조작 메시지

**클라이언트 예측**:
클라이언트가 자기 플레이어의 입력 결과를 서버 답보다 먼저 계산해 그리는 일.
_Avoid_: 로컬 시뮬레이션, 선반영

**조정**:
서버 위치와 같은 tick의 예측을 비교해 클라이언트 쪽을 서버에 맞추는 일.
_Avoid_: 보정, reconciliation, 롤백

**구역**:
월드를 나눈 한 조각. node 하나가 맡고, entity의 위치가 어느 구역에 있는지로 권한 node가 정해진다.
_Avoid_: 영역, zone, 셀, 파티션

**구역 번호**:
구역을 가리키는 0부터의 번호. 처음 구역 배치는 설정의 순서이고, 분할과 병합이 만든 구역은 hub가 매긴 다음 번호를 받는다. 한 번 쓴 번호는 다시 쓰지 않는다. node는 맡을 구역을 이 번호로 밝힌다.
_Avoid_: node 번호

**구역 배치**:
hub가 맡는 구역들과 각 구역의 범위. hub가 하나일 때는 빈틈과 겹침 없이 월드 전체를 덮는다. 설정이 처음 것을 정하고, 분할과 병합이 tick 번호 하나에서 바꾼다.
_Avoid_: 구역 설정, 맵, 레이아웃

**halo**:
구역의 사각형을 상하좌우로 같은 폭만큼 넓힌 사각형에서 구역을 뺀 띠. 월드 밖으로는 넓히지 않는다. 폭은 hub 설정이 정한다. node는 구역과 halo 안의 entity만 든다.
_Avoid_: 경계 영역, 버퍼, AOI

**ghost**:
다른 node가 권한 node인 entity를 node가 halo에 든 복제본. node는 ghost를 움직이지 않고 받은 상태로 통째로 덮어쓴다.
_Avoid_: 복제 entity, 프록시, 그림자

**월드 뷰**:
게임 계층이 entity를 움직일 때 읽는, tick이 시작할 때의 entity들. node가 맡은 구역의 entity와 halo의 ghost를 담는다.
_Avoid_: 월드 보기, 이웃 목록, AOI

**entity 메시지**:
한 entity에게 한 번 닿아야 하는 사건을 나르는 것. 받는 entity의 권한 node가 게임 상태에 적용한다.
_Avoid_: 이벤트, RPC, 명령

**소유 node**:
어느 tick 번호부터 구역을 맡는 node. 구역마다 한 시점에 하나다.
_Avoid_: 담당 node, 구역 주인

**node id**:
hub가 붙은 node마다 매기는 번호. 구역과 상관없고, 소유 node가 어느 node인지 가리킬 때 쓴다.
_Avoid_: node 번호, peer

**권한 node**:
entity를 움직이고 그 상태를 보낼 수 있는 유일한 node. 그 tick에 entity 위치를 담은 구역의 소유 node다.
_Avoid_: owner, 주인, master

**이양**:
구역의 소유 node를 정해 둔 tick 번호에서 다른 node로 바꾸는 일. 그 구역의 entity는 멈추지 않는다.
_Avoid_: 마이그레이션, failover, 인계

**분할**:
구역 하나를 범위가 맞닿은 구역 둘로 나누는 일. hub가 그 구역 entity 위치의 중앙값을 지나는 선으로 나누고, 두 조각은 새로 띄운 node 둘이 맡는다. 맡던 node는 넘긴 뒤 끝난다. 그 구역의 entity는 멈추지 않는다.
_Avoid_: 동적 분할, 샤딩, 리밸런싱

**병합**:
한 변을 통째로 맞댄 구역 둘을 구역 하나로 합치는 일. 합친 구역은 새로 띄운 node 하나가 맡고, 맡던 node 둘은 넘긴 뒤 끝난다. 그 구역의 entity는 멈추지 않는다.
_Avoid_: 합병, 통합

**증설**:
도는 프로세스를 내리지 않고 같은 버전 프로세스를 더 붙이는 일. node 교체는 증설한 뒤 옛 node를 빼는 것이다.
_Avoid_: 무중단 배포, 롤링 배포

**spawn**:
entity를 월드에 새로 만드는 일. 클라이언트의 요청이나 게임의 규칙으로 일어나고, 그 위치를 담은 구역의 소유 node가 게임 상태를 만든다.
_Avoid_: 로그인, 생성 요청

**despawn**:
entity를 월드에서 지우는 일. 그 entity를 spawn한 클라이언트가 끊기거나 게임의 규칙으로 일어난다.
_Avoid_: 삭제, 제거, destroy

**entity table**:
hub가 보관하는 entity 상태의 모음. entity마다 최신 상태를 담는다. 권한 node는 담지 않고 그때의 위치로 정한다.
_Avoid_: 표, 상태 표, entity 목록, world state

**sim tick**:
node가 시뮬레이션을 한 걸음 진행하는 주기. 그 끝에 바뀐 상태를 보낸다.
_Avoid_: game tick, frame

**로직 tick**:
클라이언트가 렌더 frame과 따로 sim tick 간격으로 도는 주기. 그때마다 입력을 보내고 내 플레이어의 한 걸음을 예측한다. 번호는 tick 번호이고 서버보다 몇 tick 앞선다.
_Avoid_: 클라이언트 tick, frame

**tick 번호**:
sim tick에 붙는 번호. hub 시각 ÷ sim tick 길이로 세어, node들이 같은 순간을 같은 번호로 부른다.
_Avoid_: frame 번호, sequence

**net tick**:
net이 재전송, heartbeat, timeout을 처리하는 주기. sim tick과 따로 돈다.
_Avoid_: 송신 tick
