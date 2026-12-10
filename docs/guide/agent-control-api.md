# agent control API

클라이언트가 `127.0.0.1`에 여는 HTTP 입구다. 에이전트가 `curl`로 로그인 화면과 컨트롤 패널, 키 입력을 대신하고, 화면과 상태를 읽는다.

- Editor의 Play 모드에서는 `X2Client`의 `controlPort`(기본 9010)에 연다. Play 모드를 끄면 닫힌다.
- 빌드한 클라이언트는 실행 인자 `-control <포트>`를 받았을 때만 그 포트에 연다.
- 봇을 쓰려면 저장소에서 `cargo build --release -p x2-game --bin bots`로 호스트 실행 파일을 만든다. Editor는 `target/release/bots`를 쓰고, 빌드에는 `-bots <실행 파일 경로>`를 준다. `-bots-log <파일 경로>`를 주면 발생기의 표준 출력과 오류를 그 파일 끝에 덧붙인다. Unity는 첫 봇 요청이 0개여도 발생기를 띄워 `bots_ready`를 관측할 수 있게 하고, 종료할 때 stdin을 닫는다.
- 구현: `client/x2-visualizer/Assets/Scripts/X2Client.Control.cs`

## 요청

```bash
# 클라이언트를 띄운다: Play 모드, 또는 빌드한 클라이언트(빌드는 client-build.md)
unity command editor.playmode start
client/x2-visualizer/Build/x2.app/Contents/MacOS/x2-visualizer -control 9010

# 로그인 화면의 [접속]. gw는 IP:포트다
curl -d '' '127.0.0.1:9010/login?gw=127.0.0.1:9003&nickname=Spring&sprite=0'

# 조작
curl -d '' '127.0.0.1:9010/move?dir=right&ms=1000'   # 방향 키를 ms 동안 누른다. dir: up, down, left, right
curl -d '' '127.0.0.1:9010/attack'                    # Space. attacked 또는 ignored(공격 중이거나 죽어 있을 때)

# 운영
curl -d '' '127.0.0.1:9010/map?on=1'                  # 월드 전체 보기. on=0은 맵 화면을 닫는다(M 키)
curl -d '' '127.0.0.1:9010/map?on=1&zoom=grounds'     # 사냥터 8곳을 확대한다. 맵 왼쪽 아래 버튼이나 Z 키로 두 보기를 전환한다
curl -d '' '127.0.0.1:9010/spawn?x=520&y=520&n=5'     # 측정 패널의 [선택한 위치에 spawn]. 반경 40 안에 집 둘레 NPC를 spawn한다
curl -d '' '127.0.0.1:9010/spawn?n=20'                 # [균등]. 월드 전체의 걸을 수 있는 자리에 NPC를 추가한다
curl -d '' '127.0.0.1:9010/bots?total=20'               # [균등 봇]. 새 봇을 월드 전체에 놓는다
curl -d '' '127.0.0.1:9010/bots?total=25&x=520&y=520'   # [선택한 위치에 봇]. 새 봇 5개를 반경 40 안에 놓는다
curl -d '' '127.0.0.1:9010/bots?total=0'                # 봇 연결을 모두 닫는다
curl -d '' '127.0.0.1:9010/split?zone=0'              # 구역 분할
curl -d '' '127.0.0.1:9010/merge?a=0&b=1'             # 구역 병합

# 읽기
curl '127.0.0.1:9010/state'
curl '127.0.0.1:9010/zones'
curl '127.0.0.1:9010/frame'
curl '127.0.0.1:9010/screenshot' -o shot.png          # Game 뷰
```

## 응답

`/state`: 받은 entity마다 화면에 그리는 위치와 HP, `nickname`과 `sprite`(캐릭터 스프라이트 번호)를 담는다. `rejected`는 마지막 spawn 거절 이유(`Empty`, `TooLong`, `Duplicate`)이고 아직 없으면 `null`이다. `kind`는 `Player`, `Npc`(집 둘레), `Patrol`(순회), `Monster`, `Item`, `Projectile`이고 `exp`는 내 플레이어에만 있다. `Projectile`은 원거리 몬스터가 쏜 투사체다. `Item`은 처치한 몬스터 자리에 떨어지는 회복약이다. 살아 있는 플레이어가 0.5칸 안에 닿으면 HP를 10 회복하고(최대 30), 아무도 줍지 않으면 600 tick 뒤 사라진다. 로그인해 내 플레이어가 spawn되기 전에는 `mine`이 `null`이다. `/move`도 ms가 지난 뒤 같은 내용으로 응답한다.

```json
{"mine":104,"rejected":null,"entities":[{"id":104,"kind":"Player","nickname":"Spring","sprite":0,"x":499.96,"y":495,"hp":30,"exp":0},{"id":44,"kind":"Monster","nickname":"","sprite":0,"x":488.1,"y":531.95,"hp":10}]}
```

`/zones`: 오른쪽 위 구역 패널의 글 그대로다.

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
- `/login`은 접속을 시작하면 바로 200이다. 닉네임은 앞뒤 공백을 빼고 1~12자이며, 한글 등은 URL 인코딩한다. `sprite`의 기본은 0이다. spawn 요청을 보내고 답을 기다리는 동안에는 409 `접속 중`이다. 거절되면 로그인 화면에 머물며, 새 닉네임과 스프라이트로 다시 요청하면 같은 연결과 맵을 써서 200을 돌려준다. 주소나 번호를 읽지 못하면 400, 내 플레이어가 받아들여진 뒤에는 409 `이미 접속함`이다.
- `/split`, `/merge`의 `ok`는 요청을 보냈다는 뜻이다. 결과는 `/zones`로 확인한다. 요청은 관리자용 경로(`operatorHost:operatorPort`)로 가고 로그인한 주소를 따르지 않는다.
- 구역 줄은 맵 화면을 켠 동안만 바뀐다. 두 보기 모두 최근 2초 안에 공격이나 피해가 있었던 사냥터를 빨갛게 표시한다. 전체 보기의 점선은 사냥터 확대 범위(280~710)다.
- `/map`, `/spawn`, `/bots`는 맵을 받기 전이면 503이다. `/spawn`, `/bots`는 내 플레이어가 spawn되기 전이면 409다.
- 내 플레이어가 spawn된 뒤 gw와 끊기면 마지막 화면은 그대로 남고, `/spawn`과 `/attack`은 409 `gw 연결 끊김`으로 답한다.
- 봇 발생기 실행 파일이 없으면 `/bots`는 500과 오류 메시지를 돌려준다. 실행기는 이 요청을 재시도하지 않는다.
- `/spawn`의 `n`은 패널처럼 1~9999다. `/spawn`, `/bots`는 개수가 범위를 벗어나거나 `x`, `y` 중 하나만 주거나 좌표가 월드 밖이면 400이다.
- 패널의 개수는 **추가할 수**이고 `/bots`의 `total`은 **요청할 총수**(0~1023)다. 줄일 때는 남은 봇을 옮기지 않는다. `ok`는 목표를 발생기에 넘겼다는 뜻이지 접속 완료가 아니다.
- `/move`가 겹치면 마지막 요청의 방향을 따르고, 실제 키가 눌려 있으면 키를 따른다.
- `/move`, `/split`, `/merge`는 파라미터가 빠지거나 틀리면 응답이 오지 않는다.
