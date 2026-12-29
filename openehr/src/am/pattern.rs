//! The regular expressions cADL allows, and matching text against one (`K15.45`).
//!
//! ADL 2 §4.5 lists what an expression may hold: `.`, sets, groups, `|`, the
//! counts `*`, `+`, `?` and `{m,n}`, and `\d`, `\D`, `\s`, `\S`. That is all this
//! reads. Anything else Perl has is refused by name, so that its caller can say
//! the text was not checked, and never guess.
//!
//! An expression covers the whole of a text. Matching takes time in proportion to
//! the text multiplied by the expression, whatever either holds: there is no
//! backtracking for an archetype or a record to drive up.
//!
//! `\d` is `0` to `9`, and `.` is any character at all, a line break included.

use core::iter::Peekable;
use core::str::Chars;

use crate::am::constraint::is_c_string_pattern;

/// Whether a `C_STRING` constraint allows `text`: no list allows anything, and
/// otherwise one literal or expression in it has to. An error says why that could
/// not be decided.
pub(super) fn allows(list: &[String], text: &str) -> Result<bool, &'static str> {
    if list.is_empty()
        || list
            .iter()
            .any(|item| item == text && !is_c_string_pattern(item))
    {
        return Ok(true);
    }
    let mut unread = None;
    for item in list.iter().filter(|item| is_c_string_pattern(item)) {
        match Pattern::parse(item) {
            Ok(pattern) if pattern.matches(text) => return Ok(true),
            Ok(_) => {}
            Err(why) => unread = Some(why),
        }
    }
    unread.map_or(Ok(false), Err)
}

/// Whether an expression is AOM2's "any", `/.*/`.
pub(super) fn is_any(item: &str) -> bool {
    matches!(item, "/.*/" | "^.*^")
}

/// The most groups one inside another, which bounds the recursion.
const MAX_DEPTH: usize = 32;
/// The most steps one expression is compiled to. `{m,n}` writes its item out `n`
/// times, so a short expression can ask for a great many.
const MAX_STEPS: usize = 10_000;

const TOO_LARGE: &str = "the regular expression is too large";

/// One character an expression accepts.
#[derive(Debug, Clone, PartialEq, Eq)]
enum One {
    Any,
    Range(char, char),
    Digit,
    Space,
    Not(Box<Self>),
    AnyOf(Vec<Self>),
}

impl One {
    fn accepts(&self, c: char) -> bool {
        match self {
            Self::Any => true,
            Self::Range(from, to) => (*from..=*to).contains(&c),
            Self::Digit => c.is_ascii_digit(),
            Self::Space => c.is_whitespace(),
            Self::Not(one) => !one.accepts(c),
            Self::AnyOf(all) => all.iter().any(|one| one.accepts(c)),
        }
    }
}

/// An expression as read. None is empty: each writes at least one step.
enum Node {
    One(One),
    All(Vec<Self>),
    Either(Vec<Self>),
    /// At least so many, and at most.
    Repeat(Box<Self>, usize, Option<usize>),
}

/// One step of a compiled expression.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Step {
    /// Takes one character and goes on to the next step.
    Take(One),
    /// Goes on from both, taking nothing.
    Fork(usize, usize),
}

/// A compiled expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Pattern {
    /// The text has been matched when the step after the last is reached.
    steps: Vec<Step>,
}

impl Pattern {
    /// Reads an expression with its delimiters, `/…/` or `^…^`.
    pub(super) fn parse(delimited: &str) -> Result<Self, &'static str> {
        let mut inside = delimited.chars();
        inside.next();
        inside.next_back();
        let mut reader = Reader {
            rest: inside.as_str().chars().peekable(),
        };
        let node = reader.either(0)?;
        if reader.rest.next().is_some() {
            return Err("a `)` in the regular expression closes nothing");
        }
        let mut steps = Vec::new();
        write(&node, &mut steps)?;
        Ok(Self { steps })
    }

    /// Whether the expression covers the whole of `text`.
    pub(super) fn matches(&self, text: &str) -> bool {
        let mut at = self.reach([0]);
        for c in text.chars() {
            let taken = at
                .iter()
                .zip(&self.steps)
                .enumerate()
                .filter(|(_, (here, step))| {
                    **here && matches!(step, Step::Take(one) if one.accepts(c))
                })
                .map(|(place, _)| place + 1)
                .collect::<Vec<_>>();
            at = self.reach(taken);
        }
        at.last() == Some(&true)
    }

    /// The steps reached from `from` without taking a character, one mark for
    /// each step and one for the end.
    fn reach(&self, from: impl IntoIterator<Item = usize>) -> Vec<bool> {
        let mut reached = vec![false; self.steps.len() + 1];
        let mut waiting: Vec<usize> = from.into_iter().collect();
        while let Some(place) = waiting.pop() {
            if core::mem::replace(&mut reached[place], true) {
                continue;
            }
            if let Some(Step::Fork(one, other)) = self.steps.get(place) {
                waiting.extend([*one, *other]);
            }
        }
        reached
    }
}

/// Appends the steps for `node`.
fn write(node: &Node, steps: &mut Vec<Step>) -> Result<(), &'static str> {
    if steps.len() >= MAX_STEPS {
        return Err(TOO_LARGE);
    }
    match node {
        Node::One(one) => steps.push(Step::Take(one.clone())),
        Node::All(nodes) => {
            for node in nodes {
                write(node, steps)?;
            }
        }
        Node::Either(nodes) => {
            let mut ends = Vec::new();
            for (at, node) in nodes.iter().enumerate() {
                let last = at + 1 == nodes.len();
                let fork = steps.len();
                if !last {
                    steps.push(Step::Fork(0, 0));
                }
                write(node, steps)?;
                if !last {
                    ends.push(steps.len());
                    steps.push(Step::Fork(0, 0));
                    steps[fork] = Step::Fork(fork + 1, steps.len());
                }
            }
            for end in ends {
                steps[end] = Step::Fork(steps.len(), steps.len());
            }
        }
        Node::Repeat(node, least, most) => {
            for _ in 0..*least {
                write(node, steps)?;
            }
            let more = most.map_or(1, |most| most - least);
            for _ in 0..more {
                let fork = steps.len();
                steps.push(Step::Fork(0, 0));
                write(node, steps)?;
                if most.is_none() {
                    steps.push(Step::Fork(fork, fork));
                }
                steps[fork] = Step::Fork(fork + 1, steps.len());
            }
        }
    }
    Ok(())
}

struct Reader<'a> {
    rest: Peekable<Chars<'a>>,
}

impl Reader<'_> {
    /// `one|other|…`, up to a `)` or the end.
    fn either(&mut self, depth: usize) -> Result<Node, &'static str> {
        if depth > MAX_DEPTH {
            return Err(TOO_LARGE);
        }
        let mut choices = vec![self.all(depth)?];
        while self.rest.next_if_eq(&'|').is_some() {
            choices.push(self.all(depth)?);
        }
        Ok(Node::Either(choices))
    }

    /// Items one after another, up to a `|`, a `)` or the end.
    fn all(&mut self, depth: usize) -> Result<Node, &'static str> {
        let mut items = Vec::new();
        while let Some(c) = self.rest.next_if(|c| !matches!(c, '|' | ')')) {
            let item = self.item(c, depth)?;
            items.push(self.counted(item)?);
        }
        if items.is_empty() {
            return Err("an alternative in the regular expression is empty");
        }
        Ok(Node::All(items))
    }

    fn item(&mut self, c: char, depth: usize) -> Result<Node, &'static str> {
        Ok(Node::One(match c {
            '(' => {
                let group = self.either(depth + 1)?;
                return match self.rest.next() {
                    Some(_) => Ok(group),
                    None => Err("a `(` in the regular expression is not closed"),
                };
            }
            '.' => One::Any,
            '[' => self.set()?,
            '\\' => self.escaped()?,
            '*' | '+' | '?' | '{' => {
                return Err("a count in the regular expression follows nothing it can count");
            }
            '^' | '$' => return Err("the regular expression uses an anchor"),
            '\n' | '\r' => return Err("the regular expression holds a line break"),
            c => One::Range(c, c),
        }))
    }

    /// The count after an item, if there is one.
    fn counted(&mut self, item: Node) -> Result<Node, &'static str> {
        let (least, most) = match self.rest.next_if(|c| matches!(c, '*' | '+' | '?' | '{')) {
            None => return Ok(item),
            Some('*') => (0, None),
            Some('+') => (1, None),
            Some('?') => (0, Some(1)),
            Some(_) => self.bounds()?,
        };
        Ok(Node::Repeat(Box::new(item), least, most))
    }

    /// `m,n}`, `m,}`, `,n}` or `m}`.
    fn bounds(&mut self) -> Result<(usize, Option<usize>), &'static str> {
        const MALFORMED: &str = "a `{…}` in the regular expression is not a count";
        let least = self.number()?;
        let ranged = self.rest.next_if_eq(&',').is_some();
        let most = if ranged { self.number()? } else { least };
        if self.rest.next() != Some('}') || (least.is_none() && most.is_none()) {
            return Err(MALFORMED);
        }
        let least = least.unwrap_or(0);
        // An item that may not occur would write no step.
        if most.is_some_and(|most| most < least || most == 0) {
            return Err(MALFORMED);
        }
        Ok((least, most))
    }

    fn number(&mut self) -> Result<Option<usize>, &'static str> {
        let mut number = None;
        while let Some(c) = self.rest.next_if(char::is_ascii_digit) {
            let digit = c as usize - '0' as usize;
            let so_far = number.unwrap_or(0) * 10 + digit;
            if so_far > MAX_STEPS {
                return Err(TOO_LARGE);
            }
            number = Some(so_far);
        }
        Ok(number)
    }

    /// What a `\` makes of the character after it.
    fn escaped(&mut self) -> Result<One, &'static str> {
        Ok(match self.rest.next() {
            Some('d') => One::Digit,
            Some('D') => One::Not(Box::new(One::Digit)),
            Some('s') => One::Space,
            Some('S') => One::Not(Box::new(One::Space)),
            Some('n') => One::Range('\n', '\n'),
            Some('r') => One::Range('\r', '\r'),
            Some('t') => One::Range('\t', '\t'),
            Some(c) if c.is_ascii_punctuation() || c == ' ' => One::Range(c, c),
            _ => return Err("the regular expression uses an escape cADL does not list"),
        })
    }

    /// `[…]`, after its `[`.
    fn set(&mut self) -> Result<One, &'static str> {
        let negated = self.rest.next_if_eq(&'^').is_some();
        let mut all = Vec::new();
        while self.rest.next_if_eq(&']').is_none() {
            let from = self.member()?;
            // A `-` that ends the set is itself.
            let mut ahead = self.rest.clone();
            let ranged = ahead.next() == Some('-') && ahead.next() != Some(']');
            if !ranged {
                all.push(from);
                continue;
            }
            self.rest.next();
            match (from, self.member()?) {
                (One::Range(from, _), One::Range(to, _)) if from <= to => {
                    all.push(One::Range(from, to));
                }
                _ => return Err("a range in the regular expression has no order"),
            }
        }
        if all.is_empty() {
            return Err("a set in the regular expression is empty");
        }
        let set = One::AnyOf(all);
        Ok(if negated {
            One::Not(Box::new(set))
        } else {
            set
        })
    }

    /// One member of a set, or one end of a range in it.
    fn member(&mut self) -> Result<One, &'static str> {
        match self.rest.next() {
            Some('\\') => self.escaped(),
            Some('[') if self.rest.peek() == Some(&':') => {
                Err("the regular expression uses a named class")
            }
            Some(c) => Ok(One::Range(c, c)),
            None => Err("a set in the regular expression is not closed"),
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::Pattern;

    #[test]
    fn the_spelling_of_a_pattern_is_not_an_extra_literal() {
        for item in ["/red/", "^red^"] {
            let list = [item.to_owned(), "blue".to_owned()];
            assert_eq!(super::allows(&list, item), Ok(false));
            assert_eq!(super::allows(&list, "red"), Ok(true));
            assert_eq!(super::allows(&list, "blue"), Ok(true));
        }
        let unsupported = r"/\w/";
        assert!(super::allows(&[unsupported.to_owned()], unsupported).is_err());
    }

    #[track_caller]
    fn check(pattern: &str, matched: &[&str], not: &[&str]) {
        let compiled = Pattern::parse(&format!("/{pattern}/")).unwrap();
        for text in matched {
            assert!(compiled.matches(text), "/{pattern}/ covers {text:?}");
        }
        for text in not {
            assert!(
                !compiled.matches(text),
                "/{pattern}/ does not cover {text:?}"
            );
        }
    }

    /// Each row of ADL 2's table, with its own examples.
    #[test]
    fn every_form_adl_lists_is_matched() {
        check("...", &["abc", "a\nb"], &["ab", "abcd"]);
        check("[xyz]", &["x", "z"], &["a", "X", "", "xy"]);
        check("[S-Z]", &["S", "T", "Z"], &["R", "s", "["]);
        check("[^0-9]", &["a", "é"], &["0", "9", "ab", ""]);
        check("([1-9][0-9])", &["10", "99"], &["09", "1", "100"]);
        check(".*", &["", "any thing"], &[]);
        check("[a-z][a-z0-9]*", &["a", "a1b"], &["1a", ""]);
        check("a[^\\s]+", &["ab", "abc"], &["a", "a b", "ab "]);
        check("ab?", &["a", "ab"], &["abb", ""]);
        check("ab{1,3}", &["ab", "abb", "abbb"], &["a", "abbbb"]);
        check("ab{2,}", &["abb", "abbbbb"], &["ab", "a"]);
        check("ab{,2}", &["a", "ab", "abb"], &["abbb"]);
        check("ab{2}", &["abb"], &["ab", "abbb"]);
        check("\\d\\D", &["1a"], &["11", "aa", "٣a"]);
        check("\\s\\S", &[" a", "\ta"], &["  ", "aa"]);
        check(
            "lying|sitting|standing",
            &["lying", "sitting", "standing"],
            &["lyin", "lyingsitting", ""],
        );
        check("km\\/h|mi\\/h", &["km/h", "mi/h"], &["km\\/h"]);
        assert!(Pattern::parse("^km/h|mi/h^").unwrap().matches("mi/h"));
    }

    #[test]
    fn groups_and_counts_combine() {
        check(
            r"openEHR-EHR-CLUSTER\.device(-[a-zA-Z0-9_]+)*\.v1",
            &[
                "openEHR-EHR-CLUSTER.device.v1",
                "openEHR-EHR-CLUSTER.device-pump-small.v1",
            ],
            &[
                "openEHR-EHR-CLUSTER.device.v11",
                "openEHR-EHR-CLUSTER.device-.v1",
                "openEHR-EHR-CLUSTERxdevice.v1",
                "xopenEHR-EHR-CLUSTER.device.v1",
            ],
        );
        check("(a|bc)*d", &["d", "ad", "bcabcd"], &["bd", "abc"]);
        check("(a|b|c){2}", &["ab", "cc"], &["a", "abc"]);
        check("(a*)*b", &["b", "aaab"], &["a"]);
        check("(ab?){,2}c", &["c", "abac"], &["ababac"]);
    }

    #[test]
    fn a_set_holds_what_is_special_elsewhere() {
        check("[.*+?(){}|$]", &[".", "|", "$", "}"], &["a", ""]);
        check("[a-]", &["a", "-"], &["b"]);
        check("[-a]", &["a", "-"], &["b"]);
        check("[a-c-e]", &["b", "-", "e"], &["d"]);
        check(r"[\]\-\d]", &["]", "-", "7"], &["\\", "d"]);
        check("[[]", &["["], &[":"]);
        check(r"\t\n\r\ \\", &["\t\n\r \\"], &[]);
        check("a}]", &["a}]"], &[]);
    }

    /// Refused, and so unchecked, rather than read as something it is not.
    #[test]
    fn what_adl_does_not_list_is_refused() {
        for (pattern, why) in [
            ("a||b", "empty"),
            ("()", "empty"),
            ("(?:a)", "follows nothing"),
            ("*a", "follows nothing"),
            ("a+?", "follows nothing"),
            ("a**", "follows nothing"),
            ("{2}", "follows nothing"),
            ("^a", "anchor"),
            ("a$", "anchor"),
            ("a\n|b", "line break"),
            ("a\r", "line break"),
            (r"\w", "escape"),
            (r"\1", "escape"),
            (r"a\", "escape"),
            ("[a", "not closed"),
            (r"[\b]", "escape"),
            ("[]", "empty"),
            ("[^]", "empty"),
            ("a|b|", "empty"),
            ("[[:alpha:]]", "named class"),
            ("[z-a]", "no order"),
            (r"[a-\d]", "no order"),
            (r"[\d-z]", "no order"),
            ("(a", "not closed"),
            ("a)", "closes nothing"),
            ("a{}", "not a count"),
            ("a{,}", "not a count"),
            ("a{x}", "not a count"),
            ("a{2", "not a count"),
            ("a{3,2}", "not a count"),
            ("a{0}", "not a count"),
            ("a{,0}", "not a count"),
            ("a{10001}", "too large"),
            ("a{99999999999999999999999}", "too large"),
            ("((a{100}){100}){100}", "too large"),
        ] {
            let refused = Pattern::parse(&format!("/{pattern}/")).unwrap_err();
            assert!(refused.contains(why), "/{pattern}/: {refused}");
        }
        let nested = |n: usize| format!("/{}a{}/", "(".repeat(n), ")".repeat(n));
        assert!(Pattern::parse(&nested(32)).unwrap().matches("a"));
        assert!(Pattern::parse(&nested(33)).unwrap_err().contains("large"));
        assert!(Pattern::parse(&nested(100_000)).is_err());
        assert!(
            Pattern::parse("/a{10000}/")
                .unwrap()
                .matches(&"a".repeat(10_000))
        );
    }

    /// The classic case for a matcher that backtracks: this would not end.
    #[test]
    fn matching_does_not_depend_on_luck() {
        let text = "a".repeat(2_000);
        let pattern = Pattern::parse("/(a+)+b/").unwrap();
        assert!(!pattern.matches(&text));
        assert!(pattern.matches(&format!("{text}b")));
    }
}
