# Fair queueing

[All guides](../README.md) · [Overview](README.md) · [FQ-CoDel](fq-codel.md) · [FQ-PIE](fq-pie.md) · **Fair queueing** · [Token bucket](token-bucket.md) · [Policing](policing.md) · [Shared settings](shared-settings.md)

**In short:** every connection takes turns and gets an equal share. Packets are dropped only when the queue is full.

## How it works

1. Each connection gets its own queue.
2. The queues take turns. In each turn a connection may send a set amount, the **turn size**.
3. A connection that uses less than its share gets through quickly. The speed it leaves over is shared by the others.
4. Nothing is dropped early. Only when the whole queue is full does SiR drop a packet, and it takes it from the connection with the most waiting.

![One shared queue compared with taking turns](images/queues.svg)

The difference from FQ-CoDel and FQ-PIE: those also keep each download's *own* queue short. Here a download may fill its queue, so that download sees more delay itself. Games and calls in their own queues still pass quickly.

| Good for | Less good for |
| --- | --- |
| Equal shares between downloads | One connection that needs speed and low delay at once, such as game streaming near the limit |
| As few dropped packets as possible | |

## Settings

Fair queueing has no settings of its own. It uses these shared ones:

- [Turn size](shared-settings.md#turn-size)
- [Burst size](shared-settings.md#burst-size)
- [Queue size](shared-settings.md#queue-size): the most important one here, because nothing else keeps the wait down.
- [Share by remote address](shared-settings.md#share-by-remote-address)

## Quick fixes

| What you notice | Try |
| --- | --- |
| A download or stream feels delayed | A smaller **Queue size**, or switch to [FQ-CoDel](fq-codel.md) |
| Downloads run well below the limit | A larger **Queue size** |
| One app with many connections takes most of the speed | **Share by remote address**, or give that app its own limit |

---

**Next:** [Fair queueing in depth](advanced/fair-queueing.md) · [Testing and tuning](advanced/testing-and-tuning.md) · [Back to the overview](README.md)
