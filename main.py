import sys
import os
import datetime


def _log_dir() -> str:
    """로그 위치: 설치본은 %LOCALAPPDATA%\\MeariCut (Program Files는 쓰기 불가), 개발 실행은 프로젝트 폴더"""
    if getattr(sys, "frozen", False):
        base = os.environ.get("LOCALAPPDATA") or os.path.expanduser("~")
        d = os.path.join(base, "MeariCut")
    else:
        d = os.path.dirname(os.path.abspath(__file__))
    os.makedirs(d, exist_ok=True)
    return d


log_file_path = os.path.join(_log_dir(), "crash_debug.log")


class Logger(object):
    """pythonw/창 모드 실행 시에도 크래시 원인을 crash_debug.log 에 남김"""
    def __init__(self, filename):
        self.terminal = sys.stdout
        self.log = open(filename, "a", encoding="utf-8")

    def write(self, message):
        if self.terminal and hasattr(self.terminal, "write"):
            try:
                self.terminal.write(message)
            except Exception:
                pass
        try:
            self.log.write(message)
            self.log.flush()
        except Exception:
            pass

    def flush(self):
        if self.terminal and hasattr(self.terminal, "flush"):
            try:
                self.terminal.flush()
            except Exception:
                pass
        try:
            self.log.flush()
        except Exception:
            pass


try:
    sys.stdout = Logger(log_file_path)
    sys.stderr = sys.stdout
except Exception:
    pass

print(f"DEBUG: Starting main.py at {datetime.datetime.now()}", flush=True)


def handle_exception(exc_type, exc_value, exc_traceback):
    if issubclass(exc_type, KeyboardInterrupt):
        sys.__excepthook__(exc_type, exc_value, exc_traceback)
        return
    print("Uncaught exception:", flush=True)
    import traceback
    traceback.print_exception(exc_type, exc_value, exc_traceback)


sys.excepthook = handle_exception

from PyQt6.QtWidgets import QApplication
from ui.main_window import MainWindow


def main() -> None:
    app = QApplication(sys.argv)
    try:
        window = MainWindow()
        window.show()
        try:
            from utils.updater import start_update_check
            start_update_check(window)
        except Exception as e:
            print(f"DEBUG: update check failed: {e}", flush=True)
        sys.exit(app.exec())
    except Exception as e:
        print(f"DEBUG: Error in main execution: {e}", flush=True)
        import traceback
        traceback.print_exc()


if __name__ == "__main__":
    # 개발 실행 시에만: 코드 변경 감지 → 패치 버전 자동 증가 (설치본에서는 하지 않음)
    if not getattr(sys, "frozen", False):
        try:
            from utils.version_manager import auto_bump_if_modified
            auto_bump_if_modified(os.path.dirname(os.path.abspath(__file__)))
        except Exception as e:
            print(f"DEBUG: Auto version check failed: {e}", flush=True)
    main()
