set s string
foreach v {09 010 0o17 0b11 1_000 0d12 " 7 " 4294967296 18446744073709551615 1e3 0x1p3 Inf NaN} {
    puts [list $v inline=[string is integer $v] strict=[string is integer -strict $v] cmd=[$s is integer $v] dbl=[string is double $v]/[$s is double $v]]
}
proc p {v} { list [string is integer $v] [string is integer -strict $v] }
puts [p 4294967296]
