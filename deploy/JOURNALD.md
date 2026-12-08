# x2 로그 보기 (journald)

process-compose는 systemd 유닛 `x2`가 띄우고, 게임 프로세스는 process-compose가 띄운다. x2 호스트는 hub·gw·node를, x2-gw 호스트는 gw만 띄운다.
프로세스의 출력은 모두 `x2` 유닛 하나의 journald 로그로 모이고, 줄 앞의 `[hub   ]`, `[gw   ]`, `[node-0   ]`로 구분한다.

## 자주 쓰는 명령

```sh
journalctl -u x2 -f                       # 실시간으로 따라 보기 (Ctrl-C로 끝)
journalctl -u x2 -n 100                   # 최근 100줄
journalctl -u x2 --since "-10min"         # 최근 10분
journalctl -u x2 -b                       # 이번 부팅 이후
journalctl -u x2 -f | grep -F '[hub '     # 한 프로세스만: '[gw ', '[node-0 ', '[node-1 '
journalctl -u x2 -n 1000 | grep -E ' (WARN|ERROR) '   # 경고와 에러만
systemctl status x2                       # 서비스 상태와 최근 로그 몇 줄
sudo systemctl restart x2                 # 다시 시작
journalctl --disk-usage                   # 저널 용량
```

- `-p warning`은 journald의 수준으로 거른다. 프로세스 출력은 모두 같은 수준으로 저장되므로, tracing의 `WARN`/`ERROR`는 `grep`으로 거른다.
- 페이저(`less`) 없이 출력하려면 `--no-pager`를 붙인다.
- 프로세스별 상태와 로그를 한 화면에서 보려면 Mac에서 `deploy/attach.sh`로 TUI에 붙는다.

## 이 디렉터리

`~/x2`의 `process-compose*.yaml`과 `x2.service`는 실제로 실행 중인 파일(`/opt/x2`, `/etc/systemd/system`)을 가리키는 링크다.
root 소유라 여기서 고치지 않는다. 레포를 고치고 `release` 브랜치에 push해 다시 배포한다.
