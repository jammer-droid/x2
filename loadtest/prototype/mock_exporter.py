#!/usr/bin/env python3
"""PROTOTYPE(X2-175): x2의 hub, gw, node 지표를 흉내 내는 가짜 exporter. 실제 측정값이 아니다.

월드는 1000×1000이고 500×500 구역 넷에서 시작한다. 4분마다 한 번씩 되풀이한다(벽시계 기준, 4분 블록 안의 시각):
  0:20 NPC 800 spawn → 1:00 가장 오래된 구역을 분할 → 1:12 대기 node 보충 → 3:00 그 둘을 병합 → 3:10 대기 node 보충 → 3:40 despawn
분할선은 번갈아 세로와 가로다. 두 번에 한 번은 병합 때 예산을 넘긴 tick, tick 공백, 버려진 Update를 낸다.

지금 hub에 없는 지표 `zone_bound{zone,edge}`(구역의 범위)를 낸다.

실행은 compose.yaml 참고.
"""
import math
import random
import time
from http.server import BaseHTTPRequestHandler, HTTPServer

CYCLE = 240
TICK = 0.05
BUCKETS = [0.00005, 0.0001, 0.0002, 0.0005, 0.001, 0.002, 0.005, 0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0]
EDGES = ["x_min", "x_max", "y_min", "y_max"]


class Hist:
    def __init__(self):
        self.buckets, self.sum, self.count = [0] * len(BUCKETS), 0.0, 0

    def observe(self, v):
        self.sum += v
        self.count += 1
        for i, le in enumerate(BUCKETS):
            self.buckets[i] += v <= le


class Sim:
    def __init__(self):
        self.tick = int(time.time() / TICK)
        self.zones = {}  # 구역 번호 → {rect, node, 지표}
        self.next_zone = 0
        self.standby = ["node-4", "node-5"]
        self.refill_at = None
        self.halves = None  # 분할이 만든 두 구역의 번호. 병합 전까지 든다
        for i, rect in enumerate([(0, 500, 0, 500), (500, 1000, 0, 500), (0, 500, 500, 1000), (500, 1000, 500, 1000)]):
            self.add_zone(rect, f"node-{i}")
        self.cpu = {"hub": 0.0, "gw": 0.0}  # process → CPU 초. node는 살아 있는 동안만 든다
        self.total = 0
        self.received = self.gaps = self.sent = 0
        self.dropped = dict.fromkeys(["unknown_id", "not_authority", "late_or_duplicate", "too_far_ahead", "not_single_field"], 0)

    def add_zone(self, rect, node):
        self.zones[self.next_zone] = {"rect": rect, "node": node, "duration": Hist(), "delay": Hist(), "age": 0, "late": 0.0, "bad": False, "count": 0, "node_entities": 0}
        self.next_zone += 1
        return self.next_zone - 1

    def advance(self):
        for i in range(self.tick, int(time.time() / TICK)):
            self.step(i * TICK)
        self.tick = int(time.time() / TICK)

    def change_layout(self, t):
        cycle, p = int(t // CYCLE), t % CYCLE
        if 60 <= p < 180 and not self.halves and len(self.standby) == 2:
            old = self.zones.pop(min(self.zones))
            x0, x1, y0, y1 = old["rect"]
            if cycle % 2:
                cut = round(y0 + (y1 - y0) * random.uniform(0.42, 0.58))
                rects = [(x0, x1, y0, cut), (x0, x1, cut, y1)]
            else:
                cut = round(x0 + (x1 - x0) * random.uniform(0.42, 0.58))
                rects = [(x0, cut, y0, y1), (cut, x1, y0, y1)]
            self.halves = [self.add_zone(rect, self.standby.pop(0)) for rect in rects]
            self.refill_at = t + 12
        elif not 60 <= p < 180 and self.halves and self.standby:
            a, b = (self.zones.pop(z)["rect"] for z in self.halves)
            merged = self.add_zone((min(a[0], b[0]), max(a[1], b[1]), min(a[2], b[2]), max(a[3], b[3])), self.standby.pop(0))
            self.zones[merged]["bad"] = cycle % 2 == 1
            self.halves = None
            self.refill_at = t + 10
        else:
            return
        self.dropped["late_or_duplicate"] += 2
        if self.zones[max(self.zones)]["bad"]:
            self.gaps += 3

    def step(self, t):
        p = t % CYCLE
        self.total = round(24 + 800 * min(1, max(0, (p - 20) / 2))) if p < 220 else 24
        self.change_layout(t)
        owners = {m["node"] for m in self.zones.values()}
        if self.refill_at and t >= self.refill_at:
            self.standby += [n for n in (f"node-{i}" for i in range(8)) if n not in owners and n not in self.standby][: 2 - len(self.standby)]
            self.refill_at = None
        live = owners | set(self.standby)
        self.cpu = {name: s for name, s in self.cpu.items() if name in live | {"hub", "gw"}}
        for name in live:
            self.cpu[name] = self.cpu.get(name, 0.0) + 0.0002

        # entity는 넓이대로 퍼져 있고 조금씩 옮겨 다닌다
        weight = {z: (m["rect"][1] - m["rect"][0]) * (m["rect"][3] - m["rect"][2]) * (1 + 0.08 * math.sin(p / 15 + z)) for z, m in self.zones.items()}
        left = self.total
        accepted = self.total
        for z, m in sorted(self.zones.items()):
            m["count"] = left if z == max(self.zones) else round(self.total * weight[z] / sum(weight.values()))
            left -= m["count"]
            m["node_entities"] = m["count"] + round(0.1 * m["count"]) + 3
            duration = (0.0008 + m["node_entities"] * 30e-6) * random.gauss(1, 0.08)
            if m["age"] < 2:
                duration += 0.012
            if m["bad"] and m["age"] < 3:
                duration = 0.07
            if m["bad"] and m["age"] < 10:
                accepted = self.total // 2
            m["duration"].observe(duration)
            m["delay"].observe(m["late"] + abs(random.gauss(0, 0.0002)))
            m["late"] = max(0.0, duration - TICK)
            m["age"] += 1
            self.cpu[m["node"]] += duration
        self.received += accepted
        self.sent += self.total
        self.cpu["hub"] += 0.0005 + self.total * 4e-6
        self.cpu["gw"] += 0.0004 + self.total * 3e-6

    def render(self):
        out = []
        for name, key in [("sim_tick_duration_seconds", "duration"), ("sim_tick_start_delay_seconds", "delay")]:
            out.append(f"# TYPE {name} histogram")
            for z, m in self.zones.items():
                labels = f'zone="{z}",process="{m["node"]}"'
                h = m[key]
                out += [f'{name}_bucket{{{labels},le="{le}"}} {n}' for le, n in zip(BUCKETS, h.buckets)]
                out += [f'{name}_bucket{{{labels},le="+Inf"}} {h.count}', f"{name}_sum{{{labels}}} {h.sum}", f"{name}_count{{{labels}}} {h.count}"]
        out.append("# TYPE node_entities gauge")
        out += [f'node_entities{{zone="{z}",process="{m["node"]}"}} {m["node_entities"]}' for z, m in self.zones.items()]
        out.append("# TYPE zone_entities gauge")
        out += [f'zone_entities{{zone="{z}",process="{m["node"]}"}} {m["count"]}' for z, m in self.zones.items()]
        out.append("# TYPE zone_bound gauge")
        out += [f'zone_bound{{zone="{z}",edge="{edge}",process="hub"}} {v}' for z, m in self.zones.items() for edge, v in zip(EDGES, m["rect"])]
        out.append("# TYPE process_cpu_seconds_total counter")
        out += [f'process_cpu_seconds_total{{process="{name}"}} {s}' for name, s in self.cpu.items()]
        out.append("# TYPE process_resident_memory_bytes gauge")
        for name in self.cpu:
            rss = {"hub": 9e6, "gw": 5e6}.get(name, 2.6e6) + self.total * 2000 * (name != "gw")
            out.append(f'process_resident_memory_bytes{{process="{name}"}} {rss}')
        out += [
            "# TYPE entities gauge",
            f'entities{{process="hub"}} {self.total}',
            "# TYPE updates_received_total counter",
            f'updates_received_total{{process="hub"}} {self.received}',
            "# TYPE update_tick_gaps_total counter",
            f'update_tick_gaps_total{{process="hub"}} {self.gaps}',
            "# TYPE updates_dropped_total counter",
            *[f'updates_dropped_total{{process="hub",reason="{r}"}} {n}' for r, n in self.dropped.items()],
            "# TYPE clients gauge",
            'clients{process="gw"} 1',
            "# TYPE datagrams_sent_total counter",
            f'datagrams_sent_total{{process="gw",link="client"}} {self.sent}',
            f'datagrams_sent_total{{process="gw",link="hub"}} {self.tick}',
            "# TYPE datagrams_received_total counter",
            f'datagrams_received_total{{process="gw",link="client"}} {self.tick}',
            f'datagrams_received_total{{process="gw",link="hub"}} {self.sent}',
        ]
        return "\n".join(out) + "\n"


sim = Sim()


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        sim.advance()
        body = sim.render().encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/plain; version=0.0.4")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


HTTPServer(("0.0.0.0", 9100), Handler).serve_forever()
