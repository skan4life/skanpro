//! What the eyes on SKANPro's own pages feel when something is typed in the
//! new tab page's box (D-150): a mood read from the words, the little faces
//! people type (`:))`, `T_T`, `<3`) and emoji. No AI and nothing sent
//! anywhere: a list of words, a few patterns and the rule that the last
//! thing said wins. The window reads it with the same message that brings
//! the box its suggestions, so it costs the page nothing; the page only
//! draws the face (`assets/pages/eyes.js`).

use serde::Serialize;
use std::collections::HashMap;
use std::sync::OnceLock;

/// The faces the eyes can make for what is typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mood {
    /// Smiling eyes (^^).
    Happy,
    /// Smiling eyes that bounce.
    Laugh,
    /// Heart pupils, blushing, hearts going up.
    Love,
    /// Big shiny pupils, blushing.
    Cute,
    /// Looking down, blushing.
    Shy,
    /// One eye shut for a moment.
    Wink,
    /// Star pupils and sparkles.
    Excited,
    /// Smiling, with a drop of drool.
    Yummy,
    /// Sunglasses down for a moment, a sparkle.
    Proud,
    /// Wide open, tiny pupils, brows up, a "!".
    Surprised,
    /// Tiny pupils, worried brows, a sweat drop, trembling.
    Scared,
    /// Worried brows, a sweat drop, glancing about.
    Nervous,
    /// Lids drooping outwards, looking down.
    Sad,
    /// Sad, with tears.
    Cry,
    /// Flat half-shut lids and a side look ("-_-").
    Annoyed,
    /// Lids and brows down towards the middle, the anger mark.
    Angry,
    /// One brow up, the head a little on one side.
    Curious,
    /// Brows each their own way, a "?".
    Confused,
    /// Heavy lids, a slow blink.
    Sleepy,
    /// The pupils go round.
    Dizzy,
}

impl Mood {
    /// The name the page knows it by.
    pub fn name(self) -> &'static str {
        match self {
            Mood::Happy => "happy",
            Mood::Laugh => "laugh",
            Mood::Love => "love",
            Mood::Cute => "cute",
            Mood::Shy => "shy",
            Mood::Wink => "wink",
            Mood::Excited => "excited",
            Mood::Yummy => "yummy",
            Mood::Proud => "proud",
            Mood::Surprised => "surprised",
            Mood::Scared => "scared",
            Mood::Nervous => "nervous",
            Mood::Sad => "sad",
            Mood::Cry => "cry",
            Mood::Annoyed => "annoyed",
            Mood::Angry => "angry",
            Mood::Curious => "curious",
            Mood::Confused => "confused",
            Mood::Sleepy => "sleepy",
            Mood::Dizzy => "dizzy",
        }
    }

    /// Said after "not" (`không vui`, `not happy`): what it turns into.
    fn negated(self) -> Option<Mood> {
        match self {
            Mood::Happy | Mood::Laugh | Mood::Excited | Mood::Love | Mood::Cute | Mood::Yummy => Some(Mood::Sad),
            Mood::Sad | Mood::Cry => Some(Mood::Happy),
            // "không sợ": brave.
            Mood::Scared => Some(Mood::Proud),
            _ => None,
        }
    }
}

/// Words and phrases, lowercase, written with their marks. Typed with no
/// marks at all (as many type Vietnamese), a word still counts, unless a
/// leading `=` says the bare letters mean something else as well (`=cơm`:
/// "com" ends an address). A word of three letters or fewer counts bare
/// only with a leading `~` (`~đm`): "an", "so", "ma" mean too much else.
const WORDS: &[(Mood, &[&str])] = &[
    (
        Mood::Happy,
        &[
            "vui", "vui vẻ", "vui quá", "happy", "hạnh phúc", "yay", "yeah", "yeahh", "tuyệt", "tuyệt vời", "awesome", "great",
            "hihihi", "sướng", "phấn khởi", "nice", "hay quá", "tốt quá", "ok luôn", "smile", "mỉm cười",
        ],
    ),
    (
        Mood::Laugh,
        &[
            "=cười", "buồn cười", "=hài", "hài hước", "hài vãi", "lol", "lmao", "lmfao", "rofl", "funny", "meme", "memes", "joke",
            "jokes", "troll", "vui nhộn", "truyện cười", "cười té ghế", "cười xỉu", "hề", "=hề",
        ],
    ),
    (
        Mood::Love,
        &[
            "~yêu", "~iu", "thương", "love", "loves", "lovely", "crush", "người yêu", "~ny", "bạn gái", "bạn trai", "girlfriend",
            "boyfriend", "valentine", "hôn", "kiss", "cưới", "wedding", "hẹn hò", "thả thính", "honey", "darling", "romantic",
            "lãng mạn", "anh yêu", "em yêu", "tình yêu",
        ],
    ),
    (
        Mood::Cute,
        &[
            "mèo", "mèo con", "=meo", "~cún", "cún con", "chó con", "puppy", "puppies", "kitten", "kittens", "cat", "cats", "dog",
            "dogs", "gấu bông", "teddy", "panda", "gấu trúc", "thỏ", "bunny", "rabbit", "hamster", "capybara", "baby", "em bé",
            "dễ thương", "cute", "kawaii", "đáng yêu", "xinh xắn", "pikachu", "kitty", "chibi", "uwu", "owo", "corgi", "shiba",
            "cún cưng", "mèo cưng", "chim cánh cụt", "penguin",
        ],
    ),
    (
        Mood::Shy,
        &[
            "cảm ơn", "cám ơn", "thanks", "thank", "thank you", "~tks", "~thx", "xin lỗi", "sorry", "ngại", "ngại quá", "mắc cỡ",
            "shy", "blush", "đẹp trai", "xinh gái", "beautiful", "handsome", "khen", "dễ thương quá",
        ],
    ),
    (Mood::Wink, &["hello", "~hi", "hey", "chào", "=chao", "xin chào", "alo", "hế lô", "hellu", "howdy", "chào bạn", "hi there"]),
    (
        Mood::Excited,
        &[
            "tiền", "money", "lương", "salary", "thưởng", "bonus", "trúng", "trúng số", "xổ số", "vietlott", "lottery", "jackpot",
            "bitcoin", "btc", "crypto", "giá vàng", "sale", "giảm giá", "khuyến mãi", "free", "miễn phí", "game", "games",
            "liên quân", "minecraft", "roblox", "genshin", "pubg", "valorant", "du lịch", "travel", "concert", "win", "thắng",
            "vô địch", "champion", "goal", "bàn thắng", "sinh nhật", "birthday", "party", "tiệc", "noel", "christmas", "giáng sinh",
            "~tết", "năm mới", "new year", "chúc mừng", "congrats", "congratulations", "quà", "gift", "lì xì", "pháo hoa",
            "fireworks", "wow wow", "siêu", "đỉnh", "đỉnh cao", "xịn", "amazing",
        ],
    ),
    (
        Mood::Yummy,
        &[
            "=ăn", "đói", "đói bụng", "phở", "~bún", "bún bò", "bún chả", "=cơm", "cơm tấm", "bánh mì", "banh mi", "bánh", "trà sữa",
            "cà phê", "coffee", "pizza", "sushi", "lẩu", "gà rán", "kfc", "burger", "=kem", "ice cream", "=chè", "=ốc", "nướng",
            "bbq", "food", "recipe", "recipes", "món ngon", "nấu ăn", "cooking", "ngon", "delicious", "yummy", "snack", "ăn vặt",
            "bánh tráng", "bánh tráng trộn", "mì cay", "ramen", "noodle", "noodles", "bánh xèo", "gỏi cuốn", "chocolate",
            "socola", "bánh ngọt", "cake", "dessert", "buffet", "hải sản", "seafood",
        ],
    ),
    (Mood::Proud, &["skanpro", "skan pro", "xuất sắc", "giỏi quá", "ngầu", "cool", "number one", "best browser", "trình duyệt tốt nhất"]),
    (
        Mood::Surprised,
        &[
            "wow", "woa", "woah", "whoa", "omg", "oh my god", "trời", "trời ơi", "troi oi", "ối", "ối giời", "ôi", "thật á",
            "thật sao", "really", "what", "~vl", "~vcl", "~vkl", "vãi", "vãi chưởng", "shock", "sốc", "bất ngờ", "surprise",
            "gì cơ", "hả trời", "unbelievable", "không thể tin",
        ],
    ),
    (
        Mood::Scared,
        &[
            "sợ", "sợ hãi", "sợ quá", "kinh dị", "horror", "scary", "ghost", "ghosts", "ma quỷ", "con ma", "phim ma", "zombie",
            "quỷ", "nhện", "spider", "rắn", "snake", "gián", "creepy", "jump scare", "halloween", "kinh khủng", "đáng sợ", "ác mộng",
            "nightmare", "chết tiệt", "nguy hiểm", "danger",
        ],
    ),
    (
        Mood::Nervous,
        &[
            "lỗi", "error", "bug", "bugs", "crash", "hỏng", "sập", "đề thi", "thi cử", "kiểm tra", "deadline", "exam", "exams",
            "phỏng vấn", "interview", "nợ", "debt", "trễ", "muộn", "late", "virus", "hack", "bị hack", "mất mật khẩu", "quên mật khẩu",
            "lo lắng", "lo quá", "hồi hộp", "căng thẳng", "stress", "panic", "khẩn cấp",
        ],
    ),
    (
        Mood::Sad,
        &[
            "buồn", "sad", "=chán", "chán quá", "cô đơn", "lonely", "thất tình", "chia tay", "breakup", "break up", "nhớ", "miss you",
            "nhớ em", "nhớ anh", "tạm biệt", "bye", "goodbye", "depressed", "trầm cảm", "=đau", "đau lòng", "ốm", "bệnh", "sick",
            "fail", "trượt", "rớt", "tiếc", "hic", "hix", "hjc", "thất vọng", "disappointed", "tủi thân", "sorry for",
            "heartbroken", "mệt mỏi quá",
        ],
    ),
    (Mood::Cry, &["khóc", "khoc", "cry", "crying", "nước mắt", "tears", "khóc lóc", "khóc thét", "rơi nước mắt", "sob"]),
    (
        Mood::Annoyed,
        &[
            "ghét", "đáng ghét", "khó chịu", "phiền", "phiền quá", "annoying", "hate", "ugh", "bó tay", "lag", "giật lag", "=chậm",
            "~ngu", "stupid", "dumb", "spam", "quảng cáo", "ads", "chrome", "google chrome", "edge", "microsoft edge", "cốc cốc",
            "coccoc", "firefox", "opera", "brave", "safari", "internet explorer", "vivaldi", "mệt ghê", "nhảm", "vô duyên",
        ],
    ),
    (
        Mood::Angry,
        &[
            "tức quá", "tức giận", "tức điên", "tức chết", "giận", "cáu", "~bực", "bực mình", "điên", "điên tiết", "angry", "mad", "rage", "furious", "~đm", "~đmm",
            "~đcm", "~cmm", "~clm", "đéo", "đếch", "fuck", "fck", "shit", "wtf", "bitch", "damn", "cút", "biến đi", "im đi",
        ],
    ),
    (
        Mood::Curious,
        &[
            "tại sao", "vì sao", "why", "how", "là gì", "la gi", "what is", "hmm", "hm", "hừm", "bí ẩn", "mystery", "how to",
            "cách", "làm sao", "như thế nào", "thế nào", "ở đâu", "where", "when", "khi nào", "who", "ai là",
        ],
    ),
    (Mood::Confused, &["ủa", "=hả", "là sao", "gì vậy", "sao vậy", "huh", "khó hiểu", "confused", "rối", "lú", "hoang mang", "wtf là gì"]),
    (
        Mood::Sleepy,
        &[
            "ngủ", "ngu ngon", "ngủ ngon", "buồn ngủ", "sleep", "sleepy", "tired", "=mệt", "zzz", "good night", "goodnight",
            "chúc ngủ ngon", "ngáp", "yawn", "thức khuya", "mất ngủ", "insomnia", "nap", "ngủ trưa",
        ],
    ),
    (Mood::Dizzy, &["chóng mặt", "dizzy", "say rượu", "drunk", "nhậu", "xỉn", "lú lẫn", "quay cuồng"]),
];

/// The little faces people type, and emoji. A typed face counts on its
/// own, at the end of a word (`vui:))`), and with its last sign repeated
/// (`=)))))`); an emoji anywhere.
const FACES: &[(Mood, &[&str])] = &[
    (Mood::Happy, &[":)", ":-)", "(:", "^^", "^_^", "^.^", ":d", "=d", ":>", "😊", "🙂", "😀", "😃", "😄", "😁", "☺"]),
    (Mood::Laugh, &[":))", "=))", "=)", "xd", ":v", "😂", "🤣", "😆", "😹"]),
    (Mood::Love, &["<3", "❤", "♥", "💕", "💖", "💗", "💘", "😍", "🥰", "😘", "😻", "💞"]),
    (Mood::Cute, &[":3", "🥺", "🐱", "🐶", "🐰", "🐼", "🐹", "🐧"]),
    (Mood::Shy, &[">///<", "😳", "🙈", "☺️"]),
    (Mood::Wink, &[";)", ";-)", ";d", "😉", "😜", "👋"]),
    (Mood::Excited, &["🤩", "🎉", "✨", "🥳", "💰", "🤑", "🎁", "🎊", "🔥"]),
    (Mood::Yummy, &["😋", "🤤", "🍕", "🍜", "🍔", "🍣", "🍰", "🍦", "🧋"]),
    (Mood::Proud, &["😎", "💪", "👑", "🏆"]),
    (Mood::Surprised, &[":o", ":-o", "o_o", "o.o", "😮", "😲", "😯", "🤯", "‼"]),
    (Mood::Scared, &["😱", "😨", "😰", "👻", "💀", "🕷", "🎃"]),
    (Mood::Nervous, &["😅", "😬", "😓", "^^'", "^^;"]),
    (Mood::Sad, &[":(", ":-(", ":((", "=((", "=(", "😢", "☹", "🙁", "😞", "😔", "💔", "🥲", "😟"]),
    (Mood::Cry, &["t_t", "t.t", "t^t", ";_;", ":'(", "😭", "😿"]),
    (Mood::Annoyed, &["-_-", "-.-", "😒", "🙄", "😑", "😤", "🤦"]),
    (Mood::Angry, &[">:(", ">.<", "😡", "😠", "🤬", "💢", "👿"]),
    (Mood::Curious, &["🤔", "🧐", "o.o?"]),
    (Mood::Confused, &["o.o??", "😕", "🤨", "😵‍💫"]),
    (Mood::Sleepy, &["😴", "💤", "🥱", "😪", "-.-zz"]),
    (Mood::Dizzy, &["@_@", "😵", "🥴", "🌀"]),
];

/// Words that turn what follows around ("không vui", "not happy").
const NOT: &[&str] = &["không", "=ko", "chẳng", "chả", "hông", "hổng", "chưa", "not", "never", "dont", "don't", "isnt", "chẳng hề", "đéo"];

/// Swear-like words that, right after a word with a mood, only make it
/// stronger ("vui vl"): they do not change it.
const STRONGER: &[&str] = &["vl", "vcl", "vkl", "vãi", "quá", "lắm", "vãi chưởng"];

/// A word of a phrase, as matched.
#[derive(Debug)]
struct Word {
    /// Lowercase, with its marks.
    text: String,
    /// Without marks.
    bare: String,
    /// Only typed with its marks (or as it is, if it has none) counts.
    exact: bool,
}

#[derive(Debug)]
struct Entry {
    words: Vec<Word>,
    mood: Mood,
}

fn word(raw: &str) -> Vec<Word> {
    let (flag, rest) = match raw.chars().next() {
        Some(c @ ('=' | '~')) => (Some(c), &raw[c.len_utf8()..]),
        _ => (None, raw),
    };
    rest.split(' ')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let bare = fold(w);
            let marked = bare != w;
            let short = bare.chars().count() <= 3 && marked;
            Word { text: w.to_string(), bare, exact: flag == Some('=') || (short && flag != Some('~')) }
        })
        .collect()
}

/// Entries by the bare letters of their last word: a phrase is found at
/// the word that ends it.
fn index() -> &'static HashMap<String, Vec<Entry>> {
    static INDEX: OnceLock<HashMap<String, Vec<Entry>>> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut map: HashMap<String, Vec<Entry>> = HashMap::new();
        for (mood, list) in WORDS {
            for raw in *list {
                let words = word(raw);
                if let Some(last) = words.last() {
                    map.entry(last.bare.clone()).or_default().push(Entry { words, mood: *mood });
                }
            }
        }
        map
    })
}

/// The faces by their first sign, emoji and typed apart, each with its
/// place in `FACES` (on a tie of length the earlier one wins): a text is
/// looked at once, sign by sign, not once per face.
struct FaceTable {
    emoji: HashMap<char, Vec<(usize, Mood, Vec<char>)>>,
    typed: HashMap<char, Vec<(usize, Mood, Vec<char>)>>,
}

fn faces() -> &'static FaceTable {
    static FACE_TABLE: OnceLock<FaceTable> = OnceLock::new();
    FACE_TABLE.get_or_init(|| {
        let mut table = FaceTable { emoji: HashMap::new(), typed: HashMap::new() };
        let mut n = 0;
        for (mood, list) in FACES {
            for face in *list {
                let chars: Vec<char> = face.chars().collect();
                let side = if face.is_ascii() { &mut table.typed } else { &mut table.emoji };
                side.entry(chars[0]).or_default().push((n, *mood, chars));
                n += 1;
            }
        }
        table
    })
}

fn listed(list: &[&str], token: &Token) -> bool {
    list.iter().any(|raw| word(raw).first().is_some_and(|w| matches(w, token)))
}

/// The letter without its Vietnamese marks (`ồ` → `o`, `đ` → `d`);
/// combining marks are dropped.
fn fold_char(c: char) -> Option<char> {
    const GROUPS: &[(char, &str)] = &[
        ('a', "àáạảãâầấậẩẫăằắặẳẵ"),
        ('e', "èéẹẻẽêềếệểễ"),
        ('i', "ìíịỉĩ"),
        ('o', "òóọỏõôồốộổỗơờớợởỡ"),
        ('u', "ùúụủũưừứựửữ"),
        ('y', "ỳýỵỷỹ"),
        ('d', "đ"),
    ];
    if ('\u{300}'..='\u{36f}').contains(&c) {
        return None;
    }
    if c.is_ascii() {
        return Some(c);
    }
    for (plain, marked) in GROUPS {
        if marked.contains(c) {
            return Some(*plain);
        }
    }
    Some(c)
}

fn fold(text: &str) -> String {
    text.chars().filter_map(fold_char).collect()
}

/// Runs of three or more of one letter made one (`yêuuuu` → `yêu`), or
/// with `to_one`, runs of two as well.
fn squeeze(text: &str, to_one: bool) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let mut j = i;
        while j < chars.len() && chars[j] == chars[i] {
            j += 1;
        }
        let run = j - i;
        let keep = if run >= 3 || (to_one && run == 2) { 1 } else { run };
        out.extend(std::iter::repeat_n(chars[i], keep));
        i = j;
    }
    out
}

/// A word as typed: its forms, and where it ends (in characters).
#[derive(Debug)]
struct Token {
    /// As typed, then with long runs of a letter shortened.
    forms: Vec<String>,
    /// The same without marks.
    bare: Vec<String>,
    /// Typed with marks: only the same marks match.
    marked: bool,
    end: usize,
}

fn token(text: &str, end: usize) -> Token {
    let mut forms = vec![text.to_string()];
    for to_one in [false, true] {
        let s = squeeze(text, to_one);
        if !forms.contains(&s) {
            forms.push(s);
        }
    }
    let bare: Vec<String> = forms.iter().map(|f| fold(f)).collect();
    // Marks typed as separate characters compare by the bare letters.
    let combining = text.chars().any(|c| ('\u{300}'..='\u{36f}').contains(&c));
    let marked = bare[0] != text && !combining;
    Token { forms, bare, marked, end }
}

fn matches(word: &Word, token: &Token) -> bool {
    if token.marked || word.exact {
        return token.forms.contains(&word.text);
    }
    token.bare.contains(&word.bare)
}

/// A chunk that names a place, not words: an address.
fn is_address(chunk: &str) -> bool {
    if chunk.contains("://") || chunk.starts_with("www.") {
        return true;
    }
    let chars: Vec<char> = chunk.chars().collect();
    chars.windows(3).any(|w| w[1] == '.' && w[0].is_alphanumeric() && w[2].is_alphabetic())
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || ('\u{300}'..='\u{36f}').contains(&c)
}

/// `t` made only of these two-letter syllables, at least twice
/// (`hahaha`, `hihi`, `huhu`), a last lone letter allowed (`hahah`).
fn repeats(t: &str, syllables: &[&str]) -> bool {
    let mut rest = t;
    let mut n = 0;
    while !rest.is_empty() {
        if let Some(s) = syllables.iter().find(|s| rest.starts_with(**s)) {
            rest = &rest[s.len()..];
            n += 1;
        } else if rest.len() == 1 && syllables.iter().any(|s| s.starts_with(rest)) {
            rest = "";
        } else {
            return false;
        }
    }
    n >= 2
}

/// Letters struck at random (`asdfghjkl`, `jkjkjk`): next to no vowels.
fn is_mash(t: &str) -> bool {
    if !t.chars().all(|c| c.is_ascii_alphabetic()) {
        return false;
    }
    let n = t.len();
    let vowels = t.chars().filter(|c| "aeiouy".contains(*c)).count();
    (n >= 6 && vowels == 0) || (n >= 9 && vowels * 6 < n)
}

/// What was found where: the mood, the character it ends at, how long.
#[derive(Clone, Copy, Debug)]
struct Found {
    mood: Mood,
    end: usize,
    len: usize,
}

fn better(a: Option<Found>, b: Found) -> Option<Found> {
    match a {
        Some(a) if a.end > b.end || (a.end == b.end && a.len >= b.len) => Some(a),
        _ => Some(b),
    }
}

/// The face for what is typed: the mood of the last word, typed face or
/// emoji that has one, or none.
pub fn mood_of(typed: &str) -> Option<Mood> {
    let text: String = typed.chars().take(512).collect();
    let lower = text.to_lowercase();
    let chars: Vec<char> = lower.chars().collect();
    let mut found: Option<Found> = None;

    // Emoji, anywhere.
    let table = faces();
    for (i, c) in chars.iter().enumerate() {
        for (_, mood, face) in table.emoji.get(c).into_iter().flatten() {
            if chars[i..].starts_with(face) {
                found = better(found, Found { mood: *mood, end: i + face.len(), len: face.len() });
            }
        }
    }

    // Chunks between spaces: typed faces, then words.
    let mut tokens: Vec<Token> = Vec::new();
    let mut at = 0;
    for chunk in lower.split(' ') {
        let start = at;
        let len = chunk.chars().count();
        at += len + 1;
        if chunk.is_empty() {
            continue;
        }
        if let Some(f) = face_in(chunk) {
            found = better(found, Found { mood: f.mood, end: start + f.end, len: f.len });
        }
        if is_address(chunk) {
            continue;
        }
        // Words: runs of letters and digits ("don't" is one word).
        let cleaned: String = chunk.chars().map(|c| if c == '\'' || c == '’' { '\u{1}' } else { c }).collect();
        let mut word = String::new();
        for (i, c) in (start..).zip(cleaned.chars().chain(std::iter::once(' '))) {
            if is_word_char(c) {
                word.push(c);
            } else if c == '\u{1}' && !word.is_empty() {
                word.push('\'');
            } else {
                if !word.is_empty() {
                    let w = word.trim_end_matches('\'');
                    tokens.push(token(w, i));
                }
                word.clear();
            }
        }
    }

    // Words and phrases.
    let index = index();
    let mut moods: Vec<Option<Mood>> = vec![None; tokens.len()];
    for (i, t) in tokens.iter().enumerate() {
        let mut here: Option<Found> = None;
        let mut keys: Vec<&String> = t.bare.iter().collect();
        keys.dedup();
        for key in keys {
            for entry in index.get(key).into_iter().flatten() {
                let n = entry.words.len();
                if i + 1 < n {
                    continue;
                }
                let first = i + 1 - n;
                if entry.words.iter().zip(&tokens[first..=i]).all(|(w, t)| matches(w, t)) {
                    let mut mood = Some(entry.mood);
                    // "không vui": the word before turns it around.
                    if first > 0 && listed(NOT, &tokens[first - 1]) && !listed(NOT, &tokens[first]) {
                        mood = entry.mood.negated();
                    }
                    // "vui vl": only stronger.
                    if first > 0 && n == 1 && listed(STRONGER, t) && moods[first - 1].is_some() {
                        mood = moods[first - 1];
                    }
                    if let Some(mood) = mood {
                        let len: usize = tokens[first..=i].iter().map(|t| t.forms[0].chars().count()).sum();
                        here = better(here, Found { mood, end: t.end, len });
                    }
                }
            }
        }
        // Laughing and crying spelled out, letters struck at random.
        if here.is_none() {
            let len = t.forms[0].chars().count();
            let mood = if t.bare.iter().any(|b| repeats(b, &["ha", "he", "hi", "ho", "hj", "ka", "ke", "kh", "kk"]) || b.len() >= 3 && b.chars().all(|c| c == 'k')) {
                Some(Mood::Laugh)
            } else if t.bare.iter().any(|b| repeats(b, &["hu"])) {
                Some(Mood::Cry)
            } else if !t.marked && is_mash(&t.forms[0]) {
                Some(Mood::Dizzy)
            } else {
                None
            };
            if let Some(mood) = mood {
                here = Some(Found { mood, end: t.end, len });
            }
        }
        if let Some(f) = here {
            moods[i] = Some(f.mood);
            found = better(found, f);
        }
    }

    // Marks: "!!" and "??" where they are.
    for (pattern, mood) in [("!!", Mood::Surprised), ("??", Mood::Confused)] {
        if let Some(byte) = lower.rfind(pattern) {
            let end = lower[..byte].chars().count() + 2;
            found = better(found, Found { mood, end, len: 2 });
        }
    }
    if found.is_some() {
        return found.map(|f| f.mood);
    }
    // Nothing else: a question is a little curious, shouting startles.
    if text.trim_end().ends_with('?') {
        return Some(Mood::Curious);
    }
    let letters: Vec<char> = text.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.len() >= 5 && letters.iter().all(|c| !c.is_lowercase()) && letters.iter().filter(|c| c.is_uppercase()).count() >= 5 {
        return Some(Mood::Surprised);
    }
    None
}

/// A typed face in a chunk: the whole chunk, or at the end of a word,
/// its last sign maybe repeated. The longest such face wins.
fn face_in(chunk: &str) -> Option<Found> {
    // (place in FACES, mood, length)
    let mut best: Option<(usize, Mood, usize)> = None;
    let chars: Vec<char> = chunk.chars().collect();
    let table = &faces().typed;
    for start in 0..chars.len() {
        // Where it could start: at the chunk's start, or right after letters.
        if start > 0 && !is_word_char(chars[start - 1]) {
            break;
        }
        for (n, mood, face) in table.get(&chars[start]).into_iter().flatten() {
            let last = face[face.len() - 1];
            if chars[start..].starts_with(face) && chars[start + face.len()..].iter().all(|c| *c == last) {
                let len = face.len();
                if best.is_none_or(|(m, _, l)| len > l || (len == l && *n < m)) {
                    best = Some((*n, *mood, len));
                }
            }
        }
    }
    best.map(|(_, mood, len)| Found { mood, end: chars.len(), len })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(text: &str) -> Option<&'static str> {
        mood_of(text).map(Mood::name)
    }

    #[test]
    fn words_with_and_without_marks() {
        assert_eq!(m("phim buồn"), Some("sad"));
        assert_eq!(m("phim buon"), Some("sad"));
        assert_eq!(m("haha"), Some("laugh"));
        assert_eq!(m("hahahaha"), Some("laugh"));
        assert_eq!(m("hihi"), Some("laugh"));
        assert_eq!(m("kkkk"), Some("laugh"));
        assert_eq!(m("huhu"), Some("cry"));
        assert_eq!(m("tôi khóc"), Some("cry"));
        assert_eq!(m("yêu em"), Some("love"));
        assert_eq!(m("yeuuuu"), Some("love"));
        assert_eq!(m("mèo con dễ thương"), Some("cute"));
        assert_eq!(m("tức quá"), Some("angry"));
        assert_eq!(m("đáng ghét"), Some("annoyed"));
        assert_eq!(m("phim kinh dị"), Some("scared"));
        assert_eq!(m("hello"), Some("wink"));
        assert_eq!(m("phở hà nội"), Some("yummy"));
        assert_eq!(m("skanpro"), Some("proud"));
        assert_eq!(m("vui vẻ"), Some("happy"));
        assert_eq!(m("đề thi toán"), Some("nervous"));
    }

    #[test]
    fn a_marked_word_only_matches_the_same_marks() {
        // "buôn bán" (trade) is not "buồn" (sad).
        assert_eq!(m("buôn bán"), None);
        // "ngu" (dumb) is not "ngủ" (sleep) ...
        assert_eq!(m("ngu"), Some("annoyed"));
        assert_eq!(m("ngủ"), Some("sleepy"));
        // ... and "ngủ ngon" typed bare is still good night.
        assert_eq!(m("ngu ngon"), Some("sleepy"));
        // Short words need their marks: "an", "so", "com" mean other things.
        assert_eq!(m("an toàn"), None);
        assert_eq!(m("so sánh"), None);
        assert_eq!(m("ăn gì"), Some("yummy"));
        assert_eq!(m("sợ"), Some("scared"));
        // ... unless marked as fine bare.
        assert_eq!(m("dm"), Some("angry"));
    }

    #[test]
    fn addresses_have_no_mood() {
        assert_eq!(m("youtube.com"), None);
        assert_eq!(m("https://vui.vn/buon"), None);
        assert_eq!(m("www.ghet.com"), None);
        assert_eq!(m("localhost:3000"), None);
        // The address does not hide the words around it.
        assert_eq!(m("phở ở foody.vn"), Some("yummy"));
    }

    #[test]
    fn the_last_thing_said_wins() {
        assert_eq!(m("vui rồi lại buồn"), Some("sad"));
        assert_eq!(m("buồn rồi lại vui"), Some("happy"));
        // A longer phrase ending at the same word wins over its last word.
        assert_eq!(m("buồn ngủ"), Some("sleepy"));
        assert_eq!(m("buồn cười"), Some("laugh"));
        assert_eq!(m("chúc ngủ ngon"), Some("sleepy"));
    }

    #[test]
    fn not_turns_it_around() {
        assert_eq!(m("không vui"), Some("sad"));
        assert_eq!(m("ko vui"), Some("sad"));
        assert_eq!(m("không buồn"), Some("happy"));
        assert_eq!(m("not happy"), Some("sad"));
        assert_eq!(m("don't cry"), Some("happy"));
        assert_eq!(m("không sợ"), Some("proud"));
        assert_eq!(m("không ghét"), None);
    }

    #[test]
    fn swearing_after_a_mood_only_makes_it_stronger() {
        assert_eq!(m("vui vl"), Some("happy"));
        assert_eq!(m("buồn quá"), Some("sad"));
        assert_eq!(m("vl"), Some("surprised"));
    }

    #[test]
    fn typed_faces_and_emoji() {
        assert_eq!(m(":)"), Some("happy"));
        assert_eq!(m("=)))))"), Some("laugh"));
        assert_eq!(m("vui:))"), Some("laugh"));
        assert_eq!(m(":("), Some("sad"));
        assert_eq!(m("T_T"), Some("cry"));
        assert_eq!(m("<3"), Some("love"));
        assert_eq!(m(">:("), Some("angry"));
        assert_eq!(m("-_-"), Some("annoyed"));
        assert_eq!(m(";)"), Some("wink"));
        assert_eq!(m(":3"), Some("cute"));
        assert_eq!(m("nhạc 😭"), Some("cry"));
        assert_eq!(m("pizza 🍕 🤔"), Some("curious"));
        assert_eq!(m("😂"), Some("laugh"));
    }

    #[test]
    fn marks_mashing_questions_and_shouting() {
        assert_eq!(m("thật hả!!"), Some("surprised"));
        assert_eq!(m("cái gì??"), Some("confused"));
        assert_eq!(m("asdfghjkl"), Some("dizzy"));
        assert_eq!(m("jkjkjk"), Some("dizzy"));
        assert_eq!(m("thời tiết hôm nay?"), Some("curious"));
        assert_eq!(m("ALO ALO"), Some("wink"));
        assert_eq!(m("DỪNG LẠI"), Some("surprised"));
        // A word with a mood beats the shouting.
        assert_eq!(m("BUỒN QUÁ"), Some("sad"));
    }

    #[test]
    fn plain_searches_have_no_mood() {
        for text in [
            "thời tiết hà nội", "giá iphone 15", "tin tức", "google", "youtube", "rhythm", "macbook", "", "   ", "x", "kết quả bóng đá",
            "facebook", "chatgpt", "học tiếng anh", "vnexpress", "bản đồ", "lịch âm", "zalo", "shopee", "tỷ giá đô la", "github.com/skan4life",
        ] {
            assert_eq!(m(text), None, "{text}");
        }
    }

    #[test]
    fn it_takes_next_to_no_time() {
        let long = "hôm nay trời đẹp quá, mình muốn đi ăn phở rồi xem phim kinh dị với người yêu nhưng mà buồn ngủ ghê haha :)) ".repeat(5);
        let started = std::time::Instant::now();
        for _ in 0..100 {
            assert!(mood_of(&long).is_some());
        }
        // A hundred long texts; a keystroke is one short one.
        assert!(started.elapsed() < std::time::Duration::from_secs(2), "{:?}", started.elapsed());
    }

    #[test]
    fn words_typed_with_combining_marks_still_count() {
        // "buồn" with its marks as separate characters, as some keyboards send it.
        assert_eq!(m("buo\u{302}\u{300}n"), Some("sad"));
    }

    #[test]
    fn every_listed_word_finds_its_own_mood() {
        for (mood, list) in WORDS {
            for raw in *list {
                let text = raw.trim_start_matches(['=', '~']);
                assert_eq!(mood_of(text), Some(*mood), "{raw}");
            }
        }
    }
}
