// 설치된 프로그램에서 까만 콘솔창이 뜨지 않게
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mearicut_engine::license::{Access, License};
use mearicut_engine::media::Ffmpeg;
use mearicut_engine::screen::Screen;
use mearicut_engine::sound::Loudness;
use mearicut_engine::speech::Speech;
use mearicut_engine::triggers::Word;
use tauri::{AppHandle, Emitter, Manager, UserAttentionType};
use tauri_plugin_deep_link::DeepLinkExt;

pub struct App {
    license: License,
    access: Mutex<Access>,
    screen: Mutex<Screen>,
    ffmpeg: Ffmpeg,
    models: std::path::PathBuf,
    speech: Mutex<Option<Arc<Speech>>>,
    /// 지금 열린 영상의 인식 결과. 찾을 말을 바꾸면 다시 듣지 않고 여기서 찾는다
    heard: Mutex<Option<Heard>>,
    /// 하고 있는 일의 멈춤 표시
    job: Mutex<Arc<AtomicBool>>,
}

struct Heard {
    words: Vec<Word>,
    loudness: Loudness,
    duration: f64,
}

impl App {
    /// 앞의 일을 멈추고 새 일을 시작한다
    fn start_job(&self) -> Arc<AtomicBool> {
        let flag = Arc::new(AtomicBool::new(false));
        std::mem::replace(&mut *self.job.lock().unwrap(), flag.clone()).store(true, Ordering::Relaxed);
        flag
    }

    fn stop_job(&self) {
        self.job.lock().unwrap().store(true, Ordering::Relaxed);
    }

    /// 화면을 거치지 않고 명령만 불러도 회원 확인이 필요하게
    fn ensure_open(&self) -> Result<(), String> {
        match &*self.access.lock().unwrap() {
            Access::Open { .. } => Ok(()),
            Access::Locked { message } => Err(message.clone()),
            Access::Checking => Err("회원 확인 중이에요. 잠시 뒤 다시 눌러 주세요.".into()),
        }
    }
}

fn set_access(app: &AppHandle, access: Access) {
    *app.state::<App>().access.lock().unwrap() = access.clone();
    let _ = app.emit("access", access);
}

fn focus(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// 다른 일을 하는 동안 끝난 것을 작업 표시줄에서 알린다
fn call_attention(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        if !window.is_focused().unwrap_or(true) {
            let _ = window.request_user_attention(Some(UserAttentionType::Informational));
        }
    }
}

/// 홈페이지의 실행 버튼(mearicut://)으로 불렸을 때
fn launched(app: &AppHandle, ticket: String) {
    let app = app.clone();
    std::thread::spawn(move || {
        let access = app.state::<App>().license.launch(&ticket);
        set_access(&app, access);
    });
}

fn ticket_in(urls: &[tauri::Url]) -> Option<String> {
    urls.iter().find_map(|url| License::ticket(url.as_str()))
}

fn main() {
    tauri::Builder::default()
        // 이미 켜져 있으면 새 창을 띄우지 않고 앞으로 (실행 링크는 deep-link 로 전달됨)
        .plugin(tauri_plugin_single_instance::init(|app, _, _| focus(app)))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let data = app.path().app_local_data_dir()?;
            let cache = app.path().app_cache_dir()?;
            let exe = std::env::current_exe()?.with_file_name(if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" });
            app.manage(App {
                license: License::new(&data, &app.package_info().version.to_string()),
                access: Mutex::new(Access::Checking),
                screen: Mutex::new(Screen::load(&data)),
                ffmpeg: Ffmpeg::new(exe, cache.join("work")),
                models: data.join("models"),
                speech: Mutex::new(None),
                heard: Mutex::new(None),
                job: Mutex::new(Arc::new(AtomicBool::new(false))),
            });

            #[cfg(all(debug_assertions, not(target_os = "macos")))]
            let _ = app.deep_link().register_all();
            let handle = app.handle().clone();
            app.deep_link().on_open_url(move |event| {
                focus(&handle);
                if let Some(ticket) = ticket_in(&event.urls()) {
                    launched(&handle, ticket);
                }
            });
            let handle = app.handle().clone();
            match app.deep_link().get_current()?.and_then(|urls| ticket_in(&urls)) {
                Some(ticket) => launched(&handle, ticket),
                None => {
                    let handle = handle.clone();
                    std::thread::spawn(move || {
                        let access = handle.state::<App>().license.check();
                        set_access(&handle, access);
                    });
                }
            }
            // 위·아래를 새로 받는다. 못 받으면 마지막으로 받은 것을 그대로 보여 준다
            let screen_handle = handle.clone();
            std::thread::spawn(move || {
                if let Some(screen) = Screen::fetch(&data) {
                    *screen_handle.state::<App>().screen.lock().unwrap() = screen.clone();
                    let _ = screen_handle.emit("screen", screen);
                }
            });
            // 켜 둔 동안 1시간마다 다시 확인
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_secs(3600));
                let state = handle.state::<App>();
                if state.ensure_open().is_ok() {
                    set_access(&handle, state.license.recheck());
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::version,
            commands::access,
            commands::open_home,
            commands::screen,
            commands::open_link,
            commands::engine_ready,
            commands::engine_download,
            commands::pick_video,
            commands::pick_folder,
            commands::open_video,
            commands::video_frame,
            commands::analyze,
            commands::find,
            commands::make_preview,
            commands::default_output,
            commands::export,
            commands::cancel,
            commands::reveal,
            commands::update_check,
            commands::update_install,
        ])
        .build(tauri::generate_context!())
        .expect("메아리컷을 시작하지 못했습니다")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                // ffmpeg 가 혼자 남지 않게 멈출 시간을 준다
                if let Some(state) = app.try_state::<App>() {
                    state.stop_job();
                    std::thread::sleep(Duration::from_millis(400));
                }
            }
        });
}
