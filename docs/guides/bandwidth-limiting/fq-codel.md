# FQ-CoDel

[All guides](../README.md) · [Overview](README.md) · **FQ-CoDel** · [FQ-PIE](fq-pie.md) · [Fair queueing](fair-queueing.md) · [Token bucket](token-bucket.md) · [Policing](policing.md) · [Shared settings](shared-settings.md)

**In short:** every connection takes turns, and a download that keeps the line waiting too long loses a packet now and then so that it slows down. This is the standard type and the best choice for most people.

The name stands for *Fair Queueing with Controlled Delay*.

## How it works

1. Each connection gets its own queue, and the queues take turns. A game or call with a few small packets gets through quickly, even next to a huge download.
2. SiR watches how long packets wait in each queue. A short wait is fine.
3. If one queue stays slow for a while, SiR drops a single packet from it. The sender notices, and slows down a little.
4. If that is not enough, more drops follow, closer and closer together, until the wait is short again.

![Delay rises, and after the reaction time a few packets are dropped](images/codel.svg)

| Good for | Less good for |
| --- | --- |
| Games, calls and browsing while something downloads | Squeezing out the last bit of download speed |
| The global bandwidth limit | |
| People who do not want to tune anything | |

## Settings

### Delay target

How long packets may wait without SiR doing anything about it.

- **Lower:** reacts to smaller delays.
- **Higher:** puts up with more waiting, for steadier speed.

| Low latency | Balanced | Maximum throughput | Allowed |
| --- | --- | --- | --- |
| 5 ms | 5 ms | 10 ms | 1 to 500 ms |

### Reaction time

How long the wait has to stay above the delay target before the first packet is dropped.

- **Shorter:** delay comes down sooner, but downloads lose more speed.
- **Longer:** short bursts are left alone and downloads stay faster.

| Low latency | Balanced | Maximum throughput | Allowed |
| --- | --- | --- | --- |
| 2000 ms | 5000 ms | 10000 ms | 20 to 30000 ms |

### Least time between drops

While the wait stays too long, drops come faster and faster. This is the shortest gap they may reach.

- **Shorter:** pushes harder against a download that will not slow down.
- **Longer:** protects download speed.

| Low latency | Balanced | Maximum throughput | Allowed |
| --- | --- | --- | --- |
| 1000 ms | 2500 ms | 5000 ms | 1 to 15000 ms |

### Settings it shares with other types

- [Turn size](shared-settings.md#turn-size)
- [Burst size](shared-settings.md#burst-size)
- [Queue size](shared-settings.md#queue-size)
- [Share by remote address](shared-settings.md#share-by-remote-address)
- [Mark instead of drop (ECN)](shared-settings.md#mark-instead-of-drop-ecn)

## Quick fixes

| What you notice | Try |
| --- | --- |
| Delay stays high during a big download | The **Low latency** profile, or a shorter **Reaction time** |
| Downloads run well below the limit | The **Maximum throughput** profile, or a longer **Reaction time** |
| One app with many connections takes most of the speed | **Share by remote address**, or give that app its own limit |

---

**Next:** [FQ-CoDel in depth](advanced/fq-codel.md) · [Testing and tuning](advanced/testing-and-tuning.md) · [Back to the overview](README.md)
