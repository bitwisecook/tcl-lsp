# #3316: TclVM miscompile: `catch {break}` and `catch {continue}` in a loop leave the loop
proc p {} {
    foreach i {1 2} {
        catch {continue}
        puts $i
    }
    puts done
}
p
