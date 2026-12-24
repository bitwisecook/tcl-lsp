proc p {} {
    foreach i {1 2} {
        catch {continue}
        puts $i
    }
    puts done
}
p
