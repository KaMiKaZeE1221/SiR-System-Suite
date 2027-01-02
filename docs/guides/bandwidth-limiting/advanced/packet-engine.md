# How the packet engine works

[All guides](../../README.md) · [Overview](../README.md) · **Packet engine** · [FQ-CoDel](fq-codel.md) · [FQ-PIE](fq-pie.md) · [Fair queueing](fair-queueing.md) · [Token bucket](token-bucket.md) · [Policing](policing.md) · [Testing and tuning](testing-and-tuning.md)

*Advanced document. For the plain version, read the [overview](../README.md).*

**Contents:** [Path of a packet](#path-of-a-packet) · [What is limited](#what-is-limited) · [Two stages](#two-stages) · [Limiting downloads](#limiting-downloads) · [Large packets](#large-packets) · [Timing](#timing) · [Queue limits](#queue-limits) · [Reading the panel](#reading-the-panel) · [Source code](#source-code)

## Path of a packet

`PulseNetworkEngine.exe` uses the signed [WinDivert](https://github.com/basil00/WinDivert) 2.2.2 driver to take packets out of the Windows network stack, hold them if needed, and put them back.

```mermaid
flowchart LR
    A[Packet] --> B{Has a limit?}
    B -- no --> Z[Stays in Windows]
    B -- yes --> C{Allowance left and<br/>nothing waiting?}
    C -- yes --> S[Sent straight on]
    C -- no --> D{Limiting type}
    D -- Policing --> X[Dropped]
    D -- all others --> Q[Queue]
    Q --> T[Sent when it is due]
    Q -. too much waiting .-> X
```

The *sent straight on* path matters most in practice: while traffic stays below the limit, no packet has to wait, whichever type is chosen.

## What is limited

- TCP and UDP, over IPv4 and IPv6. ICMP, including ordinary pings, and loopback traffic are never touched.
- With **per-app limits only**, the driver's filter lists just the local ports of the limited apps. Other apps' packets never leave the kernel.
- With a **global limit**, all TCP and UDP traffic in the limited direction passes through the engine. If the local network is left out, local addresses are excluded in the filter itself.
- With a **VPN**, the same data crosses your PC twice. Only the encrypted side counts toward the global limit. Most VPNs send everything through one connection, so to the engine all of it is a single connection, and taking turns cannot help the traffic inside it.
- Sizes are counted as IP packets, headers included. Speed tests usually count only the data inside, so they report a few per cent less than the limit.

## Two stages

An app with its own limit passes two limiters when a global limit is set:

```mermaid
flowchart LR
    G[Limited app] --> L1[App limit] --> L2[Global limit] --> N[Network]
    O[Every other app] --> L2
```

Upload and download have separate limiters in both stages. All of them use the same limiting type and settings.

## Limiting downloads

An upload is held back before it leaves, so nothing is wasted. A download is different: by the time a packet reaches the engine, it has already crossed your internet connection. Holding or dropping it cannot win that capacity back. What it does is make the *sender* slow down, because TCP and QUIC adapt to delay and loss.

Two things follow from this:

- **Set a download limit below the real line speed.** Otherwise the queue forms at your provider, where SiR has no say.
- **Every dropped packet has to be downloaded again.** That is why SiR's FQ-CoDel waits for seconds before it drops, where a router waits 100 ms.

## Large packets

Windows often handles data in blocks of up to 64 KB and splits or joins them at the network card. The engine can therefore see one 64 KB "packet" where the wire carries over 40. This affects slow limits most:

- At 1 Mbps, one 64 KB block takes about half a second.
- An empty queue always accepts one block, even if it is larger than the queue size.
- A turn or an allowance may go below zero for such a block. The connection pays it back before it may send again.

## Timing

- Each limiter keeps the time at which its next packet is due. It may run ahead of that by at most the [burst size](../shared-settings.md#burst-size).
- When a limiter starts to queue, it first gathers packets for 0.2 to 1 ms (a tenth of the burst size, within those bounds) so that they can be sent together.
- Up to 128 packets are sent per batch.
- Windows' 1 ms timer resolution is requested only while packets wait, and given back after one quiet second.

## Queue limits

The [queue size](../shared-settings.md#queue-size) is converted to bytes: `limit in bytes per second × queue size in seconds`. There are fixed bounds around it:

| Bound | Value |
| --- | --- |
| Smallest queue | 6,000 bytes (four full packets) |
| Largest queue per limiter and direction | 32 MB |
| All queues together | 128 MB |

At high speed the 32 MB bound takes over. A 1 Gbps limit moves 125 MB per second, so its queue never holds more than about 270 ms, whatever the setting says.

When a queue is full, room is made by dropping the newest packet of the connection with the most bytes waiting. If that is the connection the new packet belongs to, the new packet is dropped. Token bucket has a single queue, so there it is always the new packet.

## Reading the panel

The packet engine panel on the Network Control page shows these values. They restart at zero with the engine.

| Value | What it counts |
| --- | --- |
| **Sent straight on** | Passed without waiting |
| **Held back first** | Put in a queue. With two stages, a packet can count twice |
| **Dropped to cut delay** | Dropped on purpose by FQ-CoDel or FQ-PIE, and everything policing drops |
| **Marked instead (ECN)** | Marked when it would otherwise have been dropped |
| **Dropped, queue full** | Did not fit |
| **Longest wait** | The age of the oldest packet waiting |

Many *queue full* drops with FQ-CoDel or FQ-PIE mean that the queue size is small for your traffic. With fair queueing and token bucket they are normal, because that is the only way those types slow a sender down.

## Source code

The engine is one C++ file: [`native/network-engine/PulseNetworkEngine.cpp`](../../../../native/network-engine/PulseNetworkEngine.cpp). Its tests, which run without the driver, are in [`tests/engine_tests.cpp`](../../../../native/network-engine/tests/engine_tests.cpp). The app's settings, ranges and profiles are in [`crates/taskmgr/src/shaping.rs`](../../../../crates/taskmgr/src/shaping.rs).

---

**Next:** [Testing and tuning](testing-and-tuning.md) · [Back to the overview](../README.md)
