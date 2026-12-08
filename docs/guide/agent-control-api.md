# agent control API

클라이언트가 `127.0.0.1`에 여는 HTTP 입구다. 에이전트가 `curl`로 로그인 화면과 컨트롤 패널, 키 입력을 대신하고, 화면과 상태를 읽는다.

- Editor의 Play 모드에서는 `X2Client`의 `controlPort`(기본 9010)에 연다. Play 모드를 끄면 닫힌다.
- 빌드한 클라이언트는 실행 인자 `-control <포트>`를 받았을 때만 그 포트에 연다.
- 구현: `client/x2-visualizer/Assets/Scripts/X2Client.Control.cs`

## 요청

```bash
# 클라이언트를 띄운다: Play 모드, 또는 빌드한 클라이언트(빌드 명령은 README)
unity command editor.playmode start
client/x2-visualizer/Build/x2.app/Contents/MacOS/x2-visualizer -control 9011

# 로그인 화면의 [접속]. gw는 IP:포트다
curl -d '' '127.0.0.1:9010/login?gw=127.0.0.1:9003'

# 조작
curl -d '' '127.0.0.1:9010/move?dir=right&ms=1000'   # 방향 키를 ms 동안 누른다. dir: up, down, left, right
curl -d '' '127.0.0.1:9010/attack'                    # Space. attacked 또는 ignored(공격 중이거나 죽어 있을 때)

# 운영
curl -d '' '127.0.0.1:9010/map?on=1'                  # 전체 맵 화면을 켠다(M 키). on=0은 끈다
curl -d '' '127.0.0.1:9010/spawn?n=5&x=520&y=520'     # (x, y) 둘레에 NPC n개를 spawn한다
curl -d '' '127.0.0.1:9010/split?zone=0'              # 구역 분할
curl -d '' '127.0.0.1:9010/merge?a=0&b=1'             # 구역 병합

# 읽기
curl '127.0.0.1:9010/state'
curl '127.0.0.1:9010/zones'
curl '127.0.0.1:9010/frame'
curl '127.0.0.1:9010/screenshot' -o shot.png          # Game 뷰
```

## 응답

`/state`: 받은 entity마다 화면에 그리는 위치와 HP. `kind`는 `Player`, `Npc`, `Monster`이고 `exp`는 내 플레이어에만 있다. 로그인해 내 플레이어가 spawn되기 전에는 `mine`이 `null`이다. `/move`도 ms가 지난 뒤 같은 내용으로 응답한다.

```json
{"mine":104,"entities":[{"id":104,"kind":"Player","x":499.96,"y":495,"hp":30,"exp":0},{"id":44,"kind":"Monster","x":488.1,"y":531.95,"hp":10}]}
```

`/zones`: 컨트롤 패널의 글 그대로다.

```json
{"standby":"대기 node: 2","zones":["구역 0 · node 0 · entity 23"]}
```

`/frame`: 최근 120 frame의 시간이다.

```json
{"frames":120,"avg_ms":2.13,"max_ms":20.26}
```

## 알아 둘 것

- 주소는 `127.0.0.1`로 적는다. `localhost`로 보내면 400(Invalid host)이다.
- POST는 `-d ''`로 보낸다. 본문 길이가 없으면 411로 거절된다.
- `/login`은 주소를 읽지 못하면 400, 이미 접속했으면 409다. 주소가 틀려 gw에 닿지 않으면 로딩 화면에 머문다.
- `/split`, `/merge`의 `ok`는 요청을 보냈다는 뜻이다. 결과는 `/zones`로 확인한다. 요청은 운영자 입구(`operatorHost:operatorPort`)로 가고 로그인한 주소를 따르지 않는다.
- `/zones`의 구역 줄은 전체 맵을 켠 동안만 바뀐다. `/map?on=1`을 먼저 보낸다.
- `/map`, `/spawn`은 맵을 받기 전이면 503, `/spawn`은 내 플레이어가 spawn되기 전이면 409다.
- `/move`가 겹치면 마지막 요청의 방향을 따르고, 실제 키가 눌려 있으면 키를 따른다.
- 파라미터가 빠지거나 틀리면 응답이 오지 않는다.
