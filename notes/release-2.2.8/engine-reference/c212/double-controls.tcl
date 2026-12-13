foreach value {
    09 09junk { 09 } 012 012.0 0x1f 0x1p3 0x1p-3 0x1p3junk 0x1.2
    -0x1p3 +0X1P3 0x1p 0x 0b11 0o17 Inf -Infinity NaN 1e400 1e400x 1e-400
    0x1p2000 {0x1.8p2} {\t 0x1p3} {} { } -0.0 .5 3e2
} {
    set failindex unchanged
    set ordinary [string is double -failindex failindex $value]
    set strict [string is double -strict $value]
    puts [list $value $ordinary $strict $failindex]
}
