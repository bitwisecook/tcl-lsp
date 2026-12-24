# #3005: the options of a `return` that ends a sourced file, in and out of a coroutine.
if {[llength [info commands dict]] == 0} {
    puts "no return options"
    return
}
set f [file join [pwd] sourced-return-[clock clicks].txt]
proc file_is {text} {
    set h [open $::f w]
    puts $h $text
    close $h
}
proc show {code result options} {
    catch {dict unset options -errorstack}
    puts "$code,[string map [list $::f FILE] "$result,$options"]"
}
proc options {} {catch {source $::f} m o; set o}
file_is {return -code error late}
show 0 {} [options]
show [catch {source $f} m o] $m $o
show [catch options] {} [catch {catch {source $f}} m o]
if {[llength [info commands coroutine]]} {
    show [catch {coroutine c options} m o] {} $o
    show [catch {coroutine c source $f} m o] $m $o
    file_is {yield 1; return -code 7 -foo bar late}
    puts [coroutine c source $f]
    show [catch c m o] $m $o
    proc extra {} {yield; return -foo bar x}
    coroutine c extra
    show [catch c m o] $m $o
    show [catch {set a 1} m o] $m $o
    proc odd {} {yield; return -code 5 -foo bar z}
    coroutine c odd
    show [catch c m o] $m $o
}
file delete $f
