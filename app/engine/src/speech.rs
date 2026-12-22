//! whisper.cpp 음성 인식

use std::ffi::c_void;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use whisper_rs::{DtwMode, DtwModelPreset, DtwParameters, FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

use crate::triggers::Word;
use crate::{check_cancel, fail, Error, Result};

pub struct Speech {
    context: WhisperContext,
}

/// 인식 결과: 단어와 문장
pub struct Transcript {
    pub words: Vec<Word>,
    pub lines: Vec<String>,
}

unsafe extern "C" fn should_stop(flag: *mut c_void) -> bool {
    (*(flag as *const AtomicBool)).load(Ordering::Relaxed)
}

impl Speech {
    pub fn load(model: &Path) -> Result<Self> {
        #[cfg(target_arch = "x86_64")]
        if !(std::is_x86_feature_detected!("avx2") && std::is_x86_feature_detected!("fma")) {
            return fail("이 PC의 CPU로는 음성 인식을 쓸 수 없어요. 2013년 이후에 나온 PC가 필요해요.");
        }
        whisper_rs::install_logging_hooks();
        let mut params = WhisperContextParameters::default();
        params.dtw_parameters(DtwParameters {
            mode: DtwMode::ModelPreset { model_preset: DtwModelPreset::Small },
            ..Default::default()
        });
        match WhisperContext::new_with_params(model, params) {
            Ok(context) => Ok(Self { context }),
            Err(e) => fail(format!("음성 엔진을 열지 못했어요. 프로그램을 다시 켜 주세요. ({e})")),
        }
    }

    /// audio 는 16kHz 모노
    pub fn transcribe(&self, audio: &[f32], triggers: &[String], cancel: &AtomicBool, mut progress: impl FnMut(i32) + 'static) -> Result<Transcript> {
        let mut state = self.context.create_state().map_err(|e| Error::Message(format!("음성 인식을 시작하지 못했어요. ({e})")))?;
        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
        params.set_n_threads((cores / 2).clamp(4, 8).min(cores) as i32);
        params.set_language(Some("ko"));
        // 나올 말을 미리 알려 주면 짧은 구호를 덜 놓친다
        params.set_initial_prompt(&format!("유치원 선생님과 아이들의 활동 영상이에요. {}.", triggers.join(". ")));
        params.set_no_context(true);
        params.set_token_timestamps(true);
        params.set_suppress_nst(true);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        params.set_progress_callback_safe(move |p| progress(p));
        // set_abort_callback_safe 는 0.16 에서 포인터 형식이 어긋나 있어 직접 연결한다. cancel 은 full() 이 끝날 때까지 살아 있다
        unsafe {
            params.set_abort_callback(Some(should_stop));
            params.set_abort_callback_user_data(cancel as *const AtomicBool as *mut c_void);
        }
        let done = state.full(params, audio);
        check_cancel(cancel)?;
        if let Err(e) = done {
            return fail(format!("음성 인식을 마치지 못했어요. ({e})"));
        }

        let end_of_text = self.context.token_eot();
        let mut words: Vec<Word> = Vec::new();
        let mut lines = Vec::new();
        for segment in state.as_iter() {
            let line = lines.len();
            lines.push(segment.to_str_lossy().map(|s| s.trim().to_string()).unwrap_or_default());
            // 한글 한 글자가 토큰 여러 개로 나뉘기도 하므로 바이트로 모은 뒤 글자로 바꾼다
            let mut pieces: Vec<Piece> = Vec::new();
            for i in 0..segment.n_tokens() {
                let Some(token) = segment.get_token(i) else { continue };
                if token.token_id() >= end_of_text {
                    continue;
                }
                let Ok(bytes) = token.to_bytes() else { continue };
                let data = token.token_data();
                let begins = bytes.first() == Some(&b' ') || pieces.is_empty();
                if begins {
                    pieces.push(Piece::default());
                }
                let piece = pieces.last_mut().expect("바로 위에서 넣음");
                piece.bytes.extend_from_slice(bytes);
                piece.p.push(token.token_probability());
                // 문장부호는 쉬는 곳까지 늘어나므로 시각에 넣지 않는다
                if !bytes.iter().all(|b| b.is_ascii_punctuation() || *b == b' ') {
                    piece.times.push((data.t0, data.t1, data.t_dtw));
                }
            }
            words.extend(pieces.into_iter().filter_map(|p| p.into_word(line)));
        }
        untangle(&mut words);
        Ok(Transcript { words, lines })
    }
}

#[derive(Default)]
struct Piece {
    bytes: Vec<u8>,
    /// 토큰마다 (시작, 끝, DTW 지점), 단위 10ms
    times: Vec<(i64, i64, i64)>,
    p: Vec<f32>,
}

impl Piece {
    /// whisper 의 시작·끝은 0.5초 넘게 밀리기도 한다. DTW 지점은 토큰이 끝나기 0.1초쯤 전이라 이것을 쓴다
    fn into_word(self, line: usize) -> Option<Word> {
        let text = String::from_utf8_lossy(&self.bytes).trim().to_string();
        if !text.chars().any(char::is_alphanumeric) {
            return None;
        }
        let (first, last) = (self.times.first()?, self.times.last()?);
        let (start, end) = if first.2 >= 0 && last.2 >= first.2 {
            // 첫 토큰이 몇 글자인지는 토큰 수로 어림. 한 글자에 0.2초
            let syllables = text.chars().filter(|c| c.is_alphanumeric()).count().div_ceil(self.times.len());
            (first.2 as f64 / 100.0 - 0.2 * syllables as f64 + 0.1, last.2 as f64 / 100.0 + 0.08)
        } else {
            (first.0 as f64 / 100.0, last.1 as f64 / 100.0)
        };
        let start = start.max(0.0);
        let p = self.p.iter().sum::<f32>() / self.p.len() as f32;
        Some(Word { text, start, end: end.max(start + 0.05), p, line })
    }
}

/// 어림한 시작이 앞 단어와 겹치면 앞 단어 끝으로
fn untangle(words: &mut [Word]) {
    for i in 1..words.len() {
        let before = words[i - 1].end;
        let word = &mut words[i];
        if word.start < before {
            word.start = before.min(word.end - 0.05).max(word.start);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, times: &[(i64, i64, i64)]) -> Word {
        Piece { bytes: text.into(), times: times.to_vec(), p: vec![0.9] }.into_word(0).unwrap()
    }

    /// 실제 인식 결과. 말한 때는 시장에 9.20초부터, 시작 12.83~13.22초
    #[test]
    fn times_follow_dtw() {
        let mut words = vec![word("있어요.", &[(1109, 1178, 1146)]), word("시작.", &[(1330, 1360, 1312)]), word("두", &[(1360, 1381, 1452)])];
        untangle(&mut words);
        assert!((12.8..13.0).contains(&words[1].start), "{words:?}");
        assert!((13.15..13.25).contains(&words[1].end), "{words:?}");
        assert!(words[2].start > 14.2);
        let market = word("시장에", &[(830, 853, 934), (853, 876, 948), (876, 899, 960)]);
        assert!((9.1..9.35).contains(&market.start), "{market:?}");
    }

    #[test]
    fn without_dtw_uses_token_times() {
        let w = word("시작", &[(100, 140, -1)]);
        assert_eq!((w.start, w.end), (1.0, 1.4));
    }

    #[test]
    fn overlapping_start_moves_to_previous_end() {
        let mut words = vec![word("하나", &[(0, 0, 100)]), word("둘", &[(0, 0, 112)])];
        untangle(&mut words);
        assert!(words[1].start >= words[0].end && words[1].end > words[1].start, "{words:?}");
    }
}
