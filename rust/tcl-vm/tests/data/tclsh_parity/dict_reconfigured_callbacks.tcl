if {[llength [info commands dict]] == 0} {
    puts legacy
} else {
    proc callback_fails {} {
        dict for {k v} {a 1} {error from_callback}
    }
    proc report_callback {label} {
        set code [catch callback_fails message options]
        set frame [string match {*"dict for" body line*} [dict get $options -errorinfo]]
        puts [list $label $code $message $frame]
    }
    report_callback original
    namespace ensemble configure ::dict -prefixes 1
    report_callback no_op

    proc mapped_proc {} {::tcl::dict::get}
    proc mapped_fixed {value} {::tcl::dict::get}
    proc mapped_size {dictionary} {return replaced}
    proc collect_exact {} {
        dict for {k v} {a 1 b 2} {lappend result $k $v}
        return $result
    }
    proc collect_prefix {} {
        dict fo {k v} {a 1 b 2} {lappend result $k $v}
        return $result
    }
    set saved [namespace ensemble configure ::dict -map]
    namespace ensemble configure ::dict -map [dict replace $saved \
        mapped ::mapped_proc fixed {::mapped_fixed value} size ::mapped_size evaluated ::eval]
    puts [list changed_map [dict size {a 1}] [collect_exact] [collect_prefix]]
    set list_script [list ::tcl::dict::get]
    set list_success [list ::tcl::dict::get {total 3} total]
    foreach {label call} {
        mapped {dict mapped}
        fixed {dict fixed}
        target_arity {dict mapped unexpected}
        eval_qualified {dict evaluated {::tcl::dict::get}}
        eval_ensemble {dict evaluated {dict get}}
        eval_list {dict evaluated $list_script}
    } {
        set code [catch $call message options]
        puts [list $label $code $message [dict get $options -errorcode]]
    }
    puts [list eval_success [dict evaluated {dict get {total 2} total}]]
    puts [list eval_list_success [dict evaluated $list_success]]
    namespace ensemble configure ::dict -map $saved
    report_callback restored
}
