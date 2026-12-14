proc example {} {
    set i k
    array set a {k 1 {$i} 2}
    list [incr a(k)] [incr a($i) 2] [incr {a($i)} 3] [incr a(\$i) 4] $a(k) [set {a($i)}]
}
puts [example]
