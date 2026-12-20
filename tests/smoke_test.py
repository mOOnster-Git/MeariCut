"""
Windows 스모크 테스트 (CI): TTS 음성으로 만든 영상 → 음성 인식 → 트리거 탐지 → 저장
사용: python tests/smoke_test.py <영상 파일>
"""
import sys
import time
from pathlib import Path

sys.stdout.reconfigure(encoding="utf-8")  # CI 콘솔(cp1252)에서 이모지 출력 오류 방지
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from core.processor import MeariProcessor, find_bundled_model, DEFAULT_MODEL  # noqa: E402

src = sys.argv[1]
print("bundled model:", find_bundled_model(DEFAULT_MODEL))
p = MeariProcessor(triggers=["start"])
t = time.time()
text = " ".join(s["text"] for s in p.transcribe(src, language="en")["segments"])
print("transcript:", text)
assert "start" in text.lower(), "speech not recognized"
clips, dur, trig, *_ = p.analyze_video(src, language="en")
print(f"device={p.device} analyze={time.time() - t:.1f}s duration={dur:.1f}")
print("triggers:", [(x["text"], round(x["start"], 2)) for x in trig])
print("keep:", clips)
assert dur > 0, "duration"
assert any("start" in x["text"].lower() for x in trig), "trigger 'start' not detected"
out = Path(src).with_name("smoke_out.mp4")
assert p.export_with_intervals(src, out, clips), "export"
assert out.stat().st_size > 0
print("SMOKE OK")
