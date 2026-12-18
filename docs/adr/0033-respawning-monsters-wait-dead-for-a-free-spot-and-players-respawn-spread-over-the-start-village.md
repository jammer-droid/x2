# 되살아나는 몬스터는 사냥터에 빈자리가 생길 때까지 죽은 채로 기다리고, 플레이어는 시작 마을 안에 흩어져 되살아난다

Status: active

[0032](0032-characters-block-each-other-with-one-step-margin-and-only-separate-when-overlapped.md)에서 빈자리가 없을 때 제자리에 세우면 밀집 구역에서 되살아난 캐릭터가 둘러싸여 겹침이 풀리지 않았다. 이를 막기 위해 몬스터는 되살아날 tick에 사냥터 안 빈자리가 없으면 죽은 채 대기하며 뒤 tick에 다시 찾고, 플레이어는 시작 한 점 대신 시작 마을 안 여러 자리에 흩어져 되살아난다. 빈자리 탐색 반경을 halo 밖으로 넓히거나([0022](0022-node-holds-its-zone-and-halo-and-hub-picks-the-receivers.md)) 죽은 몸이 자리를 계속 점유해 보이지 않는 벽을 만들지 않기 위함이다.

## Consequences

- 플레이어가 사냥터를 가득 채우고 있으면 그 사냥터 몬스터는 자리가 날 때까지 되살아나지 않으며, `respawn_at`은 되살아나는 가장 이른 tick을 뜻한다.
