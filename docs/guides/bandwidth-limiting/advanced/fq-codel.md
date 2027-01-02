# FQ-CoDel in depth

[All guides](../../README.md) · [Overview](../README.md) · [Packet engine](packet-engine.md) · **FQ-CoDel** · [FQ-PIE](fq-pie.md) · [Fair queueing](fair-queueing.md) · [Token bucket](token-bucket.md) · [Policing](policing.md) · [Testing and tuning](testing-and-tuning.md)

*Advanced document. For the plain version, read the [basic guide](../fq-codel.md).*

**Contents:** [Two parts](#two-parts) · [The CoDel rule](#the-codel-rule) · [Differences from the standard](#differences-from-the-standard) · [Tuning](#tuning) · [Further reading](#further-reading)

## Two parts

FQ-CoDel combines a scheduler, which decides *whose* packet goes next, with a queue manager, which decides *whether* a packet has waited too long.

- **Scheduler:** deficit round robin with new connections first. It is the same one fair queueing uses, and is described in [Fair queueing in depth](fair-queueing.md).
- **Queue manager:** CoDel, run separately for every connection. One connection's delay never causes drops in another.

## The CoDel rule

CoDel looks at how long the packet at the *front* of a queue has waited. Queue length in bytes is not used, because a long queue at high speed can still be a short wait.

```mermaid
stateDiagram-v2
    direction LR
    [*] --> Fine
    Fine --> Watching: wait ≥ target
    Watching --> Fine: wait < target
    Watching --> Dropping: still ≥ target after the interval
    Dropping --> Fine: wait < target
```

While *dropping*, a packet is taken from the front of the queue each time the next drop is due. The gap to the next one shrinks with the number of drops so far, *n*:

```text
gap = max( interval / √n , least time between drops )
```

The square root is not arbitrary. TCP's speed falls with the square root of its loss rate, so this makes the sending speed come down in an even line.

With the Balanced profile, where the interval is 5,000 ms and the least gap 2,500 ms:

| Drop | Gap to the next |
| ---: | ---: |
| 1 | 5,000 ms |
| 2 | 3,536 ms |
| 3 | 2,887 ms |
| 4 and later | 2,500 ms |

![Delay rises, and after the reaction time a few packets are dropped](../images/codel.svg)

Packets are dropped from the front because the sender then learns about it sooner: everything behind that packet still arrives and reports the gap.

A queue with no more than about one full packet behind the front one is never touched. That is not a standing queue, and dropping from it would only hurt slow connections.

## Differences from the standard

| | RFC 8290 | SiR |
| --- | --- | --- |
| Target | 5 ms | 5 ms (Balanced) |
| Interval | 100 ms | 5,000 ms (Balanced) |
| Least gap between drops | none | 2,500 ms (Balanced) |
| Telling connections apart | 1,024 queues by default, so two connections can share one | A 64-bit hash, with a queue for every connection |
| Leaving the dropping state | Remembers the drop count for a while | Starts again at one |
| Full queue | Drops from the longest queue | The same |

The long interval is deliberate. The RFC's values are meant for a router *in front of* the slow line, where a drop costs nothing. SiR sits *behind* it: a dropped download packet has already used the line and is sent again. See [Limiting downloads](packet-engine.md#limiting-downloads).

For an **upload** limit that reasoning does not apply, and values near the RFC's work well. Upload and download share one set of values, so choose for the direction you care about.

## Tuning

- **Closest to the standard:** target 5 ms, interval 100 ms, least gap 1 ms. Expect lower delay within a busy download, and a lower download speed.
- **Interval:** it should never be shorter than the round trip to your servers, or CoDel reacts before the sender could have answered the last drop.
- **Target:** keep it at least as long as one full packet takes to send. That is 12 ms at 1 Mbps and 1.2 ms at 10 Mbps.
- **ECN:** when it is on, the packet at the front is marked and then sent, in place of being dropped. Connections without ECN are dropped from as usual.

Between *separate* connections these values hardly matter, because the scheduler already keeps them apart. They decide how much delay a busy connection causes *itself*.

## Further reading

- [RFC 8290: The FlowQueue-CoDel packet scheduler](https://www.rfc-editor.org/rfc/rfc8290.html)
- [RFC 8289: Controlled Delay active queue management](https://www.rfc-editor.org/rfc/rfc8289.html)
- [RFC 3168: Explicit Congestion Notification](https://www.rfc-editor.org/rfc/rfc3168.html)

---

**Next:** [FQ-PIE in depth](fq-pie.md) · [Testing and tuning](testing-and-tuning.md) · [Back to the basic guide](../fq-codel.md)
