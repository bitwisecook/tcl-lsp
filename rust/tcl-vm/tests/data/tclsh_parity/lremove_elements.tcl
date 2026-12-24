# `lremove` drops the elements its indices name, once each.
proc t {script} {
    set ::errorInfo {}
    set code [catch {uplevel #0 $script} result]
    puts [list $script $code $result $::errorInfo]
}
foreach s {{} {{{}{}}} {{a b c} gorp} {{a b c}} {{a b c} -1} {{a b c} 3} {{a b c d e} 3 1 end end 2 2} {{a b c d e} end+1} {{ a   b } 5} {{a b c} end-1} {{a b c} 0 1 2}} {
    t "lremove $s"
}
