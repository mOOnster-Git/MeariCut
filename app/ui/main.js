import { clock, cutsOf, inTime, outTime, piecesOf, itemsOf, ticksOf } from './cuts.js';

const { invoke, convertFileSrc } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);
const video = $('video');
const track = $('track');
const VIDEO = /\.(mp4|mov|m4v|avi|mkv|webm|wmv|mts|m2ts|3gp)$/i;
const BASIC = ['시작', '하나둘셋', '둘셋'];

const read = (key, fallback) => {
	try { return JSON.parse(localStorage.getItem(key)) ?? fallback; } catch { return fallback; }
};
const write = (key, value) => localStorage.setItem(key, JSON.stringify(value));

let view = 'wait';
let opened = false;            // 회원 확인이 됐는지
let words = read('words', BASIC.map((text) => ({ text, on: true })));
let recent = read('recent', []);
let doc = null;                // 열린 영상. found 가 참이면 자를 곳을 찾은 뒤
let before = null;             // 첫 화면으로 가거나 다른 영상을 열기 전에 하던 영상
let analyzing = false;
let editing = false;           // 찾은 뒤에 찾을 말을 바꾸는 중
let whole = true;              // 원본을 보는 중 (아니면 잘린 곳을 뺀 수정본)
let stopAt = null;             // 한 곳만 들어 볼 때 멈출 시각
let updating = false;

/* ---------- 공통 ---------- */

function show(next) {
	view = next;
	for (const el of document.querySelectorAll('[data-view]')) el.hidden = !el.dataset.view.split(' ').includes(next);
	closeMenu();
	$('first').disabled = next !== 'home' || !doc;
	if (next !== 'home') return video.pause();
	drawSteps();
	drawWords();
	drawRecent();
	if (doc) refresh();
}

// 1 영상 넣기, 2 자를 곳 찾기, 3 보고 저장하기. 화면은 그대로 두고 지금 할 일만 바꾼다
function drawSteps() {
	const found = doc?.found;
	const states = {
		step1: doc ? 'done' : 'now',
		step2: !doc ? 'off' : analyzing ? 'busy' : !found ? 'now' : editing ? 'edit' : 'done',
		step3: found ? 'now' : 'off',
	};
	for (const [id, state] of Object.entries(states)) {
		$(id).className = 'step ' + state;
		for (const part of $(id).querySelectorAll('[data-when]')) part.hidden = !part.dataset.when.split(' ').includes(state);
	}
	$('pick').hidden = !!doc;
	$('work').hidden = !doc;
	$('open_other').disabled = analyzing;
	for (const back of document.querySelectorAll('[data-back]')) {
		back.hidden = !before;
		back.lastElementChild.textContent = before ? before.name : '';
	}
	$('raw').hidden = found;
	$('hint').style.visibility = found ? '' : 'hidden';
	$('file_name').textContent = $('file_name').title = doc ? doc.name : '';
}

let toastTimer;
function toast(message) {
	$('toast').textContent = message;
	$('toast').hidden = false;
	clearTimeout(toastTimer);
	toastTimer = setTimeout(() => { $('toast').hidden = true; }, 7000);
}

function bar(id, percent) {
	$(id).setAttribute('aria-valuenow', percent);
	$(id).firstElementChild.style.width = percent + '%';
}

function el(tag, props, ...children) {
	const node = Object.assign(document.createElement(tag), props);
	node.append(...children);
	return node;
}

/* ---------- 회원 확인, 음성 엔진, 업데이트 ---------- */

function access(status) {
	if (status.state === 'checking') return;
	if (status.state === 'locked') {
		opened = false;
		$('lock_text').textContent = status.message;
		if ($('save').open && $('save_work').hidden) $('save').close();
		return show('lock');
	}
	const first = !opened;
	opened = true;
	$('member').textContent = status.name + ' 님' + (status.offline ? ', 인터넷 없이 사용 중' : '');
	if (first) enter();
}

async function enter() {
	if (await invoke('engine_ready')) show('home');
	else getEngine();
	checkUpdate();
}

async function getEngine() {
	show('engine');
	$('engine_retry').hidden = true;
	$('engine_bar').hidden = false;
	bar('engine_bar', 0);
	$('engine_title').textContent = '음성 엔진을 받고 있어요';
	$('engine_text').textContent = '연결하고 있어요';
	try {
		await invoke('engine_download');
		if (opened) show('home');
	} catch (message) {
		$('engine_title').textContent = '음성 엔진을 받지 못했어요';
		$('engine_text').textContent = message;
		$('engine_bar').hidden = true;
		$('engine_retry').hidden = false;
	}
}

async function checkUpdate() {
	const version = await invoke('update_check').catch(() => null);
	if (!version || updating) return;
	$('update_text').textContent = '새 버전 ' + version + '이 나왔어요';
	$('update').hidden = false;
}

$('update_go').onclick = async () => {
	updating = true;
	$('update_go').disabled = true;
	$('update_text').textContent = '업데이트를 받고 있어요';
	try {
		await invoke('update_install');
	} catch (message) {
		toast(message);
		$('update_go').disabled = false;
	}
	updating = false;
};
$('engine_retry').onclick = getEngine;
$('home').onclick = () => invoke('open_home').catch(toast);

/* ---------- 위·아래 (홈페이지에서 받은 로고, 공지, 링크. 비어 있으면 기본 모습) ---------- */

const FOOT = $('foot_text').textContent;
const openLink = (url) => () => invoke('open_link', { url }).catch(toast);

function drawScreen({ logo, maker, notice, foot, links, support }) {
	if (logo) $('logo').src = logo;
	$('logo').hidden = !logo;
	$('logo').nextElementSibling.hidden = !!logo;
	$('maker').src = maker || 'moonster.svg';
	$('foot_text').textContent = foot || FOOT;
	$('links').replaceChildren(...links.map((link) => el('button', { type: 'button', className: 'link', textContent: link.text, onclick: openLink(link.url) })));
	$('support_open').hidden = !support;
	const [text, more] = $('notice').children;
	text.textContent = notice.text;
	more.hidden = !notice.url;
	more.onclick = openLink(notice.url);
	$('notice').hidden = !notice.text;
}

/* ---------- 찾을 말 ---------- */

const active = () => words.filter((w) => w.on).map((w) => w.text);

function drawWords() {
	$('words_text').textContent = $('words_text').title = active().join(', ') || '고른 말이 없어요';
	$('words').replaceChildren(...words.map((word) => {
		const toggle = el('button', { type: 'button', textContent: word.text, onclick: () => setWords(words.map((w) => (w === word ? { ...w, on: !w.on } : w))) });
		toggle.setAttribute('aria-pressed', word.on);
		const chip = el('span', { className: 'chip' + (word.on ? ' on' : '') }, toggle);
		if (!BASIC.includes(word.text)) {
			const remove = el('button', { type: 'button', textContent: '×', onclick: () => setWords(words.filter((w) => w !== word)) });
			remove.setAttribute('aria-label', word.text + ' 지우기');
			chip.append(remove);
		}
		return chip;
	}));
}

async function setWords(next) {
	if (doc?.found) remember();
	words = next;
	write('words', words);
	drawWords();
	if (doc?.found) await search();
}

$('add').onsubmit = async (event) => {
	event.preventDefault();
	const input = $('add').querySelector('input');
	const text = input.value.trim();
	input.value = '';
	if (!text) return;
	if (!/[\p{L}\p{N}]/u.test(text)) return toast('한글이나 숫자로 적어 주세요.');
	const count = doc.items.length;
	const same = words.find((w) => w.text === text);
	await setWords(same ? words.map((w) => (w === same ? { ...w, on: true } : w)) : [...words, { text, on: true }]);
	if (doc?.found && doc.items.length === count) toast("영상에서 '" + text + "'을(를) 찾지 못했어요.");
};

function editWords(on) {
	editing = on;
	drawSteps();
	(on ? $('add').querySelector('input') : $('words_open')).focus();
}
$('words_open').onclick = () => editWords(true);
$('words_close').onclick = () => editWords(false);

/* ---------- 영상 열기 ---------- */

function drawRecent() {
	$('recent_clear').hidden = !recent.length;
	$('recent').replaceChildren(...(recent.length ? recent.map((r, i) => {
		const remove = el('button', { type: 'button', className: 'remove', textContent: '×', title: '목록에서만 지워요. 영상 파일은 그대로 있어요.', onclick: () => {
			setRecent(recent.filter((x) => x !== r));
			($('recent').querySelectorAll('.remove')[Math.min(i, recent.length - 1)] || $('recent_title')).focus();
		} });
		remove.setAttribute('aria-label', r.name + ' 목록에서 지우기');
		return el('div', {}, el('button', { type: 'button', title: r.path, onclick: () => openVideo(r.path) },
			el('span', { textContent: r.name }), el('span', { className: 'sub number', textContent: clock(r.duration) })), remove);
	}) : [el('p', { className: 'sub', textContent: '최근에 연 영상이 없어요.' })]));
}

// 목록만 바꾼다. 영상 파일은 건드리지 않는다
function setRecent(next) {
	recent = next;
	write('recent', recent);
	drawRecent();
}
$('recent_clear').onclick = () => { setRecent([]); $('recent_title').focus(); };

const STAGES = { audio: '영상에서 소리를 꺼내는 중', speech: '말을 알아듣는 중', pick: '자를 곳을 고르는 중' };
function working(stage, percent) {
	$('work_text').textContent = STAGES[stage];
	$('work_pct').textContent = percent + '%';
	bar('work_bar', percent);
}

// 넣은 영상을 원본 그대로 보여 준다. 자를 곳은 '자를 곳 찾기'를 눌러야 찾는다
let asking = 0;
async function openVideo(path) {
	if (!opened || analyzing || view !== 'home' || $('save').open) return;
	if (!VIDEO.test(path)) return toast('열 수 없는 파일이에요. mp4, mov, avi, mkv 영상을 골라 주세요.');
	const turn = ++asking;
	try {
		const info = await invoke('open_video', { path });
		if (turn !== asking || analyzing) return;
		if (doc?.found) before = doc;
		doc = { path, name: path.split(/[\\/]/).pop(), ...info, found: false, wave: [], lines: [], hits: [], chosen: {}, manual: [], history: [], items: [], cuts: [], volume: 100, out: null };
	} catch (message) {
		if (turn === asking && message) toast(message);
		return;
	}
	editing = false;
	loadPreview();
	if (!opened) return;
	show('home');
	$('find_title').focus();
	if (!doc.has_audio) toast('소리가 없는 영상이에요. 자를 곳은 찾기를 누른 뒤 직접 고를 수 있어요.');
}

// 로고: 첫 화면으로. 하던 영상은 다른 영상에서 자를 곳을 찾기 전까지 남겨 둔다
$('first').onclick = () => {
	if (analyzing) return toast("자를 곳을 찾고 있어요. 첫 화면으로 가려면 먼저 '그만두기'를 눌러 주세요.");
	asking++;
	if (doc.found || !before) before = doc;
	doc = null;
	editing = false;
	video.removeAttribute('src');
	video.load();
	show('home');
	$('pick').focus();
};

for (const back of document.querySelectorAll('[data-back]')) back.onclick = () => {
	asking++;
	doc = before;
	before = null;
	editing = false;
	loadPreview();
	show('home');
	$(doc.found ? 'result_title' : 'find_title').focus();
};

async function analyze() {
	if (!doc || doc.found || analyzing) return;
	const { path, name, duration } = doc;
	asking++;
	analyzing = true;
	working('audio', 0);
	drawSteps();
	$('work_stop').focus();
	try {
		Object.assign(doc, await invoke('analyze', { path, triggers: active() }), { found: true });
		before = null;
		setRecent([{ path, name, duration }, ...recent.filter((r) => r.path !== path)].slice(0, 5));
	} catch (message) {
		if (message && opened) toast(message);
	}
	analyzing = false;
	if (!opened) return;
	refresh();
	editing = doc.found && !doc.items.length && doc.has_audio;
	drawSteps();
	$(doc.found ? 'result_title' : 'find').focus();
	// 한 장면만 보여 주던 영상은 이제 재생할 수 있게 만든다
	if (doc.found && !video.getAttribute('src')) makePreview();
	if (doc.found && !doc.has_audio) toast('소리가 없는 영상이에요. 자를 곳은 원본 줄에서 드래그해 주세요.');
}

async function pick() {
	const path = await invoke('pick_video').catch(() => null);
	if (path) openVideo(path);
}
$('pick').onclick = pick;
$('open_other').onclick = pick;
$('find').onclick = analyze;
$('work_stop').onclick = () => invoke('cancel');

/* ---------- 미리보기 ---------- */

let previewTry = 0;            // 0: 원본, 1: 가벼운 미리보기로 바꿈

function loadPreview() {
	previewTry = 0;
	stopAt = null;
	setView(!doc.cuts.length);
	drawTimeline();
	$('play').disabled = false;
	$('preview_note').className = 'screen-note';
	$('preview_note').hidden = $('frame').hidden = true;
	$('frame').removeAttribute('src');
	video.src = convertFileSrc(doc.path);
	video.load();
}

// 바로 재생되지 않는 영상(avi, 일부 mkv·mov)은 자를 곳을 찾기 전에는 한 장면만 꺼내 보여 준다
async function showFrame() {
	const owner = doc;
	video.removeAttribute('src');
	$('play').disabled = true;
	$('preview_note').textContent = '장면을 꺼내고 있어요';
	$('preview_note').hidden = false;
	const image = await invoke('video_frame', { path: owner.path, at: owner.duration / 10 }).catch(() => null);
	if (doc !== owner) return;
	if (image) {
		$('frame').src = convertFileSrc(image) + '?' + Date.now();
		$('frame').hidden = false;
	}
	if (previewTry) return;
	$('preview_note').className = 'screen-note' + (image ? ' low' : '');
	$('preview_note').textContent = image ? '바로 재생되지 않는 영상이라 한 장면만 보여 드려요' : '이 영상은 미리 볼 수 없어요. 파일 이름과 길이를 확인해 주세요.';
}

async function makePreview() {
	if (previewTry || !doc) return;
	previewTry = 1;
	const owner = doc;
	video.removeAttribute('src');
	$('preview_note').className = 'screen-note';
	$('preview_note').textContent = '미리보기를 만들고 있어요. 자를 곳은 지금도 고칠 수 있어요.';
	$('preview_note').hidden = false;
	try {
		const path = await invoke('make_preview', { path: doc.path });
		if (doc !== owner) return;
		$('play').disabled = false;
		$('preview_note').hidden = $('frame').hidden = true;
		video.src = convertFileSrc(path) + '?' + Date.now();
	} catch {
		if (doc === owner) $('preview_note').textContent = '이 영상은 미리 볼 수 없어요. 자르기와 저장은 할 수 있어요.';
	}
}

video.onerror = () => {
	if (!doc || !video.getAttribute('src')) return;
	if (previewTry) {
		$('preview_note').textContent = '이 영상은 미리 볼 수 없어요. 자르기와 저장은 할 수 있어요.';
		$('preview_note').hidden = false;
	} else if (doc.found) makePreview();
	else showFrame();
};
// 소리만 나오고 화면이 없는 경우 (HEVC 를 못 여는 PC)
video.onloadedmetadata = () => { if (!video.videoWidth) video.onerror(); else drawHead(); };

const PLAY = 'M5 2.5v15L17.5 10z';
const PAUSE = 'M4 3h4v14H4zM12 3h4v14h-4z';
video.onplay = video.onpause = () => {
	$('play').setAttribute('aria-label', video.paused ? '재생' : '멈추기');
	$('play').querySelector('path').setAttribute('d', video.paused ? PLAY : PAUSE);
	if (!video.paused) requestAnimationFrame(follow);
};
video.ontimeupdate = video.onseeked = drawHead;

function setView(next) {
	whole = next;
	$('view_whole').setAttribute('aria-pressed', whole);
	$('view_result').setAttribute('aria-pressed', !whole);
}
$('view_whole').onclick = () => { setView(true); drawHead(); };
$('view_result').onclick = () => { setView(false); drawHead(); };

function follow() {
	if (video.paused) return;
	if (stopAt !== null && video.currentTime >= stopAt) return video.pause();
	if (!whole) {
		const cut = doc.cuts.find((c) => video.currentTime >= c.start && video.currentTime < c.end - 0.03);
		if (cut) {
			if (cut.end >= doc.duration - 0.05) video.pause();
			else video.currentTime = cut.end;
		}
	}
	drawHead();
	requestAnimationFrame(follow);
}

function drawHead() {
	if (!doc) return;
	const now = video.currentTime || 0;
	$('clock').textContent = whole ? clock(now) + ' / ' + clock(doc.duration) : clock(outTime(now, doc.cuts)) + ' / ' + clock(outTime(doc.duration, doc.cuts));
	$('head').style.left = left(Math.min(now, doc.duration));
	$('result_head').style.left = left(outTime(Math.min(now, doc.duration), doc.cuts));
	const item = doc.items.find((x) => !x.manual && now >= x.start && now < x.end);
	const cut = whole && doc.items.find((x) => x.state === 'cut' && now >= x.start && now < x.end);
	$('cutting').hidden = !cut;
	if (cut) $('cutting_text').textContent = '잘릴 부분: ' + cut.name;
	$('said').hidden = !item || !!cut;
	if (item) {
		$('said').textContent = item.said;
		$('said').className = 'said' + (item.state === 'cut' ? ' cut' : '');
	}
}

function toggle() {
	if (!video.getAttribute('src')) return;
	stopAt = null;
	if (video.paused) video.play().catch(() => {});
	else video.pause();
}
$('play').onclick = toggle;

/* ---------- 자를 곳 ---------- */

function remember() {
	doc.history.push({ words, chosen: { ...doc.chosen }, manual: [...doc.manual] });
	if (doc.history.length > 100) doc.history.shift();
}

async function search() {
	const owner = doc;
	const hits = await invoke('find', { triggers: active() }).catch((message) => { toast(message); return null; });
	if (hits && doc === owner) {
		doc.hits = hits;
		refresh();
	}
}

$('undo').onclick = async () => {
	const last = doc.history.pop();
	if (!last) return;
	doc.chosen = last.chosen;
	doc.manual = last.manual;
	if (last.words !== words) {
		words = last.words;
		write('words', words);
		drawWords();
		await search();
	} else refresh();
};

function flip(...items) {
	remember();
	for (const item of items) {
		if (item.manual) doc.manual = doc.manual.filter((m) => m.id !== item.id);
		else doc.chosen[item.id] = item.state === 'cut' ? 'keep' : 'cut';
	}
	refresh();
}

// 찾은 곳의 앞뒤만 재생한다
function playAround(item) {
	seek(Math.max(0, item.start - 1.5));
	if (!video.getAttribute('src')) return;
	stopAt = Math.min(doc.duration, item.end + 1.5);
	video.play().catch(() => {});
}

function seek(time) {
	stopAt = null;
	video.currentTime = time;
	drawHead();
}

function refresh() {
	const had = !doc.cuts.length;
	doc.items = itemsOf(doc.hits, doc.lines, doc.chosen, doc.manual);
	doc.cuts = cutsOf(doc.items);
	drawRows();
	drawTimeline();
	// 잘린 곳이 있을 때만 수정본이 있다
	const none = !doc.cuts.length;
	if (none !== had) setView(none);
	drawSave();
	drawHead();
	$('undo').disabled = !doc.history.length;
}

// 잘린 곳이 없으면 소리 크기만 바꿔 저장할 수 있다
function drawSave() {
	const none = !doc.cuts.length;
	$('save_open').disabled = outTime(doc.duration, doc.cuts) < 0.1 || (none && !doc.has_audio);
	$('save_open').className = 'btn go ' + (none ? 'soft' : 'main');
	$('save_open').textContent = none ? '소리만 바꿔 저장' : '영상 저장';
}

function drawRows() {
	const label = { cut: '되살리기', maybe: '자르기', keep: '자르기' };
	const tag = { cut: '잘림', maybe: '확인', keep: '남김' };
	const maybes = doc.items.filter((x) => x.state === 'maybe');
	$('maybe_count').textContent = maybes.length ? maybes.length + '곳은 확인해 주세요' : '';
	const focus = document.activeElement?.dataset?.item;
	$('rows').replaceChildren(...[...maybes, ...doc.items.filter((x) => x.state !== 'maybe')].map((item) => {
		const at = el('button', { type: 'button', className: 'at number', textContent: clock(item.start), title: '이 곳만 재생', onclick: () => playAround(item) });
		at.setAttribute('aria-label', item.no + '번, ' + clock(item.start) + ' ' + item.name + ', 이 곳만 재생');
		const state = el('button', { type: 'button', className: 'state', textContent: label[item.state], onclick: () => flip(item) });
		state.dataset.item = item.id;
		state.setAttribute('aria-label', item.no + '번, ' + clock(item.start) + ' ' + item.name + (item.state === 'cut' ? ', 잘림. 눌러서 남기기' : ', 눌러서 자르기'));
		const row = el('div', { className: 'item ' + item.state, onmouseenter: () => spot(item), onmouseleave: () => spot(null) }, el('span', { className: 'no ' + item.state, textContent: item.no }), at, el('div', { className: 'text' }, el('strong', { textContent: item.name }), el('span', { className: 'tag', textContent: tag[item.state] }), el('span', { className: 'said-text', textContent: item.said, title: item.said })), state);
		row.addEventListener('focusin', () => spot(item));
		row.addEventListener('focusout', () => spot(null));
		row.dataset.no = item.no;
		return row;
	}));
	$('none').hidden = !!doc.items.length;
	$('rows').hidden = !doc.items.length;
	if (focus) $('rows').querySelector('[data-item="' + CSS.escape(focus) + '"]')?.focus();
}

// 고른 곳을 목록과 띠에서 함께 표시한다
function spot(item) {
	$('spot').hidden = !item;
	if (item) {
		$('spot').style.left = left(item.start);
		$('spot').style.width = left(item.end - item.start);
	}
	for (const mark of $('marks').children) mark.classList.toggle('hot', mark.item === item);
	for (const row of $('rows').children) row.classList.toggle('hot', !!item && row.dataset.no === String(item.no));
}

const left = (time) => (time / doc.duration) * 100 + '%';

function wave(start, end) {
	const count = doc.wave.length;
	let d = '';
	for (let i = Math.floor((start / doc.duration) * count); i < Math.ceil((end / doc.duration) * count); i++) {
		const x = ((((i + 0.5) * doc.duration) / count - start) / (end - start)) * 100;
		if (x < 0 || x > 100) continue;
		const h = 2 + doc.wave[i] * 27;
		d += 'M' + x.toFixed(2) + ' ' + (32 - h).toFixed(1) + 'V' + (32 + h).toFixed(1);
	}
	return d;
}

function pieceBox(p, at) {
	const box = el('div', { className: 'piece ' + p.kind });
	box.piece = p;
	box.style.left = left(at);
	box.style.width = 'max(2px, calc(' + left(p.end - p.start) + ' - 1px))';
	box.innerHTML = '<svg viewBox="0 0 100 64" preserveAspectRatio="none" aria-hidden="true"><path fill="none" stroke="currentColor" stroke-width="2" vector-effect="non-scaling-stroke" d="' + wave(p.start, p.end) + '"/></svg>';
	return box;
}

function drawTimeline() {
	const pieces = piecesOf(doc.items, doc.duration);
	$('pieces').replaceChildren(...pieces.map((p) => {
		const box = pieceBox(p, p.start);
		if (p.kind === 'cut') box.title = '오른쪽 클릭하면 되살릴 수 있어요';
		// 잘린 조각은 종이처럼 기울여 떨어뜨린다. 긴 조각은 띠 밖으로 나가지 않게 덜 기울인다
		if (p.kind === 'cut') box.style.rotate = Math.min(8, 500 / (((p.end - p.start) / doc.duration) * track.clientWidth)) + 'deg';
		return box;
	}));
	// 번호가 겹치면 앞의 것만 보인다. 고르면 가려진 번호도 보인다
	let edge = -Infinity;
	$('marks').replaceChildren(...doc.items.map((item) => {
		const mark = el('span', { className: 'no ' + item.state, textContent: item.no });
		const at = (((item.start + item.end) / 2) / doc.duration) * track.clientWidth;
		mark.item = item;
		mark.style.left = Math.max(11, Math.min(track.clientWidth - 11, at)) + 'px';
		if (at < edge) mark.classList.add('under');
		else edge = at + 23;
		return mark;
	}));
	$('ticks').replaceChildren(...ticksOf(doc.duration).map((t) => {
		const mark = el('span', { textContent: clock(t) });
		mark.style.left = left(t);
		return mark;
	}));
	const lost = doc.duration - outTime(doc.duration, doc.cuts);
	drawResult(pieces, lost);
	$('whole_length').textContent = clock(doc.duration);
	$('cut_text').textContent = lost ? doc.cuts.length + '곳, ' + Math.max(1, Math.round(lost)) + '초를 잘라냈어요' : doc.items.length ? '아직 자른 곳이 없어요' : '';
}
// 수정본 줄: 잘린 곳을 빼고 이어 붙인 모습. 눈금은 원본 줄과 같아서 줄어든 만큼 짧다
function drawResult(pieces, lost) {
	const none = !doc.cuts.length;
	const end = doc.duration - lost;
	$('view_result').disabled = none;
	$('result').classList.toggle('empty', none);
	$('result_length').textContent = none ? '없음' : clock(end);
	$('result_pieces').replaceChildren(...(none ? [] : pieces.filter((p) => p.kind !== 'cut').map((p) => pieceBox(p, outTime(p.start, doc.cuts)))));
	if (!none) {
		for (const cut of doc.cuts) {
			const at = outTime(cut.start, doc.cuts);
			if (at < 0.05 || at > end - 0.05) continue;
			const seam = el('i', { className: 'seam' });
			seam.style.left = left(at);
			$('result_pieces').append(seam);
		}
	}
	$('rest').style.left = none ? 0 : left(end);
	const wide = (lost / doc.duration) * $('result').clientWidth > 116;
	$('rest').textContent = none ? '자른 곳이 생기면 여기에 수정본이 나와요' : wide ? Math.max(1, Math.round(lost)) + '초 줄었어요' : '';
}

window.addEventListener('resize', () => { if (view === 'home' && doc) drawTimeline(); });

let drag = null;
const timeAt = (event) => {
	const box = track.getBoundingClientRect();
	return Math.max(0, Math.min(1, (event.clientX - box.left) / box.width)) * doc.duration;
};
const isDrag = (event) => drag && doc.found && Math.abs(event.clientX - drag.x) > 5;
track.onpointerdown = (event) => {
	if (event.button) return;
	track.setPointerCapture(event.pointerId);
	drag = { x: event.clientX, time: timeAt(event) };
};
// 띠에 마우스를 올린 곳의 항목
const itemAt = (event) => {
	const piece = event.target.closest('.piece')?.piece;
	const time = piece && piece.kind !== 'keep' ? Math.max(piece.start, Math.min(piece.end - 0.001, timeAt(event))) : timeAt(event);
	return event.target.item || doc.items.find((x) => time >= x.start && time < x.end) || null;
};
track.onpointerleave = () => spot(null);
track.onpointermove = (event) => {
	if (!drag && doc.found) {
		const item = itemAt(event);
		spot(item);
		if (item) $('rows').querySelector('[data-no="' + item.no + '"]')?.scrollIntoView({ block: 'nearest' });
	}
	$('drag').hidden = !isDrag(event);
	if (!isDrag(event)) return;
	const time = timeAt(event);
	$('drag').style.left = left(Math.min(time, drag.time));
	$('drag').style.width = left(Math.abs(time - drag.time));
};
track.onpointercancel = () => { drag = null; $('drag').hidden = true; };
track.onpointerup = (event) => {
	if (!drag) return;
	const time = timeAt(event);
	const [start, end] = [Math.min(time, drag.time), Math.max(time, drag.time)];
	const dragged = isDrag(event);
	track.onpointercancel();
	if (!dragged) {
		setView(true);
		return seek(time);
	}
	remember();
	doc.manual = [...doc.manual, { id: 'm' + Date.now(), start, end }];
	refresh();
};

$('result').onclick = (event) => {
	if (!doc.cuts.length) return;
	const box = $('result').getBoundingClientRect();
	const time = ((event.clientX - box.left) / box.width) * doc.duration;
	setView(false);
	seek(Math.min(doc.duration, inTime(Math.max(0, Math.min(time, outTime(doc.duration, doc.cuts) - 0.05)), doc.cuts)));
};

// 띠의 조각을 오른쪽 클릭하면 되살리기(잘린 곳) 또는 자르기(확인할 곳, 남긴 곳)
const menu = $('menu');
const closeMenu = () => { menu.hidden = true; };
track.addEventListener('contextmenu', (event) => {
	closeMenu();
	if (!doc.found) return;
	const piece = event.target.closest('.piece')?.piece;
	const one = itemAt(event);
	// 겹쳐서 한 조각이 된 곳은 함께 되살린다. 번호를 누르면 그 번호만
	const items = piece && piece.kind !== 'keep'
		? doc.items.filter((x) => x.state === piece.kind && x.start < piece.end && x.end > piece.start)
		: one ? [one] : [];
	if (!items.length) return;
	$('menu_flip').textContent = items.map((x) => x.no + '번').join(', ') + (items[0].state === 'cut' ? ' 되살리기' : ' 자르기');
	$('menu_flip').onclick = () => { closeMenu(); flip(...items); };
	$('menu_play').onclick = () => { closeMenu(); playAround({ start: items[0].start, end: Math.max(...items.map((x) => x.end)) }); };
	menu.hidden = false;
	menu.style.left = Math.min(event.clientX, innerWidth - menu.offsetWidth - 8) + 'px';
	menu.style.top = Math.min(event.clientY, innerHeight - menu.offsetHeight - 8) + 'px';
	$('menu_flip').focus();
});
document.addEventListener('pointerdown', (event) => { if (!menu.contains(event.target)) closeMenu(); });
window.addEventListener('blur', closeMenu);
window.addEventListener('resize', closeMenu);
menu.onkeydown = (event) => {
	event.stopPropagation();
	if (event.code === 'Escape' || event.code === 'Tab') closeMenu();
	if (event.code === 'ArrowUp' || event.code === 'ArrowDown') (document.activeElement === $('menu_flip') ? $('menu_play') : $('menu_flip')).focus();
};

/* ---------- 저장 ---------- */

const dialog = $('save');
const part = (name) => { for (const id of ['save_ask', 'save_work', 'save_done']) $(id).hidden = id !== name; };

function drawVolume() {
	$('volume').value = doc.volume;
	$('volume_text').textContent = doc.volume === 100 ? '원래 소리 그대로' : doc.volume ? '원래의 ' + doc.volume + '%' : '소리 없음';
}
$('volume').oninput = () => {
	doc.volume = Number($('volume').value);
	$('save_error').hidden = true;
	drawVolume();
};

$('save_open').onclick = async () => {
	video.pause();
	doc.out = doc.out || (await invoke('default_output', { path: doc.path }));
	$('save_title').textContent = (doc.cuts.length ? '수정본 ' + $('result_length').textContent : '영상') + ' 저장하기';
	$('save_name').value = doc.out.name;
	$('save_dir').textContent = doc.out.dir;
	$('save_error').hidden = true;
	$('volume_box').hidden = !doc.has_audio;
	$('volume_box').open = !doc.cuts.length || doc.volume !== 100;
	drawVolume();
	part('save_ask');
	dialog.showModal();
};
$('save_pick').onclick = async () => {
	const dir = await invoke('pick_folder', { dir: doc.out.dir }).catch(() => null);
	if (dir) {
		doc.out.dir = dir;
		$('save_dir').textContent = dir;
	}
};
$('save_cancel').onclick = $('done_back').onclick = () => dialog.close();
$('save_ask').onsubmit = async (event) => {
	event.preventDefault();
	if (!doc.cuts.length && doc.volume === 100) {
		$('save_error').textContent = doc.has_audio ? '바뀐 것이 없어요. 소리 크기를 바꾸거나, 취소하고 자를 곳을 골라 주세요.' : '바뀐 것이 없어요. 취소하고 자를 곳을 골라 주세요.';
		$('save_error').hidden = false;
		$('save_error').scrollIntoView({ block: 'nearest' });
		return;
	}
	const mode = dialog.querySelector('[name=mode]:checked').value;
	doc.out.name = $('save_name').value.trim().replace(/\.mp4$/i, '');
	const args = { path: doc.path, dir: doc.out.dir, name: doc.out.name, cuts: doc.cuts, mode, volume: doc.volume / 100, overwrite: doc.out.overwrite === doc.out.dir + '/' + doc.out.name };
	bar('save_bar', 0);
	$('save_pct').textContent = '0%';
	part('save_work');
	try {
		const done = await invoke('export', args);
		$('done_name').textContent = done.name;
		$('done_text').textContent = clock(done.duration) + ', ' + doc.out.dir + (done.mode === mode ? '' : ' (이 영상은 빠르게 저장할 수 없어서 정확하게 저장했어요)');
		doc.saved = done.path;
		doc.out = null;
		part('save_done');
		$('save_done').querySelector('.title').focus();
	} catch (message) {
		part('save_ask');
		if (message === 'exists') {
			doc.out.overwrite = doc.out.dir + '/' + doc.out.name;
			message = '같은 이름의 영상이 있어요. 바꾸려면 저장을 한 번 더 누르고, 아니면 이름을 고쳐 주세요.';
		}
		$('save_error').textContent = message;
		$('save_error').hidden = !message;
	}
	if (!opened) dialog.close();
};
$('save_stop').onclick = () => invoke('cancel');
dialog.oncancel = (event) => { if (!$('save_work').hidden) event.preventDefault(); };
$('done_folder').onclick = () => invoke('reveal', { path: doc.saved }).catch(toast);
$('done_next').onclick = () => { dialog.close(); doc = null; video.removeAttribute('src'); show('home'); $('pick').focus(); };

/* ---------- 후원, 키보드, 끌어다 놓기 ---------- */

$('support_open').onclick = () => $('support').showModal();
$('support_close').onclick = () => $('support').close();

document.addEventListener('keydown', (event) => {
	if (view !== 'home' || !doc || dialog.open || $('support').open || event.target.closest('input:not([type=checkbox],[type=range])')) return;
	// 스페이스는 늘 재생. 방금 누른 단추가 다시 눌리지 않게 (단추는 Enter 로)
	if (event.code === 'Space') { event.preventDefault(); if (!event.repeat) toggle(); }
	if (event.target.closest('input')) return;
	if (event.code === 'ArrowLeft') seek(Math.max(0, video.currentTime - 3));
	if (event.code === 'ArrowRight') seek(Math.min(doc.duration, video.currentTime + 3));
	if (event.code === 'KeyZ' && event.ctrlKey && doc.found) $('undo').click();
});
document.addEventListener('contextmenu', (event) => event.preventDefault());

const canDrop = () => opened && view === 'home' && !analyzing && !dialog.open;
listen('tauri://drag-enter', () => { $('dropping').hidden = !canDrop(); });
listen('tauri://drag-leave', () => { $('dropping').hidden = true; });
listen('tauri://drag-drop', ({ payload }) => {
	$('dropping').hidden = true;
	if (canDrop() && payload.paths.length) openVideo(payload.paths[0]);
});

/* ---------- 시작 ---------- */

listen('screen', ({ payload }) => drawScreen(payload));
listen('access', ({ payload }) => access(payload));
listen('progress', ({ payload: { job, stage, percent, text } }) => {
	if (job === 'engine') { bar('engine_bar', percent); $('engine_text').textContent = text; }
	if (job === 'analyze') working(stage, percent);
	if (job === 'export') { bar('save_bar', percent); $('save_pct').textContent = percent + '%'; }
});
show('wait');
invoke('version').then((version) => { $('version').textContent = version; });
invoke('screen').then(drawScreen);
invoke('access').then(access);
