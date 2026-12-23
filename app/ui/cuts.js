// 자를 곳 계산 (화면과 떼어 두어 따로 테스트)

/** 초 → 3:24, 1:02:03 */
export function clock(seconds) {
	const s = Math.max(0, Math.round(seconds));
	const h = Math.floor(s / 3600);
	const m = Math.floor(s / 60) % 60;
	return (h ? h + ':' + String(m).padStart(2, '0') : m) + ':' + String(s % 60).padStart(2, '0');
}

/** 잘린 항목을 겹친 것끼리 이어 [{start, end}] 로 */
export function cutsOf(items) {
	const out = [];
	for (const item of items.filter((x) => x.state === 'cut').sort((a, b) => a.start - b.start)) {
		const last = out[out.length - 1];
		if (last && item.start <= last.end) last.end = Math.max(last.end, item.end);
		else out.push({ start: item.start, end: item.end });
	}
	return out;
}

/** 원본의 시각이 수정본에서는 몇 초인지 (잘린 곳 안이면 자른 지점) */
export function outTime(time, cuts) {
	return time - cuts.reduce((sum, c) => sum + Math.max(0, Math.min(time, c.end) - c.start), 0);
}

/** 수정본의 시각이 원본에서는 몇 초인지. 이어 붙인 자리는 잘린 곳 뒤 */
export function inTime(time, cuts) {
	for (const c of cuts) if (time >= c.start) time += c.end - c.start;
	return time;
}

/** 타임라인 조각: 남길 곳, 잘린 곳, 확인할 곳 */
export function piecesOf(items, duration) {
	const cuts = cutsOf(items);
	const maybes = items.filter((x) => x.state === 'maybe' && !cuts.some((c) => c.start < x.end && c.end > x.start));
	const marks = [...cuts.map((c) => ({ ...c, kind: 'cut' })), ...maybes.map((x) => ({ start: x.start, end: x.end, kind: 'maybe' }))].sort((a, b) => a.start - b.start);
	const out = [];
	let at = 0;
	for (const mark of marks) {
		if (mark.start > at) out.push({ start: at, end: mark.start, kind: 'keep' });
		out.push({ ...mark, start: Math.max(at, mark.start) });
		at = Math.max(at, mark.end);
	}
	if (at < duration) out.push({ start: at, end: duration, kind: 'keep' });
	return out;
}

/** 엔진이 찾은 곳 + 사용자가 바꾼 상태 + 직접 자른 곳 */
export function itemsOf(hits, lines, chosen, manual) {
	const found = hits.map((h) => {
		const id = h.first + '-' + h.last;
		return { id, start: h.start, end: h.end, name: h.trigger, said: lines[h.line] || '', state: chosen[id] || (h.sure ? 'cut' : 'maybe') };
	});
	const mine = manual.map((m) => ({ id: m.id, start: m.start, end: m.end, name: '직접 자름', said: clock(m.start) + '부터 ' + (m.end - m.start).toFixed(1) + '초', state: 'cut', manual: true }));
	// 번호는 시간 순서. 목록과 띠에 같은 번호를 쓴다
	return [...found, ...mine].sort((a, b) => a.start - b.start).map((item, i) => ({ ...item, no: i + 1 }));
}

/** 눈금 간격: 칸이 8개를 넘지 않게 */
export function ticksOf(duration) {
	const step = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600].find((s) => duration / s <= 8) || 7200;
	const out = [];
	for (let t = 0; t < duration * 0.97; t += step) out.push(t);
	return out;
}
