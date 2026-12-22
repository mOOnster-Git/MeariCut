# 메아리컷 2 (Windows)

홈페이지에서 로그인하고 '메아리컷 실행'을 누르면 열리는 PC 프로그램. 영상에서 찾을 말("시작", "하나둘셋")을 알아듣고 잘라 저장한다. 모든 처리는 PC 안에서 한다.

## 폴더
- `engine/`: 화면 없는 기능. `speech`(음성 인식), `triggers`(찾을 말 고르기), `sound`(자를 때 다듬기), `media`(ffmpeg), `model`(모델 받기), `license`(회원 확인)
- `src-tauri/`: 창, 실행 링크, 화면에서 부르는 명령, 설치파일 설정
- `ui/`: 화면 (빌드 도구 없음). 계산은 `cuts.js`, 나머지는 `main.js`
- `tests/`, `ui-tests/`: 시험

## 실행 흐름
1. 홈페이지 실행 버튼 → 모듈이 2분짜리 1회용 표를 만들어 `mearicut://launch?ticket=…` 를 연다
2. 앱이 표를 홈페이지에 보내 회원, 기간, PC 대수를 확인받고 PC 키를 받는다 (DB 에는 해시만)
3. 그 뒤 24시간은 아이콘으로 켜도 열리고, 인터넷이 없어도 된다. 인터넷이 있으면 켤 때와 1시간마다 다시 확인해 차단이 바로 적용된다
4. 처음 한 번 음성 모델(약 190MB)을 받는다. 두 번째부터는 받지 않는다

PC 에 남는 것: `%LOCALAPPDATA%\kr.moonster.mearicut` (모델, 회원 확인), 프로그램은 `%LOCALAPPDATA%\메아리컷 2`

## 배포
1. `Cargo.toml` 의 `version` 을 올려 main 에 합친다
2. 태그를 올린다: `git tag app-v2.0.1 && git push origin app-v2.0.1`
3. Actions 가 시험을 통과하면 `MeariCut-releases` 의 `mearicut2` 릴리스에 `MeariCut2_Setup.exe`, `latest.json`, 모델을 올린다
4. 설치된 앱은 켤 때 업데이트를 안내한다

필요한 Secrets
- `RELEASES_TOKEN`: MeariCut-releases 의 Contents 쓰기 토큰
- `TAURI_SIGNING_PRIVATE_KEY`: 업데이트 서명 개인키. 잃어버리면 이미 설치된 앱에 업데이트를 보낼 수 없다

서명 키 만들기 (처음 한 번, 명령 프롬프트에서): `npx @tauri-apps/cli signer generate --ci -w %USERPROFILE%\mearicut-key\mearicut.key`
- **웹 폴더(`C:\web`)나 저장소 안에 만들지 않는다.** FTP 나 git 으로 함께 올라갈 수 있다
- `mearicut.key` 내용 → Secrets `TAURI_SIGNING_PRIVATE_KEY`, 파일은 안전한 곳에 보관
- `mearicut.key.pub` 내용 → `src-tauri/tauri.conf.json` 의 `pubkey`

## 내 PC 에서 만들기
Rust, Node 22, Visual Studio C++ 빌드 도구, LLVM, CMake 가 필요하다.
```
cd app
npm ci
python scripts/get_ffmpeg.py
cargo test
npm run test:ui
npx tauri build --no-bundle      # target\release\MeariCut2.exe
```
다른 홈페이지로 시험할 때는 빌드 전에 `MEARICUT_SITE=http://moonster.local:8894` 처럼 정한다 (기본 https://moonster.kr).

인식만 확인: `cargo run --release -p mearicut-engine --example analyze -- <ffmpeg> <모델 폴더> <영상> <저장할 파일> 시작 하나둘셋`

## 알아 둘 것
- 인식 시간은 4코어 PC 에서 영상 길이의 절반 안팎 (Actions Windows 에서 34초 영상에 12~23초)
- `.cargo/config.toml` 의 `CMAKE_*` 를 지우면 Visual Studio 빌드가 최적화 없이 되어 10배쯤 느려진다
- 단어 시각은 whisper 의 시작·끝이 아니라 DTW 지점에서 계산한다 (0.5초 넘게 밀리기 때문). 시험 영상에서 자른 곳의 오차는 약 0.25초 안
- 찾을 말은 단어 전체가 같을 때만 자동으로 자른다. 비슷하게 들린 말은 '확인해 주세요'로 보여 준다
- '빠르게' 저장은 화질을 그대로 두지만 자른 지점이 1초쯤 어긋날 수 있다. 화면 형식 때문에 안 되면 '정확하게'로 저장한다
- 코드 서명 인증서가 없어 처음 설치할 때 'Windows의 PC 보호' 창이 뜬다 (추가 정보 → 실행)
- AVX2 를 쓰는 CPU 가 필요하다 (2013년 이후 대부분)
