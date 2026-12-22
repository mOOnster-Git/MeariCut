//! 회원 확인: 홈페이지(moonster_mearicut 모듈)의 1회용 표나 PC 키로 사용 허가를 받는다.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use p256::ecdsa::signature::Verifier;
use p256::ecdsa::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// 앱이 믿는 홈페이지. 실행 링크에 적힌 주소는 쓰지 않는다 (남의 사이트가 앱을 속이지 못하게)
pub const SITE: &str = match option_env!("MEARICUT_SITE") {
    Some(site) => site,
    None => "https://works.moonster.kr",
};
/// 그 홈페이지의 서명 공개키 (16진수). site.pub 이 비어 있으면 앱은 열리지 않는다
const PUBLIC_KEY: &str = match option_env!("MEARICUT_PUBLIC_KEY") {
    Some(key) => key,
    None => include_str!("../site.pub"),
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

/// PC 에 남기는 것. pass 는 홈페이지가 준 글자 그대로 두고, 읽을 때마다 서명을 확인한다
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Saved {
    key: String,
    pass: String,
    sign: String,
    /// 마지막으로 켠 시각. PC 시계를 뒤로 돌려 기간을 늘리지 못하게 비교한다
    seen: u64,
}

/// 홈페이지가 서명한 사용 허가. 시각은 모두 홈페이지 시계(초)
#[derive(Debug, Clone, Deserialize)]
struct Pass {
    /// 앱이 물을 때마다 새로 정하는 값. 예전 답을 다시 쓰지 못하게 한다
    nonce: String,
    machine: String,
    name: String,
    expire: String,
    issued: u64,
    /// 인터넷 없이, 또는 PC 아이콘으로 열 수 있는 마지막 시각
    until: u64,
}

#[derive(Deserialize)]
struct Reply {
    ok: bool,
    #[serde(default)]
    message: String,
    #[serde(default)]
    key: String,
    #[serde(default)]
    pass: String,
    #[serde(default)]
    sign: String,
}

/// 홈페이지에 물어본 결과
enum Answer {
    Allowed(Pass),
    Refused { message: String },
    /// 서명이 없거나 틀림
    Forged,
    /// 답을 못 받음 (인터넷·서버 문제)
    Nothing,
}

pub struct License {
    site: String,
    public_key: Option<VerifyingKey>,
    file: PathBuf,
    machine: String,
    pc_name: String,
    version: String,
}

const FROM_HOME: &str = "홈페이지에 로그인하고 '메아리컷 실행'을 누르면 열려요.";
const NO_INTERNET: &str = "인터넷이 안 돼서 회원 확인을 못 했어요. 연결을 확인하고 홈페이지에서 다시 실행해 주세요.";
const FORGED: &str = "홈페이지의 답이 맞는지 확인하지 못했어요. 홈페이지에서 메아리컷을 새로 내려받아 설치해 주세요.";

impl License {
    pub fn new(dir: &Path, version: &str) -> Self {
        Self::with(SITE, PUBLIC_KEY, dir, &machine_id(), version)
    }

    fn with(site: &str, public_key: &str, dir: &Path, machine: &str, version: &str) -> Self {
        Self {
            site: site.trim_end_matches('/').to_string(),
            public_key: unhex(public_key.trim()).and_then(|k| VerifyingKey::from_sec1_bytes(&k).ok()),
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
            Answer::Allowed(pass) => open(&pass, false),
            // 회원이 막혔으면 예전 허가도 쓰지 못하게. 표만 늦은 경우는 아직 남은 허가로 연다
            Answer::Refused { message } => match self.check() {
                access @ Access::Open { .. } => access,
                _ => Access::Locked { message },
            },
            Answer::Forged => locked(FORGED),
            Answer::Nothing => self.offline(NO_INTERNET),
        }
    }

    /// PC 아이콘으로 열렸을 때: 남은 허가가 있어야 하고, 인터넷이 되면 지금도 쓸 수 있는지 확인한다
    pub fn check(&self) -> Access {
        let Some((saved, _)) = self.load() else { return locked(FROM_HOME) };
        match self.ask("Check", Some(&saved.key), &[]) {
            // 홈페이지 시계끼리 비교하므로 PC 시계가 틀려도 된다
            Answer::Allowed(pass) if pass.issued < pass.until => open(&pass, false),
            Answer::Allowed(_) => locked(FROM_HOME),
            Answer::Refused { message } => Access::Locked { message },
            Answer::Forged => locked(FORGED),
            Answer::Nothing => self.offline(FROM_HOME),
        }
    }

    /// 앱을 켜 둔 동안의 확인. 거절되면 잠그고, 이미 열려 있으면 시간이 지나도 인터넷이 되는 한 계속 쓴다
    pub fn recheck(&self) -> Access {
        let Some((saved, _)) = self.load() else { return locked(FROM_HOME) };
        match self.ask("Check", Some(&saved.key), &[]) {
            Answer::Allowed(pass) => open(&pass, false),
            Answer::Refused { message } => Access::Locked { message },
            Answer::Forged => locked(FORGED),
            Answer::Nothing => self.offline(NO_INTERNET),
        }
    }

    fn offline(&self, message: &str) -> Access {
        let Some((mut saved, pass)) = self.load() else { return locked(message) };
        let now = now();
        // 시계 차이 10분까지는 봐준다
        if now >= pass.until || now + 600 < saved.seen.max(pass.issued) {
            return locked(message);
        }
        saved.seen = saved.seen.max(now);
        self.save(&saved);
        open(&pass, true)
    }

    /// 물어보고, 허락이면 보관하고, 거절이면 보관한 것을 지운다
    fn ask(&self, act: &str, key: Option<&str>, extra: &[(&str, &str)]) -> Answer {
        let act = format!("procMoonster_mearicutApp{act}");
        let mut random = [0u8; 16];
        if getrandom::fill(&mut random).is_err() {
            return Answer::Nothing;
        }
        let nonce = hex(&random);
        let mut form = vec![
            ("module", "moonster_mearicut"),
            ("act", act.as_str()),
            ("machine", self.machine.as_str()),
            ("version", self.version.as_str()),
            ("nonce", nonce.as_str()),
        ];
        form.extend_from_slice(extra);
        let agent = agent(Some(Duration::from_secs(10)));
        let mut request = agent.post(format!("{}/index.php", self.site));
        if let Some(key) = key {
            request = request.header("X-Mearicut-Key", key);
        }
        let reply: Option<Reply> = request.send_form(form).ok().and_then(|mut r| r.body_mut().read_json().ok());
        let Some(reply) = reply else { return Answer::Nothing };
        if !reply.ok {
            if key.is_some() {
                let _ = fs::remove_file(&self.file);
            }
            return Answer::Refused { message: reply.message };
        }
        match self.verify(&reply.pass, &reply.sign) {
            Some(pass) if pass.nonce == nonce => {
                let key = key.map_or(reply.key, str::to_string);
                self.save(&Saved { key, pass: reply.pass, sign: reply.sign, seen: now() });
                Answer::Allowed(pass)
            }
            _ => Answer::Forged,
        }
    }

    /// 홈페이지가 이 PC 에 준 허가인지
    fn verify(&self, pass: &str, sign: &str) -> Option<Pass> {
        let sign = Signature::from_der(&unhex(sign)?).ok()?;
        self.public_key.as_ref()?.verify(pass.as_bytes(), &sign).ok()?;
        serde_json::from_str::<Pass>(pass).ok().filter(|p| p.machine == self.machine)
    }

    fn save(&self, saved: &Saved) {
        if let Ok(text) = serde_json::to_string(saved) {
            if let Some(dir) = self.file.parent() {
                let _ = fs::create_dir_all(dir);
            }
            let _ = fs::write(&self.file, text);
        }
    }

    fn load(&self) -> Option<(Saved, Pass)> {
        let saved: Saved = serde_json::from_str(&fs::read_to_string(&self.file).ok()?).ok()?;
        let pass = self.verify(&saved.pass, &saved.sign)?;
        Some((saved, pass))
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
    hex(&Sha256::digest(parts.join("|")))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.is_empty() || text.len() % 2 != 0 || !text.is_ascii() {
        return None;
    }
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok()).collect()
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
    use p256::ecdsa::signature::Signer;
    use p256::ecdsa::SigningKey;
    use serde_json::{json, Value};
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    /// 물음(form)을 받아 답을 만든다. None 이면 연결을 끊는다
    type Say = Arc<Mutex<Box<dyn Fn(&str) -> Option<Value> + Send>>>;

    struct Fake {
        license: License,
        say: Say,
    }

    fn key(n: u8) -> SigningKey {
        SigningKey::from_slice(&[n; 32]).unwrap()
    }

    fn public(key: &SigningKey) -> String {
        hex(key.verifying_key().to_encoded_point(false).as_bytes())
    }

    fn signed(key: &SigningKey, pass: Value) -> Value {
        let pass = pass.to_string();
        let sign: Signature = key.sign(pass.as_bytes());
        json!({"ok": true, "key": "k", "pass": pass, "sign": hex(sign.to_der().as_bytes())})
    }

    fn field(form: &str, name: &str) -> String {
        form.split('&').find_map(|p| p.strip_prefix(&format!("{name}="))).unwrap_or_default().to_string()
    }

    /// 지금부터 seconds 초 쓸 수 있는 허가
    fn pass(form: &str, seconds: i64) -> Value {
        json!({"nonce": field(form, "nonce"), "machine": field(form, "machine"), "name": "김하늘", "expire": "", "issued": now(), "until": now() as i64 + seconds})
    }

    fn fake(name: &str) -> Fake {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let site = format!("http://{}", listener.local_addr().unwrap());
        let say: Say = Arc::new(Mutex::new(Box::new(|_| None)));
        let shared = say.clone();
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
                let text = String::from_utf8_lossy(&request).to_string();
                let form = text.split_once("\r\n\r\n").map_or("", |(_, body)| body);
                if let Some(reply) = shared.lock().unwrap()(form) {
                    let status = if reply["ok"] == true { "200 OK" } else { "403 Forbidden" };
                    let body = reply.to_string();
                    let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                }
            }
        });
        let dir = std::env::temp_dir().join(format!("mearicut-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Fake { license: License::with(&site, &public(&key(7)), &dir, "pc", "2.0.0"), say }
    }

    fn complete(request: &[u8]) -> bool {
        let text = String::from_utf8_lossy(request).to_lowercase();
        let Some((head, body)) = text.split_once("\r\n\r\n") else { return false };
        let length = head.split("content-length:").nth(1).and_then(|v| v.lines().next()?.trim().parse().ok()).unwrap_or(0);
        body.len() >= length
    }

    impl Fake {
        fn says(&self, say: impl Fn(&str) -> Option<Value> + Send + 'static) -> &License {
            *self.say.lock().unwrap() = Box::new(say);
            &self.license
        }
        fn allows(&self, seconds: i64) -> &License {
            self.says(move |form| Some(signed(&key(7), pass(form, seconds))))
        }
        fn refuses(&self) -> &License {
            self.says(|_| Some(json!({"ok": false, "error": "blocked", "message": "막힘"})))
        }
        fn down(&self) -> &License {
            self.says(|_| None)
        }
        fn saved(&self) -> Saved {
            serde_json::from_str(&fs::read_to_string(&self.license.file).unwrap()).unwrap()
        }
    }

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
        assert!(is_open(&f.allows(3600).launch("t")));
        assert_eq!(f.down().check(), Access::Open { name: "김하늘".into(), expire: "".into(), offline: true });
    }

    #[test]
    fn block_applies_at_once_and_forgets_pass() {
        let f = fake("block");
        f.allows(3600).launch("t");
        assert_eq!(f.refuses().check(), Access::Locked { message: "막힘".into() });
        assert!(!is_open(&f.down().check()));
    }

    #[test]
    fn ended_pass_needs_homepage() {
        let f = fake("ended");
        assert!(is_open(&f.allows(0).launch("t")), "실행 버튼으로는 늘 열림");
        assert!(!is_open(&f.down().check()), "인터넷 없이는 안 열림");
        assert!(!is_open(&f.allows(0).check()), "아이콘으로는 안 열림");
        assert!(is_open(&f.allows(0).recheck()), "켜 둔 앱은 계속");
        assert!(is_open(&f.allows(3600).check()), "바로 열기가 켜져 있으면 늘어난 허가가 옴");
        assert!(is_open(&f.down().check()));
    }

    #[test]
    fn made_up_or_edited_file_is_refused() {
        let f = fake("edit");
        f.allows(3600).launch("t");
        let l = f.down();
        let good = f.saved();
        let long = good.pass.replace(&field_of(&good.pass, "until"), &(now() + 315_360_000).to_string());
        assert_ne!(long, good.pass);
        let other = signed(&key(8), serde_json::from_str(&long).unwrap());
        for (pass, sign) in [
            (long.clone(), good.sign.clone()),
            (good.pass.replace("김하늘", "아무개"), good.sign.clone()),
            (good.pass.clone(), String::new()),
            (long, other["sign"].as_str().unwrap().to_string()),
        ] {
            l.save(&Saved { pass, sign, ..good.clone() });
            assert!(!is_open(&l.check()));
        }
        // 2.0 이전 형식으로 지어낸 파일
        fs::write(&l.file, "0000\n{\"key\":\"x\",\"name\":\"아무나\",\"expire\":\"\",\"until\":9999999999,\"seen\":1}").unwrap();
        assert!(!is_open(&l.check()));
        l.save(&good);
        assert!(is_open(&l.check()));
    }

    fn field_of(pass: &str, name: &str) -> String {
        serde_json::from_str::<Value>(pass).unwrap()[name].to_string()
    }

    #[test]
    fn pass_of_other_pc_or_key_is_refused() {
        let f = fake("copy");
        f.allows(3600).launch("t");
        let l = f.down();
        let dir = l.file.parent().unwrap();
        assert!(!is_open(&License::with(&l.site, &public(&key(7)), dir, "other-pc", "2.0.0").check()));
        assert!(!is_open(&License::with(&l.site, &public(&key(8)), dir, "pc", "2.0.0").check()));
        assert!(!is_open(&License::with(&l.site, "", dir, "pc", "2.0.0").check()), "공개키 없이 빌드한 앱");
        assert!(is_open(&License::with(&l.site, &public(&key(7)), dir, "pc", "2.0.0").check()));
    }

    #[test]
    fn rewound_clock_is_refused() {
        let f = fake("clock");
        f.allows(3600).launch("t");
        let l = f.down();
        l.save(&Saved { seen: now() + 7200, ..f.saved() });
        assert!(!is_open(&l.check()));
        // seen 을 고쳐도 발급 시각보다 앞으로는 못 감
        f.says(|form| {
            let mut p = pass(form, 90_000);
            p["issued"] = json!(now() + 7200);
            Some(signed(&key(7), p))
        })
        .launch("t");
        l.save(&Saved { seen: 0, ..f.saved() });
        assert!(!is_open(&f.down().check()));
    }

    #[test]
    fn fake_homepage_cannot_open() {
        let f = fake("fake-site");
        let unsigned = |form: &str| Some(json!({"ok": true, "key": "k", "pass": pass(form, 3600).to_string(), "sign": ""}));
        let wrong_key = |form: &str| Some(signed(&key(8), pass(form, 3600)));
        let old_answer = |form: &str| {
            let mut p = pass(form, 3600);
            p["nonce"] = json!("00".repeat(16));
            Some(signed(&key(7), p))
        };
        assert!(!is_open(&f.says(unsigned).launch("t")));
        assert!(!is_open(&f.says(wrong_key).launch("t")));
        assert!(!is_open(&f.says(old_answer).launch("t")));
        assert!(!f.license.file.exists(), "믿지 못할 답은 남기지 않음");
        f.allows(3600).launch("t");
        assert!(!is_open(&f.says(old_answer).check()));
        assert!(!is_open(&f.says(old_answer).recheck()));
    }
}
