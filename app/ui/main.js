import { clock, cutsOf, outTime, piecesOf, itemsOf, ticksOf } from './cuts.js';

const { invoke, convertFileSrc } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);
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
let doc = null;                // 열린 영상
let candidate = null;          // 맞는지 확인하고 있는 영상 (아직 자를 곳을 찾지 않음)
let analyzing = false;
let whole = false;             // 원본을 보는 중 (아니면 잘린 곳을 뺀 완성본)
let stopAt = null;             // 한 곳만 들어 볼 때 멈출 시각
let updating = false;

/* ---------- 공통 ---------- */

function show(next) {
	view = next;
	for (const el of document.querySelectorAll('[data-view]')) el.hidden = !el.dataset.view.split(' ').includes(next);
	if (next !== 'edit') $('video').pause();
	if (next !== 'check') $('check_video').pause();
	if (next === 'open') { drawWords(); drawRecent(); }
}

// 하던 화면
const current = () => (analyzing ? 'work' : candidate ? 'check' : doc ? 'edit' : 'open');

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
	$('member').textContent = status.name + ' 님, ' + (status.offline ? '인터넷 없이 사용 중' : '회원 확인됨');
	if (first) enter();
}

async function enter() {
	if (await invoke('engine_ready')) show(current());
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
		if (opened) show(current());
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
	for (const box of document.querySelectorAll('[data-words]')) {
		box.replaceChildren(...words.map((word) => {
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
}

async function setWords(next) {
	if (doc && view === 'edit') remember();
	words = next;
	write('words', words);
	drawWords();
	if (doc && view === 'edit') await search();
}

for (const form of document.querySelectorAll('[data-add]')) {
	form.onsubmit = async (event) => {
		event.preventDefault();
		const input = form.querySelector('input');
		const text = input.value.trim();
		input.value = '';
		if (!text) return;
		if (!/[\p{L}\p{N}]/u.test(text)) return toast('한글이나 숫자로 적어 주세요.');
		const before = doc && doc.items.length;
		const same = words.find((w) => w.text === text);
		await setWords(same ? words.map((w) => (w === same ? { ...w, on: true } : w)) : [...words, { text, on: true }]);
		if (doc && view === 'edit' && doc.items.length === before) toast("영상에서 '" + text + "'을(를) 찾지 못했어요.");
	};
}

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

function drawFile(file) {
	$('file_name').textContent = file ? file.name : '';
	$('file_length').textContent = file ? '원본 ' + clock(file.duration) : '';
}

// 고른 영상이 맞는지 먼저 보여 준다. 자를 곳은 '자를 곳 찾기'를 눌러야 찾는다
let asking = 0;
async function openVideo(path) {
	if (!opened || view === 'work' || view === 'engine' || $('save').open) return;
	if (!VIDEO.test(path)) return toast('열 수 없는 파일이에요. mp4, mov, avi, mkv 영상을 골라 주세요.');
	const turn = ++asking;
	try {
		const info = await invoke('open_video', { path });
		if (turn !== asking || analyzing) return;
		candidate = { path, name: path.split(/[\\/]/).pop(), ...info };
	} catch (message) {
		if (turn === asking && message) toast(message);
		return;
	}
	$('check_name').textContent = candidate.name;
	$('check_info').textContent = '길이 ' + clock(candidate.duration) + (candidate.has_audio ? '' : ', 소리 없음');
	$('check_path').textContent = path.slice(0, -candidate.name.length - 1);
	$('check_note').hidden = $('check_image').hidden = true;
	checkVideo.hidden = false;
	checkVideo.src = convertFileSrc(path);
	if (!opened) return;
	show('check');
	$('check_title').focus();
}

function closeCheck() {
	asking++;
	candidate = null;
	checkVideo.removeAttribute('src');
	checkVideo.load();
	$('check_image').removeAttribute('src');
}

async function analyze() {
	if (!candidate || analyzing) return;
	const { path, name, duration } = candidate;
	analyzing = true;
	drawFile(candidate);
	working('audio', 0);
	show('work');
	try {
		const result = await invoke('analyze', { path, triggers: active() });
		analyzing = false;
		closeCheck();
		setRecent([{ path, name, duration }, ...recent.filter((r) => r.path !== path)].slice(0, 5));
		doc = { path, name, ...result, chosen: {}, manual: [], history: [], items: [], out: null };
		if (!opened) return;
		show('edit');
		setView(false);
		drawWords();
		loadPreview();
		refresh();
		if (!doc.has_audio) toast('소리가 없는 영상이에요. 자를 곳은 아래 띠에서 드래그해 주세요.');
	} catch (message) {
		analyzing = false;
		drawFile(doc);
		if (!opened) return;
		show('check');
		if (message) toast(message);
	}
}

// 바로 재생되지 않는 영상(avi, 일부 mkv·mov)은 한 장면만 꺼내 보여 준다
const checkVideo = $('check_video');
async function showFrame() {
	const owner = candidate;
	if (!owner || !checkVideo.getAttribute('src')) return;
	checkVideo.removeAttribute('src');
	checkVideo.hidden = true;
	$('check_note').textContent = '장면을 꺼내고 있어요';
	$('check_note').hidden = false;
	const image = await invoke('video_frame', { path: owner.path, at: owner.duration / 10 }).catch(() => null);
	if (candidate !== owner) return;
	$('check_note').hidden = !!image;
	$('check_image').hidden = !image;
	if (image) $('check_image').src = convertFileSrc(image) + '?' + Date.now();
	else $('check_note').textContent = '이 영상은 미리 볼 수 없어요. 파일 이름과 길이를 확인해 주세요.';
}
checkVideo.onerror = showFrame;
checkVideo.onloadedmetadata = () => { if (!checkVideo.videoWidth) showFrame(); };

async function pick() {
	const path = await invoke('pick_video').catch(() => null);
	if (path) openVideo(path);
}
$('pick').onclick = pick;
$('open_other').onclick = pick;
$('check_other').onclick = pick;
$('check_back').onclick = () => { closeCheck(); show(current()); };
$('check_go').onclick = analyze;
$('work_stop').onclick = () => invoke('cancel');

/* ---------- 미리보기 ---------- */

const video = $('video');
let previewTry = 0;            // 0: 원본, 1: 가벼운 미리보기로 바꿈

function loadPreview() {
	previewTry = 0;
	$('preview_note').hidden = true;
	video.src = convertFileSrc(doc.path);
	video.load();
}

async function makePreview() {
	if (previewTry || !doc) return;
	previewTry = 1;
	const owner = doc;
	video.removeAttribute('src');
	$('preview_note').textContent = '미리보기를 만들고 있어요. 자를 곳은 지금도 고칠 수 있어요.';
	$('preview_note').hidden = false;
	try {
		const path = await invoke('make_preview', { path: doc.path });
		if (doc !== owner) return;
		$('preview_note').hidden = true;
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
	} else makePreview();
};
// 소리만 나오고 화면이 없는 경우 (HEVC 를 못 여는 PC)
video.onloadedmetadata = () => { if (!video.videoWidth) makePreview(); };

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
	$('head').style.left = Math.min(100, (now / doc.duration) * 100) + '%';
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
$('volume').oninput = () => {
	$('volume_text').textContent = $('volume').value + '%';
	video.volume = Math.min(1, $('volume').value / 100);
};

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

function flip(item) {
	remember();
	if (item.manual) doc.manual = doc.manual.filter((m) => m.id !== item.id);
	else doc.chosen[item.id] = item.state === 'cut' ? 'keep' : 'cut';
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
	doc.items = itemsOf(doc.hits, doc.lines, doc.chosen, doc.manual);
	doc.cuts = cutsOf(doc.items);
	drawRows();
	drawTimeline();
	drawHead();
	$('undo').disabled = !doc.history.length;
}

function drawRows() {
	const label = { cut: '되살리기', maybe: '자르기', keep: '자르기' };
	const tag = { cut: '잘림', maybe: '확인', keep: '남김' };
	const maybes = doc.items.filter((x) => x.state === 'maybe');
	$('count').textContent = '찾은 곳 ' + doc.items.length;
	$('maybe_count').textContent = maybes.length ? maybes.length + '곳은 확인해 주세요' : '';
	const focus = document.activeElement?.dataset?.item;
	$('rows').replaceChildren(...[...maybes, ...doc.items.filter((x) => x.state !== 'maybe')].map((item) => {
		const at = el('button', { type: 'button', className: 'at number', textContent: clock(item.start), title: '이 곳만 재생', onclick: () => playAround(item) });
		at.setAttribute('aria-label', clock(item.start) + ' ' + item.name + ', 이 곳만 재생');
		const state = el('button', { type: 'button', className: 'state', textContent: label[item.state], onclick: () => flip(item) });
		state.dataset.item = item.id;
		state.setAttribute('aria-label', clock(item.start) + ' ' + item.name + (item.state === 'cut' ? ', 잘림. 눌러서 남기기' : ', 눌러서 자르기'));
		return el('div', { className: 'item ' + item.state }, at, el('div', { className: 'text' }, el('strong', { textContent: item.name }), el('span', { className: 'tag', textContent: tag[item.state] }), el('span', { className: 'said-text', textContent: item.said, title: item.said })), state);
	}));
	if (!doc.items.length) $('rows').append(el('p', { className: 'empty', textContent: '찾은 말이 없어요. 위에서 다른 말을 찾거나, 아래 띠에서 자를 곳을 드래그하세요.' }));
	if (focus) $('rows').querySelector('[data-item="' + CSS.escape(focus) + '"]')?.focus();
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

function drawTimeline() {
	$('pieces').replaceChildren(...piecesOf(doc.items, doc.duration).map((p) => {
		const box = el('div', { className: 'piece ' + p.kind });
		box.style.left = left(p.start);
		box.style.width = 'max(2px, calc(' + left(p.end - p.start) + ' - 1px))';
		box.innerHTML = '<svg viewBox="0 0 100 64" preserveAspectRatio="none" aria-hidden="true"><path fill="none" stroke="currentColor" stroke-width="2" vector-effect="non-scaling-stroke" d="' + wave(p.start, p.end) + '"/></svg>';
		return box;
	}));
	// 이름표가 겹치면 하나만 보인다. 확인할 곳이 먼저 (목록에는 모두 있음)
	$('tabs').replaceChildren(...doc.items.map((item) => {
		const tab = el('button', { type: 'button', className: item.state, textContent: item.name, title: '이 곳만 재생', onclick: () => playAround(item), tabIndex: -1 });
		tab.style.left = left(item.start);
		return tab;
	}));
	const shown = [];
	for (const tab of [...$('tabs').children].sort((a, b) => b.classList.contains('maybe') - a.classList.contains('maybe'))) {
		const from = tab.offsetLeft, to = from + tab.offsetWidth + 2;
		if (shown.some((s) => from < s.to && to > s.from)) tab.hidden = true;
		else shown.push({ from, to });
	}
	$('ticks').replaceChildren(...ticksOf(doc.duration).map((t) => {
		const mark = el('span', { textContent: clock(t) });
		mark.style.left = left(t);
		return mark;
	}));
	const lost = doc.duration - outTime(doc.duration, doc.cuts);
	$('out_length').textContent = $('result_length').textContent = clock(doc.duration - lost);
	$('whole_length').textContent = clock(doc.duration);
	$('cut_text').textContent = lost ? doc.cuts.length + '곳, ' + Math.max(1, Math.round(lost)) + '초를 잘라냈어요' : '아직 자른 곳이 없어요';
	$('save_open').disabled = doc.duration - lost < 0.1;
}
window.addEventListener('resize', () => { if (view === 'edit') drawTimeline(); });

let drag = null;
const track = $('track');
const timeAt = (event) => {
	const box = track.getBoundingClientRect();
	return Math.max(0, Math.min(1, (event.clientX - box.left) / box.width)) * doc.duration;
};
const isDrag = (event) => drag && Math.abs(event.clientX - drag.x) > 5;
track.onpointerdown = (event) => {
	if (event.button) return;
	track.setPointerCapture(event.pointerId);
	drag = { x: event.clientX, time: timeAt(event) };
};
track.onpointermove = (event) => {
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
	if (!dragged) return seek(time);
	remember();
	doc.manual = [...doc.manual, { id: 'm' + Date.now(), start, end }];
	refresh();
};

/* ---------- 저장 ---------- */

const dialog = $('save');
const part = (name) => { for (const id of ['save_ask', 'save_work', 'save_done']) $(id).hidden = id !== name; };

$('save_open').onclick = async () => {
	video.pause();
	doc.out = doc.out || (await invoke('default_output', { path: doc.path }));
	$('save_title').textContent = '완성 영상 ' + $('out_length').textContent + ' 저장하기';
	$('save_name').value = doc.out.name;
	$('save_dir').textContent = doc.out.dir;
	$('save_error').hidden = true;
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
	const mode = dialog.querySelector('[name=mode]:checked').value;
	doc.out.name = $('save_name').value.trim().replace(/\.mp4$/i, '');
	const args = { path: doc.path, dir: doc.out.dir, name: doc.out.name, cuts: doc.cuts, mode, volume: $('volume').value / 100, overwrite: doc.out.overwrite === doc.out.dir + '/' + doc.out.name };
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
$('done_next').onclick = () => { dialog.close(); doc = null; video.removeAttribute('src'); show('open'); };

/* ---------- 후원, 키보드, 끌어다 놓기 ---------- */

$('support_open').onclick = () => $('support').showModal();
$('support_close').onclick = () => $('support').close();

document.addEventListener('keydown', (event) => {
	if (view !== 'edit' || dialog.open || $('support').open || event.target.closest('input:not([type=checkbox],[type=range])')) return;
	// 스페이스는 늘 재생. 방금 누른 단추가 다시 눌리지 않게 (단추는 Enter 로)
	if (event.code === 'Space') { event.preventDefault(); if (!event.repeat) toggle(); }
	if (event.target.closest('input')) return;
	if (event.code === 'ArrowLeft') seek(Math.max(0, video.currentTime - 3));
	if (event.code === 'ArrowRight') seek(Math.min(doc.duration, video.currentTime + 3));
	if (event.code === 'KeyZ' && event.ctrlKey) $('undo').click();
});
document.addEventListener('contextmenu', (event) => event.preventDefault());

const canDrop = () => opened && ['open', 'check', 'edit'].includes(view) && !dialog.open;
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
