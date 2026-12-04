# Coding Standards

## 패킷 송신

- 같은 packet을 여러 peer에 보낼 때는 한 번 인코딩해 `Bytes`를 만들고, peer마다 그 `Bytes`를 clone해 보낸다. 인코딩은 peer 수만큼 일을 늘리지만 `Bytes` clone은 참조 카운트만 늘린다. 받은 payload를 그대로 넘길 때는 다시 인코딩하지 않는다.
