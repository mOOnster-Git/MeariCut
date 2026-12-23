//! 앱 위·아래: 로고, 공지, 안내 문구, 링크를 홈페이지(moonster_mearicut 모듈의 '앱 위·아래 꾸미기')에서 받아 온다.
//!
//! 코드는 받지 않는다. 글자, PNG 그림, 정해 둔 주소의 링크만 받고, 홈페이지가 뚫려도 괜찮게 여기서 다시 검사한다.
//! 후원 계좌와 QR 은 앱에 고정하고 단추를 켜고 끄는 값만 받는다

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::license::{agent, SITE};

/// 앱이 여는 주소. 이 주소와 그 아래 주소만 된다
const HOST: &str = "moonster.kr";
const FILE: &str = "screen.json";
const MAX_LINKS: usize = 3;
const MAX_TEXT: usize = 80;
const MAX_LINK_TEXT: usize = 12;
const MAX_URL: usize = 500;
/// 그림 하나의 글자 수 (480x80 PNG 는 가장 커도 약 200KB)
const MAX_IMAGE: usize = 300_000;
const MAX_REPLY: u64 = 1_000_000;

/// 비어 있는 것은 화면이 기본 모습으로 보여 준다
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Screen {
    /// 위 로고 (data:image/png)
    pub logo: String,
    /// 아래 로고
    pub maker: String,
    pub notice: Link,
    pub foot: String,
    pub links: Vec<Link>,
    pub support: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Link {
    pub text: String,
    pub url: String,
}

impl Default for Screen {
    fn default() -> Self {
        Self { logo: String::new(), maker: String::new(), notice: Link::default(), foot: String::new(), links: Vec::new(), support: true }
    }
}

#[derive(Deserialize)]
struct Reply {
    ok: bool,
    #[serde(flatten)]
    screen: Screen,
}

impl Screen {
    /// 마지막으로 받은 내용. 없으면 기본 모습
    pub fn load(dir: &Path) -> Self {
        fs::read_to_string(file(dir)).ok().and_then(|text| serde_json::from_str::<Screen>(&text).ok()).map(Screen::checked).unwrap_or_default()
    }

    /// 새로 받아 보관한다. 못 받으면 None 이고 보관한 것은 그대로 둔다
    pub fn fetch(dir: &Path) -> Option<Self> {
        Self::fetch_from(SITE, dir)
    }

    fn fetch_from(site: &str, dir: &Path) -> Option<Self> {
        let url = format!("{}/index.php?module=moonster_mearicut&act=dispMoonster_mearicutAppScreen", site.trim_end_matches('/'));
        let mut response = agent(Some(Duration::from_secs(10))).get(url).call().ok()?;
        let reply: Reply = response.body_mut().with_config().limit(MAX_REPLY).read_json().ok()?;
        if !reply.ok {
            return None;
        }
        let screen = reply.screen.checked();
        if let Ok(text) = serde_json::to_string(&screen) {
            let _ = fs::create_dir_all(dir);
            let _ = fs::write(file(dir), text);
        }
        Some(screen)
    }

    /// 믿을 수 있는 것만 남긴다
    fn checked(self) -> Self {
        let notice = Link { text: line(&self.notice.text, MAX_TEXT), url: self.notice.url };
        Self {
            logo: image(self.logo),
            maker: image(self.maker),
            notice: Link { url: if allowed(&notice.url) { notice.url } else { String::new() }, ..notice },
            foot: line(&self.foot, MAX_TEXT),
            links: self
                .links
                .into_iter()
                .map(|link| Link { text: line(&link.text, MAX_LINK_TEXT), url: link.url })
                .filter(|link| !link.text.is_empty() && allowed(&link.url))
                .take(MAX_LINKS)
                .collect(),
            support: self.support,
        }
    }
}

/// 브라우저로 열어도 되는 주소인지. 'https://moonster.kr@남의사이트' 같은 눈속임은 주소 이름의 글자에서 걸린다
pub fn allowed(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    url.len() <= MAX_URL
        && url.bytes().all(|b| b.is_ascii_graphic() && !b"\"<>\\^`|".contains(&b))
        && host.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.')
        && (host == HOST || host.strip_suffix(HOST).is_some_and(|sub| sub.len() > 1 && sub.ends_with('.')))
}

fn file(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

/// 한 줄 글자. 글자 방향을 뒤집는 것 같은 보이지 않는 글자는 뺀다
fn line(text: &str, max: usize) -> String {
    let hidden = |c: char| c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}');
    text.chars().filter(|c| !hidden(*c)).collect::<String>().trim().chars().take(max).collect()
}

fn image(data: String) -> String {
    let good = data.len() <= MAX_IMAGE
        && data.strip_prefix("data:image/png;base64,").is_some_and(|b| !b.is_empty() && b.bytes().all(|c| c.is_ascii_alphanumeric() || b"+/=".contains(&c)));
    if good { data } else { String::new() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// 한 번 답하고 닫는 홈페이지
    fn site(status: &'static str, body: String) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let (mut request, mut buffer) = (Vec::new(), [0; 4096]);
            while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut buffer) {
                    Ok(n) if n > 0 => request.extend_from_slice(&buffer[..n]),
                    _ => break,
                }
            }
            let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        });
        address
    }

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mearicut-screen-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn opens_only_our_addresses() {
        for good in ["https://moonster.kr", "https://moonster.kr/", "https://works.moonster.kr/notice?a=1#b", "https://a.b.moonster.kr/%EA%B0%80"] {
            assert!(allowed(good), "{good}");
        }
        for bad in [
            "",
            "http://moonster.kr/",
            "https://evil.com/moonster.kr",
            "https://evilmoonster.kr/",
            "https://.moonster.kr/",
            "https://moonster.kr.evil.com/",
            "https://moonster.kr@evil.com/",
            "https://evil.com\\@moonster.kr/",
            "https://evil.com?.moonster.kr",
            "https://moonster.kr:8443/",
            "https://moonster.kr/ a",
            "https://moonster.kr/\"&calc",
            "HTTPS://moonster.kr/",
            "javascript:alert(1)",
            "file:///C:/Windows/System32/calc.exe",
            "mearicut://launch",
        ] {
            assert!(!allowed(bad), "{bad}");
        }
        assert!(!allowed(&format!("https://moonster.kr/{}", "a".repeat(MAX_URL))));
    }

    #[test]
    fn keeps_last_received_when_offline_or_broken() {
        let dir = dir("offline");
        assert_eq!(Screen::load(&dir), Screen::default());
        let body = r#"{"ok":true,"logo":"data:image/png;base64,AAAA","maker":"","notice":{"text":"새 기능","url":"https://works.moonster.kr/n"},"foot":"안내","links":[{"text":"사용법","url":"https://moonster.kr/h"}],"support":false}"#;
        let got = Screen::fetch_from(&site("200 OK", body.into()), &dir).unwrap();
        assert_eq!((got.notice.text.as_str(), got.foot.as_str(), got.links.len(), got.support), ("새 기능", "안내", 1, false));
        assert_eq!(got.logo, "data:image/png;base64,AAAA");
        for (status, body) in [
            ("200 OK", "<html>없는 페이지</html>".to_string()),
            ("404 Not Found", "{}".to_string()),
            ("200 OK", r#"{"ok":false}"#.to_string()),
            ("200 OK", r#"{"ok":true,"links":"x"}"#.to_string()),
            ("200 OK", format!(r#"{{"ok":true,"foot":"{}"}}"#, "a".repeat(MAX_REPLY as usize))),
        ] {
            assert!(Screen::fetch_from(&site(status, body), &dir).is_none());
        }
        assert!(Screen::fetch_from("http://127.0.0.1:1", &dir).is_none());
        assert_eq!(Screen::load(&dir), got);
    }

    #[test]
    fn drops_what_it_cannot_trust() {
        let long = "가".repeat(200);
        let link = |text: &str, url: &str| Link { text: text.into(), url: url.into() };
        let screen = Screen {
            logo: "data:image/svg+xml;base64,AAAA".into(),
            maker: "https://evil.com/a.png".into(),
            notice: link(&format!("\u{202e}{long}"), "https://evil.com/"),
            foot: " 두\n줄 ".into(),
            links: vec![link("나쁨", "https://evil.com/"), link("", "https://moonster.kr/"), link("1", "https://moonster.kr/"), link("2", "https://moonster.kr/"), link("3", "https://moonster.kr/"), link("4", "https://moonster.kr/")],
            support: true,
        }
        .checked();
        assert_eq!((screen.logo.as_str(), screen.maker.as_str(), screen.notice.url.as_str()), ("", "", ""));
        assert_eq!(screen.notice.text, "가".repeat(MAX_TEXT));
        assert_eq!(screen.foot, "두줄");
        assert_eq!(screen.links.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["1", "2", "3"]);
        // 보관한 파일을 고쳐도 다시 검사한다
        let dir = dir("edited");
        fs::create_dir_all(&dir).unwrap();
        fs::write(file(&dir), r#"{"links":[{"text":"x","url":"https://evil.com/"}]}"#).unwrap();
        assert_eq!(Screen::load(&dir), Screen::default());
    }
}
