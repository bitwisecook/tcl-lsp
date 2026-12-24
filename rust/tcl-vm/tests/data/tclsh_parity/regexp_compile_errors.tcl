# The text and code of a pattern that does not compile.
set list {x y}
array set array {k 1}
foreach pattern {a** ( [ a{2,1} a\{ \\ [[:nope:]] [b-a] (a)\\2 (?z)a a{1,999}} {
    foreach script {
        {regexp $pattern x}
        {regsub $pattern x y}
        {lsearch -regexp $list $pattern}
        {switch -regexp x $pattern {}}
        {array names array -regexp $pattern}
    } {
        set errorCode NONE
        puts [list [lindex $script 0] $pattern [catch $script result] $result $errorCode]
    }
}
