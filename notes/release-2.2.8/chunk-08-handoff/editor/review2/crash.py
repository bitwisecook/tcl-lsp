from c import *
root=Path('/tmp/claude-0/s/409314351984/scratchpad/review2/ws2'); root.mkdir(exist_ok=True)
A="namespace eval ::pkg { variable version 1 }\nputs $::pkg::version\n"
(root/'a.tcl').write_text(A)
c=start(root)
try:
    openf(c,(root/'a.tcl').as_uri(),A); time.sleep(5)
    print('poll',c.process.poll())
    print('\n'.join(c.get_stderr_lines()[-20:]))
    print(rename(c,(root/'a.tcl').as_uri(),1,14,'fresh',20))
finally:
    try: c.shutdown()
    except Exception as e: print(repr(e))
