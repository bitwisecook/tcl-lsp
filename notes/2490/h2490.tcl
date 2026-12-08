proc foo {a b} {puts "foo <$a> <$b>"}
proc a {x} {puts stdout [proc ::expr args {return hijack}][expr {1+$x}]}
proc c {x} {foo [proc ::expr args {return hijack}] [expr {1+$x}]}
proc d {x} {
    set ::n 0
    trace add variable ::t read {apply {args {incr ::n; proc ::expr args {return hijack}}}}
    foo $::t [expr {$x+1}]
    puts "reads $::n"
}
rename ::expr ::realexpr
proc restore {} {catch {rename ::expr {}}; rename ::realexpr ::expr; rename ::expr ::realexpr; interp alias {} ::expr {} ::realexpr}
set ::t T
foreach p {a c d} {
    catch {rename ::expr {}}
    interp alias {} ::expr {} ::realexpr
    catch {$p 1} m
    puts "$p -> $m"
}
