# How each release words and codes a word that is no number, or no index.
proc report {script v} {
    set ::errorCode {}
    set x [string range "$v " 0 [expr {[string length $v] - 1}]]
    if {[catch $script message]} {puts "$script|$v|$message|$::errorCode"}
}
foreach v [list 1e3 abc {1 2} 08 08x -08 {08 } 0o9 {} [string repeat x 60]] {
    foreach script {
        {format %d $x} {format %c $x} {format %*d $x 1} {format %.*f $x 1.0} {format %f $x}
        {binary format i $x} {binary format w $x} {binary format i* [list $x]} {binary format d $x}
        {string repeat a $x} {after $x} {after $x list} {lrepeat $x a}
        {if $x {}} {expr {$x ? 1 : 2}} {expr {sin($x)}} {expr {int($x)}} {expr {$x + 1}}
    } {
        if {[string match lrepeat* $script] && $tcl_version < 8.5} continue
        report $script $v
    }
}
foreach v {08 end-08 0+08 end+08 -08 08x 0o9 end--08 end-end { 08}} {
    foreach script {
        {lindex {a b} $x} {lrange {a b} 0 $x} {string index abc $x} {linsert {a b} $x c}
        {lsearch -start $x {a b} a} {string range abc $x end} {lreplace {a b} $x end}
    } {report $script $v}
}
proc p {} {lindex {a b} 08}; catch p message; puts $message
proc p {} {string index abc 08}; catch p message; puts $message
