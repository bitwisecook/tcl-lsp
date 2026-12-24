# `tcl::prefix match -error` returns its message under the options given.
proc t {script} {
    set ::errorInfo {}
    set code [catch {uplevel #0 $script} result]
    puts [list $script $code $result $::errorInfo]
}
t {tcl::prefix match -error {-level 1} {apa bepa bear depa} be}
t {tcl::prefix match -error {-errorcode foo -code break} {apa bepa bear depa} be}
t {tcl::prefix match -error {a} {apa bepa bear depa} be}
t {tcl::prefix match -error {} {apa bepa bear depa} be}
t {_tp -x}
t {tcl::prefix all "{}x" str2}
t {tcl::prefix longest "{}x" str2}
t {tcl::prefix match "{}x" str2}
proc _tp opt { tcl::prefix match -error {-level 0} {-a -b -c} $opt }
t {_tp -x}
