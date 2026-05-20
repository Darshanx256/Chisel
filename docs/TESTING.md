# Chisel Codec Testing & Verification

This document outlines the testing strategy and specific test cases used to ensure the stability and pixel-perfection of the Chisel CSL v1.1 codec.

## Overview: Roundtrip Verification
The primary testing method is **Roundtrip Verification**:
1. **Synthesize**: Generate a known pixel pattern (opaque, transparent, or mixed).
2. **Encode**: Compress the pixels into a CSL stream using `encode_csl`.
3. **Decode**: Decompress the stream back into pixels using `decode_csl`.
4. **Compare**: Perform a pixel-exact comparison between the source and the result.

## Regression Tests (The "Artifact Fixes")
These tests specifically target the desynchronization bugs that caused stripes and ghosting artifacts.

### 1. Surgical Fill Wrap (`surgical_fill_wrap_regression`)
*   **Target Bug**: The decoder failed to wrap the scanline cursor when an `0xF0` opcode filled exactly to the end of a row.
*   **Verification**: This test fills exactly one full row using `0xF0` and verifies that the next row (whether skipped or drawn) starts at the correct column 0, not column 128.

### 2. Multi-Row Clone Stability (`identical_rows_with_gap`)
*   **Target Bug**: The original `0xF6` 2D Block-Ref "jumped" the cursor, leaving row tails unwritten and causing vertical stripes.
*   **Verification**: Uses the refactored **Safe Multi-Row Clone** to copy blocks across transparent gaps. It ensures that even after large multi-row copies, the scanline cursor is perfectly aligned for the next opcode.

### 3. Solid Run Clamping (`long_solid_run_clamping`)
*   **Target Bug**: The encoder for `0xCF` (Solid Run) was advancing the stream by the full run length while only emitting a 16-pixel opcode, causing a massive desync.
*   **Verification**: Encodes runs longer than 16 pixels and verifies that the encoder correctly breaks them into multiple opcodes and maintains stream parity.

## Test Categories

### Opaque Patterns
*   `solid_opaque_red`: Basic stability of solid color runs.
*   `checkerboard_opaque`: Stress-tests luma-deltas and cache lookups at high-frequency boundaries.

### Transparency & Alpha
*   `alternating_alpha_rows`: Verifies that `skip_rows` and `clone_rows` correctly handle transitions between opaque and fully-transparent regions.
*   `sparse_islands`: Verifies that the encoder doesn't lose track of the cursor when moving between very distant "islands" of pixels in a transparent sea.
*   `alpha_gradient_horizontal`: Tests semi-transparency and the normalization of RGB values in transparent pixels.

### Boundary Conditions
*   `tiny_1x1`: Tests the minimum possible image dimensions.
*   `non_power_of_two`: Ensures that row-wrapping logic works correctly on non-standard widths (e.g., 37px wide), where 8/16-pixel alignments don't naturally fit.

## Running the Tests

Tests are located in the `tests/` directory and can be executed via Cargo:

```bash
# Run all tests
cargo test --test roundtrip

# Run with verbose output (shows compression ratios)
cargo test --test roundtrip -- --nocapture
```

## Interpreting Results
*   **Pass**: The decoded image is a bit-exact match of the original.
*   **Fail (Pixel Mismatch)**: Indicates a logic error in opcode emission or cursor advancement.
*   **Fail (InvalidPrecondition)**: Indicates a stream desync where the decoder attempted an operation (like an LZ77 copy) that the current stream state cannot support.
