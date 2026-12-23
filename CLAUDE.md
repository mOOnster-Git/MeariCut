# 메아리컷 저장소 규칙

## 구성
- 루트의 파이썬 코드: 1.x (지금 쓰는 버전). 태그 `v*` 로 배포.
- `app/`: 2.x Windows 프로그램 (Tauri + whisper.cpp). 태그 `app-v*` 로 배포. 자세한 것은 `app/README.md`.
- 라이믹스 모듈 `moonster_mearicut` 의 원본은 웍스 저장소 `moonster-works-site` 의 `modules/moonster_mearicut/`. 여기에 사본을 두지 않는다. 앱이 확인하는 홈페이지는 https://works.moonster.kr (moonster.kr 은 링크만 소개하는 사이트라 모듈을 넣지 않음).

## 정해진 것
- 라이믹스는 회원 로그인과 실행만. 음성 인식, 자르기, 저장은 PC 안에서 하고 영상을 인터넷으로 보내지 않는다.
- 설치파일은 공개 저장소 `mOOnster-Git/moonster-mearicut-releases`, 코드 저장소는 비공개.
- 2.x 는 `mearicut2` 릴리스 하나에 덮어쓴다. '최신 릴리스' 표시는 1.x 업데이트가 쓰므로 건드리지 않는다.
- 앱이 믿는 홈페이지는 빌드 때 고정한다. 실행 링크에 적힌 주소를 믿지 않는다.
- 앱 위·아래(로고, 공지, 링크)만 웍스에서 받는다. 글자·PNG·moonster.kr 링크만 받고 코드는 받지 않는다. 후원 계좌와 QR 은 앱에 고정, 웍스에서는 켜고 끄기만.
- 라이믹스 확장 이름은 `moonster_` 로 시작.
- 비밀값(토큰, 업데이트 서명 개인키)은 저장소에 넣지 않는다. GitHub Secrets 에만. 개인키 파일은 웹 폴더(`C:\web`) 밖에 둔다.
- 워크플로에서 비밀값은 `publish` 작업만 쓴다. 외부 Action 은 커밋으로, 패키지는 잠금 파일로 고정한다.

## 고칠 때
- 화면 문구는 한국어 존댓말, 짧게. 오류 문구에는 사용자가 할 일을 적는다.
- 앱과 모듈이 주고받는 형식(`app/engine/src/license.rs` ↔ 웍스의 `controllers/App.php`)은 옛 앱도 계속 되게 바꾼다.
- PR 을 올리면 GitHub Actions 가 Windows 에서 한국어 영상으로 앱을 끝까지 시험한다. 실패하면 합치지 않는다.
