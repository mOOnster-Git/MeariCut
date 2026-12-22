//! 명령줄 확인용: analyze <ffmpeg> <모델 폴더> <영상> <저장할 파일> <찾을 말...>

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use mearicut_engine::media::{Ffmpeg, Mode, Range};
use mearicut_engine::{model, sound, speech::Speech, triggers};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [ffmpeg, models, video, out, wanted @ ..] = args.as_slice() else {
        return Err("사용법: analyze <ffmpeg> <모델 폴더> <영상> <저장할 파일> <찾을 말...>".into());
    };
    let go = AtomicBool::new(false);
    let ff = Ffmpeg::new(PathBuf::from(ffmpeg), std::env::temp_dir().join("mearicut-analyze"));
    let clock = Instant::now();
    let model = model::download(Path::new(models), &go, |_, _| {})?;
    println!("모델 준비 {:.1}초", clock.elapsed().as_secs_f32());

    let clock = Instant::now();
    let video = Path::new(video);
    let info = ff.probe(video)?;
    let audio = ff.audio(video, &go)?;
    let transcript = Speech::load(&model)?.transcribe(&audio, wanted, &go, |_| {})?;
    println!("영상 {:.1}초, 인식 {:.1}초", info.duration, clock.elapsed().as_secs_f32());
    let loudness = sound::Loudness::new(&audio);
    let (silent, words): (Vec<_>, Vec<_>) = transcript.words.into_iter().partition(|w| loudness.is_silent(w.start, w.end));
    for w in &silent {
        println!("  조용한 곳이라 버림: {:.2} ~ {:.2} {}", w.start, w.end, w.text);
    }
    for w in &words {
        println!("  {:6.2} ~ {:6.2}  {:.2}  {}", w.start, w.end, w.p, w.text);
    }
    let mut hits = triggers::find(&words, wanted);
    sound::fit(&mut hits, &words, &loudness, info.duration);
    for h in &hits {
        println!("HIT {:.2} {:.2} {} {}", h.start, h.end, if h.sure { "sure" } else { "maybe" }, h.trigger);
    }
    let cuts: Vec<Range> = hits.iter().filter(|h| h.sure).map(|h| Range { start: h.start, end: h.end }).collect();
    ff.export(video, Path::new(out), &cuts, Mode::Exact, 1.0, &go, |_| {})?;
    println!("저장 {out}");
    Ok(())
}
