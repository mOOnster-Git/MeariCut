# MeariCut (메아리컷)

**MeariCut**은 유치원/어린이집 선생님들이 아이들의 활동 영상을 손쉽게 편집할 수 있도록 도와주는 **AI 기반 자동 컷 편집 도구**입니다.

**faster-whisper**(Whisper 경량 엔진)를 활용하여 음성을 인식하고, 특정 키워드(트리거)나 화자(선생님/아이들)를 기준으로 영상을 자동으로 분석하고 컷 편집해줍니다.

## ✨ 주요 기능

*   **🎙️ AI 음성 인식 (faster-whisper)**: 영상 속 음성을 텍스트로 변환하여 분석합니다.
*   **✂️ 자동 컷 편집**: "시작", "하나둘셋" 등 설정한 트리거 단어를 기준으로 영상을 자동으로 자릅니다.
*   **🗣️ 화자 분리 (준비 중)**: 현재는 시험용 가상 데이터로 표시됩니다.
*   **🚀 초고속 렌더링 (Smart Rendering)**: 재인코딩 없이 영상을 자르는 '스마트 렌더링' 기술로 매우 빠른 저장 속도를 지원합니다.
*   **GPU 가속 지원**: 저장 시 NVIDIA·Intel·AMD 하드웨어 인코더를 자동 감지해 사용합니다.

## 📥 설치 (사용자)

1. [moonster-mearicut-releases](https://github.com/mOOnster-Git/moonster-mearicut-releases/releases/latest)에서 `MeariCut_Setup_x.x.x.exe` 내려받기
2. 더블클릭 → 설치 (관리자 권한 불필요, 바탕화면 바로가기 생성)
3. 새 버전이 나오면 프로그램 실행 시 **업데이트 안내창**이 뜸 → '예' 누르면 자동 설치 후 재실행

*   음성 인식 모델(base)이 설치파일에 들어 있어 인터넷 없이도 분석 가능
*   NVIDIA GPU + CUDA 12 라이브러리가 있으면 자동으로 GPU 사용, 없으면 CPU(int8)로 동작
*   오류 기록: `%LOCALAPPDATA%\MeariCut\crash_debug.log`

## ▶️ 사용 방법

1.  **파일 열기**: 편집할 동영상 파일을 불러옵니다.
2.  **분석 설정**: 트리거 단어(예: "시작")를 설정하고 분석을 시작합니다.
3.  **결과 확인**: 타임라인에서 잘라질 구간을 확인하고 미세 조정합니다.
4.  **저장**: '저장' 버튼을 눌러 편집된 영상을 내보냅니다.

## 🛠️ 개발 실행

```bat
메아리컷_실행.bat
```
처음 실행 시 `venv` 생성과 패키지 설치를 자동으로 진행. 수동으로 하려면:
```bat
python -m venv venv
venv\Scripts\activate
pip install -r requirements.txt
python main.py
```
> 예전 venv(torch/openai-whisper)는 `venv` 폴더를 지우고 다시 만드는 것을 권장.

## 📦 배포 (새 버전 올리기)

1. `version.py` 버전 올리기 (예: `1.1.1`)
2. 커밋 후 같은 이름의 태그 push
   ```bash
   git tag v1.1.1
   git push origin v1.1.1
   ```
3. GitHub Actions가 Windows 설치파일을 만들어 공개 저장소 `moonster-mearicut-releases`의 Releases에 등록 → 설치된 프로그램이 다음 실행 때 업데이트 안내

> 코드 저장소(MeariCut)는 비공개, 설치파일만 `moonster-mearicut-releases`(공개)에 올림.
> 필요 설정: MeariCut 저장소 Secrets에 `RELEASES_TOKEN` (moonster-mearicut-releases에 Contents 쓰기 권한이 있는 토큰)

로컬 빌드: `pip install pyinstaller` 후 `python build_exe.py` (Inno Setup 6 설치 시 설치파일까지 생성)

## 🤝 기여하기 (Contributing)
버그 리포트, 기능 제안, 풀 리퀘스트는 언제나 환영합니다!

## 📄 라이선스 (License)
이 프로젝트는 MIT 라이선스를 따릅니다. 자세한 내용은 `LICENSE` 파일을 참고하세요.
