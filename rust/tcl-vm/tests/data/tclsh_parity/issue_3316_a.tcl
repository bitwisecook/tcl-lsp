# #3316: TclVM miscompile: `catch {break}` and `catch {continue}` in a loop leave the loop
proc p {} {
    foreach i {1 2 3} {
        catch {break}
        puts $i
    }
    puts done
}
p
