# Token bucket

[All guides](../README.md) · [Overview](README.md) · [FQ-CoDel](fq-codel.md) · [FQ-PIE](fq-pie.md) · [Fair queueing](fair-queueing.md) · **Token bucket** · [Policing](policing.md) · [Shared settings](shared-settings.md)

**In short:** one queue for everything, first come, first served. It is the simplest way to hold traffic to a speed, but a large download makes everything else wait behind it.

## How it works

Picture a bucket that fills with tokens at exactly the speed of your limit.

1. Every packet needs tokens to leave, as many as its size.
2. While there are tokens, packets leave at once.
3. When the bucket is empty, packets wait in line for new tokens.
4. When traffic is quiet the bucket fills up, but only to its rim. That leftover allows a short burst later.

![Tokens drip in at the limit's speed and packets use them up](images/token-bucket.svg)

| Good for | Less good for |
| --- | --- |
| Limiting one app that has the limit to itself | The global limit, because games and calls wait behind downloads |
| The least work for the processor of all types with a queue | |

## Settings

Token bucket has no settings of its own. It uses these shared ones:

- [Burst size](shared-settings.md#burst-size): the size of the bucket.
- [Queue size](shared-settings.md#queue-size): how long the line may get.

## Quick fixes

| What you notice | Try |
| --- | --- |
| Everything feels slow while something downloads | [FQ-CoDel](fq-codel.md), or a smaller **Queue size** |
| Downloads run well below the limit | A larger **Queue size** |

---

**Next:** [Token bucket in depth](advanced/token-bucket.md) · [Testing and tuning](advanced/testing-and-tuning.md) · [Back to the overview](README.md)
