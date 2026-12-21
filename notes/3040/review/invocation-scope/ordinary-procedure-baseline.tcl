if {[llength [info commands dict]] == 0} {
    puts legacy
} else {
    namespace eval ::probe {proc value {x} {return [list ok $x]}}
    namespace eval ::probe {
        namespace ensemble create -command ::probe::shared -map {mapped ::probe::value}
    }
    set code [catch {::probe::shared mapped} message options]
    puts [list custom $code $message [dict get $options -errorcode]]
    puts [list supplied [::probe::shared mapped word]]
}
