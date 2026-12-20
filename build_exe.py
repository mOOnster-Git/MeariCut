"""
MeariCut 배포 빌드 (Windows)

1) Whisper 모델 내려받기 → models/faster-whisper-<모델>  (설치파일에 동봉, 첫 실행 다운로드 없음)
2) PyInstaller 폴더 빌드 → dist/MeariCut/MeariCut.exe
3) Inno Setup 있으면 설치파일 생성 → dist/installer/MeariCut_Setup_<버전>.exe

사용: python build_exe.py
"""
import os
import shutil
import subprocess
import sys

try:
    sys.stdout.reconfigure(encoding="utf-8")  # 한글 출력 (영문 Windows 콘솔 대비)
except Exception:
    pass

ROOT = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, ROOT)
os.chdir(ROOT)

from version import VERSION  # noqa: E402
from core.processor import DEFAULT_MODEL  # noqa: E402

SEP = os.pathsep  # Windows ';'
APP_NAME = "MeariCut"


def step(msg: str) -> None:
    print(f"\n=== {msg} ===", flush=True)


def download_model() -> str:
    target = os.path.join("models", f"faster-whisper-{DEFAULT_MODEL}")
    if os.path.exists(os.path.join(target, "model.bin")):
        print(f"모델 있음: {target}")
        return target
    step(f"Whisper 모델 내려받기 ({DEFAULT_MODEL})")
    from faster_whisper import download_model as dl
    dl(DEFAULT_MODEL, output_dir=target)
    # 허깅페이스 캐시 메타 폴더 제거 (용량 절감)
    shutil.rmtree(os.path.join(target, ".cache"), ignore_errors=True)
    return target


def build_exe(model_dir: str) -> None:
    step(f"PyInstaller 빌드 v{VERSION}")
    cmd = [
        sys.executable, "-m", "PyInstaller",
        "--noconfirm", "--clean",
        "--onedir",        # 폴더형: 시작 빠르고 DLL 오류 적음
        "--windowed",
        "--name", APP_NAME,
        "--add-data", f"kakao.png{SEP}.",
        "--add-data", f"toss.png{SEP}.",
        "--add-data", f"{model_dir}{SEP}{model_dir.replace(os.sep, '/')}",
        "--collect-all", "faster_whisper",
        "--collect-all", "ctranslate2",
        "--collect-all", "imageio_ffmpeg",
        "--hidden-import", "utils.updater",
        # 예전 엔진 잔재가 환경에 있어도 포함하지 않음
        "--exclude-module", "torch",
        "--exclude-module", "whisper",
        "--exclude-module", "moviepy",
        "--exclude-module", "tkinter",
        "main.py",
    ]
    if os.path.exists("icon.ico"):
        cmd[cmd.index("main.py"):cmd.index("main.py")] = ["--icon", "icon.ico"]
    subprocess.run(cmd, check=True)


def find_iscc() -> str | None:
    for p in (
        shutil.which("iscc"),
        r"C:\Program Files (x86)\Inno Setup 6\ISCC.exe",
        r"C:\Program Files\Inno Setup 6\ISCC.exe",
        os.path.expandvars(r"%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe"),
    ):
        if p and os.path.exists(p):
            return p
    return None


def build_installer() -> None:
    iscc = find_iscc()
    if not iscc:
        print("\n[안내] Inno Setup 6 이 없어 설치파일은 건너뜀. (https://jrsoftware.org/isdl.php)")
        print(f"       dist/{APP_NAME} 폴더를 압축해 배포해도 됩니다.")
        return
    step("설치파일 만들기 (Inno Setup)")
    subprocess.run([iscc, f"/DAppVersion={VERSION}", os.path.join("installer", "MeariCut.iss")], check=True)


if __name__ == "__main__":
    model_dir = download_model()
    build_exe(model_dir)
    build_installer()
    step("완료")
    print(f"실행 파일: dist/{APP_NAME}/{APP_NAME}.exe")
    print(f"설치 파일: dist/installer/MeariCut_Setup_{VERSION}.exe")
