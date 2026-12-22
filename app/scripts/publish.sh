#!/bin/bash
# 서명까지 끝난 out/MeariCut2_Setup.exe 를 공개 저장소에 등록: publish.sh <버전>
set -euo pipefail
repo=mOOnster-Git/moonster-mearicut-releases
url=https://github.com/$repo/releases/download/mearicut2
model=ggml-small-q5_1.bin
model_sha256=$(sed -n 's/^const SHA256: &str = "\(.*\)";$/\1/p' engine/src/model.rs)

jq -n --arg version "$1" --arg date "$(date -u +%FT%TZ)" --arg url "$url/MeariCut2_Setup.exe" --rawfile signature out/MeariCut2_Setup.exe.sig \
	'{version: $version, pub_date: $date, platforms: {"windows-x86_64": {url: $url, signature: $signature}}}' > out/latest.json

gh release view mearicut2 -R $repo > /dev/null 2>&1 ||
	gh release create mearicut2 -R $repo --latest=false --title "메아리컷 2" --notes "MeariCut2_Setup.exe 를 받아 설치한 뒤, 홈페이지에 로그인해서 실행하세요."
# 음성 모델은 한 번만
if ! gh release view mearicut2 -R $repo --json assets --jq '.assets[].name' | grep -qx $model; then
	curl -fsSL -o out/$model https://huggingface.co/ggerganov/whisper.cpp/resolve/main/$model
	echo "$model_sha256  out/$model" | sha256sum -c
	gh release upload mearicut2 -R $repo out/$model
fi
gh release upload mearicut2 -R $repo out/MeariCut2_Setup.exe --clobber
# 설치파일이 올라간 다음에 업데이트를 알린다
gh release upload mearicut2 -R $repo out/latest.json --clobber
