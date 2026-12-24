### r1
cd [file dirname [info script]]; close [open t.txt w]
namespace eval n {}
proc n::foreachLine {a b c} {puts mine}
proc n::f {} {::foreachLine l t.txt {puts $l}; puts end}
n::f
