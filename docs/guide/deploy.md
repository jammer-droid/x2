# 운영 배포

## 호스트

- 호스트 목록은 `deploy/hosts/<Tailscale 이름>/` 디렉터리들이다. 디렉터리마다 그 호스트의 `process-compose.yaml`과 프로세스 설정 TOML이 있다. x2는 hub·gw·node를, x2-gw는 gw만 실행한다.
- 호스트마다 systemd 유닛 `x2`(`deploy/systemd/x2.service`)가 process-compose를 헤드리스로 실행한다.

## 배포

`release` 브랜치에 push하면 GitHub Actions(`.github/workflows/deploy.yml`)가 aarch64와 x86_64로 빌드하고, tailnet을 거쳐 `deploy/ship.sh`로 모든 호스트에 배포한다. Actions 탭에서 수동 실행(`workflow_dispatch`)도 된다.

`ship.sh`는 호스트마다 바이너리·설정·맵·Alloy 설정을 설치하고 `x2`·`alloy` 서비스를 재시작한다. 호스트에 필요한 토큰과 Alloy 설치는 `ship.sh` 머리 주석에 있다.

Mac에서 직접 배포할 때는 CI가 빌드한 바이너리를 받아 `ship.sh`를 실행한다. 아티팩트는 하루만 보관된다.

```sh
gh run download -n linux-aarch64 -D target/linux-aarch64
gh run download -n linux-x86_64 -D target/linux-x86_64
deploy/ship.sh
```

## 배포 뒤 확인

```sh
deploy/attach.sh   # ssh 터널로 x2의 process-compose TUI에 붙는다. 전제는 스크립트 머리 주석
```

- 호스트의 서비스 로그: 호스트의 `~/x2/JOURNALD.md`([deploy/JOURNALD.md](../../deploy/JOURNALD.md)). 배포할 때 복사된다.
- Grafana Cloud의 로그와 지표: [모니터링](monitoring.md)
