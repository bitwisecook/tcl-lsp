if {[llength [info commands dict]] == 0} {
    puts legacy
} else {
    namespace eval ::probe {
        proc value {key} {return [list supplied $key]}
        namespace ensemble create -command ::probe::table -map {read ::probe::value}
    }
    namespace ensemble configure ::probe::table -map {renamed ::probe::value}
    puts [list user [::probe::table renamed sample]]

    puts [list builtin [namespace ensemble exists ::dict]]
    set saved [namespace ensemble configure ::dict -map]
    puts [list target [dict get $saved size]]
    puts [list members [dict keys $saved]]
    puts [list arity [catch {dict siz} message] $message]
    puts [list qualified [catch {::tcl::dict::size} message] $message]
    foreach command {{dict set d} {dict unset d} {dict incr d} {dict append d} {dict lappend d}
        {::tcl::dict::set d} {::tcl::dict::unset d}} {
        set code [catch $command message options]
        puts [list $command $code $message [dict get $options -errorcode]]
    }
    proc measured {data} {dict size $data}
    puts [list initial [measured {a 1}]]
    namespace ensemble configure ::dict -map [dict replace $saved \
        audit_value ::probe::value size ::probe::value]
    puts [list added [dict audit_value sample] remapped [measured {a 1}]]
    namespace ensemble configure ::dict -map $saved
    puts [list restored [catch {dict audit_value sample}] size [measured {a 1}]]
    namespace ensemble configure ::dict -subcommands {size}
    puts [list only_size [catch {dict get {a 1} a} message] $message]
    namespace ensemble configure ::dict -subcommands {}
    puts [list restored_members [namespace ensemble configure ::dict -subcommands] [dict get {a 1} a]]
}
