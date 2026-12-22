//! 인식한 말에서 '시작', '하나둘셋' 같은 찾을 말을 찾는다.

use serde::{Deserialize, Serialize};

/// 이보다 오래 쉬었으면 이어진 말로 보지 않는다 (초)
const MAX_GAP: f64 = 1.5;
/// 이보다 확신이 낮으면 바로 자르지 않고 사용자에게 묻는다
const SURE: f32 = 0.35;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Word {
    pub text: String,
    pub start: f64,
    pub end: f64,
    /// 인식 확신 (0~1)
    pub p: f32,
    /// 몇 번째 문장인지
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Hit {
    pub trigger: String,
    pub start: f64,
    pub end: f64,
    /// false 면 비슷하게 들린 말이라 확인이 필요함
    pub sure: bool,
    /// 찾은 단어 범위 (words 의 처음, 끝)
    pub first: usize,
    pub last: usize,
}

/// 비교용 글자: 문장부호를 빼고, 숫자로 적힌 1·2·3 은 말로 바꾼다
fn normalize(text: &str) -> Vec<char> {
    let chars: Vec<char> = text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect();
    if !chars.is_empty() && chars.iter().all(|c| matches!(c, '1' | '2' | '3')) {
        chars
            .iter()
            .flat_map(|c| match c {
                '1' => "하나".chars(),
                '2' => "둘".chars(),
                _ => "셋".chars(),
            })
            .collect()
    } else {
        chars
    }
}

/// 한글 음절을 자음·모음으로 나눈다 ('작' → ㅈ ㅏ ㄱ)
fn jamo(chars: &[char]) -> Vec<u32> {
    let mut out = Vec::new();
    for &c in chars {
        let code = c as u32;
        if (0xAC00..=0xD7A3).contains(&code) {
            let n = code - 0xAC00;
            out.push(n / 588);
            out.push(100 + n % 588 / 28);
            if n % 28 != 0 {
                out.push(200 + n % 28);
            }
        } else {
            out.push(1000 + code);
        }
    }
    out
}

/// 자음·모음 하나만 다른지 (시작 ↔ 시장)
fn one_apart(a: &[u32], b: &[u32]) -> bool {
    let same_front = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let same_back = a.iter().rev().zip(b.iter().rev()).take_while(|(x, y)| x == y).count();
    let longest = a.len().max(b.len());
    a != b && a.len().abs_diff(b.len()) <= 1 && same_front + same_back + 1 >= longest
}

/// 찾을 말이 나온 곳을 시간 순서로 돌려준다. 긴 말을 먼저 찾아 '하나둘셋' 안의 '둘셋'이 겹쳐 잡히지 않는다
pub fn find(words: &[Word], triggers: &[String]) -> Vec<Hit> {
    let mut wanted: Vec<(String, Vec<char>)> = triggers
        .iter()
        .map(|t| (t.clone(), normalize(t)))
        .filter(|(_, n)| !n.is_empty())
        .collect();
    wanted.sort_by_key(|(_, n)| std::cmp::Reverse(n.len()));

    let mut hits: Vec<Hit> = Vec::new();
    for exact in [true, false] {
        for (trigger, target) in &wanted {
            for run in runs(words) {
                search(words, run, trigger, target, exact, &mut hits);
            }
        }
    }
    hits.sort_by(|a, b| a.start.total_cmp(&b.start));
    hits
}

/// 쉬지 않고 이어진 단어 묶음
fn runs(words: &[Word]) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::new();
    let mut from = 0;
    for i in 1..=words.len() {
        if i == words.len() || words[i].start - words[i - 1].end >= MAX_GAP {
            if from < i {
                out.push(from..i);
            }
            from = i;
        }
    }
    out
}

fn search(words: &[Word], run: std::ops::Range<usize>, trigger: &str, target: &[char], exact: bool, hits: &mut Vec<Hit>) {
    // 묶음의 글자를 이어 붙이고, 글자마다 몇 번째 단어에서 왔는지 적어 둔다
    let mut text = Vec::new();
    let mut owner = Vec::new();
    for i in run {
        for c in normalize(&words[i].text) {
            text.push(c);
            owner.push(i);
        }
    }
    let target_jamo = jamo(target);
    let size = target.len();
    let mut at = 0;
    while at + size <= text.len() {
        let part = &text[at..at + size];
        let word_start = at == 0 || owner[at - 1] != owner[at];
        // 한 글자짜리 말은 다른 단어 속에서도 흔하므로 단어 전체가 같을 때만 ('자' ≠ '자동차')
        let whole = size > 1 || (word_start && (at + 1 == text.len() || owner[at + 1] != owner[at]));
        let found = if exact {
            whole && part == target
        } else {
            size >= 2 && word_start && one_apart(&jamo(part), &target_jamo)
        };
        let (first, last) = (owner[at], owner[at + size - 1]);
        if found && !hits.iter().any(|h| h.first <= last && first <= h.last) {
            let group = &words[first..=last];
            let p = group.iter().map(|w| w.p).sum::<f32>() / group.len() as f32;
            hits.push(Hit {
                trigger: trigger.to_string(),
                start: group[0].start,
                end: group[group.len() - 1].end,
                sure: exact && p >= SURE,
                first,
                last,
            });
            at += size;
        } else {
            at += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(list: &[(&str, f64, f64)]) -> Vec<Word> {
        list.iter().map(|(t, s, e)| Word { text: t.to_string(), start: *s, end: *e, p: 0.9, line: 0 }).collect()
    }

    fn run(list: &[(&str, f64, f64)], triggers: &[&str]) -> Vec<(String, f64, f64, bool)> {
        let triggers: Vec<String> = triggers.iter().map(|t| t.to_string()).collect();
        find(&words(list), &triggers).into_iter().map(|h| (h.trigger, h.start, h.end, h.sure)).collect()
    }

    const ALL: &[&str] = &["시작", "하나둘셋", "둘셋"];

    #[test]
    fn finds_word_with_ending() {
        assert_eq!(run(&[("자,", 0.0, 0.3), ("시작할게요.", 0.4, 1.2)], ALL), [("시작".into(), 0.4, 1.2, true)]);
    }

    #[test]
    fn joins_split_words_and_digits_once() {
        assert_eq!(run(&[("하나,", 1.0, 1.4), ("둘,", 1.5, 1.8), ("셋!", 1.9, 2.3)], ALL), [("하나둘셋".into(), 1.0, 2.3, true)]);
        assert_eq!(run(&[("1,", 1.0, 1.4), ("2,", 1.5, 1.8), ("3!", 1.9, 2.3)], ALL), [("하나둘셋".into(), 1.0, 2.3, true)]);
        assert_eq!(run(&[("123", 1.0, 2.0)], ALL), [("하나둘셋".into(), 1.0, 2.0, true)]);
    }

    #[test]
    fn long_pause_is_not_joined() {
        assert_eq!(run(&[("하나", 1.0, 1.4), ("둘", 4.0, 4.3), ("셋", 4.4, 4.8)], ALL), [("둘셋".into(), 4.0, 4.8, true)]);
    }

    #[test]
    fn single_letters_are_not_false_hits() {
        // 예전 버전은 '시' '둘' 한 글자도 '시작' '둘셋'으로 잡았음
        assert_eq!(run(&[("시", 0.0, 0.2), ("둘", 2.0, 2.3), ("자동차", 4.0, 4.5)], &["시작", "둘셋", "자"]), []);
        assert_eq!(run(&[("자,", 0.0, 0.2)], &["자"]).len(), 1);
    }

    #[test]
    fn similar_word_asks_first() {
        assert_eq!(run(&[("우리", 0.0, 0.3), ("시장", 0.4, 0.8), ("놀이", 0.9, 1.2)], ALL), [("시작".into(), 0.4, 0.8, false)]);
        assert_eq!(run(&[("시소", 0.4, 0.8), ("사자", 1.0, 1.4)], ALL), []);
    }

    #[test]
    fn low_confidence_asks_first() {
        let mut w = words(&[("시작", 0.0, 0.5)]);
        w[0].p = 0.1;
        assert!(!find(&w, &["시작".to_string()])[0].sure);
    }

    #[test]
    fn repeated_hits_and_empty_triggers() {
        assert_eq!(run(&[("시작", 0.0, 0.5), ("시작", 3.0, 3.5)], &["시작", "", "!!"]).len(), 2);
        assert_eq!(run(&[], ALL), []);
    }
}
