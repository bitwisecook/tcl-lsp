foreach v {4294967296 4294967295 -4294967295 -4294967296 2147483647 2147483648 -2147483648 -2147483649 18446744073709551615 18446744073709551616 9223372036854775807 9223372036854775808 99999999999999999999 0x100000000 0xffffffff 010 09 1.0 " 12 " "" abc 1e3 0b11 0o17} {
    set r [list [string is integer $v]]
    if {[catch {string is integer -strict $v} s]} { lappend r ERR $s } else { lappend r $s }
    set fv {}
    catch {string is integer -failindex fv $v}
    lappend r $fv
    puts [list $v $r]
}
