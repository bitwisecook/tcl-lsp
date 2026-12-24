# The internal representation a value keeps, and whether a string goes with it
# (#3000). C keeps some string values in a UTF-16 buffer alone, which the
# products do not model, so those rows name the type only.
proc rep {value} {
    set command ::tcl::unsupported::representation
    if {[llength [info commands $command]] == 0} {
        return unavailable
    }
    set details [$command $value]
    if {[regexp {^value is (?:a|an) (.*) with a refcount of} $details _ type]} {
        set hasString [expr {[string first {no string representation} $details] < 0}]
        return [list $type $hasString]
    }
    return $details
}
proc computed {} {return [expr {20 * 20}]}
proc joined {a b} {return [string cat $a $b]}
puts [list C36 expr [rep [computed]] [computed]]
if {[package vcompare [info patchlevel] 8.6] >= 0} {
    puts [list C36 cat [rep [joined ab cd]] [joined ab cd]]
}
foreach sub {first last} {
    set needle [binary format H* 0062]
    set hay [binary format H* 6161006261]
    set before [list [rep $needle] [rep $hay]]
    set answer [string $sub $needle $hay]
    puts [list C56 $sub $answer $before [rep $needle] [rep $hay]]
    foreach bound {omitted 0 invalid} {
        set word alpha
        set hay [list $word beta]
        set before [rep $hay]
        if {$bound eq "omitted"} {
            set code [catch {string $sub {} $hay} answer]
        } else {
            set code [catch {string $sub {} $hay $bound} answer]
        }
        puts [list C57 $sub $bound $code $answer $before [rep $hay]]
    }
}
proc compiledReplace {subject start end replacement} {
    return [string replace $subject $start $end $replacement]
}
foreach mode {direct proc} {
    set subject [binary format H* 006162]
    set replacement [binary format H* 006a]
    if {$mode eq "direct"} {
        set out [string replace $subject 1 1 $replacement]
    } else {
        set out [compiledReplace $subject 1 1 $replacement]
    }
    set kinds [list [rep $subject] [rep $replacement] [lindex [rep $out] 0]]
    binary scan $out H* hex
    puts [list C66 $mode $hex $kinds]
    foreach bounds {{1 0} {0 0}} {
        set word a
        set value [list $word]
        set warm prefix
        append warm $value
        set before [rep $value]
        if {$mode eq "direct"} {
            set out [string replace $value [lindex $bounds 0] [lindex $bounds 1] Z]
        } else {
            set out [compiledReplace $value [lindex $bounds 0] [lindex $bounds 1] Z]
        }
        puts [list C67 $mode $bounds $out $before [rep $value] [rep $out]]
    }
}
foreach sub {control length index} {
    set held [expr {-9223372036854775807 - 1}]
    if {$sub eq "length"} {
        string length $held
    } elseif {$sub eq "index"} {
        string index $held 0
    }
    set kind [rep $held]
    puts [list C165 $sub $kind [format {%d %x} $held $held]]
}
proc through {value} {return [rep $value]}
foreach script {
    {split a,b ,}
    {join {a b} ,}
    {string repeat ab 3}
    {expr {1.5*2}}
    {encoding convertto utf-8 abc}
    {llength {a b}}
    {lrange {a b c} 0 1}
    {incr n}
} {
    puts [list $script [catch {through [eval $script]} kind] $kind]
}
