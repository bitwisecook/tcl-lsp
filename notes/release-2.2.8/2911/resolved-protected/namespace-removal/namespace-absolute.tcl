namespace eval demo {
    set prefix ""
    unset ::demo::prefix
    catch {puts $prefix[interp create child]}
    puts [interp eval child {set x 1}]
}
