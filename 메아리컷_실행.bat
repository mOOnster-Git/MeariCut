@echo off
chcp 65001 >nul
REM 개발용 실행 (venv). 일반 사용자는 설치파일(MeariCut_Setup_x.x.x.exe) 사용

set "SCRIPT_DIR=%~dp0"
cd /d "%SCRIPT_DIR%"

if not exist "%SCRIPT_DIR%venv\Scripts\pythonw.exe" (
    echo [처음 실행] 가상환경을 만들고 필요한 프로그램을 설치합니다. 몇 분 걸립니다...
    python -m venv venv || (echo [오류] Python 3.10 이상을 설치해 주세요. & pause & exit /b 1)
    "%SCRIPT_DIR%venv\Scripts\python.exe" -m pip install --upgrade pip
    "%SCRIPT_DIR%venv\Scripts\python.exe" -m pip install -r requirements.txt || (pause & exit /b 1)
)

start "" "%SCRIPT_DIR%venv\Scripts\pythonw.exe" "%SCRIPT_DIR%main.py"
exit
