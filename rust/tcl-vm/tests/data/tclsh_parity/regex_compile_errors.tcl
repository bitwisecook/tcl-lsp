# The wording of a pattern's compile error changed between releases (#3502).
proc report {script} {
    global errorCode
    set errorCode {}
    puts [list [catch {uplevel #0 $script} message] $message $errorCode]
}
report {regexp a** x}
report {regsub a** x y}
report {lsearch -regexp {a b} a**}
report {switch -regexp -- x a** {}}
report {regexp -all -inline a** x}
report {regexp a( x}
report {lsearch -regexp {a b} a(}
report {regexp {a{1,1000}} x}
proc compiled {pattern} {
    regexp $pattern x
}
report {compiled a**}
report {compiled a(}
