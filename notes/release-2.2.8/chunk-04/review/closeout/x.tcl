namespace eval n {}
proc n::foreachLine {a b c} {puts mine}
proc n::f {} {::foreachLine l t.txt {puts $l}}
