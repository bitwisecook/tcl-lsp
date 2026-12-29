# 8.4's `string is double` takes trailing Unicode white space and refuses an
# integer too large for `strtoull`.
foreach s [list 1\u2003 1\u2003x 1\u2003\u2003 1.5\xa0y "1 \u2003z" 1\u0085 1\u3000 1\u180e " " 1x 1.5 "1.5 " 0x1\u2003 18446744073709551615 18446744073709551616 -18446744073709551616 0xffffffffffffffff0 184467440737095516160.0] {
    catch {unset i}
    puts [list [string length $s] [string is double $s] [string is double -failindex i $s] [expr {[info exists i] ? $i : {}}] [string is integer $s]]
}
