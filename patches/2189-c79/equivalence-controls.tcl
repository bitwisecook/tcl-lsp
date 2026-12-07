
foreach {label v1 v2} {
    zero 0 00.0
    leading 01.002 1.2
    trailing 1.2 1.2.0.0
    alpha 1.2a01 1.2a1.0
    beta 1.2b01 1.2b1.0
    distinct 1.2a1 1.2b1
    huge 9223372036854775808 9223372036854775809
    metadata 1.2+platform 1.2+another
} {
    package forget sample
    set a [catch [list package ifneeded sample $v1 first] r1]
    set b [catch [list package ifneeded sample $v2 second] r2]
    if {$a || $b} {
        puts [list $label $a $r1 $b $r2]
        continue
    }
    puts [list $label [package vcompare $v1 $v2] [package versions sample] [package ifneeded sample $v1] [package ifneeded sample $v2]]
}
