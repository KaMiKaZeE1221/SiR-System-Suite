# Policing in depth

[All guides](../../README.md) · [Overview](../README.md) · [Packet engine](packet-engine.md) · [FQ-CoDel](fq-codel.md) · [FQ-PIE](fq-pie.md) · [Fair queueing](fair-queueing.md) · [Token bucket](token-bucket.md) · **Policing** · [Testing and tuning](testing-and-tuning.md)

*Advanced document. For the plain version, read the [basic guide](../policing.md).*

**Contents:** [The rule](#the-rule) · [Why downloads swing](#why-downloads-swing) · [Choosing the allowance](#choosing-the-allowance) · [Things to know](#things-to-know) · [Further reading](#further-reading)

## The rule

Policing uses the same [token bucket](token-bucket.md) as the other types, with the **burst allowance** as its size. There is no queue behind it:

```text
if the allowance is above zero:
    send the packet, subtract its size
else:
    drop the packet
```

The allowance may go below zero. Windows can hand over blocks of up to 64 KB, which may be more than the whole allowance. Such a block passes if anything is left, and the packets after it wait until the debt is repaid. The average speed stays at the limit.

## Why downloads swing

TCP sends a round trip's worth of data and then waits to hear back. With a queue, the data that is too much simply arrives later. With policing it is lost, often several packets at once. Depending on its algorithm, the sender halves its speed or pauses, then climbs again until the next loss.

![Queueing smooths traffic out, policing cuts it off](../images/shaping-policing.svg)

Games, calls and live audio send at a steady pace that does not depend on the network. Below the limit they lose nothing and wait for nothing. Above it, packets are simply missing.

## Choosing the allowance

The allowance has to cover the bursts TCP sends, which are up to one round trip long. As a starting point, take **two round trips, and at least 100 ms**.

| Limit | 50 ms | 150 ms | 400 ms |
| --- | ---: | ---: | ---: |
| 5 Mbps | 31 KB | 94 KB | 250 KB |
| 50 Mbps | 313 KB | 938 KB | 2.5 MB |
| 500 Mbps | 3.1 MB | 9.4 MB | 25 MB |

At low limits the allowance can be smaller than a single 64 KB block, as in the first cell. A higher value works better there.

After a quiet spell the whole allowance can be used at once. A download may then run above the limit for a moment. Over any longer stretch the average holds.

## Things to know

- **Connections are not told apart.** When the allowance is gone, the next packet is dropped, whoever it belongs to. Under a global limit, a download can cause a call to lose packets.
- **Policed packets count as "Dropped to cut delay"** in the packet engine panel.
- **Switching to policing** while packets wait in a queue sends those packets on at once.
- **Downloads have already crossed your line** when they are dropped here. Heavy policing wastes part of it. See [Limiting downloads](packet-engine.md#limiting-downloads).

## Further reading

- [Traffic policing](https://en.wikipedia.org/wiki/Traffic_policing_(communications)) (Wikipedia)
- [RFC 2475: differentiated services, which defines shaping and policing](https://www.rfc-editor.org/rfc/rfc2475.html)

---

**Next:** [Testing and tuning](testing-and-tuning.md) · [Back to the basic guide](../policing.md)
