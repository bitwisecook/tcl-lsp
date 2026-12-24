# #3005: a coroutine yields inside a sourced file and resumes in it.
if {[llength [info commands coroutine]] == 0} {
    puts "no coroutines"
    return
}
set dir [file join [pwd] sourced-yield-[clock clicks]]
file mkdir $dir
proc sub {name body} {
    set h [open [file join $::dir $name.tcl] w]
    puts -nonewline $h $body
    close $h
}
proc run {name} {source [file join $::dir $name.tcl]}
proc clean {text} {string map [list $::dir DIR] $text}
proc try {script} {
    set code [catch {uplevel 1 $script} result]
    puts "$code [clean $result]"
    if {$code == 1} {puts [clean $::errorInfo]}
}
sub plain {puts in:[file tail [info script]]
set got [yield one]
puts got:$got,[file tail [info script]]
set done 7}
sub outer {puts before:[file tail [info script]]
set r [run plain]
puts after:[file tail [info script]],$r
return outer-$r}
sub fails {set a [yield waiting]

error "bad $a"}
sub returns {yield waiting
return -code error late
puts never}
sub breaks {yield waiting
break}

puts "-- plain"
try {coroutine c run plain}
puts main:[file tail [info script]],[llength [info commands c]]
try {c two}
puts [llength [info commands c]]
puts "-- nested"
try {coroutine c run outer}
try {c two}
puts "-- error"
try {coroutine c run fails}
try {c luck}
puts "-- return"
try {coroutine c run returns}
try {c}
puts "-- break"
try {coroutine c run breaks}
try {c}
puts "-- two at once"
try {coroutine a run plain}
try {coroutine b run outer}
try {a first}
try {b second}
puts "-- deleted"
try {coroutine c run plain}
rename c {}
puts [llength [info commands c]]
puts main:[file tail [info script]]
puts "-- catch round the source"
proc guarded {} {catch {run fails} m; yield caught:$m; run plain}
try {coroutine c guarded}
try {c one}
try {c}
try {c end}
file delete -force $dir
