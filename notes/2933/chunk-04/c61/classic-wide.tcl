proc report {name script} {
    set ::errorCode NONE
    set code [catch {uplevel 1 $script} value]
    puts [list $name $code $value $::errorCode]
}
foreach count {1 62 63 64 65 -1 -64} {
    report "left/$count" {expr {1 << $count}}
    report "right/$count" {expr {-9223372036854775807 >> $count}}
}
report add {expr {9223372036854775807 + 1}}
report subtract {expr {-9223372036854775807 - 2}}
report multiply {expr {0x4000000000000000 * 2}}
report negate {expr {-(-9223372036854775807 - 1)}}
report display-min {expr {-9223372036854775807 - 1}}
report equal-min {expr {(-9223372036854775807 - 1) == -9223372036854775808}}
report increment {set n 9223372036854775807; incr n}
report division {expr {(-9223372036854775807 - 1) / -1}}
