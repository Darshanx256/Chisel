
def analyze_bits_per_pixel():
    print("Theoretical Bits-Per-Pixel (BPP) Analysis for Chisel v3.0")
    print("-" * 60)
    
    # 1. Solid areas (Cache hits)
    # Prefix: 011 (3 bits), Index: 5 bits -> Total: 8 bits
    print(f"Solid area (Cache hit): 8 bits/px ({8/32*100:.2f}% of raw RGB)")
    
    # 2. Gradient / Photographic (Ultra-Fold 0xED)
    # Prefix: 0 (1 bit), Residuals: 3 * 8 bits -> Total: 25 bits
    print(f"Gradient (Ultra-Fold 8-bit): 25 bits/px ({25/32*100:.2f}% of raw RGB)")
    
    # 3. Literal fallback (0xC0)
    # Prefix: 111 (3 bits), Opcode byte: 8 bits (to match 111xxx prefix) -> Total: 11 bits?
    # Wait, in our implementation, Full Opcode prefix is 111 (3 bits), then we read 8 bits for the opcode.
    # Total: 11 bits for the opcode itself.
    # Then for 0xC0: + 3*8 bits (RGB) -> Total: 35 bits
    print(f"Literal (0xC0): 35 bits/px ({35/32*100:.2f}% of raw RGB)")
    
    # 4. LZ77 (F3)
    # Prefix: 111 (3 bits), Opcode: 8 bits (0xF3), Dist: 16 bits, Len: 16 bits -> Total: 43 bits
    # For a run of length L: 43 / L bits per pixel.
    # For L=32: 43/32 = 1.34 bits/px
    print(f"LZ77 (Len=32): 1.34 bits/px ({1.34/32*100:.2f}% of raw RGB)")
    
    # 5. Row Clone (F1)
    # Prefix: 111 (3 bits), Opcode: 8 bits (0xF1), Count: 16 bits -> Total: 27 bits per ROW
    # For a 1024px row: 27/1024 = 0.026 bits/px
    print(f"Row Clone (1024px): 0.026 bits/px")

if __name__ == "__main__":
    analyze_bits_per_pixel()
