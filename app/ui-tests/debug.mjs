// 시험용 빌드 설정: 창 안을 Playwright 가 조종할 수 있게 디버깅 포트를 연다. 배포하는 설치파일에는 쓰지 않는다
import { readFileSync } from 'node:fs';

const { app } = JSON.parse(readFileSync(new URL('../src-tauri/tauri.conf.json', import.meta.url), 'utf8'));
console.log(JSON.stringify({ app: { windows: [{ ...app.windows[0], additionalBrowserArgs: '--remote-debugging-port=9222' }] } }));
