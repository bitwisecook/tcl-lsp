C={}
_p='proc p n {\n    set i 5\n    %s\n    set i 7; puts $i\n}\np i\n'
for k,b in {
'D1':'if {[catch {set $n} v]} {puts none} else {puts $v}',
'D2':'puts [catch {set $n} v]$v',
'D3':'set r [catch {set $n} v]; puts $r$v',
'D4':'if {[catch {puts [set $n]}]} {puts none}',
'D5':'if {[catch {incr $n} v]} {puts none} else {puts $v}',
'D6':'puts [catch {lindex [set $n] 0} v]$v',
'D7':'puts [catch {expr {[set $n]+1}} v]$v',
'D8':'puts [catch {unset $n}]',
'D9':'catch {unset $n} m; puts <$m>',
'D10':'puts [unset $n]',
'D11':'puts [eval {set $n}]',
'D12':'puts [if {1} {set $n}]',
'D13':'puts <[foreach q 1 {puts [set $n]}]>',
'D14':'puts [lmap q 1 {set $n}]',
'D15':'puts [llength [time {puts [set $n]} 1]]',
'D16':'puts [try {set $n} finally {}]',
'D17':'puts "{[incr $n]}"',
'D18':'puts [catch {catch {set $n} v}]$v',
'D19':'puts [uplevel 0 {set $n}]',
'D20':'puts [switch a {a {set $n}}]',
'D21':'puts [while 1 {puts [set $n]; break}]',
'D22':'puts [catch {append $n x} v]$v',
'D23':'puts [catch "set \\$n" v]$v',
'K1':'puts [namespace eval q {catch {set $n}}]',
'K2':'puts [catch {set {$n}} v]$v',
'K3':'puts [catch {set j 1} v]$v',
}.items(): C[k]=_p%b
C['E1']='proc q {n} {set i 5; set r [catch {set $n 9}]; puts $i}\nq i\n'
C['E2']='proc q {n} {set i 5; if {[catch {set $n 9}]} {puts x}; return $i}\nputs [q i]\n'
C['E3']='proc q {n} {set i 5; if {[catch {unset $n}]} {puts x}; puts [info exists i]}\nq i\n'
C['E4']='set n i\nset i 5\nputs [catch {set $n} v]$v\nset i 7\nputs $i\n'
C['F1']='proc f {} {puts called; return 0}\nproc p {} {if {1} {puts a} elseif [f] {puts b}}\np\n'
C['F2']='proc p {} {set x 0; if {[set x 1] == 5} {puts a} elseif $x==1 {puts yes} else {puts no}}\np\n'
C['F3']='proc p {a} {set i 0; if {$a} {set r $i; puts $r} elseif [set i 5] {puts b}}\np 1\n'
C['F4']='proc p {a} {set i 0; if {$a} {puts $i} elseif [incr i] {puts b}; puts $i}\np 1\np 0\n'
C['F5']='proc p {a} {if {$a} {puts a} elseif [error boom] {puts b}}\nputs [catch {p 1} m]$m\n'
C['F6']='proc p {a} {if {$a} {puts a} elseif {[error boom]} {puts b}}\nputs [catch {p 1} m]$m\n'
C['F7']='proc p {a} {set i 3; if {[incr i] > 9} {puts a} elseif $i==3 {puts old} elseif {$i==4} {puts new}}\np 1\n'
C['F8']='proc p {a} {set i 3; if $a {puts a$i} elseif [set i 0] {puts b} elseif [incr i 4] {puts c$i}}\np 1\np 0\n'
C.update({
'F10':'proc p {a b} {set i 0; if {$a} {puts a$i} elseif $b==1 {puts b$i} else {puts c$i}}\np 1 1\np 0 1\np 0 0\n',
'F11':'proc p {a} {set i 3; if {[string equal $a 1]} {set r 5; puts $r} elseif [string equal $a $i] {puts b} else {puts c}}\np 1\np 3\np 0\n',
'F12':'proc p {a} {set i 0; if {[catch {incr i}]} {puts a} elseif $i==0 {puts old} else {puts new$i}}\np 1\n',
'F13':'proc p {a} {set i 0; if {[expr {[incr i] > 9}]} {puts a} elseif $i==0 {puts old} else {puts new$i}}\np 1\n',
'F14':'proc p {} {if {1} {puts a} elseif [expr {1/0}] {puts b}}\nputs [catch p m]$m\n',
'F15':'proc p {a} {set i 0; if [incr i] {puts a$i} elseif $i==1 {puts b}}\np 1\n',
'F16':'proc p {a} {set i 0; if $a {puts a$i} elseif [string equal [incr i] 1] {puts b$i}}\np 1\np 0\n',
})
