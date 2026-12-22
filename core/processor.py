"""
메아리컷 처리 엔진

- 음성 인식: faster-whisper (CTranslate2, torch 불필요)
- 영상 길이: PyAV (faster-whisper 의존성)
- 자르기/저장: ffmpeg 직접 호출 (imageio-ffmpeg 내장 바이너리)
"""
import os
import sys
import random
import subprocess
import tempfile
from pathlib import Path
from typing import List, Tuple, Optional

import imageio_ffmpeg

try:
    from faster_whisper import WhisperModel
    import ctranslate2
except Exception as e:  # 설치 누락 시 UI는 뜨도록
    print(f"Error importing faster-whisper: {e}")
    WhisperModel = None
    ctranslate2 = None

# 기본 모델: base (tiny보다 한국어 인식이 낫고, small보다 가볍고 빠름)
DEFAULT_MODEL = os.environ.get("MEARICUT_MODEL", "base")

FFMPEG_EXE = imageio_ffmpeg.get_ffmpeg_exe()

# Windows에서 ffmpeg 실행 시 까만 콘솔창 숨김
_NO_WINDOW = subprocess.CREATE_NO_WINDOW if sys.platform == "win32" else 0


def app_base_dir() -> Path:
    """설치/개발 환경 공통 기준 폴더 (exe 폴더 또는 프로젝트 루트)"""
    if getattr(sys, "frozen", False):
        return Path(sys.executable).resolve().parent
    return Path(__file__).resolve().parent.parent


def find_bundled_model(model_name: str) -> Optional[str]:
    """동봉 모델 폴더 탐색: models/faster-whisper-<name>"""
    candidates = [app_base_dir() / "models" / f"faster-whisper-{model_name}"]
    meipass = getattr(sys, "_MEIPASS", None)
    if meipass:
        candidates.append(Path(meipass) / "models" / f"faster-whisper-{model_name}")
    for c in candidates:
        if (c / "model.bin").exists():
            return str(c)
    return None


def _run_ffmpeg(args: List[str]) -> subprocess.CompletedProcess:
    return subprocess.run(
        [FFMPEG_EXE, "-hide_banner", "-loglevel", "error", *args],
        capture_output=True, creationflags=_NO_WINDOW,
    )


_encoder_cache: Optional[List[str]] = None
_script_opt: Optional[str] = None


def filter_script_option() -> str:
    """필터 스크립트 옵션: ffmpeg 7.1+ 는 '-/filter_complex', 이전 버전은 '-filter_complex_script'"""
    global _script_opt
    if _script_opt is None:
        r = _run_ffmpeg(["-f", "lavfi", "-i", "color=s=16x16:d=0.04", "-/filter_complex", os.devnull, "-f", "null", "-"])
        err = r.stderr.decode(errors="ignore")
        _script_opt = "-filter_complex_script" if "Unrecognized option" in err else "-/filter_complex"
    return _script_opt


def available_h264_encoders() -> List[str]:
    """GPU 인코더를 0.1초짜리 테스트로 미리 확인 (실패하는 인코더로 전체 인코딩 시도하지 않음)"""
    global _encoder_cache
    if _encoder_cache is not None:
        return _encoder_cache
    found = []
    for enc in ("h264_nvenc", "h264_qsv", "h264_amf"):
        r = _run_ffmpeg(["-f", "lavfi", "-i", "color=c=black:s=256x256:d=0.1",
                         "-c:v", enc, "-f", "null", "-"])
        if r.returncode == 0:
            found.append(enc)
    found.append("libx264")
    _encoder_cache = found
    return found


ENCODER_PARAMS = {
    "h264_nvenc": ["-preset", "p1", "-rc", "constqp", "-qp", "23"],
    "h264_qsv": ["-preset", "veryfast", "-global_quality", "23"],
    "h264_amf": ["-quality", "speed", "-rc", "cqp", "-qp_i", "23", "-qp_p", "23"],
    "libx264": ["-preset", "ultrafast", "-crf", "23"],
}


def probe_video(path: str) -> Tuple[float, bool]:
    """(길이 초, 오디오 유무)"""
    import av
    with av.open(path) as c:
        duration = float(c.duration / av.time_base) if c.duration else 0.0
        if duration <= 0 and c.streams.video:
            s = c.streams.video[0]
            if s.duration and s.time_base:
                duration = float(s.duration * s.time_base)
        has_audio = len(c.streams.audio) > 0
    return duration, has_audio


class MeariProcessor:
    _model_cache = {}

    def __init__(
        self,
        model_name: str = DEFAULT_MODEL,
        device: Optional[str] = None,
        triggers: Optional[List[str]] = None,
    ) -> None:
        self.model_name = model_name
        if device is None:
            try:
                device = "cuda" if ctranslate2 and ctranslate2.get_cuda_device_count() > 0 else "cpu"
            except Exception:
                device = "cpu"
        self.device = device
        self.triggers = triggers or ["시작", "하나둘셋", "둘셋"]
        self.model = None

    def _load(self, device: str):
        compute_type = "float16" if device == "cuda" else "int8"
        source = find_bundled_model(self.model_name) or self.model_name
        print(f"Loading Whisper model '{source}' on {device} ({compute_type})...")
        return WhisperModel(source, device=device, compute_type=compute_type,
                            cpu_threads=max(1, (os.cpu_count() or 4) - 1))

    def _ensure_model(self) -> None:
        if self.model is not None:
            return
        if WhisperModel is None:
            raise RuntimeError("분석 엔진(faster-whisper)을 불러오지 못했습니다. 프로그램을 다시 설치해 주세요.")
        key = (self.model_name, self.device)
        if key in MeariProcessor._model_cache:
            self.model = MeariProcessor._model_cache[key]
            return
        try:
            self.model = self._load(self.device)
        except Exception as e:
            if self.device != "cuda":
                raise
            # CUDA 라이브러리(cuBLAS/cuDNN) 없으면 CPU로 전환
            print(f"⚠️ GPU 로드 실패, CPU로 전환: {e}")
            self.device = "cpu"
            key = (self.model_name, "cpu")
            self.model = MeariProcessor._model_cache.get(key) or self._load("cpu")
        MeariProcessor._model_cache[key] = self.model

    def transcribe(self, video_path: str | Path, language: str = "ko") -> dict:
        self._ensure_model()
        try:
            return self._transcribe(video_path, language)
        except Exception as e:
            if self.device != "cuda":
                raise
            # GPU 라이브러리(cuBLAS/cuDNN) 누락 등 → CPU로 재시도
            print(f"⚠️ GPU 인식 실패, CPU로 재시도: {e}")
            self.device, self.model = "cpu", None
            self._ensure_model()
            return self._transcribe(video_path, language)

    def _transcribe(self, video_path: str | Path, language: str) -> dict:
        # 모델에게 나올 단어를 미리 '귀띔' (짧은 트리거 단어 놓치지 않도록)
        initial_prompt = "선생님 목소리. 유치원 수업. 시작. 하나둘셋. 둘셋. 집중하세요. 자. 네. 졸업. 학교. 입학. 안녕."
        beam_size = 1 if self.device == "cpu" else 5  # CPU는 속도, GPU는 정확도 우선

        segments_iter, info = self.model.transcribe(
            str(video_path),
            language=language,
            initial_prompt=initial_prompt,
            word_timestamps=True,
            condition_on_previous_text=False,  # 환각 방지
            beam_size=beam_size,
            compression_ratio_threshold=2.4,
            log_prob_threshold=-1.0,
            no_speech_threshold=0.6,
        )
        segments = []
        for seg in segments_iter:  # 제너레이터: 순회해야 실제 인식 진행
            item = {"start": seg.start, "end": seg.end, "text": seg.text}
            if seg.words:
                item["words"] = [{"word": w.word, "start": w.start, "end": w.end,
                                  "probability": w.probability} for w in seg.words]
            segments.append(item)
        return {"segments": segments, "language": info.language, "duration": info.duration}

    def find_trigger_segments(self, segments: List[dict], triggers: Optional[List[str]] = None) -> List[dict]:
        """
        단어(Word) 단위로 정밀하게 트리거를 찾아냅니다.
        시간상으로 멀리 떨어진 트리거 단어들은 별개의 구간으로 분리(Clustering)합니다.
        """
        use_triggers = triggers or self.triggers
        found = []
        num_map = {"1": "하나", "2": "둘", "3": "셋"} # 숫자 변환 맵

        for seg in segments:
            # 1. 정밀 모드: Whisper가 '단어 정보(words)'를 줬을 때
            if "words" in seg:
                trigger_words = []
                # 1차 필터링: 세그먼트 내의 모든 트리거 단어 수집
                for word_info in seg["words"]:
                    word_text = word_info.get("word", "").strip()
                    # 특수문자 제거 및 숫자 변환
                    clean_text = "".join(c for c in word_text if c.isalnum()).lower()
                    clean_text = num_map.get(clean_text, clean_text)
                    
                    # 트리거 단어인지 확인
                    for trigger in use_triggers:
                        t = trigger.lower()
                        if t in clean_text or clean_text in t:
                            trigger_words.append(word_info)
                            break
                
                # 2차 클러스터링: 시간차 기반으로 그룹 분리
                if trigger_words:
                    groups = []
                    current_group = []
                    cluster_threshold = 0.8  # 트리거 단어 간 분리 임계값 (0.8초로 상향 조정)
                    
                    for word in trigger_words:
                        if not current_group:
                            current_group.append(word)
                        else:
                            last_word = current_group[-1]
                            # 현재 단어 시작 - 이전 단어 끝 시간 차이가 임계값 미만이면 같은 그룹
                            if float(word["start"]) - float(last_word["end"]) < cluster_threshold:
                                current_group.append(word)
                            else:
                                # 임계값 이상 차이나면 기존 그룹 저장하고 새 그룹 시작
                                groups.append(current_group)
                                current_group = [word]
                    
                    # 마지막 그룹 저장
                    if current_group:
                        groups.append(current_group)
                    
                    # 각 그룹별로 결과 생성
                    for group in groups:
                        start_time = float(group[0]["start"])
                        end_time = float(group[-1]["end"])
                        detected_text = " ".join([w["word"] for w in group])
                        
                        # [Dynamic Padding] 트리거 단어별 맞춤 패딩
                        # 기본값은 짧게(0.1), 길게 끄는 단어("다시")는 길게(0.8)
                        current_end_padding = 0.1
                        
                        if "다시" in detected_text:
                            current_end_padding = 0.8
                        elif "자" in detected_text: # "자~" 같은 경우
                            current_end_padding = 0.5
                            
                        # 신뢰도 및 상태 결정
                        confidence = 1.0
                        status = "confirmed" if confidence >= 0.9 else "candidate"

                        found.append({
                            "text": detected_text,
                            "word": detected_text, # Alias for UI compatibility
                            "start": max(0, start_time - 0.2), # 시작 패딩은 0.2로 고정
                            "end": end_time + current_end_padding, # 끝 패딩 가변 적용
                            "confidence": confidence,
                            "status": status
                        })
            
            # 2. 일반 모드: 단어 정보가 없을 때 (예비용)
            else:
                text = seg.get("text", "")
                clean_text = "".join(c for c in text if c.isalnum()).lower()
                for trigger in use_triggers:
                    if trigger.lower() in clean_text:
                        # 문장이 너무 길면(3초 이상) 트리거일 확률이 낮으므로 앞부분 1초만 사용
                        start = float(seg.get("start", 0))
                        end = float(seg.get("end", 0))
                        if end - start > 3.0:
                            end = start + 1.0
                            
                        # 신뢰도 및 상태 결정 (일반 모드는 신뢰도 낮음)
                        confidence = 0.8
                        status = "confirmed" if confidence >= 0.9 else "candidate"

                        found.append({
                            "text": text,
                            "word": text,
                            "start": start,
                            "end": end,
                            "confidence": confidence,
                            "status": status
                        })
                        break
        return found

    def calculate_intervals(
        self,
        trigger_segments: List[dict],
        total_duration: float,
        include_trigger: bool = False,
    ) -> List[Tuple[float, float]]:
        # 트리거 구간을 '삭제(Red)'하고 나머지를 '보존(Green)'하는 로직
        valid_clips = []
        if not trigger_segments:
             return [(0.0, total_duration)]

        sorted_triggers = sorted(trigger_segments, key=lambda x: float(x.get("start", 0)))
        last_end = 0.0
        
        for seg in sorted_triggers:
            start = float(seg.get("start", 0))
            end = float(seg.get("end", 0))
            
            if start > last_end:
                valid_clips.append((last_end, start))
            
            if include_trigger:
                last_end = start # 트리거 포함 (삭제 안 함)
            else:
                last_end = end   # 트리거 삭제
                
        if last_end < total_duration:
            valid_clips.append((last_end, total_duration))
            
        return valid_clips

    def _detect_speakers(self, total_duration: float) -> Tuple[List[dict], List[dict]]:
        # 시뮬레이션 데이터 (실제 분석 아님 - 속도 영향 없음)
        random.seed(42)
        speaker_defs = [
            {"id": "spk_01", "name": "선생님 목소리 (후보)", "is_adult": True, "weight": 0.45},
            {"id": "spk_02", "name": "아이들 목소리", "is_adult": False, "weight": 0.35},
            {"id": "spk_03", "name": "목소리 2 (성인)", "is_adult": True, "weight": 0.15},
        ]
        speaker_segments = []
        current_time = 0.0
        
        while current_time < total_duration:
            seg_duration = random.uniform(2.0, 10.0)
            if current_time + seg_duration > total_duration:
                seg_duration = total_duration - current_time
            
            chosen = random.choices(speaker_defs, weights=[s["weight"] for s in speaker_defs])[0]
            speaker_segments.append({
                "start": current_time,
                "end": current_time + seg_duration,
                "speaker_id": chosen["id"]
            })
            current_time += seg_duration
            
        return speaker_defs, speaker_segments

    def filter_triggers_by_speaker(self, triggers, speaker_segments, selected_ids, tolerance=1.0):
        # [관대함 모드] 애매하면 살려두는 로직
        if not selected_ids: return triggers
        valid = []
        for trig in triggers:
            trig_start = float(trig.get("start", 0))
            trig_end = float(trig.get("end", 0))
            check_start = max(0, trig_start - tolerance)
            check_end = trig_end + tolerance
            
            overlapping = set()
            for seg in speaker_segments:
                if max(check_start, seg["start"]) < min(check_end, seg["end"]):
                    overlapping.add(seg["speaker_id"])
            
            # 목소리 정보가 없거나, 선택된 목소리가 포함되어 있으면 유지
            if not overlapping or any(sid in selected_ids for sid in overlapping):
                valid.append(trig)
            # 확실히 다른 목소리(아이들)만 있을 때만 제거
        return valid

    def analyze_video(
        self,
        video_path: str | Path,
        language: str = "ko",
        triggers: Optional[List[str]] = None,
        include_trigger: bool = False,
    ) -> Tuple[List[Tuple[float, float]], float, List[dict], List[dict], List[dict]]:
        path_str = str(video_path)
        try:
            total_duration, _ = probe_video(path_str)
        except Exception as e:
            print(f"Error reading video duration: {e}")
            total_duration = 0.0

        result = self.transcribe(path_str, language=language)
        if total_duration <= 0:
            total_duration = float(result.get("duration") or 0.0)
        segments = result.get("segments", [])

        all_trigger_segments = self.find_trigger_segments(segments, triggers=triggers)
        speakers_summary, speaker_segments = self._detect_speakers(total_duration)
        valid_clips = self.calculate_intervals(all_trigger_segments, total_duration, include_trigger)
        return valid_clips, total_duration, all_trigger_segments, speakers_summary, speaker_segments

    def export_with_intervals(
        self,
        video_path: str | Path,
        output_path: str | Path,
        intervals: List[Tuple[float, float]],
        crossfade: float = 0.2,
        min_segment_duration: float = 0.5,
        fps: Optional[int] = None,
        codec: str = "libx264",
        audio_codec: str = "aac",
    ) -> Optional[Path]:
        path_str = str(video_path)
        output = Path(output_path)
        output.parent.mkdir(parents=True, exist_ok=True)
        clips = [(float(s), float(e)) for s, e in intervals if float(e) - float(s) >= min_segment_duration]
        if not clips:
            return None

        # [스마트 렌더링] 재인코딩 없이 스트림 복사 (키프레임 단위라 경계가 약간 어긋날 수 있음)
        if crossfade <= 0:
            print("⚡ 스마트 렌더링(Stream Copy) 시도 중...")
            fd, list_path = tempfile.mkstemp(suffix=".txt")
            try:
                with os.fdopen(fd, "w", encoding="utf-8") as f:
                    p = path_str.replace("\\", "/").replace("'", r"'\''")
                    for s, e in clips:
                        f.write(f"file '{p}'\ninpoint {s:.3f}\noutpoint {e:.3f}\n")
                r = _run_ffmpeg(["-f", "concat", "-safe", "0", "-i", list_path, "-c", "copy", "-y", str(output)])
                if r.returncode == 0:
                    print("✅ 스마트 렌더링 성공!")
                    return output
                print(f"⚠️ 스마트 렌더링 실패, 재인코딩 전환: {r.stderr.decode(errors='ignore')[-300:]}")
            finally:
                os.remove(list_path)

        # [재인코딩] trim + concat 필터 1회 실행
        try:
            _, has_audio = probe_video(path_str)
        except Exception:
            has_audio = True
        lines, labels = [], []
        for i, (s, e) in enumerate(clips):
            lines.append(f"[0:v]trim=start={s:.3f}:end={e:.3f},setpts=PTS-STARTPTS[v{i}]")
            labels.append(f"[v{i}]")
            if has_audio:
                d = e - s
                fade = min(crossfade, d / 2) if crossfade > 0 else 0
                af = f"[0:a]atrim=start={s:.3f}:end={e:.3f},asetpts=PTS-STARTPTS"
                if fade > 0:
                    af += f",afade=t=in:d={fade:.3f},afade=t=out:st={d - fade:.3f}:d={fade:.3f}"
                lines.append(af + f"[a{i}]")
                labels.append(f"[a{i}]")
        n = len(clips)
        if has_audio:
            lines.append("".join(labels) + f"concat=n={n}:v=1:a=1[outv][outa]")
        else:
            lines.append("".join(labels) + f"concat=n={n}:v=1:a=0[outv]")

        fd, script_path = tempfile.mkstemp(suffix=".txt")
        try:
            with os.fdopen(fd, "w", encoding="utf-8") as f:
                f.write(";\n".join(lines))
            maps = ["-map", "[outv]"] + (["-map", "[outa]", "-c:a", audio_codec, "-b:a", "192k"] if has_audio else [])
            rate = ["-r", str(fps)] if fps else []
            for enc in available_h264_encoders():
                print(f"🚀 인코딩: {enc}")
                r = _run_ffmpeg(["-i", path_str, filter_script_option(), script_path, *maps,
                                 "-c:v", enc, *ENCODER_PARAMS[enc], "-pix_fmt", "yuv420p", *rate,
                                 "-movflags", "+faststart", "-y", str(output)])
                if r.returncode == 0:
                    return output
                print(f"⚠️ {enc} 실패: {r.stderr.decode(errors='ignore')[-300:]}")
        finally:
            os.remove(script_path)
        print("Export failed")
        return None
