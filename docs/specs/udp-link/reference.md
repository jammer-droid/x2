# UDP Link Reference (`src/net.rs`, `src/net/udp*`)

Agent reference data for the current `net::udp` implementation. All multi-byte integers on the wire are **big-endian**.

## 1. Common Datagram Format & Packet Types (`src/net/udp/packet.rs`)

### Common Envelope

`[crc32: u32][type: u8][body...]` (`CRC_LEN = 4`, `MAX_PACKET_SIZE = 1200`).

- `crc32`: `crc32fast::Hasher` computed over `PROTOCOL_ID.to_be_bytes()` followed by `[type][body]`.
- `PROTOCOL_ID`: `0x7832_0000_0000_0001` (`u64`, never transmitted on wire).
- Validation order: CRC32 is verified before inspecting `type`; mismatch drops the datagram silently.

### Packet Types

| `type` | Name | Wire Layout (after `crc32: u32`) | Header Size (excl. CRC) | Length & Validation Constraints |
| --- | --- | --- | --- | --- |
| `0` | `Data` | `[0: u8][token: u64][seq: u16][ack: u16][ack_bits: u32]` + 0..N msgs | `17` B (`PACKET_HEADER_LEN`) | 0 msgs = ack-only (21 B total). Each msg: `[channel: u8][len: u16][body]` (`MSG_HEADER_LEN = 3`). `channel`: `0=Ordered`, `1=Unordered`, `2=Unreliable`. `Ordered`/`Unordered` body: `[msg_id: u16][payload]` (`MSG_ID_LEN = 2`, `len >= 2`). `Unreliable` body: `[payload]`. Payload sum `<= MAX_BATCH_BYTES (1179)`, max `MAX_MSGS_PER_PACKET (393)`. Unreceived initial ACK: `ack = u16::MAX`, `ack_bits = 0`. |
| `1` | `Control::Request` | `[1: u8][client_salt: u64][zero padding]` | — | Exact datagram length `PADDED_LEN = 1024` (`PADDED_BODY_LEN = 1019` after CRC+type). Padding bytes ignored on decode; exact length enforced. |
| `2` | `Control::Challenge` | `[2: u8][client_salt: u64][server_salt: u64]` | `17` B | Exact datagram length 21 B. |
| `3` | `Control::Response` | `[3: u8][client_salt: u64][server_salt: u64][zero padding]` | — | Exact datagram length `PADDED_LEN = 1024`. Padding bytes ignored on decode; exact length enforced. |
| `4` | `Control::Accept` | `[4: u8][token: u64]` | `9` B | Exact datagram length 13 B. |
| `5` | `Control::Disconnect` | `[5: u8][token: u64]` | `9` B | Exact datagram length 13 B. |
| `6` | `Slice` | `[6: u8][token: u64][chunk_id: u16][slice_id: u16][num_slices: u16][slice]` | `15` B (`SLICE_HEADER_LEN`) | `1 <= num_slices <= MAX_SLICES (888)`, `slice_id < num_slices`. Non-last slice: exact `SLICE_LEN (1181)` B. Last slice: `<= SLICE_LEN`. `(num_slices - 1) * SLICE_LEN + last_len <= MAX_LARGE_LEN`. |
| `7` | `SliceAck` | `[7: u8][token: u64][chunk_id: u16][received: ceil(num_slices/8) B]` | `11` B (`SLICE_ACK_HEADER_LEN`) | Bitfield LSB-first: slice `i` is byte `i / 8`, bit `i % 8`. Max bitfield 111 B for 888 slices. |
| `8` | `Fragment` | `[8: u8][token: u64][group: u16][index: u8][count: u8][data]` | `13` B (`FRAGMENT_HEADER_LEN`) | `1 <= count <= MAX_FRAGMENTS (4)`, `index < count`. Non-last fragment: exact `FRAGMENT_LEN (1183)` B. Last fragment: `<= FRAGMENT_LEN`. Total `<= MAX_FRAGMENT_LEN`. |

## 2. Constants & Invariants

### Size & Batch Limits

| Constant | Value | Location | Notes |
| --- | --- | --- | --- |
| `MAX_PACKET_SIZE` | `1200` B | `src/net/udp.rs` | Datagram ceiling (IPv6-safe MTU margin). |
| `MAX_MESSAGE_LEN` | `1174` B | `src/net.rs` | `1200 - 4(crc) - 17(hdr) - 3(msg_hdr) - 2(msg_id)`. Applies to `Ordered`, `Unordered`, `Unreliable`. |
| `MAX_LARGE_LEN` | `1024 * 1024` (1 MiB) | `src/net.rs` | Applies to `Large` (matches TCP `MAX_FRAME_LEN`). |
| `MAX_FRAGMENT_LEN` | `4 * 1024` (4 KiB) | `src/net.rs` | Applies to `Fragment`. |
| `MAX_BATCH_BYTES` | `1179` B | `src/net/udp/packet.rs` | `MAX_PACKET_SIZE - CRC_LEN - PACKET_HEADER_LEN`. |
| `MAX_MSGS_PER_PACKET` | `393` | `src/net/udp/packet.rs` | `MAX_BATCH_BYTES / MSG_HEADER_LEN` (empty `Unreliable` msgs). |
| `MAX_EVENT_BATCH` | `1024` | `src/net.rs` | `net::batch` cap; `> MAX_MSGS_PER_PACKET` so one datagram is not split across flushes. |
| `SLICE_LEN` / `MAX_SLICES` | `1181` B / `888` | `src/net/udp/packet.rs` | `MAX_LARGE_LEN.div_ceil(SLICE_LEN)`. |
| `FRAGMENT_LEN` / `MAX_FRAGMENTS` | `1183` B / `4` | `src/net/udp/packet.rs` | `MAX_FRAGMENT_LEN.div_ceil(FRAGMENT_LEN)`. |

### Handshake, Session & Socket Constants

| Constant / Parameter | Value | Location | Notes |
| --- | --- | --- | --- |
| `PADDED_LEN` | `1024` B | `src/net/udp/packet.rs` | Fixed length for `Request` and `Response`. |
| `EPOCH_LEN` | `5s` | `src/net/udp.rs` | `server_salt = secret.hash_one((epoch, addr, client_salt))`; server accepts `epoch` or `epoch - 1` (5–10 s window). |
| `token` | `client_salt ^ server_salt` | `src/net/udp.rs` | Checked against `Peer.token` before updating `last_seen`. |
| `DISCONNECT_REPEAT` | `10` | `src/net/udp.rs` | Back-to-back `Disconnect` datagrams on timeout, retries exceeded, or shutdown. |
| `MAX_CLIENTS` (`max_peers`) | `1024` (`gw`), `None` (`hub`) | `src/bin/gw.rs`, `src/bin/hub/main.rs` | Drops new `Response` when `existing.is_none() && peers.len() >= max`; same-addr replace (`Replaced`) and `Accept` retransmit (same `token`) bypass cap. |
| Caller `timeout` / `tick_interval` | `10s` / `50ms` | `gw.rs`, `hub/main.rs`, `node.rs`, `client.rs` | Data tick sends ack-only packet when idle (heartbeat). |
| `RCVBUF` | `4 * 1024 * 1024` (4 MiB) | `src/net/udp/rcvbuf.rs` | Unix `SO_RCVBUF` (Linux requests `RCVBUF / 2` because kernel doubles it; warns if capped by `net.core.rmem_max`). |
| `CHUNK` | `64 * 1024` (64 KiB) | `src/net/udp.rs` | Slab size for `recv_buf`/`send_buf` `BytesMut`. |
| `SENDMMSG_BATCH` / `RECVMMSG_BATCH` | `64` / `64` | `src/net/udp.rs` | Linux batch I/O (`MSG_TRUNC` dropped); non-Linux falls back to single `send_to`/`recv_buf_from`. |

### `DataLink` Reliability, ACK & RTT Invariants (`ack.rs`, `channel.rs`, `peer.rs`)

- **Wrap-around comparison**: `util::seq_gt(a, b) = (a.wrapping_sub(b) as i16) > 0`; distance `0` and `32768` are ignored.
- **32-bit ACK window**: `RecvAckState` tracks `latest: u16` and `bits: u32` (`latest - 1` .. `latest - 32`).
- **`ACK_EVERY = 16`**: if `latest` advances by `>= 16` since last header sent, emits an ack-only packet immediately; if a single jump exceeds `16`, emits the pre-jump ACK first before advancing.
- **RTT / RTO (`RttEstimator`)**: `INITIAL_RTO = 150ms`, `MIN_RTO = 50ms`, `MAX_RTO = 1s`. EWMA `srtt = 0.9 * prev + 0.1 * sample`; `rto() = (srtt * 2).clamp(MIN_RTO, MAX_RTO)`. Updated only on direct `header.ack` matches (not `ack_bits`).
- **Retransmission (`Reliable`)**: `MAX_RETRIES = 13`; backoff interval `min(rto * 2^retries, MAX_RTO)`. Exceeding `MAX_RETRIES` disconnects with `DisconnectReason::RetriesExceeded`.
- **Packet fill order**: `[Ordered, Unordered, Unreliable]`.
- **N:M ACK mapping**: `SendAckState::sent_packets` retains a packet entry while at least one contained message is still pending (`forget` clears completed entries).
- **Receive windows (`RecvWindow`)**: `Ordered` (`hold = true`) buffers out-of-order payloads until `next` arrives; `Unordered` (`hold = false`) delivers immediately and stores empty `Bytes` in `ahead` for dedup.

### `LargeLink` & `FragmentLink` Invariants (`large.rs`, `fragment.rs`)

- **`LargeLink`**:
  - `LARGE_TICK = 10ms` (`MissedTickBehavior::Skip`), `SLICE_BUDGET = 32` slices/tick (~3.78 MB/s steady state), `BURST_CAP = 128` slices (idle ticks accumulate `SLICE_BUDGET` credit up to `BURST_CAP`), `ACK_BUDGET = 256` slices/tick.
  - One in-flight chunk at a time; emits `Event::LargeAcked` in order when all slices of a chunk are ACKed.
  - Separate `RttEstimator` (`INITIAL_RTO`/`MIN_RTO`/`MAX_RTO`); samples max RTT among newly ACKed non-resent slices (`!resent[i]`).
  - No `MAX_RETRIES` cap; dead peers are closed by peer `timeout`.
  - Receiver keeps the previous chunk's all-true `received` vector until the first slice of `chunk_id + 1` arrives to re-ACK `chunk_id - 1` if the final `SliceAck` was lost.
- **`FragmentLink`**:
  - Polled on Data tick and app `flush()` immediately after `DataLink::poll`.
  - Receiver holds one `Assembling` `group: u16`; drops older groups, resets on newer group, ignores duplicate `index` or mismatched `count`.

### Interface Guarantees (`src/net.rs`)

- `PeerSender` validates `max_len(channel)` at entry (`Err(Error::TooLarge)` without queueing).
- Per-peer event ordering: `Connected` → `Message` / `LargeAcked` → `Disconnected`.
- `send_with_head(channel, head, payload)`: `DataLink` writes `head` and `payload` sequentially during packet assembly; TCP/`Large`/`Fragment` concatenate via `joined()`.
- `send_many(Arc<[(Channel, Bytes)]>)`: validates all entries before sending a single `Out::SendMany`.
- `Peer.unflushed`: `Out::Flush` skips `DataLink`/`FragmentLink` poll when no new non-`Large` message arrived since last poll.

## 3. Prometheus Metrics (11 total)

`link` label values set by binaries: `"client"`, `"hub"`, `"gw"`, `"node"`.

| Metric | Type | Labels | Source & Conditions |
| --- | --- | --- | --- |
| `datagrams_sent_total` | Counter | `link` | `src/net/udp.rs` — every datagram sent |
| `datagrams_received_total` | Counter | `link` | `src/net/udp.rs` — every datagram received |
| `disconnects_total` | Counter | `link`, `reason` | `src/net/udp.rs` — pre-registered for all 6 `DisconnectReason` values |
| `responses_refused_total` | Counter | `link` | `src/net/udp.rs` — `serve` only (pre-registered); `Response` dropped by `max_peers` |
| `send_queue_len` | Gauge | `link` | `src/net/udp.rs` — `serve` only; `out_rx.len()` sampled each Data tick |
| `retransmits_total` | Counter | `link`, `channel` | `src/net/udp/peer.rs` — `channel` in `{Ordered, Unordered, Large}` |
| `data_packets_sent_total` | Counter | `link` | `src/net/udp/peer.rs` — message-bearing `Data` packets only (excludes ack-only) |
| `data_packet_bytes_sent_total` | Counter | `link` | `src/net/udp/peer.rs` — byte total of message-bearing `Data` packets |
| `rcvbuf_bytes` | Gauge | `link` | `src/net/udp/rcvbuf.rs` — Linux only; `SO_MEMINFO` on Data tick |
| `rcvbuf_drops_total` | Counter | `link` | `src/net/udp/rcvbuf.rs` — Linux only; `SO_MEMINFO` `SK_MEMINFO_DROPS` via `.absolute()` |
| `rcvbuf_peak_bytes` | Gauge | `link` | `src/net/udp/rcvbuf.rs` — Linux + Cargo feature `rcvbuf-peak` only; 1 s peak of `SK_MEMINFO_RMEM_ALLOC` |

## 4. Core Types & Module Mapping

| Module | Key Types / Functions | Responsibility |
| --- | --- | --- |
| `src/net.rs` | `Event`, `PeerSender`, `Channel`, `DisconnectReason`, `PeerId`, `batch` | Transport-agnostic API, entry-point size checks, `send_with_head`, `send_many` |
| `src/net/udp.rs` | `bind`, `serve`, `connect`, `Out`, `Socket`, `Disconnects`, `sendmmsg`/`recvmmsg` | Async socket loop, 4-step stateless handshake, peer lifecycle, batch I/O |
| `src/net/udp/packet.rs` | `Packet`, `PacketHeader`, `Control`, `Msg`, `MsgChannel`, `Slice`, `SliceBits`, `Fragment` | Wire codec, `PROTOCOL_ID` CRC32, packet bounds validation |
| `src/net/udp/peer.rs` | `PeerTable`, `Peer`, `DataLink`, `LinkCounters` | Per-peer composition (`DataLink` + `LargeLink` + `FragmentLink`), `token`, timeout, `unflushed` |
| `src/net/udp/ack.rs` | `RecvAckState`, `SendAckState`, `RttEstimator` | 32-bit ACK window, `ACK_EVERY` early ACK, N:M packet-to-msg ACK tracking, EWMA RTT/RTO |
| `src/net/udp/channel.rs` | `Chan`, `Reliable`, `Unreliable`, `RecvWindow` | Per-channel `msg_id`, exponential backoff, ordered hold / unordered dedup |
| `src/net/udp/large.rs` | `LargeLink`, `ChunkSender`, `ChunkReceiver` | Independent `LARGE_TICK` paced slice transfer, burst credit, `SliceAck` RTT/RTO |
| `src/net/udp/fragment.rs` | `FragmentLink`, `Assembling` | Unreliable multi-packet fragmentation and latest-`group` reassembly |
| `src/net/udp/rcvbuf.rs` | `enlarge`, `Rcvbuf` | 4 MiB `SO_RCVBUF` sizing (Unix) and Linux `SO_MEMINFO` metrics |
| `src/proto/x2.heads.rs` | `encode_head` (generated by `tools/protogen`) | Envelope head encoding for `Update`, `EntityState`, `FromClient`, `ToClient`, `ToClients` |
