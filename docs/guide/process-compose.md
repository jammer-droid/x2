# process-compose

## 실행 명령어

```bash
# 실행 - TUI 함께 열림(TUI 빠져나오기는 F10)
process-compose up

# 실행 - TUI 없이(콘솔에 바로 출력)
process-compose up -t=false

# 실행 상태 확인
process-compose process list -o wide

# 실행 중인 process-compose에 TUI로 붙기
process-compose attach

# 프로세스 하나만 멈추기 & 실행하기
process-compose process stop node-1
process-compose process start node-1

# 종료
process-compose down
```
