foreach ns {dict string array file info clock binary namespace encoding zlib chan} {
    if {[catch {namespace ensemble exists $ns} e]} { puts "$ns: no-ensemble-cmd"; continue }
    if {!$e} { puts "$ns: not-ensemble"; continue }
    set map [namespace ensemble configure $ns -map]
    set bad {}
    set subs [namespace ensemble configure $ns -subcommands]
    set ens_ns [namespace ensemble configure $ns -namespace]
    foreach {k v} $map { if {$v ne "::tcl::${ns}::$k"} { lappend bad "$k->$v" } }
    puts "$ns: ns=$ens_ns map=[expr {[dict size $map]}] subs=[llength $subs] nonstd=[llength $bad] [lrange $bad 0 4]"
}
