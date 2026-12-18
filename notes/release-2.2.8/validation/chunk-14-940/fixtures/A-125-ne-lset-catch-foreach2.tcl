set ys {a b}
foreach {i j} {1 2 3 4 5 6} {
    catch {
        lset ys 0 $i
    } err
}
puts $ys
