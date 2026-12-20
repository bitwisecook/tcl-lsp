if {[llength [info commands dict]] == 0} {
    puts legacy
} else {
    interp alias {} mapped_set_target {} ::tcl::dict::set
    interp alias {} mapped_get_target {} ::tcl::dict::get
    set saved [namespace ensemble configure ::dict -map]
    namespace ensemble configure ::dict -map [dict replace $saved \
        mapped_set ::mapped_set_target mapped_get ::mapped_get_target]
    foreach {label call} {
        missing_set {dict mapped_set}
        missing_get {dict mapped_get}
    } {
        set code [catch $call message options]
        puts [list $label $code $message [dict get $options -errorcode]]
    }
    puts [list valid_set [dict mapped_set dictionary red value]]
    puts [list valid_get [dict mapped_get $dictionary red]]
    namespace ensemble configure ::dict -map $saved
    set restored [string equal $saved [namespace ensemble configure ::dict -map]]
    set retired [catch {dict mapped_get $dictionary red}]
    puts [list restored $restored $retired [dict get $dictionary red]]
}
