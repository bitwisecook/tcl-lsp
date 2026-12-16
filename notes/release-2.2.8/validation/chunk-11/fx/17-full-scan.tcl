proc t {label script} {
    set rc [catch {uplevel 1 $script} r]
    if {$rc} {puts "$label rc=$rc r=[list $r] ec=[list $::errorCode]"} else {puts "$label rc=0 r=[list $r]"}
}
array set a [list {} empty {a b} sp \u00e9 acc x(1) paren ::q colons]
set s [array startsearch a]
set got {}
while {[array anymore a $s]} { lappend got [array nextelement a $s] }
array donesearch a $s
puts "names-eq=[expr {$got eq [array names a]}] sorted=[list [lsort $got]]"
t end {array nextelement a [set s [array startsearch a]]}
t st {array statistics a}
