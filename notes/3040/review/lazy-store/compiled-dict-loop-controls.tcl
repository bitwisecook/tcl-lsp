if {[package vcompare [info patchlevel] 8.5] < 0} {
    puts {for unavailable}
} else {
    proc collect_for {} {
        set values {}
        dict for {key value} {a 1 b 2} {lappend values $key [expr {$value + 1}]}
        return $values
    }
    proc fail_for {} {
        dict for {key value} {a 1} {error {for callback failed}}
    }
    puts [list for [collect_for]]
    set catch_command catch
    set code [$catch_command fail_for result options]
    puts [list for_error $code $result [dict get $options -errorcode] \
        [string match {*"dict for" body line*} [dict get $options -errorinfo]]]
}
if {[package vcompare [info patchlevel] 8.6] < 0} {
    puts {map unavailable}
} else {
    proc collect_map {} {
        dict map {key value} {a 1 b 2} {expr {$value + 1}}
    }
    proc fail_map {} {
        dict map {key value} {a 1} {error {map callback failed}}
    }
    puts [list map [collect_map]]
    set code [$catch_command fail_map result options]
    puts [list map_error $code $result [dict get $options -errorcode] \
        [string match {*"dict map" body line*} [dict get $options -errorinfo]]]
}
