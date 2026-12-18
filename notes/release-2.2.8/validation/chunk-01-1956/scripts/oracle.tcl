# usage: tclsh oracle.tcl fixture.tcl   (env TCLLIBPATH, user set)
# prints lines: ERR <msg> | CLASS <name> | LM <class> <local methods> | AM <class> <all methods> | SUP <class> <supers>
proc allmetas {} {
    set r {::oo::class}; set todo {::oo::class}
    while {[llength $todo]} {
        set c [lindex $todo 0]; set todo [lrange $todo 1 end]
        foreach s [info class subclasses $c] { if {$s ni $r} {lappend r $s; lappend todo $s} }
    }
    return $r
}
proc allclasses {} {
    set out {}
    foreach m [allmetas] { foreach c [info class instances $m] {lappend out $c} }
    return [lsort -unique $out]
}
set before [allclasses]
set f [lindex $argv 0]
set rc [catch {uplevel #0 [list source $f]} msg]
if {$rc} { puts "ERR [string map {\n { | }} $msg]" }
foreach c [allclasses] {
    if {$c in $before} continue
    if {[string match ::clay::* $c] || [string match ::tool::* $c] || [string match ::oo::* $c] || [string match ::tcl::* $c]} continue
    puts "CLASS $c"
    puts "SUP $c [info class superclasses $c]"
    puts "LM $c [lsort [info class methods $c -private]]"
    catch {puts "AM $c [lsort [info class methods $c -all -private]]"}
    catch {puts "CM $c [lsort [info object methods $c -all]]"}
}
