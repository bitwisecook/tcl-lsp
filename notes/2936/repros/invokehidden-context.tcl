set child [interp create]
$child eval {namespace eval ::ns {set v scoped}; set v root}
$child hide set
foreach options {{} {-global} {-namespace ::ns} {-namespace ns -global} {-global -namespace ns}} {
    set childCall [linsert $options 0 $child invokehidden]
    lappend childCall set v
    set interpCall [linsert $options 0 interp invokehidden $child]
    lappend interpCall set v
    set childCode [catch $childCall childResult]
    set interpCode [catch $interpCall interpResult]
    puts [list $options $childCode $childResult $interpCode $interpResult]
}
puts [$child invokehidden set v]
