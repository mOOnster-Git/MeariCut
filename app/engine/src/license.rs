//! 회원 확인: 홈페이지(moonster_mearicut 모듈)의 1회용 표나 PC 키로 사용 허가를 받는다.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// 앱이 믿는 홈페이지. 실행 링크에 적힌 주소는 쓰지 않는다 (남의 사이트가 앱을 속이지 못하게)
pub const SITE: &str = match option_env!("MEARICUT_SITE") {
    Some(site) => site,
    None => "https://moonster.kr",
};
const FILE: &str = "pass.json";

/// 화면이 보여 줄 상태
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum Access {
    Checking,
    Open { name: String, expire: String, offline: bool },
    Locked { message: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Pass {
    key: String,
    name: String,
    expire: String,
    /// 인터넷 없이, 또는 PC 아이콘으로 열 수 있는 마지막 시각 (초)
    until: u64,
    /// 마지막으로 켠 시각. PC 시계를 뒤로 돌려 기간을 늘리지 못하게 비교한다
    seen: u64,
}

#[derive(Deserialize)]
struct Reply {
    ok: bool,
    #[serde(default)]
    message: String,
    #[serde(default)]
    key: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    expire: String,
    #[serde(default)]
    pass_seconds: u64,
    #[serde(default)]
    direct_open: bool,
}

pub struct License {
    site: String,
    file: PathBuf,
    machine: String,
    pc_name: String,
    version: String,
}

const FROM_HOME: &str = "홈페이지에 로그인하고 '메아리컷 실행'을 누르면 열려요.";
const NO_INTERNET: &str = "인터넷이 안 돼서 회원 확인을 못 했어요. 연결을 확인하고 홈페이지에서 다시 실행해 주세요.";

impl License {
    pub fn new(dir: &Path, version: &str) -> Self {
        Self::with(SITE, dir, &machine_id(), version)
    }

    fn with(site: &str, dir: &Path, machine: &str, version: &str) -> Self {
        Self {
            site: site.trim_end_matches('/').to_string(),
            file: dir.join(FILE),
            machine: digest(&["mearicut-pc", machine]),
            pc_name: std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| "PC".into()),
            version: version.to_string(),
        }
    }

    /// 회원이 실행 버튼을 누르는 페이지
    pub fn home(&self) -> String {
        format!("{}/mearicut", self.site)
    }

    /// 실행 링크에서 1회용 표를 꺼낸다
    pub fn ticket(url: &str) -> Option<String> {
        let ticket = url.strip_prefix("mearicut://launch")?.trim_start_matches('/').strip_prefix("?ticket=")?;
        (ticket.len() == 48 && ticket.bytes().all(|b| b.is_ascii_hexdigit())).then(|| ticket.to_string())
    }

    /// 홈페이지의 실행 버튼으로 열렸을 때
    pub fn launch(&self, ticket: &str) -> Access {
        match self.ask("Redeem", None, &[("ticket", ticket), ("pc_name", &self.pc_name)]) {
            Some(reply) if reply.ok => {
                let now = now();
                let pass = Pass { key: reply.key, name: reply.name, expire: reply.expire, until: now + reply.pass_seconds, seen: now };
                self.save(&pass);
                open(&pass, false)
            }
            Some(reply) => {
                // 회원이 막혔으면 예전 허가도 쓰지 못하게. 표만 늦은 경우는 아직 남은 허가로 연다
                match self.check() {
                    access @ Access::Open { .. } => access,
                    _ => Access::Locked { message: reply.message },
                }
            }
            None => self.offline(NO_INTERNET),
        }
    }

    /// PC 아이콘으로 열렸을 때: 남은 허가가 있어야 하고, 인터넷이 되면 지금도 쓸 수 있는지 확인한다
    pub fn check(&self) -> Access {
        let Some(mut pass) = self.load() else { return locked(FROM_HOME) };
        let now = now();
        match self.ask("Check", Some(&pass.key), &[]) {
            Some(reply) if reply.ok => {
                pass.name = reply.name;
                pass.expire = reply.expire;
                if reply.direct_open {
                    pass.until = now + reply.pass_seconds;
                }
                pass.seen = now;
                self.save(&pass);
                if now < pass.until { open(&pass, false) } else { locked(FROM_HOME) }
            }
            Some(reply) => {
                let _ = fs::remove_file(&self.file);
                Access::Locked { message: reply.message }
            }
            None => self.offline(FROM_HOME),
        }
    }

    /// 앱을 켜 둔 동안의 확인. 거절되면 잠그고, 이미 열려 있으면 시간이 지나도 인터넷이 되는 한 계속 쓴다
    pub fn recheck(&self) -> Access {
        let Some(mut pass) = self.load() else { return locked(FROM_HOME) };
        match self.ask("Check", Some(&pass.key), &[]) {
            Some(reply) if reply.ok => {
                pass.seen = now();
                self.save(&pass);
                open(&pass, false)
            }
            Some(reply) => {
                let _ = fs::remove_file(&self.file);
                Access::Locked { message: reply.message }
            }
            None => self.offline(NO_INTERNET),
        }
    }

    fn offline(&self, message: &str) -> Access {
        let Some(mut pass) = self.load() else { return locked(message) };
        let now = now();
        // 시계 차이 10분까지는 봐준다
        if now >= pass.until || now + 600 < pass.seen {
            return locked(message);
        }
        pass.seen = pass.seen.max(now);
        self.save(&pass);
        open(&pass, true)
    }

    /// None 이면 서버 답을 못 받음 (인터넷·서버 문제)
    fn ask(&self, act: &str, key: Option<&str>, extra: &[(&str, &str)]) -> Option<Reply> {
        let act = format!("procMoonster_mearicutApp{act}");
        let mut form = vec![("module", "moonster_mearicut"), ("act", act.as_str()), ("machine", self.machine.as_str()), ("version", self.version.as_str())];
        form.extend_from_slice(extra);
        let agent = agent(Some(Duration::from_secs(10)));
        let mut request = agent.post(format!("{}/index.php", self.site));
        if let Some(key) = key {
            request = request.header("X-Mearicut-Key", key);
        }
        request.send_form(form).ok()?.body_mut().read_json().ok()
    }

    fn save(&self, pass: &Pass) {
        if let Ok(body) = serde_json::to_string(pass) {
            if let Some(dir) = self.file.parent() {
                let _ = fs::create_dir_all(dir);
            }
            let _ = fs::write(&self.file, format!("{}\n{body}", self.seal(&body)));
        }
    }

    /// 파일을 고치거나 다른 PC 에서 가져온 허가는 버린다
    fn load(&self) -> Option<Pass> {
        let text = fs::read_to_string(&self.file).ok()?;
        let (seal, body) = text.split_once('\n')?;
        (seal == self.seal(body)).then(|| serde_json::from_str(body).ok()).flatten()
    }

    fn seal(&self, body: &str) -> String {
        digest(&["mearicut-pass-2", &self.machine, body, "mearicut-pass-2"])
    }
}

/// 홈페이지와 내려받기가 함께 쓰는 연결. Windows 의 인증서 저장소를 그대로 믿는다
pub(crate) fn agent(timeout: Option<Duration>) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(timeout)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .http_status_as_error(false)
        .user_agent("MeariCut")
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .new_agent()
}

fn open(pass: &Pass, offline: bool) -> Access {
    Access::Open { name: pass.name.clone(), expire: pass.expire.clone(), offline }
}

fn locked(message: &str) -> Access {
    Access::Locked { message: message.to_string() }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn digest(parts: &[&str]) -> String {
    Sha256::digest(parts.join("|")).iter().map(|b| format!("{b:02x}")).collect()
}

/// PC 를 구분하는 값. 서버에는 해시만 보낸다
#[cfg(windows)]
fn machine_id() -> String {
    winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags("SOFTWARE\\Microsoft\\Cryptography", winreg::enums::KEY_READ | winreg::enums::KEY_WOW64_64KEY)
        .and_then(|k| k.get_value::<String, _>("MachineGuid"))
        .unwrap_or_else(|_| std::env::var("COMPUTERNAME").unwrap_or_default())
}

#[cfg(not(windows))]
fn machine_id() -> String {
    fs::read_to_string("/etc/machine-id").unwrap_or_default().trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    struct Fake {
        license: License,
        reply: Arc<Mutex<Option<String>>>,
    }

    /// reply 가 None 이면 연결을 바로 끊는 가짜 홈페이지
    fn fake(name: &str) -> Fake {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let site = format!("http://{}", listener.local_addr().unwrap());
        let reply = Arc::new(Mutex::new(None::<String>));
        let shared = reply.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                // 요청을 끝까지 읽지 않고 닫으면 Windows 는 답까지 버린다
                let (mut request, mut buffer) = (Vec::new(), [0; 4096]);
                while !complete(&request) {
                    match stream.read(&mut buffer) {
                        Ok(n) if n > 0 => request.extend_from_slice(&buffer[..n]),
                        _ => break,
                    }
                }
                if let Some(body) = shared.lock().unwrap().clone() {
                    let status = if body.contains("true") { "200 OK" } else { "403 Forbidden" };
                    let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                }
            }
        });
        let dir = std::env::temp_dir().join(format!("mearicut-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Fake { license: License::with(&site, &dir, "pc", "2.0.0"), reply }
    }

    fn complete(request: &[u8]) -> bool {
        let text = String::from_utf8_lossy(request).to_lowercase();
        let Some((head, body)) = text.split_once("\r\n\r\n") else { return false };
        let length = head.split("content-length:").nth(1).and_then(|v| v.lines().next()?.trim().parse().ok()).unwrap_or(0);
        body.len() >= length
    }

    impl Fake {
        fn says(&self, body: &str) -> &License {
            *self.reply.lock().unwrap() = Some(body.to_string());
            &self.license
        }
        fn down(&self) -> &License {
            *self.reply.lock().unwrap() = None;
            &self.license
        }
    }

    const OK: &str = r#"{"ok":true,"key":"k","name":"김하늘","expire":"","pass_seconds":3600,"direct_open":false}"#;
    const NO: &str = r#"{"ok":false,"error":"blocked","message":"막힘"}"#;

    fn is_open(a: &Access) -> bool {
        matches!(a, Access::Open { .. })
    }

    #[test]
    fn reads_only_valid_links() {
        let t = "a1".repeat(24);
        assert_eq!(License::ticket(&format!("mearicut://launch?ticket={t}")), Some(t.clone()));
        assert_eq!(License::ticket(&format!("mearicut://launch/?ticket={t}")), Some(t.clone()));
        assert_eq!(License::ticket("mearicut://launch?ticket=../../x"), None);
        assert_eq!(License::ticket(&format!("mearicut://other?ticket={t}")), None);
    }

    #[test]
    fn first_run_needs_homepage_then_offline_works() {
        let f = fake("offline");
        assert!(!is_open(&f.down().check()));
        assert!(!is_open(&f.down().launch("t")));
        assert!(is_open(&f.says(OK).launch("t")));
        assert_eq!(f.down().check(), Access::Open { name: "김하늘".into(), expire: "".into(), offline: true });
    }

    #[test]
    fn block_applies_at_once_and_forgets_pass() {
        let f = fake("block");
        f.says(OK).launch("t");
        assert_eq!(f.says(NO).check(), Access::Locked { message: "막힘".into() });
        assert!(!is_open(&f.down().check()));
    }

    #[test]
    fn icon_needs_pass_unless_direct_open() {
        let f = fake("direct");
        f.says(&OK.replace("3600", "0")).launch("t");
        assert!(!is_open(&f.says(OK).check()), "시간이 지나면 홈페이지에서");
        assert!(is_open(&f.says(OK).recheck()), "켜 둔 앱은 계속");
        assert!(is_open(&f.says(&OK.replace("false", "true")).check()));
        assert!(is_open(&f.down().check()));
    }

    #[test]
    fn edited_copied_or_rewound_pass_is_refused() {
        let f = fake("edit");
        f.says(OK).launch("t");
        let l = f.down();
        let text = fs::read_to_string(&l.file).unwrap();
        fs::write(&l.file, text.replace("김하늘", "아무개")).unwrap();
        assert!(!is_open(&l.check()));
        fs::write(&l.file, &text).unwrap();
        assert!(is_open(&l.check()));
        let other = License::with(&l.site, l.file.parent().unwrap(), "other-pc", "2.0.0");
        assert!(!is_open(&other.check()));
        let mut pass = l.load().unwrap();
        pass.seen = now() + 7200;
        l.save(&pass);
        assert!(!is_open(&l.check()), "시계를 뒤로 돌림");
    }

    #[test]
    fn late_ticket_keeps_valid_pass() {
        let f = fake("late");
        f.says(OK).launch("t");
        assert!(!is_open(&f.says(NO).launch("t")));
    }
}
