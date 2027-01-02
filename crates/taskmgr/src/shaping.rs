//! The bandwidth limiting types of the packet engine and their settings.

use std::collections::BTreeMap;

use serde_json::{Value, json};

/// A page of the guides in docs/guides, which the "Learn more" links open on GitHub.
macro_rules! guide {
    ($page:literal) => {
        concat!("https://github.com/KaMiKaZeE1221/SiR-System-Suite/blob/main/docs/guides/bandwidth-limiting/", $page)
    };
}

pub const PROFILES_GUIDE: &str = guide!("README.md#profiles");
pub const PROFILES_HELP: &str = "Low latency keeps waiting short, for games and calls. Balanced suits everyday use. Maximum throughput lets more data wait, so large downloads run more steadily.";

pub struct Param {
    /// The name in the settings file and in the engine's CONFIG command.
    pub key: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
    pub help: &'static str,
    pub url: &'static str,
    /// Empty for an on/off setting.
    pub unit: &'static str,
    pub min: u32,
    pub max: u32,
    pub step: u32,
    /// Values of the low latency, balanced and maximum throughput profiles.
    pub presets: [u32; 3],
}

impl Param {
    pub fn is_switch(&self) -> bool {
        self.unit.is_empty()
    }
}

pub struct Kind {
    pub key: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
    pub help: &'static str,
    pub url: &'static str,
    pub params: &'static [Param],
}

pub const PROFILES: [(&str, &str); 3] = [("latency", "Low latency"), ("balanced", "Balanced"), ("throughput", "Maximum throughput")];

const fn burst(presets: [u32; 3]) -> Param {
    Param {
        key: "burst",
        title: "Burst size",
        summary: "How much may leave in one go",
        help: "How much traffic may leave at once, as time at the limit's speed. Smaller is smoother and keeps delay down. Larger uses a little less processor time and helps very fast limits.",
        url: guide!("shared-settings.md#burst-size"),
        unit: "ms",
        min: 1,
        max: 50,
        step: 1,
        presets,
    }
}

const fn buffer(presets: [u32; 3]) -> Param {
    Param {
        key: "buffer",
        title: "Queue size",
        summary: "How much may wait before packets are dropped",
        help: "The most traffic that may wait, as time at the limit's speed. Small keeps delay low but drops packets sooner. Large rides out bursts but lets delay build up, which is known as bufferbloat.",
        url: guide!("shared-settings.md#queue-size"),
        unit: "ms",
        min: 20,
        max: 10000,
        step: 50,
        presets,
    }
}

const QUANTUM: Param = Param {
    key: "quantum",
    title: "Turn size",
    summary: "How much each connection sends per turn",
    help: "Also called the quantum. 1514 bytes is one full-size packet and the usual choice. Smaller favours connections with small packets, such as games and calls. Larger uses less processor time on fast limits.",
    url: guide!("shared-settings.md#turn-size"),
    unit: "bytes",
    min: 300,
    max: 65536,
    step: 100,
    presets: [1514, 1514, 1514],
};

const HOST: Param = Param {
    key: "host",
    title: "Share by remote address",
    summary: "One turn for all connections to the same server",
    help: "Normally every connection gets an equal share, so a download that opens 16 connections gets 16 shares. With this on, all connections to one address share a single turn.",
    url: guide!("shared-settings.md#share-by-remote-address"),
    unit: "",
    min: 0,
    max: 1,
    step: 1,
    presets: [0, 0, 0],
};

const ECN: Param = Param {
    key: "ecn",
    title: "Mark instead of drop (ECN)",
    summary: "Slow senders down without losing packets",
    help: "Explicit Congestion Notification. Connections that support it get a mark that asks the sender to slow down, so nothing has to be sent again. Packets of other connections are still dropped. Uploads benefit less, because the mark has to travel to the server and back.",
    url: guide!("shared-settings.md#mark-instead-of-drop-ecn"),
    unit: "",
    min: 0,
    max: 1,
    step: 1,
    presets: [0, 0, 0],
};

pub const KINDS: [Kind; 5] = [
    Kind {
        key: "fq_codel",
        title: "FQ-CoDel",
        summary: "Takes turns between connections and drops a few packets from one that keeps the line waiting. The best choice for most people.",
        help: "Fair Queueing with Controlled Delay. Games, calls and browsing stay quick while a large download runs, because every connection has its own queue and only the one causing the wait is slowed down.",
        url: guide!("fq-codel.md"),
        params: &[
            Param {
                key: "target",
                title: "Delay target",
                summary: "The waiting time to aim for",
                help: "Packets may wait this long without anything happening. Lower reacts to smaller delays. Higher allows more waiting in exchange for steadier speed. 5 ms is the usual value.",
                url: guide!("fq-codel.md#delay-target"),
                unit: "ms",
                min: 1,
                max: 500,
                step: 1,
                presets: [5, 5, 10],
            },
            Param {
                key: "interval",
                title: "Reaction time",
                summary: "How long delay must last before packets are dropped",
                help: "Also called the interval. Shorter cuts delay sooner but costs download speed, because every dropped packet already reached this PC and has to be sent again. Routers use 100 ms; here several seconds works better.",
                url: guide!("fq-codel.md#reaction-time"),
                unit: "ms",
                min: 20,
                max: 30000,
                step: 100,
                presets: [2000, 5000, 10000],
            },
            Param {
                key: "spacing",
                title: "Least time between drops",
                summary: "Stops drops from following each other too quickly",
                help: "While delay stays high, CoDel drops packets more and more often. This is the shortest gap it may reach. Shorter pushes harder against a stubborn download, longer protects speed.",
                url: guide!("fq-codel.md#least-time-between-drops"),
                unit: "ms",
                min: 1,
                max: 15000,
                step: 100,
                presets: [1000, 2500, 5000],
            },
            QUANTUM,
            burst([2, 5, 10]),
            buffer([500, 2000, 4000]),
            HOST,
            ECN,
        ],
    },
    Kind {
        key: "fq_pie",
        title: "FQ-PIE",
        summary: "Takes turns between connections and drops packets at random, more often the longer they wait. Holds delay closer to its target than FQ-CoDel, at some cost in speed.",
        help: "Fair Queueing with Proportional Integral controller Enhanced. It works out a drop chance from how long packets wait and whether that is getting better or worse, so it eases in gently instead of waiting for delay to last.",
        url: guide!("fq-pie.md"),
        params: &[
            Param {
                key: "target",
                title: "Delay target",
                summary: "The waiting time to aim for",
                help: "The drop chance rises while packets wait longer than this and falls while they wait less. 15 ms is the usual value for PIE.",
                url: guide!("fq-pie.md#delay-target"),
                unit: "ms",
                min: 1,
                max: 500,
                step: 1,
                presets: [15, 20, 50],
            },
            Param {
                key: "update",
                title: "Update interval",
                summary: "How often the drop chance is worked out",
                help: "Shorter follows changes in traffic more closely. Longer is calmer. 15 ms is the usual value.",
                url: guide!("fq-pie.md#update-interval"),
                unit: "ms",
                min: 5,
                max: 500,
                step: 5,
                presets: [15, 15, 30],
            },
            Param {
                key: "alpha",
                title: "Delay weight (alpha)",
                summary: "How strongly the distance from the target counts",
                help: "In thousandths, so 125 is 0.125. Higher pushes delay back to the target sooner, but too high makes speed swing up and down.",
                url: guide!("fq-pie.md#delay-weight-alpha"),
                unit: "‰",
                min: 1,
                max: 2000,
                step: 25,
                presets: [125, 125, 60],
            },
            Param {
                key: "beta",
                title: "Trend weight (beta)",
                summary: "How strongly rising or falling delay counts",
                help: "In thousandths, so 1250 is 1.25. Higher reacts to delay that is still growing before it gets far. It is normally about ten times alpha.",
                url: guide!("fq-pie.md#trend-weight-beta"),
                unit: "‰",
                min: 10,
                max: 20000,
                step: 250,
                presets: [1250, 1250, 600],
            },
            Param {
                key: "allowance",
                title: "Burst allowance",
                summary: "How long a new burst is left alone",
                help: "A connection that was quiet may send for this long before anything is dropped, so short loads such as web pages finish at full speed.",
                url: guide!("fq-pie.md#burst-allowance"),
                unit: "ms",
                min: 0,
                max: 5000,
                step: 50,
                presets: [100, 150, 500],
            },
            QUANTUM,
            burst([2, 5, 10]),
            buffer([500, 2000, 4000]),
            HOST,
            ECN,
        ],
    },
    Kind {
        key: "fair_queue",
        title: "Fair queueing",
        summary: "Takes turns between connections and drops packets only when the queue is full. Every connection gets an equal share, with no early drops.",
        help: "Plain deficit round robin. Light connections still pass quickly, but a large download keeps its own queue full, so that download itself sees more delay than with FQ-CoDel or FQ-PIE.",
        url: guide!("fair-queueing.md"),
        params: &[QUANTUM, burst([2, 5, 10]), buffer([200, 500, 2000]), HOST],
    },
    Kind {
        key: "token_bucket",
        title: "Token bucket",
        summary: "One queue for everything, first come, first served. The simplest and lightest way to shape traffic, but a large download makes everything else wait.",
        help: "A token bucket filter. Good when a single app is limited and nothing else shares the limit. With a global limit, FQ-CoDel keeps games and calls much quicker.",
        url: guide!("token-bucket.md"),
        params: &[burst([5, 10, 25]), buffer([100, 300, 1000])],
    },
    Kind {
        key: "policer",
        title: "Policing",
        summary: "No queue at all: packets over the limit are dropped at once. Adds no delay and uses the least memory, but downloads run less evenly.",
        help: "Traffic within the limit is never held back, which suits games and live audio with a limit they rarely reach. Downloads over the limit lose packets and have to send them again, so their speed swings more.",
        url: guide!("policing.md"),
        params: &[Param {
            key: "burst",
            title: "Burst allowance",
            summary: "How far traffic may briefly run over the limit",
            help: "Saved up while traffic stays under the limit, as time at the limit's speed. Too small makes downloads far slower than the limit. Larger lets them get closer to it, with short peaks above. 100 ms or more suits most connections.",
            url: guide!("policing.md#burst-allowance"),
            unit: "ms",
            min: 5,
            max: 1000,
            step: 10,
            presets: [50, 150, 400],
        }],
    },
];

pub fn kind(key: &str) -> &'static Kind {
    KINDS.iter().find(|kind| kind.key == key).unwrap_or(&KINDS[0])
}

/// The chosen limiting type, and every type's own settings.
#[derive(Clone, Debug, PartialEq)]
pub struct Shaping {
    kind: &'static str,
    /// Only values that differ from the balanced profile.
    values: BTreeMap<(&'static str, &'static str), u32>,
}

impl Default for Shaping {
    fn default() -> Self {
        Self { kind: KINDS[0].key, values: BTreeMap::new() }
    }
}

impl Shaping {
    pub fn kind(&self) -> &'static Kind {
        kind(self.kind)
    }

    pub fn set_kind(&mut self, key: &str) {
        self.kind = kind(key).key;
    }

    pub fn value(&self, param: &Param) -> u32 {
        self.values.get(&(self.kind, param.key)).copied().unwrap_or(param.presets[1])
    }

    pub fn set(&mut self, key: &str, value: u32) {
        let Some(param) = self.kind().params.iter().find(|param| param.key == key) else { return };
        let value = value.clamp(param.min, param.max);
        if value == param.presets[1] {
            self.values.remove(&(self.kind, param.key));
        } else {
            self.values.insert((self.kind, param.key), value);
        }
    }

    /// The profile the chosen type's settings amount to, or "custom".
    pub fn profile(&self) -> &'static str {
        // Balanced first: some types share values between profiles.
        [1, 0, 2]
            .into_iter()
            .find(|index| self.kind().params.iter().all(|param| self.value(param) == param.presets[*index]))
            .map_or("custom", |index| PROFILES[index].0)
    }

    pub fn profile_title(&self) -> &'static str {
        let profile = self.profile();
        PROFILES.iter().find(|(key, _)| *key == profile).map_or("Custom", |(_, title)| title)
    }

    pub fn set_profile(&mut self, key: &str) {
        let Some(index) = PROFILES.iter().position(|(profile, _)| *profile == key) else { return };
        for param in self.kind().params {
            self.set(param.key, param.presets[index]);
        }
    }

    /// The packet engine's command for these settings.
    pub fn command(&self) -> String {
        let mut command = format!("CONFIG\ttype={}", self.kind);
        for param in self.kind().params {
            command.push_str(&format!("\t{}={}", param.key, self.value(param)));
        }
        command
    }

    /// `legacy` is the FQ-CoDel profile saved by versions before 0.2.7.
    pub fn from_value(value: Option<&Value>, legacy: &str) -> Self {
        let mut shaping = Self::default();
        let Some(value) = value.filter(|value| value.is_object()) else {
            shaping.set_profile(legacy);
            return shaping;
        };
        for kind in &KINDS {
            shaping.kind = kind.key;
            for param in kind.params {
                if let Some(number) = value["settings"][kind.key][param.key].as_u64() {
                    shaping.set(param.key, number.min(u32::MAX as u64) as u32);
                }
            }
        }
        shaping.set_kind(value["type"].as_str().unwrap_or_default());
        shaping
    }

    pub fn to_value(&self) -> Value {
        let mut settings = serde_json::Map::new();
        for ((kind, param), value) in &self.values {
            settings.entry(*kind).or_insert_with(|| json!({}))[*param] = json!(value);
        }
        json!({ "type": self.kind, "settings": settings })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_profiles_carry_over() {
        let shaping = Shaping::from_value(None, "latency");
        assert_eq!(shaping.command(), "CONFIG\ttype=fq_codel\ttarget=5\tinterval=2000\tspacing=1000\tquantum=1514\tburst=2\tbuffer=500\thost=0\tecn=0");
        assert_eq!(shaping.profile(), "latency");
        assert_eq!(Shaping::from_value(None, "balanced"), Shaping::default());
    }

    #[test]
    fn each_type_keeps_its_own_settings() {
        let mut shaping = Shaping::default();
        shaping.set("target", 9999);
        assert_eq!(shaping.value(&shaping.kind().params[0]), 500);
        assert_eq!(shaping.profile(), "custom");
        shaping.set_kind("policer");
        assert_eq!(shaping.profile(), "balanced");
        shaping.set("burst", 300);
        assert_eq!(shaping.command(), "CONFIG\ttype=policer\tburst=300");
        let again = Shaping::from_value(Some(&shaping.to_value()), "latency");
        assert_eq!(again, shaping);
        shaping.set_kind("fq_codel");
        assert_eq!(shaping.profile(), "custom");
        shaping.set_profile("balanced");
        assert_eq!(shaping.profile(), "balanced");
    }

    /// Every "Learn more" link leads to a heading that exists, and the guide gives the
    /// same values as the app.
    #[test]
    fn guides_match_the_settings() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/guides/bandwidth-limiting");
        let section = |url: &str| {
            let (page, anchor) = url.strip_prefix(guide!("")).expect("a page of our own").split_once('#').unwrap_or((url.strip_prefix(guide!("")).unwrap(), ""));
            let text = std::fs::read_to_string(folder.join(page)).expect(page).replace('\r', "");
            if anchor.is_empty() {
                return text;
            }
            let slug = |line: &str| line.trim_start_matches('#').trim().to_lowercase().replace(' ', "-").replace(|c: char| !c.is_alphanumeric() && c != '-', "");
            let mut lines = text.lines().skip_while(|line| !(line.starts_with('#') && slug(line) == anchor));
            assert!(lines.next().is_some(), "{url}");
            lines.take_while(|line| !line.starts_with('#')).collect::<Vec<_>>().join("\n")
        };
        section(PROFILES_GUIDE);
        for kind in &KINDS {
            assert!(section(kind.url).starts_with(&format!("# {}\n", kind.title)));
            for param in kind.params {
                let text = section(param.url);
                if param.is_switch() {
                    assert!(text.contains("**off** in every profile"), "{}", param.title);
                    continue;
                }
                let [low, balanced, high] = param.presets;
                let unit = param.unit;
                let row = format!("| {low} {unit} | {balanced} {unit} | {high} {unit} | {} to {} {unit} |", param.min, param.max);
                let found = text.lines().any(|line| line == row || line == format!("| {} {row}", kind.title));
                assert!(found, "{} {}: {row}", kind.title, param.title);
            }
        }
    }

    #[test]
    fn every_profile_is_within_range() {
        for kind in &KINDS {
            for param in kind.params {
                assert!(param.presets.iter().all(|value| (param.min..=param.max).contains(value)), "{} {}", kind.key, param.key);
            }
            for (profile, _) in PROFILES {
                let mut shaping = Shaping::default();
                shaping.set_kind(kind.key);
                shaping.set_profile(profile);
                assert_eq!(shaping.profile(), profile, "{}", kind.key);
            }
        }
    }
}
