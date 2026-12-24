proc p {x} {
    set n 41
    puts a
    catch {puts [set n]; puts $n}
}
p 1
p 0
