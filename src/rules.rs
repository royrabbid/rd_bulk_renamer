//! The six ways to make a new name. Results follow Thunar's Bulk Rename.
use chrono::{DateTime, Local};
use fancy_regex::Regex;
use serde::{Deserialize, Serialize};
use std::fmt::Write;

/// Lists to choose from, with their labels. The first is the usual one.
macro_rules! choices {
    ($($name:ident { $first:ident = $fl:literal $(, $item:ident = $label:literal)* $(,)? })+) => { $(
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        pub enum $name { #[default] $first $(, $item)* }
        impl $name {
            pub const ALL: &'static [Self] = &[Self::$first $(, Self::$item)*];
            pub fn label(self) -> &'static str {
                match self { Self::$first => $fl $(, Self::$item => $label)* }
            }
        }
    )+ };
}

choices! {
    Mode { Insert = "Insert / Overwrite", Date = "Insert Date / Time", Number = "Numbering", Remove = "Remove Characters", Replace = "Search & Replace", Case = "Uppercase / Lowercase" }
    Part { Name = "Name only", Suffix = "Suffix only", Both = "Name and Suffix" }
    Side { Front = "From the front (left)", Back = "From the back (right)" }
    Put { Insert = "Insert", Overwrite = "Overwrite" }
    When { Now = "Current", Accessed = "Date Accessed", Modified = "Date Modified", Taken = "Date Picture Taken" }
    Digits { One = "1, 2, 3, ...", Two = "01, 02, 03, ...", Three = "001, 002, 003, ...", Four = "0001, 0002, 0003, ...", Five = "00001, 00002, 00003, ...", Letters = "a, b, c, d, ..." }
    Order { NumberTextName = "Number - Text - Old Name", NameTextNumber = "Old Name - Text - Number", TextNumber = "Text - Number", NumberText = "Number - Text" }
    Case { Lower = "lowercase", Upper = "UPPERCASE", Title = "Title Case", First = "First character uppercase" }
}

/// Everything set in the window. Each mode remembers its own settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    pub mode: Mode,
    pub part: Part,
    pub put: Put,
    pub put_text: String,
    pub put_at: u32,
    pub put_side: Side,
    pub when: When,
    pub format: String,
    pub date_at: u32,
    pub date_side: Side,
    pub digits: Digits,
    pub start: String,
    pub order: Order,
    pub number_text: String,
    pub from: u32,
    pub from_side: Side,
    pub to: u32,
    pub to_side: Side,
    pub find: String,
    pub with: String,
    pub regex: bool,
    pub same_case: bool,
    pub case: Case,
}

impl Default for Rules {
    fn default() -> Rules {
        Rules {
            mode: Mode::Insert,
            part: Part::Name,
            put: Put::Insert,
            put_text: String::new(),
            put_at: 0,
            put_side: Side::Front,
            when: When::Now,
            format: "%Y%m%d".into(),
            date_at: 0,
            date_side: Side::Front,
            digits: Digits::One,
            start: "1".into(),
            order: Order::NumberTextName,
            number_text: ". ".into(),
            from: 0,
            from_side: Side::Front,
            to: 1,
            to_side: Side::Front,
            find: String::new(),
            with: String::new(),
            regex: false,
            same_case: false,
            case: Case::Lower,
        }
    }
}

/// The dates of a file that can go into its name.
#[derive(Clone, Copy, Debug, Default)]
pub struct Dates {
    pub accessed: Option<DateTime<Local>>,
    pub modified: Option<DateTime<Local>>,
    pub taken: Option<DateTime<Local>>,
}

/// The rules, checked and ready to use on many names.
pub struct Ready<'a> {
    rules: &'a Rules,
    regex: Option<Regex>,
    now: DateTime<Local>,
}

impl Rules {
    pub fn ready(&self) -> Result<Ready<'_>, String> {
        let mut regex = None;
        if self.mode == Mode::Replace && !self.find.is_empty() {
            let pattern = if self.regex { self.find.clone() } else { fancy_regex::escape(&self.find).into_owned() };
            let pattern = if self.same_case { pattern } else { format!("(?i){pattern}") };
            regex = Some(Regex::new(&pattern).map_err(|e| format!("Invalid regular expression: {e}"))?);
        }
        if self.mode == Mode::Number && self.first().is_none() {
            return Err("“Start With” has to be a number, or a letter for a, b, c".into());
        }
        let now = Local::now();
        if self.mode == Mode::Date && date(&now, &self.format).is_none() {
            return Err("The date format is not valid".into());
        }
        Ok(Ready { rules: self, regex, now })
    }

    fn first(&self) -> Option<u64> {
        let s = self.start.trim();
        if self.digits == Digits::Letters && !s.is_empty() && s.chars().all(|c| c.is_ascii_alphabetic()) && s.len() <= 6 {
            return Some(s.bytes().fold(0, |n, c| n * 26 + u64::from(c.to_ascii_lowercase() - b'a') + 1));
        }
        let n: u32 = s.parse().ok()?;
        (self.digits != Digits::Letters || n > 0).then_some(n.into())
    }
}

impl Ready<'_> {
    /// The new name of the file at `index` in the list.
    pub fn name(&self, old: &str, folder: bool, index: usize, dates: &Dates) -> String {
        let (name, suffix) = if folder { (old, None) } else { split(old) };
        match (self.rules.part, suffix) {
            (Part::Both, _) | (Part::Name, None) => self.apply(old, index, dates),
            (Part::Name, Some(s)) => format!("{}.{s}", self.apply(name, index, dates)),
            (Part::Suffix, Some(s)) => {
                let new = self.apply(s, index, dates);
                if new.is_empty() { name.into() } else { format!("{name}.{new}") }
            }
            (Part::Suffix, None) => old.into(),
        }
    }

    fn apply(&self, old: &str, index: usize, dates: &Dates) -> String {
        let r = self.rules;
        match r.mode {
            Mode::Insert => insert(old, &r.put_text, r.put_at, r.put_side, r.put),
            Mode::Date => {
                let when = match r.when {
                    When::Now => Some(self.now),
                    When::Accessed => dates.accessed,
                    When::Modified => dates.modified,
                    When::Taken => dates.taken,
                };
                match when.and_then(|w| date(&w, &r.format)) {
                    Some(text) => insert(old, &text, r.date_at, r.date_side, Put::Insert),
                    None => old.into(),
                }
            }
            Mode::Number => {
                let n = r.first().unwrap_or(1) + index as u64;
                let n = match r.digits {
                    Digits::Letters => letters(n),
                    d => format!("{n:0w$}", w = d as usize + 1),
                };
                let t = &r.number_text;
                match r.order {
                    Order::NumberTextName => format!("{n}{t}{old}"),
                    Order::NameTextNumber => format!("{old}{t}{n}"),
                    Order::TextNumber => format!("{t}{n}"),
                    Order::NumberText => format!("{n}{t}"),
                }
            }
            Mode::Remove => {
                let c: Vec<char> = old.chars().collect();
                let place = |n: u32, side| match side {
                    Side::Front => (n as usize).min(c.len()),
                    Side::Back => c.len().saturating_sub(n as usize),
                };
                let (from, to) = (place(r.from, r.from_side), place(r.to, r.to_side));
                if from >= to { old.into() } else { c[..from].iter().chain(&c[to..]).collect() }
            }
            Mode::Replace => match &self.regex {
                None => old.into(),
                Some(x) if r.regex => replace(x, old, &r.with),
                Some(x) => x.try_replacen(old, 0, fancy_regex::NoExpand(&r.with)).map_or(old.into(), |s| s.into_owned()),
            },
            Mode::Case => match r.case {
                Case::Lower => old.to_lowercase(),
                Case::Upper => old.to_uppercase(),
                Case::Title => capitals(old, |before| before.is_whitespace() || "([{".contains(before)),
                Case::First => capitals(old, |_| false),
            },
        }
    }
}

/// A name and its suffix. ".tar.gz" is one suffix, and ".hidden" has none.
pub fn split(name: &str) -> (&str, Option<&str>) {
    let Some(mut dot) = name.rfind('.').filter(|d| *d > 0 && d + 1 < name.len()) else { return (name, None) };
    if let Some(d) = name[..dot].rfind('.').filter(|d| *d > 0)
        && name[d + 1..dot].eq_ignore_ascii_case("tar")
    {
        dot = d;
    }
    (&name[..dot], Some(&name[dot + 1..]))
}

/// A position past the end of the name leaves it as it is.
fn insert(old: &str, text: &str, at: u32, side: Side, put: Put) -> String {
    let c: Vec<char> = old.chars().collect();
    let at = at as usize;
    if at > c.len() {
        return old.into();
    }
    let at = if side == Side::Back { c.len() - at } else { at };
    let rest = if put == Put::Overwrite { (at + text.chars().count()).min(c.len()) } else { at };
    c[..at].iter().copied().chain(text.chars()).chain(c[rest..].iter().copied()).collect()
}

/// None if the format is not valid.
fn date(when: &DateTime<Local>, format: &str) -> Option<String> {
    let mut s = String::new();
    write!(s, "{}", when.format(format)).ok()?;
    Some(s)
}

/// 1 is a, 26 is z, 27 is aa.
fn letters(mut n: u64) -> String {
    let mut s = Vec::new();
    while n > 0 {
        s.push(b'a' + ((n - 1) % 26) as u8);
        n = (n - 1) / 26;
    }
    s.iter().rev().map(|c| char::from(*c)).collect()
}

fn capitals(old: &str, after: impl Fn(char) -> bool) -> String {
    let mut out = String::new();
    let mut before = None;
    for c in old.chars() {
        if before.is_none_or(&after) { out.extend(c.to_uppercase()) } else { out.extend(c.to_lowercase()) }
        before = Some(c);
    }
    out
}

/// "\1" and "$1" are the first group, "\0" and "$0" the whole match.
fn replace(x: &Regex, old: &str, with: &str) -> String {
    let (mut out, mut end) = (String::new(), 0);
    for found in x.captures_iter(old) {
        // Too much work for one name: leave it as it is.
        let Ok(found) = found else { return old.into() };
        let whole = found.get(0).unwrap();
        out += &old[end..whole.start()];
        end = whole.end();
        let mut c = with.chars().peekable();
        while let Some(k) = c.next() {
            match c.peek().and_then(|n| n.to_digit(10)).filter(|_| k == '\\' || k == '$') {
                Some(n) => {
                    c.next();
                    out += found.get(n as usize).map_or("", |m| m.as_str());
                }
                None if k == '\\' && c.peek().is_some_and(|n| "\\$".contains(*n)) => out.extend(c.next()),
                None => out.push(k),
            }
        }
    }
    out + &old[end..]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(r: &Rules, old: &str) -> String {
        r.ready().unwrap().name(old, false, 0, &Dates::default())
    }

    #[test]
    fn suffixes() {
        assert_eq!(split("a.b.jpg"), ("a.b", Some("jpg")));
        assert_eq!(split("ab.tar.gz"), ("ab", Some("tar.gz")));
        assert_eq!([split(".hidden").1, split("noext").1, split("dot.").1], [None; 3]);
        let mut r = Rules { mode: Mode::Case, case: Case::Upper, ..Rules::default() };
        assert_eq!(run(&r, "ab.txt"), "AB.txt");
        r.part = Part::Suffix;
        assert_eq!([run(&r, "ab.txt"), run(&r, "ab")], ["ab.TXT", "ab"]);
        r.part = Part::Both;
        assert_eq!(run(&r, "ab.txt"), "AB.TXT");
        r.part = Part::Name;
        assert_eq!(r.ready().unwrap().name("dir.v2", true, 0, &Dates::default()), "DIR.V2");
    }

    #[test]
    fn inserting() {
        let mut r = Rules { put_text: "XY".into(), put_at: 2, ..Rules::default() };
        assert_eq!([run(&r, "ñandú.x"), run(&r, "a.x")], ["ñaXYndú.x", "a.x"]);
        r.put_side = Side::Back;
        assert_eq!(run(&r, "ñandú.x"), "ñanXYdú.x");
        r.put = Put::Overwrite;
        assert_eq!(run(&r, "abcdef.x"), "abcdXY.x");
        r.put_at = 1;
        assert_eq!(run(&r, "abcdef.x"), "abcdeXY.x");
    }

    #[test]
    fn numbering() {
        let mut r = Rules { mode: Mode::Number, digits: Digits::Two, ..Rules::default() };
        assert_eq!(r.ready().unwrap().name("a.x", false, 8, &Dates::default()), "09. a.x");
        r.order = Order::NameTextNumber;
        r.number_text = " - ".into();
        assert_eq!(run(&r, "a.x"), "a - 01.x");
        r.digits = Digits::Letters;
        r.order = Order::TextNumber;
        r.start = "z".into();
        assert_eq!(r.ready().unwrap().name("a.x", false, 1, &Dates::default()), " - aa.x");
        r.start = "x1".into();
        assert!(r.ready().is_err());
    }

    #[test]
    fn removing() {
        let mut r = Rules { mode: Mode::Remove, from: 1, to: 3, ..Rules::default() };
        assert_eq!([run(&r, "abcdef.x"), run(&r, "a.x")], ["adef.x", "a.x"]);
        r.to_side = Side::Back;
        r.to = 1;
        assert_eq!(run(&r, "abcdef.x"), "af.x");
        r.to = 9;
        assert_eq!(run(&r, "abcdef.x"), "abcdef.x");
    }

    #[test]
    fn replacing() {
        let mut r = Rules { mode: Mode::Replace, find: "a.".into(), with: "$1-".into(), part: Part::Both, ..Rules::default() };
        assert_eq!(run(&r, "abA.x"), "ab$1-x");
        r.regex = true;
        r.find = r"(\w+) (\w+)".into();
        r.with = r"\2_$1".into();
        assert_eq!(run(&r, "one two.x"), "two_one.x");
        r.same_case = true;
        r.find = "O".into();
        assert_eq!(run(&r, "one"), "one");
        r.find = "(".into();
        assert!(r.ready().is_err());
    }

    /// As the original does it.
    #[test]
    fn capital_letters() {
        let mut r = Rules { mode: Mode::Case, case: Case::Title, ..Rules::default() };
        assert_eq!(run(&r, "XXY4t's a DAY-trip (one)_two.TXT"), "Xxy4t's A Day-trip (One)_two.TXT");
        r.case = Case::First;
        assert_eq!(run(&r, "XXY4andú ÉL.x"), "Xxy4andú él.x");
    }

    #[test]
    fn dates() {
        let mut r = Rules { mode: Mode::Date, when: When::Modified, format: "%Y-%m-%d ".into(), ..Rules::default() };
        let d = Dates { modified: chrono::NaiveDate::from_ymd_opt(2024, 3, 9).unwrap().and_hms_opt(12, 0, 0).unwrap().and_local_timezone(Local).earliest(), ..Dates::default() };
        assert_eq!(r.ready().unwrap().name("a.x", false, 0, &d), "2024-03-09 a.x");
        r.when = When::Taken;
        assert_eq!(r.ready().unwrap().name("a.x", false, 0, &d), "a.x");
        r.format = "%Q".into();
        assert!(r.ready().is_err());
    }
}
