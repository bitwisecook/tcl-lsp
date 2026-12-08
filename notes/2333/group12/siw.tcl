set s string
foreach v {9223372036854775807 9223372036854775808 -9223372036854775808 -9223372036854775809 18446744073709551615 -18446744073709551615 18446744073709551616 0xffffffffffffffff 99999999999999999999x} {
    set fv {}
    set f [$s is wideinteger -failindex fv $v]
    puts [list $v compiled=[string is wideinteger $v] cmd=$f/$fv entier=[string is entier $v]]
}
