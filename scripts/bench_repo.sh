#!/bin/bash
set -e

echo "| Image | PNG Size | QOI Size | Old CSL Size | New CSL (v23) Size | New vs Old | New vs QOI |"
echo "|---|---|---|---|---|---|---|"

for png_file in *.png; do
    # Skip if it doesn't exist (e.g., no pngs)
    [ -f "$png_file" ] || continue

    base_name="${png_file%.png}"
    old_csl="${base_name}.csl"

    png_sz=$(stat -c%s "$png_file")

    # Generate QOI
    qoi_file="/tmp/${base_name}.qoi"
    if magick "$png_file" "$qoi_file" 2>/dev/null; then
        qoi_sz=$(stat -c%s "$qoi_file")
    else
        qoi_sz="N/A"
    fi

    # Check Old CSL
    if [ -f "$old_csl" ]; then
        old_csl_sz=$(stat -c%s "$old_csl")
    else
        old_csl_sz="N/A"
    fi

    # Generate New CSL
    new_csl="/tmp/${base_name}_v23.csl"
    if ./target/release/chisel encode "$png_file" -o "$new_csl" > /dev/null 2>&1; then
        new_csl_sz=$(stat -c%s "$new_csl")
    else
        new_csl_sz="N/A"
    fi

    # Calculate percentages
    if [ "$new_csl_sz" != "N/A" ] && [ "$old_csl_sz" != "N/A" ]; then
        vs_old=$(echo "scale=1; $new_csl_sz * 100 / $old_csl_sz" | bc)
        vs_old="${vs_old}%"
    else
        vs_old="N/A"
    fi

    if [ "$new_csl_sz" != "N/A" ] && [ "$qoi_sz" != "N/A" ]; then
        vs_qoi=$(echo "scale=1; $new_csl_sz * 100 / $qoi_sz" | bc)
        vs_qoi="${vs_qoi}%"
    else
        vs_qoi="N/A"
    fi

    echo "| $png_file | $png_sz | $qoi_sz | $old_csl_sz | $new_csl_sz | $vs_old | $vs_qoi |"
done
