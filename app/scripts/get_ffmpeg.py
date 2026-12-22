"""설치파일에 넣을 Windows 용 ffmpeg 를 받아 src-tauri/binaries 에 둔다 (버전과 해시 고정)"""
import hashlib
import io
import pathlib
import urllib.request
import zipfile

URL = "https://files.pythonhosted.org/packages/d9/07/73b19acba7237928a8199c5526d9370b842bf51db457c4cbe835d7d2b9cd/imageio_ffmpeg-0.8.2-py3-none-win_amd64.whl"
SHA256 = "c5d528e1daa9c17c71d7a600c31e1a0983ca739a20dd014159b2b7431b0b1ea7"
OUT = pathlib.Path(__file__).parent.parent / "src-tauri/binaries/ffmpeg-x86_64-pc-windows-msvc.exe"

if __name__ == "__main__":
    data = urllib.request.urlopen(URL).read()
    if hashlib.sha256(data).hexdigest() != SHA256:
        raise SystemExit("ffmpeg 파일의 해시가 다릅니다")
    wheel = zipfile.ZipFile(io.BytesIO(data))
    name = next(n for n in wheel.namelist() if n.endswith(".exe"))
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_bytes(wheel.read(name))
    print(f"{name} -> {OUT} ({OUT.stat().st_size / 1e6:.0f}MB)")
