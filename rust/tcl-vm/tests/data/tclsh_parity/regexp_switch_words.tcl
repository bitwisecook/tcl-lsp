# A `regexp` pattern that starts with a dash is a switch where the release leaves the command to read it.
proc t {script} {
    set ::errorInfo {}
    set code [catch {uplevel #0 $script} result]
    puts [list $script $code $result $::errorInfo]
}
t {proc p {} {regexp \- a-z}; p}
t {proc p {} {regexp -\\ a-z}; p}
t {proc p {} {set re --; regexp $re ----}; p}
t {proc p {} {set re -about; regexp $re foo}; p}
t {proc p {} {set re -x; regexp $re foo}; p}
t {proc p {} {regexp -nocase -- foo}; p}
t {proc p {} {set re -about; regexp -nocase $re foo}; p}
t {regexp -gorp a}
t {regsub -gorp a b c}
proc p {re} {
    regexp $re foo
}
t {p foo}
t {p -x}
proc p {re} {
    regexp -nocase $re FOO
}
t {p foo}
t {p -about}
proc p {re} {
    regexp -- $re -foo
}
t {p -f}
t {p -x}
