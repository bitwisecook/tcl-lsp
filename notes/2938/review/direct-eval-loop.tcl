proc p {} {
    catch {eval {
        foreach x {1} {
            error example
            foreach y {1} {}
        }
    }}
    puts [string map [list \n { | }] $::errorInfo]
}
p
