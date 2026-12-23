// 진짜 앱을 처음부터 끝까지: 실행 링크 → 회원 확인 → 엔진 받기 → 영상 열기 → 자르기 → 저장
// node windows.mjs <앱 exe> <시험 영상> <스크린샷 폴더>   (앱은 MEARICUT_SITE=http://127.0.0.1:8088, MEARICUT_PUBLIC_KEY=key.mjs 결과, --config debug.mjs 결과로 빌드)
import { spawn } from 'node:child_process';
import { createServer } from 'node:http';
import { mkdirSync, statSync } from 'node:fs';
import { dirname, join } from 'node:path';
import assert from 'node:assert/strict';
import { chromium } from 'playwright-core';
import { signed } from './key.mjs';

const [exe, sample, shots] = process.argv.slice(2);
mkdirSync(shots, { recursive: true });
const ticket = 'ab'.repeat(24);
const asked = [];
let blocked = false;
// 관리 화면에서 꾸민 위·아래. 남의 사이트 링크는 앱이 버려야 함
const screen = { ok: true, logo: '', maker: '', notice: { text: '새 기능 안내', url: 'https://works.moonster.kr/' }, foot: '', links: [{ text: '사용법', url: 'https://works.moonster.kr/mearicut' }, { text: '나쁨', url: 'https://example.com/' }], support: true };

const site = createServer((request, response) => {
	if (request.url.includes('act=dispMoonster_mearicutAppScreen')) return response.writeHead(blocked ? 500 : 200, { 'content-type': 'application/json' }).end(JSON.stringify(screen));
	let body = '';
	request.on('data', (d) => (body += d));
	request.on('end', () => {
		const form = new URLSearchParams(body);
		asked.push([form.get('act'), form.get('ticket'), request.headers['x-mearicut-key']]);
		const now = Math.floor(Date.now() / 1000);
		const pass = JSON.stringify({ nonce: form.get('nonce'), machine: form.get('machine'), name: '김하늘', expire: '', issued: now, until: now + 86400 });
		const reply = blocked ? { ok: false, error: 'blocked', message: '사용이 중지된 회원이에요.' } : { ok: true, key: 'cd'.repeat(32), ...signed(pass) };
		response.writeHead(blocked ? 403 : 200, { 'content-type': 'application/json' }).end(JSON.stringify(reply));
	});
}).listen(8088, '127.0.0.1');

const start = (...args) => spawn(exe, args, { stdio: 'inherit' });
async function connect() {
	// 보통 5초 안팎이지만 Actions 에서 30초 안에 안 뜬 적이 있음
	const begun = Date.now();
	let last;
	while (Date.now() - begun < 120000) {
		try {
			const browser = await chromium.connectOverCDP('http://127.0.0.1:9222');
			const page = browser.contexts()[0]?.pages()[0];
			if (page) {
				console.log(`창이 뜸: ${((Date.now() - begun) / 1000).toFixed(1)}초`);
				return page;
			}
		} catch (error) { last = error; /* 아직 뜨는 중 */ }
		await new Promise((r) => setTimeout(r, 500));
	}
	throw new Error(`앱 창이 뜨지 않음 (끝난 코드 ${app.exitCode}, ${last?.message.split('\n')[0]})`);
}
const closed = (app) => new Promise((r) => (app.exitCode !== null ? r() : app.once('exit', r)));

let app;
let page;
let count = 0;
const shot = async (name) => page.screenshot({ path: join(shots, `${++count}-${name}.png`) }).catch((e) => console.log(name, e.message));
try {
	app = start();
	page = await connect();
	await page.locator('#home').waitFor({ timeout: 15000 });
	await shot('locked');
	console.log('링크 없이 켜면 잠김');

	// 켜진 앱에 링크: 두 번째 프로세스는 바로 끝나고 켜진 창이 열려야 함
	const second = start(`mearicut://launch?ticket=${ticket}`);
	await closed(second);
	await page.locator('#engine_text, #pick').first().waitFor();
	await page.waitForTimeout(1500);
	await shot('engine');
	await page.locator('#pick').waitFor({ timeout: 240000 });
	assert.deepEqual(asked[0].slice(0, 2), ['procMoonster_mearicutAppRedeem', ticket]);
	await shot('open');
	console.log('링크로 열림:', await page.textContent('#member'));
	assert.equal(await page.textContent('#notice span'), '새 기능 안내');
	assert.deepEqual(await page.locator('#links button').allTextContents(), ['사용법']);
	assert.equal(await page.evaluate(() => window.__TAURI__.core.invoke('open_link', { url: 'https://example.com/' }).catch((m) => m)), '열 수 없는 주소예요.');
	console.log('위·아래를 홈페이지에서 받아 보여 줌, 남의 사이트 링크는 버림');

	await page.evaluate((path) => window.__TAURI__.event.emit('tauri://drag-drop', { paths: [path], position: { x: 1, y: 1 } }), sample);
	// 자를 곳을 찾기 전에 맞는 영상인지 먼저 보여 줌
	await page.locator('#find').waitFor();
	await page.waitForFunction(() => document.querySelector('#video').videoWidth > 0, null, { timeout: 20000 });
	await page.waitForTimeout(1000);
	assert.ok(await page.locator('#work_stop').isHidden());
	assert.ok(await page.locator('#view_result').isDisabled());
	await shot('check');
	console.log('먼저 확인:', await page.textContent('#file_name'), await page.textContent('#whole_length'));
	const frame = await page.evaluate((path) => window.__TAURI__.core.invoke('video_frame', { path, at: 1 }), sample);
	assert.ok(await page.evaluate((path) => new Promise((done) => {
		const image = new Image();
		image.onload = () => done(true);
		image.onerror = () => done(false);
		image.src = window.__TAURI__.core.convertFileSrc(path);
	}), frame), '장면 그림이 화면에 안 나옴');
	await page.click('#find');
	await page.locator('#work_stop').waitFor();
	await shot('work');
	await page.locator('#save_open').waitFor({ timeout: 300000 });
	await page.waitForFunction(() => document.querySelector('#video').videoWidth > 0, null, { timeout: 20000 });
	await page.waitForTimeout(500);
	await shot('edit');
	console.log('찾음:', await page.locator('.item').allTextContents(), await page.textContent('#result_length'), await page.textContent('#cut_text'));
	assert.ok(await page.locator('.item').count() >= 4);

	await page.click('#play');
	await page.waitForFunction(() => document.querySelector('#video').currentTime > 1);
	await page.click('#play');
	console.log('미리보기 재생됨');
	assert.equal(await page.getAttribute('#view_result', 'aria-pressed'), 'true');
	await page.click('#view_whole');
	await page.locator('.item.cut .at').first().click();
	await page.locator('#cutting').waitFor({ timeout: 10000 });
	await shot('whole');
	await page.waitForFunction(() => document.querySelector('#video').paused, null, { timeout: 15000 });
	console.log('원본에서는 잘릴 부분을 표시함:', await page.textContent('#cutting_text'));
	await page.click('#view_result');
	await page.locator('#cutting').waitFor({ state: 'hidden' });

	await page.click('#save_open');
	await page.waitForTimeout(300);
	await shot('save');
	await page.click('#save_ask .btn.main');
	await page.locator('#done_folder').waitFor({ timeout: 300000 });
	await shot('done');
	const saved = join(dirname(sample), await page.textContent('#done_name'));
	assert.ok(statSync(saved).size > 100000);
	console.log('저장됨:', saved, await page.textContent('#done_text'));

	// 로고를 누르면 첫 화면으로, 하던 영상으로 돌아가면 고친 것이 그대로
	await page.click('#done_back');
	const rows = await page.locator('.item').count();
	await page.click('#first');
	await page.locator('#pick').waitFor();
	await page.click('#step1 [data-back]');
	await page.locator('#save_open').waitFor();
	assert.equal(await page.locator('.item').count(), rows);
	// 띠의 잘린 조각을 오른쪽 클릭하면 되살리기
	assert.deepEqual(await page.locator('#marks .no').allTextContents(), (await page.locator('#rows .no').allTextContents()).sort((a, b) => a - b));
	const cuts = await page.locator('#pieces .cut').count();
	await page.locator('#pieces .cut').first().click({ button: 'right' });
	await page.locator('#menu_flip', { hasText: '되살리기' }).click();
	assert.equal(await page.locator('#pieces .cut').count(), cuts - 1);
	// 원본 줄은 자르지 않은 그대로
	assert.equal(await page.locator('#whole .piece').count(), 1);
	await page.click('#undo');
	assert.equal(await page.locator('#pieces .cut').count(), cuts);
	console.log('오른쪽 클릭으로 되살리고 되돌림');
	console.log('로고로 첫 화면에 갔다가 하던 영상으로 돌아옴');

	// 껐다 켜기: 24시간 안에는 아이콘으로 열리고, 관리자가 막으면 바로 잠김
	app.kill();
	await closed(app);
	await page.waitForTimeout(1500).catch(() => {});
	app = start();
	page = await connect();
	await page.locator('#pick').waitFor({ timeout: 20000 });
	console.log('다시 켜도 열림 (엔진은 다시 받지 않음)');
	assert.equal(await page.locator('#recent .remove').count(), 1);
	await page.click('#recent .remove');
	assert.equal(await page.locator('#recent .remove').count(), 0);
	assert.ok(await page.locator('#recent_clear').isHidden());
	assert.ok(statSync(sample).size > 0);
	console.log('최근 영상을 목록에서 지움, 영상 파일은 그대로');
	app.kill();
	await closed(app);
	blocked = true;
	await new Promise((r) => setTimeout(r, 1500));
	app = start();
	page = await connect();
	await page.locator('#lock_text', { hasText: '중지' }).waitFor({ timeout: 20000 });
	await shot('blocked');
	console.log('차단하면 잠김');
	assert.equal(await page.textContent('#notice span'), '새 기능 안내');
	assert.ok(await page.locator('#notice').isVisible());
	console.log('위·아래를 못 받으면 마지막 내용 그대로');
} catch (error) {
	console.error(error);
	if (page) await shot('error');
	process.exitCode = 1;
} finally {
	app?.kill();
	site.close();
	setTimeout(() => process.exit(), 1000);
}
