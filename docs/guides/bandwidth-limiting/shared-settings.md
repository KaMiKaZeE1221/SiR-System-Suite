# Shared settings

[All guides](../README.md) · [Overview](README.md) · [FQ-CoDel](fq-codel.md) · [FQ-PIE](fq-pie.md) · [Fair queueing](fair-queueing.md) · [Token bucket](token-bucket.md) · [Policing](policing.md) · **Shared settings**

These settings do the same thing in every type that has them. Each type still remembers its own value.

| Setting | FQ-CoDel | FQ-PIE | Fair queueing | Token bucket |
| --- | :---: | :---: | :---: | :---: |
| [Turn size](#turn-size) | ✓ | ✓ | ✓ | |
| [Burst size](#burst-size) | ✓ | ✓ | ✓ | ✓ |
| [Queue size](#queue-size) | ✓ | ✓ | ✓ | ✓ |
| [Share by remote address](#share-by-remote-address) | ✓ | ✓ | ✓ | |
| [Mark instead of drop (ECN)](#mark-instead-of-drop-ecn) | ✓ | ✓ | | |

Policing has one setting, which is explained in [its own guide](policing.md#burst-allowance).

## Turn size

How much each connection may send when it is its turn. One full-size packet is 1514 bytes, which is the usual choice.

- **Smaller:** favours connections with small packets, such as games and calls.
- **Larger:** a little less work for the processor on very fast limits.

Most people never need to change it.

| Type | Low latency | Balanced | Maximum throughput | Allowed |
| --- | --- | --- | --- | --- |
| FQ-CoDel | 1514 bytes | 1514 bytes | 1514 bytes | 300 to 65536 bytes |
| FQ-PIE | 1514 bytes | 1514 bytes | 1514 bytes | 300 to 65536 bytes |
| Fair queueing | 1514 bytes | 1514 bytes | 1514 bytes | 300 to 65536 bytes |

## Burst size

How much traffic may leave in one go. It is measured as time: 5 ms means "as much as the limit allows in 5 ms".

- **Smaller:** smoother, and keeps delay down.
- **Larger:** a little less work for the processor, and helps very fast limits reach full speed.

| Type | Low latency | Balanced | Maximum throughput | Allowed |
| --- | --- | --- | --- | --- |
| FQ-CoDel | 2 ms | 5 ms | 10 ms | 1 to 50 ms |
| FQ-PIE | 2 ms | 5 ms | 10 ms | 1 to 50 ms |
| Fair queueing | 2 ms | 5 ms | 10 ms | 1 to 50 ms |
| Token bucket | 5 ms | 10 ms | 25 ms | 1 to 50 ms |

## Queue size

How much traffic may wait before packets are dropped because there is no room. It is also measured as time: with 500 ms, a full queue takes half a second to empty.

- **Smaller:** delay can never get very long, but packets are dropped sooner.
- **Larger:** rides out bursts, but lets a long wait build up. That is known as **bufferbloat**: everything feels slow although the connection is fast.

| Type | Low latency | Balanced | Maximum throughput | Allowed |
| --- | --- | --- | --- | --- |
| FQ-CoDel | 500 ms | 2000 ms | 4000 ms | 20 to 10000 ms |
| FQ-PIE | 500 ms | 2000 ms | 4000 ms | 20 to 10000 ms |
| Fair queueing | 200 ms | 500 ms | 2000 ms | 20 to 10000 ms |
| Token bucket | 100 ms | 300 ms | 1000 ms | 20 to 10000 ms |

FQ-CoDel and FQ-PIE can afford a large queue, because they keep the wait down in other ways. For the other two types, this setting is what decides the longest wait.

## Share by remote address

Normally every *connection* gets an equal share. A download manager that opens 16 connections then gets 16 shares, and your video call gets one. With this on, all connections to the same server count as one.

- **On:** an app cannot win by opening many connections to one server.
- **Off:** every connection counts separately.

It works per server, not per app. A torrent client that talks to 50 different addresses still gets 50 shares, so give such an app its own limit.

It is **off** in every profile.

## Mark instead of drop (ECN)

Normally a download is slowed down by dropping one of its packets, which then has to be sent again. With this on, SiR puts a mark on the packet, which means "please slow down". Nothing is lost.

- It works only for connections where both your PC and the server support ECN. For all others, packets are still dropped as usual.
- When the whole queue is full, packets are dropped either way.
- It helps downloads more than uploads, because an upload's mark has to travel to the server and back first.

It is **off** in every profile. Turning it on is safe to try.

ECN stands for *Explicit Congestion Notification*.

---

**Next:** [How the packet engine works](advanced/packet-engine.md) · [Testing and tuning](advanced/testing-and-tuning.md) · [Back to the overview](README.md)
