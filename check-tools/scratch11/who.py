import subprocess
L='''examples/mapproj/tkmap.tcl:499 examples/mime/mbot/personal.tcl:271 examples/sasl/saslclient.tcl:86 modules/counter/counter.tcl:894 modules/counter/counter.tcl:938 modules/docstrip/docstrip_util.tcl:529 modules/docstrip/docstrip_util.tcl:532 modules/grammar_aycock/aycock-runtime.tcl:310 modules/ldap/ldap.tcl:1546 modules/md5/md5.tcl:354 modules/oometa/oometa.tcl:85 modules/profiler/profiler.tcl:452 modules/snit/main1.tcl:3492 modules/textutil/expander.tcl:532 modules/transfer/tqueue.tcl:202'''.split()
B='v227 p7h p9ek p9e2 p10g p10h p10j p10m'.split();print(*B)
for x in L:
    f,l=x.split(':');r=[]
    for b in B:
        o=subprocess.run(['/home/user/bin/tcl-'+b,'diag','--dialect','tcl8.6','/tmp/steward/tcllib-src/'+f],capture_output=True,text=True).stdout
        r.append(sum(f+':'+l+':' in y and (' W210 ' in y or ' W213 ' in y) for y in o.splitlines()))
    print(*r,x)
