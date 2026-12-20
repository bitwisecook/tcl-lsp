if {[llength [info commands dict]] == 0} {puts legacy; return}
set saved [namespace ensemble configure ::dict -map]
proc callback {} {dict for {k v} {a 1} {error from_callback}}
proc abbreviated {} {dict fo {k v} {a 1} {error from_callback}}
proc report {tag name} {
    set code [catch $name message options]
    puts [list $tag $name $code $message [dict get $options -errorinfo]]
}
report stock callback
namespace ensemble configure ::dict -prefixes 1
report noop callback
namespace ensemble configure ::dict -map [dict replace $saved set ::set]
report changed_unrelated callback
report prefix abbreviated
namespace ensemble configure ::dict -map $saved
report restored callback
