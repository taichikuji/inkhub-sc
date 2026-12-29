#!/usr/bin/env bash
# In the Max build container: encode known tones with host FFmpeg, decode with ARM binaries.
set -euo pipefail
work=/build/listen/fixtures
mkdir -p "$work"
cd "$work"
ffmpeg -v error -f lavfi -i 'sine=frequency=440:duration=4:sample_rate=48000' -c:a pcm_s16le -y tone.wav
for spec in 'mp3 libmp3lame' 'm4a aac' 'm4b aac' 'opus libopus' 'ogg libvorbis'; do
    read -r ext codec <<< "$spec"
    ffmpeg -v error -i tone.wav -c:a "$codec" -y "tone.$ext"
    qemu-arm-static /out/listen/audio/ffprobe -v error -show_format -show_chapters -of json "tone.$ext" > "$ext.json"
    for speed in 0.75 1.0 2.0; do
        qemu-arm-static /out/listen/audio/ffmpeg -nostdin -v error -ss 1 -i "tone.$ext" -map 0:a:0 -vn -af "atempo=$speed" -ac 2 -ar 48000 -f s16le -c:a pcm_s16le "pipe:1" > "$ext-$speed.pcm"
    done
done
python3 - <<'PY'
import array,json,math,pathlib
for ext in ['mp3','m4a','m4b','opus','ogg']:
    meta=json.load(open(ext+'.json'));assert 3.9<float(meta['format']['duration'])<4.3,(ext,meta)
    for speed in [.75,1.,2.]:
        name=f'{ext}-{speed}.pcm';samples=array.array('h',pathlib.Path(name).read_bytes());secs=len(samples)/96000
        assert abs(secs-3/speed)<.18,(name,secs)
        mono=samples[::2];cross=sum(a<0<=b for a,b in zip(mono,mono[1:]));hz=cross/secs
        assert abs(hz-440)<12,(name,hz)
        assert max(map(abs,mono))>1000,(name,'silent')
print('15 ARM decode/seek/speed checks passed; duration and pitch verified for all five formats')
PY
