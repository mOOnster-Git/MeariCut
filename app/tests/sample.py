"""한국어 시험 영상 만들기: python sample.py <ffmpeg> <폴더>
말한 때를 알고 있는 영상과 정답을 만든다
- sample.mp4, sample.json: 조용한 곳에서 또박또박
- music.mp4, music.json: 동요 반주가 깔리고, 빠르게, 사이를 조금만 띄고"""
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
MUSIC = [
    ("자, 이제 음악에 맞춰서 춤을 춰 볼까요?", None),
    ("하나, 둘, 셋!", "하나둘셋"),
    ("오른쪽으로 한 걸음, 왼쪽으로 한 걸음.", None),
    ("다시 한 번 해 볼게요.", None),
    ("시작!", "시작"),
    ("엉덩이를 흔들흔들, 어깨도 으쓱으쓱.", None),
    ("선생님을 잘 보세요.", None),
    ("둘, 셋!", "둘셋"),
    ("토끼처럼 깡충깡충 뛰어 봐요.", None),
    ("이번에는 거북이가 되어 볼까요?", None),
    ("시작!", "시작"),
    ("아주 천천히 엉금엉금 기어가요.", None),
    ("친구들 모두 박수!", None),
    ("하나, 둘, 셋!", "하나둘셋"),
    ("자리에 앉아서 물을 마셔요.", None),
]
RATE = 48000


def speak(text, path, voice, rate):
    try:
        import edge_tts
        asyncio.run(edge_tts.Communicate(text, voice, rate=rate).save(str(path)))
        return "edge-tts"
    except Exception as e:
        print("edge-tts 안 됨:", type(e).__name__)
        from gtts import gTTS
        gTTS(text, lang="ko").save(str(path))
        return "gTTS"


def make(ffmpeg, folder, name, script, gap, voice, rate, music):
    silence = b"\0\0" * int(gap * RATE)
    sound, truth = silence, []
    for i, (text, trigger) in enumerate(script):
        mp3 = folder / f"{i}.mp3"
        source = speak(text, mp3, voice, rate)
        trim = "silenceremove=start_periods=1:start_threshold=-45dB"
        pcm = subprocess.run([ffmpeg, "-v", "error", "-i", str(mp3), "-af", f"{trim},areverse,{trim},areverse", "-ac", "1", "-ar", str(RATE), "-f", "s16le", "-"], check=True, capture_output=True).stdout
        start = len(sound) / 2 / RATE
        sound += pcm
        truth.append({"text": text, "trigger": trigger, "start": start, "end": len(sound) / 2 / RATE})
        sound += silence
        mp3.unlink()
    wav = folder / f"{name}.wav"
    with wave.open(str(wav), "wb") as f:
        f.setnchannels(1)
        f.setsampwidth(2)
        f.setframerate(RATE)
        f.writeframes(sound)
    mix = []
    if music:
        # 0.4초마다 음이 바뀌는 반주 (도미솔 높은도)
        note = "+".join(f"eq(mod(floor(t/0.4)\\,4)\\,{i})*sin({f}*2*PI*t)" for i, f in enumerate((262, 330, 392, 523)))
        mix = ["-f", "lavfi", "-i", f"aevalsrc=0.05*({note})*exp(-4*mod(t\\,0.4)):s={RATE}", "-filter_complex", "[1:a][2:a]amix=inputs=2:duration=first:normalize=0[a]", "-map", "0:v", "-map", "[a]"]
    subprocess.run([ffmpeg, "-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=1280x720:r=30", "-i", str(wav), *mix, "-shortest", "-c:v", "libx264", "-preset", "veryfast", "-pix_fmt", "yuv420p", "-c:a", "aac", str(folder / f"{name}.mp4")], check=True)
    (folder / f"{name}.json").write_text(json.dumps(truth, ensure_ascii=False, indent=1), "utf-8")
    print(name, source, f"{len(sound) / 2 / RATE:.1f}초")


ffmpeg, folder = sys.argv[1], pathlib.Path(sys.argv[2])
folder.mkdir(parents=True, exist_ok=True)
make(ffmpeg, folder, "sample", SCRIPT, 1.2, "ko-KR-SunHiNeural", "+0%", False)
make(ffmpeg, folder, "music", MUSIC, 0.35, "ko-KR-InJoonNeural", "+20%", True)
