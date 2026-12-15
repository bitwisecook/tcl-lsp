namespace eval ::worker {}
set script {
    proc ::answer {value} {list global $value}
    proc answer {value} {list worker $value}
    list [answer 7] [::answer 11]
}
puts [namespace eval ::worker $script]
puts [namespace eval :: $script]
