"""analyze 출력(HIT 줄)을 정답과 견준다: python check.py <정답.json> <analyze 출력>"""
import json
import sys

truth = json.load(open(sys.argv[1], encoding="utf-8"))
hits = []
for line in open(sys.argv[2], encoding="utf-8"):
    if line.startswith("HIT "):
        _, start, end, sure, trigger = line.split(maxsplit=4)
        hits.append((float(start), float(end), sure == "sure", trigger.strip()))

bad = 0
for t in truth:
    here = [h for h in hits if h[0] < t["end"] - 0.05 and h[1] > t["start"] + 0.05]
    if t["trigger"]:
        ok = any(h[3] == t["trigger"] for h in here)
        # 이 말만 있는 자리면 말 전체가 잘려야 함
        if ok and len(t["text"].strip("!").replace(",", "").replace(" ", "")) == len(t["trigger"]):
            ok = min(h[0] for h in here) <= t["start"] + 0.1 and max(h[1] for h in here) >= t["end"] - 0.1
    else:
        ok = not any(h[2] for h in here)
    bad += not ok
    print("OK  " if ok else "FAIL", f"{t['start']:.2f}~{t['end']:.2f}", t["text"], "->", here)
sys.exit(bad)
