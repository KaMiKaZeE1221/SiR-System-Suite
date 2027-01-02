# Fair queueing in depth

[All guides](../../README.md) · [Overview](../README.md) · [Packet engine](packet-engine.md) · [FQ-CoDel](fq-codel.md) · [FQ-PIE](fq-pie.md) · **Fair queueing** · [Token bucket](token-bucket.md) · [Policing](policing.md) · [Testing and tuning](testing-and-tuning.md)

*Advanced document. For the plain version, read the [basic guide](../fair-queueing.md).*

**Contents:** [What counts as a connection](#what-counts-as-a-connection) · [Deficit round robin](#deficit-round-robin) · [New connections first](#new-connections-first) · [When the queue is full](#when-the-queue-is-full) · [Tuning](#tuning) · [Further reading](#further-reading)

The scheduler on this page is also the one inside FQ-CoDel and FQ-PIE.

## What counts as a connection

Packets are grouped by a 64-bit hash of:

- **Normally:** direction, protocol, both addresses and both ports.
- **With [Share by remote address](../shared-settings.md#share-by-remote-address):** direction and both addresses only.

## Deficit round robin

Simply sending one packet per connection would favour those with large packets. Each connection therefore has a credit in bytes, the *deficit*:

1. A connection starts with a credit of one turn size.
2. While its credit is above zero, it may send. Every packet is subtracted from it.
3. At zero or below, it receives one more turn size and moves to the back of the line.

Over time every busy connection sends the same number of *bytes*, whatever its packet sizes. A credit may go negative, so a 64 KB block is allowed through once, and its connection then sits out about 43 turns of 1,514 bytes.

**Example** with a turn size of 1,514 bytes:

| Connection | Packet size | Packets per turn, on average |
| --- | ---: | ---: |
| Download | 1,500 bytes | about 1 |
| Voice call | 200 bytes | up to about 7, but it rarely has more than one waiting |

## New connections first

There are two lines: one for connections that just became active, and one for those that have used up a turn. The first is always served before the second.

A call that sends one small packet every 20 ms has usually emptied its queue before the next one arrives. It counts as new almost every time, and goes to the front. A download uses up its credit at once and moves to the second line.

To stop a connection from staying in front by sending a little at a time, a new connection that runs empty first takes one place in the second line, if anyone is waiting there.

## When the queue is full

The newest packet of the connection with the most bytes waiting is dropped. A single large download therefore pays for its own excess.

This is also the only way plain fair queueing slows a sender down. TCP keeps speeding up until it loses a packet, so a long download will normally fill the queue. Its own wait then approaches:

```text
wait ≈ queue size × (that connection's share of the waiting bytes)
```

With one download and a 500 ms queue size, that download runs about half a second behind. Connections with little to send do not wait for it.

## Tuning

- **Queue size:** one round trip's worth is normally enough for one download to keep full speed. Common round trips are 10 to 50 ms within a region, and 150 to 300 ms across oceans.
- **Turn size:** below 1,514 bytes, a full-size packet needs several turns, which helps small packets a little more. Very large values make turns long: at 10 Mbps a turn of 65,536 bytes takes 52 ms.
- **Share by remote address:** useful against download managers. Keep in mind that one address can also be a content network that serves many websites.

## Further reading

- [Deficit round robin](https://en.wikipedia.org/wiki/Deficit_round_robin) (Wikipedia)
- [RFC 8290, section 4: the scheduler](https://www.rfc-editor.org/rfc/rfc8290.html#section-4)

---

**Next:** [Token bucket in depth](token-bucket.md) · [Testing and tuning](testing-and-tuning.md) · [Back to the basic guide](../fair-queueing.md)
