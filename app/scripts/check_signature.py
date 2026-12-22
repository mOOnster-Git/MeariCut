"""업데이트 서명이 앱에 든 공개키와 짝인지 확인: python check_signature.py <설치파일.sig>
짝이 아니면 설치된 앱이 업데이트를 모두 거절하게 된다"""
import base64
import json
import pathlib
import sys


def key_id(text):
    # 두 번 감싼 minisign 형식. 둘째 줄의 3~10번째 바이트가 키 번호
    return base64.b64decode(base64.b64decode(text).decode().splitlines()[1])[2:10]


conf = json.loads((pathlib.Path(__file__).parent.parent / "src-tauri/tauri.conf.json").read_text("utf-8"))
if key_id(conf["plugins"]["updater"]["pubkey"]) != key_id(pathlib.Path(sys.argv[1]).read_text("utf-8")):
    raise SystemExit("TAURI_SIGNING_PRIVATE_KEY 가 tauri.conf.json 의 pubkey 와 짝이 아닙니다")
print("서명 확인됨")
