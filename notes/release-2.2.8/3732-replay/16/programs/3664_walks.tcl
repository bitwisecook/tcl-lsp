proc show {name script} {puts "$name [catch {uplevel 1 $script} m] $m"}
foreach change {{lappend A q} {set A x} {unset A} {dict set A a 9} {append A { z 1}}} {
    foreach {name walk} {
        for    {dict for {k v} $A {puts $k=$v; catch $change}}
        filter {dict filter $A script {k v} {puts $k=$v; catch $change; expr 1}}
        with   {dict with A {catch $change; set a}}
        update {dict update A a one b two {catch $change; set one}}
        each   {foreach {k v} $A {puts $k=$v; catch $change}}
        lmapk  {lmap {k v} $A {puts $k=$v; catch $change; set k}}
        map    {dict map {k v} $A {puts $k=$v; catch $change; set v}}
    } {
        if {[info tclversion] eq "8.5" && $name in {lmapk map}} continue
        set A {a 1 b 2}
        show "$name/$change" $walk
        puts [info exists A]:[expr {[info exists A] ? $A : ""}]
    }
}
