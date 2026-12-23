//! ffmpeg 로 소리 꺼내기, 미리보기 만들기, 잘라서 저장하기

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{check_cancel, fail, Error, Result};

/// 이보다 짧게 남는 조각은 버린다 (초)
const MIN_PIECE: f64 = 0.1;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Range {
    pub start: f64,
    pub end: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// 화질 그대로 복사. 자른 지점이 가까운 장면 시작점으로 옮겨진다
    Fast,
    /// 다시 만들어 자른 지점이 딱 맞는다
    Exact,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Info {
    pub duration: f64,
    pub has_audio: bool,
}

/// 잘라낼 곳을 뺀 나머지
pub fn keeps(cuts: &[Range], duration: f64) -> Vec<Range> {
    let mut cuts: Vec<Range> = cuts.iter().copied().filter(|c| c.end > c.start).collect();
    cuts.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut out = Vec::new();
    let mut at = 0.0;
    for cut in cuts {
        if cut.start - at >= MIN_PIECE {
            out.push(Range { start: at, end: cut.start.min(duration) });
        }
        at = f64::max(at, cut.end);
    }
    if duration - at >= MIN_PIECE {
        out.push(Range { start: at, end: duration });
    }
    out
}

pub struct Ffmpeg {
    exe: PathBuf,
    /// 작업용 폴더 (미리보기, 자를 목록)
    temp: PathBuf,
}

impl Ffmpeg {
    pub fn new(exe: PathBuf, temp: PathBuf) -> Self {
        Self { exe, temp }
    }

    fn command(&self) -> Command {
        let mut command = Command::new(&self.exe);
        command.arg("-hide_banner").arg("-nostdin").stdin(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: 까만 창 숨김
        }
        command
    }

    pub fn probe(&self, video: &Path) -> Result<Info> {
        if !video.is_file() {
            return fail("영상 파일을 찾지 못했어요. 옮기거나 지웠는지 확인해 주세요.");
        }
        let output = self.command().arg("-i").arg(video).output().map_err(broken)?;
        let text = String::from_utf8_lossy(&output.stderr);
        let is_video = text.lines().any(|l| l.contains("Stream #") && l.contains("Video:") && !l.contains("attached pic"));
        let has_audio = text.lines().any(|l| l.contains("Stream #") && l.contains("Audio:"));
        let duration = text
            .lines()
            .find_map(|l| l.trim().strip_prefix("Duration: "))
            .and_then(|l| clock(l.split(',').next()?));
        match duration {
            Some(duration) if is_video && duration > 0.0 => Ok(Info { duration, has_audio }),
            _ => fail("열 수 없는 영상이에요. mp4, mov, avi, mkv 영상을 골라 주세요."),
        }
    }

    /// 음성 인식용 16kHz 모노 소리
    pub fn audio(&self, video: &Path, cancel: &AtomicBool) -> Result<Vec<f32>> {
        let mut child = self
            .command()
            .args(["-loglevel", "error", "-i"])
            .arg(video)
            // 소리가 늦게 시작하는 영상도 화면 시각과 맞도록 앞을 채움
            .args(["-map", "0:a:0", "-af", "aresample=async=1:first_pts=0", "-ac", "1", "-ar", "16000", "-f", "f32le", "pipe:1"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(broken)?;
        let errors = drain(child.stderr.take());
        let mut out = child.stdout.take().expect("stdout 을 열어 둠");
        let mut bytes = Vec::new();
        let mut buffer = vec![0u8; 1 << 16];
        loop {
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Error::Cancelled);
            }
            match out.read(&mut buffer).map_err(broken)? {
                0 => break,
                n => bytes.extend_from_slice(&buffer[..n]),
            }
        }
        let status = child.wait().map_err(broken)?;
        if !status.success() && bytes.is_empty() {
            return fail(format!("영상에서 소리를 꺼내지 못했어요. ({})", last_line(errors)));
        }
        Ok(bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect())
    }

    /// 화면에서 바로 재생되지 않는 영상(avi, 일부 mkv·mov)의 가벼운 미리보기
    pub fn preview(&self, video: &Path, cancel: &AtomicBool, progress: impl FnMut(i32)) -> Result<PathBuf> {
        let info = self.probe(video)?;
        let out = self.temp.join("preview.mp4");
        std::fs::create_dir_all(&self.temp).map_err(broken)?;
        let mut command = self.command();
        command.arg("-y").arg("-i").arg(video).args([
            "-map", "0:v:0", "-map", "0:a:0?", "-vf", "scale=-2:'min(480,ih)',format=yuv420p", "-c:v", "libx264", "-preset", "ultrafast", "-crf", "28", "-g", "30",
            "-c:a", "aac", "-b:a", "96k", "-ac", "2", "-movflags", "+faststart",
        ]);
        command.arg(&out);
        self.run(command, info.duration, cancel, progress)?;
        Ok(out)
    }

    /// at 초 근처의 한 장면 (jpg)
    pub fn frame(&self, video: &Path, at: f64) -> Result<PathBuf> {
        let out = self.temp.join("frame.jpg");
        std::fs::create_dir_all(&self.temp).map_err(broken)?;
        let _ = std::fs::remove_file(&out);
        let mut command = self.command();
        command.args(["-loglevel", "error", "-y", "-ss", &format!("{at:.3}"), "-i"]).arg(video);
        command.args(["-map", "0:v:0", "-frames:v", "1", "-vf", "scale=-2:'min(720,ih)'", "-q:v", "3"]).arg(&out);
        let done = command.output().map_err(broken)?;
        if done.status.success() && out.is_file() {
            Ok(out)
        } else {
            fail("영상의 장면을 꺼내지 못했어요.")
        }
    }

    /// 자를 곳을 빼고 저장한다. 실제로 쓴 방식을 돌려준다 (복사할 수 없는 영상은 다시 만들기로 바뀜)
    #[allow(clippy::too_many_arguments)]
    pub fn export(&self, video: &Path, out: &Path, cuts: &[Range], mode: Mode, volume: f64, cancel: &AtomicBool, mut progress: impl FnMut(i32)) -> Result<Mode> {
        let info = self.probe(video)?;
        let keep = keeps(cuts, info.duration);
        if keep.is_empty() {
            return fail("남는 영상이 없어요. 남길 곳을 하나 이상 두어 주세요.");
        }
        if same_file(video, out) {
            return fail("원본과 같은 파일로는 저장할 수 없어요. 파일 이름을 바꿔 주세요.");
        }
        std::fs::create_dir_all(&self.temp).map_err(broken)?;
        // 끝까지 만든 뒤에만 이름을 바꿔, 중간에 멈춰도 깨진 파일이 남지 않게
        let part = out.with_file_name(format!("{}.저장중.mp4", out.file_stem().unwrap_or_default().to_string_lossy()));
        let result = (|| {
            if mode == Mode::Fast {
                match self.copy(video, &part, &keep, &info, volume, cancel, &mut progress) {
                    Ok(()) => return Ok(Mode::Fast),
                    Err(Error::Cancelled) => return Err(Error::Cancelled),
                    Err(_) => {}
                }
            }
            self.encode(video, &part, &keep, &info, volume, cancel, &mut progress)?;
            Ok(Mode::Exact)
        })();
        match result {
            Ok(mode) => {
                std::fs::rename(&part, out).map_err(|e| Error::Message(format!("저장하지 못했어요. 같은 이름의 영상이 열려 있으면 닫아 주세요. ({e})")))?;
                Ok(mode)
            }
            Err(e) => {
                let _ = std::fs::remove_file(&part);
                Err(e)
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn copy(&self, video: &Path, out: &Path, keep: &[Range], info: &Info, volume: f64, cancel: &AtomicBool, progress: &mut impl FnMut(i32)) -> Result<()> {
        let keep = snap(keep, &self.keyframes(video, cancel)?);
        if keep.is_empty() {
            return fail("복사할 조각이 없음");
        }
        let list = self.temp.join("cut.txt");
        let path = video.to_string_lossy().replace('\\', "/").replace('\'', r"'\''");
        let mut file = std::fs::File::create(&list).map_err(broken)?;
        for r in &keep {
            writeln!(file, "file '{path}'\ninpoint {:.6}\noutpoint {:.6}", r.start, r.end).map_err(broken)?;
        }
        drop(file);
        let mut command = self.command();
        command.args(["-y", "-f", "concat", "-safe", "0", "-i"]).arg(&list).args(["-map", "0:v:0", "-map", "0:a:0?", "-c:v", "copy"]);
        if info.has_audio {
            // 소리는 다시 만들어 조각 사이에서 화면과 어긋나지 않게
            command.args(["-af", &format!("aresample=async=1:first_pts=0,{}", loudness(volume)), "-c:a", "aac", "-b:a", "192k"]);
        }
        command.args(["-movflags", "+faststart"]).arg(out);
        self.run(command, length(&keep), cancel, progress)
    }

    #[allow(clippy::too_many_arguments)]
    fn encode(&self, video: &Path, out: &Path, keep: &[Range], info: &Info, volume: f64, cancel: &AtomicBool, progress: &mut impl FnMut(i32)) -> Result<()> {
        let script = self.temp.join("filter.txt");
        std::fs::write(&script, filter(keep, info.has_audio, volume)).map_err(broken)?;
        let mut last = Error::Message("저장하지 못했어요.".into());
        for encoder in self.encoders() {
            let mut command = self.command();
            command.arg("-y").arg("-i").arg(video).arg(self.script_option()).arg(&script).args(["-map", "[v]", "-fps_mode", "vfr", "-c:v", encoder]).args(quality(encoder));
            if info.has_audio {
                command.args(["-map", "[a]", "-c:a", "aac", "-b:a", "192k"]);
            }
            command.args(["-movflags", "+faststart"]).arg(out);
            match self.run(command, length(keep), cancel, &mut *progress) {
                Ok(()) => return Ok(()),
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    /// 그래픽카드 인코더를 아주 짧게 시험해 되는 것부터, 마지막은 CPU
    fn encoders(&self) -> Vec<&'static str> {
        let works = |encoder: &&str| {
            self.command()
                .args(["-loglevel", "quiet", "-f", "lavfi", "-i", "color=c=black:s=640x360:d=0.1", "-c:v", encoder])
                .args(quality(encoder))
                .args(["-f", "null", "-"])
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        };
        let mut list: Vec<&'static str> = ["h264_nvenc", "h264_qsv", "h264_amf"].into_iter().filter(|e| works(e)).take(1).collect();
        list.push("libx264");
        list
    }

    /// 필터를 파일로 넘기는 옵션 이름이 ffmpeg 7.1 부터 바뀜
    fn script_option(&self) -> &'static str {
        let new = self.command().arg("-version").output().ok().and_then(|o| {
            let text = String::from_utf8_lossy(&o.stdout).to_string();
            let mut numbers = text.strip_prefix("ffmpeg version ")?.trim_start_matches('n').split(|c: char| !c.is_ascii_digit()).map(|n| n.parse::<u32>().ok());
            Some((numbers.next()??, numbers.next()??) >= (7, 1))
        });
        // 날짜로 된 버전 등 읽지 못하면 최신으로 봄
        if new.unwrap_or(true) { "-/filter_complex" } else { "-filter_complex_script" }
    }

    /// 장면 시작점(키프레임) 시각
    fn keyframes(&self, video: &Path, cancel: &AtomicBool) -> Result<Vec<f64>> {
        let mut child = self
            .command()
            .args(["-skip_frame", "nokey", "-i"])
            .arg(video)
            .args(["-map", "0:v:0", "-fps_mode", "passthrough", "-vf", "showinfo", "-f", "null", "-"])
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(broken)?;
        let mut out = Vec::new();
        for line in BufReader::new(child.stderr.take().expect("stderr 를 열어 둠")).split(b'\n') {
            let line = line.map_err(broken)?;
            let line = String::from_utf8_lossy(&line);
            if line.contains("Parsed_showinfo") {
                out.extend(line.split("pts_time:").nth(1).and_then(|t| t.split_whitespace().next()?.parse::<f64>().ok()));
            }
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill();
                break;
            }
        }
        let _ = child.wait();
        check_cancel(cancel)?;
        Ok(out)
    }

    /// 진행률을 받으며 실행. length 는 만들어질 영상 길이
    fn run(&self, mut command: Command, length: f64, cancel: &AtomicBool, mut progress: impl FnMut(i32)) -> Result<()> {
        command.args(["-loglevel", "error", "-progress", "pipe:1", "-nostats"]);
        let mut child = command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(broken)?;
        let errors = drain(child.stderr.take());
        let finished = Arc::new(AtomicBool::new(false));
        let out = child.stdout.take().expect("stdout 을 열어 둠");
        let (send, receive) = std::sync::mpsc::channel();
        let done = finished.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(std::result::Result::ok) {
                if let Some(us) = line.strip_prefix("out_time_us=").and_then(|v| v.parse::<f64>().ok()) {
                    let _ = send.send(us / 1_000_000.0);
                }
            }
            done.store(true, Ordering::Relaxed);
        });
        // 줄이 오지 않는 동안에도 '그만두기'에 바로 반응
        while !finished.load(Ordering::Relaxed) {
            if cancel.load(Ordering::Relaxed) {
                stop(&mut child);
                return Err(Error::Cancelled);
            }
            if let Ok(time) = receive.recv_timeout(Duration::from_millis(150)) {
                progress(((time / length.max(0.1)) * 100.0).clamp(0.0, 99.0) as i32);
            }
        }
        if child.wait().map_err(broken)?.success() {
            progress(100);
            Ok(())
        } else {
            fail(format!("저장하지 못했어요. ({})", last_line(errors)))
        }
    }
}

/// 남길 조각의 시작을 키프레임에 맞춘다. 1초 안에 다음 키프레임이 있으면 그쪽으로(잘라낸 말이 다시 들리지 않게), 없으면 앞쪽으로
fn snap(keep: &[Range], keyframes: &[f64]) -> Vec<Range> {
    let mut out: Vec<Range> = Vec::new();
    for r in keep {
        let next = keyframes.iter().copied().find(|k| *k >= r.start - 0.02);
        let previous = keyframes.iter().copied().rev().find(|k| *k <= r.start + 0.02);
        let start = match (next, previous) {
            (Some(n), _) if n - r.start <= 1.0 && r.end - n >= MIN_PIECE => n,
            (_, Some(p)) => p,
            (Some(n), None) if r.end - n >= MIN_PIECE => n,
            _ => continue,
        };
        // 앞으로 당겨져 바로 전 조각과 겹치면 하나로 잇는다
        match out.last_mut() {
            Some(last) if start <= last.end => last.end = r.end,
            _ => out.push(Range { start, end: r.end }),
        }
    }
    out
}

/// 정확하게 자르는 필터. 화면은 한 번 훑으며 고르고, 소리는 조각마다 이어 붙인다 (이음매 잡음은 짧은 페이드로 없앰)
fn filter(keep: &[Range], has_audio: bool, volume: f64) -> String {
    let inside: Vec<String> = keep.iter().map(|r| format!("gte(t,{:.4})*lt(t,{:.4})", r.start, r.end)).collect();
    // 조각 앞에서 빠진 시간만큼 당긴다. 프레임 간격이 일정하지 않은 휴대폰 영상도 그대로 유지됨
    let mut shift = Vec::new();
    let mut at = 0.0;
    for r in keep {
        if r.start > at {
            shift.push(format!("gte(T,{:.4})*{:.4}", r.start, r.start - at));
        }
        at = r.end;
    }
    let shift = if shift.is_empty() { "0".to_string() } else { shift.join("+") };
    let mut out = format!("[0:v:0]select='{}',setpts='(T-({shift}))/TB',scale=trunc(iw/2)*2:trunc(ih/2)*2,format=yuv420p[v]", inside.join("+"));
    if has_audio {
        let n = keep.len();
        out += &format!(";\n[0:a:0]aresample=async=1:first_pts=0,{},asplit={n}", loudness(volume));
        (0..n).for_each(|i| out += &format!("[s{i}]"));
        for (i, r) in keep.iter().enumerate() {
            let length = r.end - r.start;
            let fade = 0.02_f64.min(length / 4.0);
            out += &format!(
                ";\n[s{i}]atrim={:.4}:{:.4},asetpts=PTS-STARTPTS,afade=t=in:d={fade:.4},afade=t=out:st={:.4}:d={fade:.4},apad=whole_dur={length:.4}[a{i}]",
                r.start,
                r.end,
                length - fade
            );
        }
        out += ";\n";
        (0..n).for_each(|i| out += &format!("[a{i}]"));
        out += &format!("concat=n={n}:v=0:a=1[a]");
    }
    out
}

/// 소리 크기. 키울 때는 찢어지지 않게 가장 큰 곳을 눌러 준다
fn loudness(volume: f64) -> String {
    if volume > 1.0 {
        format!("volume={volume:.3},alimiter=limit=0.95:level=disabled")
    } else {
        format!("volume={volume:.3}")
    }
}

fn quality(encoder: &str) -> &'static [&'static str] {
    match encoder {
        "h264_nvenc" => &["-preset", "p4", "-rc", "vbr", "-cq", "21", "-b:v", "0"],
        "h264_qsv" => &["-preset", "faster", "-global_quality", "21"],
        "h264_amf" => &["-quality", "balanced", "-rc", "cqp", "-qp_i", "20", "-qp_p", "22"],
        _ => &["-preset", "veryfast", "-crf", "20"],
    }
}

fn length(ranges: &[Range]) -> f64 {
    ranges.iter().map(|r| r.end - r.start).sum()
}

fn stop(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// 오류 글을 따로 읽어 두어 파이프가 막히지 않게
fn drain(stderr: Option<ChildStderr>) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut stderr) = stderr {
            let _ = stderr.read_to_end(&mut bytes);
        }
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

fn last_line(errors: std::thread::JoinHandle<String>) -> String {
    let text = errors.join().unwrap_or_default();
    text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("원인 모름").trim().to_string()
}

/// 00:03:24.50 → 204.5
fn clock(text: &str) -> Option<f64> {
    text.trim().split(':').try_fold(0.0, |sum, part| Some(sum * 60.0 + part.parse::<f64>().ok()?))
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn broken(e: std::io::Error) -> Error {
    Error::Message(format!("영상을 처리하지 못했어요. 프로그램을 다시 설치해 주세요. ({e})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(start: f64, end: f64) -> Range {
        Range { start, end }
    }

    #[test]
    fn keeps_what_is_not_cut() {
        assert_eq!(keeps(&[], 10.0), [r(0.0, 10.0)]);
        assert_eq!(keeps(&[r(5.0, 6.0), r(0.0, 1.0), r(5.5, 7.0)], 10.0), [r(1.0, 5.0), r(7.0, 10.0)]);
        assert_eq!(keeps(&[r(0.0, 99.0)], 10.0), []);
        assert_eq!(keeps(&[r(1.0, 2.0), r(2.05, 9.98)], 10.0), [r(0.0, 1.0)]);
    }

    #[test]
    fn snaps_to_keyframes() {
        let k = [0.0, 2.0, 4.0, 10.0];
        assert_eq!(snap(&[r(0.0, 1.0), r(1.5, 3.0), r(5.0, 12.0)], &k), [r(0.0, 1.0), r(2.0, 3.0), r(4.0, 12.0)]);
        assert_eq!(snap(&[r(0.0, 4.5), r(5.0, 9.0)], &k), [r(0.0, 9.0)]);
    }

    #[test]
    fn reads_clock() {
        assert_eq!(clock("00:03:24.50"), Some(204.5));
        assert_eq!(clock("N/A"), None);
    }
}
