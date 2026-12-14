set child [interp create]
$child eval {proc value {} {return ok}}
$child hide value
foreach options {{} {-global} {-g} {--} {-namespace ::} {-n ::} {-other}} {
    set childCall [linsert $options 0 $child invokehidden]
    lappend childCall value
    set interpCall [linsert $options 0 interp invokehidden $child]
    lappend interpCall value
    set childCode [catch $childCall childResult]
    set interpCode [catch $interpCall interpResult]
    puts [list $options $childCode $childResult $interpCode $interpResult]
}
