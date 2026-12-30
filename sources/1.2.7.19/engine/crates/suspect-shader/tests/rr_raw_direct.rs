//! Raw reflections given straight to Ray Reconstruction (`SUSPECT_RR_RAW_DIRECT`): the
//! rules of `code.rs` for the reflections' two spatial filters and their blur.
//!
//! The host writes a word at user-data dword 6 of the three programs, which is `s6` as a
//! program is entered (`suspect_gpu`'s `rr_direct`): 31 while they are to run raw, 0
//! otherwise. The rules keep it in `s97` and move one value of each program by it:
//!
//! - the filters, a thread's count of its neighbours' samples, where only the pixels with a
//!   ray of their own are in EXEC: by 31 it is 0, and such a pixel takes its own ray alone,
//!   which is the title's path where the filter's radius is under a texel;
//! - the blur, the bit that sends a pixel to the store as it was read: by 31 it is set.
//!
//! By 0 each value is the title's. The filters have more rules, for the sign they store a hit
//! distance with: while the word is 31 it says whether the distance is the pixel's own ray's.
//!
//! What a rule replaces is held here as the title's words, a few each. Offsets are
//! SpatialFilter_Std's, with SpatialFilter's in brackets. Read from the text of the data
//! file, as `reflection_filter.rs` does; the same layout of `code.rs` is assumed (`Code {`,
//! `fnv: 0x..,`, `from: 0x..,` and `to: 0x..,`, `words: &[` closed by `]` outside comments).
//!
//! After `reflection_raw.rs` and `reflection_hit_sign.rs` of 808squigg/Fidelity
//! (GPL-3.0-or-later), without what they hold for the resolves.

use std::collections::HashMap;
use std::path::Path;

const STD: &str = "0x5760_82ff_a6c8_171c"; // 63381c3250b287fa, SpatialFilter_Std
const FULL: &str = "0x0af3_8db4_05c5_9ec3"; // ff6fdf23ce0b9048, SpatialFilter
const BLUR: &str = "0x6721_298c_9635_0f88"; // dce085c07b9414b6, BilateralBlur

/// The word of a program that runs raw (`suspect_gpu`'s `rr_direct::RAW`).
const RAW: u32 = 31;

const S_NOP: u32 = 0xBF80_0000;
const V_NOP: u32 = 0x7E00_0000;

/// The registers these rules alone name.
const OURS: [&str; 5] = ["s97", "s[100:101]", "s100", "v56", "v66"];

/// What differs between the filters' two builds: the count, the mask its branch saves, the
/// mark (the first VGPR past those the build's header gives it, 56 and 66), the flag, and the
/// places.
struct Build {
    fnv: &'static str,
    count: &'static str,
    mask: &'static str,
    mark: &'static str,
    flag: &'static str,
    /// The `v_nop` after the pixel's word is loaded, before bit 29 is tested.
    init: usize,
    /// Where the count is first read by the pixels with a ray of their own.
    shift: usize,
    /// Where its branch goes, in the title's code and in the rule's.
    to: usize,
    /// Where the title sets the flag to 1.
    flag_at: usize,
    /// The `s_nop` after the `v_min_f32` with which a ray that missed takes a neighbour's
    /// distance.
    fill: usize,
    /// The title's words at `shift`: the mask saved, the count tested, the branch, a wait.
    title_shift: [u32; 4],
    /// The title's word at `flag_at`: `v_mov_b32 flag, 1`.
    title_flag: u32,
    /// The title's words where the flag is read and picks the sign.
    title_read: [u32; 3],
}

const BUILDS: [Build; 2] = [
    Build {
        fnv: STD,
        count: "v32",
        mask: "s[24:25]",
        mark: "v56",
        flag: "v7",
        init: 0x694,
        shift: 0x728,
        to: 0x75c,
        flag_at: 0x10fc,
        fill: 0x1294,
        title_shift: [0xBE98_047E, 0x7DA4_4080, 0xBF88_000A, 0xBF8C_C07F],
        title_flag: 0x7E0E_0281,
        title_read: [0x7D8A_0E80, 0xD501_000A, 0x01A9_E6F2],
    },
    Build {
        fnv: FULL,
        count: "v17",
        mask: "s[42:43]",
        mark: "v66",
        flag: "v10",
        init: 0x2810,
        shift: 0x2864,
        to: 0x2898,
        flag_at: 0x338c,
        fill: 0x3524,
        title_shift: [0xBEAA_047E, 0x7DA4_2280, 0xBF88_000A, 0xBF8C_C07F],
        title_flag: 0x7E14_0281,
        title_read: [0x7D8A_1480, 0xD501_000A, 0x01A9_E6F2],
    },
];

/// A rule of `code.rs`: its place in the list (among all rules), the bytes it replaces and
/// its words.
struct Rule {
    nth: usize,
    from: usize,
    to: usize,
    words: Vec<u32>,
}

impl Rule {
    /// Its instructions ([`text_at`]).
    fn text(&self) -> Vec<String> {
        text_at(self.from, &self.words)
    }

    fn names(&self, registers: &[&str]) -> bool {
        self.text().iter().any(|t| operands(t).any(|o| registers.contains(&o)))
    }
}

/// The operands of an instruction, the one it writes first.
fn operands(text: &str) -> impl Iterator<Item = &str> {
    text.split_once(' ').map_or("", |(_, ops)| ops).split(", ")
}

/// The rules of `code.rs` whose `fnv` is `fnv`, in the order of the list.
fn rules(fnv: &str) -> Vec<Rule> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/emit/by_hash/code.rs");
    let text = std::fs::read_to_string(path).unwrap();
    let field = |rule: &str, name: &str| {
        let value = rule.split(&format!("{name}: 0x")).nth(1).unwrap().split(',').next().unwrap();
        usize::from_str_radix(value, 16).unwrap()
    };
    let mut rules = Vec::new();
    for (nth, rule) in text.split("Code {").skip(1).enumerate() {
        if !rule.contains(&format!("fnv: {fnv},")) {
            continue;
        }
        assert!(rule.contains("every_host: true,"), "{fnv}: a rule for some hosts only");
        let mut words = Vec::new();
        let list = rule.split("words: &[").nth(1).unwrap();
        for line in list.lines().map(|l| l.split("//").next().unwrap().trim()) {
            let (line, end) = match line.split_once(']') {
                Some((line, _)) => (line, true),
                None => (line, false),
            };
            for word in line.split(',').map(str::trim).filter(|w| !w.is_empty()) {
                let hex = word.trim_start_matches("0x").replace('_', "");
                words.push(u32::from_str_radix(&hex, 16).unwrap());
            }
            if end {
                break;
            }
        }
        rules.push(Rule { nth, from: field(rule, "from"), to: field(rule, "to"), words });
    }
    assert!(!rules.is_empty(), "no rule with fnv {fnv}");
    rules
}

/// The rules of a program that are these, in the order of the list.
fn raw_rules(fnv: &str) -> Vec<Rule> {
    rules(fnv).into_iter().filter(|r| r.names(&OURS)).collect()
}

/// The rule of these that starts at `from`.
fn raw_rule(fnv: &str, from: usize) -> Rule {
    raw_rules(fnv).into_iter().find(|r| r.from == from).unwrap_or_else(|| panic!("{fnv}: no rule at {from:#x}"))
}

/// `words`, which start at `at` in their program, in SP3 syntax (the programs are of 64-lane
/// waves), with a branch as its name and its target's place in the program: a branch's word
/// holds the distance in words from the instruction after it, and the decoder takes no branch
/// out of what it is given.
fn text_at(at: usize, words: &[u32]) -> Vec<String> {
    let own = |w: u32| matches!(w >> 16, 0xBF81 | 0xBF82 | 0xBF84 | 0xBF85 | 0xBF88);
    let plain: Vec<u32> = words.iter().map(|&w| if own(w) { S_NOP } else { w }).collect();
    let mut bytes: Vec<u8> = plain.iter().flat_map(|w| w.to_le_bytes()).collect();
    bytes.extend(0xBF81_0000u32.to_le_bytes()); // s_endpgm, so the decoder ends there
    let insts = suspect_shader::gfx10::decode(&bytes).unwrap();
    let mut out: Vec<String> = insts[..insts.len() - 1].iter().map(|i| i.text(true)).collect();
    if words.iter().any(|&w| own(w)) {
        // A line a word: no instruction of two words beside a branch.
        assert_eq!(out.len(), words.len(), "a branch among instructions of two words");
        for (k, &w) in words.iter().enumerate().filter(|(_, w)| own(**w)) {
            let to = (at + 4 * k + 4).wrapping_add_signed(4 * isize::from(w as u16 as i16));
            out[k] = match w >> 16 {
                0xBF81 => "s_endpgm".to_owned(),
                0xBF82 => format!("s_branch {to:#x}"),
                0xBF84 => format!("s_cbranch_scc0 {to:#x}"),
                0xBF85 => format!("s_cbranch_scc1 {to:#x}"),
                _ => format!("s_cbranch_execz {to:#x}"),
            };
        }
    }
    out
}

/// What `v_lshrrev_b32 dst, s97, src` leaves in `dst` for `value` in `src` and `word` in
/// `s97`: the instruction shifts by the low five bits.
fn shifted(value: u32, word: u32) -> u32 {
    value >> (word & 31)
}

#[test]
fn each_program_has_these_rules_and_no_other_of_its_rules_names_their_registers() {
    // `s97`, `s[100:101]` and the marks are these rules' alone: the stores of the filters have
    // `s90`, the tiles `s91`-`s96`. (That the title's code names none of them is read from its
    // listing, which is not kept here.)
    for b in &BUILDS {
        let at: Vec<usize> = raw_rules(b.fnv).iter().map(|r| r.from).collect();
        assert_eq!(at, [0x1c, 0x20, b.init, b.shift, b.shift + 0x10, b.flag_at, b.fill], "{}", b.fnv);
    }
    let at: Vec<usize> = rules(BLUR).iter().map(|r| r.from).collect();
    assert_eq!(at, [0x0, 0x110], "the blur has no other rules");
    // Each register is written as the program is entered and only read after; the mark again
    // where a pixel has a ray of its own.
    for (fnv, writes) in [
        (STD, &["s_mov_b32 s97, s6", "s_cselect_b64 s[100:101], -1, 0", "v_mov_b32 v56, s100", "v_mov_b32 v56, -1"][..]),
        (FULL, &["s_mov_b32 s97, s6", "s_cselect_b64 s[100:101], -1, 0", "v_mov_b32 v66, s100", "v_mov_b32 v66, -1"][..]),
        (BLUR, &["s_mov_b32 s97, s6"][..]),
    ] {
        let written: Vec<String> = rules(fnv)
            .iter()
            .flat_map(Rule::text)
            .filter(|t| operands(t).next().is_some_and(|first| OURS.contains(&first)))
            .collect();
        assert_eq!(written, writes, "{fnv}");
    }
}

#[test]
fn the_word_is_kept_before_anything_writes_s6_and_after_the_tiles_rule() {
    for b in &BUILDS {
        let fnv = b.fnv;
        let (keep, mask) = (raw_rule(fnv, 0x1c), raw_rule(fnv, 0x20));
        assert_eq!((keep.from, keep.to), (0x1c, 0x20), "{fnv}");
        assert_eq!(keep.text(), ["s_mov_b32 s97, s6"], "{fnv}");
        assert_eq!((mask.from, mask.to), (0x20, 0x28), "{fnv}");
        assert_eq!(mask.text(), ["s_cmp_eq_u32 s6, 0", "s_cselect_b64 s[100:101], -1, 0"], "{fnv}");
        // The tiles' rule of the head: 0x0..0x28, of which its words take 0x0..0x1c. Rules are
        // written in the order of the list, each with `s_nop` after its words: these come later.
        let all = rules(fnv);
        let head = all.iter().find(|r| r.from == 0).unwrap();
        assert_eq!((head.from, head.to, head.words.len()), (0x0, 0x28, 7), "{fnv}");
        assert!(head.nth < keep.nth && head.nth < mask.nth, "{fnv}: before the rule of the head");
        // They run once a group: the passes' loop comes back in behind them (0x28), and the
        // title's code first writes `s6` at 0x50 (`reflection_filter.rs`: "0x28-0x60, the
        // title's: `s6`").
        let back = all.iter().flat_map(Rule::text).filter(|t| t == "s_branch 0x28").count();
        assert_eq!(back, 1, "{fnv}");
    }
    // The blur writes `s6` at 0x1c before reading it: the word is kept in its first `v_nop`, of
    // three words.
    let keep = raw_rule(BLUR, 0);
    assert_eq!((keep.from, keep.to), (0x0, 0xc));
    assert_eq!(keep.words, [0xBEE1_0306, S_NOP, S_NOP]);
    assert_eq!(keep.text()[0], "s_mov_b32 s97, s6");
}

#[test]
fn a_rule_fills_its_stretch_and_lies_in_no_others_but_the_tiles_padding() {
    for fnv in [STD, FULL, BLUR] {
        let all = rules(fnv);
        for rule in raw_rules(fnv) {
            // No `s_nop` behind its words: nothing but its words is written.
            assert_eq!(rule.to - rule.from, 4 * rule.words.len(), "{fnv}: the rule at {:#x}", rule.from);
            let over: Vec<usize> = all
                .iter()
                .filter(|o| o.nth != rule.nth && o.from < rule.to && rule.from < o.to)
                .map(|o| o.from)
                .collect();
            let want: &[usize] = if fnv != BLUR && rule.to <= 0x28 { &[0x0] } else { &[] };
            assert_eq!(over, want, "{fnv}: the rule at {:#x}", rule.from);
        }
    }
}

#[test]
fn a_pixel_with_a_ray_of_its_own_takes_no_neighbours_sample() {
    for b in &BUILDS {
        let shift = raw_rule(b.fnv, b.shift);
        assert_eq!(
            shift.text(),
            [
                format!("v_lshrrev_b32 {c}, s97, {c}", c = b.count),
                format!("s_mov_b64 {}, exec", b.mask),
                format!("v_cmpx_eq_u32 exec, 0, {}", b.count),
                format!("s_cbranch_execz {:#x}", b.to),
            ],
            "{}",
            b.fnv
        );
        // What it replaces: the title's three instructions and a wait. The three are the rule's
        // last three, one word further on, and the branch still goes where it went.
        let was = text_at(b.shift, &b.title_shift);
        assert_eq!(was[3], "s_waitcnt lgkmcnt(0)", "{}", b.fnv);
        assert_eq!(shift.text()[1..], was[..3], "{}", b.fnv);
        assert_eq!(shift.words[3], b.title_shift[2] - 1, "{}: the branch, a word shorter", b.fnv);
    }
    // The count: 0 where the radius is under a texel, else 2 to the title's most.
    for count in [0u32, 2, 3, 8, 16, 64, 255] {
        assert_eq!(shifted(count, 0), count, "the title's");
        assert_eq!(shifted(count, RAW), 0, "none");
    }
}

#[test]
fn the_blur_takes_no_mean_by_the_word() {
    let rule = raw_rule(BLUR, 0x110);
    assert_eq!((rule.from, rule.to), (0x110, 0x11c));
    assert_eq!(rule.text(), ["v_and_or_b32 v2, v2, 4, s97", "s_mov_b64 s[52:53], exec"]);
    // The title's: bit 2 of the packed word, the mask the branch to the store (0x788) takes
    // back, and a wait, a no-op in translation.
    let was = text_at(0x110, &[0x3604_0484, 0xBEB4_047E, 0xBF8C_C07F]);
    assert_eq!(was, ["v_and_b32 v2, 4, v2", "s_mov_b64 s[52:53], exec", "s_waitcnt lgkmcnt(0)"]);
    // `v_cmpx_eq_u32 exec, 0, v2` at 0x124 keeps the pixels that take the mean: by 0 the bit is
    // the title's, by 31 no pixel is kept.
    let tested = |packed: u32, word: u32| (packed & 4) | word;
    for packed in [0u32, 1, 4, 5, 0xffff_fffb] {
        assert_eq!(tested(packed, 0), packed & 4);
        assert_ne!(tested(packed, RAW), 0);
    }
}

#[test]
fn the_sign_s_rules_take_words_the_title_has_nothing_in_but_the_flag_s() {
    for b in &BUILDS {
        let text = |from| raw_rule(b.fnv, from).text();
        assert_eq!(text(b.init), [format!("v_mov_b32 {}, s100", b.mark)], "{}", b.fnv);
        assert_eq!(text(b.shift + 0x10), [format!("v_mov_b32 {}, -1", b.mark)], "{}", b.fnv);
        assert_eq!(text(b.flag_at), [format!("v_mov_b32 {}, {}", b.flag, b.mark)], "{}", b.fnv);
        assert_eq!(text(b.fill), [format!("v_and_b32 {f}, s100, {f}", f = b.flag)], "{}", b.fnv);
        // What they replace: a `v_nop`, two `s_nop`, and where the title sets the flag to 1.
        assert_eq!(text_at(b.init, &[V_NOP]), ["v_nop"]);
        assert_eq!(text_at(b.flag_at, &[b.title_flag]), [format!("v_mov_b32 {}, 1", b.flag)], "{}", b.fnv);
        assert_eq!(
            text_at(0, &b.title_read),
            [format!("v_cmp_ne_u32 vcc, 0, {}", b.flag), "v_cndmask_b32 v10, 1.0, -1.0, vcc".to_owned()],
            "{}: the one reader: a flag not 0 is a distance times -1",
            b.fnv
        );
    }
}

/// A lane's registers, as the rules leave them.
#[derive(Default)]
struct Lane {
    regs: HashMap<String, u32>,
    scc: bool,
}

impl Lane {
    fn get(&self, op: &str) -> u32 {
        match op.parse::<i32>() {
            Ok(n) => n as u32,
            Err(_) => *self.regs.get(op).unwrap_or_else(|| panic!("{op} read before it is written")),
        }
    }

    /// Runs the instructions of these rules that write a register of a lane's own.
    fn run(&mut self, text: &[String]) {
        for t in text {
            let (name, _) = t.split_once(' ').unwrap();
            let ops: Vec<&str> = operands(t).collect();
            let value = match name {
                "s_cmp_eq_u32" => {
                    self.scc = self.get(ops[0]) == self.get(ops[1]);
                    continue;
                }
                "s_cselect_b64" => {
                    // A 64-bit inline constant: -1 is all ones in both halves.
                    let value = if self.scc { self.get(ops[1]) } else { self.get(ops[2]) };
                    let (low, high) = ops[0].trim_start_matches("s[").trim_end_matches(']').split_once(':').unwrap();
                    self.regs.insert(format!("s{low}"), value);
                    self.regs.insert(format!("s{high}"), value);
                    continue;
                }
                "s_mov_b32" | "v_mov_b32" => self.get(ops[1]),
                "v_and_b32" => self.get(ops[1]) & self.get(ops[2]),
                "v_lshrrev_b32" => shifted(self.get(ops[2]), self.get(ops[1])),
                _ => panic!("{t}: not one of these rules'"),
            };
            self.regs.insert(ops[0].to_owned(), value);
        }
    }
}

/// A pixel of a pass, as far as the count and the flag go.
#[derive(Clone, Copy, Debug)]
struct Pixel {
    /// Bit 29 of its word clear: a ray of its own this frame.
    own: bool,
    /// Its count of its neighbours' samples, as the title makes it.
    count: u32,
    /// Its sum of weights is above 0 (the filter divides by it).
    weighed: bool,
    /// Its ray missed and a neighbour's distance is found for it.
    fill: bool,
}

/// What a filter makes of the pixel by the rules of `b` with the word `word`: its count of its
/// neighbours' samples, and the sign it stores its hit distance with.
fn filtered(b: &Build, word: u32, p: Pixel) -> (u32, i32) {
    let text = |from| raw_rule(b.fnv, from).text();
    let mut lane = Lane::default();
    lane.regs.insert("s6".to_owned(), word);
    lane.regs.insert(b.count.to_owned(), p.count);
    lane.run(&text(0x1c));
    lane.run(&text(0x20));
    // The title writes over `s6` from here on.
    lane.regs.insert("s6".to_owned(), 0xDEAD_BEEF);
    lane.run(&text(b.init));
    if p.own {
        // The shift, then the count's test and branch, which are the title's.
        lane.run(&text(b.shift)[..1]);
        if lane.get(b.count) == 0 {
            lane.run(&text(b.shift + 0x10));
        }
    }
    lane.regs.insert(b.flag.to_owned(), 0);
    if p.weighed {
        lane.run(&text(b.flag_at));
    }
    if p.fill {
        lane.run(&text(b.fill));
    }
    (lane.get(b.count), if lane.get(b.flag) != 0 { -1 } else { 1 })
}

#[test]
fn by_0_a_filter_is_the_titles_and_by_31_it_keeps_each_ray_and_says_whose_it_is() {
    let bits = |n: u32, k: u32| n >> k & 1 == 1;
    for b in &BUILDS {
        for count in [0u32, 2, 8, 255] {
            for n in 0..8 {
                let p = Pixel { own: bits(n, 0), count, weighed: bits(n, 1), fill: bits(n, 2) };
                // The title's: the count as it was made, -1 where the sum of weights is above 0.
                assert_eq!(filtered(b, 0, p), (count, if p.weighed { -1 } else { 1 }), "{}: {p:?}", b.fnv);
                // Raw: no neighbour's sample for a pixel with a ray of its own, the others as they
                // were; -1 only where the distance is a ray's own. (Such a pixel's sum is its own
                // sample's weight, 1.)
                let left = if p.own { 0 } else { count };
                let own = p.own && p.weighed && !p.fill;
                assert_eq!(filtered(b, RAW, p), (left, if own { -1 } else { 1 }), "{}: {p:?}", b.fnv);
            }
        }
    }
}
