//! The emoji of the picker: six groups, each emoji with the English words it is found by.

use std::collections::HashMap;
use std::sync::OnceLock;

use vizamba_storage::textmatch::fold;

use crate::i18n::{self, Language};

/// A group: its name (translated by the caller), the emoji that stands for it on its tab, and its emoji.
pub struct Group {
    pub name: &'static str,
    pub tab: &'static str,
    pub emoji: &'static [(&'static str, &'static str)],
}

pub const GROUPS: &[Group] = &[
    Group {
        name: "Faces",
        tab: "😀",
        emoji: &[
            ("😀", "grin smile happy"), ("😃", "smile happy open"), ("😄", "smile happy laugh"), ("😁", "grin beam"), ("😆", "laugh squint"), ("😅", "sweat laugh relief"),
            ("😂", "joy tears laugh lol"), ("🤣", "rofl floor laugh"), ("🙂", "slight smile"), ("😊", "blush smile happy"), ("😇", "angel halo innocent"), ("🥰", "love hearts adore"),
            ("😍", "heart eyes love"), ("🤩", "star struck wow"), ("😘", "kiss blow"), ("😋", "yum tasty delicious"), ("😛", "tongue playful"), ("😜", "wink tongue silly"),
            ("🤪", "crazy zany wild"), ("🤔", "think thinking hmm"), ("🤨", "eyebrow doubt suspicious"), ("😐", "neutral meh"), ("😑", "expressionless blank"), ("😶", "silent mouthless"),
            ("🙄", "eye roll"), ("😏", "smirk"), ("😴", "sleep sleepy zzz"), ("😌", "relieved calm"), ("😎", "cool sunglasses"), ("🤓", "nerd glasses"),
            ("🥳", "party celebrate birthday"), ("😕", "confused"), ("😟", "worried"), ("🙁", "frown sad"), ("😮", "surprised open mouth"), ("😲", "astonished shock"),
            ("😳", "flushed embarrassed"), ("🥺", "pleading puppy eyes"), ("😢", "cry sad tear"), ("😭", "sob crying loud"), ("😱", "scream fear shock"), ("😖", "confounded"),
            ("😞", "disappointed"), ("😤", "triumph huff angry"), ("😡", "angry mad rage"), ("🤬", "swearing cursing angry"), ("🤯", "mind blown exploding head"), ("🥵", "hot sweating"),
            ("🥶", "cold freezing"), ("🤢", "nauseated sick"), ("🤮", "vomit sick"), ("🤧", "sneeze cold"), ("😷", "mask sick"), ("🤒", "fever thermometer"),
            ("🤠", "cowboy hat"), ("🤡", "clown"), ("👻", "ghost halloween"), ("💀", "skull dead"), ("👽", "alien"), ("🤖", "robot"),
        ],
    },
    Group {
        name: "People and hands",
        tab: "👍",
        emoji: &[
            ("👍", "thumbs up yes good like"), ("👎", "thumbs down no bad dislike"), ("👌", "ok perfect"), ("✌️", "victory peace"), ("🤞", "fingers crossed luck"), ("🤟", "love you"),
            ("🤘", "rock horns metal"), ("🤙", "call me shaka"), ("👈", "point left"), ("👉", "point right"), ("👆", "point up"), ("👇", "point down"),
            ("👋", "wave hello bye"), ("🤚", "raised back hand"), ("🖐️", "hand fingers splayed"), ("✋", "stop high five hand"), ("👏", "clap applause bravo"), ("🙌", "raising hands celebrate hooray"),
            ("🙏", "pray thanks please"), ("🤝", "handshake deal"), ("💪", "muscle strong flex"), ("🫶", "heart hands"), ("🫡", "salute"), ("🤷", "shrug"),
            ("🤦", "facepalm"), ("🙋", "raising hand"), ("💃", "dance dancer woman"), ("🕺", "dance dancer man"), ("🧑‍🎤", "singer artist rockstar"), ("🧑‍🎧", "headphones listener dj"),
        ],
    },
    Group {
        name: "Hearts and signs",
        tab: "❤️",
        emoji: &[
            ("❤️", "red heart love"), ("🧡", "orange heart"), ("💛", "yellow heart"), ("💚", "green heart"), ("💙", "blue heart"), ("💜", "purple heart"),
            ("🖤", "black heart"), ("🤍", "white heart"), ("💔", "broken heart"), ("❣️", "heart exclamation"), ("💕", "two hearts"), ("💖", "sparkling heart"),
            ("💗", "growing heart"), ("💘", "heart arrow cupid"), ("💯", "hundred perfect score"), ("💥", "boom collision"), ("✨", "sparkles shine"), ("🔥", "fire hot lit"),
            ("⭐", "star favourite"), ("🌟", "glowing star"), ("💫", "dizzy star"), ("⚡", "lightning bolt energy"), ("🌈", "rainbow"), ("☀️", "sun sunny"),
            ("🌙", "moon night"), ("❄️", "snow snowflake cold"), ("✅", "check done yes"), ("❌", "cross no wrong"), ("❓", "question"), ("❗", "exclamation important"),
            ("⚠️", "warning caution"), ("🚫", "prohibited no"),
        ],
    },
    Group {
        name: "Animals and nature",
        tab: "🐶",
        emoji: &[
            ("🐶", "dog puppy"), ("🐱", "cat kitten"), ("🐭", "mouse"), ("🐹", "hamster"), ("🐰", "rabbit bunny"), ("🦊", "fox"),
            ("🐻", "bear"), ("🐼", "panda"), ("🐨", "koala"), ("🐯", "tiger"), ("🦁", "lion"), ("🐮", "cow"),
            ("🐷", "pig"), ("🐸", "frog"), ("🐵", "monkey"), ("🐔", "chicken"), ("🐧", "penguin"), ("🐦", "bird"),
            ("🦄", "unicorn"), ("🐝", "bee honey"), ("🦋", "butterfly"), ("🐢", "turtle"), ("🐙", "octopus"), ("🐬", "dolphin"),
            ("🌸", "cherry blossom flower"), ("🌹", "rose flower"), ("🌻", "sunflower"), ("🌲", "tree evergreen"), ("🍀", "clover luck"), ("🍁", "maple leaf autumn"),
        ],
    },
    Group {
        name: "Food and drink",
        tab: "🍕",
        emoji: &[
            ("🍎", "apple red fruit"), ("🍌", "banana fruit"), ("🍓", "strawberry fruit"), ("🍉", "watermelon fruit"), ("🍑", "peach fruit"), ("🥑", "avocado"),
            ("🌶️", "chili pepper hot spicy"), ("🍕", "pizza"), ("🍔", "burger hamburger"), ("🍟", "fries chips"), ("🌮", "taco"), ("🍣", "sushi"),
            ("🍩", "donut doughnut"), ("🍪", "cookie biscuit"), ("🎂", "birthday cake"), ("🍫", "chocolate"), ("🍿", "popcorn movie"), ("☕", "coffee tea hot drink"),
            ("🍺", "beer"), ("🍷", "wine"), ("🥂", "cheers champagne toast"), ("🍾", "champagne bottle celebrate"),
        ],
    },
    Group {
        name: "Music and things",
        tab: "🎵",
        emoji: &[
            ("🎵", "music note"), ("🎶", "music notes melody"), ("🎤", "microphone sing karaoke"), ("🎧", "headphones listen"), ("🎸", "guitar rock"), ("🎹", "piano keyboard"),
            ("🥁", "drum"), ("🎺", "trumpet"), ("🎷", "saxophone jazz"), ("🎻", "violin"), ("📻", "radio"), ("🎼", "score sheet music"),
            ("🎉", "party popper celebrate tada"), ("🎊", "confetti ball"), ("🎁", "gift present"), ("🏆", "trophy winner"), ("🥇", "gold medal first"), ("⚽", "football soccer ball"),
            ("🏀", "basketball"), ("🎮", "game controller video"), ("🎲", "dice game"), ("🚀", "rocket launch"), ("✈️", "plane travel"), ("🚗", "car drive"),
            ("🏠", "home house"), ("💡", "idea light bulb"), ("📱", "phone mobile"), ("💻", "laptop computer"), ("📷", "camera photo"), ("🔔", "bell notification"),
            ("🔑", "key"), ("💎", "gem diamond"), ("💰", "money bag"), ("🕯️", "candle"), ("🎈", "balloon"), ("🪩", "disco ball mirror ball"),
        ],
    },
];

/// Every emoji whose words contain `query` (case does not matter), in the order of the groups.
pub fn search(query: &str) -> Vec<&'static str> {
    search_in(query, shown)
}

/// An emoji's words in the language shown, else in English. They are kept apart from the program's texts: they are search
/// words that only Turkish and Spanish have, and would count against every other language's translated share.
pub fn shown(words: &'static str) -> &'static str {
    static TR: OnceLock<HashMap<&str, &str>> = OnceLock::new();
    static ES: OnceLock<HashMap<&str, &str>> = OnceLock::new();
    let table = match i18n::current() {
        Language::Turkish => TR.get_or_init(|| rows(include_str!("emoji_tr.tsv"))),
        Language::Spanish => ES.get_or_init(|| rows(include_str!("emoji_es.tsv"))),
        _ => return words,
    };
    table.get(words).copied().unwrap_or(words)
}

fn rows(text: &'static str) -> HashMap<&'static str, &'static str> {
    text.lines().filter_map(|l| l.split_once('\t')).collect()
}

/// By the English words or by the words of the language shown, folded as every search is (İ, accents).
fn search_in(query: &str, shown: impl Fn(&'static str) -> &'static str) -> Vec<&'static str> {
    let q = fold(query);
    if q.is_empty() {
        return Vec::new();
    }
    let found = |(e, words): &&(&'static str, &'static str)| *e == query.trim() || words.contains(&q) || fold(shown(words)).contains(&q);
    GROUPS.iter().flat_map(|g| g.emoji.iter()).filter(found).map(|(e, _)| *e).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emoji_are_found_by_their_words_in_the_language_shown() {
        let turkish = |w: &'static str| if w == "fire hot lit" { "ateş sıcak" } else { w };
        assert!(search_in("ATEŞ", turkish).contains(&"🔥"));
        assert!(search_in("Fire", turkish).contains(&"🔥"), "the English words still find it");
        assert!(search_in("   ", turkish).is_empty());
    }

    #[test]
    fn every_emoji_has_words_in_turkish_and_spanish() {
        for (language, table) in [("tr", include_str!("emoji_tr.tsv")), ("es", include_str!("emoji_es.tsv"))] {
            let have: std::collections::HashSet<&str> = table.lines().filter_map(|l| l.split_once('\t')).filter(|(_, v)| !v.is_empty()).map(|(k, _)| k).collect();
            let missing: Vec<&str> = GROUPS.iter().flat_map(|g| g.emoji).map(|(_, w)| *w).filter(|w| !have.contains(w)).collect();
            assert!(missing.is_empty(), "{language}: {missing:?}");
        }
    }

    #[test]
    fn emoji_are_found_by_their_words() {
        assert!(search("fire").contains(&"🔥"));
        assert!(search("  HEART ").contains(&"❤️") && search("heart").contains(&"😍"));
        assert!(search("nothing like this").is_empty());
        assert!(search("").is_empty());
    }

    #[test]
    fn every_emoji_is_listed_once() {
        let mut seen = std::collections::HashSet::new();
        for g in GROUPS {
            for (e, words) in g.emoji {
                assert!(seen.insert(*e), "{e} twice");
                assert!(!words.is_empty());
            }
        }
    }
}
