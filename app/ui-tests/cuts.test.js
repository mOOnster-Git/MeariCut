import test from 'node:test';
import assert from 'node:assert/strict';
import { clock, cutsOf, inTime, itemsOf, outTime, piecesOf, ticksOf } from '../ui/cuts.js';

const item = (start, end, state = 'cut') => ({ start, end, state });

test('시간 표시', () => {
	assert.equal(clock(0), '0:00');
	assert.equal(clock(204.4), '3:24');
	assert.equal(clock(59.6), '1:00');
	assert.equal(clock(3723), '1:02:03');
});

test('겹친 구간은 하나로 잇고, 남긴 곳과 확인할 곳은 자르지 않는다', () => {
	assert.deepEqual(cutsOf([item(5, 7), item(1, 3), item(2, 4), item(8, 9, 'keep'), item(10, 11, 'maybe')]), [{ start: 1, end: 4 }, { start: 5, end: 7 }]);
});

test('수정본 시각은 앞에서 잘린 만큼 당겨진다', () => {
	const cuts = [{ start: 1, end: 2 }, { start: 6, end: 8 }];
	assert.deepEqual([0.5, 1.5, 3, 7, 10].map((t) => outTime(t, cuts)), [0.5, 1, 2, 5, 7]);
	assert.deepEqual([0.5, 2, 5, 7].map((t) => outTime(inTime(t, cuts), cuts)), [0.5, 2, 5, 7]);
	assert.equal(inTime(1, cuts), 2);
});

test('조각은 처음부터 끝까지 빈틈없이 이어진다', () => {
	const pieces = piecesOf([item(0, 1), item(3, 5), item(4, 6, 'maybe'), item(7, 8, 'maybe')], 10);
	assert.deepEqual(pieces.map((p) => p.kind), ['cut', 'keep', 'cut', 'keep', 'maybe', 'keep']);
	assert.equal(pieces[0].start, 0);
	assert.equal(pieces.at(-1).end, 10);
	for (let i = 1; i < pieces.length; i++) assert.equal(pieces[i].start, pieces[i - 1].end);
});

test('사용자가 바꾼 것이 엔진 판단보다 먼저', () => {
	const hits = [{ first: 1, last: 1, start: 1, end: 2, trigger: '시작', sure: true, line: 0 }, { first: 4, last: 5, start: 4, end: 5, trigger: '하나둘셋', sure: false, line: 1 }];
	const items = itemsOf(hits, ['자 시작', '하나 둘 셋'], { '1-1': 'keep' }, [{ id: 'm1', start: 2.5, end: 3 }]);
	assert.deepEqual(items.map((x) => [x.name, x.state]), [['시작', 'keep'], ['직접 자름', 'cut'], ['하나둘셋', 'maybe']]);
	assert.equal(items[2].said, '하나 둘 셋');
});

test('눈금은 많아도 8개', () => {
	for (const d of [0.5, 7, 61, 754, 5400, 14000]) assert.ok(ticksOf(d).length <= 8 && ticksOf(d).length >= 1, String(d));
});
