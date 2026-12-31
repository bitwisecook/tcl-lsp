Method `sum` renamed to `zfresh`; the last field is what tclsh 8.6 then says, and the places that the rename changes.
NEW since v2.2.7 (v2.2.7 and 7 refuse or offer nothing; a8c139d6ab, 304d8eae and 3e970004 rename and break):
  BREAK ren-again-sub-param-1 sum free=zfresh main.tcl:2:9 (('8.6', 'unknown method "sum": must be destroy, two or zfresh'), ['main.tcl:2:9'])
  BREAK ren-proc-param-1 sum free=zfresh main.tcl:2:9 (('8.6', 'unknown method "zfresh": must be destroy or sum'), ['main.tcl:2:9', 'main.tcl:13:17'])
  BREAK ren-proc-param-1 sum free=zfresh main.tcl:9:9 (('8.6', 'unknown method "sum": must be destroy or zfresh'), ['main.tcl:9:9'])
OLD, v2.2.7 breaks them in the same way:
  BREAK ren-again-direct-1 sum free=zfresh main.tcl:10:9 (('8.6', 'unknown method "sum": must be destroy or zfresh'), ['main.tcl:10:9'])
  BREAK obj-var-call-new sum free=zfresh main.tcl:2:9 (('8.6', 'unknown method "zfresh": must be destroy or sum'), ['main.tcl:2:9', 'main.tcl:11:4'])
  BREAK obj-var-call-new sum free=zfresh main.tcl:6:9 (('8.6', 'unknown method "sum": must be destroy or zfresh'), ['main.tcl:6:9'])
