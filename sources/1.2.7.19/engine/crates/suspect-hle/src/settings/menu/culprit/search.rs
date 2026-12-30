//! Which options to try together next, and when to stop: from the player's answers alone, so that a test can play every
//! game there is.
//!
//! What may be wrong is held as a list of guesses: none of the options, one of them, two of which either cures it, two
//! that have to change together. A guess that the answers went against once stays, for anyone answers wrongly once; one
//! they went against twice is out. Each question is the one that parts the guesses left most evenly, which is halving
//! them; one that is nearly sure is tried by itself.
//!
//! An option is named only when it was better alone, twice, and a question with nothing changed was answered "no": who
//! sees every change as better, or answers by chance, is not told an option.

/// Options tried together, a bit each by their place in the list. 0: none, which is the player's own settings.
pub(super) type Set = u64;

/// How many options a [`Set`] has room for.
pub(super) const ROOM: usize = 40;

/// The questions there are at most.
const MOST: usize = 20;
/// How likely a wrong answer is taken to be, and two options at fault beside one.
const SLIP: f64 = 0.1;
const PAIR: f64 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Answer {
    pub tried: Set,
    /// Better than with the player's settings.
    pub better: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    One(usize),
    /// Only the two together make it better.
    Both(usize, usize),
    Nothing,
    /// The answers fit no guess.
    Unsure,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Try(Set),
    Done(Verdict),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Guess {
    Nothing,
    One(usize),
    Both(usize, usize),
    /// Two options that only fail together: either of them changed cures it.
    Either(usize, usize),
}

impl Guess {
    /// Whether `tried` is better if this is so.
    fn better(self, tried: Set) -> bool {
        let has = |i: usize| tried >> i & 1 == 1;
        match self {
            Guess::Nothing => false,
            Guess::One(i) => has(i),
            Guess::Both(a, b) => has(a) && has(b),
            Guess::Either(a, b) => has(a) || has(b),
        }
    }

    /// The options that cure it alone if this is so.
    fn alone(self) -> impl Iterator<Item = usize> {
        match self {
            Guess::Nothing | Guess::Both(..) => [None, None],
            Guess::One(i) => [Some(i), None],
            Guess::Either(a, b) => [Some(a), Some(b)],
        }
        .into_iter()
        .flatten()
    }

    fn likely(self) -> f64 {
        if matches!(self, Guess::Both(..) | Guess::Either(..)) { PAIR } else { 1.0 }
    }
}

fn members(group: Set) -> Vec<usize> {
    (0..Set::BITS as usize).filter(|i| group >> i & 1 == 1).collect()
}

fn guesses(groups: &[Set]) -> Vec<Guess> {
    let all = members(groups.iter().fold(0, |all, group| all | group));
    let pairs: Vec<(usize, usize)> = all.iter().enumerate().flat_map(|(k, &a)| all[k + 1..].iter().map(move |&b| (a, b))).collect();
    // (Options of two groups are never tried together.)
    let together = |&&(a, b): &&(usize, usize)| groups.iter().any(|group| group >> a & 1 == 1 && group >> b & 1 == 1);
    let ones = all.iter().map(|&i| Guess::One(i));
    let both = pairs.iter().filter(together).map(|&(a, b)| Guess::Both(a, b));
    let either = pairs.iter().map(|&(a, b)| Guess::Either(a, b));
    [Guess::Nothing].into_iter().chain(ones).chain(both).chain(either).collect()
}

/// The options of `group` that follow one another, from any of them on and round its end: enough sets to halve any list
/// of guesses with, and few enough to try them all.
fn runs(group: Set) -> Vec<Set> {
    let all = members(group);
    let of = |from: usize, len: usize| (from..from + len).fold(0, |set, k| set | 1 << all[k % all.len()]);
    let mut out: Vec<Set> = (1..all.len()).flat_map(|len| (0..all.len()).map(move |from| (from, len))).map(|(from, len)| of(from, len)).collect();
    out.extend((group != 0).then_some(group));
    out
}

struct Said<'a> {
    groups: &'a [Set],
    answers: &'a [Answer],
    /// The guesses that are left, each with how many answers went against it.
    left: Vec<(Guess, i32)>,
}

impl Said<'_> {
    fn count(&self, tried: Set, better: bool) -> usize {
        self.answers.iter().filter(|a| a.tried == tried && a.better == better).count()
    }

    fn last(&self) -> Option<Set> {
        self.answers.last().map(|a| a.tried)
    }

    /// One of the two may still cure it by itself.
    fn may_be_alone(&self, a: usize, b: usize) -> bool {
        self.left.iter().any(|(guess, _)| guess.alone().any(|i| i == a || i == b))
    }

    fn verdict(&self) -> Option<Verdict> {
        let checked = self.count(0, false) >= 1;
        for &(guess, _) in self.left.iter().filter(|_| checked) {
            if let Some(i) = guess.alone().find(|&i| self.count(1 << i, true) >= 2) {
                return Some(Verdict::One(i));
            }
            if let Guess::Both(a, b) = guess
                && self.count(1 << a | 1 << b, true) >= 2
                && !self.may_be_alone(a, b)
            {
                return Some(Verdict::Both(a, b));
            }
        }
        let nothing = self.left.iter().any(|(guess, _)| *guess == Guess::Nothing);
        if nothing && self.groups.iter().all(|&group| self.count(group, false) >= 2) {
            return Some(Verdict::Nothing);
        }
        (self.left.is_empty() || self.answers.len() >= MOST).then_some(Verdict::Unsure)
    }

    /// The whole of a group that was not answered "no" twice, the one asked least first; and not the one just asked.
    fn whole_group(&self) -> Set {
        let open = self.groups.iter().copied().filter(|&group| self.count(group, false) < 2 && self.last() != Some(group));
        open.min_by_key(|&group| self.count(group, false)).unwrap_or(0)
    }

    /// What to try to be sure of `guess`.
    fn to_confirm(&self, guess: Guess) -> Set {
        let score = |i: usize| self.count(1 << i, true) as i32 - self.count(1 << i, false) as i32;
        let set = match guess {
            Guess::Nothing => return self.whole_group(),
            Guess::One(i) => 1 << i,
            Guess::Either(a, b) => 1 << if score(b) > score(a) { b } else { a },
            Guess::Both(a, b) => {
                let both = 1 << a | 1 << b;
                if self.count(both, true) >= 1 && self.may_be_alone(a, b) {
                    let refused = |i: usize| self.count(1 << i, false);
                    let (first, second) = if refused(b) < refused(a) { (b, a) } else { (a, b) };
                    let open = |&i: &usize| self.last() != Some(1 << i) && refused(i) < 2 && self.left.iter().any(|(guess, _)| guess.alone().any(|j| j == i));
                    if let Some(i) = [first, second].into_iter().find(open) {
                        return 1 << i;
                    }
                }
                both
            }
        };
        if self.last() == Some(set) || (self.count(set, true) >= 2 && self.count(0, false) == 0) { 0 } else { set }
    }

    fn next(&self) -> Set {
        // Until something helps, all of each group in turns.
        if !self.answers.iter().any(|a| a.better) {
            return self.whole_group();
        }
        let weighed: Vec<(Guess, f64)> = self.left.iter().map(|&(guess, wrong)| (guess, guess.likely() * SLIP.powi(wrong))).collect();
        let total: f64 = weighed.iter().map(|(_, w)| w).sum();
        let mut best = weighed[0];
        for &one in &weighed[1..] {
            if one.1 > best.1 {
                best = one;
            }
        }
        if best.1 / total >= 0.5 {
            let set = self.to_confirm(best.0);
            if self.last() != Some(set) {
                return set;
            }
        }
        // How much the answer to `set` would tell, in millionths of a bit.
        let tells = |set: Set| {
            let yes = weighed.iter().filter(|(guess, _)| guess.better(set)).map(|(_, w)| w).sum::<f64>() / total;
            let yes = yes * (1.0 - SLIP) + (1.0 - yes) * SLIP;
            (-(yes * yes.log2() + (1.0 - yes) * (1.0 - yes).log2()) * 1e6).round() as i64
        };
        let sets = self.groups.iter().flat_map(|&group| runs(group)).filter(|&set| self.last() != Some(set));
        // Of two that tell the same, the one that changes less, and then the first.
        sets.min_by_key(|&set| (-tells(set), set.count_ones())).unwrap_or(0)
    }
}

/// What to do after `answers`. `groups` are options that can be tried together, none of them in two; a fault is looked
/// for within each.
pub(super) fn next(groups: &[Set], answers: &[Answer]) -> Step {
    let against = |guess: Guess| answers.iter().filter(|a| guess.better(a.tried) != a.better).count() as i32;
    let left = guesses(groups).into_iter().map(|guess| (guess, against(guess))).filter(|(_, wrong)| *wrong <= 1).collect();
    let said = Said { groups, answers, left };
    said.verdict().map_or_else(|| Step::Try(said.next()), Step::Done)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays a search whose question number `wrong` is answered the other way round.
    fn play(groups: &[Set], better: &dyn Fn(Set) -> bool, wrong: Option<usize>) -> (Verdict, Vec<Answer>) {
        let mut answers: Vec<Answer> = Vec::new();
        loop {
            match next(groups, &answers) {
                Step::Done(verdict) => return (verdict, answers),
                Step::Try(tried) => {
                    assert!(answers.last().is_none_or(|a| a.tried != tried), "the same is not asked twice running: {answers:?}");
                    assert!(tried == 0 || groups.iter().any(|group| tried & !group == 0), "the groups are not mixed: {tried:b}");
                    answers.push(Answer { tried, better: better(tried) != (wrong == Some(answers.len())) });
                }
            }
            assert!(answers.len() <= MOST, "it never ends: {answers:?}");
        }
    }

    /// Lists of `n` options in one group, and in two of several sizes.
    fn lists(n: usize) -> Vec<Vec<Set>> {
        let all = (1 << n) - 1;
        let mut out = vec![vec![all]];
        for first in [1, n / 2, n.saturating_sub(1)] {
            if (1..n).contains(&first) {
                let a = (1 << first) - 1;
                out.push(vec![a, all & !a]);
            }
        }
        out.dedup();
        out
    }

    /// The whole of every search with no wrong answer, and with one at each place.
    fn every(groups: &[Set], better: &dyn Fn(Set) -> bool, check: &dyn Fn(Verdict, &[Answer], Option<usize>)) {
        let (verdict, answers) = play(groups, better, None);
        check(verdict, &answers, None);
        for wrong in 0..answers.len() + 3 {
            let (verdict, answers) = play(groups, better, Some(wrong));
            check(verdict, &answers, Some(wrong));
        }
    }

    #[test]
    fn one_culprit_is_found_whichever_it_is_and_whichever_answer_is_wrong() {
        for n in 1..=9 {
            for groups in lists(n) {
                for i in 0..n {
                    every(&groups, &|set| set >> i & 1 == 1, &|verdict, answers, wrong| {
                        assert_eq!(verdict, Verdict::One(i), "of {groups:?}, answer {wrong:?} wrong: {answers:?}");
                        let most = if wrong.is_some() { 12 } else { 8 };
                        assert!(answers.len() <= most, "{} questions for {n}", answers.len());
                    });
                }
            }
        }
    }

    #[test]
    fn none_is_told_as_none() {
        for n in 1..=9 {
            for groups in lists(n) {
                every(&groups, &|_| false, &|verdict, answers, wrong| {
                    assert_eq!(verdict, Verdict::Nothing, "of {groups:?}, answer {wrong:?} wrong: {answers:?}");
                });
                let (_, answers) = play(&groups, &|_| false, None);
                assert!(answers.len() <= 4, "each list twice, and nothing between two of the same: {answers:?}");
            }
        }
    }

    /// The fault shows only with both as the player has them: either one changed cures it, and either is right.
    #[test]
    fn of_two_that_only_fail_together_one_is_named() {
        for n in 2..=8 {
            for groups in lists(n) {
                for a in 0..n {
                    for b in a + 1..n {
                        every(&groups, &|set| (set >> a | set >> b) & 1 == 1, &|verdict, answers, wrong| {
                            let right = [Verdict::One(a), Verdict::One(b)].contains(&verdict);
                            assert!(right, "{a} {b} of {groups:?}, answer {wrong:?} wrong: {verdict:?} {answers:?}");
                        });
                    }
                }
            }
        }
    }

    /// Two that each spoil it by themselves: only both changed cure it.
    #[test]
    fn two_that_have_to_change_together_are_named_together() {
        for n in 2..=8 {
            for groups in lists(n) {
                for a in 0..n {
                    for b in a + 1..n {
                        if groups.iter().all(|group| group >> a & 1 != group >> b & 1) {
                            continue;
                        }
                        every(&groups, &|set| set >> a & 1 == 1 && set >> b & 1 == 1, &|verdict, answers, wrong| {
                            assert_eq!(verdict, Verdict::Both(a, b), "of {groups:?}, answer {wrong:?} wrong: {answers:?}");
                        });
                    }
                }
            }
        }
    }

    #[test]
    fn who_sees_everything_better_is_told_no_option() {
        for n in 1..=9 {
            for groups in lists(n) {
                let (verdict, answers) = play(&groups, &|_| true, None);
                assert_eq!(verdict, Verdict::Unsure, "{answers:?}");
            }
        }
    }

    /// However it is answered, an option is named only after it was better alone twice, and not better with nothing
    /// changed.
    #[test]
    fn nothing_is_named_that_was_not_seen_twice() {
        // Any answers at all: those of a plain generator.
        let mut seed = 0x2545_F491_4F6C_DD1D_u64;
        let mut chance = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed & 1 == 1
        };
        let mut named = 0;
        for round in 0..600 {
            let groups = &lists(2 + round % 9)[0];
            let mut answers: Vec<Answer> = Vec::new();
            let verdict = loop {
                match next(groups, &answers) {
                    Step::Done(verdict) => break verdict,
                    Step::Try(tried) => answers.push(Answer { tried, better: chance() }),
                }
            };
            let count = |tried: Set, better: bool| answers.iter().filter(|a| a.tried == tried && a.better == better).count();
            let set = match verdict {
                Verdict::One(i) => 1 << i,
                Verdict::Both(a, b) => 1 << a | 1 << b,
                Verdict::Nothing | Verdict::Unsure => continue,
            };
            named += 1;
            assert!(count(set, true) >= 2 && count(0, false) >= 1, "{verdict:?} after {answers:?}");
        }
        assert!(named > 0);
    }

    #[test]
    fn a_long_list_takes_few_questions_and_the_longest_has_room() {
        let groups = [(1 << 20) - 1, 0b1_1111 << 20];
        for i in 0..25 {
            let (verdict, answers) = play(&groups, &|set| set >> i & 1 == 1, None);
            assert_eq!(verdict, Verdict::One(i));
            assert!(answers.len() <= 10, "{answers:?}");
        }
        let all = (1 << ROOM) - 1;
        assert_eq!(play(&[all], &|set| set >> (ROOM - 1) & 1 == 1, None).0, Verdict::One(ROOM - 1));
        assert_eq!(next(&[], &[]), Step::Done(Verdict::Nothing), "nothing to try");
    }
}
