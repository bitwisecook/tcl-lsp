# The commands that a body finds are those of its first call.
proc show {label args} {puts [concat [list $label] $args]}

# A compiled command replaced between the definition and the first call.
proc uses_set {} {set a 1; set a}
proc uses_if x {if {$x} {return yes}; return no}
proc uses_expr x {expr {$x + 1}}
proc uses_incr x {incr x 2}
proc uses_foreach {} {set r {}; foreach i {1 2} {append r $i}; set r}
proc uses_string {} {string length abc}
rename set real_set
proc set args {uplevel 1 [concat real_set $args]; return "my set"}
show set [uses_set]
rename set {}
rename real_set set
show set_back [uses_set]
# In one command, because tclsh's own history uses "if" between two.
foreach once 1 {
    rename if real_if
    proc if args {return "my if"}
    show if [uses_if 1]
    rename if {}
    rename real_if if
}
show if_back [uses_if 1] [uses_if 0]
rename expr real_expr
proc expr args {return "my expr"}
show expr [uses_expr 1]
rename expr {}
rename real_expr expr
show expr_back [uses_expr 1]
rename incr real_incr
proc incr args {return "my incr"}
show incr [uses_incr 1]
rename incr {}
rename real_incr incr
show incr_back [uses_incr 1]
rename foreach real_foreach
proc foreach args {return "my foreach"}
show foreach [uses_foreach]
rename foreach {}
rename real_foreach foreach
show foreach_back [uses_foreach]
rename string real_string
proc string args {return "my string"}
show string [uses_string]
rename string {}
rename real_string string
show string_back [uses_string]

# A namespace's own command, made before and after the first call.
namespace eval own {
    proc early {} {set v 1; set v}
    proc late {} {llength {a b}}
    proc set args {return "own set"}
}
show own_early [own::early]
show own_late [own::late]
namespace eval own {proc llength args {return "own llength"}}
show own_late [own::late]
rename own::llength {}
show own_late [own::late]

# It redefines or deletes itself while it runs for the first time.
proc redefines {} {
    set a 1
    proc redefines {} {return second}
    set a [expr {$a + 1}]
    return "first $a"
}
show redefines [redefines] [redefines]
proc deletes {} {
    set a 1
    rename deletes {}
    set a [expr {$a + 1}]
    return "alive $a"
}
show deletes [deletes] [info commands deletes]
proc deep n {
    if {$n == 0} {proc deep n {return new$n}; return [deep 7]}
    return "$n [deep [expr {$n - 1}]]"
}
show deep [deep 2] [deep 2]

# A first call from a trace, an alias, a sort and another interpreter.
proc from_trace {name element op} {global log; lappend log [list $name $op [info level]]}
trace add variable t write from_trace
set t 1
show from_trace $log
proc through args {list [info level 0] $args}
interp alias {} entry {} through fixed
show alias [entry a]
proc compare {a b} {string compare $b $a}
show sort [lsort -command compare {a c b}]
interp create child
child eval {proc inner x {set y [expr {$x * 2}]; return $y}}
show child [child eval {inner 4}]
proc served x {return "parent $x"}
child alias ask served
show child_alias [child eval {ask 1}]
child eval {rename set old_set; proc set args {return replaced}; proc late {} {set q 1}}
show child_replaced [child eval late] [uses_set]
child alias inner served
show child_inner [child eval {inner 5}]
interp delete child

# The namespace is deleted while the first call runs, and the file is read
# again with the same text.
namespace eval shortlived {
    proc ends {} {set a 1; namespace delete ::shortlived; return "ended $a"}
}
show ends [shortlived::ends] [namespace exists shortlived]
foreach pass {1 2} {
    eval {
        proc again {} {set a 1; incr a}
        show again [again]
        rename incr kept_incr
        proc incr args {return mine}
        show again_replaced [again]
        rename incr {}
        rename kept_incr incr
    }
}
