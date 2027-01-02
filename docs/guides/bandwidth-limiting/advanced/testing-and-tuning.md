# Testing and tuning

[All guides](../../README.md) · [Overview](../README.md) · [Packet engine](packet-engine.md) · [FQ-CoDel](fq-codel.md) · [FQ-PIE](fq-pie.md) · [Fair queueing](fair-queueing.md) · [Token bucket](token-bucket.md) · [Policing](policing.md) · **Testing and tuning**

*Advanced document. For the plain version, read the [overview](../README.md).*

**Contents:** [Find the right limit](#find-the-right-limit) · [Measure the delay](#measure-the-delay) · [Read the graphs](#read-the-graphs) · [Tune in order](#tune-in-order) · [Starting points](#starting-points)

## Find the right limit

1. Turn the global limit off, pause other downloads, and run a speed test three times. Use the lowest result.
2. Set the limit to **90%** of that, for download and upload separately.
3. Measure the delay as described below. If it is good, raise the limit in steps of 2 to 3% until it gets worse, then go back one step.

Connections whose speed varies, such as mobile, satellite and busy cable lines, need more room. Start at 70 to 80%.

> [!NOTE]
> Other devices share your line but not your PC's limit. If they download at the same time, the queue can move back to your router.

## Measure the delay

What matters is the delay *while the line is busy*, compared with the delay when it is quiet.

1. In the app, open **Network → Targets** and add a server as a target with a **TCP port**, for example port 443.
2. Note its latency while the line is quiet.
3. Turn the global limit on, start a large download for at least 30 seconds, and read it again. Without a global limit, the probe does not pass through the engine.

| Extra delay while busy | Verdict |
| --- | --- |
| Under 30 ms | Very good |
| 30 to 100 ms | Fine for browsing, noticeable in fast games |
| Over 100 ms | The limit is too high, or the queue too large |

> [!IMPORTANT]
> Use a TCP target for this. Ordinary pings use ICMP, which [the packet engine does not touch](packet-engine.md#what-is-limited). They show the queue in your router and at your provider, but never the one inside SiR.

Comparing the two is useful in itself. If the ICMP delay rises as well, the queue is outside your PC, and the limit has to come down.

## Read the graphs

| You see | It means | Try |
| --- | --- | --- |
| Speed flat at the limit, little waiting | Working as intended | Nothing |
| Waiting time climbs and stays up | A standing queue | A shorter reaction time or lower target, or a smaller queue size |
| Speed drops sharply at regular intervals | Too many drops for this distance | A longer reaction time, higher target or larger burst allowance |
| Speed never reaches the limit, few drops | The server, Wi-Fi or line is slower than the limit | Lower the limit if you want SiR to be in control |
| Waiting time in regular waves (FQ-PIE) | The controller overreacts | Halve both weights |

The *Waiting time* graph shows the longest wait of **any** connection. With types that take turns, a high value there usually belongs to the download itself, and games do not feel it. The TCP target tells you what the others experience.

## Tune in order

Earlier steps have far more effect than later ones.

1. The **limit** itself
2. The **type**
3. The **profile**
4. **Queue size**, or the reaction time or target
5. Everything else

Change one value, test for at least 30 seconds, and compare. FQ-CoDel's Balanced profile waits 5 seconds before its first drop, so shorter tests say little about it.

## Starting points

| Situation | Type | Profile | Change |
| --- | --- | --- | --- |
| Shared PC, everyday use | FQ-CoDel | Balanced | None |
| Competitive games while downloading | FQ-CoDel | Low latency | None |
| Game streaming near the limit | FQ-PIE | Low latency | None |
| Download manager with many connections | FQ-CoDel | Balanced | Share by remote address on |
| One backup app with its own limit | Token bucket | Balanced | None |
| Live audio app with a generous limit | Policing | Balanced | None |
| Large downloads from far away | FQ-CoDel | Maximum throughput | None |

These are places to start from, not measured optimums. Your line decides the rest. Keep in mind that the type applies to the global limit and to every per-app limit at once.

---

**Next:** [How the packet engine works](packet-engine.md) · [Back to the overview](../README.md)
