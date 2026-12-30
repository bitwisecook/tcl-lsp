interp create k; interp create {k j}
k eval {proc p {} {error y}}
foreach s {{k eval {error y}} {k eval p} {interp eval k {set a 1; p}} {interp eval {k j} {error z}} {k invokehidden pwd x y} {interp invokehidden k nosuch} {k eval {k eval {error x}}}} {
  catch $s; puts $errorInfo; puts ---
  catch {eval $s}; puts $errorInfo; puts ===
}
interp alias {} al k p
catch {al}; puts $errorInfo; puts ---
catch al; puts $errorInfo; puts ---
proc q {} {al}; catch q; puts $errorInfo; puts ---
k alias up q; catch {k eval up}; puts $errorInfo
k eval {catch up; puts $errorInfo}
