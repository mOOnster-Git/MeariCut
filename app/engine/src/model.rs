//! 음성 인식 모델 내려받기 (처음 한 번)

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use sha2::{Digest, Sha256};

use crate::{check_cancel, fail, Error, Result};

pub const FILE: &str = "ggml-small-q5_1.bin";
const SHA256: &str = "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb";
/// 앞에서부터 차례로 시도
const SOURCES: [&str; 2] = [
    "https://github.com/mOOnster-Git/moonster-mearicut-releases/releases/download/mearicut2/ggml-small-q5_1.bin",
    "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small-q5_1.bin",
];

/// 내려받아 확인까지 끝난 모델. 없으면 None
pub fn installed(dir: &Path) -> Option<PathBuf> {
    let path = dir.join(FILE);
    path.is_file().then_some(path)
}

/// 끊기면 다음에 이어 받는다. progress 는 (받은 바이트, 전체 바이트)
pub fn download(dir: &Path, cancel: &AtomicBool, progress: impl FnMut(u64, u64)) -> Result<PathBuf> {
    download_from(&SOURCES, SHA256, dir, cancel, progress)
}

fn download_from(sources: &[&str], sha256: &str, dir: &Path, cancel: &AtomicBool, mut progress: impl FnMut(u64, u64)) -> Result<PathBuf> {
    if let Some(path) = installed(dir) {
        return Ok(path);
    }
    fs::create_dir_all(dir).map_err(disk)?;
    let part = dir.join(format!("{FILE}.part"));
    let mut last = Error::Message("음성 엔진을 받지 못했어요.".into());
    for url in sources {
        match fetch(url, &part, cancel, &mut progress) {
            Ok(()) => {
                if hash(&part)? == sha256 {
                    let path = dir.join(FILE);
                    fs::rename(&part, &path).map_err(disk)?;
                    return Ok(path);
                }
                // 깨진 파일에 이어 받지 않도록 지움
                let _ = fs::remove_file(&part);
                last = Error::Message("받은 음성 엔진이 깨져 있어요. 다시 받아 주세요.".into());
            }
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(e) => last = e,
        }
    }
    Err(last)
}

fn fetch(url: &str, part: &Path, cancel: &AtomicBool, progress: &mut impl FnMut(u64, u64)) -> Result<()> {
    let have = fs::metadata(part).map(|m| m.len()).unwrap_or(0);
    let agent = crate::license::agent(None);
    let mut request = agent.get(url);
    if have > 0 {
        request = request.header("Range", format!("bytes={have}-"));
    }
    let response = request.call().map_err(|_| offline())?;
    let status = response.status().as_u16();
    // 416: 이미 끝까지 받아 둔 경우 → 해시로 확인
    if status == 416 && have > 0 {
        return Ok(());
    }
    if status != 200 && status != 206 {
        return fail(format!("음성 엔진을 받지 못했어요. 잠시 뒤 다시 시도해 주세요. ({status})"));
    }
    let resumed = status == 206;
    let mut done = if resumed { have } else { 0 };
    let body = response.into_body();
    let total = done + body.content_length().unwrap_or(0);
    let mut file = OpenOptions::new().create(true).write(true).append(resumed).truncate(!resumed).open(part).map_err(disk)?;
    let mut reader = body.into_reader();
    let mut buffer = vec![0u8; 256 * 1024];
    loop {
        check_cancel(cancel)?;
        let n = reader.read(&mut buffer).map_err(|_| offline())?;
        if n == 0 {
            break;
        }
        file.write_all(&buffer[..n]).map_err(disk)?;
        done += n as u64;
        progress(done, total.max(done));
    }
    file.flush().map_err(disk)?;
    if done < total {
        return Err(offline());
    }
    Ok(())
}

fn hash(path: &Path) -> Result<String> {
    let mut file = File::open(path).map_err(disk)?;
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher).map_err(disk)?;
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn offline() -> Error {
    Error::Message("내려받다가 연결이 끊겼어요. 인터넷을 확인하고 다시 받으면 이어서 받아요.".into())
}

fn disk(e: std::io::Error) -> Error {
    Error::Message(format!("파일을 저장하지 못했어요. PC에 남은 용량을 확인해 주세요. ({e})"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    /// Range 를 지원하는 작은 서버. cut 번째 바이트에서 첫 응답을 끊는다
    fn server(data: Vec<u8>, cut: usize) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/m", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for (n, stream) in listener.incoming().enumerate() {
                let mut stream = stream.unwrap();
                let mut from = 0;
                for line in BufReader::new(stream.try_clone().unwrap()).lines() {
                    let line = line.unwrap().to_lowercase();
                    if let Some(r) = line.strip_prefix("range: bytes=") {
                        from = r.trim_end_matches('-').parse().unwrap();
                    }
                    if line.is_empty() {
                        break;
                    }
                }
                let body = &data[from..];
                let status = if from > 0 { "206 Partial Content" } else { "200 OK" };
                write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
                let end = if n == 0 { cut.min(body.len()) } else { body.len() };
                let _ = stream.write_all(&body[..end]);
            }
        });
        url
    }

    #[test]
    fn resumes_and_verifies() {
        let data: Vec<u8> = (0..700_000u32).map(|i| (i * 7 % 251) as u8).collect();
        let sha: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
        let dir = std::env::temp_dir().join(format!("mearicut-model-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let url = server(data.clone(), 300_000);
        let go = AtomicBool::new(false);
        assert!(download_from(&[&url], &sha, &dir, &go, |_, _| {}).is_err());
        assert!(installed(&dir).is_none());
        let mut first = 0;
        let path = download_from(&[&url], &sha, &dir, &go, |d, _| if first == 0 { first = d }).unwrap();
        assert!(first > 100_000, "이어 받아야 함: {first}");
        assert_eq!(fs::read(path).unwrap(), data);
        fs::remove_dir_all(&dir).unwrap();
        // 내용이 다르면 설치하지 않음
        assert!(download_from(&[&url], "00", &dir, &go, |_, _| {}).is_err());
        assert!(installed(&dir).is_none());
        fs::remove_dir_all(&dir).unwrap();
    }
}
