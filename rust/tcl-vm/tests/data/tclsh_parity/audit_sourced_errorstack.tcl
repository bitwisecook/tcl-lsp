# #3005: the error stack names the `source` whose file ended in an error.
if {[llength [info commands coroutine]] == 0} {
    puts "no error stack"
    return
}
set f [file join [pwd] sourced-errorstack-[clock clicks].txt]
set h [open $f w]
puts $h {return -code error late}
close $h
proc stack {options} {string map [list $::f FILE] [dict get $options -errorstack]}
proc p {} {source $::f}
catch {source $f} m o
puts [stack $o]
catch p m o
puts [stack $o]
catch {coroutine c p} m o
puts [stack $o]
catch {coroutine c source $f} m o
puts [stack $o]
file delete $f
