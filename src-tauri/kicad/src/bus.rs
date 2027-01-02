//! What the name of a bus stands for: `D[0..7]`, `USB{DP DM}`, or a name for several of them.

use std::collections::{BTreeMap, HashMap};

/// What makes two members the same one when a bus goes on under another name: its place in a row, or its name in a group.
/// The first of `A[8..15]` is the first of `D[0..7]`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Key {
    Place(usize),
    Name(String),
}

/// Names for groups, and what is in each.
pub(crate) type Aliases = HashMap<String, Vec<String>>;

/// The most that one bus can have. A slip of the finger shouldn't fill the memory.
const MOST: u32 = 4096;

/// The members of a bus, each with the name that it has as a net. None if that isn't the name of a bus.
pub(crate) fn members(name: &str, aliases: &Aliases) -> Option<Vec<(Key, String)>> {
    let Some((before, inside)) = group(name) else {
        return Some(row(name)?.into_iter().enumerate().map(|(n, name)| (Key::Place(n), name)).collect());
    };
    let mut all = Vec::new();
    inside_of(inside, aliases, 0, &mut all);
    let whole = |member: &str| if before.is_empty() { member.to_string() } else { format!("{before}.{member}") };
    Some(all.into_iter().map(|m| (Key::Name(m.clone()), whole(&m))).collect())
}

fn parts(inside: &str) -> impl Iterator<Item = &str> {
    inside.split([' ', '\t', ',']).filter(|m| !m.is_empty())
}

fn inside_of(text: &str, aliases: &Aliases, deep: usize, all: &mut Vec<String>) {
    for member in parts(text) {
        if all.len() as u32 > MOST {
            return;
        }
        if let Some(row) = row(member) {
            all.extend(row);
        } else if let Some(alias) = aliases.get(member).filter(|_| deep < 8) {
            alias.iter().for_each(|m| inside_of(m, aliases, deep + 1, all));
        } else {
            all.push(member.into());
        }
    }
}

/// `D[0..7]`, also counting down. The lowest is the first either way.
fn row(name: &str) -> Option<Vec<String>> {
    let open = name.rfind('[')?;
    let (before, rest) = (&name[..open], &name[open + 1..]);
    let (range, after) = rest.split_once(']')?;
    // The two sides of a pair can come after it, and the end of a line above the name.
    if !after.chars().all(|c| "+-PN}".contains(c)) {
        return None;
    }
    let (a, b) = range.split_once("..")?;
    let number = |t: &str| t.parse::<u32>().ok().filter(|_| t.bytes().all(|b| b.is_ascii_digit()));
    let (a, b) = (number(a)?, number(b)?);
    if before.is_empty() || name.contains(char::is_whitespace) || a.abs_diff(b) > MOST || group(before).is_some() {
        return None;
    }
    Some((a.min(b)..=a.max(b)).map(|n| format!("{before}{n}{after}")).collect())
}

/// Whether the name of a bus has that of a group in it.
pub(crate) fn group_has(name: &str, other: &str) -> bool {
    group(name).is_some_and(|(_, inside)| parts(inside).any(|p| p == other))
}

/// What a bus is called once its members have other names. `now` has those that do. None if no name can say that.
pub(crate) fn renamed(name: &str, now: &BTreeMap<String, String>, aliases: &Aliases) -> Option<String> {
    let of = |name: &str| members(name, aliases).map(|all| all.into_iter().map(|(_, n)| n).collect::<Vec<_>>());
    let was = of(name)?;
    let want: Vec<String> = was.iter().map(|n| now.get(n).unwrap_or(n).clone()).collect();
    if want == was {
        return Some(name.into());
    }
    let new = match group(name) {
        None => row_of(name, &want)?,
        Some((before, inside)) => {
            let own: Vec<String> = of(&format!("{{{inside}}}"))?;
            let under = |before: &str| -> Option<Vec<String>> {
                want.iter().map(|w| if before.is_empty() { Some(w.clone()) } else { Some(w.strip_prefix(before)?.strip_prefix('.')?.into()) }).collect()
            };
            // Either the members have other names, or the group has.
            let other = || if want[0] == own[0] { Some("") } else { want[0].strip_suffix(&*own[0])?.strip_suffix('.') };
            let (before, want) = under(before).map(|w| (before, w)).or_else(|| other().and_then(|b| Some((b, under(b)?))))?;
            let (mut at, mut inner) = (0, Vec::new());
            for part in parts(inside) {
                let many = of(&format!("{{{part}}}"))?.len();
                let (own, want) = (&own[at..at + many], &want[at..at + many]);
                at += many;
                inner.push(if own == want {
                    part.to_string()
                } else if row(part).is_some() {
                    row_of(part, want)?
                } else if aliases.contains_key(part) {
                    return None;
                } else {
                    want[0].clone()
                });
            }
            let after = &name[name.find(&format!("{{{inside}}}"))? + inside.len() + 2..];
            format!("{before}{{{}}}{after}", inner.join(" "))
        }
    };
    (of(&new)? == want).then_some(new)
}

/// The row with these members, counting the way that `like` does.
fn row_of(like: &str, want: &[String]) -> Option<String> {
    let (before, after) = (&like[..like.rfind('[')?], &like[like.rfind(']')? + 1..]);
    let (a, b) = like[before.len() + 1..like.len() - after.len() - 1].split_once("..")?;
    let down = a.parse::<u32>().ok()? > b.parse::<u32>().ok()?;
    let (first, last) = (want.first()?, want.last()?);
    // `D1[0..1]` has the members D10 and D11, and keeps its numbers if it can.
    let low = if down { b } else { a };
    let same = first.strip_suffix(after).and_then(|n| n.strip_suffix(low)).map(|before| format!("{before}[{a}..{b}]{after}"));
    let is_it = |name: &String| row(name).is_some_and(|all| all == want);
    same.filter(is_it).or_else(|| {
        let after = &first[first.trim_end_matches(|c: char| "+-PN}".contains(c)).len()..];
        let first = first.strip_suffix(after)?;
        let before = first.trim_end_matches(|c: char| c.is_ascii_digit());
        let (low, high) = (&first[before.len()..], last.strip_suffix(after)?.strip_prefix(before)?);
        let (a, b) = if down { (high, low) } else { (low, high) };
        Some(format!("{before}[{a}..{b}]{after}")).filter(is_it)
    })
}

/// `{slash}` is how KiCad writes the sign `/`, and so on.
const SIGNS: [&str; 11] = ["slash", "backslash", "lt", "gt", "colon", "dblquote", "space", "tab", "return", "brace", "bar"];

/// What is before the brackets, and what is in them. What comes after them says nothing. Brackets after `~`, `_` and `^` only say how the text looks.
fn group(name: &str) -> Option<(&str, &str)> {
    let (mut deep, mut looks, mut open) = (0, 0, None);
    for (at, c) in name.char_indices() {
        match c {
            '{' => {
                if open.is_none() {
                    if name[..at].ends_with(['~', '_', '^', '$']) || SIGNS.iter().any(|s| name[at + 1..].strip_prefix(s).is_some_and(|r| r.starts_with('}'))) {
                        looks += 1;
                    } else if looks == 0 {
                        open = Some(at);
                    }
                }
                deep += 1;
            }
            '}' => {
                deep -= 1;
                if let Some(open) = open.filter(|_| deep == 0) {
                    return Some((&name[..open], &name[open + 1..at]));
                }
                looks = if open.is_none() { 0 } else { looks };
            }
            ' ' if open.is_none() => return None,
            _ => {}
        }
        if deep < 0 {
            return None;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(name: &str, aliases: &Aliases) -> Option<String> {
        Some(members(name, aliases)?.into_iter().map(|(_, n)| n).collect::<Vec<_>>().join(" "))
    }

    #[test]
    fn a_bus_has_its_members_by_number_or_by_name() {
        let none = Aliases::new();
        let of = |name| names(name, &none);
        assert_eq!(of("D[0..3]").as_deref(), Some("D0 D1 D2 D3"));
        assert_eq!(of("A[10..8]").as_deref(), Some("A8 A9 A10"));
        assert_eq!(of("P[1..2]+").as_deref(), Some("P1+ P2+"));
        assert_eq!(of("D{slash}E[0..1]").as_deref(), Some("D{slash}E0 D{slash}E1"));
        assert_eq!(of("A{slash}B{X}").as_deref(), Some("A{slash}B.X"));
        assert_eq!(of("~{CS[0..1]}").as_deref(), Some("~{CS0} ~{CS1}"));
        assert_eq!(of("USB{DP DM}_2").as_deref(), Some("USB.DP USB.DM"));
        assert_eq!(of("USB{DP DM}").as_deref(), Some("USB.DP USB.DM"));
        assert_eq!(of("I2C{SCL, SDA}").as_deref(), Some("I2C.SCL I2C.SDA"));
        assert_eq!(of("ANALOG{A[0..2]}").as_deref(), Some("ANALOG.A0 ANALOG.A1 ANALOG.A2"));
        assert_eq!(of("{SCK ~{CS} D[0..1]}").as_deref(), Some("SCK ~{CS} D0 D1"));
        assert_eq!(of("I2C_{SYS}{SDA SCL}").as_deref(), Some("I2C_{SYS}.SDA I2C_{SYS}.SCL"));
    }

    #[test]
    fn a_bus_goes_on_by_the_place_of_each_member() {
        let keys = |name| members(name, &Aliases::new()).unwrap().into_iter().map(|(k, _)| k).collect::<Vec<_>>();
        assert_eq!(keys("A[8..15]"), keys("D[7..0]"));
        assert_eq!(keys("X{SDA SCL}"), keys("{SDA SCL}"));
    }

    #[test]
    fn a_bus_gets_the_name_that_its_members_ask_for() {
        let aliases = Aliases::from([("I2C".into(), vec!["SDA".into(), "SCL".into()])]);
        let of = |name: &str, now: &str| {
            let now = now.split(' ').map(|p| p.split_once('=').unwrap()).map(|(a, b)| (a.to_string(), b.to_string())).collect();
            renamed(name, &now, &aliases)
        };
        let all = "D0=Q0 D1=Q1 D2=Q2 D3=Q3";
        assert_eq!(of("D[0..3]", all).as_deref(), Some("Q[0..3]"));
        assert_eq!(of("D[2..0]", all).as_deref(), Some("Q[2..0]"));
        assert_eq!(of("D[0..4]", all), None, "D4 stays");
        assert_eq!(of("A[0..3]", all).as_deref(), Some("A[0..3]"));
        assert_eq!(of("D[0..1]", "D0=A8 D1=A9").as_deref(), Some("A[8..9]"));
        assert_eq!(of("D[1..0]", "D0=A9 D1=A10").as_deref(), Some("A[10..9]"));
        assert_eq!(of("D[0..1]", "D0=D10 D1=D11").as_deref(), Some("D1[0..1]"));
        assert_eq!(of("D[0..1]", "D0=D1 D1=D0"), None);
        assert_eq!(of("P[1..2]+", "P1+=Q1- P2+=Q2-").as_deref(), Some("Q[1..2]-"));
        assert_eq!(of("~{CS[0..1]}", "~{CS0}=~{E0} ~{CS1}=~{E1}").as_deref(), Some("~{E[0..1]}"));
        assert_eq!(of("{SCK MOSI}", "SCK=CLK").as_deref(), Some("{CLK MOSI}"));
        assert_eq!(of("SPI{SCK, MOSI}_x", "SPI.SCK=SPI.CLK").as_deref(), Some("SPI{CLK MOSI}_x"));
        assert_eq!(of("USB{DP DM}", "USB.DP=USB1.DP USB.DM=USB1.DM").as_deref(), Some("USB1{DP DM}"));
        assert_eq!(of("USB{DP DM}", "USB.DP=DP USB.DM=DM").as_deref(), Some("{DP DM}"));
        assert_eq!(of("USB{DP DM}", "USB.DP=USB1.DP"), None, "the other one isn't in there");
        assert_eq!(of("M{D[0..1] X}", "M.D0=M.Q0 M.D1=M.Q1").as_deref(), Some("M{Q[0..1] X}"));
        assert_eq!(of("M{I2C X}", "M.X=M.Y").as_deref(), Some("M{I2C Y}"));
        assert_eq!(of("M{I2C X}", "M.SDA=M.Y"), None, "others use that name too");
        assert_eq!(of("M{I2C}", "M.SDA=N.SDA M.SCL=N.SCL").as_deref(), Some("N{I2C}"));
        assert_eq!(of("{A B}", "A=C[0..1]"), None, "that would be two");
        assert_eq!(of("VIN", "VIN=X"), None);
    }

    #[test]
    fn names_that_only_look_like_one_are_none() {
        for name in [
            "VIN",
            "SDA{slash}MOSI",
            "~{RESET}",
            "TX_{2}+",
            "+V_{ADJ}",
            "D[0]",
            "D[a..b]",
            "[0..3]",
            "D[0..3",
            "D[0..3]_N",
            "D[0..3]2",
            "D[0..3] a",
            "${NAME}",
            "D[0..99999999]",
            "A {B C}",
            "}{",
        ] {
            assert_eq!(members(name, &Aliases::new()), None, "{name}");
        }
    }

    #[test]
    fn a_name_for_a_group_stands_for_what_is_in_it() {
        let aliases = Aliases::from([("I2C".into(), vec!["SDA".into(), "SCL".into()]), ("ALL".into(), vec!["I2C".into(), "D[0..1]".into()]), ("LOOP".into(), vec!["LOOP".into()])]);
        assert_eq!(names("{I2C}", &aliases).as_deref(), Some("SDA SCL"));
        assert_eq!(names("X{ALL RST}", &aliases).as_deref(), Some("X.SDA X.SCL X.D0 X.D1 X.RST"));
        assert_eq!(names("{LOOP}", &aliases).as_deref(), Some("LOOP"));
        assert_eq!(members("{I2C}", &aliases).unwrap()[0].0, members("X{I2C}", &aliases).unwrap()[0].0);
    }
}
