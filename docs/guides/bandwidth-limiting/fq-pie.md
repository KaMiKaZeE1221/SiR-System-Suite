# FQ-PIE

[All guides](../README.md) · [Overview](README.md) · [FQ-CoDel](fq-codel.md) · **FQ-PIE** · [Fair queueing](fair-queueing.md) · [Token bucket](token-bucket.md) · [Policing](policing.md) · [Shared settings](shared-settings.md)

**In short:** every connection takes turns, and the longer a connection's packets wait, the more likely one of them is dropped. It holds delay closer to its target than FQ-CoDel, and downloads may lose some speed for it.

The name stands for *Fair Queueing with Proportional Integral controller Enhanced*.

## How it works

Think of a thermostat. It measures how far the room is from the chosen temperature, and whether it is getting warmer or colder, and turns the heating up or down a little. FQ-PIE does the same with waiting time.

1. Each connection gets its own queue, and the queues take turns, just like in FQ-CoDel.
2. Many times a second, SiR looks at how long packets wait in a queue, and whether that is rising or falling.
3. From that it works out a **drop chance**. A long or growing wait raises it. A short wait lowers it.
4. Arriving packets are dropped at random with that chance, so senders slow down gradually.

![The drop chance follows the waiting time](images/pie.svg)

| Good for | Less good for |
| --- | --- |
| Keeping delay near a chosen value | Full download speed on far-away servers |
| Several long downloads at once | People who do not want to tune anything |

## Settings

### Delay target

The waiting time to aim for. The drop chance rises above it and falls below it.

- **Lower:** less delay, more drops.
- **Higher:** fewer drops, more delay.

| Low latency | Balanced | Maximum throughput | Allowed |
| --- | --- | --- | --- |
| 15 ms | 20 ms | 50 ms | 1 to 500 ms |

### Update interval

How often the drop chance is worked out again.

- **Shorter:** follows changes more closely.
- **Longer:** calmer, and slower to react.

| Low latency | Balanced | Maximum throughput | Allowed |
| --- | --- | --- | --- |
| 15 ms | 15 ms | 30 ms | 5 to 500 ms |

### Delay weight (alpha)

How strongly the distance from the delay target counts. The number is in thousandths (‰), so 125 means 0.125.

- **Higher:** delay returns to the target sooner. Too high makes the speed swing up and down.
- **Lower:** smoother, but slower.

| Low latency | Balanced | Maximum throughput | Allowed |
| --- | --- | --- | --- |
| 125 ‰ | 125 ‰ | 60 ‰ | 1 to 2000 ‰ |

### Trend weight (beta)

How strongly it counts that the wait is *growing* or *shrinking*. Also in thousandths, so 1250 means 1.25.

- **Higher:** steps in early, while delay is still building up.
- **Lower:** waits to see where it goes.

Keep it at about ten times the delay weight.

| Low latency | Balanced | Maximum throughput | Allowed |
| --- | --- | --- | --- |
| 1250 ‰ | 1250 ‰ | 600 ‰ | 10 to 20000 ‰ |

### Burst allowance

How long a connection that was quiet may send before anything can be dropped. This lets short loads, such as a web page, finish at full speed.

- **Longer:** kinder to short loads.
- **Shorter:** delay is controlled sooner.

| Low latency | Balanced | Maximum throughput | Allowed |
| --- | --- | --- | --- |
| 100 ms | 150 ms | 500 ms | 0 to 5000 ms |

### Settings it shares with other types

- [Turn size](shared-settings.md#turn-size)
- [Burst size](shared-settings.md#burst-size)
- [Queue size](shared-settings.md#queue-size)
- [Share by remote address](shared-settings.md#share-by-remote-address)
- [Mark instead of drop (ECN)](shared-settings.md#mark-instead-of-drop-ecn)

## Quick fixes

| What you notice | Try |
| --- | --- |
| Downloads run well below the limit | A higher **Delay target**, or the **Maximum throughput** profile |
| Speed swings up and down | Lower **Delay weight** and **Trend weight** together, keeping them at 1 to 10 |
| Delay is higher than you want | A lower **Delay target** |

---

**Next:** [FQ-PIE in depth](advanced/fq-pie.md) · [Testing and tuning](advanced/testing-and-tuning.md) · [Back to the overview](README.md)
