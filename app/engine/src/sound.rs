//! 소리 크기로 파형을 그리고, 자를 지점을 조용한 곳에 맞춘다.

use crate::triggers::{Hit, Word};

pub const RATE: usize = 16_000;
/// 소리 크기를 재는 간격 (10ms)
const FRAME: usize = RATE / 100;

/// 10ms 마다의 소리 크기
pub struct Loudness {
    frames: Vec<f32>,
    /// 조용한 정도: 아래쪽 10% 크기
    floor: f32,
}

impl Loudness {
    pub fn new(audio: &[f32]) -> Self {
        let frames: Vec<f32> = audio
            .chunks(FRAME)
            .map(|c| (c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32).sqrt())
            .collect();
        let mut sorted = frames.clone();
        sorted.sort_by(f32::total_cmp);
        let floor = sorted.get(sorted.len() / 10).copied().unwrap_or(0.0);
        Self { frames, floor }
    }

    fn peak(&self, start: f64, end: f64) -> f32 {
        let (a, b) = (index(start), index(end) + 1);
        self.frames.iter().take(b).skip(a).copied().fold(0.0, f32::max)
    }

    /// 말소리가 거의 없는데 인식된 단어인지 (음성 인식이 조용한 곳에서 지어낸 말)
    pub fn is_silent(&self, start: f64, end: f64) -> bool {
        let peak = self.peak(start, end);
        peak < 0.002 || peak < self.floor * 1.5
    }

    /// 단어의 앞뒤를 조용해지는 곳까지 넓힌다. 옆 단어(before, after)는 넘지 않는다
    pub fn widen(&self, start: f64, end: f64, before: f64, after: f64) -> (f64, f64) {
        let quiet = (self.floor * 2.0).max(self.peak(start, end) * 0.08);
        let back = index((start - 0.4).max(before));
        let front = index((end + 0.8).min(after));
        let (s, e) = (index(start), index(end));
        let from = (back..=s).rev().find(|&i| self.at(i) <= quiet);
        let to = (e..=front.max(e)).find(|&i| self.at(i) <= quiet);
        // 조용한 곳이 없으면 가까운 범위에서 가장 작은 곳
        let from = from.unwrap_or_else(|| self.softest(back.max(s.saturating_sub(15)), s));
        let to = to.unwrap_or_else(|| self.softest(e, front.min(e + 15).max(e)));
        (from as f64 / 100.0, (to as f64 + 1.0) / 100.0)
    }

    fn at(&self, i: usize) -> f32 {
        self.frames.get(i).copied().unwrap_or(0.0)
    }

    fn softest(&self, from: usize, to: usize) -> usize {
        (from..=to).min_by(|&a, &b| self.at(a).total_cmp(&self.at(b))).unwrap_or(from)
    }

    /// 화면 파형: 전체를 count 칸으로 나눈 크기 (0~1)
    pub fn wave(&self, count: usize) -> Vec<f32> {
        if self.frames.is_empty() {
            return vec![0.0; count];
        }
        let top = self.frames.iter().copied().fold(0.0001, f32::max);
        (0..count)
            .map(|i| {
                let a = i * self.frames.len() / count;
                let b = ((i + 1) * self.frames.len() / count).max(a + 1);
                let peak = self.frames[a..b.min(self.frames.len())].iter().copied().fold(0.0, f32::max);
                ((peak / top).sqrt() * 100.0).round() / 100.0
            })
            .collect()
    }
}

fn index(time: f64) -> usize {
    (time.max(0.0) * 100.0) as usize
}

/// 찾은 곳의 앞뒤를 소리에 맞춰 다듬는다
pub fn fit(hits: &mut [Hit], words: &[Word], loudness: &Loudness, duration: f64) {
    for hit in hits {
        let before = if hit.first > 0 { words[hit.first - 1].end.min(hit.start) } else { 0.0 };
        let after = words.get(hit.last + 1).map_or(duration, |w| w.start.max(hit.end));
        let (start, end) = loudness.widen(hit.start, hit.end, before, after);
        hit.start = start;
        hit.end = end.min(duration);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1~2초에만 소리가 나는 3초짜리
    fn tone() -> Vec<f32> {
        (0..RATE * 3)
            .map(|i| if (RATE..RATE * 2).contains(&i) { (i as f32 * 0.1).sin() * 0.3 } else { 0.0005 })
            .collect()
    }

    #[test]
    fn widens_to_quiet() {
        let l = Loudness::new(&tone());
        let (a, b) = l.widen(1.2, 1.7, 0.0, 3.0);
        assert!((0.97..=1.0).contains(&a), "{a}");
        assert!((2.0..=2.03).contains(&b), "{b}");
    }

    #[test]
    fn stops_at_next_word() {
        let l = Loudness::new(&tone());
        let (a, b) = l.widen(1.2, 1.5, 1.15, 1.6);
        assert!(a >= 1.14 && b <= 1.62, "{a} {b}");
    }

    #[test]
    fn silence_and_wave() {
        let l = Loudness::new(&tone());
        assert!(l.is_silent(0.1, 0.8));
        assert!(!l.is_silent(1.1, 1.5));
        let w = l.wave(3);
        assert!(w[0] < 0.1 && w[1] == 1.0 && w[2] < 0.1, "{w:?}");
        assert_eq!(Loudness::new(&[]).wave(4), vec![0.0; 4]);
    }
}
