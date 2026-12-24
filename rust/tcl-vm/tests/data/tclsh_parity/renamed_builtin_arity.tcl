# A renamed builtin called with the wrong number of arguments: Tcl 8.4 words
# the error as it compiles the call, by the builtin's own name.
proc try {command} {
    set name z_$command
    rename $command $name
    catch $name first
    catch {eval [list $name]} second
    catch {$name} third
    rename $name $command
    puts "$command: $first, $second, $third"
}
foreach command {
    append expr for incr lindex llength lset string switch
    while regexp variable upvar
} {
    try $command
}
rename catch z_catch
puts [z_catch {z_catch} message]:$message
rename z_catch catch
rename foreach z_foreach
rename lappend z_lappend
rename set z_set
proc inside {} {z_foreach a}
proc append_inside {} {z_lappend}
proc set_inside {} {z_set a b c}
puts [catch inside message]:$message
puts [catch append_inside message]:$message
puts [catch set_inside message]:$message
puts [catch {z_foreach a} message]:$message
puts [catch {z_lappend} message]:$message

# The increment is read before an absent array element is looked up in 8.4.
proc absent_element {} {incr nope(1) x}
proc absent_scalar {} {incr nope x}
proc scalar_as_array {} {z_set s 1; incr s(1) x}
puts [catch absent_element message]:$message
puts [catch absent_scalar message]:$message
puts [catch scalar_as_array message]:$message
puts [catch {incr nope(1) x} message]:$message
