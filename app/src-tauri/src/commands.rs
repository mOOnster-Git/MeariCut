//! 화면에서 부르는 명령. 오류는 사용자에게 그대로 보여 줄 문장으로 돌려준다 (그만두기는 빈 문장)

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use mearicut_engine::license::Access;
use mearicut_engine::media::{Mode, Range};
use mearicut_engine::screen::{self, Screen};
use mearicut_engine::sound::{self, Loudness};
use mearicut_engine::speech::{Speech, Transcript};
use mearicut_engine::{model, triggers, Error};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_updater::UpdaterExt;

use crate::{call_attention, App, Heard};

type Reply<T> = Result<T, String>;

const VIDEO: [&str; 10] = ["mp4", "mov", "m4v", "avi", "mkv", "webm", "wmv", "mts", "m2ts", "3gp"];
/// 화면 파형의 칸 수
const WAVE: usize = 600;

fn say(error: Error) -> String {
    match error {
        Error::Cancelled => String::new(),
        Error::Message(message) => message,
    }
}

#[derive(Clone, Serialize)]
struct Progress {
    job: &'static str,
    stage: &'static str,
    percent: i32,
    text: String,
}

/// 같은 값은 다시 보내지 않는 진행률 알림
fn reporter(app: &AppHandle, job: &'static str) -> impl FnMut(&'static str, i32, String) + 'static {
    let app = app.clone();
    let mut last = ("", -1);
    move |stage, percent, text| {
        if last != (stage, percent) {
            last = (stage, percent);
            let _ = app.emit("progress", Progress { job, stage, percent, text });
        }
    }
}

#[tauri::command]
pub fn version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

#[tauri::command]
pub fn access(state: State<App>) -> Access {
    state.access.lock().unwrap().clone()
}

#[tauri::command]
pub fn open_home(app: AppHandle, state: State<App>) -> Reply<()> {
    app.opener().open_url(state.license.home(), None::<&str>).map_err(|_| "홈페이지를 열지 못했어요. 브라우저에서 직접 열어 주세요.".into())
}

/// 위·아래에 보일 것 (마지막으로 받은 내용). 새로 받으면 screen 이벤트로 다시 알린다
#[tauri::command]
pub fn screen(state: State<App>) -> Screen {
    state.screen.lock().unwrap().clone()
}

#[tauri::command]
pub fn open_link(app: AppHandle, url: String) -> Reply<()> {
    if !screen::allowed(&url) {
        return Err("열 수 없는 주소예요.".into());
    }
    app.opener().open_url(url, None::<&str>).map_err(|_| "페이지를 열지 못했어요. 브라우저에서 직접 열어 주세요.".into())
}

#[tauri::command]
pub fn engine_ready(state: State<App>) -> bool {
    model::installed(&state.models).is_some()
}

#[tauri::command(async)]
pub fn engine_download(app: AppHandle, state: State<App>) -> Reply<()> {
    state.ensure_open()?;
    let mut report = reporter(&app, "engine");
    let flag = state.start_job();
    model::download(&state.models, &flag, |done, total| {
        report("", (done * 100 / total.max(1)) as i32, format!("{}MB 중 {}MB", total / 1_000_000, done / 1_000_000));
    })
    .map_err(say)?;
    call_attention(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn pick_video(app: AppHandle) -> Option<PathBuf> {
    app.dialog().file().set_title("영상 고르기").add_filter("영상", &VIDEO).blocking_pick_file()?.into_path().ok()
}

#[tauri::command(async)]
pub fn pick_folder(app: AppHandle, dir: PathBuf) -> Option<PathBuf> {
    app.dialog().file().set_title("저장할 곳").set_directory(dir).blocking_pick_folder()?.into_path().ok()
}

#[derive(Serialize)]
pub struct Opened {
    duration: f64,
    has_audio: bool,
}

/// 자를 곳을 찾기 전에 맞는 영상인지 볼 수 있게 연다
#[tauri::command(async)]
pub fn open_video(app: AppHandle, state: State<App>, path: PathBuf) -> Reply<Opened> {
    state.ensure_open()?;
    let info = state.ffmpeg.probe(&path).map_err(say)?;
    // 화면이 이 영상만 재생할 수 있게 허락
    app.asset_protocol_scope().allow_file(&path).map_err(|e| e.to_string())?;
    Ok(Opened { duration: info.duration, has_audio: info.has_audio })
}

/// 화면에서 바로 재생되지 않는 영상의 한 장면
#[tauri::command(async)]
pub fn video_frame(app: AppHandle, state: State<App>, path: PathBuf, at: f64) -> Reply<PathBuf> {
    state.ensure_open()?;
    let frame = state.ffmpeg.frame(&path, at).map_err(say)?;
    app.asset_protocol_scope().allow_file(&frame).map_err(|e| e.to_string())?;
    Ok(frame)
}

#[derive(Serialize)]
pub struct Hit {
    #[serde(flatten)]
    hit: triggers::Hit,
    /// 몇 번째 문장에서 나왔는지
    line: usize,
}

fn search(heard: &Heard, wanted: &[String]) -> Vec<Hit> {
    let mut hits = triggers::find(&heard.words, wanted);
    sound::fit(&mut hits, &heard.words, &heard.loudness, heard.duration);
    hits.into_iter().map(|hit| Hit { line: heard.words[hit.first].line, hit }).collect()
}

#[derive(Serialize)]
pub struct Analysis {
    duration: f64,
    has_audio: bool,
    wave: Vec<f32>,
    lines: Vec<String>,
    hits: Vec<Hit>,
}

fn speech(state: &App) -> Reply<Arc<Speech>> {
    let mut slot = state.speech.lock().unwrap();
    if let Some(speech) = &*slot {
        return Ok(speech.clone());
    }
    let path = model::installed(&state.models).ok_or("음성 엔진이 없어요. 프로그램을 다시 켜면 받을 수 있어요.")?;
    let speech = Arc::new(Speech::load(&path).map_err(say)?);
    *slot = Some(speech.clone());
    Ok(speech)
}

#[tauri::command(async)]
pub fn analyze(app: AppHandle, state: State<App>, path: PathBuf, triggers: Vec<String>) -> Reply<Analysis> {
    state.ensure_open()?;
    let flag = state.start_job();
    let info = state.ffmpeg.probe(&path).map_err(say)?;
    let mut report = reporter(&app, "analyze");
    let audio = if info.has_audio { state.ffmpeg.audio(&path, &flag).map_err(say)? } else { Vec::new() };
    report("audio", 5, String::new());
    let loudness = Loudness::new(&audio);
    let heard = if audio.is_empty() {
        Transcript { words: Vec::new(), lines: Vec::new() }
    } else {
        let mut report = reporter(&app, "analyze");
        report("speech", 5, String::new());
        speech(&state)?.transcribe(&audio, &triggers, &flag, move |p| report("speech", 5 + p * 93 / 100, String::new())).map_err(say)?
    };
    report("pick", 99, String::new());
    // 조용한 곳에서 지어낸 말은 버린다
    let words = heard.words.into_iter().filter(|w| !loudness.is_silent(w.start, w.end)).collect();
    let wave = loudness.wave(WAVE);
    let heard = (Heard { words, loudness, duration: info.duration }, heard.lines);
    let hits = search(&heard.0, &triggers);
    if flag.load(Ordering::Relaxed) {
        return Err(String::new());
    }
    *state.heard.lock().unwrap() = Some(heard.0);
    call_attention(&app);
    Ok(Analysis { duration: info.duration, has_audio: info.has_audio, wave, lines: heard.1, hits })
}

#[tauri::command(async)]
pub fn find(state: State<App>, triggers: Vec<String>) -> Vec<Hit> {
    state.heard.lock().unwrap().as_ref().map(|heard| search(heard, &triggers)).unwrap_or_default()
}

#[tauri::command(async)]
pub fn make_preview(app: AppHandle, state: State<App>, path: PathBuf) -> Reply<PathBuf> {
    state.ensure_open()?;
    let preview = state.ffmpeg.preview(&path, &AtomicBool::new(false), |_| {}).map_err(say)?;
    app.asset_protocol_scope().allow_file(&preview).map_err(|e| e.to_string())?;
    Ok(preview)
}

#[derive(Serialize)]
pub struct Output {
    dir: PathBuf,
    name: String,
}

/// 원본 옆에 '이름_편집', 이미 있으면 '이름_편집 2'
#[tauri::command(async)]
pub fn default_output(path: PathBuf) -> Output {
    let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let base = format!("{}_편집", path.file_stem().unwrap_or_default().to_string_lossy());
    let name = std::iter::once(base.clone())
        .chain((2..1000).map(|n| format!("{base} {n}")))
        .find(|name| !dir.join(format!("{name}.mp4")).exists())
        .unwrap_or(base);
    Output { dir, name }
}

#[derive(Serialize)]
pub struct Saved {
    path: PathBuf,
    name: String,
    duration: f64,
    mode: &'static str,
}

#[tauri::command(async)]
#[allow(clippy::too_many_arguments)]
pub fn export(app: AppHandle, state: State<App>, path: PathBuf, dir: PathBuf, name: String, cuts: Vec<Range>, mode: Mode, volume: f64, overwrite: bool) -> Reply<Saved> {
    state.ensure_open()?;
    let name = name.trim().trim_end_matches('.');
    if name.is_empty() || name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) {
        return Err("파일 이름에는 \\ / : * ? \" < > | 를 쓸 수 없어요.".into());
    }
    let out = dir.join(format!("{name}.mp4"));
    if out.exists() && !overwrite {
        return Err("exists".into());
    }
    let flag = state.start_job();
    let mut report = reporter(&app, "export");
    let mode = state.ffmpeg.export(&path, &out, &cuts, mode, volume.clamp(0.0, 2.0), &flag, |p| report("", p, String::new())).map_err(say)?;
    let duration = state.ffmpeg.probe(&out).map_err(say)?.duration;
    call_attention(&app);
    Ok(Saved { name: format!("{name}.mp4"), path: out, duration, mode: if mode == Mode::Fast { "fast" } else { "exact" } })
}

#[tauri::command]
pub fn cancel(state: State<App>) {
    state.stop_job();
}

#[tauri::command]
pub fn reveal(app: AppHandle, path: PathBuf) -> Reply<()> {
    app.opener().reveal_item_in_dir(path).map_err(|_| "폴더를 열지 못했어요. 파일을 옮기거나 지웠는지 확인해 주세요.".into())
}

#[tauri::command]
pub async fn update_check(app: AppHandle) -> Reply<Option<String>> {
    let update = app.updater().map_err(|e| e.to_string())?.check().await.map_err(|e| e.to_string())?;
    Ok(update.map(|u| u.version))
}

#[tauri::command]
pub async fn update_install(app: AppHandle) -> Reply<()> {
    let sorry = |_| "업데이트하지 못했어요. 인터넷을 확인하고 다시 눌러 주세요.".to_string();
    if let Some(update) = app.updater().map_err(sorry)?.check().await.map_err(sorry)? {
        update.download_and_install(|_, _| {}, || {}).await.map_err(sorry)?;
        app.restart();
    }
    Ok(())
}
