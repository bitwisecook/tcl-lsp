interp create c
proc drop {} {interp delete c}
drop
try {interp eval c {set y 1}} finally {}
