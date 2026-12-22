"""
자동 업데이트 확인 (GitHub Releases)

- 코드 저장소(MeariCut)는 비공개, 설치파일만 공개 저장소(moonster-mearicut-releases)에 올림

- 실행 시 백그라운드로 최신 릴리스 확인 → 새 버전이면 안내창
- '업데이트'를 누르면 설치파일(MeariCut_Setup_*.exe)을 받아 조용히 설치 후 자동 재실행
- 설치된 exe(frozen)에서만 동작. 개발 실행 시 MEARICUT_UPDATE_CHECK=1 로 강제 가능
"""
import json
import os
import re
import subprocess
import sys
import tempfile
import urllib.request

from PyQt6.QtCore import QThread, pyqtSignal, Qt
from PyQt6.QtWidgets import QMessageBox, QProgressDialog

import version

# 설치파일 전용 공개 저장소 (코드는 없음)
REPO = "mOOnster-Git/moonster-mearicut-releases"
API_URL = f"https://api.github.com/repos/{REPO}/releases/latest"
ASSET_PATTERN = re.compile(r"MeariCut_Setup.*\.exe$", re.I)


def _parse(v: str) -> tuple:
    nums = re.findall(r"\d+", v.split("-")[0].split("+")[0])
    return tuple(int(n) for n in nums[:3]) + (0,) * (3 - len(nums[:3]))


def is_newer(remote: str, local: str) -> bool:
    return _parse(remote) > _parse(local)


def _request(url: str, timeout: int = 10):
    req = urllib.request.Request(url, headers={
        "User-Agent": "MeariCut-Updater",
        "Accept": "application/vnd.github+json",
    })
    return urllib.request.urlopen(req, timeout=timeout)


class UpdateCheckThread(QThread):
    found = pyqtSignal(str, str, str)  # (버전, 다운로드 URL, 변경 내용)

    def run(self) -> None:
        try:
            with _request(API_URL) as r:
                data = json.load(r)
            tag = data.get("tag_name", "")
            if not is_newer(tag, version.VERSION):
                return
            for a in data.get("assets", []):
                if ASSET_PATTERN.search(a.get("name", "")):
                    self.found.emit(tag.lstrip("v"), a["browser_download_url"], data.get("body") or "")
                    return
        except Exception as e:  # 오프라인 등은 조용히 무시
            print(f"[Update] check skipped: {e}")


class DownloadThread(QThread):
    progress = pyqtSignal(int)
    done = pyqtSignal(str)
    failed = pyqtSignal(str)

    def __init__(self, url: str, parent=None) -> None:
        super().__init__(parent)
        self.url = url
        self.cancelled = False

    def run(self) -> None:
        try:
            path = os.path.join(tempfile.gettempdir(), os.path.basename(self.url))
            with _request(self.url, timeout=30) as r, open(path, "wb") as f:
                total = int(r.headers.get("Content-Length") or 0)
                got = 0
                while not self.cancelled:
                    chunk = r.read(1024 * 256)
                    if not chunk:
                        break
                    f.write(chunk)
                    got += len(chunk)
                    if total:
                        self.progress.emit(int(got * 100 / total))
            if self.cancelled:
                os.remove(path)
                return
            self.done.emit(path)
        except Exception as e:
            self.failed.emit(str(e))


def _ask_and_install(parent, new_ver: str, url: str, notes: str) -> None:
    msg = f"새 버전 {new_ver}이(가) 있습니다. (현재 {version.VERSION})\n\n지금 업데이트할까요?"
    if notes.strip():
        msg += "\n\n변경 내용:\n" + notes.strip()[:500]
    if QMessageBox.question(parent, "업데이트", msg) != QMessageBox.StandardButton.Yes:
        return

    dlg = QProgressDialog("업데이트 내려받는 중...", "취소", 0, 100, parent)
    dlg.setWindowModality(Qt.WindowModality.WindowModal)
    dlg.setMinimumDuration(0)
    th = DownloadThread(url, parent)
    th.progress.connect(dlg.setValue)
    dlg.canceled.connect(lambda: setattr(th, "cancelled", True))

    def on_done(path: str) -> None:
        dlg.close()
        # Inno Setup: 조용히 설치 → 설치 끝나면 프로그램 재실행([Run] 항목)
        subprocess.Popen([path, "/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART"], close_fds=True)
        parent.close()
        sys.exit(0)

    def on_fail(err: str) -> None:
        dlg.close()
        QMessageBox.warning(parent, "업데이트", f"업데이트를 내려받지 못했습니다.\n{err}")

    th.done.connect(on_done)
    th.failed.connect(on_fail)
    parent._update_download_thread = th
    th.start()


def start_update_check(parent) -> None:
    if not (getattr(sys, "frozen", False) or os.environ.get("MEARICUT_UPDATE_CHECK") == "1"):
        return
    th = UpdateCheckThread(parent)
    th.found.connect(lambda v, u, n: _ask_and_install(parent, v, u, n))
    parent._update_check_thread = th
    th.start()
