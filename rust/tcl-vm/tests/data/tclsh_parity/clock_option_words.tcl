# How each release reads the words of `clock`: repeated options, and what a
# clock value or `-base` may be.
proc t args {set ::errorCode NONE; puts [list $args [catch $args r] $r $::errorCode]}
foreach v {1.5 x {} 1e3 { 5 } 0x10 true} {
    t clock format $v -gmt 1
    t clock scan 0 -base $v -gmt 1
    t clock scan 2000 -format %Y -base $v -gmt 1
    t clock add $v 1 day -gmt 1
}
foreach words {{-gmt 0 -gmt 1} {-format %Y -format %m -gmt 1} {-g 0 -gmt 1} {-gmt 1 -timezone :UTC} {-timezone :EST5EDT -timezone :UTC}} {
    eval [concat {t clock format 0} $words]
    eval [concat {t clock add 0 1 day} $words]
    eval [concat {t clock scan 1970-01-02} $words]
}
foreach words {{0 -gmt 1 -gmt 0 -gmt 1} {0 -gmt 1 -format} {0 -gmt} {} {0 -format x -gmt x}} {
    eval [concat {t clock format} $words]
}
foreach words {{0 -gmt 1 -base} {x -gm x -base} {x y z} {} {{} -base 5 -gmt 1}} {
    eval [concat {t clock scan} $words]
}
