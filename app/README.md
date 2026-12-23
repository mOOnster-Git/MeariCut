# 메아리컷 2 (Windows)

홈페이지에서 로그인하고 '메아리컷 실행'을 누르면 열리는 PC 프로그램. 영상에서 찾을 말("시작", "하나둘셋")을 알아듣고 잘라 저장한다. 모든 처리는 PC 안에서 한다.

## 폴더
- `engine/`: 화면 없는 기능. `speech`(음성 인식), `triggers`(찾을 말 고르기), `sound`(자를 때 다듬기), `media`(ffmpeg), `model`(모델 받기), `license`(회원 확인), `screen`(위·아래 꾸미기)
- `src-tauri/`: 창, 실행 링크, 화면에서 부르는 명령, 설치파일 설정
- `ui/`: 화면 (빌드 도구 없음). 계산은 `cuts.js`, 나머지는 `main.js`. 한 화면에서 1 영상 넣기, 2 자를 곳 찾기, 3 보고 저장하기 칸만 바뀐다(`drawSteps`). '수정본' 탭은 잘린 곳이 있을 때만 나온다
- `tests/`, `ui-tests/`: 시험

## 실행 흐름
1. 홈페이지 실행 버튼 → 모듈이 2분짜리 1회용 표를 만들어 `mearicut://launch?ticket=…` 를 연다
2. 앱이 표를 홈페이지에 보내 회원, 기간, PC 대수를 확인받고 PC 키(DB 에는 해시만)와 서명된 사용 허가를 받는다
3. 그 뒤 24시간은 아이콘으로 켜도 열리고, 인터넷이 없어도 된다. 인터넷이 있으면 켤 때와 1시간마다 다시 확인해 차단이 바로 적용된다
4. 처음 한 번 음성 모델(약 190MB)을 받는다. 두 번째부터는 받지 않는다
5. 영상을 넣으면 맞는 영상인지 먼저 보여 주고, '자를 곳 찾기'를 눌러야 음성 인식을 시작한다. 바로 재생되지 않는 형식은 한 장면만 꺼내 보여 준다

PC 에 남는 것: `%LOCALAPPDATA%\kr.moonster.mearicut` (모델, 회원 확인), 프로그램은 `%LOCALAPPDATA%\메아리컷 2`

## 사용 허가와 서명
- 홈페이지가 허가(PC, 이름, 만료일, 발급 시각, 끝나는 시각)에 서명하고, 앱은 `engine/site.pub` 의 공개키로 확인한다. 서명이 없거나 틀리면 열지 않는다
- 개인키는 모듈을 설치할 때 홈페이지 DB 에 한 번 만들어지고 암호화해 둔다. 밖으로 나오지 않는다
- 공개키 넣기 (모듈을 사이트에 반영한 뒤 한 번): `https://works.moonster.kr/index.php?module=moonster_mearicut&act=dispMoonster_mearicutAppKey` 의 `public_key` 값을 `engine/site.pub` 에 적는다. 비어 있으면 배포 작업이 멈춘다
- **홈페이지를 새로 설치해 키가 바뀌면** 새 공개키로 앱을 다시 배포해야 한다. DB 와 `files/config` 를 함께 백업하면 키가 유지된다
- 막지 못하는 것: 프로그램 자체를 뜯어고치는 것, 인터넷을 끊고 PC 시계를 허가 시간 안에 묶어 두는 것

## 위·아래를 배포 없이 바꾸기
- 웍스 관리 화면의 '앱 위·아래 꾸미기'에서 로고, 공지, 안내 문구, 링크, 후원 단추(켜고 끄기)를 고치면 앱을 다시 켤 때 바뀐다. 가운데 편집 화면은 새 버전 배포가 필요하다
- 앱은 켤 때 `act=dispMoonster_mearicutAppScreen` 을 받아 `screen.json` 에 보관한다. 못 받으면 마지막 것을, 받은 적이 없으면 기본 모습을 보여 준다
- **코드는 받지 않는다.** 글자, PNG 그림, `https://moonster.kr` 과 그 아래 주소의 링크만 받고 `engine/src/screen.rs` 가 다시 검사한다. 화면에는 글자로만 넣는다
- **후원 계좌와 QR 은 앱에 고정한다.** 사이트가 뚫려도 바뀌지 않게 하려는 것이므로 홈페이지에서 받게 바꾸지 않는다

## 배포
1. `Cargo.toml` 의 `version` 을 올려 main 에 합친다
2. 태그를 올린다: `git tag app-v2.0.1 && git push origin app-v2.0.1`
3. Actions 가 시험을 통과하면 `moonster-mearicut-releases` 의 `mearicut2` 릴리스에 `MeariCut2_Setup.exe`, `latest.json`, 모델을 올린다
4. 설치된 앱은 켤 때 업데이트를 안내한다

필요한 Secrets
- `RELEASES_TOKEN`: moonster-mearicut-releases 의 Contents 쓰기 토큰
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
다른 홈페이지로 시험할 때는 빌드 전에 `MEARICUT_SITE=http://moonster.local:8894` 와 그 사이트의 `MEARICUT_PUBLIC_KEY` 를 정한다 (기본 https://works.moonster.kr).

인식만 확인: `cargo run --release -p mearicut-engine --example analyze -- <ffmpeg> <모델 폴더> <영상> <저장할 파일> 시작 하나둘셋`

## 알아 둘 것
- 인식 시간은 4코어 PC 에서 영상 길이의 절반 안팎 (Actions Windows 에서 34초 영상에 12~23초)
- `.cargo/config.toml` 의 `CMAKE_*` 를 지우면 Visual Studio 빌드가 최적화 없이 되어 10배쯤 느려진다
- 단어 시각은 whisper 의 시작·끝이 아니라 DTW 지점에서 계산한다 (0.5초 넘게 밀리기 때문). 시험 영상에서 자른 곳의 오차는 약 0.25초 안
- 찾을 말은 단어 전체가 같을 때만 자동으로 자른다. 비슷하게 들린 말은 '확인해 주세요'로 보여 준다
- '빠르게' 저장은 화질을 그대로 두지만 자른 지점이 1초 넘게 어긋나 잘라낸 말이 다시 들릴 수 있다. 화면 형식 때문에 안 되면 '정확하게'로 저장한다
- 코드 서명 인증서가 없어 처음 설치할 때 'Windows의 PC 보호' 창이 뜬다 (추가 정보 → 실행)
- AVX2 를 쓰는 CPU 가 필요하다 (2013년 이후 대부분)
