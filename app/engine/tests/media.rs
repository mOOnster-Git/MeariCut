//! 실제 ffmpeg 로 확인. MEARICUT_FFMPEG 가 없으면 PATH 의 ffmpeg 를 쓴다

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;

use mearicut_engine::media::{Ffmpeg, Mode, Range};
use mearicut_engine::Error;

fn exe() -> PathBuf {
    std::env::var_os("MEARICUT_FFMPEG").map_or("ffmpeg".into(), PathBuf::from)
}

fn folder(name: &str) -> PathBuf {
    // 한글과 띄어쓰기, 따옴표가 든 폴더에서도 되어야 함
    let dir = std::env::temp_dir().join(format!("메아리컷 it's {name} {}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// 12초 영상. 소리는 3~4초와 7~8초에만 난다
fn sample(dir: &Path, name: &str, extra: &[&str]) -> PathBuf {
    let path = dir.join(name);
    let status = Command::new(exe())
        .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc2=s=320x240:r=30:d=12", "-f", "lavfi", "-i"])
        .arg("aevalsrc=0.5*sin(2*PI*440*t)*(between(t\\,3\\,4)+between(t\\,7\\,8)):d=12:s=48000")
        .args(["-c:v", "libx264", "-g", "30", "-pix_fmt", "yuv420p", "-c:a", "aac"])
        .args(extra)
        .arg(&path)
        .status()
        .unwrap();
    assert!(status.success());
    path
}

fn loud(audio: &[f32]) -> f32 {
    audio.iter().fold(0.0, |m, s| m.max(s.abs()))
}

const CUTS: [Range; 2] = [Range { start: 2.9, end: 4.1 }, Range { start: 6.9, end: 8.1 }];

#[test]
fn cuts_exactly_and_fast() {
    let dir = folder("cut");
    let ff = Ffmpeg::new(exe(), dir.join("temp"));
    let video = sample(&dir, "가을 발표회.mp4", &[]);
    let go = AtomicBool::new(false);
    let info = ff.probe(&video).unwrap();
    assert!((info.duration - 12.0).abs() < 0.1 && info.has_audio);
    assert!(loud(&ff.audio(&video, &go).unwrap()) > 0.4);

    let out = dir.join("정확.mp4");
    let mut seen = 0;
    assert_eq!(ff.export(&video, &out, &CUTS, Mode::Exact, 1.0, &go, |p| seen = p).unwrap(), Mode::Exact);
    assert_eq!(seen, 100);
    let info = ff.probe(&out).unwrap();
    assert!((info.duration - 9.6).abs() < 0.1, "{info:?}");
    assert!(loud(&ff.audio(&out, &go).unwrap()) < 0.01, "잘라낸 소리가 남음");

    let out = dir.join("빠름.mp4");
    assert_eq!(ff.export(&video, &out, &CUTS, Mode::Fast, 1.0, &go, |_| {}).unwrap(), Mode::Fast);
    let info = ff.probe(&out).unwrap();
    // 다음 장면 시작점까지 최대 1초씩 더 잘릴 수 있음
    assert!((7.6..=9.8).contains(&info.duration), "{info:?}");
    assert!(loud(&ff.audio(&out, &go).unwrap()) < 0.01, "잘라낸 소리가 남음");
    assert_eq!(std::fs::read_dir(&dir).unwrap().filter(|f| f.as_ref().unwrap().file_name().to_string_lossy().contains("저장중")).count(), 0);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn volume_no_audio_many_cuts_and_preview() {
    let dir = folder("etc");
    let ff = Ffmpeg::new(exe(), dir.join("temp"));
    let go = AtomicBool::new(false);
    let video = sample(&dir, "소리.mkv", &[]);
    let out = dir.join("작게.mp4");
    ff.export(&video, &out, &[], Mode::Exact, 0.5, &go, |_| {}).unwrap();
    let peak = loud(&ff.audio(&out, &go).unwrap());
    let original = loud(&ff.audio(&video, &go).unwrap());
    assert!((0.45..0.55).contains(&(peak / original)), "{peak} / {original}");

    let cuts: Vec<Range> = (0..39).map(|i| Range { start: 0.2 + i as f64 * 0.3, end: 0.3 + i as f64 * 0.3 }).collect();
    let many = dir.join("많이.mp4");
    ff.export(&video, &many, &cuts, Mode::Exact, 1.0, &go, |_| {}).unwrap();
    let duration = ff.probe(&many).unwrap().duration;
    assert!((duration - 8.1).abs() < 0.15, "{duration}");

    let silent = sample(&dir, "무음.mp4", &["-an"]);
    assert!(!ff.probe(&silent).unwrap().has_audio);
    for mode in [Mode::Exact, Mode::Fast] {
        ff.export(&silent, &out, &CUTS, mode, 1.0, &go, |_| {}).unwrap();
    }
    assert!(ff.preview(&video, &go, |_| {}).unwrap().is_file());
    assert!(ff.frame(&video, 1.2).unwrap().is_file());
    assert!(ff.frame(&dir.join("없음.mp4"), 0.0).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn refuses_and_cancels_cleanly() {
    let dir = folder("bad");
    let ff = Ffmpeg::new(exe(), dir.join("temp"));
    let go = AtomicBool::new(false);
    std::fs::write(dir.join("글.mp4"), "영상 아님").unwrap();
    assert!(ff.probe(&dir.join("글.mp4")).is_err());
    assert!(ff.probe(&dir.join("없음.mp4")).is_err());
    let video = sample(&dir, "a.mp4", &[]);
    let out = dir.join("out.mp4");
    assert!(ff.export(&video, &video, &CUTS, Mode::Exact, 1.0, &go, |_| {}).is_err(), "원본 덮어쓰기");
    assert!(ff.export(&video, &out, &[Range { start: 0.0, end: 20.0 }], Mode::Exact, 1.0, &go, |_| {}).is_err());
    let stop = AtomicBool::new(true);
    assert!(matches!(ff.export(&video, &out, &CUTS, Mode::Exact, 1.0, &stop, |_| {}), Err(Error::Cancelled)));
    assert!(!out.exists());
    std::fs::remove_dir_all(dir).unwrap();
}
