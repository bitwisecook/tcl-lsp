# What an error reports from a body that no call has run before.
proc report script {
    puts [list [catch {uplevel 1 $script} message] $message]
    puts $::errorInfo
    puts ---
}
proc fails {} {
    set a 1

    error "from line 4"
}
report {fails}
report {fails}
proc outer {} {
    if {1} {
        fails
    }
}
report {outer}
proc missing {} {
    no_such_command a b
}
report {missing}
proc unset_name {} {
    set a 1
    return $b
}
report {unset_name}
proc arguments {} {
    string length
}
report {arguments}

# A body that does not parse is no error until it is called.
proc broken {} "set ::ran 1\nset a \[list b"
puts [list defined [info commands broken] [info exists ran]]
puts [list [catch {broken} message] $message]
proc broken_expr {} {expr {1 +}}
puts [list defined [info commands broken_expr]]
puts [catch {broken_expr}]
proc fine {} {return fine}
puts [fine]

# A name that is not in the namespace of the definition.
namespace eval space {
    proc inner {} {
        deeper
    }
    proc deeper {} {
        error deep
    }
}
report {space::inner}

# Leaving the body in other ways.
proc leaves how {return -code $how value}
foreach how {ok error return break continue 7} {
    puts [list $how [catch {leaves $how} message] $message]
}
foreach i {1 2 3} {
    if {$i == 2} {leaves break}
    puts $i
}
