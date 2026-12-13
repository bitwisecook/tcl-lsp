foreach value {
    0x1p-1074 0x1p-1075 0x3p-1075 0x1.0000000000000001p-1074
    0x1.fffffffffffffp1023 0x1.fffffffffffff7p1023 0x1.fffffffffffff8p1023 0x1p1024
    0x1p-1023 0x1.0000000000001p-1023 0x1.fffffffffffffp-1023
    0x0p-9999 0x0.0p99999999999 18446744073709551615 18446744073709551616
    {18446744073709551616 }
} {
    set failindex unchanged
    set result [string is double -failindex failindex $value]
    puts [list $value $result $failindex]
}
