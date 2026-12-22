"""한국어 시험 영상 만들기: python sample.py <ffmpeg> <폴더>
말한 때를 알고 있는 sample.mp4 와 정답 truth.json 을 만든다"""
import asyncio
import json
import pathlib
import subprocess
import sys
import wave

# (말, 자를 말 또는 None)
SCRIPT = [
    ("안녕하세요 친구들, 오늘은 신나는 율동을 배워 볼 거예요.", None),
    ("하나, 둘, 셋!", "하나둘셋"),
    ("시장에 가면 사과도 있고 배도 있어요.", None),
    ("시작!", "시작"),
    ("두 손을 머리 위로 올리고 반짝반짝 흔들어 주세요.", None),
    ("하나, 둘, 셋!", "하나둘셋"),
    ("이번에는 친구 손을 잡고 빙글빙글 돌아요.", None),
    ("준비됐나요? 시작!", "시작"),
    ("참 잘했어요. 다음 시간에 또 만나요.", None),
]
GAP = 1.2
RATE = 48000


def speak(text, path):
    try:
        import edge_tts
        asyncio.run(edge_tts.Communicate(text, "ko-KR-SunHiNeural").save(str(path)))
        return "edge-tts"
    except Exception as e:
        print("edge-tts 안 됨:", type(e).__name__)
        from gtts import gTTS
        gTTS(text, lang="ko").save(str(path))
        return "gTTS"


def main(ffmpeg, folder):
    folder = pathlib.Path(folder)
    folder.mkdir(parents=True, exist_ok=True)
    silence = b"\0\0" * int(GAP * RATE)
    sound, truth = silence, []
    for i, (text, trigger) in enumerate(SCRIPT):
        mp3 = folder / f"{i}.mp3"
        voice = speak(text, mp3)
        trim = "silenceremove=start_periods=1:start_threshold=-45dB"
        pcm = subprocess.run([ffmpeg, "-v", "error", "-i", str(mp3), "-af", f"{trim},areverse,{trim},areverse", "-ac", "1", "-ar", str(RATE), "-f", "s16le", "-"], check=True, capture_output=True).stdout
        start = len(sound) / 2 / RATE
        sound += pcm
        truth.append({"text": text, "trigger": trigger, "start": start, "end": len(sound) / 2 / RATE})
        sound += silence
        mp3.unlink()
    with wave.open(str(folder / "sample.wav"), "wb") as f:
        f.setnchannels(1)
        f.setsampwidth(2)
        f.setframerate(RATE)
        f.writeframes(sound)
    subprocess.run([ffmpeg, "-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=1280x720:r=30", "-i", str(folder / "sample.wav"), "-shortest", "-c:v", "libx264", "-preset", "veryfast", "-pix_fmt", "yuv420p", "-c:a", "aac", str(folder / "sample.mp4")], check=True)
    (folder / "truth.json").write_text(json.dumps(truth, ensure_ascii=False, indent=1), "utf-8")
    print(voice, f"{len(sound) / 2 / RATE:.1f}초")


main(*sys.argv[1:])
