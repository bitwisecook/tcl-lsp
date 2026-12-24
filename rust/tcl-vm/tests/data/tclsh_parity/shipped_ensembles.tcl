# The commands Tcl ships as ensembles: their maps, member commands and
# reconfiguration.
proc t {script} {
    set code [catch {uplevel #0 $script} message]
    puts [list $script $code $message]
}
if {[info tclversion] < 8.5} {
    t {info exists nope}
    t {info commands ::tcl::info::exists}
    t {info commands ::tcl::string::length}
    return
}
foreach name {array binary clock encoding file info namespace string} {
    t [list namespace ensemble exists $name]
    if {[catch {namespace ensemble configure $name -map} map]} {
        puts $map
        continue
    }
    puts "$name: [dict size $map] [lsort [dict keys $map]]"
    t [list namespace ensemble configure $name -prefixes]
    t [list namespace ensemble configure $name -namespace]
    t [list namespace ensemble configure $name -subcommands]
    namespace ensemble configure $name -map \
        [dict merge $map [dict create zork [list ::list $name]]]
    t "$name zork 1 2"
    t "$name zor 1"
    t "$name nosuch"
}
proc p {} {
    set a(x) 1
    set l [list [info exists a(x)] [info exists b] [array names a] \
        [string length abc] [namespace current] [info level] [array size a]]
    foreach v {1 2} {lappend l [string index abc $v]}
    return $l
}
t p
t {string length abcd}
t {namespace eval foo {namespace current}}
t {namespace eval foo {string length abc}}
t {info commands p}
t {array set q {a 1 b 2}; lsort [array names q]}
t {string is integer 5}
t {info level 0}
t {namespace qualifiers a::b}
t {namespace ensemble configure string -prefixes 0}
t {string le ab}
t {namespace ensemble configure string -prefixes 1}
set map [namespace ensemble configure string -map]
t {namespace ensemble configure string -map {len ::tcl::string::length}}
t {string length a}
t {string len abc}
t p
t {namespace ensemble configure string -map $map}
t p
t {rename string s2; s2 length abc}
t {s2 le abc}
t {namespace ensemble exists s2}
t {rename s2 string}
t p
t {rename info i2; namespace ensemble exists i2}
t {i2 exists p}
t {rename i2 info}

# Members are commands of their own and act in the caller's frame.
t {::tcl::info::exists map}
t {::tcl::info::level}
t {namespace which ::tcl::info::exists}
proc r {} {
    upvar 0 z y
    set y 1
    list [::tcl::info::exists z] [::tcl::info::locals] [::tcl::info::level]
}
t r
if {[info tclversion] >= 8.6} {
    t {::tcl::file::tail a/b}
    t {namespace eval bar {::tcl::namespace::current}}
    t {namespace origin ::tcl::file::tail}
    proc n {} {list [::tcl::namespace::eval a {set b 1; namespace current}] [::tcl::array::exists y]}
    t n
}

interp create -safe s
foreach command {
    {::tcl::info::cmdtype set}
    {::tcl::file::tail a/b}
    {file tail a/b}
    {::tcl::file::join a b}
    {file join a b}
} {
    t [list interp eval s $command]
}
t {interp invokehidden s tcl:file:tail a/b}
t {interp invokehidden s tcl:info:cmdtype set}
t {lsort [interp eval s {info commands ::tcl::file::d*}]}
t {info cmdtype string}
t {info cmdtype interp}
