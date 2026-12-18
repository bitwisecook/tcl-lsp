set ys {}
foreach i {1 2 3} {
    catch {lappend ys $i}
    catch {set ys "x$i"}
}
puts $ys
