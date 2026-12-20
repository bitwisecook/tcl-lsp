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
        mapped ::mapped_proc fixed {::mapped_fixed value} size ::mapped_size]
    puts [list changed_map [dict size {a 1}] [collect_exact] [collect_prefix]]
    foreach member {mapped fixed} {
        set code [catch [list dict $member] message options]
        puts [list $member $code $message [dict get $options -errorcode]]
    }
    set code [catch {dict mapped unexpected} message options]
    puts [list target_arity $code $message [dict get $options -errorcode]]
    namespace ensemble configure ::dict -map $saved
    report_callback restored
}
