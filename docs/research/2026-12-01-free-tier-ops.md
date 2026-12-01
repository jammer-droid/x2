# 무료 요금제 기반 운영 구조 조사 (2026-12-01)

x2의 CI/CD, 로컬·서버 프로세스 관리, 모니터링, 스케일 아웃 검증에 쓸 수 있는 무료 요금제 서비스와 도구를 1차 출처(공식 문서, 가격표, 저장소)로 조사했다. 무료 한도는 자주 바뀌므로 각 수치에 출처와 날짜를 붙였다. 확인하지 못한 것은 `UNVERIFIED`로 표시했다.

## 요약

| 영역 | 고를 것 | 이유 | 버린 것 |
|---|---|---|---|
| CI 빌드 | GitHub Actions `ubuntu-24.04-arm` | private 저장소 Free 플랜에서 사용 가능(2026-01-29 changelog), 월 $12 ≈ arm64 2,400분 | x2 VM 자체 러너(PR 보안, hub·node와 CPU 경쟁), Blacksmith·WarpBuild(조직 계정 전용) |
| CI → 서버 | Tailscale GitHub Action v4, 배포 job에만 | Free 플랜 ephemeral 1,000분/월 | |
| 로컬 실행 | process-compose | `replicas`, 의존성·`ready_log_line`, 재시작, TUI, 단일 바이너리 | overmind(tmux, 준비 확인 없음), Tilt(k8s 중심) |
| 서버 실행 (여러 호스트) | Nomad `raw_exec`/`exec` | `count`, rolling `update`, 내장 service discovery로 hub 주소 전달, 바이너리 그대로 | k3s(server 약 1.6 GB, 이미지·registry 필요), OKE(A1 한도를 같이 씀), Kamal(HTTP 프록시만) |
| 모니터링 | Grafana Cloud Free + VM마다 Alloy | 지표 1만 series, 로그 50 GB/월, 14일 보존, journald·프로세스별 CPU/메모리 | OCI Monitoring(인스턴스 단위만), 자체 호스팅(같은 VM과 함께 죽음) |
| 생존 신호 | Healthchecks.io Free | UDP 서비스는 HTTP 확인 불가, 바깥으로 보내는 heartbeat 20개 | |
| 공개 UDP 입구 | OCI Network Load Balancer (Always Free 1개) | UDP, UDP health check, 원래 client IP 전달, private subnet backend | Cloudflare(무료로 raw UDP 불가: Tunnel 공개 호스트는 UDP 없음, Spectrum UDP는 Enterprise), Tailscale Funnel(TCP만) |
| 추가 호스트 | OCI E2.1.Micro ×2 (x86, 1/8 OCPU, 1 GB) | 남은 유일한 무료 VM | A1 추가(PAYG $0 구간의 99%를 이미 사용) |

## OCI A1 무료 한도

- Always Free 페이지(2026-06-12)는 1,500 OCPU시간 / 9,000 GB시간이라고 적지만 "For Always Free tenancies" 조건이 붙는다.
- PAYG 청구 단가(가격표 API B93297, B93298)는 0–3,000 OCPU시간, 0–18,000 GB시간이 $0이다. x2 테넌시는 PAYG다.
- `app` + `x2`(각 2 OCPU / 12 GB)는 31일 달에 2,976 OCPU시간, 17,856 GB시간으로 $0 구간 안이다. A1을 더 늘릴 여유는 없다.
- 11월 A1 사용 1,338 OCPU시간, 비용 0. 예산 `monthly-1usd`가 실제 지출 0.01%에서 알린다.

아래는 영역별 상세 보고서다.

## CI/CD

Researched 2026-12-01. "fetched 2026-12-01" = the page shows no date of its own; the limit is as of the fetch. Changelog dates are the posts' own dates.
Checked against: arm64, UDP, private repo, VMs of at most 2 OCPU / 12 GB, $0 budget, N copies of gw/node.

### Summary

| Option | Free-tier limit that matters | Fits x2? | Caveat |
|---|---|---|---|
| GitHub-hosted `ubuntu-24.04-arm` (private repo, Free plan) | $12/month included compute; arm64 costs $0.005/min, so **about 2,400 arm64 min/month**. 2 vCPU / 8 GB. | **Yes**. The planned X2-15 runner works. | Without a payment method, Actions is blocked once the $12 is used up. Artifacts share 500 MB with Packages. |
| Self-hosted runner on OCI A1 VM | Free ($0 GitHub charge today) | Partly | The announced $0.002/min fee is postponed, not cancelled. A compiling job takes CPU from hub/node on a 2-OCPU VM. Security risk if untrusted code runs. |
| Ubicloud | $2.5/month credit = 1,250 min/month; arm64 2 vCPU at $0.00125/min | Maybe | Needs a credit card on file. Runners are in Germany. Personal-account support UNVERIFIED. |
| Blacksmith | 3,000 free min/month; ARM $0.0025/min | **No** | GitHub organizations only, so it can't be used with a personal account. |
| WarpBuild | Free amount not stated (UNVERIFIED); arm64 $0.003/min | **No** | GitHub organizations only. |
| Depot | No free plan ($20/month Developer, 7-day trial) | No | Paid. |
| Namespace | $0 "Developer" plan is pay-as-you-go plus a 30-day trial | No | No recurring free minutes. |
| BuildJet | One-time $5 credit; arm64 $0.004/min | No | Not recurring. |
| GHCR (private images) | Container storage and bandwidth "currently free" | Yes | GitHub will give at least 1 month's notice before charging. Multi-arch images work. |
| GitHub Releases assets | No limit on total size or bandwidth; each file < 2 GiB | **Yes** | A good fit for plain binaries. |
| Actions artifacts | 500 MB storage, shared with Packages | Partly | Use short `retention-days`. |
| OCIR (OCI Registry) | No registry fee; storage billed at the Object Storage rate. PAYG Always Free Object Storage = 10 GB Standard. | Probably | That OCIR storage counts against the Always Free Object Storage is UNVERIFIED. |
| Docker Hub Personal | 1 private repo; 200 pulls per 6 h when authenticated | Weak | One private repo is not enough for 3 images unless you use tags. |
| Cloudflare R2 | 10 GB-month, 1M Class A ops, 10M Class B ops/month, egress free | Yes, for binaries | You must sign up for an R2 subscription (checkout flow). |
| Tailscale Personal + `tailscale/github-action@v4` | 6 users, 50 tagged resources, **1,000 ephemeral min/month** | **Yes** | Each CI run uses ephemeral minutes. Limits are "currently not enforced". |
| Deploy: push over Tailscale SSH (matrix per host) | Free plan: 20 concurrent jobs, matrix up to 256 | Yes | Each host or instance must be listed in CI. |
| Deploy: pull (systemd timer / podman auto-update) | $0 | Yes | Each host needs registry or release credentials. Rollout is not coordinated across hosts. |
| Nomad / k3s | $0 software; arm64 builds exist | Possible, heavy | k3s server needs at least 2 cores / 2 GB, a large share of a 2-OCPU VM. Nomad uses the BSL license. |

---

### 1. GitHub Actions, private repo, Free plan
- New model: each plan gets **included compute usage as a dollar amount**, not a number of minutes. GitHub Free = **$12 USD/month**. Artifact storage = **500 MB**, shared with GitHub Packages. Cache = **10 GB per repo**, a separate allowance. Self-hosted runners and public repos do not draw from the $12. [GitHub Actions billing](https://docs.github.com/en/billing/concepts/product-billing/github-actions) (fetched 2026-12-01)
- Per-minute rates (these replace the old per-OS multipliers):
  - Linux 1-core x64 (`ubuntu-slim`): $0.002
  - Linux 2-core x64: $0.006
  - **Linux 2-core arm64: $0.005**
  - Windows x64 or arm64: $0.010
  - macOS: $0.062
  - Partial minutes round up to a whole minute per job.
  - So $12 buys about **2,000 x64 min** or about **2,400 arm64 min** per month. [Actions runner pricing](https://docs.github.com/en/billing/reference/actions-runner-pricing) (fetched 2026-12-01)
- Without a valid payment method, **usage is blocked** once the included amount is used. Email alerts go out at 90% and 100%. [GitHub Actions billing](https://docs.github.com/en/billing/concepts/product-billing/github-actions)
- **arm64 standard runners in private repos:**
  - Linux and Windows arm64 standard runners became available in private repos on **2026-01-29**.
  - Private repos get **2 vCPU**; public repos get 4.
  - Labels: `ubuntu-24.04-arm`, `ubuntu-22.04-arm`, `windows-11-arm`.
  - They count toward the plan's free usage, and GitHub calls them "suitable for production CI".
  - Source: [Changelog 2026-01-29](https://github.blog/changelog/2026-01-29-arm64-standard-runners-are-now-available-in-private-repositories/)
- Current runner reference for private repos:
  - Linux arm64 is 2 CPU / 8 GB RAM / 14 GB SSD.
  - Labels: `ubuntu-24.04-arm`, `ubuntu-22.04-arm`, `ubuntu-26.04-arm`.
  - Source: [GitHub-hosted runners reference](https://docs.github.com/en/actions/reference/runners/github-hosted-runners) (fetched 2026-12-01)
- Timeline: hosted arm64 went GA for Team/Enterprise larger runners on 2024-09-03 ([changelog](https://github.blog/changelog/2024-09-03-github-actions-arm64-linux-and-windows-runners-are-now-generally-available/)), and for public repos only on 2025-08-07 ([changelog](https://github.blog/changelog/2025-08-07-arm64-hosted-runners-for-public-repositories-are-now-generally-available/)).
- Limits:
  - Free plan: **20 concurrent jobs**.
  - Matrix: up to **256 jobs per workflow run**.
  - Hosted job timeout: 6 h.
  - Source: [Actions limits](https://docs.github.com/en/actions/reference/limits) (fetched 2026-12-01)
- **X2-15 verdict:** `ubuntu-24.04-arm` plus `tailscale/github-action` is valid on Free with a private repo. Native aarch64 removes the colima/docker cross-build step. Budget rough math: a 10-minute cold Rust release build plus deploy uses about 0.5% of the monthly allowance per run. With the cache (10 GB per repo, free) about 200+ runs/month fit. [INFERENCE from rates above]

### 2. Self-hosted runner on an OCI A1 VM
- Self-hosted runners "are free to use with GitHub Actions". [Self-hosted runners](https://docs.github.com/en/actions/concepts/runners/self-hosted-runners) (fetched 2026-12-01)
- Fee status:
  - On 2025-12-16 GitHub announced a **$0.002/min platform charge for self-hosted runners** in private repos, starting 2026-03-01.
  - An update dated 2025-12-17 says: "We're **postponing** the announced billing change for self-hosted GitHub Actions to take time to re-evaluate our approach".
  - The current billing docs list self-hosted runners as free and not drawing from the included usage.
  - Risk: the fee is postponed, not cancelled.
  - Sources: [Changelog 2025-12-16 (updated 2025-12-17)](https://github.blog/changelog/2025-12-16-coming-soon-simpler-pricing-and-a-better-experience-for-github-actions/), [billing doc](https://docs.github.com/en/billing/concepts/product-billing/github-actions)
- Support and networking:
  - Ubuntu 20.04+ is supported. The docs list "`ARM64` – Linux, macOS, Windows (currently in public preview)"; it is unclear whether "public preview" covers Linux.
  - The runner app itself needs "minimal resources".
  - Network: **outbound HTTPS 443 only**, no inbound ports, at least 70 kbps. Jobs are picked up by polling GitHub.
  - Self-hosted job timeout: 5 days.
  - Source: [Self-hosted runners reference](https://docs.github.com/en/actions/reference/runners/self-hosted-runners) (fetched 2026-12-01)
  - x2's VMs have no public IP, but they already reach Tailscale, so outbound internet presumably works. [INFERENCE]
- Security (same doc, "Hardening for self-hosted runners"):
  - Self-hosted runners are not guaranteed to be clean and ephemeral. They "can be persistently compromised by untrusted code in a workflow".
  - For private repos, anyone who can fork and open a PR can compromise the runner, including secrets and `GITHUB_TOKEN`.
  - Secrets passed on the command line are visible to other jobs on the same host (`ps x -w`).
  - Just-in-time (JIT) ephemeral runners exist, but "re-using hardware… can risk exposing information".
  - For x2, the runner would share the same host as the hub/node processes. A compromised job could therefore tamper with the live servers. [INFERENCE]
- Resources: the A1 quota is fully used. A `cargo build --release` on the same 2-OCPU VM competes with hub/node for CPU and may disturb latency-sensitive UDP ticks. [INFERENCE]

### 3. Third-party arm64 CI usable from GitHub Actions
- **Blacksmith:**
  - 3,000 free min/month on every OS; Ubuntu ARM $0.0025/min. [Pricing](https://www.blacksmith.sh/pricing) (fetched 2026-12-01)
  - "Blacksmith is limited to GitHub organizations and **not available for personal repositories**." [Quickstart](https://docs.blacksmith.sh/introduction/quickstart)
  - So it fails for `jammer-droid/x2` unless the repo moves to a (free) org. Org account specifics are UNVERIFIED for x2.
- **Ubicloud:**
  - Every account gets a $2.5/month credit = **1,250 free runner minutes**. Native x64 and **arm64** Linux runners.
  - **An active credit card is required.**
  - Source: [Quickstart](https://www.ubicloud.com/docs/github-actions-integration/quickstart) (fetched 2026-12-01)
  - arm64 rates: 2 vCPU / 6 GB at $0.00125/min; 4 vCPU / 12 GB at $0.0025/min.
  - Runners are in Germany data centers. You can set a spending cutoff, but it is not a hard cap.
  - Source: [Ubicloud pricing](https://ubicloud.com/docs/about/pricing.md) (fetched 2026-12-01)
  - Whether the GitHub App installs on personal accounts: UNVERIFIED. The docs say "connect to your GitHub repo" without saying org-only.
- **WarpBuild:**
  - arm64 2 vCPU / 8 GB at $0.003/min. The FAQ says you must add a payment method "when you hit the free usage or credit limits"; the free amount is not stated (UNVERIFIED). [Pricing](https://www.warpbuild.com/pricing)
  - "WarpBuild needs a GitHub organization. It cannot be installed on a personal account." [Docs](https://docs.warpbuild.com/llms.txt) (fetched 2026-12-01)
- **Depot:** no free tier. Developer costs $20/month (2,000 Actions minutes, Intel or Arm) and has a 7-day trial. [Pricing](https://depot.dev/pricing) (fetched 2026-12-01)
- **Namespace:**
  - Developer plan is $0 but pay-as-you-go, from $0.004/min, plus a 30-day free trial.
  - Linux ARM64 runs on AmpereOne or Apple Silicon.
  - Source: [Pricing](https://namespace.so/pricing) (fetched 2026-12-01)
- **BuildJet:** a one-time $5 credit. ARM 2 vCPU / 3 GB at $0.004/min; concurrency limit 32 ARM vCPUs. [Pricing](https://buildjet.com/for-github-actions/pricing) (fetched 2026-12-01)
- Bottom line: nothing beats GitHub's own allowance (about 2,400 arm64 min, no card needed) for a personal private repo. Ubicloud adds 1,250 min/month but requires a card.

### 4. Artifact / image storage
- **GHCR / GitHub Packages:**
  - Packages on GitHub Free: 500 MB storage (shared with Actions artifacts) and 1 GB/month transfer for private packages.
  - However: "Container image storage and bandwidth for the Container registry is **currently free**". GitHub will give at least one month's notice before changing this.
  - Downloads in Actions using `GITHUB_TOKEN` are not counted.
  - Source: [GitHub Packages billing](https://docs.github.com/en/billing/concepts/product-billing/github-packages) (fetched 2026-12-01)
  - Hosts pulling from GHCR need a PAT, or a GitHub App token, with `read:packages`. [INFERENCE: standard GHCR auth, not re-checked]
- **GitHub Releases** (plain binaries):
  - Up to 1,000 assets per release; each file under 2 GiB.
  - "There is no limit on the total size of a release, nor bandwidth usage."
  - Source: [About releases](https://docs.github.com/en/repositories/releasing-projects-on-github/about-releases) (fetched 2026-12-01)
  - Because the repo is private, hosts need a token to download. [INFERENCE]
- **Actions artifacts:** 500 MB shared with Packages. Storage accrues hourly and deleting an artifact does not refund storage already accrued. [Billing](https://docs.github.com/en/billing/concepts/product-billing/github-actions)
- **OCIR:**
  - Limits: 500 repos and 500 GB per region; supports multi-arch manifest lists.
  - "You are charged for stored images, as shown in the Cloud Price List." [OCIR overview](https://docs.oracle.com/en-us/iaas/Content/Registry/Concepts/registryoverview.htm) (fetched 2026-12-01)
  - Oracle's product page says "no additional charge for using Registry service… pay only for… storage of images at the rate of" Object Storage. [OCIR product page](https://www.oracle.com/cloud/cloud-native/container-registry/)
  - Always Free on a paid (PAYG) account includes 10 GB Standard + 10 GB Infrequent Access + 10 GB Archive Object Storage and 50,000 API requests/month. Outbound data: 10 TB/month. [Always Free resources](https://docs.oracle.com/en-us/iaas/Content/FreeTier/freetier_topic-Always_Free_Resources.htm) (fetched 2026-12-01)
  - **UNVERIFIED:** no Oracle page I found states that OCIR image storage is covered by the Always Free Object Storage allowance.
  - Pulls happen inside OCI, close to the hosts. [INFERENCE]
- **Docker Hub:**
  - Personal (authenticated): **200 pulls per 6 h**, **up to 1 private repo**.
  - Unauthenticated: 100 pulls per 6 h per IPv4 address (or IPv6 /64).
  - Source: [Docker Hub usage](https://docs.docker.com/docker-hub/usage/) (fetched 2026-12-01)
- **Cloudflare R2:**
  - Free tier: 10 GB-month storage, 1M Class A ops, 10M Class B ops per month, egress free. Standard storage class only.
  - Source: [R2 pricing](https://developers.cloudflare.com/r2/pricing/) (fetched 2026-12-01)
  - Requires an "R2 subscription" through a checkout flow. [R2 get started](https://developers.cloudflare.com/r2/get-started/)
  - A payment method is probably required: UNVERIFIED.

### 5. Tailscale for CI
- **Action version:** `tailscale/github-action` is at major **v4**; latest release **v4.4.0**, published 2026-10-29.
- **Auth options:**
  - (a) **OAuth client** (`oauth-client-id` + `oauth-secret`). It needs the writable `auth_keys` scope and **at least one tag** (e.g. `tag:ci`).
  - (b) **Workload identity federation** (`oauth-client-id` + `audience`). It needs `permissions: id-token: write` and Tailscale ≥ 1.90.1. No long-lived secret is stored.
  - (c) An auth key.
- **Ephemeral nodes:** nodes made by the action are **ephemeral**, log out after the run, and are removed automatically. They are pre-approved when device approval is on.
- **Other options:** the `ping:` option waits up to 3 min for peer connectivity. The action requires runner version ≥ 2.237.1 (Node 24).
- Sources: [README](https://github.com/tailscale/github-action/blob/main/README.md), [releases](https://github.com/tailscale/github-action/releases) (fetched 2026-12-01)
- **Personal plan ($0):** up to 6 users, unlimited user devices, **50 tagged resources**, **1,000 min/month for ephemeral resources**, 3 ACL groups. Tailscale SSH is "available on all plans". Extra tagged resources cost $1/month each. [Tailscale pricing](https://tailscale.com/pricing) (fetched 2026-12-01)
- How usage is counted:
  - Ephemeral usage draws from a minute pool. If an ephemeral device stays more than 4 h, it counts as a tagged resource instead.
  - Tailscale is "**currently not enforcing** the hard limits or overages of… tagged resources, and ephemeral resources", and plans to introduce enforcement later. [Pricing FAQ](https://tailscale.com/pricing)
- What this means for x2 [INFERENCE]:
  - Servers tagged `tag:server` count toward the 50 tagged resources per *device*, not per process. N node processes on 2 VMs = 2 tagged devices.
  - CI time spent connected to the tailnet uses the 1,000 ephemeral min/month. Keep the Tailscale step limited to the short deploy job, not the build job. That gives about 100 deploys/month at roughly 10 min each.

### 6. Deploy mechanisms that scale to N hosts/instances
- **N instances per host:**
  - systemd template units (`node@.service`, `%i`) run one unit file as many instances. This is already the pattern x2 uses (`node@a`, `node@b`). [systemd.unit(5)](https://www.freedesktop.org/software/systemd/man/latest/systemd.unit.html)
  - Scaling a host = `systemctl enable --now node@c`. [INFERENCE]
- **Push** (CI to each host over Tailscale SSH/scp):
  - The host list or matrix lives in CI. Free plan allows 20 concurrent jobs and matrices up to 256 jobs. [Actions limits](https://docs.github.com/en/actions/reference/limits)
  - Simple and immediate. Every new host must be added to CI and to the ACL, and ephemeral CI minutes grow with the number of hosts. [INFERENCE]
- **Pull, plain binaries:**
  - Each host runs a systemd `.timer` that polls GitHub Releases or R2, verifies the checksum, swaps the binary, and restarts the units. Hosts need a read token.
  - New hosts need no CI change: same unit, same timer. Rollout is not coordinated (each host updates when its timer fires). [INFERENCE; systemd timers per systemd.timer(5)]
- **Pull, containers:**
  - `podman auto-update` pulls images whose label/`AutoUpdate=registry` points to a newer remote digest, restarts their systemd units, and supports `--rollback`.
  - `podman-auto-update.timer` fires daily by default and can be changed.
  - Source: [podman-auto-update(1)](https://github.com/containers/podman/blob/main/docs/source/markdown/podman-auto-update.1.md.in) (fetched 2026-12-01)
- **Watchtower:** the `containrrr/watchtower` repo is **archived** (last push 2025-12-17). Avoid it. [GitHub API repo metadata](https://github.com/containrrr/watchtower)
- **k3s:**
  - Supports arm64. Minimum server: 2 cores / 2 GB; agent: 1 core / 512 MB.
  - Flannel VXLAN needs UDP 8472 between nodes. The VXLAN port should not be exposed publicly.
  - Source: [k3s requirements](https://github.com/k3s-io/docs/blob/main/docs/installation/requirements.md) (fetched 2026-12-01)
  - A k3s server takes a whole 2-OCPU VM's worth of the minimum requirement, which is a heavy cost for x2. [INFERENCE]
- **Nomad:** the latest stable release (2.1.1) ships `linux/arm64` builds. It is under the **Business Source License**. [releases.hashicorp.com](https://releases.hashicorp.com/nomad/), [LICENSE](https://github.com/hashicorp/nomad/blob/main/LICENSE) (fetched 2026-12-01)
- **UDP note:** none of the pull or systemd options above touch the data path. gw/node bind UDP directly on the host, so N gw instances each need a distinct port, or a UDP-aware balancer in front. That is a design question separate from the deploy tool. [INFERENCE]

---

### What I'd pick for x2 and why (opinion)
1. **CI:** GitHub-hosted `ubuntu-24.04-arm` (X2-15 as planned). It is native aarch64, free within about 2,400 min/month, and keeps build load off the 2-OCPU game VMs. Skip the self-hosted runner and the third-party runners (org-only, or a card required).
2. **Artifacts:** upload the 3 binaries plus a checksum to a **GitHub Release** per commit or tag. It has no size or bandwidth cap. GHCR is the alternative if you move to containers.
3. **Deploy:** keep systemd templates (`node@N`, add `gw@N`). Start with **push** (one matrix job per host over Tailscale SSH via `tailscale/github-action@v4` with workload identity federation). Each host runs `deploy.sh <tag>`, which restarts all local instances. Later, add a systemd-timer **pull** agent so new hosts join without editing CI.
4. Skip k3s/Nomad for now. Their control-plane cost does not fit 2 × 2-OCPU VMs, and systemd already proves N instances work.

## 프로세스 관리와 오케스트레이션

Scope: run `hub` + `gw` + N×`node` (Rust, UDP-only) on (a) a developer Mac and (b) OCI A1 arm64 VMs (2 OCPU / 12 GB each, Tailscale-only access), then grow to N copies of gw/node across 2+ VMs with rolling deploys and hub discovery. Budget is $0.
"As of" = the release date or page date shown at the source. Where a page shows no date, the date given is the fetch date (2026-12-01).

### Summary

| Option | What matters for x2 | Fits x2? | Caveat |
|---|---|---|---|
| process-compose | `replicas`, `depends_on` + readiness, restart policies, TUI, REST API; single Go binary; darwin_arm64 + linux_arm64 builds (v1.124.0, 2026-10-26) | **Yes, local. OK on one server** | Single host only. No rolling deploy, no cross-host discovery |
| overmind | Procfile, `-m node=3` formation, auto-restart, tmux | Local yes | Needs tmux. No readiness or deps. Last release v2.5.1 (2024-03-26) |
| hivemind | Procfile, pty output | Local, minimal | No scaling or restart features. Last release v1.1.0 (2021-12-03) |
| mprocs → **dekit** | TUI, `autorestart`; dekit adds deps + `ready` | Local yes | mprocs was renamed to dekit. No replicas found in docs |
| Tilt | `local_resource(serve_cmd=…)`, `resource_deps`, readiness probe, web UI | Local, heavier than needed | Built around k8s/compose. `serve_cmd` exit turns the resource red; no restart policy found |
| docker compose | `deploy.replicas`, `network_mode: host` (UDP OK on Linux) | Server single host: OK | Needs Docker on a 12 GB VM. Host net + replicas means port collisions unless the port comes from config. `update_config` is Swarm-oriented (UNVERIFIED for plain compose) |
| systemd templates (today) | `node@a`, `node@b` instances; zero overhead | Server: OK | Hand-written. No cross-host view |
| Kamal 2.12.0 | SSH deploys of Docker images, roles per host | **Poor** | kamal-proxy is HTTP on 80/443. UDP only via raw docker `options` (UNVERIFIED) |
| Nomad v2.1.1 (BSL 1.1) | `raw_exec`/`exec` run plain binaries; group `count`; `update` block for rolling/canary; native service discovery + `nomadService` template; linux_arm64 + darwin_arm64 builds | **Yes, multi-host** | BSL is free for internal use. raw_exec is disabled by default and has no isolation. 1 server = no HA |
| k3s v1.37.2 | arm64 supported; agent ~270 MB; Services support UDP; ServiceLB uses hostPort | Multi-host: works but heavy | Server ~1.6 GB RAM. Needs container images + registry. Traefik has no UDPRoute |
| OKE Basic cluster | Control plane **Free** | Not now | Workers are A1 instances from the same A1 quota, which x2 already uses up. Means re-platforming onto OKE node pools |
| OCI E2.1.Micro ×2 | Still listed as Always Free (AMD, 1/8 OCPU, 1 GB) | Yes, as small extra hosts | x86_64, so a second Rust target is needed. 1 GB RAM. One AD only. Boot volumes share the 200 GB pool |

**OCI A1 quota: two different figures, depending on account type.**
- [Always Free Resources](https://docs.oracle.com/en-us/iaas/Content/FreeTier/freetier_topic-Always_Free_Resources.htm) (meta last-modified 2026-06-12): "first **1,500 OCPU hours and 9,000 GB hours** per month … **For Always Free tenancies**, this is equivalent to 2 OCPUs and 12 GB." Applies to Always Free-only accounts.
- PAYG billing tiers from Oracle's price-list API (USD, fetched 2026-12-01):
  - [B93297 "Compute - Standard - A1 - OCPU"](https://apexapps.oracle.com/pls/apex/cetools/api/v1/products/?partNumber=B93297&currencyCode=USD): $0 for 0–3,000 OCPU-h, then $0.01 per OCPU-h.
  - [B93298 "A1 - Memory"](https://apexapps.oracle.com/pls/apex/cetools/api/v1/products/?partNumber=B93298&currencyCode=USD): $0 for 0–18,000 GB-h, then $0.0015 per GB-h.
  - The older [Arm-Based Compute](https://docs.oracle.com/en-us/iaas/Content/Compute/References/arm.htm) page (last-modified 2024-11-26) gives the same 3,000 / 18,000.
- For x2's PAYG tenancy: 2+2 OCPU and 12+12 GB is 2,976 OCPU-h and 17,856 GB-h in a 31-day month. That stays inside the $0 tier, with no room to add A1 capacity. Any A1 for OKE workers or extra VMs would be billed or require replacing existing VMs.

---

### 1. Local dev runners (macOS arm64)

#### process-compose (F1bonacc1/process-compose; note the spelling, `F1bonacci` returns 404)
- Single Go binary with no other dependencies. Apache-2.0. Latest release v1.124.0 (2026-10-26) ships `darwin_arm64`, `linux_arm64` and `linux_amd64`. [repo/releases](https://github.com/F1bonacc1/process-compose/releases), [docs home](https://f1bonacc1.github.io/process-compose/)
- **Replicas:** `processes.<name>.replicas: N`. Change the count live with `process-compose process scale <name> 3` or F2 in the TUI. Each replica gets `PC_REPLICA_NUM`; the docs say to use it to avoid port collisions. Log path `log_location: ./x.{PC_REPLICA_NUM}.log`. Other processes can depend on the group or on `name-N` (group dependencies need a version newer than v1.110.0). [Processes Lifetime](https://f1bonacc1.github.io/process-compose/launcher/)
- **Dependencies:** conditions are `process_started`, `process_healthy`, `process_log_ready` (waits for a `ready_log_line` regex), `process_completed` and `process_completed_successfully`. [same page](https://f1bonacc1.github.io/process-compose/launcher/)
- **Health and restart:** liveness and readiness probes, either `exec` or `http_get`. The `availability` restart policy has `backoff_seconds`. There is no UDP probe, so x2 would use an `exec` probe or `ready_log_line` on a `tracing` line such as "hub listening". [Health](https://f1bonacc1.github.io/process-compose/health/)
- **Logs, TUI and remote control:** combined TUI. REST API on :8080 or a Unix socket, with optional token. Headless mode `-t=false` plus `process-compose attach` gives a remote TUI. CLI `process list/start/stop/restart`. [Client](https://f1bonacc1.github.io/process-compose/client/)
- **Server use:** the same YAML can run headless under one systemd unit on a VM. It is still one host: no rolling deploy and no cross-host discovery. The hub address comes from env/vars (`127.0.0.1:9001`).

#### overmind / hivemind (DarthSim)
- overmind reads a `Procfile` and runs it inside tmux, so tmux is required. Supports Linux, *BSD and macOS. Features: formation `-m node=3,gw=2`, auto-restart (`-r all`), restart of a single process, `overmind connect <proc>`. It also exports `PORT` and `OVERMIND_PROCESS_<name>_PORT`, numbered per scaled instance. Port assignment is TCP-agnostic, so it works for UDP if the binary reads `$PORT`. There are no readiness or dependency checks. [README](https://github.com/DarthSim/overmind). Latest release v2.5.1 (2024-03-26) has linux-arm64 and macos-arm64 builds. [releases](https://github.com/DarthSim/overmind/releases)
- hivemind is the minimal version: pty output and nothing more. Linux, FreeBSD, macOS. Latest release v1.1.0 (2021-12-03). [README](https://github.com/DarthSim/hivemind)

#### mprocs (renamed to dekit)
- The repo README says: "**mprocs has been renamed to dekit** … `dekit mprocs` runs your `mprocs.yaml`." dekit describes itself as a "process manager for dev and prod" with `deps` and `ready: { log: … }`. MIT license. [README](https://github.com/pvolok/mprocs), [legacy mprocs README](https://github.com/pvolok/mprocs/blob/master/README-mprocs.md)
- Legacy mprocs: `autorestart` (not applied if the process exits within 1 s), per-process log files, TUI. Builds for Linux, macOS and Windows. No replicas option appears in either README (UNVERIFIED for dekit's full docs at dekit.run).

#### Tilt (tilt-dev/tilt, Apache-2.0, v0.37.9 2026-11-14, mac.arm64 + linux.arm64)
- `local_resource(cmd=build, serve_cmd=run, deps=…, resource_deps=…, readiness_probe=…)` runs host processes without k8s. "If the serve_cmd exits, with any exit code, Tilt will consider it an error and turn it red", meaning no automatic restart. Rebuilds on file change. [local_resource docs](https://docs.tilt.dev/local_resource.html), [releases](https://github.com/tilt-dev/tilt/releases)
- No replicas option; N nodes would need a Starlark loop. Useful mainly if x2 later goes to k3s, because the same Tiltfile can drive both. Overkill for 4 processes.

#### docker compose (local)
- Works on Mac, but Docker Desktop host networking is opt-in (4.34+), operates only at L4 (TCP/UDP supported), and "processes inside the container cannot bind to the IP addresses of the host". [Host network driver](https://docs.docker.com/engine/network/drivers/host/)
- For x2 this adds a Linux-container build to every local edit-run loop. colima is used for builds today, but compose-on-colima host networking was not checked (UNVERIFIED).

### 2. Server, single host

#### systemd template units (current)
- `node@.service` plus `node@a`, `node@b` instances: no extra daemon and no RAM overhead. Logs go to journald. Scaling means enabling more instance names. No rolling deploy or discovery beyond config files. [systemd.unit(5)](https://www.freedesktop.org/software/systemd/man/latest/systemd.unit.html)

#### docker compose on the VM
- `deploy.replicas` sets the container count. `update_config` has `parallelism`, `order: start-first|stop-first` and `failure_action: rollback`. The spec text describes these against Swarm-style platforms, so whether `docker compose up` honors them is UNVERIFIED. [Compose Deploy Specification](https://docs.docker.com/reference/compose-file/deploy/)
- Host networking is native on Linux Engine. With host mode, "if a service container binds to port 80, only one service container can run" per node. So replicas of `gw` need different ports, which the binary must accept from config. [Host driver](https://docs.docker.com/engine/network/drivers/host/)
- Discovery: on a bridge network, the hub resolves by service name through Docker's embedded DNS. With host networking the hub is `127.0.0.1:9001`.
- Overhead: dockerd + containerd plus images. Not measured (UNVERIFIED). Single host only.

#### process-compose in headless mode
- See §1. One systemd unit runs `process-compose -t=false`, and you attach over Tailscale to the REST/TUI port, protected with `PC_API_TOKEN`. Replicas and probes work. Deploy means replacing the binaries and running `process restart`. That is a manual roll, not an orchestrated one. [Client](https://f1bonacc1.github.io/process-compose/client/)

#### Kamal (basecamp/kamal v2.12.0, 2026-06-18)
- kamal-proxy "runs on ports 80 and 443 and forwards requests to the application container". It handles HTTP routing only. [Proxy](https://kamal-deploy.org/docs/configuration/proxy/)
- Non-web roles can set `proxy: false`, a custom `cmd`, and `options` that are passed to the container (for example `memory`, `cpus`). Exposing UDP 9003 would depend on raw docker options such as publish or host network, which Kamal does not document as a feature (UNVERIFIED). [Roles](https://kamal-deploy.org/docs/configuration/roles/)
- Needs Docker plus a registry. A registry starting with `localhost` makes Kamal run a local registry. [Docker registry](https://kamal-deploy.org/docs/configuration/docker-registry/)
- Verdict: the zero-downtime story only covers HTTP, so it does not help a UDP game server.

### 3. Multi-host / scale-out

#### HashiCorp Nomad (latest v2.1.1, 2026-10-29)
- **License:** BSL 1.1, Licensor IBM, covers Nomad ≥ 1.7.0. Additional Use Grant: "You may make production use … provided Your use does not include offering the Licensed Work to third parties on a hosted or embedded basis in order to compete with IBM Corp's paid version(s)". Also: "Hosting or using the Licensed Work(s) for internal purposes within an organization is not considered a competitive offering" and "Products that are not provided on a paid basis are not competitive." Each version converts to MPL 2.0 four years after publication. **For x2 (self-hosting its own game) this is free to use.** [nomad/LICENSE](https://github.com/hashicorp/nomad/blob/main/LICENSE), [License FAQ](https://www.hashicorp.com/en/license-faq) (FAQ change history, last entry Apr 15, 2024)
- **Builds:** `nomad_2.1.1_linux_arm64.zip`, `darwin_arm64`, `linux_amd64`. Single Go binary. [releases.hashicorp.com/nomad/2.1.1](https://releases.hashicorp.com/nomad/2.1.1/)
- **Plain binaries without Docker:**
  - `raw_exec` runs the command as the Nomad agent user with no isolation. It "should be used with extreme care and is disabled by default", and it can fetch the binary with an `artifact` block (URL + sha256 checksum). [raw_exec](https://developer.hashicorp.com/nomad/docs/job-declare/task-driver/raw_exec)
  - `exec` (Linux) uses OS isolation primitives such as chroot and PID namespace. [exec](https://developer.hashicorp.com/nomad/docs/job-declare/task-driver/exec)
- **Scaling and rollout:**
  - group `count` = number of instances (default 1). [group](https://developer.hashicorp.com/nomad/docs/job-specification/group)
  - `update { max_parallel, health_check, canary, auto_revert }` gives rolling and canary deploys. [update](https://developer.hashicorp.com/nomad/docs/job-specification/update)
- **UDP:** `port` "Specifies a TCP/UDP port"; `static = 9003` pins the gw port. HashiCorp does "not recommend using static ports" except where needed, which a game client port is. [network](https://developer.hashicorp.com/nomad/docs/job-specification/network)
- **Hub discovery without Consul:** native service discovery is described as "ideal for … small single-cluster deployments" with no extra requirements. Go-template `{{ range nomadService "hub" }}{{ .Address }}:{{ .Port }}{{ end }}` renders the address into a file or env for gw/node, and `change_mode` restarts or signals the task when it changes. Health filtering is limited to allocation health; Consul is recommended for large scale. [Service discovery](https://developer.hashicorp.com/nomad/docs/networking/service-discovery), [template](https://developer.hashicorp.com/nomad/docs/job-specification/template)
- **Footprint:**
  - Production servers are recommended at "4-8+ cores, 16-32 GB+ of memory" and 3-5 servers for quorum. That guidance targets busy clusters. [Requirements](https://developer.hashicorp.com/nomad/docs/deploy/production/requirements)
  - No official small-footprint figure was found. Memory for 1 server + 2 clients at x2 scale is **UNVERIFIED**. Measure it with `nomad agent` on the VM.
  - With one server on `x2` and clients on both VMs, losing the server stops scheduling but not running tasks (behavior UNVERIFIED for 2.x).
- **Local dev:** `nomad agent -dev` exists on macOS, but `exec` is Linux-only. Using the same jobspec locally means raw_exec on darwin with Mach-O binaries, so local and server diverge in practice (inference).

#### k3s (latest v1.37.2+k3s1, 2026-11-03)
- Architectures: x86_64, armhf, arm64/aarch64. Minimum: server 2 cores / 2 GB, agent 1 core / 512 MB. [Requirements](https://docs.k3s.io/installation/requirements)
- Measured RAM:
  - Server with a workload: ~1596 M (SQLite) or ~1606 M (etcd) on Intel; 1588 M on a Pi 4 (arm64).
  - Agent: ~275 M (Intel) / 268 M (Pi 4).
  - Source: [Resource Profiling](https://docs.k3s.io/reference/resource-profiling) (last updated Nov 26, 2026). On one 12 GB VM that is roughly 13% for the server, fine but not trivial.
- UDP:
  - Kubernetes Services support SCTP, TCP and UDP. [Protocols for Services](https://kubernetes.io/docs/reference/networking/service-protocols/)
  - ServiceLB creates a DaemonSet per LoadBalancer Service that uses `hostPort` on each node.
  - The bundled Traefik does not support UDPRoute ("currently unscheduled upstream"). x2 would use `hostNetwork`/`hostPort` or a LoadBalancer Service, not Ingress. [Networking Services](https://docs.k3s.io/networking/networking-services)
- Inter-node traffic: Flannel VXLAN UDP 8472 or WireGuard UDP 51820 between nodes; 6443/tcp to the server. This runs over Tailscale, with Flannel's interface pinned to `tailscale0` (config UNVERIFIED). [Requirements](https://docs.k3s.io/installation/requirements)
- Discovery: cluster DNS (`hub.<ns>.svc`). Rolling deploys come from Deployment/StatefulSet. Requires OCI images and a registry, which changes the scp-binary pipeline.

#### OKE (OCI Kubernetes Engine) Basic cluster
- Price list: "Kubernetes Engine – Basic Cluster: **Free**". Enhanced clusters are billed per cluster-hour. [OCI Price List](https://www.oracle.com/cloud/price-list/#container-engine-kubernetes) (page "Updated Date" 2026-08-25)
- Basic = managed node pools only. No virtual nodes, no self-managed nodes, no node cycling on upgrades, SLO rather than SLA, and no limit increases. [Comparing Enhanced vs Basic](https://docs.oracle.com/en-us/iaas/Content/ContEng/Tasks/contengcomparingenhancedwithbasicclusters_topic.htm) (last-modified 2026-08-14)
- Arm workers: pick an Arm shape such as VM.Standard.A1.Flex for a managed node pool. OL7 Arm images are no longer supported, so use Oracle Linux 8+. [Running Applications on Arm-based Nodes](https://docs.oracle.com/en-us/iaas/Content/ContEng/Tasks/contengrunningarmnodes.htm)
- **Catch for x2:**
  - Worker nodes are ordinary A1 compute instances, so they draw on the same A1 free allowance (inference from the managed-node-pool model). That allowance is already used by `app` + `x2`. Adopting OKE means replacing those VMs with OKE-managed nodes, not adding capacity.
  - The PAYG $0 tier (3,000 OCPU-h / 18,000 GB-h) is already ~99% used by the two VMs, so any additional A1 worker would be billed.
  - Exposing UDP 9003 publicly would go through the one Always Free Network Load Balancer (50 listeners). OKE + NLB UDP annotation support is UNVERIFIED. [Always Free Resources](https://docs.oracle.com/en-us/iaas/Content/FreeTier/freetier_topic-Always_Free_Resources.htm)

### 4. Overhead / UDP / hub discovery at a glance (per 2 OCPU / 12 GB arm64 VM)

| Tool | Extra RAM | UDP | Hub discovery |
|---|---|---|---|
| systemd | ~0 | native | static config / env |
| process-compose | one Go process (not measured, UNVERIFIED) | native (host procs) | env/vars; single host |
| docker compose | dockerd+containerd (UNVERIFIED) | host net or `/udp` publish | service-name DNS (bridge) or localhost |
| Nomad | server+client agents (UNVERIFIED; prod guidance is far above x2 scale) | `port` TCP/UDP, static ports | `nomadService` template, re-render on change |
| k3s | server ~1.6 GB, agent ~270 MB (documented) | Service `protocol: UDP`, hostPort/hostNetwork | cluster DNS |
| OKE Basic | control plane off-VM (free); kubelet etc. on workers | same as k8s | cluster DNS |

### 5. OCI VM.Standard.E2.1.Micro as extra hosts
- Still listed: "All tenancies get up to two Always Free VM instances using the VM.Standard.E2.1.Micro shape". Specs: 1/8 OCPU "with the ability to use additional CPU resources", 1 GB RAM, one VNIC, up to 50 Mbps to the internet and 480 Mbps in-region. Images: Oracle Linux, Ubuntu, CentOS. [Always Free Resources](https://docs.oracle.com/en-us/iaas/Content/FreeTier/freetier_topic-Always_Free_Resources.htm) (last-modified 2026-06-12)
- Constraints:
  - Micro instances "can only be created in one availability domain".
  - Every boot volume (minimum 47 GB, default 50 GB) counts toward the 200 GB Always Free block volume pool. "Launching four instances will use all your Always Free Block Volume resources", so 2 A1 + 2 Micro fits only if the A1 boot volumes are at default size.
  - Idle Always Free instances can be reclaimed (7-day p95 CPU < 20% and network < 20%).
  - [same page](https://docs.oracle.com/en-us/iaas/Content/FreeTier/freetier_topic-Always_Free_Resources.htm)
- Usable for scale-out tests? Yes for 1-2 `node`/`gw` processes per Micro. Rust binaries are small and a Nomad client or k3s agent (~270 MB) fits in 1 GB. But:
  - The binaries are x86_64, so CI needs a second target, `x86_64-unknown-linux-gnu`, for example a matrix of `ubuntu-24.04` and `ubuntu-24.04-arm` runners.
  - Heterogeneous arch also means Nomad constraints on `${attr.cpu.arch}` and multi-arch images for k3s (inference).
  - A 1/8 OCPU baseline makes these unsuitable for latency measurements.

---

### What I'd pick for x2 (opinion)
- **Local:** process-compose. One YAML gives `replicas: N` for node, a `ready_log_line` gate on hub, restart policies and a TUI. It is a single arm64 binary with no Docker in the dev loop.
- **Servers now (1-2 VMs):** keep the systemd units, or run the same process-compose YAML headless under one systemd unit per VM. This is cheap and needs no new platform. The CI from the plan (Tailscale SSH + scp) stays as is.
- **When N×gw/node across VMs is the actual test:** Nomad (BSL is fine for internal use) with `raw_exec` or `exec`, group `count`, an `update` block for rolling deploys, and `nomadService` templates for the hub address. Run one server on one VM and clients on both, over Tailscale. It keeps plain binaries and costs far less RAM than k3s (Nomad figure UNVERIFIED; measure it).
- **Skip for now:** Kamal (HTTP-only proxy), OKE (eats the same A1 quota), k3s (images + registry + ~1.6 GB for little gain at this scale). The two A1 VMs already use ~99% of the PAYG $0 tier, so the free extra hosts are the two E2.1.Micro instances only.

## 모니터링

All pages were fetched on 2026-12-01. Most vendor pricing pages show no "last updated" date. For those, the limit is cited "as fetched 2026-12-01". Where a page shows a date, it is given. Anything I could not confirm on a primary page is marked **UNVERIFIED**.

### Summary

| Option | Free-tier limit that matters | Fits x2? | Caveat |
|---|---|---|---|
| **Grafana Cloud Free + Alloy** | 10k active series, 50 GB logs, 50 GB traces, 14-day retention, 3 active users | **Yes (best fit)** | Alloy runs on Linux ARM64. It covers journald, per-process stats and systemd restarts, and takes OTLP. Use a 60 s scrape interval to stay at 1 DPM. |
| Better Stack Free | 10 monitors+heartbeats, 3 GB logs (3-day), 3 GB traces (3-day), 30 GB metrics | Partly | 3-day log retention. The "TCP/UDP port monitoring" probe needs a public endpoint, and x2 VMs have none. Heartbeats work. |
| Axiom Personal | 500 GB/mo loading, 10 GB-hrs query, 25 GB storage, 30-day retention | Logs/traces yes | Takes OTLP natively. It has no host agent, so you need a collector for journald/process data. Query compute (10 GB-hrs) is the tight limit. |
| New Relic Free | 100 GB/mo ingest, 1 full user, ingest stops at the cap | Possible | Native OTLP. Process metrics are opt-in. ARM64 agent **UNVERIFIED**. Data retention is 8 days for processes/traces and 30 days for logs/raw metrics. |
| Datadog Free | 5 Basic hosts, 1-day metric retention | **No** | 0 custom metrics on Basic (per pricing page), no containers. Useless for app metrics. |
| Honeycomb Free | 20M events + 100M metric data points/mo, 60-day retention, 2 triggers | Traces yes | OTLP-native, unlimited seats. Not a host/process monitor. |
| OCI Monitoring/Logging/Notifications | 500M ingest / 1B retrieval datapoints; Logging 10 GB/mo; 1M HTTPS + 1,000 email notifications | Host-level only | No per-process metrics. **The Custom Logs plugin is not supported on A1**, so journald does not reach OCI Logging through the agent. |
| Self-host Prometheus/VM + Grafana | $0, limited by the VM's RAM and disk | Yes, but it competes with game procs | Grafana OSS needs at least 512 MB RAM. Plan around 1 GB for the stack (**sizing is my estimate**). |
| Netdata agent + Cloud Community | Agent free on any number of nodes; Cloud free for ≤5 connected nodes | Yes, for 2 VMs | Uses about 200 MB RAM per agent by default (250–350 MB in production). The Community plan is pitched as non-commercial/personal. |
| Healthchecks.io Hobbyist | 20 checks, 100 log entries per check | **Yes, for heartbeats** | Push-style HTTP pings, so it works for UDP services and has no inbound requirement. Open-source and can be self-hosted. |

---

### 1. Hosted free tiers

#### Grafana Cloud Free (+ Grafana Alloy)
- Free plan, $0 with no card: "all Grafana Cloud services, with usage limits"; **14 days retention** for metrics, logs, traces, profiles and k6. [grafana.com/pricing](https://grafana.com/pricing/) (as fetched 2026-12-01)
- **Metrics:** limited to **10k active series per month**. **Logs:** **50 GB ingested/month**. **Traces:** **50 GB ingested/month**. **Grafana users:** **3 active users/month**. **IRM (on-call):** 3 active IRM users. **Synthetics:** 100k API test executions + 10k browser test executions per month. [grafana.com/pricing](https://grafana.com/pricing/)
- **DPM:** billable series = `max(active_series, total_DPM / included_DPM)`. The included resolution is **1 DPM per series** (a 60 s scrape interval). A 15 s interval is 4 DPM, so it uses up the 10k budget 4× faster. The docs state 1 DPM for Pro. The pricing page does not state the free tier's included DPM, so **UNVERIFIED** for free, but it is the safe assumption. [Metrics pricing docs](https://grafana.com/docs/grafana-cloud/platform/pricing-and-usage/metrics/)
- **Alerting rule limits (defaults, autoscaled):** 35 rule groups × 20 rules per group. Other default limits: log ingestion rate 5 MB/s, 5,000 active log streams, max 15 labels per stream. Free stacks are hard-limited to 1,000 dashboards. [Usage limits docs](https://grafana.com/docs/grafana-cloud/platform/pricing-and-usage/usage-limits/)
- **OTLP:** yes. Grafana Cloud has a native OTLP endpoint for metrics, logs and traces (`https://otlp-gateway-<region>.grafana.net/otlp`). An OTLP series is priced like any other series. [Send data via OTLP](https://grafana.com/docs/grafana-cloud/send-data/otlp/send-data-otlp/), [Metrics pricing → OpenTelemetry](https://grafana.com/docs/grafana-cloud/platform/pricing-and-usage/metrics/)
- **Alloy on ARM64:** Linux AMD64 and **ARM64** are supported, installed with `apt install alloy` from apt.grafana.com as a systemd service. Latest release is v1.22.0 (2026-11-13, GitHub API). [Supported platforms](https://grafana.com/docs/alloy/latest/set-up/supported-platforms/), [Install on Linux](https://grafana.com/docs/alloy/latest/set-up/install/linux/)
- **journald:** `loki.source.journal` reads the systemd journal. It can filter with `matches = "_SYSTEMD_UNIT=..."` and relabel `__journal__systemd_unit` into a `unit` label. The `alloy` user must be in the `adm` and `systemd-journal` groups; without that it silently collects nothing. [loki.source.journal](https://grafana.com/docs/alloy/latest/reference/components/loki/loki.source.journal/)
- **Per-process CPU/mem:** `prometheus.exporter.process` embeds ncabatoff/process-exporter and reads `/proc`. Its `matcher` blocks group processes by `comm`/`exe`/`cmdline`, and the group name can come from regex captures (e.g. `node@a` → `node-a`). **Do not name groups by `{{.PID}}`/`{{.StartTime}}`**, because that causes a cardinality blow-up; with `remove_empty_groups=false` a group that drops to 0 processes keeps reporting, which makes "process down" visible. Linux only. [prometheus.exporter.process](https://grafana.com/docs/alloy/latest/reference/components/prometheus/prometheus.exporter.process/)
- **Restarts and unit state:** `prometheus.exporter.unix` has a `systemd` collector with `enable_restarts`, which exposes `node_systemd_service_restart_total` and `node_systemd_unit_state`. The collector is **disabled by default** in node_exporter, so it must be enabled explicitly. [prometheus.exporter.unix](https://grafana.com/docs/alloy/latest/reference/components/prometheus/prometheus.exporter.unix/), [node_exporter README](https://github.com/prometheus/node_exporter#disabled-by-default), [systemd_linux.go](https://github.com/prometheus/node_exporter/blob/master/collector/systemd_linux.go)
- **Fit for N instances:** Alloy is one agent per VM no matter how many gw/node processes run on it. Each `node@X` instance becomes a label value. A rough budget: 2 VMs × (node_exporter subset ≈ a few hundred series + ~10 process groups × ~20 series) plus app metrics stays well under 10k. **This is my estimate, not a measurement.**

#### Better Stack (free)
- Free tier: **10 monitors & heartbeats**, 1 status page, Slack & email alerts, **3 GB logs retained 3 days**, **3 GB traces retained 3 days**, **30 GB metrics**, 100k exceptions/month. "Team member (telemetry access)" seats are $0. [betterstack.com/pricing](https://betterstack.com/pricing) (as fetched 2026-12-01)
- Uptime features list "TCP/UDP port monitoring" and "up to 30 seconds check frequency". The free-plan check frequency is **UNVERIFIED**. Any external probe needs a public IP or port, and x2 VMs have no public IP (Tailscale only), so in practice only heartbeats apply. [pricing](https://betterstack.com/pricing)
- **Heartbeats:** the job sends `GET/POST https://incidents.betterstack.com/api/v1/heartbeat/<token>` on schedule. Missing a beat for the expected period plus the grace period opens an incident. `/fail` or `/<exit-code>` reports an explicit failure. [Heartbeat docs](https://betterstack.com/docs/uptime/cron-and-heartbeat-monitor/)
- **OTLP:** the pricing page says metrics can be collected "via Prometheus or OpenTelemetry". Exact OTLP endpoint and ARM64 collector are **UNVERIFIED**. [pricing](https://betterstack.com/pricing)

#### Axiom (Personal)
- $0 with no card: **500 GB/mo data loading compute, 10 GB-hours query compute, 25 GB storage, 30-day retention**, alerting included, all integrations (OTel, Vector, …). User/seat count is **UNVERIFIED**. [axiom.co/pricing](https://axiom.co/pricing) (as fetched 2026-12-01)
- **OTLP:** native OTLP/HTTP for logs, traces and metrics (`https://<AXIOM_DOMAIN>/v1/{traces,logs,metrics}` with `Authorization: Bearer` and a dataset header). [Axiom OTel docs](https://axiom.co/docs/send-data/opentelemetry)
- There is no Axiom host agent. journald and process metrics need Alloy, Vector or an OTel Collector in front.

#### New Relic (Free)
- **100 GB/month ingest**, **1 free full-platform user**, unlimited basic users, 500 synthetic checks, "at least 8 days" retention. **When you exceed 100 GB, ingest stops and you lose platform access until the 1st of the next month.** [newrelic.com/pricing](https://newrelic.com/pricing) (as fetched 2026-12-01)
- Default retention: infrastructure processes 8 days; logs 30 days; distributed traces 8 days; raw dimensional metrics 30 days, then 1-minute rollups for 13 months. [Data retention docs](https://docs.newrelic.com/docs/data-apis/manage-data/manage-data-retention/)
- **OTLP:** native, at `https://otlp.nr-data.net` (ports 443/4317/4318, gRPC or HTTP, header `api-key`). It recommends delta temporality for counters and has a 1 MB payload cap. [NR OTLP endpoint](https://docs.newrelic.com/docs/opentelemetry/best-practices/opentelemetry-otlp/)
- Per-process data (`ProcessSample`) from the infra agent requires `enable_process_metrics: true`. [Agent config settings](https://docs.newrelic.com/docs/infrastructure/install-infrastructure-agent/configuration/infrastructure-agent-configuration-settings/). ARM64 Ubuntu 24.04 support for the infra agent is **UNVERIFIED** (the requirements page did not render for me).

#### Datadog (Free)
- "On the Free tier, you get up to **five Basic hosts with 1-day metric retention**, at no cost." Container monitoring is not available for Basic hosts. [datadoghq.com/pricing](https://www.datadoghq.com/pricing/) (as fetched 2026-12-01)
- Basic tier = "core system metrics". A search snippet of the pricing page shows **0 custom metrics** per Basic host. I did not read that row myself, so **UNVERIFIED**. If true, x2 app metrics cannot be sent at all.
- The agent can ingest OTLP (traces, metrics, and logs since 7.48), but **only from SDKs on the same host as the agent**. [Datadog OTLP ingest](https://docs.datadoghq.com/opentelemetry/setup/otlp_ingest_in_the_agent/). Logs on the free tier and ARM64 agent are **UNVERIFIED**.

#### Honeycomb (Free)
- **20M events/month**, **100M metrics data points/month**, **2 triggers**, no SLOs, OpenTelemetry support, unlimited seats. [honeycomb.io/pricing](https://www.honeycomb.io/pricing) (as fetched 2026-12-01)
- Retention: **60 days** for events and metrics, counted from ingest time (pricing FAQ). [honeycomb.io/pricing](https://www.honeycomb.io/pricing)
- OTLP-native. Not a host/process monitor, so it is useful later for `tracing` spans, not for up/down.

### 2. OCI built-ins (Always Free)

Source for this section: [Always Free Resources](https://docs.oracle.com/en-us/iaas/Content/FreeTier/freetier_topic-Always_Free_Resources.htm) (page `cpp-last-modified-time` 2026-06-12)

- **Monitoring:** 500 million ingestion datapoints and 1 billion retrieval datapoints, Always Free.
- **Notifications:** 1M HTTPS notifications and 1,000 email notifications per month.
- **Logging:** 10 GB per month for Free Tier tenancies (shared with VCN flow logs). Oracle's Logging pricing page says "first 10GB free every month, then $0.05/GB". [Logging pricing](https://www.oracle.com/devops/logging/pricing/)
- **APM:** 1,000 tracing events plus 10 synthetic monitor runs per hour, Always Free. Whether APM accepts OTLP is **UNVERIFIED**.
- **Connector Hub:** 2 free connectors. **Console dashboards:** 100.
- **Oracle Cloud Agent on Ubuntu:** installed by default on current platform images (manual: `snap install oracle-cloud-agent --classic`). **"On Arm-based OCI Ampere A1 Compute shapes, the Custom Logs Monitoring plugin is not supported."** So on x2's VMs journald cannot be shipped to OCI Logging through the agent. [Oracle Cloud Agent](https://docs.oracle.com/en-us/iaas/Content/Compute/Tasks/manage-plugins.htm)
- **What the agent gives you:** the Compute Instance Monitoring plugin emits **instance-level only** metrics in `oci_computeagent`: CpuUtilization, MemoryUtilization, LoadAverage, MemoryAllocationStalls, Disk bytes/IOPS, Network bytes. They are sampled every 10 s and sent as 1-minute batches. **No per-process metrics.** The instance needs a **service gateway or public IP** to send metrics, and x2 VMs have no public IP. [Compute Instance Metrics](https://docs.oracle.com/en-us/iaas/Content/Compute/References/computemetrics.htm)
- Process-level data from OCI would mean pushing custom metrics through the Monitoring `PostMetricData` API from your own script. That works within the 500M datapoint quota, but it is DIY. **UNVERIFIED in detail.**
- **Two caveats from the same page that matter for x2:**
  - **Idle reclamation:** an Always Free instance can be reclaimed if, over 7 days, p95 CPU is under 20%, network is under 20%, and (A1 only) memory is under 20%.
  - **A1 quota:** the page says Always Free A1 = "first **1,500 OCPU hours and 9,000 GB hours** per month… **For Always Free tenancies**, this is equivalent to **2 OCPUs and 12 GB**". x2's tenancy is PAYG, and Oracle's price-list API bills A1 at $0 for 0–3,000 OCPU-h and 0–18,000 GB-h (B93297, B93298; fetched 2026-12-01). The two 2-OCPU/12 GB VMs (2,976 OCPU-h, 17,856 GB-h in a 31-day month) stay inside that tier. See the orchestration section.

### 3. Self-hosted on the VM

- **Grafana OSS:** minimum recommended 512 MB RAM, 1 core. [Grafana install requirements](https://grafana.com/docs/grafana/latest/setup-grafana/installation/)
- **Prometheus:** v3.16.0 (2026-11-05) ships a `linux-arm64` tarball (GitHub releases API). The docs give no official small-scale RAM figure, so its footprint is **UNVERIFIED**. [prometheus releases](https://github.com/prometheus/prometheus/releases)
- **VictoriaMetrics single-node:** v1.157.0 (2026-11-23) has `linux-arm64` builds. It is one binary with default retention of 1 month (`-retentionPeriod`) and accepts Prometheus scrape, remote write and OpenTelemetry. The docs give no fixed RAM number; they say to "leave 50% free RAM" and size by test run. It claims up to 7× less RAM than Prometheus (vendor benchmark). [VM single-node docs](https://docs.victoriametrics.com/victoriametrics/single-server-victoriametrics/#capacity-planning)
- **Netdata agent:** "under 5% of one CPU core and about **200 MB of RAM**" with defaults (~3,000 metrics/s, ML on). Production use is **250–350 MB**, ~4 GiB disk by default, and it can be trimmed to ~30 MiB in an edge/child setup. [Netdata resource utilization](https://learn.netdata.cloud/docs/netdata-agent/resource-utilization/)
- **Netdata Cloud Community:** "free for up to **5 active connected nodes** and 1 custom dashboard per room". The homepage calls it "for personal use", and the plan-change post says "non-commercial". The agent itself is free on any number of nodes. [netdata.cloud/pricing](https://www.netdata.cloud/pricing/), [plan changes blog](https://www.netdata.cloud/blog/netdata-plan-changes/)
- On 12 GB VMs, any of these fits, but every MB comes out of the budget for game processes. Hosting the stack on one VM puts monitoring in the same failure domain as what it monitors.

### 4. Heartbeat / uptime for a UDP service

HTTP probes cannot speak x2's custom UDP protocol, and the VMs have no public IP. So use **push** heartbeats: each process (or a per-VM watchdog) sends an outbound HTTPS ping, and the service alerts when pings stop.

- **Healthchecks.io Hobbyist ($0):** **20 checks**, 100 log entries per check. The Supporter plan ($5) has the same limits. Opening multiple accounts to get around limits is prohibited. [healthchecks.io/pricing](https://healthchecks.io/pricing/)
  - Simple schedule = Period + Grace Time. Supports `/start`, `/fail`, and exit codes, and has a guide for systemd services. [Configuring checks](https://healthchecks.io/docs/configuring_checks/), [Monitoring systemd tasks](https://healthchecks.io/docs/monitoring_systemd_tasks/)
  - Open source and self-hostable (v5.0.3, 2026-10-27). [Self-hosted docs](https://healthchecks.io/docs/self_hosted/)
  - With N nodes, 20 checks is about 1 check per process up to ~18 instances. Alternatively, one per-VM watchdog check (`systemctl is-active hub gw node@*` → ping).
- **Better Stack heartbeats:** count against the shared **10 monitors & heartbeats** on free. Behaviour is the same (period + grace, `/fail`). [pricing](https://betterstack.com/pricing), [heartbeat docs](https://betterstack.com/docs/uptime/cron-and-heartbeat-monitor/)
- **Grafana Cloud Synthetics:** check types are HTTP, Ping (ICMP), DNS, **TCP**, Traceroute, MultiHTTP, k6 scripted, and k6 browser. **There is no UDP check.** Private probes exist but run inside your network. [Check types](https://grafana.com/docs/grafana-cloud/testing/synthetic-monitoring/create-checks/checks/)
  - The Grafana-native equivalent of a heartbeat is an alert rule on a missing series, e.g. `absent(up{job="x2-node"})`, or on the process-exporter group count being 0. That covers process up/down without a separate heartbeat service. **This is my design suggestion.**
- **OCI:** Monitoring alarms on custom metrics with "absence" detection could also serve as a heartbeat. **UNVERIFIED.**

### 5. Rust crates

Versions are from the crates.io API, fetched 2026-12-01.

| Crate | Latest | Updated | Notes | Docs |
|---|---|---|---|---|
| `metrics` | 0.25.0 | 2026-11-30 | facade macros (`counter!`, `gauge!`, `histogram!`) | [docs.rs/metrics](https://docs.rs/metrics) |
| `metrics-exporter-prometheus` | 0.19.0 | 2026-11-30 | depends on `metrics ^0.25`, `hyper ^1.8`. Has a built-in HTTP listener or push-gateway mode, which is the first HTTP surface in x2 | [docs.rs](https://docs.rs/metrics-exporter-prometheus) |
| `prometheus-client` | 0.26.0 | 2026-11-11 | official Prometheus/OpenMetrics client. You serve the text yourself | [docs.rs](https://docs.rs/prometheus-client), [repo](https://github.com/prometheus/client_rust) |
| `opentelemetry` / `opentelemetry_sdk` | 0.33.1 | 2026-10-09 | | [repo](https://github.com/open-telemetry/opentelemetry-rust) |
| `opentelemetry-otlp` | 0.33.1 | 2026-10-09 | features: `trace`, `metrics`, `logs`, `grpc-tonic`, `http-proto`, `reqwest-client`, `zstd-http`… | [docs.rs](https://docs.rs/opentelemetry-otlp) |
| `tracing-opentelemetry` | 0.34.0 | 2026-09-23 | depends on `opentelemetry ^0.33.0`, so it matches 0.33.x | [repo](https://github.com/tokio-rs/tracing-opentelemetry) |
| `tracing-subscriber` | 0.3.23 | 2026-03-13 | already the usual `RUST_LOG`/`EnvFilter` host | [docs.rs](https://docs.rs/tracing-subscriber) |

How the two paths relate to scale-out:
- **Pull (Prometheus exporter):** each gw/node instance needs its own metrics port, e.g. `node@a` → `127.0.0.1:91xx`, and the scraper config must list them. With N instances that means templating the port in the systemd unit (`%i`) and in the Alloy targets.
- **Push (OTLP):** no ports. Each process sends to the local Alloy at `127.0.0.1:4318` (or directly to the cloud), with `service.instance.id=%i`. New instances appear on their own. **This is my analysis.**

---

### What I'd pick for x2 and why (opinion)

1. **Grafana Cloud Free + one Alloy per VM.** Alloy covers every ask in one ARM64 agent: journald → Loki (`loki.source.journal`), per-process CPU/mem (`prometheus.exporter.process`, one group per `hub`/`gw`/`node@X`), restarts (`systemd` collector with `enable_restarts`), and later app metrics and traces via OTLP on localhost. 10k series, 50 GB logs and 14 days are far above x2's needs if you scrape at 60 s.
2. **Healthchecks.io free as an independent dead-man's switch** (per-VM watchdog or per-process pings). It covers the case where the VM or Alloy itself dies. Grafana `absent()` alerts cover per-process up/down.
3. **In Rust, use `tracing-opentelemetry` + `opentelemetry-otlp` 0.33 (push to local Alloy).** It avoids per-instance metrics ports, which scales cleanly to N `node@` instances. Keep `metrics`-crate counters only if a pull endpoint is wanted.
4. **Skip** Datadog (1-day retention, no custom metrics) and OCI Logging (no Custom Logs plugin on A1). Treat OCI Monitoring as a free extra host-level view. Separately, **check the A1 free quota and the OCI bill** (see §2).

## 공개 경로와 네트워크

Fetched 2026-12-01. "as of" = the page's own dateModified / "last updated" stamp. If a page had no stamp, the entry says "no page date" and gives the fetch date.

### Summary

| Option | Free-tier limit that matters | Fits x2? | Caveat |
|---|---|---|---|
| Cloudflare Tunnel (public hostname) | Free. HTTP/HTTPS/TCP(-over-WebSocket)/SSH/RDP; **no UDP** service type | ❌ game UDP · ✅ dashboards | TCP needs `cloudflared access` on the client |
| Cloudflare Tunnel/Mesh private network | UDP works only for enrolled Cloudflare One clients | ❌ for Unity clients | Clients would need the WARP/One client |
| Cloudflare Spectrum UDP | **Enterprise paid add-on only** (Free/Pro/Business: No) | ❌ | — |
| Cloudflare Realtime TURN | 1,000 GB/mo free egress, shared with SFU | ❌ (WebRTC relay) | Would mean rewriting the transport as TURN/WebRTC |
| Workers + DO/D1/KV (gw directory) | 100k req/day, 10 ms CPU; KV 1k writes/day; DO 100k req/day; D1 100k rows written/day | ✅ HTTP directory | Watch KV write cap if heartbeats go through KV |
| Cloudflare Access (Grafana) | Zero Trust Free, 50 users (UNVERIFIED on primary page) | ✅ | Tailscale Serve already does this |
| R2 | 10 GB-mo, 1M Class A, 10M Class B, free egress | ✅ (artifacts/backups) | Standard storage class only |
| Tailscale Funnel | TCP/TLS only, ports 443/8443/10000 | ❌ game UDP | Bandwidth caps, no configurable limits |
| Tailscale Personal | 6 users, unlimited user devices, 50 tagged resources, **1,000 ephemeral-min/mo** | ✅ hub↔node↔gw mesh | Ephemeral CI nodes draw down the 1,000 min |
| **OCI Network Load Balancer** | **1 Always Free NLB**, 50 listeners, 1024 backends, UDP, UDP health checks, source-IP preservation | ✅✅ public UDP → N gw | Health check is one request/response pair, so gw needs a probe reply |
| OCI flexible LB | 1 free, 10 Mbps, HTTP/HTTPS/TCP/gRPC | ❌ UDP · ✅ HTTP directory | 10 Mbps cap |
| OCI egress / public IPs | 10 TB/mo egress; reserved public IPs 50/region, no listed price | ✅ | IP price not on a current price list |
| OCI E2.1.Micro ×2 | 2 x86 VMs, 1/8 OCPU, 1 GB, 50 Mbps each | ⚠️ extra node/gw (x86) | Separate build target (x86_64) |
| Fly.io Free plan | $5/mo usage (with card), ≤3 Machines, **no dedicated IPv4** | ❌ public UDP | UDP needs a dedicated IPv4 |
| GCP e2-micro | 1 x86 VM/mo in us-west1/central1/east1 | ⚠️ remote test node | 1 GB/mo NA egress on the free-tier page |
| AWS Free plan (post-2025-07-15) | $100 (+$100 earnable) credits, ≤6 months; t4g.micro/small are arm64 | ⚠️ temporary | Account closes after 6 months; IPv4 is $0.005/h, charged against credits |
| Azure free account | 750 h/mo B1s / B2pts v2 (arm64) / B2ats v2, 12 months | ⚠️ temporary | Public IP and bandwidth costs UNVERIFIED |
| Agones | OSS, requires k8s 1.34–1.36; arm64 support is Alpha | ❌ at this size | k8s control plane uses up the 12 GB VMs |

---

### 1. Cloudflare

#### Tunnel (cloudflared), public hostnames
- Public-hostname ("published application") service types: HTTP, HTTPS, UNIX, TCP, SSH, RDP, SMB, HTTP_STATUS, BASTION, HELLO_WORLD. **There is no UDP type.** TCP, SSH, RDP and SMB are streamed over WebSocket and need `cloudflared access …` on the end user's machine.
- For TCP/UDP apps, the docs route traffic "through a Spectrum application attached to a virtual network". That depends on Spectrum UDP (see below).
- A paid Access plan is not required to publish via Tunnel. Access seats are only needed for Access policies.
- Free/Pro/Business service-specific terms restrict serving video and large files over public hostnames.
- Fits x2: ✅ for HTTP dashboards and an HTTP gw-directory hosted on the VMs. ❌ for game UDP.
- Sources: [Tunnel routing, as of 2026-10-16](https://developers.cloudflare.com/tunnel/concepts/routing/) · [Published applications](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/routing-to-tunnel/)

#### Tunnel/Mesh, private networks (UDP)
- To reach private-network IPs, end users "must connect their device to Cloudflare and enroll in your Zero Trust organization", usually with the Cloudflare One (WARP) client.
- Cloudflare's own connector guide says Tunnel "proxies UDP one flow at a time, so it does not suit heavy or long-lived UDP traffic". It tells you to use **Cloudflare Mesh** (L3, UDP forwarded packet by packet, source IP preserved; beta) instead.
- Fits x2: ❌ for Unity game clients, which won't run WARP. Mesh could connect hub, node and gw across hosts, but Tailscale already does that.
- Sources: [Private networks, as of 2026-11-04](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/private-net/) · [Choose a connector, as of 2026-11-18](https://developers.cloudflare.com/cloudflare-one/networks/connectors/choose-a-connector/)

#### Spectrum
- Protocols by plan: **UDP is No on Free, Pro and Business, and a "Paid add-on" on Enterprise**. Free zones get no Spectrum at all. Pro/Business get only Minecraft/SSH (one app), RDP (Business) and one TCP Worker-origin app.
- Fits x2: ❌ at a $0 budget.
- Source: [Protocols per plan, as of 2026-11-19](https://developers.cloudflare.com/spectrum/protocols-per-plan/) · [Get started, as of 2026-11-19](https://developers.cloudflare.com/spectrum/get-started/)

#### Realtime / TURN
- SFU and TURN cost $0.05/GB egress. **The first 1,000 GB each month is free**, shared between SFU and TURN. TURN is also free when used with the SFU. It listens on 3478/udp (443/udp alternate).
- Relevance: TURN is a standards relay (RFC 5766 allocations) for WebRTC peers. Using it as x2's public UDP entry would mean the Unity client speaking TURN and gw holding allocations. That is a transport rewrite, and it gives no N-gw distribution. ❌ Not relevant.
- Sources: [Realtime pricing, as of 2026-09-22](https://developers.cloudflare.com/realtime/sfu/platform/pricing/) · [TURN service, as of 2026-09-25](https://developers.cloudflare.com/realtime/turn/)

#### Workers + KV / D1 / Durable Objects (HTTP gw-directory / matchmaking)
- Workers Free: **100,000 requests/day** and **10 ms CPU per invocation**. Workers Logs Free: 200k events/day with 3-day retention. Note that from 2026-12-01 Workers Logs moves to "Cloudflare Observability pricing".
- KV Free: 100k reads/day, **1,000 writes/day**, 1,000 deletes/day, 1,000 lists/day, 1 GB stored. Over the limit, operations fail with an error rather than being billed.
- D1 Free: 5M rows read/day, 100k rows written/day, 5 GB total, 10 databases.
- Durable Objects Free (SQLite-backed only): 100k requests/day, 13,000 GB-s/day, 5M rows read/day, 100k rows written/day, 5 GB total, 100 classes.
- Sizing: one gw heartbeating every 10 s makes 8,640 writes/day, which alone would blow the KV cap (1k/day). Keep the gw registry in a single Durable Object or in D1. 3 gw × 30 s ≈ 8.6k req/day leaves plenty of room for client lookups.
- Fits x2: ✅ for "client asks HTTPS → gets gw ip:port". Workers cannot probe UDP, so gws must push heartbeats.
- Sources: [Workers pricing (incl. KV, D1), as of 2026-11-18](https://developers.cloudflare.com/workers/platform/pricing/) · [DO pricing, as of 2026-11-13](https://developers.cloudflare.com/durable-objects/platform/pricing/) · [DO limits](https://developers.cloudflare.com/durable-objects/platform/limits/)

#### Access for dashboards (Grafana)
- Exposing Grafana with Tunnel and gating it with Access needs a Zero Trust org. The Free plan is widely cited as **$0 for up to 50 users**, but the official plans page renders client-side and I couldn't extract it. **UNVERIFIED** on a primary source.
- The docs confirm Zero Trust Free has 24 h log retention for Access logs.
- Sources: [ZT plans page (JS-rendered)](https://www.cloudflare.com/plans/zero-trust-services/) · [ZT log retention](https://developers.cloudflare.com/cloudflare-one/insights/logs/)

#### R2
- Free (Standard class only): 10 GB-month, 1M Class A ops, 10M Class B ops per month. Egress is free.
- Fits x2: ✅ for release artifacts and log/backup archives. It isn't needed for scp-style deploys.
- Source: [R2 pricing, as of 2026-10-30](https://developers.cloudflare.com/r2/pricing/)

### 2. Tailscale
- **Funnel** proxies TCP from public relays. It works only over TLS, listens only on ports **443, 8443 and 10000**, has non-configurable bandwidth limits, and supports `--tcp`/`--tls-terminated-tcp` forwarders plus the PROXY protocol. It has **no UDP**. Funnel is still beta and available on all plans. ❌ for game traffic.
- **Personal (free)** plan: up to **6 users**, unlimited user devices, up to 3 ACL groups, **50 tagged resources**, **1,000 min/month of ephemeral resources**. An ephemeral device present for more than 4 h counts as a tagged resource instead.
  - Impact: every x2 VM (`tag:server`) is a tagged resource, and every `tailscale/github-action` CI run (`tag:ci`, ephemeral) burns those minutes. At ~5 min per deploy job that is about 200 deploys/month. Extra minutes are "contact sales"; extra tagged resources cost $1/mo each.
- Cross-host hub/node/gw: the WireGuard L3 mesh carries the custom UDP natively, which is the current setup ✅.
- Subnet routers and app connectors are irrelevant because every VM runs tailscaled itself. **Tailscale Serve** (tailnet-only HTTPS) covers private Grafana with no new vendor.
- Sources: [Funnel, last validated 2026-01-20](https://tailscale.com/kb/1223/funnel) · [funnel CLI](https://tailscale.com/docs/reference/tailscale-cli/funnel) · [Pricing (no page date, fetched 2026-12-01)](https://tailscale.com/pricing)

### 3. OCI Always Free networking (ap-tokyo-1 tenancy)
- **Network Load Balancer**: "As part of your Always Free resources, you get one Network Load Balancer". It allows 50 listeners, 50 backend sets, 512 backends per set and 1,024 backends total. The overview states "Network load balancers are Always Free tier".
  - L4 pass-through for **TCP/UDP/ICMP**, plus an L3 IP listener.
  - Health-check protocols: HTTP, HTTPS, TCP, **UDP**, DNS. A UDP check "send[s] a single request to the backend server and match[es] the response". Request and response data are base64 and **required for UDP**, so gw needs a tiny probe→pong handler.
  - Backend set "Preserve source" keeps the original client IP and port all the way to the backend. It is forced on for L3IP listeners.
  - Policies: 5-tuple hash, among others (3-tuple and 2-tuple). 5-tuple keeps a client's UDP flow pinned to one gw while its source port is stable. Backends can sit in private subnets, which fits the no-public-IP VMs.
  - Fits x2: ✅✅ This is the only $0 public UDP entry point that also spreads load across N gw.
- **Flexible Load Balancer**: one Always Free, min/max **10 Mbps**, 16 listeners, 1,024 backends. Protocols are HTTP/HTTPS/TCP/gRPC with no UDP (per the NLB-vs-LB comparison). Use it only for an HTTP directory or dashboards.
- **Public IPs**: reserved public IPs are capped at **50 per region** (Pay As You Go or Trial). No current OCI price list shows a charge for them; Oracle's own (old) posts say there is no charge. The free price is **UNVERIFIED** on a current price list. Always Free compute VNICs include one public IP.
- **Egress**: "10 TB per month of outbound data transfer" free. Free-Tier-only tenancies are limited to 2 VCNs.
- **Extra compute**: besides A1 (3,000 OCPU-h + 18,000 GB-h, already fully used), you get up to **2 × VM.Standard.E2.1.Micro**: AMD x86_64, 1/8 OCPU, 1 GB RAM, 50 Mbps. These could host another gw or node, but need an x86_64 build. Idle Always Free instances may be reclaimed.
- Sources: [Always Free resources, as of 2026-06-12](https://docs.oracle.com/en-us/iaas/Content/FreeTier/freetier_topic-Always_Free_Resources.htm) · [NLB overview, as of 2025-06-25](https://docs.oracle.com/en-us/iaas/Content/NetworkLoadBalancer/overview.htm) · [NLB backend set & health check, as of 2026-05-22](https://docs.oracle.com/en-us/iaas/Content/NetworkLoadBalancer/BackendSets/create-backend-set.htm) · [Health check policies](https://docs.oracle.com/en-us/iaas/Content/NetworkLoadBalancer/HealthCheckPolicies/health-check-policy-management.htm) · [Public IPs](https://docs.oracle.com/en-us/iaas/Content/Network/Tasks/managingpublicIPs.htm) · [Service limits](https://docs.oracle.com/en-us/iaas/Content/General/Concepts/servicelimits.htm)

### 4. Other hosts for extra gw/node instances

#### Fly.io
- Free plan, which every new account starts on: $1 one-time credit without a card (expires after 7 days), or **$5 usage/month with a card**. Up to **3 Machines**, no performance Machines. **Dedicated IPv4 is not available on Free.**
- UDP: "You need a dedicated IPv4 address. You can't use a shared IPv4 address or an IPv6 address for UDP." There is no per-flow UDP load balancing; one Machine per region gets all the packets. UDP **does** work over Fly's private IPv6 (6PN).
- Fits x2: ❌ public UDP on Free. Using it as a remote node would require running Tailscale inside the Machine. Architecture: x86_64 (**UNVERIFIED**, no arm64 option found in docs).
- Sources: [Free plan, as of 2026-11-22](https://docs.fly.io/about/free-plan) · [UDP & TCP, as of 2026-11-04](https://docs.fly.io/networking/udp-and-tcp)

#### Google Cloud
- Always Free: 1 non-preemptible **e2-micro** per month (x86, time-based) in us-west1, us-central1 or us-east1, plus 30 GB-month pd-standard. The free-tier page lists **1 GB/month** outbound from North America.
- The VPC pricing page says IPs on standard VMs "are offered with a free tier" (exact amount not extracted, **UNVERIFIED**). UDP ingress works with ordinary VPC firewall rules (standard).
- Fits x2: ⚠️ for a US-region remote node or gw latency test. The x86 build and the 1 GB egress make it useless for real client traffic.
- Sources: [Free cloud features, last updated 2026-11-13](https://cloud.google.com/free/docs/free-cloud-features) · [VPC network pricing](https://cloud.google.com/vpc/network-pricing)

#### AWS
- New accounts (the credit model since 2025-07-15): $100 sign-up credit plus up to $100 earned. "Your Free Tier lasts for 6 months … or when your credits are used up". Eligible types include **t4g.micro/small and t9g.micro/small (arm64 Graviton)**, plus t3/t8i/c7i-flex/m7i-flex.
- Public IPv4 costs **$0.005/h** in use, about $3.60/mo, paid from credits. UDP inbound is allowed via security groups (standard).
- Fits x2: ⚠️ for a temporary arm64 multi-region test only. Not $0 long-term.
- Sources: [EC2 Free Tier usage (no page date, fetched 2026-12-01)](https://docs.aws.amazon.com/AWSEC2/latest/UserGuide/ec2-free-tier-usage.html) · [AWS Free Tier](https://aws.amazon.com/free/) · [VPC pricing (IPv4)](https://aws.amazon.com/vpc/pricing/)

#### Azure
- Free account: $200 credit for the first 30 days, then 12 months of **750 h/month of B1s, B2pts v2 (Arm64) and B2ats v2 (AMD)**. It's unclear whether the 750 h is pooled or per size.
- Public IP and bandwidth free amounts are **UNVERIFIED** (the free-services list is JS-rendered). UDP inbound is allowed via NSG (standard).
- Fits x2: ⚠️ a B2pts v2 arm64 box is a workable 12-month remote node. Card required.
- Sources: [Create free services (Learn)](https://learn.microsoft.com/en-us/azure/cost-management-billing/manage/create-free-services) · [Azure free account](https://azure.microsoft.com/en-us/pricing/purchase-options/azure-account)

### 5. Agones (and Quilkin)
- Agones is "a library for hosting, running and scaling dedicated game servers on Kubernetes". It requires a k8s cluster (tested on 1.34–1.36). The current release is v1.62.0 (2026-11-04), and **linux/arm64 support is Alpha**.
- At x2's size (2 VMs, 4 OCPU / 24 GB total, a handful of processes) its benefits don't pay for the cost:
  - k8s plus controllers would take a large share of the 12 GB VMs.
  - x2's hub/node is a static topology, not per-match ephemeral servers, which is what GameServerAllocation is for.
  - The same "N instances" property comes from systemd templates (`node@`, `gw@`) plus a directory.
- **Quilkin** (googleforgames, Rust, v2026.10.4) is a non-transparent UDP proxy for game servers. It is a self-hosted option if you ever want one public UDP endpoint routing to N gw by token instead of using the OCI NLB. It also runs without k8s.
- Sources: [Agones docs](https://agones.dev/site/docs/) · [Agones install requirements](https://agones.dev/site/docs/installation/) · [Agones releases](https://github.com/googleforgames/agones/releases) · [Quilkin repo](https://github.com/googleforgames/quilkin)

---

### What I'd pick for x2 and why (opinion)
- **Public UDP ingress:** the OCI Always Free **Network Load Balancer** (UDP listener on 9003, 5-tuple hash, preserve source, UDP health check against a small gw ping→pong). It is free, it has UDP health checks, and it hits N gw on the private VMs.
- **Directory, if clients should pick a gw directly:** a Cloudflare Worker with one Durable Object as the gw registry, fed by gw heartbeats every ~30 s (not KV, because of the 1k writes/day cap).
- **hub/node/gw across hosts and private Grafana:** keep Tailscale (Serve, not Funnel). Budget the 1,000 ephemeral CI minutes and the 50 tagged resources.
- **Skip** Spectrum, TURN, Fly Free and Agones. Treat GCP/AWS/Azure VMs only as short-lived remote-node experiments; AWS and Azure expire.
