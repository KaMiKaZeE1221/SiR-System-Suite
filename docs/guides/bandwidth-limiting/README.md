# Bandwidth limiting: start here

[All guides](../README.md) · **Overview** · [FQ-CoDel](fq-codel.md) · [FQ-PIE](fq-pie.md) · [Fair queueing](fair-queueing.md) · [Token bucket](token-bucket.md) · [Policing](policing.md) · [Shared settings](shared-settings.md)

A bandwidth limit is a speed cap. You can set one for the whole PC (the **global bandwidth limit**) and one for any single app. The **limiting type** decides what happens to traffic that arrives faster than the cap allows.

> [!TIP]
> Not sure what to choose? Keep **FQ-CoDel** on the **Balanced** profile. It is the standard choice and suits most people.

## Why the type matters

Data travels in small pieces called **packets**. When more packets arrive than the limit lets through, they have to wait in a queue, or be thrown away. If everything waits in one queue, a game's tiny packets get stuck behind a big download. If every connection has its own queue and they take turns, the game barely notices.

![One shared queue compared with taking turns](images/queues.svg)

## Which type should I use?

| Type | In one line | Choose it when |
| --- | --- | --- |
| **[FQ-CoDel](fq-codel.md)** | Takes turns, and gently slows a download that keeps the line waiting | You want one setting that suits everything |
| **[FQ-PIE](fq-pie.md)** | Takes turns, and holds the wait closer to a target | Low delay matters more to you than full download speed |
| **[Fair queueing](fair-queueing.md)** | Takes turns, and drops packets only when the queue is full | You want equal shares and as few drops as possible |
| **[Token bucket](token-bucket.md)** | One queue, first come, first served | You limit a single app and nothing else shares its limit |
| **[Policing](policing.md)** | No queue: anything over the limit is dropped | You never want the limit to add any waiting |

## Profiles

Each type comes with three ready-made sets of values:

- **Low latency** keeps waiting time short. Good for games and calls.
- **Balanced** is the standard. Good for everyday use.
- **Maximum throughput** lets more data wait, so large downloads run more steadily.

Change any value yourself and the profile shows **Custom**. Each type remembers its own values, so you can switch types and come back. To undo your changes, pick a profile again.

## Getting good results

1. **Set the global limit a little below your real speed.** Run a speed test, then set about 90% of the result. This keeps the waiting inside your PC, where the limiting type can manage it, and not in your router. Other devices at home still share the same line.
2. **Try it.** Start a big download and use a game, a call or a website at the same time.
3. **Change one thing at a time**, and watch the graphs on the Network Control page while you do.

## Words used in these guides

| Word | Meaning |
| --- | --- |
| **Packet** | A small piece of data, usually up to about 1,500 bytes |
| **Connection** | One conversation between your PC and a server. A browser opens many |
| **Queue** | Packets waiting for their turn |
| **Delay** or **latency** | How long something takes to get through. Lower feels snappier |
| **Drop** | To throw a packet away. Downloads notice, slow down, and send it again |
| **Throughput** | How much data gets through per second |
| **ms** | Millisecond, a thousandth of a second |

## Want more detail?

- [How the packet engine works](advanced/packet-engine.md)
- [Testing and tuning](advanced/testing-and-tuning.md)
- Every type has its own advanced document, linked at the bottom of its guide.
