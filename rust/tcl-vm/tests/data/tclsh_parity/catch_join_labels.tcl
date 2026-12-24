# A `catch` in a condition and one after it as a command each have an end of
# their own: the first must not continue after the second.
proc id {x} {return $x}
proc joined {} {
    if {[catch {
        lappend out [id [list {} b]]
        foreach v {1 2} {
            if {$v == 2} break
            lappend out [id $v]
        }
    } m]} {
        puts failed
    }
    puts after-first
    catch {id c}
    puts after-second
    return $out
}
puts [joined]
proc bare {} {
    if {[catch {lappend o [id [list {} b]]; foreach v {1 2} {break}}]} {}
    puts one
    catch {id c}
    puts two
}
bare
