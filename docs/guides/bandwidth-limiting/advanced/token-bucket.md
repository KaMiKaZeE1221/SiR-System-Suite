# Token bucket in depth

[All guides](../../README.md) · [Overview](../README.md) · [Packet engine](packet-engine.md) · [FQ-CoDel](fq-codel.md) · [FQ-PIE](fq-pie.md) · [Fair queueing](fair-queueing.md) · **Token bucket** · [Policing](policing.md) · [Testing and tuning](testing-and-tuning.md)

*Advanced document. For the plain version, read the [basic guide](../token-bucket.md).*

**Contents:** [The bucket](#the-bucket) · [How much can leave](#how-much-can-leave) · [How long packets wait](#how-long-packets-wait) · [Tuning](#tuning) · [Further reading](#further-reading)

Every limiting type uses a token bucket to decide whether a packet may pass at once. This type adds one plain queue behind it and nothing else.

## The bucket

| | Value |
| --- | --- |
| Fills at | The limit, in bytes per second |
| Holds at most | `limit × burst size`, and never less than one full packet (1,500 bytes) |
| A packet takes | Its size in bytes |

**Example:** at 100 Mbps (12.5 MB per second) with a burst size of 10 ms, the bucket holds 125,000 bytes, or about 83 full packets.

Tokens are only added for whole bytes, and the remaining time is carried over. Slow limits therefore lose nothing to rounding.

## How much can leave

In any stretch of time, no more can leave than:

```text
limit × time + bucket size
```

Over a whole second, a 10 ms bucket can add at most 1% to the limit. Over 10 ms, it can double it. A large burst size therefore does not raise the average speed in any way you would notice. It only makes short peaks higher.

Once packets are waiting, they leave in small groups on a schedule that runs at most one burst size ahead. The two ways of sending share the same allowance, so switching between them gives no extra.

## How long packets wait

There is a single queue, in order of arrival:

```text
wait = bytes ahead in the queue ÷ limit
```

A long TCP download fills the queue until a packet is dropped. Everything that shares the limit then waits nearly the full queue size. At 300 ms (Balanced), a game or call in the same limiter would see up to 300 ms of extra delay. This is the reason to use it only where an app has a limit to itself.

## Tuning

- **Queue size:** about one round trip to the server keeps a single download near full speed. Less lowers the wait and costs speed.
- **Burst size:** 5 to 10 ms is enough at most speeds. Raise it if a limit of several hundred Mbps is not reached.

## Further reading

- [Token bucket](https://en.wikipedia.org/wiki/Token_bucket) (Wikipedia)
- [Linux manual: tc-tbf](https://man7.org/linux/man-pages/man8/tc-tbf.8.html)

---

**Next:** [Policing in depth](policing.md) · [Testing and tuning](testing-and-tuning.md) · [Back to the basic guide](../token-bucket.md)
