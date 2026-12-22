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
                piece.times.push((data.t0, data.t1, data.t_dtw));
                piece.p += token.token_probability();
            }
            words.extend(pieces.into_iter().filter_map(|p| p.into_word(line)));
        }
        Ok(Transcript { words, lines })
    }
}

#[derive(Default)]
struct Piece {
    bytes: Vec<u8>,
    /// 토큰마다 (시작, 끝, DTW 지점), 단위 10ms
    times: Vec<(i64, i64, i64)>,
    p: f32,
}

impl Piece {
    fn into_word(self, line: usize) -> Option<Word> {
        let text = String::from_utf8_lossy(&self.bytes).trim().to_string();
        if !text.chars().any(char::is_alphanumeric) {
            return None;
        }
        let first = self.times.first()?;
        let last = self.times.last()?;
        let start = first.0 as f64 / 100.0;
        let end = (last.1 as f64 / 100.0).max(start + 0.05);
        if std::env::var_os("MEARICUT_PROBE").is_some() { println!("TOK {text} {:.2} {:?}", self.p / self.times.len() as f32, self.times); }
        Some(Word { text, start, end, p: self.p / self.times.len() as f32, line })
    }
}
