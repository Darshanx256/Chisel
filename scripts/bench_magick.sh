#!/bin/bash
set -e

echo "| Image Type | Dimensions | PNG Size | QOI Size | CSL v23 Size | CSL vs PNG | CSL vs QOI |"
echo "|---|---|---|---|---|---|---|"

function run_bench {
    local name=$1
    local w=$2
    local h=$3
    local generate_cmd=$4

    local png_file="/tmp/bench_${name}.png"
    local qoi_file="/tmp/bench_${name}.qoi"
    local csl_file="/tmp/bench_${name}.csl"

    eval "$generate_cmd $png_file"
    magick $png_file $qoi_file
    ./target/release/chisel encode $png_file -o $csl_file > /dev/null 2>&1

    local png_sz=$(stat -c%s "$png_file")
    local qoi_sz=$(stat -c%s "$qoi_file")
    local csl_sz=$(stat -c%s "$csl_file")

    local vs_png=$(echo "scale=1; $csl_sz * 100 / $png_sz" | bc)
    local vs_qoi=$(echo "scale=1; $csl_sz * 100 / $qoi_sz" | bc)

    echo "| $name | ${w}x${h} | $png_sz bytes | $qoi_sz bytes | $csl_sz bytes | ${vs_png}% | ${vs_qoi}% |"
}

run_bench "Flat_Color" 1024 1024 "magick -size 1024x1024 xc:'#ff8040'"
run_bench "Alpha_Gradient" 512 512 "magick -size 512x512 xc:red -size 512x512 gradient: -compose CopyOpacity -composite"
run_bench "Checkerboard" 512 512 "magick -size 512x512 pattern:checkerboard"
run_bench "White_Noise" 256 256 "magick -size 256x256 xc: +noise Random"
run_bench "Horizontal_Stripes" 512 512 "magick -size 512x512 pattern:horizontal2"
run_bench "Photographic_Grad" 512 512 "magick -size 512x512 plasma:fractal"
