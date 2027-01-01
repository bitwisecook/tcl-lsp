# Traces set between a procedure's definition and its first call.
proc note args {lappend ::log $args}
proc show label {
    puts [list $label $::log]
    set ::log {}
}
set log {}

proc plain x {set y [string length $x]; return $y}
trace add execution plain {enter leave} note
plain abc
show enter_leave
plain abcd
show again
trace remove execution plain {enter leave} note
plain abc
show removed

proc steps x {set y 1; incr y $x; return $y}
trace add execution steps {enterstep leavestep} note
steps 2
show steps
steps 3
show steps_again
trace remove execution steps {enterstep leavestep} note
steps 4
show steps_removed

proc moved {} {return moved}
trace add command moved {rename delete} note
rename moved elsewhere
elsewhere
show renamed
proc elsewhere {} {return replaced}
puts [elsewhere]
show replaced

# A procedure that is the handler, first called by a trace.
proc writer {name element op} {
    upvar 1 $name value
    set value <$value>
}
trace add variable watched write writer
set watched 1
puts $watched
proc assign {} {global watched; set watched 2}
assign
puts $watched
proc local {} {
    trace add variable here write writer
    set here 3
    return $here
}
puts [list [local] [local]]

# The handler replaces the procedure it is called for.
proc victim {} {return original}
proc swap args {proc victim {} {return swapped}}
trace add execution victim enter swap
puts [list [catch {victim} result] $result]
puts [list [catch {victim} result] $result]

# A variable trace changes what the next procedure of the file does.
proc answer {} {return 1}
proc change args {proc answer {} {return 2}}
trace add variable trigger write change
set trigger 1
puts [list answer [answer]]
