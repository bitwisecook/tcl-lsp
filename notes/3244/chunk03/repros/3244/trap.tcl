proc p {x} {
    set n 41
    puts a
    catch {puts $n; error [set n]} m; puts $m
}
p 1
p 0
