# Policing

[All guides](../README.md) · [Overview](README.md) · [FQ-CoDel](fq-codel.md) · [FQ-PIE](fq-pie.md) · [Fair queueing](fair-queueing.md) · [Token bucket](token-bucket.md) · **Policing** · [Shared settings](shared-settings.md)

**In short:** there is no queue. Packets within the limit pass at once, and packets over it are thrown away. It never adds waiting, but downloads run less evenly.

## How it works

1. SiR keeps an allowance that grows at the speed of your limit, up to a maximum.
2. Every packet that passes uses some of it.
3. While there is allowance left, packets pass without waiting.
4. When it runs out, packets are dropped until it has grown back.

The other types hold packets back and let them go later, which smooths the traffic out. Policing cuts off whatever is too much.

![Queueing smooths traffic out, policing cuts it off](images/shaping-policing.svg)

| Good for | Less good for |
| --- | --- |
| Apps that rarely reach their limit, such as games and live audio | Large downloads, whose speed swings up and down |
| Keeping memory use as low as possible | The global limit, because every connection can lose packets |

## Settings

### Burst allowance

How far traffic may briefly run over the limit. It is saved up while traffic stays below the limit, and is measured as time at the limit's speed.

- **Larger:** downloads get closer to the limit, with short peaks above it.
- **Smaller:** the limit is stricter. Too small makes downloads far slower than the limit.

100 ms or more suits most connections.

| Low latency | Balanced | Maximum throughput | Allowed |
| --- | --- | --- | --- |
| 50 ms | 150 ms | 400 ms | 5 to 1000 ms |

## Quick fixes

| What you notice | Try |
| --- | --- |
| Downloads run far below the limit | A larger **Burst allowance**, or switch to [FQ-CoDel](fq-codel.md) |
| Games stutter while something downloads | Switch to [FQ-CoDel](fq-codel.md), which drops packets only from the download |

---

**Next:** [Policing in depth](advanced/policing.md) · [Testing and tuning](advanced/testing-and-tuning.md) · [Back to the overview](README.md)
