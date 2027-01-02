# FQ-PIE in depth

[All guides](../../README.md) · [Overview](../README.md) · [Packet engine](packet-engine.md) · [FQ-CoDel](fq-codel.md) · **FQ-PIE** · [Fair queueing](fair-queueing.md) · [Token bucket](token-bucket.md) · [Policing](policing.md) · [Testing and tuning](testing-and-tuning.md)

*Advanced document. For the plain version, read the [basic guide](../fq-pie.md).*

**Contents:** [Structure](#structure) · [The controller](#the-controller) · [From chance to drop](#from-chance-to-drop) · [When nothing is dropped](#when-nothing-is-dropped) · [Compared with FQ-CoDel](#compared-with-fq-codel) · [Tuning](#tuning) · [Further reading](#further-reading)

## Structure

The scheduler is the one described in [Fair queueing in depth](fair-queueing.md). Every connection has its own PIE controller with its own drop chance. Packets are dropped when they *arrive*, before they take up room in the queue.

## The controller

Once per update interval, the drop chance *p* changes by:

```text
change = alpha × (delay − target) + beta × (delay − previous delay)
```

`delay` is how long the packet at the front has waited, in seconds. The first term corrects the distance from the target. The second reacts to the trend, so a wait that is above the target but falling fast is not punished further.

**Example**, with alpha 0.125, beta 1.25 and a target of 20 ms: the wait went from 40 to 60 ms.

```text
change = 0.125 × (0.060 − 0.020) + 1.25 × (0.060 − 0.040)
       = 0.005 + 0.025 = 0.030, or 3 percentage points
```

Two corrections then keep this stable, so the real step is often smaller:

**Small chances move in small steps.** The change is divided according to the current chance:

| Current chance | Change divided by |
| --- | ---: |
| below 0.0001% | 2,048 |
| below 0.001% | 512 |
| below 0.01% | 128 |
| below 0.1% | 32 |
| below 1% | 8 |
| below 10% | 2 |
| 10% or more | 1, and at most 2 points up per update |

**An empty queue forgets.** When nothing waited in this update or the one before, the chance shrinks by 2% per update.

![The drop chance follows the waiting time](../images/pie.svg)

## From chance to drop

Pure chance would sometimes drop several packets in a row, and sometimes none for a long time. Both are bad for TCP. SiR therefore adds up the chance of every arriving packet since the last drop:

| Sum so far | What happens |
| --- | --- |
| below 0.85 | Never dropped |
| 0.85 to 8.5 | Dropped with chance *p* |
| above 8.5 | Always dropped |

With [ECN](../shared-settings.md#mark-instead-of-drop-ecn) on, packets are marked while *p* is at most 10%. Above that even ECN packets are dropped, because the sender is clearly not slowing down.

## When nothing is dropped

- During the **burst allowance**, which starts when a connection is first queued and is renewed while its chance is zero and its wait is below half the target.
- While the last measured wait is below half the target and *p* is below 20%.
- While the connection has no more than two full packets (3,000 bytes) waiting.

## Compared with FQ-CoDel

| | FQ-CoDel | FQ-PIE |
| --- | --- | --- |
| Acts on | A wait that lasts | The size and trend of the wait |
| Drops | At planned moments, from the front | At random, on arrival |
| First reaction | After the reaction time (5 s, Balanced) | After the burst allowance (150 ms, Balanced), then gradually |
| Settings to understand | 3 | 5 |

SiR uses PIE with values close to the standard, and FQ-CoDel with a much longer interval. That is why FQ-PIE holds delay lower here, and gives up more download speed for it. It is a result of the chosen values, not proof that one algorithm is better.

## Tuning

- **Standard values** (RFC 8033): target 15 ms, update 15 ms, alpha 125 ‰, beta 1250 ‰, burst allowance 150 ms.
- **Target:** the setting with the clearest effect. Raise it for servers far away. Near one round trip, a single download can usually stay close to full speed.
- **Alpha and beta:** change them together and keep the ratio near 1 to 10. If the waiting-time graph swings in regular waves, halve both.
- **Update interval:** alpha and beta are applied once per update. If you double the interval, the controller also becomes about half as strong.

## Further reading

- [RFC 8033: PIE, a lightweight control scheme](https://www.rfc-editor.org/rfc/rfc8033.html)
- [Linux manual: tc-fq_pie](https://man7.org/linux/man-pages/man8/tc-fq_pie.8.html)

---

**Next:** [Fair queueing in depth](fair-queueing.md) · [Testing and tuning](testing-and-tuning.md) · [Back to the basic guide](../fq-pie.md)
